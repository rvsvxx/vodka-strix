#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use walkdir::WalkDir;

const TITLE_ID: &str = "7952987A";
const REPO_SLUG: &str = "rvsvxx/vodka-strix";

#[derive(Default)]
struct ActiveTask {
    label: Option<String>,
    child: Option<Child>,
    cancelled: bool,
}

#[derive(Clone, Default)]
struct AppState {
    active: Arc<Mutex<ActiveTask>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TaskStatus {
    active: bool,
    label: String,
    failed: bool,
    message: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LogLine {
    source: String,
    text: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RuntimeCheck {
    name: String,
    path: String,
    present: bool,
    detail: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LargePagesInfo {
    assigned: bool,
    state: String,
    ram_gib: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DashboardState {
    root_dir: String,
    runtime_dir: String,
    data_dir: String,
    logs_dir: String,
    saves_dir: String,
    backups_dir: String,
    game_path: String,
    game_exe: Option<String>,
    game_valid: bool,
    resolution: String,
    gpu_name: String,
    vodka_exe_exists: bool,
    runtimes: Vec<RuntimeCheck>,
    large_pages: LargePagesInfo,
    save_file_count: usize,
    save_total_bytes: u64,
    backup_count: usize,
    latest_fps: Option<f64>,
    latest_console: Option<String>,
    active_task: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SaveEntry {
    name: String,
    rel_path: String,
    size_bytes: u64,
    modified_epoch: u64,
    kind: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BackupEntry {
    name: String,
    path: String,
    size_bytes: u64,
    modified_epoch: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SavesOverview {
    saves_dir: String,
    storage_dir: String,
    backups_dir: String,
    entries: Vec<SaveEntry>,
    backups: Vec<BackupEntry>,
    total_save_bytes: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BenchEntry {
    file_name: String,
    path: String,
    console: String,
    modified_epoch: u64,
    frames: usize,
    mean_fps: f64,
    median_fps: f64,
    p99_fps: f64,
    p999_fps: f64,
    max_ms: f64,
    gameplay_mean_fps: Option<f64>,
    gameplay_median_fps: Option<f64>,
    gameplay_p99_fps: Option<f64>,
    gameplay_frames: usize,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ReleaseInfo {
    tag: String,
    name: String,
    url: String,
    published_at: String,
    asset_name: Option<String>,
    variant: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IniEntry {
    section: String,
    key: String,
    value: String,
}

fn hidden_cmd(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

fn emit_log(app: &AppHandle, source: &str, text: impl Into<String>) {
    let _ = app.emit(
        "log-line",
        LogLine {
            source: source.to_string(),
            text: text.into(),
        },
    );
}

fn emit_status(app: &AppHandle, active: bool, label: &str, failed: bool, message: impl Into<String>) {
    let _ = app.emit(
        "task-status",
        TaskStatus {
            active,
            label: label.to_string(),
            failed,
            message: message.into(),
        },
    );
}

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn epoch_secs(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Find the vodka-strix root directory regardless of whether the binary lives
/// directly in the release folder or inside strix-launcher/src-tauri/target/release.
fn resolve_root() -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    for ancestor in exe_dir.ancestors() {
        if ancestor.join("scripts").join("play-strix.ps1").is_file()
            || ancestor.join("vodka.exe").is_file()
            || ancestor.join("runtime-z13").join("vodka.exe").is_file()
        {
            return ancestor.to_path_buf();
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for ancestor in cwd.ancestors() {
            if ancestor.join("scripts").join("play-strix.ps1").is_file()
                || ancestor.join("vodka.exe").is_file()
                || ancestor.join("runtime-z13").join("vodka.exe").is_file()
            {
                return ancestor.to_path_buf();
            }
        }
    }
    exe_dir
}

fn resolve_runtime_dir(root: &Path) -> PathBuf {
    if root.join("vodka.exe").is_file() {
        root.to_path_buf()
    } else if root.join("runtime-z13").is_dir() {
        root.join("runtime-z13")
    } else {
        root.to_path_buf()
    }
}

fn resolve_data_root(root: &Path) -> PathBuf {
    if let Some(parent) = root.parent() {
        let sibling = parent.join("vodka-z13-data");
        if sibling.is_dir() {
            return sibling;
        }
    }
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.to_path_buf());
    local.join("vodka-strix")
}

fn read_trimmed(path: &Path) -> String {
    fs::read_to_string(path)
        .map(|s| s.trim_start_matches('\u{feff}').trim().to_string())
        .unwrap_or_default()
}

fn resolve_game_exe(game_path: &str) -> Option<PathBuf> {
    let trimmed = game_path.trim().trim_matches('"');
    if trimmed.is_empty() {
        return None;
    }
    let p = PathBuf::from(trimmed);
    if p.is_file() {
        return Some(p);
    }
    let cfg = p.join("MicrosoftGame.Config");
    if !cfg.is_file() {
        return None;
    }
    let xml = fs::read_to_string(&cfg).ok()?;
    // Lightweight extraction of <Executable Name="..." /> inside <ExecutableList>
    let list_start = xml.find("ExecutableList").unwrap_or(0);
    let slice = &xml[list_start..];
    let exec_start = slice.find("<Executable")?;
    let exec_slice = &slice[exec_start..];
    let name_marker = "Name=\"";
    let name_pos = exec_slice.find(name_marker)? + name_marker.len();
    let end_quote = exec_slice[name_pos..].find('"')?;
    let exe_name = &exec_slice[name_pos..name_pos + end_quote];
    let candidate = p.join(exe_name);
    if candidate.is_file() {
        Some(candidate)
    } else {
        None
    }
}

fn dir_stats(dir: &Path) -> (usize, u64) {
    if !dir.is_dir() {
        return (0, 0);
    }
    let mut count = 0usize;
    let mut bytes = 0u64;
    for entry in WalkDir::new(dir).into_iter().filter_map(|e| e.ok()) {
        if entry.file_type().is_file() {
            count += 1;
            bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
        }
    }
    (count, bytes)
}

fn total_ram_gib() -> u64 {
    let out = hidden_cmd("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB)",
        ])
        .output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim().parse::<u64>().unwrap_or(0),
        Err(_) => 0,
    }
}

fn detect_gpu_name() -> String {
    let out = hidden_cmd("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-CimInstance Win32_VideoController | Where-Object { $_.Name -notmatch 'Basic|Virtual|Indirect' } | Select-Object -First 1 -ExpandProperty Name)",
        ])
        .output();
    match out {
        Ok(o) => {
            let name = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if name.is_empty() { "AMD RDNA 3.5 GPU".to_string() } else { name }
        }
        Err(_) => "AMD RDNA 3.5 GPU".to_string(),
    }
}

fn check_large_pages_info() -> LargePagesInfo {
    let ram_gib = total_ram_gib();
    let out = hidden_cmd("whoami").arg("/priv").output();
    if let Ok(o) = out {
        let text = String::from_utf8_lossy(&o.stdout);
        for line in text.lines() {
            if line.contains("SeLockMemoryPrivilege") {
                let state = if line.contains("Enabled") {
                    "Enabled".to_string()
                } else {
                    "Assigned (auto-enabled on launch)".to_string()
                };
                return LargePagesInfo {
                    assigned: true,
                    state,
                    ram_gib,
                };
            }
        }
    }
    LargePagesInfo {
        assigned: false,
        state: "Not assigned".to_string(),
        ram_gib,
    }
}

fn check_runtimes(runtime_dir: &Path) -> Vec<RuntimeCheck> {
    let shader_dir = runtime_dir.join("shader-replace");
    let shader_count = if shader_dir.is_dir() {
        fs::read_dir(&shader_dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter(|e| {
                        e.path()
                            .extension()
                            .and_then(|x| x.to_str())
                            .map(|x| x.eq_ignore_ascii_case("dxil"))
                            .unwrap_or(false)
                    })
                    .count()
            })
            .unwrap_or(0)
    } else {
        0
    };

    vec![
        RuntimeCheck {
            name: "vodka.exe".into(),
            path: runtime_dir.join("vodka.exe").to_string_lossy().into(),
            present: runtime_dir.join("vodka.exe").is_file(),
            detail: "Core runner binary".into(),
        },
        RuntimeCheck {
            name: "D3D12".into(),
            path: runtime_dir.join("D3D12").to_string_lossy().into(),
            present: runtime_dir.join("D3D12").join("D3D12Core.dll").is_file()
                || runtime_dir.join("d3d12").join("D3D12Core.dll").is_file(),
            detail: "DirectX 12 Agility SDK".into(),
        },
        RuntimeCheck {
            name: "FSR".into(),
            path: runtime_dir.join("fsr").to_string_lossy().into(),
            present: runtime_dir.join("fsr").join("amd_fidelityfx_upscaler_dx12.dll").is_file(),
            detail: "AMD FidelityFX Super Resolution".into(),
        },
        RuntimeCheck {
            name: "XeSS".into(),
            path: runtime_dir.join("xess").to_string_lossy().into(),
            present: runtime_dir.join("xess").join("libxess.dll").is_file(),
            detail: "Intel XeSS + Frame Gen".into(),
        },
        RuntimeCheck {
            name: "SDL3".into(),
            path: runtime_dir.join("SDL3.dll").to_string_lossy().into(),
            present: runtime_dir.join("SDL3.dll").is_file()
                || runtime_dir.join("sdl3").join("SDL3.dll").is_file(),
            detail: "Windowing & input runtime".into(),
        },
        RuntimeCheck {
            name: "Shaders".into(),
            path: shader_dir.to_string_lossy().into(),
            present: shader_count > 0,
            detail: format!("{shader_count} DXIL shader replacements"),
        },
    ]
}

fn parse_bench_file(path: &Path, skip_seconds: f64) -> Option<BenchEntry> {
    let content = fs::read_to_string(path).ok()?;
    let meta = fs::metadata(path).ok()?;
    let file_name = path.file_name()?.to_string_lossy().to_string();
    let lower = file_name.to_lowercase();
    let console = if lower.contains("series-x") {
        "series-x"
    } else if lower.contains("series-s") {
        "series-s"
    } else {
        "unknown"
    }
    .to_string();

    let mut vals: Vec<f64> = Vec::new();
    let mut elapsed_ms = 0.0;
    let skip_ms = skip_seconds * 1000.0;

    for line in content.lines() {
        let trimmed = line.trim();
        let Some(first) = trimmed.split([',', ';', ' ', '\t']).next() else {
            continue;
        };
        if let Ok(raw) = first.parse::<f64>() {
            let ms = if raw > 500.0 { raw / 1000.0 } else { raw };
            if ms > 1.0 && ms < 500.0 {
                elapsed_ms += ms;
                if elapsed_ms >= skip_ms {
                    vals.push(ms);
                }
            }
        }
    }

    if vals.len() < 30 {
        return None;
    }

    vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = vals.len();
    let mean_ms = vals.iter().sum::<f64>() / n as f64;
    let median_ms = vals[n / 2];
    let p99_ms = vals[((n as f64) * 0.99).min((n - 1) as f64) as usize];
    let p999_ms = vals[((n as f64) * 0.999).min((n - 1) as f64) as usize];
    let max_ms = vals[n - 1];

    let mut gp: Vec<f64> = vals.iter().copied().filter(|&v| v > 22.0 && v < 100.0).collect();
    let (gp_mean, gp_med, gp_p99, gp_frames) = if gp.len() >= 30 {
        gp.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let gn = gp.len();
        let g_mean = gp.iter().sum::<f64>() / gn as f64;
        let g_med = gp[gn / 2];
        let g_p99 = gp[((gn as f64) * 0.99).min((gn - 1) as f64) as usize];
        (Some(1000.0 / g_mean), Some(1000.0 / g_med), Some(1000.0 / g_p99), gn)
    } else {
        (None, None, None, 0)
    };

    Some(BenchEntry {
        file_name,
        path: path.to_string_lossy().to_string(),
        console,
        modified_epoch: epoch_secs(&meta),
        frames: n,
        mean_fps: 1000.0 / mean_ms,
        median_fps: 1000.0 / median_ms,
        p99_fps: 1000.0 / p99_ms,
        p999_fps: 1000.0 / p999_ms,
        max_ms,
        gameplay_mean_fps: gp_mean,
        gameplay_median_fps: gp_med,
        gameplay_p99_fps: gp_p99,
        gameplay_frames: gp_frames,
    })
}

fn list_benchmarks_internal(root: &Path) -> Vec<BenchEntry> {
    let logs_dir = resolve_data_root(root).join("logs");
    if !logs_dir.is_dir() {
        return Vec::new();
    }
    let mut entries: Vec<BenchEntry> = fs::read_dir(&logs_dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("frametimes-") && n.ends_with(".csv"))
                .unwrap_or(false)
        })
        .filter_map(|p| parse_bench_file(&p, 30.0))
        .collect();
    entries.sort_by(|a, b| b.modified_epoch.cmp(&a.modified_epoch));
    entries.truncate(30);
    entries
}

fn list_backups_internal(backups_dir: &Path) -> Vec<BackupEntry> {
    if !backups_dir.is_dir() {
        return Vec::new();
    }
    let mut backups: Vec<BackupEntry> = fs::read_dir(backups_dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("zip")).unwrap_or(false) {
                let meta = e.metadata().ok()?;
                Some(BackupEntry {
                    name: e.file_name().to_string_lossy().to_string(),
                    path: p.to_string_lossy().to_string(),
                    size_bytes: meta.len(),
                    modified_epoch: epoch_secs(&meta),
                })
            } else {
                None
            }
        })
        .collect();
    backups.sort_by(|a, b| b.modified_epoch.cmp(&a.modified_epoch));
    backups
}

fn spawn_and_stream(
    app: AppHandle,
    state: AppState,
    label: String,
    mut cmd: Command,
    post_exit: Option<Box<dyn FnOnce(&AppHandle) + Send>>,
) -> std::result::Result<(), String> {
    {
        let mut active = state.active.lock().unwrap();
        if active.label.is_some() {
            return Err(format!("Another task is already running: {}", active.label.as_deref().unwrap_or("")));
        }
        active.label = Some(label.clone());
        active.cancelled = false;
    }

    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            let mut active = state.active.lock().unwrap();
            active.label = None;
            active.child = None;
            return Err(format!("Failed to start {label}: {err}"));
        }
    };

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    {
        let mut active = state.active.lock().unwrap();
        active.child = Some(child);
    }

    emit_status(&app, true, &label, false, format!("{label} is running..."));
    emit_log(&app, "info", format!("[vodka-strix] Started: {label}"));

    if let Some(out) = stdout {
        let app_clone = app.clone();
        thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(|l| l.ok()) {
                emit_log(&app_clone, "stdout", line);
            }
        });
    }
    if let Some(err) = stderr {
        let app_clone = app.clone();
        thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(|l| l.ok()) {
                emit_log(&app_clone, "stderr", line);
            }
        });
    }

    thread::spawn(move || {
        let mut failed = false;
        let mut message = format!("{label} finished.");

        loop {
            let done_status = {
                let mut active = state.active.lock().unwrap();
                if let Some(child) = active.child.as_mut() {
                    child.try_wait()
                } else {
                    break;
                }
            };
            match done_status {
                Ok(Some(status)) => {
                    let cancelled = state.active.lock().unwrap().cancelled;
                    if cancelled {
                        message = format!("{label} stopped.");
                    } else if !status.success() {
                        failed = true;
                        message = format!("{label} exited with code {:?}", status.code());
                    } else {
                        message = format!("{label} completed cleanly.");
                    }
                    break;
                }
                Ok(None) => thread::sleep(std::time::Duration::from_millis(200)),
                Err(e) => {
                    failed = true;
                    message = format!("{label} wait error: {e}");
                    break;
                }
            }
        }

        if let Some(cb) = post_exit {
            cb(&app);
        }

        {
            let mut active = state.active.lock().unwrap();
            active.label = None;
            active.child = None;
            active.cancelled = false;
        }
        emit_log(&app, if failed { "stderr" } else { "info" }, format!("[vodka-strix] {message}"));
        emit_status(&app, false, &label, failed, message);
    });

    Ok(())
}

