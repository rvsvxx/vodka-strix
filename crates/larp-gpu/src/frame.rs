//! Frame pacing: the title sets a frame interval and waits for each frame
//! to begin. Ours is a clock started by the first interval set, ticking
//! once per interval; the token is the frame number. Each event kind
//! (origin, vblank, flip) happens once per tick, so two waits for the same
//! kind never end on the same tick: the title polls the origin
//! with "token on time-out" (starting its next frame at once) and is paced
//! by a blocking wait for the flip before each present.
//!
//! shortcut: event offsets are ignored (every event is at the tick); tie
//! the clock to presentation if a title paces by them.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, SetWaitableTimerEx,
    WaitForSingleObject,
};

use crate::object::{HRESULT, S_FALSE, S_OK, This};

/// What a wait returns when its time is up first.
const TIMEOUT: HRESULT = S_FALSE;
/// The frame-origin event: the one that starts frames and makes tokens.
const ORIGIN: u32 = 0;
/// Make the frame's token even if the wait times out (the title starts the
/// frame early).
const TOKEN_ON_TIMEOUT: u32 = 2;
const SIXTIETH: Duration = Duration::from_micros(16_667);
/// Final spin-wait margin before a frame-wait deadline (`1.5 ms`), absorbing
/// Windows waitable-timer wake jitter for smooth 30/40/60 FPS cap frame pacing.
const SPIN_MARGIN: Duration = Duration::from_micros(1500);
const TIMER_ALL_ACCESS_FLAGS: u32 = 0x001F_0003;

fn qpc_frequency() -> u64 {
    static FREQ: AtomicU64 = AtomicU64::new(0);
    let cached = FREQ.load(Ordering::Relaxed);
    if cached != 0 {
        return cached;
    }
    let mut freq = 0i64;
    // SAFETY: valid stack pointer to i64.
    let ok = unsafe { QueryPerformanceFrequency(&mut freq) };
    let val = if ok != 0 && freq > 0 { freq as u64 } else { 10_000_000 };
    FREQ.store(val, Ordering::Relaxed);
    val
}

fn qpc_now() -> i64 {
    let mut now = 0i64;
    // SAFETY: valid stack pointer to i64.
    unsafe { QueryPerformanceCounter(&mut now) };
    now
}

struct ThreadTimer {
    handle: HANDLE,
}

impl ThreadTimer {
    fn new() -> Self {
        // SAFETY: null security attributes and name; valid flags.
        let mut handle = unsafe {
            CreateWaitableTimerExW(
                std::ptr::null(),
                std::ptr::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS_FLAGS,
            )
        };
        if handle.is_null() {
            // Fallback to standard waitable timer when high-res timers are unavailable.
            // SAFETY: null security attributes and name; valid flags.
            handle = unsafe {
                CreateWaitableTimerExW(
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                    TIMER_ALL_ACCESS_FLAGS,
                )
            };
        }
        Self { handle }
    }

    fn wait_ticks(&self, remaining_ticks: i64, freq: u64) -> bool {
        if self.handle.is_null() || remaining_ticks <= 0 || freq == 0 {
            return false;
        }
        let due_100ns = if freq == 10_000_000 {
            remaining_ticks.max(1)
        } else {
            (((remaining_ticks as i128 * 10_000_000) + (freq as i128) - 1) / (freq as i128))
                .max(1) as i64
        };
        let due = -due_100ns;
        // SAFETY: valid timer handle and stack due time; no APC or reason context.
        let set_ok = unsafe {
            SetWaitableTimerEx(
                self.handle,
                &due,
                0,
                None,
                std::ptr::null_mut(),
                std::ptr::null(),
                0,
            )
        };
        if set_ok == 0 {
            return false;
        }
        let timeout_ms = (((remaining_ticks as u128 * 1000) + (freq as u128) - 1) / (freq as u128))
            .saturating_add(10)
            .min(0xFFFF_FFFE) as u32;
        // SAFETY: valid timer handle.
        unsafe { WaitForSingleObject(self.handle, timeout_ms) == WAIT_OBJECT_0 }
    }
}

impl Drop for ThreadTimer {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: owned waitable timer handle.
            unsafe { CloseHandle(self.handle) };
        }
    }
}

thread_local! {
    static THREAD_TIMER: RefCell<Option<ThreadTimer>> = const { RefCell::new(None) };
}

fn wait_with_thread_timer(remaining_ticks: i64, freq: u64) -> bool {
    THREAD_TIMER.with(|slot| {
        let mut guard = slot.borrow_mut();
        let timer = guard.get_or_insert_with(ThreadTimer::new);
        timer.wait_ticks(remaining_ticks, freq)
    })
}

