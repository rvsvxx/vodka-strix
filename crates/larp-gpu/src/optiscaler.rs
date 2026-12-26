//! Live reader/writer for `OptiScaler.ini` beside `vodka.exe`.
//! Keeps all comments and unrelated keys untouched so the F9 performance
//! overlay and the F10 OptiScaler tab stay lightweight and lossless.

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Snapshot of the OptiScaler settings surfaced in F9 and F10.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptiConfig {
    pub present: bool,
    pub path: Option<PathBuf>,
    pub fg_enabled: bool,
    pub fg_input: String,
    pub fg_output: String,
    /// `[XeFG] InterpolationCount`: 1 = 2X, 2 = 3X, 3 = 4X, 4 = 5X, 5 = 6X.
    pub xefg_count: u32,
    pub dx12_upscaler: String,
    /// `[FrameGen] FTInput`: 0 = Input, 1 = Present, 2 = Zero (XeFG).
    pub ft_input: u32,
    /// `[FrameGen] AllowedFrameAhead`: 1..=3.
    pub allowed_frame_ahead: u32,
    pub overlay_menu: bool,
    pub show_fps: bool,
    pub log_to_file: bool,
}

impl Default for OptiConfig {
    fn default() -> Self {
        Self {
            present: false,
            path: None,
            fg_enabled: false,
            fg_input: "Upscaler".to_owned(),
            fg_output: "XeFG".to_owned(),
            xefg_count: 2,
            dx12_upscaler: "ffx".to_owned(),
            ft_input: 2,
            allowed_frame_ahead: 2,
            overlay_menu: true,
            show_fps: false,
            log_to_file: false,
        }
    }
}

impl OptiConfig {
    /// Total output multiplier for XeFG / FSR FG when active.
    pub fn multiplier(&self) -> u32 {
        if !self.present || !self.fg_enabled {
            return 1;
        }
        if self.fg_output.eq_ignore_ascii_case("xefg") {
            return self.xefg_count.clamp(1, 5) + 1;
        }
        if self.fg_output.eq_ignore_ascii_case("fsrfg") {
            return 2;
        }
        1
    }

    pub fn short_label(&self) -> String {
        if !self.present {
            return "absent".to_owned();
        }
        if !self.fg_enabled {
            return "off".to_owned();
        }
        let mult = self.multiplier();
        if self.fg_output.eq_ignore_ascii_case("xefg") {
            format!("XeFG {mult}X")
        } else if self.fg_output.eq_ignore_ascii_case("fsrfg") {
            "FSRFG 2X".to_owned()
        } else {
            self.fg_output.clone()
        }
    }
}

struct Cache {
    cfg: OptiConfig,
    read_at: Option<Instant>,
}

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| {
        Mutex::new(Cache {
            cfg: OptiConfig::default(),
            read_at: None,
        })
    })
}

/// Finds `OptiScaler.ini` beside `vodka.exe`.
pub fn ini_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let path = dir.join("OptiScaler.ini");
    let has_proxy = dir.join("dxgi.dll").is_file()
        || dir.join("winmm.dll").is_file()
        || dir.join("version.dll").is_file();
    if path.is_file() || has_proxy {
        Some(path)
    } else {
        None
    }
}

fn parse_bool(val: &str, default: bool) -> bool {
    match val.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => true,
        "false" | "0" | "no" | "off" => false,
        _ => default,
    }
}

