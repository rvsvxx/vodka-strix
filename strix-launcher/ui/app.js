const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const dialogOpen = window.__TAURI__.dialog?.open;

let currentTab = 'settings';
let currentSub = 'graphics';
let currentConsole = 'series-s';
let showChangedOnly = false;
let searchText = '';

let dashboard = null;
let iniValues = {};
let iniDefaults = {};
let rawEntries = [];
let logCount = 0;

// Only real settings backed by presets/settings-*.ini or resolution.txt
const SETTING_SCHEMA = {
  graphics: [
    {
      title: 'Image quality',
      items: [
        { key: 'upscaler', label: 'Upscaling', type: 'stepper', options: ['fsr', 'xess', 'off'], labels: { fsr: 'FSR', xess: 'XeSS', off: 'Off' }, help: 'Select the upscaler written to settings.ini. F10 stays unlocked in game.' },
        { key: 'upscaler_mode', label: 'Upscaling mode', type: 'stepper', options: ['ultra_performance', 'performance', 'balanced', 'quality', 'native'], labels: { ultra_performance: 'Ultra Perf', performance: 'Performance', balanced: 'Balanced', quality: 'Quality', native: 'Native' }, help: 'Lower internal resolution improves FPS on RDNA 3.5 UMA.' },
        { key: 'upscaler_sharpening', label: 'Sharpness', type: 'slider', min: 0, max: 1, step: 0.05, fmt: v => Number(v).toFixed(2), help: 'Post-upscale sharpening strength (0.0 to 1.0).' },
      ],
    },
    {
      title: 'Frame generation & latency',
      items: [
        { key: 'frame_generation', label: 'Frame generation', type: 'stepper', options: ['off', '2x'], labels: { off: 'Off', '2x': '2x' }, help: 'Enables 2x frame generation for smoother motion.' },
        { key: 'frame_generator', label: 'Frame generation type', type: 'stepper', options: ['xess', 'fsr'], labels: { xess: 'XeSS', fsr: 'FSR' }, help: 'XeSS FG reduces vehicle shadow trailing compared to FSR FG.' },
        { key: 'anti_lag', label: 'AMD Anti-Lag', type: 'toggle', help: 'Recommended On for lower input latency on Radeon 8060S.' },
      ],
    },
    {
      title: 'Detail & density',
      items: [
        { key: 'draw_scale', label: 'Draw distance', type: 'slider', min: 50, max: 100, step: 5, suffix: '%', help: 'Keep at 50% or higher to prevent close-range NPC pop-in.' },
        { key: 'crowd_density', label: 'Pedestrian density', type: 'slider', min: 0, max: 100, step: 5, suffix: '%', help: 'Lowers CPU and memory pressure in busy streets.' },
        { key: 'traffic_density', label: 'Traffic density', type: 'slider', min: 0, max: 100, step: 5, suffix: '%', help: 'Controls vehicle count on roads.' },
        { key: 'lod_scale', label: 'LOD scale', type: 'slider', min: 0.5, max: 1.5, step: 0.05, fmt: v => Number(v).toFixed(2), help: 'Keep at 0.5 or higher to avoid harsh pop-in.' },
        { key: 'grass_lod', label: 'Grass LOD', type: 'slider', min: 0.25, max: 1, step: 0.05, fmt: v => Number(v).toFixed(2), help: 'Controls foliage detail distance.' },
        { key: 'texture_streaming_quality', label: 'Texture streaming', type: 'stepper', options: ['low', 'medium', 'high'], labels: { low: 'Low', medium: 'Medium', high: 'High' }, help: 'Controls streaming memory footprint for textures.' },
      ],
    },
    {
      title: 'Effects',
      items: [
        { key: 'motion_blur', label: 'Motion blur', type: 'toggle', help: 'Camera and object motion blur.' },
        { key: 'depth_of_field', label: 'Depth of field', type: 'toggle', help: 'Cinematic focus blur during cutscenes and aiming.' },
        { key: 'vignette', label: 'Vignette', type: 'toggle', help: 'Keep On to preserve combat screen indicators.' },
        { key: 'aim_vignette', label: 'Aim & speed vignette', type: 'toggle', help: 'Subtle edge darkening when aiming or driving fast.' },
        { key: 'dark_edges', label: 'Dark screen edges', type: 'toggle', help: 'Keep On for the yellow combat threat indicator.' },
        { key: 'heat_haze', label: 'Heat haze', type: 'toggle', help: 'Off by default in vodka-strix for cleaner performance.' },
      ],
    },
    {
      title: 'Lighting, shadows & world',
      items: [
        { key: 'lighting_quality', label: 'Lighting quality', type: 'stepper', options: ['low', 'medium', 'high'], labels: { low: 'Low', medium: 'Medium', high: 'High' }, help: 'Overall scene lighting budget.' },
        { key: 'directional_shadow_quality', label: 'Directional shadows', type: 'stepper', options: ['low', 'medium', 'high'], labels: { low: 'Low', medium: 'Medium', high: 'High' }, help: 'Sun and moon shadow resolution.' },
        { key: 'local_shadow_quality', label: 'Local shadows', type: 'stepper', options: ['low', 'medium', 'high'], labels: { low: 'Low', medium: 'Medium', high: 'High' }, help: 'Headlights, streetlamps, and interior shadow quality.' },
        { key: 'rt_directional_shadows', label: 'RT directional shadows', type: 'stepper', options: ['default', 'low', 'medium'], labels: { default: 'Default', low: 'Low', medium: 'Medium' }, help: 'Leave at Default or Low to avoid shadow flicker.' },
        { key: 'rt_local_shadows', label: 'RT local shadows', type: 'stepper', options: ['default', 'low', 'medium'], labels: { default: 'Default', low: 'Low', medium: 'Medium' }, help: 'Leave at Default or Low to avoid black shadow artifacts.' },
        { key: 'volumetrics_quality', label: 'Volumetrics', type: 'stepper', options: ['low', 'medium', 'high'], labels: { low: 'Low', medium: 'Medium', high: 'High' }, help: 'Fog, haze, and atmospheric light shafts.' },
        { key: 'reflection_quality', label: 'Reflections', type: 'stepper', options: ['default', 'low', 'medium'], labels: { default: 'Default', low: 'Low', medium: 'Medium' }, help: 'World reflection detail.' },
        { key: 'water_quality', label: 'Water quality', type: 'stepper', options: ['low', 'medium', 'high'], labels: { low: 'Low', medium: 'Medium', high: 'High' }, help: 'Ocean and pool shading quality.' },
      ],
    },
  ],
  display: [
    {
      title: 'Screen',
      items: [
        { key: '__resolution', label: 'Resolution', type: 'stepper', options: ['1280x720', '1600x900', '1920x1080', '2560x1440', '2560x1600'], help: 'Written to resolution.txt and passed as LARP_RESOLUTION.' },
        { key: 'frame_rate', label: 'Frame rate limit', type: 'stepper', options: ['30', '40', '45', '60', '90', '120'], help: 'Target FPS cap stored in the active console profile INI.' },
        { key: 'first_person', label: 'First-person mode', type: 'toggle', help: 'Toggle first-person camera preference in settings.ini.' },
      ],
    },
    {
      title: 'Managed by vodka-strix launcher',
      items: [
        { key: '__ro_vsync', label: 'VSync', type: 'readonly', value: 'Off (LARP_VSYNC=0)', help: 'Disabled by vodka-strix launch defaults to reduce latency.' },
        { key: '__ro_pace', label: 'Even frame pacing', type: 'readonly', value: 'Off (low latency)', help: 'Uses Anti-Lag instead of even pacing for snappier controls.' },
        { key: '__ro_f10', label: 'F10 upscaler menu', type: 'readonly', value: 'Unlocked', help: 'LARP_UPSCALER and LARP_UPSCALER_SCALE are never locked.' },
        { key: '__ro_ahead', label: 'Submit-ahead queue', type: 'readonly', dynamic: () => currentConsole === 'series-x' ? '0 (Series X)' : '1 (Series S)', help: 'Proven per-console invariant for RDNA 3.5 UMA.' },
      ],
    },
  ],
};