fn prepare_vodka_command(
    root: &Path,
    console: &str,
    prepare_only: bool,
    benchmark: bool,
    card_times: bool,
) -> Result<(Command, Option<(PathBuf, PathBuf)>)> {
    let runtime_dir = resolve_runtime_dir(root);
    let vodka_exe = runtime_dir.join("vodka.exe");
    ensure!(vodka_exe.is_file(), "vodka.exe not found in {}", runtime_dir.display());

    let game_path = read_trimmed(&root.join("game-path.txt"));
    let game_exe = resolve_game_exe(&game_path)
        .context("Game path not configured or MicrosoftGame.Config executable not found. Set it in Settings.")?;

    let resolution = {
        let r = read_trimmed(&root.join("resolution.txt"));
        if r.is_empty() { "1920x1080".to_string() } else { r }
    };

    let data_root = resolve_data_root(root);
    let data_dir = data_root.join("data");
    let cache_dir = data_root.join("cache");
    fs::create_dir_all(&data_dir)?;
    fs::create_dir_all(&cache_dir)?;

    let title_dir = data_dir.join(TITLE_ID);
    fs::create_dir_all(&title_dir)?;
    let active_settings = title_dir.join("settings.ini");
    let profile_settings = title_dir.join(format!("settings-{console}.ini"));
    let preset_settings = root.join("presets").join(format!("settings-{console}.ini"));

    if !profile_settings.is_file() && preset_settings.is_file() {
        fs::copy(&preset_settings, &profile_settings)?;
    }
    if profile_settings.is_file() {
        fs::copy(&profile_settings, &active_settings)?;
    }

    let mut cmd = hidden_cmd(&vodka_exe);
    cmd.current_dir(&runtime_dir);

    // Keep F10 upscaler menu unlocked and do not override DCC/HTILE layout handling
    cmd.env_remove("LARP_UPSCALER");
    cmd.env_remove("LARP_UPSCALER_SCALE");
    cmd.env_remove("LARP_KEEP_SRV_LAYOUT");

    cmd.env("LARP_DATA_DIR", &data_dir);
    cmd.env("LARP_CACHE_DIR", &cache_dir);
    let d3d12_core = runtime_dir.join("D3D12").join("D3D12Core.dll");
    ensure!(
        d3d12_core.is_file(),
        "Missing D3D12 Agility SDK at {}. Without it, vodka.exe fails with 0x887E0003. Run runtime setup in the launcher (D3D12, FSR, XeSS, SDL3) first.",
        d3d12_core.display()
    );

    let shader_dir = runtime_dir.join("shader-replace");
    let has_dxil = shader_dir.is_dir()
        && fs::read_dir(&shader_dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| {
                e.path()
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("dxil"))
            });
    ensure!(
        has_dxil,
        "Missing replacement shaders in {}. Upstream skuza-oss/vodka is offline (HTTP 451), so fresh installs cannot auto-download them. Copy a working shader-replace folder into {} or import it in the launcher.",
        shader_dir.display(),
        shader_dir.display()
    );

    cmd.env("LARP_FSR_PATH", runtime_dir.join("fsr"));
    cmd.env("LARP_XESS_PATH", runtime_dir.join("xess"));
    cmd.env("LARP_SHADER_REPLACE", &shader_dir);

    // Proven Strix Halo / RDNA 3.5 UMA defaults from play-strix.ps1
    cmd.env("LARP_RESOLUTION", &resolution);
    cmd.env("LARP_FRAME_RATE", "60");
    cmd.env("LARP_ASYNC_COMPUTE", "1");
    cmd.env("LARP_THIN_THREADS", "6");
    cmd.env("LARP_TEXEVENT_THREADS", "2");
    cmd.env("LARP_THIN_PRIORITY", "above");
    cmd.env("LARP_THIN_BOOST", "highest");
    cmd.env("LARP_SEND_AS_PREPARED", "1");
    cmd.env("LARP_SEND_AS_PREPARED_MIN_WEIGHT", "160");
    cmd.env("LARP_SEND_AS_PREPARED_PARTS", "2");
    cmd.env("LARP_SUBMIT_AHEAD", if console == "series-x" { "0" } else { "1" });
    cmd.env("LARP_HEAP_DIRECT", "1");
    cmd.env("LARP_HEAP_GAP", "4096");
    cmd.env("LARP_OBJECT_DIRECT", "1");
    cmd.env("LARP_RT_FAST_TRACE", "all");
    cmd.env("LARP_DSTORAGE_BARRIER_PRIO", "1");
    cmd.env("LARP_ANISOTROPY", "0");
    cmd.env("LARP_MIP_BIAS", "0");
    cmd.env("LARP_SPARSE_CHECK", "0");
    cmd.env("LARP_WAIT_SPIN_US", "0");
    cmd.env("LARP_AMD_FAST_FP", "1");
    cmd.env("LARP_COHERENT_VIEWS", "0");
    cmd.env("LARP_KILLS_GO_ON", "0");
    cmd.env("LARP_BVH_FENCES", "1");
    cmd.env("LARP_HEAP_FIRST_LANE", "1");
    cmd.env("LARP_HEAT_HAZE", "0");
    cmd.env("LARP_LAZY_PIPELINES", "1");
    cmd.env("LARP_IN_WORLD_PIPELINE_WORKERS", "1");
    cmd.env("LARP_PIPELINE_WAIT_MS", "4");
    cmd.env("LARP_FSR_VERSION", "3.1");
    cmd.env("LARP_FG_PAUSE_SPEED", "0");
    cmd.env("LARP_FG_MOTION_BLUR", "0");
    cmd.env("LARP_FSR_FG_PROXY", "1");
    cmd.env("LARP_EVEN_PACING", "0");
    cmd.env("LARP_VSYNC", "0");
    cmd.env("LARP_SKIP_INTRO", "1");
    cmd.env("LARP_RT", "hardware");

    if total_ram_gib() > 16 {
        cmd.env("MIMALLOC_ALLOW_LARGE_OS_PAGES", "1");
    }

    if card_times {
        cmd.env("LARP_CARD_TIMES", "1");
    }

    if benchmark {
        let logs_dir = data_root.join("logs");
        fs::create_dir_all(&logs_dir)?;
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let csv_path = logs_dir.join(format!("frametimes-{console}-{ts}.csv"));
        cmd.env("LARP_FRAMETIMES", csv_path);
        cmd.env("LARP_HITCH_MS", "65");
    }

    if prepare_only {
        let game_dir = game_exe.parent().unwrap_or_else(|| Path::new(&game_path));
        cmd.arg("prepare-shaders").arg(game_dir).arg("--pipelines");
        Ok((cmd, None))
    } else {
        cmd.arg("run").arg(&game_exe).arg("--execute").arg("--console").arg(console);
        Ok((cmd, Some((active_settings, profile_settings))))
    }
}