fn parse_ini(path: &PathBuf) -> OptiConfig {
    let mut cfg = OptiConfig {
        present: path.is_file(),
        path: Some(path.clone()),
        ..OptiConfig::default()
    };
    let Ok(text) = fs::read_to_string(path) else {
        return cfg;
    };
    let mut section = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = rest.trim().to_ascii_lowercase();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        match (section.as_str(), key.as_str()) {
            ("upscalers", "dx12upscaler") if !val.eq_ignore_ascii_case("auto") => {
                cfg.dx12_upscaler = val.to_owned();
            }
            ("framegen", "enabled") => cfg.fg_enabled = parse_bool(val, false),
            ("framegen", "fginput") if !val.eq_ignore_ascii_case("auto") => {
                cfg.fg_input = val.to_owned();
            }
            ("framegen", "fgoutput") if !val.eq_ignore_ascii_case("auto") => {
                cfg.fg_output = val.to_owned();
            }
            ("framegen", "ftinput") => {
                if let Ok(n) = val.parse::<u32>() {
                    cfg.ft_input = n.min(2);
                }
            }
            ("framegen", "allowedframeahead") => {
                if let Ok(n) = val.parse::<u32>() {
                    cfg.allowed_frame_ahead = n.clamp(1, 3);
                }
            }
            ("xefg", "interpolationcount") => {
                if let Ok(n) = val.parse::<u32>() {
                    cfg.xefg_count = n.clamp(1, 5);
                }
            }
            ("menu", "overlaymenu") => cfg.overlay_menu = parse_bool(val, true),
            ("menu", "showfps") => cfg.show_fps = parse_bool(val, false),
            ("log", "logtofile") => cfg.log_to_file = parse_bool(val, false),
            _ => {}
        }
    }
    cfg
}

/// Returns the cached OptiScaler config, re-reading disk at most once per second.
pub fn status() -> OptiConfig {
    let mut guard = cache().lock().unwrap_or_else(|e| e.into_inner());
    if guard.read_at.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
        return guard.cfg.clone();
    }
    let cfg = ini_path()
        .map(|p| parse_ini(&p))
        .unwrap_or_default();
    guard.cfg = cfg.clone();
    guard.read_at = Some(Instant::now());
    cfg
}

/// Forces an immediate re-read of `OptiScaler.ini`.
pub fn refresh() -> OptiConfig {
    let mut guard = cache().lock().unwrap_or_else(|e| e.into_inner());
    let cfg = ini_path()
        .map(|p| parse_ini(&p))
        .unwrap_or_default();
    guard.cfg = cfg.clone();
    guard.read_at = Some(Instant::now());
    cfg
}

/// Updates a single key inside `[section]` in `OptiScaler.ini`, preserving
/// comments, line endings, and all other settings.
pub fn set_key(section_name: &str, key_name: &str, value: &str) -> Result<(), String> {
    let path = ini_path().ok_or_else(|| "OptiScaler not found in runtime folder".to_owned())?;
    let text = fs::read_to_string(&path).map_err(|e| format!("read failed: {e}"))?;
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let target_section = section_name.trim().to_ascii_lowercase();
    let target_key = key_name.trim().to_ascii_lowercase();

    let mut cur_section = String::new();
    let mut found = false;
    let mut out: Vec<String> = Vec::new();
    let mut section_seen = false;
    let mut section_insert_at: Option<usize> = None;

    for raw in text.lines() {
        let trimmed = raw.trim();
        if let Some(rest) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            if section_seen && !found && section_insert_at.is_none() {
                section_insert_at = Some(out.len());
            }
            cur_section = rest.trim().to_ascii_lowercase();
            if cur_section == target_section {
                section_seen = true;
            }
            out.push(raw.to_owned());
            continue;
        }
        if !trimmed.is_empty() && !trimmed.starts_with(';') && !trimmed.starts_with('#')
            && cur_section == target_section
            && let Some((k, _)) = trimmed.split_once('=')
            && k.trim().to_ascii_lowercase() == target_key
        {
            out.push(format!("{key_name} = {value}"));
            found = true;
            continue;
        }
        out.push(raw.to_owned());
    }

    if !found {
        if let Some(idx) = section_insert_at {
            out.insert(idx, format!("{key_name} = {value}"));
        } else if section_seen {
            out.push(format!("{key_name} = {value}"));
        } else {
            out.push(format!("[{section_name}]"));
            out.push(format!("{key_name} = {value}"));
        }
    }

    let mut final_text = out.join(newline);
    final_text.push_str(newline);
    fs::write(&path, final_text).map_err(|e| format!("write failed: {e}"))?;
    let _ = refresh();
    Ok(())
}
