#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bench;
mod cli;
mod config_store;
use bench::format_pack_validation_report;
pub use cli::{CliError, LaunchPlan, RunMode};
mod pack_reloader;
#[cfg(any(windows, test))]
mod persistence_io;
mod runtime;
mod weather;
#[cfg(windows)]
mod win32;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use seasonify_core::{
    AppPreferences, ClimateMode, DesktopObservation, DesktopRectPx, DisplayKey, Dpi, FixedTick,
    MonitorInstanceId, MonitorState, PresetDefinition, ScenePainter, SimInput, SimulationWorld,
    SoftwareSurface, WindowGeometry, WindowInstanceId, WindowSurface, WinterScenePainter,
    validate_pack_file,
};
use seasonify_ipc::{IpcRequestBody, PROTOCOL_VERSION, StateService};

#[cfg(windows)]
fn attach_parent_console_if_available() {
    win32::attach_parent_console_if_available();
}

#[cfg(not(windows))]
fn attach_parent_console_if_available() {}

fn run_headless_smoke() {
    attach_parent_console_if_available();
    let mut ipc = StateService::with_defaults("eng-local");
    let _snap = ipc.handle_body("boot-1".into(), IpcRequestBody::GetSnapshot);
    let mut world = SimulationWorld::new(42);
    let obs = DesktopObservation::default();
    let prefs = AppPreferences::default();
    let scene = PresetDefinition::cozy_winter().spec;
    let tick = FixedTick {
        tick_index: 1,
        dt_sec: FixedTick::HZ_60,
    };
    let _frames = world.step(
        tick,
        &SimInput {
            observation: &obs,
            preferences: &prefs,
            active_scene: &scene,
        },
    );
    println!("seasonify-engine headless smoke OK (protocol v{PROTOCOL_VERSION})");
}

const MAX_PACK_SCAN_DEPTH: usize = 6;

fn collect_external_pack_paths_inner(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > MAX_PACK_SCAN_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_dir() {
            let skip = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| matches!(n, "builtin" | "examples"));
            if !skip {
                collect_external_pack_paths_inner(&path, depth + 1, out);
            }
        } else if meta.file_type().is_file()
            && path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".pack.json"))
        {
            out.push(path);
        }
    }
}

pub(crate) fn collect_external_pack_paths(dir: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    collect_external_pack_paths_inner(dir, 0, &mut paths);
    paths.sort();
    paths
}

fn run_validate_packs_dir() {
    attach_parent_console_if_available();
    let packs_dir = pack_reloader::resolve_default_packs_dir();
    let mut checked = 0usize;
    let mut failed = 0usize;
    for path in collect_external_pack_paths(&packs_dir) {
        checked += 1;
        match bench::format_pack_validation_report(&path) {
            Ok(msg) => println!("{msg}"),
            Err(err) => {
                failed += 1;
                eprintln!("PACK VALIDATION FAILED ({}): {err}", path.display());
            }
        }
    }
    println!(
        "PACKS SUMMARY: dir='{}' checked={checked} failed={failed}",
        packs_dir.display()
    );
    if failed > 0 {
        std::process::exit(1);
    }
}

fn launch_sandbox_mode(watchdog: Option<Duration>, preview_pack: Option<&Path>, label: &str) {
    #[cfg(windows)]
    {
        if let Err(err) = win32::sandbox::run_sandbox(watchdog, preview_pack) {
            eprintln!("Seasonify {label} error: {err}");
            std::process::exit(1);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (watchdog, preview_pack);
        eprintln!("Seasonify {label} requires Windows");
        std::process::exit(1);
    }
}

const MAX_CRASH_LOG_BYTES: u64 = 256 * 1024;

fn crash_log_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let parent = exe.parent()?;
    Some(parent.join("data").join("crash.log"))
}

fn append_crash_log(entry: &str) {
    let Some(path) = crash_log_path() else {
        return;
    };
    let Some(dir) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let truncate = std::fs::metadata(&path).is_ok_and(|m| m.len() >= MAX_CRASH_LOG_BYTES);
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).write(true);
    if truncate {
        opts.truncate(true);
    } else {
        opts.append(true);
    }
    if let Ok(mut file) = opts.open(&path) {
        let _ = writeln!(file, "{entry}");
    }
}