#[tauri::command]
fn get_dashboard(state: State<'_, AppState>) -> DashboardState {
    let root = resolve_root();
    let runtime_dir = resolve_runtime_dir(&root);
    let data_root = resolve_data_root(&root);
    let data_dir = data_root.join("data");
    let logs_dir = data_root.join("logs");
    let title_dir = data_dir.join(TITLE_ID);
    let saves_dir = title_dir.join("saves");
    let backups_dir = data_root.join("save-backups");

    let game_path = read_trimmed(&root.join("game-path.txt"));
    let game_exe = resolve_game_exe(&game_path);
    let resolution = {
        let r = read_trimmed(&root.join("resolution.txt"));
        if r.is_empty() { "1920x1080".to_string() } else { r }
    };

    let (save_file_count, save_total_bytes) = dir_stats(&saves_dir);
    let backup_count = list_backups_internal(&backups_dir).len();
    let benches = list_benchmarks_internal(&root);
    let latest = benches.first();

    let active_task = state.active.lock().unwrap().label.clone();

    DashboardState {
        root_dir: root.to_string_lossy().to_string(),
        runtime_dir: runtime_dir.to_string_lossy().to_string(),
        data_dir: data_dir.to_string_lossy().to_string(),
        logs_dir: logs_dir.to_string_lossy().to_string(),
        saves_dir: saves_dir.to_string_lossy().to_string(),
        backups_dir: backups_dir.to_string_lossy().to_string(),
        game_path,
        game_valid: game_exe.is_some(),
        game_exe: game_exe.map(|p| p.to_string_lossy().to_string()),
        resolution,
        gpu_name: detect_gpu_name(),
        vodka_exe_exists: runtime_dir.join("vodka.exe").is_file(),
        runtimes: check_runtimes(&runtime_dir),
        large_pages: check_large_pages_info(),
        save_file_count,
        save_total_bytes,
        backup_count,
        latest_fps: latest.map(|b| b.gameplay_mean_fps.unwrap_or(b.mean_fps)),
        latest_console: latest.map(|b| b.console.clone()),
        active_task,
    }
}