function $(id) {
  return document.getElementById(id);
}

function fmtBytes(b) {
  if (!b) return '0 B';
  if (b < 1024) return `${b} B`;
  if (b < 1048576) return `${(b / 1024).toFixed(1)} KB`;
  return `${(b / 1048576).toFixed(2)} MB`;
}

function fmtTime(epoch) {
  if (!epoch) return '—';
  return new Date(epoch * 1000).toLocaleString(undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
}

let toastTimer = null;
function showToast(msg, isError = false) {
  const el = $('toast');
  el.textContent = msg;
  el.classList.toggle('error', isError);
  el.classList.remove('hidden');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.add('hidden'), 3200);
}

function setHelp(title, body) {
  $('helpTitle').textContent = title;
  $('helpBody').textContent = body;
}

function setBusy(active, label) {
  $('statusDot').classList.toggle('busy', active);
  $('statusText').textContent = active ? label : 'Idle';
  $('dockState').textContent = active ? label : 'Ready to play';
  $('dockStopBtn').classList.toggle('hidden', !active);
  $('drawerStopBtn').classList.toggle('hidden', !active);
}

function appendLog(source, text) {
  const body = $('consoleBody');
  const div = document.createElement('div');
  div.className = `log-line ${source}`;
  div.textContent = text;
  body.appendChild(div);
  logCount += 1;
  if (body.children.length > 500) body.removeChild(body.firstChild);
  $('logCount').textContent = `${logCount} lines`;
  body.scrollTop = body.scrollHeight;
}