/// Splits a wait duration into `(coarse_sleep, spin_tail)`: sleeps up to
/// [`SPIN_MARGIN`] before the deadline and spins the remaining tail.
fn sleep_spin_split(wait: Duration) -> (Duration, Duration) {
    if wait.is_zero() {
        return (Duration::ZERO, Duration::ZERO);
    }
    if wait > SPIN_MARGIN {
        (wait - SPIN_MARGIN, SPIN_MARGIN)
    } else {
        (Duration::ZERO, wait)
    }
}

/// Hybrid high-resolution waitable timer + `SPIN_MARGIN` QPC spin tail wait;
/// returns immediately when `wait` is zero or overflows `Instant`.
fn sleep_then_spin(wait: Duration) {
    if wait.is_zero() || Instant::now().checked_add(wait).is_none() {
        return;
    }
    let freq = qpc_frequency();
    let now = qpc_now();
    let wait_ticks = ((wait.as_nanos().min(i64::MAX as u128) * u128::from(freq)) / 1_000_000_000)
        .min(i64::MAX as u128) as i64;
    let Some(deadline) = now.checked_add(wait_ticks) else {
        return;
    };
    let (coarse, _) = sleep_spin_split(wait);
    if !coarse.is_zero() {
        let coarse_ticks =
            ((coarse.as_nanos().min(i64::MAX as u128) * u128::from(freq)) / 1_000_000_000)
                .min(i64::MAX as u128) as i64;
        if !wait_with_thread_timer(coarse_ticks, freq) {
            let rem_ms = coarse.as_millis() as u64;
            if rem_ms > 1 {
                std::thread::sleep(Duration::from_millis(rem_ms - 1));
            }
        }
    }
    while qpc_now() < deadline {
        std::hint::spin_loop();
    }
}

/// Exact QPC tick accumulator with remainder tracking so fractional frame rates
/// (such as 60 Hz at 10 MHz QPC) never accumulate rounding drift.
#[derive(Clone, Copy)]
struct StepAccumulator {
    base_ticks: u64,
    rem_per_frame: u64,
    denom: u64,
    rem_accum: u64,
}

impl StepAccumulator {
    fn from_fps(fps: u32, freq: u64) -> Self {
        let denom = u64::from(fps.max(1));
        Self {
            base_ticks: freq / denom,
            rem_per_frame: freq % denom,
            denom,
            rem_accum: 0,
        }
    }

    fn from_interval_us(us: u64, freq: u64) -> Self {
        let denom = 1_000_000u64;
        let total = u128::from(freq) * u128::from(us.max(1));
        Self {
            base_ticks: (total / u128::from(denom)) as u64,
            rem_per_frame: (total % u128::from(denom)) as u64,
            denom,
            rem_accum: 0,
        }
    }

    fn next_step_ticks(&mut self) -> i64 {
        self.rem_accum += self.rem_per_frame;
        let mut ticks = self.base_ticks;
        if self.rem_accum >= self.denom {
            self.rem_accum -= self.denom;
            ticks += 1;
        }
        ticks as i64
    }
}

struct QpcPacer {
    step: StepAccumulator,
    next_deadline: Option<i64>,
}

static QPC_PACER: Mutex<Option<QpcPacer>> = Mutex::new(None);

fn set_qpc_pacer_fps(fps: u32) {
    let freq = qpc_frequency();
    *QPC_PACER.lock().unwrap_or_else(|e| e.into_inner()) = Some(QpcPacer {
        step: StepAccumulator::from_fps(fps, freq),
        next_deadline: None,
    });
}

fn set_qpc_pacer_interval_us(us: u64) {
    let freq = qpc_frequency();
    *QPC_PACER.lock().unwrap_or_else(|e| e.into_inner()) = Some(QpcPacer {
        step: StepAccumulator::from_interval_us(us, freq),
        next_deadline: None,
    });
}

fn qpc_pacer_wait_duration(interval: Duration) -> Duration {
    let freq = qpc_frequency();
    let mut guard = QPC_PACER.lock().unwrap_or_else(|e| e.into_inner());
    let pacer = guard.get_or_insert_with(|| QpcPacer {
        step: StepAccumulator::from_interval_us(interval.as_micros().max(1) as u64, freq),
        next_deadline: None,
    });
    let now = qpc_now();
    let Some(deadline) = pacer.next_deadline else {
        return Duration::ZERO;
    };
    if now >= deadline {
        return Duration::ZERO;
    }
    let rem_ticks = (deadline - now) as u128;
    let ns = (rem_ticks * 1_000_000_000) / u128::from(freq);
    Duration::from_nanos(ns.min(u64::MAX as u128) as u64)
}