#[tauri::command]
fn launch_game(
    app: AppHandle,
    state: State<'_, AppState>,
    console: String,
    benchmark: bool,
    card_times: bool,
) -> std::result::Result<(), String> {
    let console = if console == "series-x" { "series-x" } else { "series-s" };
    let root = resolve_root();
    let (cmd, sync_pair) = prepare_vodka_command(&root, console, false, benchmark, card_times)
        .map_err(|e| format!("{e:#}"))?;
    let label = match (benchmark, card_times, console) {
        (true, _, "series-x") => "Benchmark Series X",
        (true, _, _) => "Benchmark Series S",
        (false, true, "series-x") => "GPU Profile Series X",
        (false, true, _) => "GPU Profile Series S",
        (false, false, "series-x") => "Play Series X",
        (false, false, _) => "Play Series S",
    }
    .to_string();

    let post_exit = sync_pair.map(|(active_ini, profile_ini)| {
        Box::new(move |app_handle: &AppHandle| {
            if active_ini.is_file() {
                let _ = fs::copy(&active_ini, &profile_ini);
                emit_log(app_handle, "info", format!("[vodka-strix] Synced settings back to {}", profile_ini.file_name().unwrap_or_default().to_string_lossy()));
            }
        }) as Box<dyn FnOnce(&AppHandle) + Send>
    });

    spawn_and_stream(app, state.inner().clone(), label, cmd, post_exit)
}