function openDrawer() {
  $('consoleDrawer').classList.remove('collapsed');
  $('consoleChevron').innerHTML = '&#9660;';
}

function updateDockSummary() {
  const cLabel = currentConsole === 'series-x' ? 'Series X' : 'Series S';
  const res = dashboard?.resolution || '1920x1080';
  const up = (iniValues.upscaler || 'fsr').toUpperCase();
  const mode = (iniValues.upscaler_mode || 'performance').replace('_', ' ');
  const fg = iniValues.frame_generation === '2x' ? ` · ${(iniValues.frame_generator || 'xess').toUpperCase()} 2x` : '';
  $('dockSummary').textContent = `${cLabel}, ${res}, ${up} ${mode}${fg}`;
}

function countChanged() {
  let n = 0;
  for (const [k, v] of Object.entries(iniValues)) {
    if (iniDefaults[k] !== undefined && String(iniDefaults[k]) !== String(v)) n += 1;
  }
  $('changedCount').textContent = String(n);
}

function parseNumeric(val, fallback) {
  const cleaned = String(val ?? '').replace('%', '').trim();
  const num = parseFloat(cleaned);
  return Number.isFinite(num) ? num : fallback;
}

async function saveKey(key, value) {
  try {
    if (key === '__resolution') {
      await invoke('set_resolution', { resolution: value });
      if (dashboard) dashboard.resolution = value;
      updateDockSummary();
      renderSettings();
      showToast(`Resolution set to ${value}`);
      return;
    }
    await invoke('save_profile_ini_key', { console: currentConsole, key, value: String(value) });
    iniValues[key] = String(value);
    const match = rawEntries.find(e => e.key === key);
    if (match) match.value = String(value);
    countChanged();
    updateDockSummary();
    renderSettings();
  } catch (err) {
    showToast(String(err), true);
  }
}