fn qpc_pacer_advance(interval: Duration) {
    let freq = qpc_frequency();
    let mut guard = QPC_PACER.lock().unwrap_or_else(|e| e.into_inner());
    let pacer = guard.get_or_insert_with(|| QpcPacer {
        step: StepAccumulator::from_interval_us(interval.as_micros().max(1) as u64, freq),
        next_deadline: None,
    });
    let now = qpc_now();
    let step_ticks = pacer.step.next_step_ticks();
    let anchor = match pacer.next_deadline {
        Some(target) if now <= target => target,
        _ => now,
    };
    pacer.next_deadline = Some(anchor.saturating_add(step_ticks));
}

struct Clock {
    start: Instant,
    interval: Duration,
    /// The tick number at `start` (ticks go on across interval changes).
    first: u64,
}

static CLOCK: Mutex<Option<Clock>> = Mutex::new(None);
static FRAME: AtomicU64 = AtomicU64::new(0);
#[cfg(test)]
fn paced_start(previous: Option<Instant>, interval: Duration, now: Instant) -> Instant {
    let target = previous.map_or(now, |t| t + interval);
    // Keep tiny wake-up errors off the next tick, but rebase on real stalls.
    if now.saturating_duration_since(target) < Duration::from_millis(2) { target } else { now }
}

/// Live `frame_rate` override from F10 (`larp_hle::settings::asking`, issue #219):
/// `(interval_us, until_frame)`. When the title commits a live `frame_rate` change,
/// its `frame_settings_apply_display_q` reads the previous value and calls
/// `SetFrameIntervalX` with the stale interval right before committing the new
/// block. Applying the new interval immediately and correcting any stale
/// `SetFrameIntervalX` during that commit window eliminates the 1-change lag.
static LIVE_OVERRIDE_US: AtomicU64 = AtomicU64::new(0);
static LIVE_OVERRIDE_UNTIL: AtomicU64 = AtomicU64::new(0);

pub(crate) fn even_pacing() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = !matches!(
            std::env::var("LARP_EVEN_PACING").as_deref().map(str::trim),
            Ok("0" | "off" | "OFF" | "false" | "FALSE")
        );
        if on {
            tracing::info!("even frame pacing enabled (LARP_EVEN_PACING=0 disables); high-res waitable timer + QPC spin");
        }
        on
    })
}

/// Applies a live `frame_rate` cap from the layer's F10 settings menu immediately
/// and shields the clock against the title's stale `SetFrameIntervalX` calls
/// emitted during the same settings commit (#219).
pub fn apply_live_fps(fps: Option<u32>) {
    let Some(fps) = fps.filter(|&f| f > 0) else {
        LIVE_OVERRIDE_US.store(0, Ordering::Relaxed);
        LIVE_OVERRIDE_UNTIL.store(0, Ordering::Relaxed);
        return;
    };
    let us = (1_000_000u64 + u64::from(fps) / 2) / u64::from(fps);
    let until = FRAME.load(Ordering::Relaxed).saturating_add(4);
    LIVE_OVERRIDE_US.store(us, Ordering::Relaxed);
    LIVE_OVERRIDE_UNTIL.store(until, Ordering::Release);
    let interval = Duration::from_micros(us);
    tracing::info!(fps, ?interval, "frame interval: applied live frame_rate setting");
    set_clock_interval(interval);
    set_qpc_pacer_fps(fps);
}

fn set_clock_interval(interval: Duration) {
    // A new interval starts from now, after the last tick handed out.
    let first = LAST
        .iter()
        .map(|t| t.load(Ordering::Relaxed))
        .max()
        .unwrap_or(0);
    *clock() = Some(Clock {
        start: Instant::now(),
        interval,
        first,
    });
}

fn effective_interval_us(asked_us: u32) -> Duration {
    let override_us = LIVE_OVERRIDE_US.load(Ordering::Relaxed);
    if override_us != 0 && FRAME.load(Ordering::Relaxed) <= LIVE_OVERRIDE_UNTIL.load(Ordering::Acquire) {
        return Duration::from_micros(override_us);
    }
    if override_us != 0 {
        LIVE_OVERRIDE_US.store(0, Ordering::Relaxed);
    }
    match asked_us {
        0 => SIXTIETH,
        us => Duration::from_micros(u64::from(us)),
    }
}