#[tauri::command]
fn prepare_shaders(app: AppHandle, state: State<'_, AppState>) -> std::result::Result<(), String> {
    let root = resolve_root();
    let (cmd, _) = prepare_vodka_command(&root, "series-s", true, false, false)
        .map_err(|e| format!("{e:#}"))?;
    spawn_and_stream(app, state.inner().clone(), "Pre-compile Shaders".to_string(), cmd, None)
}

#[tauri::command]
fn stop_active_task(state: State<'_, AppState>) -> std::result::Result<(), String> {
    let mut active = state.active.lock().unwrap();
    if active.label.is_some() {
        active.cancelled = true;
        if let Some(child) = active.child.as_mut() {
            let _ = child.kill();
        }
    }
    Ok(())
}

#[tauri::command]
fn verify_runtimes(app: AppHandle, state: State<'_, AppState>) -> std::result::Result<(), String> {
    let root = resolve_root();
    let runtime_dir = resolve_runtime_dir(&root);
    let get_runtimes = root.join("scripts").join("get-runtimes.ps1");
    if !get_runtimes.is_file() {
        return Err(format!("Missing {}", get_runtimes.display()));
    }
    let script = format!(
        "& {} -Destination {} -Components D3D12,FSR,XeSS,SDL3; try {{ & {} -Destination {} -Components Shaders }} catch {{ Write-Warning $_.Exception.Message }}",
        ps_quote(&get_runtimes.to_string_lossy()),
        ps_quote(&runtime_dir.to_string_lossy()),
        ps_quote(&get_runtimes.to_string_lossy()),
        ps_quote(&runtime_dir.to_string_lossy()),
    );
    let mut cmd = hidden_cmd("powershell.exe");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script]);
    spawn_and_stream(app, state.inner().clone(), "Verify Runtimes".to_string(), cmd, None)
}