function renderSettings() {
  const isLauncher = currentSub === 'launcher';
  const isProfiles = currentSub === 'profiles';
  $('settingsBanner').classList.toggle('hidden', isLauncher || isProfiles);
  $('settingsGroups').classList.toggle('hidden', isLauncher || isProfiles);
  $('launcherPane').classList.toggle('hidden', !isLauncher);
  $('profilesPane').classList.toggle('hidden', !isProfiles);

  document.querySelectorAll('.sub-tab').forEach(b => b.classList.toggle('active', b.dataset.sub === currentSub));
  document.querySelectorAll('[data-console]').forEach(b => b.classList.toggle('active', b.dataset.console === currentConsole));

  if (isProfiles) {
    $('rawProfileName').textContent = `settings-${currentConsole}.ini`;
    renderRawIni();
    return;
  }
  if (isLauncher) return;

  const groups = SETTING_SCHEMA[currentSub] || [];
  const wrap = $('settingsGroups');
  wrap.innerHTML = '';
  const q = searchText.trim().toLowerCase();

  for (const grp of groups) {
    const visible = grp.items.filter(item => {
      if (q && !item.label.toLowerCase().includes(q) && !item.key.toLowerCase().includes(q)) return false;
      if (showChangedOnly) {
        if (item.type === 'readonly' || item.key === '__resolution') return false;
        const cur = iniValues[item.key];
        const def = iniDefaults[item.key];
        if (def === undefined || String(cur) === String(def)) return false;
      }
      return true;
    });
    if (!visible.length) continue;

    const title = document.createElement('div');
    title.className = 'group-title';
    title.textContent = grp.title;
    wrap.appendChild(title);

    for (const item of visible) {
      const row = document.createElement('div');
      row.className = 'setting-row';
      row.addEventListener('mouseenter', () => setHelp(item.label, item.help));

      const isMod = item.type !== 'readonly' && item.key !== '__resolution'
        && iniDefaults[item.key] !== undefined && String(iniValues[item.key]) !== String(iniDefaults[item.key]);

      const lbl = document.createElement('div');
      lbl.className = 's-label';
      lbl.innerHTML = `<span>${item.label}</span>${isMod ? '<i class="mod-dot" title="Modified from preset"></i>' : ''}`;
      row.appendChild(lbl);

      const ctrl = document.createElement('div');
      ctrl.className = 's-ctrl';

      if (item.type === 'readonly') {
        const b = document.createElement('span');
        b.className = 'ro-badge';
        b.textContent = item.dynamic ? item.dynamic() : item.value;
        ctrl.appendChild(b);
      } else if (item.type === 'toggle') {
        const on = String(iniValues[item.key] || 'off').toLowerCase() === 'on';
        const btn = document.createElement('button');
        btn.className = `toggle ${on ? 'on' : ''}`;
        btn.addEventListener('click', () => saveKey(item.key, on ? 'off' : 'on'));
        ctrl.appendChild(btn);
      } else if (item.type === 'stepper') {
        const cur = item.key === '__resolution'
          ? (dashboard?.resolution || '1920x1080')
          : String(iniValues[item.key] ?? item.options[0]);
        let idx = item.options.indexOf(cur);
        if (idx < 0) idx = 0;

        const stepper = document.createElement('div');
        stepper.className = 'stepper';
        const prev = document.createElement('button');
        prev.className = 'step-btn';
        prev.textContent = '‹';
        prev.addEventListener('click', () => {
          const next = (idx - 1 + item.options.length) % item.options.length;
          saveKey(item.key, item.options[next]);
        });

        const mid = document.createElement('div');
        mid.className = 'step-mid';
        const disp = item.labels?.[cur] || cur;
        const ticks = item.options.map((_, i) => `<i class="${i === idx ? 'on' : ''}"></i>`).join('');
        mid.innerHTML = `<span class="step-val">${disp}</span><div class="step-ticks">${ticks}</div>`;

        const nextBtn = document.createElement('button');
        nextBtn.className = 'step-btn';
        nextBtn.textContent = '›';
        nextBtn.addEventListener('click', () => {
          const next = (idx + 1) % item.options.length;
          saveKey(item.key, item.options[next]);
        });

        stepper.append(prev, mid, nextBtn);
        ctrl.appendChild(stepper);
      } else if (item.type === 'slider') {
        const sw = document.createElement('div');
        sw.className = 'slider-wrap';
        const range = document.createElement('input');
        range.type = 'range';
        range.className = 'slider';
        range.min = item.min;
        range.max = item.max;
        range.step = item.step;
        const valNum = parseNumeric(iniValues[item.key], item.min);
        range.value = valNum;

        const readout = document.createElement('span');
        readout.className = 'slider-val';
        const fmt = v => item.fmt ? item.fmt(v) : `${v}${item.suffix || ''}`;
        readout.textContent = fmt(valNum);

        range.addEventListener('input', () => {
          readout.textContent = fmt(range.value);
        });
        range.addEventListener('change', () => {
          const outVal = item.suffix ? `${range.value}${item.suffix}` : String(range.value);
          saveKey(item.key, outVal);
        });

        sw.append(range, readout);
        ctrl.appendChild(sw);
      }

      row.appendChild(ctrl);
      wrap.appendChild(row);
    }
  }

  if (!wrap.children.length) {
    wrap.innerHTML = '<div class="muted" style="padding:18px 12px;">No matching settings in this section.</div>';
  }
}