fn clock() -> std::sync::MutexGuard<'static, Option<Clock>> {
    CLOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Device method: a frame every `length` microseconds. The period is how
/// many intervals a frame may take to reach the display (pipeline depth),
/// not part of the rate.
pub(crate) extern "system" fn set_interval(
    _: This,
    _output: This,
    length: u32,
    _period: u32,
    _flags: u32,
) -> HRESULT {
    let interval = effective_interval_us(length);
    tracing::info!(?interval, asked_us = length, "frame interval: asked by the title");
    set_clock_interval(interval);
    set_qpc_pacer_interval_us(interval.as_micros().max(1) as u64);
    S_OK
}

/// The clock's interval now (a sixtieth before the title set one).
fn clock_interval() -> Duration {
    clock().as_ref().map_or(SIXTIETH, |c| c.interval)
}

/// Device method: events are scheduled at every tick.
pub(crate) extern "system" fn schedule(
    _: This,
    _kind: u32,
    _offset: u32,
    _list: *const u8,
    _flags: u32,
) -> HRESULT {
    S_OK
}

/// Frames begun so far (frame waits that ended).
pub fn current() -> u64 {
    FRAME.load(Ordering::Relaxed)
}

/// Per event kind (origin, vblank, flip and later kinds): the last tick a
/// wait for it ended on.
static LAST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

fn last(kind: u32) -> &'static AtomicU64 {
    &LAST[(kind as usize).min(LAST.len() - 1)]
}

/// The next tick after now and after the last one a wait for `kind` ended
/// on (an event happens once per tick: a wait woken a little early must not
/// let the next one end on the same tick), and how long until it.
fn next_tick(kind: u32) -> (u64, Duration) {
    let mut clock = clock();
    let c = clock.get_or_insert_with(|| Clock {
        start: Instant::now(),
        interval: SIXTIETH,
        first: 0,
    });
    let elapsed = c.start.elapsed().as_nanos();
    let interval = c.interval.as_nanos().max(1);
    let tick =
        (c.first + (elapsed / interval + 1) as u64).max(last(kind).load(Ordering::Relaxed) + 1);
    let at = u128::from(tick - c.first) * interval;
    (
        tick,
        Duration::from_nanos(at.saturating_sub(elapsed) as u64),
    )
}

/// Device method: blocks until the next tick (or the time-out); an origin
/// wait then hands out the new frame's token. Other events keep the token
/// the title passes. Ticks are absolute (start plus whole intervals), so
/// lateness never accumulates.
pub(crate) extern "system" fn wait(
    _: This,
    kind: u32,
    timeout_ms: u32,
    _list: *const u8,
    flags: u32,
    token: *mut u64,
) -> HRESULT {
    larp_tracy::title_thread_name("title: waits for frame events");
    let _zones = crate::submitzones::enter(crate::submitzones::Place::FrameWait);
    let origin = kind == ORIGIN;
    let (mut tick, mut wait) = next_tick(kind);
    let limit = Duration::from_millis(u64::from(timeout_ms));
    let interval = clock_interval();
    // A poll: its time is up before the clock's next tick can come.
    let _timed = crate::framewaits::call(if limit < interval {
        crate::framewaits::Call::EventPoll
    } else {
        crate::framewaits::Call::EventWait
    });
    // A blocking wait for an event that has happened since the last wait
    // for it ended (a frame took longer than a tick) ends at once, on the
    // tick that passed: sleeping on to the next one cost 17 ms of every
    // 730 ms frame (one run: "2.0 frame waits sleeping 16.8 ms"). Polls (a
    // time-out shorter than a tick) answer as before.
    let even = origin && even_pacing() && limit >= interval;
    if even {
        wait = qpc_pacer_wait_duration(interval);
    } else if limit >= wait
        && tick > last(kind).load(Ordering::Relaxed) + 1
    {
        tick -= 1;
        wait = Duration::ZERO;
    }
    let wait_us = wait.min(limit).as_micros() as u64;
    crate::framewaits::slept(wait_us);
    crate::host::note_hitch_us(crate::host::HITCH_FRAME_WAIT, wait_us);
    let hr = if wait > limit {
        sleep_then_spin(limit);
        TIMEOUT
    } else {
        sleep_then_spin(wait);
        last(kind).fetch_max(tick, Ordering::Relaxed);
        if even {
            qpc_pacer_advance(interval);
        }
        S_OK
    };
    #[cfg(feature = "diagnostics")]
    {
        use crate::copystat::{C, add};
        add(C::PaceWaits, 1);
        add(C::PaceUs, wait.min(limit).as_micros() as u64);
    }
    // A frame begun on a time-out takes no tick: its flip still does.
    if origin && (hr == S_OK || flags & TOKEN_ON_TIMEOUT != 0) {
        // Tokens count frames (consecutive), not ticks.
        let frame = FRAME.fetch_add(1, Ordering::Relaxed) + 1;
        // The title's frame as it begins one: the origin event's new token.
        larp_tracy::frame_mark_named!("title frame (origin event)");
        crate::host::tick();
        crate::cardmem::pressure_tick(frame);
        crate::stall::start();
        crate::reflex::submit_begin();
        if !token.is_null() {
            // SAFETY: checked non-null; the title passes its token.
            unsafe { token.write(frame) };
        }
    }
    #[cfg(feature = "diagnostics")]
    tracing::trace!(
        kind,
        timeout_ms,
        flags,
        hr,
        tick,
        wait_us = wait.as_micros() as u64,
        frame = current(),
        "frame wait: returned"
    );
    hr
}