#[tauri::command]
fn get_saves_overview() -> SavesOverview {
    let root = resolve_root();
    let data_root = resolve_data_root(&root);
    let title_dir = data_root.join("data").join(TITLE_ID);
    let saves_dir = title_dir.join("saves");
    let storage_dir = title_dir.join("storage");
    let backups_dir = data_root.join("save-backups");

    let mut entries = Vec::new();
    let mut total_save_bytes = 0u64;

    if saves_dir.is_dir() {
        for e in WalkDir::new(&saves_dir).max_depth(4).into_iter().filter_map(|e| e.ok()) {
            if e.file_type().is_file() {
                let meta = match e.metadata() {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                total_save_bytes += meta.len();
                let rel = e.path().strip_prefix(&saves_dir).unwrap_or(e.path()).to_string_lossy().to_string();
                entries.push(SaveEntry {
                    name: e.file_name().to_string_lossy().to_string(),
                    rel_path: rel,
                    size_bytes: meta.len(),
                    modified_epoch: epoch_secs(&meta),
                    kind: "Save".to_string(),
                });
            }
        }
    }

    let settings_xml = storage_dir.join("settings").join("settings.xml");
    if settings_xml.is_file() {
        if let Ok(meta) = fs::metadata(&settings_xml) {
            entries.push(SaveEntry {
                name: "settings.xml".to_string(),
                rel_path: "storage/settings/settings.xml".to_string(),
                size_bytes: meta.len(),
                modified_epoch: epoch_secs(&meta),
                kind: "Game Config".to_string(),
            });
        }
    }

    for name in ["settings-series-s.ini", "settings-series-x.ini"] {
        let ini = title_dir.join(name);
        if ini.is_file() {
            if let Ok(meta) = fs::metadata(&ini) {
                entries.push(SaveEntry {
                    name: name.to_string(),
                    rel_path: name.to_string(),
                    size_bytes: meta.len(),
                    modified_epoch: epoch_secs(&meta),
                    kind: "Profile".to_string(),
                });
            }
        }
    }

    entries.sort_by(|a, b| b.modified_epoch.cmp(&a.modified_epoch));

    SavesOverview {
        saves_dir: saves_dir.to_string_lossy().to_string(),
        storage_dir: storage_dir.to_string_lossy().to_string(),
        backups_dir: backups_dir.to_string_lossy().to_string(),
        entries,
        backups: list_backups_internal(&backups_dir),
        total_save_bytes,
    }
}

#[tauri::command]
fn backup_saves(label: Option<String>) -> std::result::Result<BackupEntry, String> {
    let root = resolve_root();
    let data_root = resolve_data_root(&root);
    let title_dir = data_root.join("data").join(TITLE_ID);
    let backups_dir = data_root.join("save-backups");
    fs::create_dir_all(&backups_dir).map_err(|e| e.to_string())?;

    let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let clean_label: String = label
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
        .take(32)
        .collect();
    let zip_name = if clean_label.is_empty() {
        format!("saves-{ts}.zip")
    } else {
        format!("saves-{clean_label}-{ts}.zip")
    };
    let zip_path = backups_dir.join(&zip_name);

    let mut sources: Vec<String> = Vec::new();
    for item in ["saves", "storage", "settings-series-s.ini", "settings-series-x.ini"] {
        let p = title_dir.join(item);
        if p.exists() {
            sources.push(ps_quote(&p.to_string_lossy()));
        }
    }
    if sources.is_empty() {
        return Err("No save files or profiles found to back up yet.".to_string());
    }

    let script = format!(
        "Compress-Archive -Path @({}) -DestinationPath {} -Force",
        sources.join(","),
        ps_quote(&zip_path.to_string_lossy())
    );
    let out = hidden_cmd("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let meta = fs::metadata(&zip_path).map_err(|e| e.to_string())?;
    Ok(BackupEntry {
        name: zip_name,
        path: zip_path.to_string_lossy().to_string(),
        size_bytes: meta.len(),
        modified_epoch: epoch_secs(&meta),
    })
}

#[tauri::command]
fn restore_backup(zip_path: String) -> std::result::Result<(), String> {
    let zip = PathBuf::from(&zip_path);
    if !zip.is_file() {
        return Err("Backup archive not found.".to_string());
    }
    let root = resolve_root();
    let data_root = resolve_data_root(&root);
    let title_dir = data_root.join("data").join(TITLE_ID);
    fs::create_dir_all(&title_dir).map_err(|e| e.to_string())?;

    let script = format!(
        "Expand-Archive -LiteralPath {} -DestinationPath {} -Force",
        ps_quote(&zip.to_string_lossy()),
        ps_quote(&title_dir.to_string_lossy())
    );
    let out = hidden_cmd("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(())
}

#[tauri::command]
fn delete_backup(zip_path: String) -> std::result::Result<(), String> {
    let zip = PathBuf::from(&zip_path);
    let backups_dir = resolve_data_root(&resolve_root()).join("save-backups");
    let canonical_zip = fs::canonicalize(&zip).map_err(|e| e.to_string())?;
    let canonical_dir = fs::canonicalize(&backups_dir).map_err(|e| e.to_string())?;
    if !canonical_zip.starts_with(&canonical_dir) {
        return Err("Refusing to delete file outside save-backups folder.".to_string());
    }
    fs::remove_file(&canonical_zip).map_err(|e| e.to_string())
}

#[tauri::command]
fn migrate_from_runner(source_dir: String) -> std::result::Result<Vec<String>, String> {
    let src = PathBuf::from(source_dir.trim().trim_matches('"'));
    if !src.is_dir() {
        return Err(format!("Source folder not found: {}", src.display()));
    }
    let root = resolve_root();
    let runtime_dir = resolve_runtime_dir(&root);
    let dest_data = resolve_data_root(&root).join("data");
    fs::create_dir_all(&dest_data).map_err(|e| e.to_string())?;

    let mut actions = Vec::new();
    let old_game_path = src.join("game-path.txt");
    if old_game_path.is_file() {
        let _ = fs::copy(&old_game_path, root.join("game-path.txt"));
        actions.push("Copied game-path.txt".to_string());
    }

    let src_roots = [src.clone(), src.join("runtime-z13")];
    for sr in &src_roots {
        if !sr.is_dir() {
            continue;
        }
        for sub in ["D3D12", "d3d12", "fsr", "xess", "sdl3"] {
            let s = sr.join(sub);
            let d = runtime_dir.join(sub);
            if s.is_dir() && !d.exists() {
                let script = format!(
                    "Copy-Item -LiteralPath {} -Destination {} -Recurse -Force",
                    ps_quote(&s.to_string_lossy()),
                    ps_quote(&d.to_string_lossy())
                );
                let out = hidden_cmd("powershell.exe")
                    .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                    .output();
                if out.map(|o| o.status.success()).unwrap_or(false) {
                    actions.push(format!("Copied runtime folder: {sub}"));
                }
            }
        }
        let sdl_src = sr.join("SDL3.dll");
        let sdl_dst = runtime_dir.join("SDL3.dll");
        if sdl_src.is_file() && !sdl_dst.exists() && fs::copy(&sdl_src, &sdl_dst).is_ok() {
            actions.push("Copied SDL3.dll".to_string());
        }
    }

    // Smart shader-replace copy: accepts the folder itself, a root build folder, runtime-z13, or a nested shader-replace\shader-replace folder
    let shader_dst = runtime_dir.join("shader-replace");
    let count_dxil = |p: &Path| -> usize {
        if !p.is_dir() {
            return 0;
        }
        fs::read_dir(p)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|ext| ext.eq_ignore_ascii_case("dxil")))
            .count()
    };
    if count_dxil(&shader_dst) == 0 {
        let candidates = [
            src.clone(),
            src.join("shader-replace"),
            src.join("runtime-z13").join("shader-replace"),
            src.join("shader-replace").join("shader-replace"),
        ];
        if let Some(found) = candidates.into_iter().find(|c| count_dxil(c) > 0) {
            let _ = fs::create_dir_all(&shader_dst);
            let script = format!(
                "Copy-Item -Path {} -Destination {} -Recurse -Force",
                ps_quote(&found.join("*").to_string_lossy()),
                ps_quote(&shader_dst.to_string_lossy())
            );
            let out = hidden_cmd("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                .output();
            if out.map(|o| o.status.success()).unwrap_or(false) {
                let copied = count_dxil(&shader_dst);
                actions.push(format!("Copied {copied} .dxil shaders into shader-replace"));
            }
        }
    }

    // Check either <src>/data or <src>/7952987A directly
    let data_candidate = if src.join("data").is_dir() {
        Some(src.join("data"))
    } else if src.join(TITLE_ID).is_dir() {
        Some(src.clone())
    } else {
        None
    };

    if let Some(src_data) = data_candidate {
        let script = format!(
            "Copy-Item -Path {} -Destination {} -Recurse -Force",
            ps_quote(&src_data.join("*").to_string_lossy()),
            ps_quote(&dest_data.to_string_lossy())
        );
        let out = hidden_cmd("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .output();
        if out.map(|o| o.status.success()).unwrap_or(false) {
            actions.push(format!("Copied saves & profiles from {}", src_data.display()));
        }
    }

    if actions.is_empty() {
        actions.push("Nothing new to migrate (existing folders already present).".to_string());
    }
    Ok(actions)
}

#[tauri::command]
fn get_benchmarks() -> Vec<BenchEntry> {
    list_benchmarks_internal(&resolve_root())
}

#[tauri::command]
fn set_game_path(path: String) -> std::result::Result<(), String> {
    let clean = path.trim().trim_matches('"');
    if clean.is_empty() {
        return Err("Game path cannot be empty.".to_string());
    }
    if resolve_game_exe(clean).is_none() {
        return Err("Could not find MicrosoftGame.Config executable in that folder.".to_string());
    }
    let root = resolve_root();
    fs::write(root.join("game-path.txt"), clean).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_resolution(resolution: String) -> std::result::Result<(), String> {
    let clean = resolution.trim();
    if !clean.contains('x') {
        return Err("Resolution must look like 1920x1080.".to_string());
    }
    let root = resolve_root();
    fs::write(root.join("resolution.txt"), clean).map_err(|e| e.to_string())
}

#[tauri::command]
fn read_profile_ini(console: String) -> Vec<IniEntry> {
    let console = if console == "series-x" { "series-x" } else { "series-s" };
    let root = resolve_root();
    let title_dir = resolve_data_root(&root).join("data").join(TITLE_ID);
    let mut target = title_dir.join(format!("settings-{console}.ini"));
    if !target.is_file() {
        target = root.join("presets").join(format!("settings-{console}.ini"));
    }
    parse_ini_file(&target)
}

#[tauri::command]
fn read_default_profile_ini(console: String) -> Vec<IniEntry> {
    let console = if console == "series-x" { "series-x" } else { "series-s" };
    let root = resolve_root();
    let target = root.join("presets").join(format!("settings-{console}.ini"));
    parse_ini_file(&target)
}

#[tauri::command]
fn reset_profile_ini_keys(console: String, keys: Vec<String>) -> std::result::Result<Vec<IniEntry>, String> {
    let console = if console == "series-x" { "series-x" } else { "series-s" };
    let root = resolve_root();
    let defaults = parse_ini_file(&root.join("presets").join(format!("settings-{console}.ini")));
    for k in keys {
        if let Some(def) = defaults.iter().find(|e| e.key == k) {
            save_profile_ini_key(console.to_string(), def.key.clone(), def.value.clone())?;
        }
    }
    Ok(read_profile_ini(console.to_string()))
}

fn parse_ini_file(target: &Path) -> Vec<IniEntry> {
    let Ok(text) = fs::read_to_string(target) else {
        return Vec::new();
    };
    let mut section = String::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with(';') {
            continue;
        }
        if t.starts_with('[') && t.ends_with(']') {
            section = t[1..t.len() - 1].to_string();
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            out.push(IniEntry {
                section: section.clone(),
                key: k.trim().to_string(),
                value: v.trim().to_string(),
            });
        }
    }
    out
}

#[tauri::command]
fn save_profile_ini_key(console: String, key: String, value: String) -> std::result::Result<(), String> {
    let console = if console == "series-x" { "series-x" } else { "series-s" };
    let root = resolve_root();
    let title_dir = resolve_data_root(&root).join("data").join(TITLE_ID);
    fs::create_dir_all(&title_dir).map_err(|e| e.to_string())?;
    let target = title_dir.join(format!("settings-{console}.ini"));
    if !target.is_file() {
        let preset = root.join("presets").join(format!("settings-{console}.ini"));
        if preset.is_file() {
            fs::copy(&preset, &target).map_err(|e| e.to_string())?;
        }
    }
    let content = fs::read_to_string(&target).map_err(|e| e.to_string())?;
    let mut replaced = false;
    let mut lines: Vec<String> = content
        .lines()
        .map(|line| {
            if let Some((k, _)) = line.split_once('=') {
                if k.trim() == key.trim() {
                    replaced = true;
                    return format!("{} = {}", key.trim(), value.trim());
                }
            }
            line.to_string()
        })
        .collect();
    if !replaced {
        lines.push(format!("{} = {}", key.trim(), value.trim()));
    }
    fs::write(&target, lines.join("\r\n") + "\r\n").map_err(|e| e.to_string())
}

#[tauri::command]
fn open_folder(kind: String) -> std::result::Result<(), String> {
    let root = resolve_root();
    let data_root = resolve_data_root(&root);
    let target = match kind.as_str() {
        "root" => root,
        "runtime" => resolve_runtime_dir(&root),
        "data" => data_root.join("data").join(TITLE_ID),
        "saves" => data_root.join("data").join(TITLE_ID).join("saves"),
        "backups" => data_root.join("save-backups"),
        "logs" => data_root.join("logs"),
        "ini-s" => data_root.join("data").join(TITLE_ID).join("settings-series-s.ini"),
        "ini-x" => data_root.join("data").join(TITLE_ID).join("settings-series-x.ini"),
        "secpol" => {
            hidden_cmd("secpol.msc").spawn().map_err(|e| e.to_string())?;
            return Ok(());
        }
        _ => return Err("Unknown folder kind.".to_string()),
    };
    if kind != "ini-s" && kind != "ini-x" {
        let _ = fs::create_dir_all(&target);
    }
    Command::new("explorer.exe")
        .arg(&target)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn check_latest_release() -> std::result::Result<ReleaseInfo, String> {
    let script = format!(
        "$r = Invoke-RestMethod -Uri 'https://api.github.com/repos/{REPO_SLUG}/releases/latest' -Headers @{{ 'User-Agent' = 'vodka-strix-launcher' }}; \
         $cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name; \
         $variant = if ($cpu -match 'AI MAX|AI 3\\d\\d|9\\d{{3}}X') {{ 'znver5' }} else {{ 'x86_64-v3' }}; \
         $asset = $r.assets | Where-Object {{ $_.name -like \"*-$variant.zip\" }} | Select-Object -First 1; \
         [PSCustomObject]@{{ tag = $r.tag_name; name = $r.name; url = $r.html_url; publishedAt = $r.published_at; assetName = if ($asset) {{ $asset.name }} else {{ $null }}; variant = $variant }} | ConvertTo-Json -Compress"
    );
    let out = hidden_cmd("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    Ok(ReleaseInfo {
        tag: val["tag"].as_str().unwrap_or("").to_string(),
        name: val["name"].as_str().unwrap_or("").to_string(),
        url: val["url"].as_str().unwrap_or("").to_string(),
        published_at: val["publishedAt"].as_str().unwrap_or("").to_string(),
        asset_name: val["assetName"].as_str().map(|s| s.to_string()),
        variant: val["variant"].as_str().unwrap_or("x86_64-v3").to_string(),
    })
}

#[tauri::command]
fn window_minimize(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.minimize();
    }
}

#[tauri::command]
fn window_toggle_maximize(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if w.is_maximized().unwrap_or(false) {
            let _ = w.unmaximize();
        } else {
            let _ = w.maximize();
        }
    }
}

#[tauri::command]
fn window_close(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.close();
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            get_dashboard,
            launch_game,
            prepare_shaders,
            stop_active_task,
            verify_runtimes,
            get_saves_overview,
            backup_saves,
            restore_backup,
            delete_backup,
            migrate_from_runner,
            get_benchmarks,
            set_game_path,
            set_resolution,
            read_profile_ini,
            read_default_profile_ini,
            reset_profile_ini_keys,
            save_profile_ini_key,
            open_folder,
            check_latest_release,
            window_minimize,
            window_toggle_maximize,
            window_close,
        ])
        .run(tauri::generate_context!())
        .expect("error while running vodka-strix launcher");
}