function iniOptionsFor(key, curVal) {
  const k = key.toLowerCase();
  const v = String(curVal ?? '').trim().toLowerCase();
  const map = {
    frame_rate: ['30', '40', '45', '60', '72', '90', '120', '144', '0'],
    upscaler: ['fsr', 'xess', 'off'],
    upscaler_mode: ['ultra_performance', 'performance', 'balanced', 'quality', 'native'],
    upscaler_sharpening: ['0', '0.1', '0.2', '0.3', '0.4', '0.5', '0.6', '0.7', '0.8', '0.9', '1'],
    frame_generation: ['off', '2x'],
    frame_generator: ['fsr', 'xess'],
    crowd_density: ['0%', '25%', '50%', '75%', '100%'],
    traffic_density: ['0%', '25%', '50%', '75%', '100%'],
    draw_scale: ['50%', '60%', '70%', '80%', '90%', '100%'],
    small_cull_threshold: ['0', '1', '2', '4', '6', '8'],
    lod_scale: ['0.5', '0.75', '1', '1.25', '1.5'],
    grass_lod: ['0.25', '0.5', '0.75', '1'],
    decoration_resolution_shift: ['0', '1', '2'],
    max_tex_upgrades_per_frame: ['1', '2', '4', '8'],
    directional_screen_space_shadow_quality: ['0', '1', '2'],
    world_height_shadow_quality: ['0', '1', '2'],
    ssro_sample_count: ['0', '1', '2', '4', '8'],
    water_reflection_res_x: ['128', '256', '512', '1024'],
    water_reflection_res_y: ['64', '128', '256', '512'],
    lens_flares_screen_res_div_exponent: ['0', '1', '2', '3', '4'],
    vehicle_hd_count: ['0', '4', '8', '16', '32'],
    motion_blur_limit: ['0', '16', '32', '64'],
    motion_blur_scale: ['0', '1', '2', '4'],
  };
  let opts;
  if (map[k]) {
    opts = [...map[k]];
  } else if (k.startsWith('tex_lod_scale_')) {
    opts = ['0.25', '0.5', '0.75', '1', '2', '4', '8'];
  } else if (v === 'on' || v === 'off' || k.endsWith('_enabled') || ['reflex', 'anti_lag', 'first_person', 'motion_blur', 'depth_of_field', 'vignette', 'aim_vignette', 'dark_edges', 'heat_haze', 'shadow_long_shadows', 'shadow_particle_shadows', 'shadow_alpha_tinted_shadows', 'volumetrics_raymarch_resolution_unclamped', 'water_reflection_ssr', 'map_msaa'].includes(k)) {
    opts = ['off', 'on'];
  } else if (k.includes('quality') || k === 'tessellation' || k === 'alpha_transmission' || k === 'shadow_soft_shadows' || k === 'hair_gpu_memory_budget') {
    opts = ['default', 'low', 'medium', 'high'];
  } else if (/^\d+(\.\d+)?$/.test(v)) {
    opts = ['0', '0.25', '0.5', '1', '2', '4', '8'];
  } else {
    opts = ['default', 'off', 'on', 'low', 'medium', 'high'];
  }
  if (curVal !== undefined && curVal !== '' && !opts.includes(String(curVal))) {
    opts.unshift(String(curVal));
  }
  return opts;
}

function renderRawIni() {
  const grid = $('rawIniGrid');
  grid.innerHTML = '';
  const q = searchText.trim().toLowerCase();
  const list = rawEntries.filter(e => !q || e.key.toLowerCase().includes(q) || e.value.toLowerCase().includes(q));
  for (const e of list) {
    const row = document.createElement('div');
    row.className = 'raw-row';
    const keySpan = document.createElement('span');
    keySpan.className = 'raw-key';
    keySpan.title = `[${e.section}] ${e.key}`;
    keySpan.textContent = e.key;
    const sel = document.createElement('select');
    sel.className = 'raw-val';
    for (const optVal of iniOptionsFor(e.key, e.value)) {
      const opt = document.createElement('option');
      opt.value = optVal;
      opt.textContent = optVal;
      if (String(optVal) === String(e.value)) opt.selected = true;
      sel.appendChild(opt);
    }
    sel.addEventListener('change', ev => saveKey(e.key, ev.target.value));
    row.append(keySpan, sel);
    grid.appendChild(row);
  }
}

async function loadProfile() {
  try {
    const [cur, defs] = await Promise.all([
      invoke('read_profile_ini', { console: currentConsole }),
      invoke('read_default_profile_ini', { console: currentConsole }),
    ]);
    rawEntries = cur;
    iniValues = Object.fromEntries(cur.map(e => [e.key, e.value]));
    iniDefaults = Object.fromEntries(defs.map(e => [e.key, e.value]));
    countChanged();
    updateDockSummary();
    renderSettings();
  } catch (err) {
    showToast(String(err), true);
  }
}