/// Device method: no statistics are kept, so none are returned.
pub(crate) extern "system" fn statistics(
    _: This,
    _token: u64,
    _kinds: u32,
    count: *mut u32,
    _out: *mut u8,
) -> HRESULT {
    if !count.is_null() {
        // SAFETY: checked non-null.
        unsafe { count.write(0) };
    }
    S_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_origin_resets_deadline_without_a_short_catchup_frame() {
        let t = Instant::now();
        let late = t + Duration::from_millis(24);
        assert_eq!(paced_start(None, SIXTIETH, t), t);
        assert_eq!(paced_start(Some(t), SIXTIETH, t + Duration::from_millis(17)), t + SIXTIETH);
        assert_eq!(paced_start(Some(t), SIXTIETH, late), late);
        assert_eq!(paced_start(Some(late), SIXTIETH, late), late + SIXTIETH);
    }

    #[test]
    fn sleep_spin_split_keeps_zero_overhead_and_caps_spin_tail_at_1500us() {
        assert_eq!(sleep_spin_split(Duration::ZERO), (Duration::ZERO, Duration::ZERO));
        assert_eq!(
            sleep_spin_split(Duration::from_micros(500)),
            (Duration::ZERO, Duration::from_micros(500))
        );
        assert_eq!(
            sleep_spin_split(Duration::from_micros(1500)),
            (Duration::ZERO, Duration::from_micros(1500))
        );
        assert_eq!(
            sleep_spin_split(Duration::from_micros(1501)),
            (Duration::from_micros(1), Duration::from_micros(1500))
        );
        assert_eq!(
            sleep_spin_split(SIXTIETH),
            (Duration::from_micros(16_667 - 1500), Duration::from_micros(1500))
        );

        let t0 = Instant::now();
        sleep_then_spin(Duration::ZERO);
        assert!(t0.elapsed() < Duration::from_millis(5));

        sleep_then_spin(Duration::MAX);
    }

    #[test]
    fn live_fps_override_absorbs_stale_title_set_interval_during_commit() {
        let saved_frame = FRAME.load(Ordering::Relaxed);
        FRAME.store(100, Ordering::Relaxed);

        // Live 30 -> 60 change: stale 33.333ms from the title during commit is overridden to 16.667ms.
        apply_live_fps(Some(60));
        assert_eq!(effective_interval_us(33_333), Duration::from_micros(16_667));
        // Live 60 -> 30 change: stale 16.667ms is overridden to 33.333ms.
        apply_live_fps(Some(30));
        assert_eq!(effective_interval_us(16_667), Duration::from_micros(33_333));
        // Once the commit window passes, the title's own SetFrameIntervalX takes effect normally.
        FRAME.store(105, Ordering::Relaxed);
        assert_eq!(effective_interval_us(25_000), Duration::from_micros(25_000));

        apply_live_fps(None);
        FRAME.store(saved_frame, Ordering::Relaxed);
    }

    #[test]
    fn qpc_step_accumulator_has_zero_drift_at_60_fps() {
        let mut step = StepAccumulator::from_fps(60, 10_000_000);
        let sum: i64 = (0..60).map(|_| step.next_step_ticks()).sum();
        assert_eq!(sum, 10_000_000);
    }

    #[test]
    fn thread_waitable_timer_handles_short_wait() {
        let timer = ThreadTimer::new();
        assert!(!timer.handle.is_null());
        let freq = qpc_frequency();
        let t0 = qpc_now();
        assert!(timer.wait_ticks((freq / 1000) as i64, freq));
        assert!(qpc_now() > t0);
    }
}