pub(crate) fn log_runtime_event(tag: &str, detail: &str) {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let thread = std::thread::current();
    let tname = thread.name().unwrap_or("unnamed");
    append_crash_log(&format!("[{ts}] [{tag}] [thread={tname}] {detail}"));
}

fn install_crash_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("unknown panic payload");
        let loc = info.location().map_or_else(
            || "unknown".to_string(),
            |l| format!("{}:{}:{}", l.file(), l.line(), l.column()),
        );
        let bt = std::backtrace::Backtrace::force_capture();
        log_runtime_event("PANIC", &format!("at {loc}: {msg}\n{bt}"));
        prev(info);
    }));
}

fn run_cli_info_mode(mode: &RunMode) -> bool {
    match mode {
        RunMode::Help => {
            attach_parent_console_if_available();
            println!("{}", cli::format_help_text());
            true
        }
        RunMode::Version => {
            attach_parent_console_if_available();
            println!("Seasonify {}", env!("CARGO_PKG_VERSION"));
            true
        }
        _ => false,
    }
}

fn run_platform_mode(mode: RunMode, watchdog: Option<Duration>) {
    match mode {
        RunMode::IpcTestServer(pipe_name) => {
            #[cfg(windows)]
            runtime::run_ipc_test_server(pipe_name, watchdog.unwrap_or(Duration::from_secs(10)));
            #[cfg(not(windows))]
            {
                let _ = pipe_name;
                eprintln!("Named Pipe IPC test server requires Windows");
                std::process::exit(1);
            }
        }
        RunMode::WebUiTestServer(data_dir) => {
            #[cfg(windows)]
            runtime::run_web_ui_test_server(data_dir, watchdog.unwrap_or(Duration::from_secs(30)));
            #[cfg(not(windows))]
            {
                let _ = data_dir;
                eprintln!("Web UI test server requires Windows");
                std::process::exit(1);
            }
        }
        RunMode::Sandbox => launch_sandbox_mode(watchdog, None, "sandbox"),
        RunMode::Overlay => {
            #[cfg(windows)]
            if let Err(err) = runtime::run_live_overlay(watchdog) {
                log_runtime_event("OVERLAY_ERROR", &err);
                eprintln!("Seasonify overlay error: {err}");
                std::process::exit(1);
            }
            #[cfg(not(windows))]
            {
                eprintln!("Live desktop overlay requires Windows");
                std::process::exit(1);
            }
        }
        _ => {}
    }
}

fn main() {
    install_crash_hook();
    let plan = match LaunchPlan::parse(std::env::args()) {
        Ok(p) => p,
        Err(err) => {
            attach_parent_console_if_available();
            eprintln!("Seasonify CLI error: {err}");
            std::process::exit(2);
        }
    };
    if run_cli_info_mode(&plan.mode) {
        return;
    }

    match plan.mode {
        RunMode::HeadlessSmoke => run_headless_smoke(),
        RunMode::ValidatePack(path) => {
            attach_parent_console_if_available();
            match format_pack_validation_report(&path) {
                Ok(msg) => println!("{msg}"),
                Err(err) => {
                    eprintln!("PACK VALIDATION FAILED: {err}");
                    std::process::exit(1);
                }
            }
        }
        RunMode::ValidatePacksDir => run_validate_packs_dir(),
        RunMode::PreviewPack(path) => {
            attach_parent_console_if_available();
            if let Err(err) = format_pack_validation_report(&path) {
                eprintln!("PACK PREVIEW REJECTED: {err}");
                std::process::exit(1);
            }
            launch_sandbox_mode(plan.watchdog, Some(&path), "pack preview");
        }
        RunMode::PerfBench {
            duration,
            stress_max,
        } => {
            attach_parent_console_if_available();
            println!("{}", bench::run_perf_bench(duration, stress_max));
        }
        other => run_platform_mode(other, plan.watchdog),
    }
}

#[cfg(test)]
mod tests;