async function refreshDashboard() {
  try {
    dashboard = await invoke('get_dashboard');
    const readyCount = dashboard.runtimes.filter(r => r.present).length;

    $('gpuHeadline').textContent = `Tuned for ${dashboard.gpuName}`;
    $('insRam').textContent = `${dashboard.largePages.ramGib} GB RAM`;
    $('insRuntimes').textContent = `Runtimes ${readyCount}/${dashboard.runtimes.length}`;
    $('insRuntimeBar').style.width = `${Math.round((readyCount / Math.max(1, dashboard.runtimes.length)) * 100)}%`;
    $('insLargePages').textContent = dashboard.largePages.assigned ? 'Large Pages: On' : 'Large Pages: Off';
    $('toolLargePagesDesc').textContent = `Status: ${dashboard.largePages.state} (${dashboard.largePages.ramGib} GB RAM detected).`;
    $('settingGamePath').value = dashboard.gamePath || '';

    const pills = $('toolRuntimePills');
    pills.innerHTML = '';
    for (const r of dashboard.runtimes) {
      const span = document.createElement('span');
      span.className = `badge ${r.present ? 'ok' : 'warn'}`;
      span.textContent = r.name;
      span.title = `${r.detail} (${r.path})`;
      pills.appendChild(span);
    }

    setBusy(Boolean(dashboard.activeTask), dashboard.activeTask || 'Ready to play');
    updateDockSummary();
  } catch (err) {
    showToast(String(err), true);
  }
}

async function refreshSaves() {
  try {
    const s = await invoke('get_saves_overview');
    $('savesPathHint').textContent = s.savesDir;
    $('savesTotalBadge').textContent = fmtBytes(s.totalSaveBytes);

    const list = $('savesList');
    list.innerHTML = s.entries.length ? '' : '<div class="muted">No save files found yet.</div>';
    for (const e of s.entries) {
      const row = document.createElement('div');
      row.className = 'list-item';
      row.innerHTML = `<div><div class="list-title">${e.name}</div><div class="list-sub">${e.kind} · ${fmtBytes(e.sizeBytes)} · ${fmtTime(e.modifiedEpoch)}</div></div><span class="badge">${e.kind}</span>`;
      list.appendChild(row);
    }

    const blist = $('backupsList');
    blist.innerHTML = s.backups.length ? '' : '<div class="muted">No ZIP backups yet.</div>';
    for (const b of s.backups) {
      const row = document.createElement('div');
      row.className = 'list-item';
      row.innerHTML = `<div><div class="list-title">${b.name}</div><div class="list-sub">${fmtBytes(b.sizeBytes)} · ${fmtTime(b.modifiedEpoch)}</div></div><div class="head-actions"><button class="btn-soft" data-r="1">Restore</button><button class="btn-soft danger" data-d="1">Delete</button></div>`;
      row.querySelector('[data-r]').addEventListener('click', async () => {
        try {
          await invoke('restore_backup', { zipPath: b.path });
          showToast(`Restored ${b.name}`);
          refreshSaves();
          loadProfile();
        } catch (e) { showToast(String(e), true); }
      });
      row.querySelector('[data-d]').addEventListener('click', async () => {
        try {
          await invoke('delete_backup', { zipPath: b.path });
          showToast(`Deleted ${b.name}`);
          refreshSaves();
        } catch (e) { showToast(String(e), true); }
      });
      blist.appendChild(row);
    }
  } catch (err) {
    showToast(String(err), true);
  }
}

async function refreshBenchmarks() {
  try {
    const rows = await invoke('get_benchmarks');
    const chart = $('benchChart');
    const tbody = $('benchTableBody');
    chart.innerHTML = '';
    tbody.innerHTML = '';

    if (!rows.length) {
      chart.innerHTML = '<div class="muted">No frametime CSV logs found yet.</div>';
      tbody.innerHTML = '<tr><td colspan="8" class="muted">Run a benchmark to populate results.</td></tr>';
      return;
    }

    const recent = rows.slice(0, 12).reverse();
    const maxFps = Math.max(40, ...recent.map(r => r.gameplayMeanFps || r.meanFps));
    for (const r of recent) {
      const fps = r.gameplayMeanFps || r.meanFps;
      const pct = Math.max(10, Math.round((fps / maxFps) * 94));
      const col = document.createElement('div');
      col.className = 'bar-col';
      col.innerHTML = `<span class="bar-val">${fps.toFixed(1)}</span><div class="bar-fill ${r.console === 'series-x' ? 'x' : ''}" style="height:${pct}%"></div><span class="bar-lbl">${r.console === 'series-x' ? 'SX' : 'SS'}</span>`;
      col.title = `${r.fileName} — Mean ${r.meanFps.toFixed(1)} FPS`;
      chart.appendChild(col);
    }

    for (const r of rows) {
      const tr = document.createElement('tr');
      tr.innerHTML = `<td>${r.fileName}</td><td>${r.console === 'series-x' ? 'Series X' : 'Series S'}</td><td><b>${r.meanFps.toFixed(1)}</b></td><td>${r.medianFps.toFixed(1)}</td><td>${r.p99Fps.toFixed(1)}</td><td>${r.p999Fps.toFixed(1)}</td><td>${r.gameplayMeanFps ? r.gameplayMeanFps.toFixed(1) : '—'}</td><td>${r.maxMs.toFixed(1)}</td>`;
      tbody.appendChild(tr);
    }
  } catch (err) {
    showToast(String(err), true);
  }
}

function switchTab(tab) {
  currentTab = tab;
  document.querySelectorAll('.main-tab').forEach(b => b.classList.toggle('active', b.dataset.tab === tab));
  document.querySelectorAll('.tab-view').forEach(v => v.classList.toggle('active', v.id === `view-${tab}`));
  if (tab === 'saves') refreshSaves();
  if (tab === 'benchmarks') refreshBenchmarks();
}

async function runLaunch(consoleName, benchmark = false, cardTimes = false) {
  openDrawer();
  try {
    await invoke('launch_game', { console: consoleName, benchmark, cardTimes });
  } catch (err) {
    showToast(String(err), true);
    appendLog('stderr', String(err));
  }
}

async function checkRelease() {
  $('toolReleaseDesc').textContent = 'Checking GitHub...';
  try {
    const r = await invoke('check_latest_release');
    $('toolReleaseDesc').textContent = `Latest: ${r.tag} (${r.variant}) — ${r.assetName || r.name}`;
    showToast(`Latest release: ${r.tag}`);
  } catch (e) {
    $('toolReleaseDesc').textContent = 'Could not reach GitHub releases.';
    showToast(String(e), true);
  }
}

async function wireEvents() {
  document.querySelectorAll('.main-tab').forEach(b => b.addEventListener('click', () => switchTab(b.dataset.tab)));
  document.querySelectorAll('.sub-tab').forEach(b => b.addEventListener('click', () => {
    currentSub = b.dataset.sub;
    renderSettings();
  }));
  document.querySelectorAll('[data-console]').forEach(b => b.addEventListener('click', () => {
    currentConsole = b.dataset.console;
    loadProfile();
  }));

  $('settingSearch').addEventListener('input', ev => {
    searchText = ev.target.value;
    renderSettings();
  });

  $('btnShowChanged').addEventListener('click', () => {
    showChangedOnly = !showChangedOnly;
    $('btnShowChanged').classList.toggle('active', showChangedOnly);
    renderSettings();
  });

  $('btnResetSection').addEventListener('click', async () => {
    const groups = SETTING_SCHEMA[currentSub] || [];
    const keys = groups.flatMap(g => g.items.map(i => i.key)).filter(k => !k.startsWith('__'));
    if (!keys.length) return;
    try {
      await invoke('reset_profile_ini_keys', { console: currentConsole, keys });
      await loadProfile();
      showToast(`Reset ${currentSub} to ${currentConsole} preset`);
    } catch (e) {
      showToast(String(e), true);
    }
  });

  // Window controls
  $('winMin').addEventListener('click', () => invoke('window_minimize'));
  $('winMax').addEventListener('click', () => invoke('window_toggle_maximize'));
  $('winClose').addEventListener('click', () => invoke('window_close'));

  // Launcher pane
  $('btnBrowseGame').addEventListener('click', async () => {
    if (!dialogOpen) return;
    const picked = await dialogOpen({ directory: true, multiple: false, title: 'Select Game Folder (with MicrosoftGame.Config)' });
    if (picked) $('settingGamePath').value = picked;
  });
  $('btnSaveGamePath').addEventListener('click', async () => {
    try {
      await invoke('set_game_path', { path: $('settingGamePath').value });
      showToast('Game path saved.');
      refreshDashboard();
    } catch (e) { showToast(String(e), true); }
  });
  document.querySelectorAll('[data-folder]').forEach(btn => btn.addEventListener('click', () => invoke('open_folder', { kind: btn.dataset.folder })));
  $('btnOpenActiveIni').addEventListener('click', () => invoke('open_folder', { kind: currentConsole === 'series-x' ? 'ini-x' : 'ini-s' }));

  // Saves
  $('btnCreateBackup').addEventListener('click', async () => {
    const label = $('backupLabelInput').value.trim() || null;
    try {
      const b = await invoke('backup_saves', { label });
      $('backupLabelInput').value = '';
      showToast(`Created ${b.name}`);
      refreshSaves();
    } catch (e) { showToast(String(e), true); }
  });
  $('btnMigrateRunner').addEventListener('click', async () => {
    if (!dialogOpen) return;
    const picked = await dialogOpen({ directory: true, multiple: false, title: 'Select previous runner folder' });
    if (!picked) return;
    try {
      const res = await invoke('migrate_from_runner', { sourceDir: picked });
      showToast(res.join(' · '));
      refreshSaves();
      loadProfile();
    } catch (e) { showToast(String(e), true); }
  });
  $('btnOpenSavesDir').addEventListener('click', () => invoke('open_folder', { kind: 'saves' }));
  $('btnOpenBackupsDir').addEventListener('click', () => invoke('open_folder', { kind: 'backups' }));

  // Benchmarks & System
  $('btnBenchS').addEventListener('click', () => runLaunch('series-s', true, false));
  $('btnBenchX').addEventListener('click', () => runLaunch('series-x', true, false));
  $('btnOpenLogs').addEventListener('click', () => invoke('open_folder', { kind: 'logs' }));
  $('btnRefreshBench').addEventListener('click', refreshBenchmarks);
  $('toolShaders').addEventListener('click', async () => { openDrawer(); try { await invoke('prepare_shaders'); } catch (e) { showToast(String(e), true); } });
  $('toolVerifyRuntimes').addEventListener('click', async () => { openDrawer(); try { await invoke('verify_runtimes'); } catch (e) { showToast(String(e), true); } });
  $('toolOpenSecpol').addEventListener('click', () => invoke('open_folder', { kind: 'secpol' }));
  $('toolCheckRelease').addEventListener('click', checkRelease);
  $('dockCheckUpdate').addEventListener('click', () => { switchTab('system'); checkRelease(); });
  $('toolProfileS').addEventListener('click', () => runLaunch('series-s', false, true));
  $('toolProfileX').addEventListener('click', () => runLaunch('series-x', false, true));

  // Console Drawer
  const toggleConsole = () => {
    const collapsed = $('consoleDrawer').classList.toggle('collapsed');
    $('consoleChevron').innerHTML = collapsed ? '&#9650;' : '&#9660;';
  };
  $('consoleHead').addEventListener('click', ev => { if (!ev.target.closest('button')) toggleConsole(); });
  $('toggleConsoleBtn').addEventListener('click', toggleConsole);
  $('btnClearLog').addEventListener('click', () => { $('consoleBody').innerHTML = ''; logCount = 0; $('logCount').textContent = '0 lines'; });

  // Play Dock
  $('dockPlayBtn').addEventListener('click', () => runLaunch(currentConsole, false, false));
  $('dockDropBtn').addEventListener('click', ev => { ev.stopPropagation(); $('playMenu').classList.toggle('hidden'); });
  document.addEventListener('click', () => $('playMenu').classList.add('hidden'));
  $('playMenu').querySelectorAll('button').forEach(btn => btn.addEventListener('click', async () => {
    const act = btn.dataset.act;
    if (act === 'play-s') runLaunch('series-s', false, false);
    if (act === 'play-x') runLaunch('series-x', false, false);
    if (act === 'bench-s') runLaunch('series-s', true, false);
    if (act === 'bench-x') runLaunch('series-x', true, false);
    if (act === 'shaders') { openDrawer(); try { await invoke('prepare_shaders'); } catch (e) { showToast(String(e), true); } }
    if (act === 'prof-s') runLaunch('series-s', false, true);
    if (act === 'prof-x') runLaunch('series-x', false, true);
  }));

  const stopFn = async () => invoke('stop_active_task');
  $('dockStopBtn').addEventListener('click', stopFn);
  $('drawerStopBtn').addEventListener('click', stopFn);

  // Events
  await listen('log-line', ev => appendLog(ev.payload.source, ev.payload.text));
  await listen('task-status', ev => {
    setBusy(ev.payload.active, ev.payload.label);
    if (!ev.payload.active) {
      showToast(ev.payload.message, ev.payload.failed);
      refreshDashboard();
      if (currentTab === 'benchmarks') refreshBenchmarks();
    }
  });
}

window.addEventListener('DOMContentLoaded', async () => {
  await wireEvents();
  await Promise.all([refreshDashboard(), loadProfile()]);
});
