//! Structured panic hook, simulation tick ring buffer, and cross-platform launcher options (Milestone 28).
//!
//! Captures OS/architecture metadata, active scenario, deterministic seed, the last 50
//! simulation ticks, and a formatted backtrace into `crash_reports/crash_<ts>_<pid>.json`
//! whenever an unhandled panic occurs. Also parses cross-platform safe-mode launch flags.

use std::backtrace::Backtrace;
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// Default workspace directory for persisted JSON crash bundles.
pub const CRASH_REPORTS_DIR: &str = "crash_reports";

/// Maximum number of recent simulation ticks kept in the in-memory crash ring buffer.
pub const MAX_CRASH_TICK_HISTORY: usize = 50;

/// Cross-platform startup / launcher options parsed from CLI arguments.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchOptions {
    /// Start in Safe Mode (CPU fallback, 100k particle cap, simulation paused).
    pub safe_mode: bool,
    /// Open the in-app Crash-Report Viewer immediately on startup.
    pub open_crash_viewer: bool,
    /// Print existing crash reports to stdout and exit (headless launcher utility mode).
    pub list_crashes_and_exit: bool,
    /// Optional initial scenario name override.
    pub initial_scenario: Option<String>,
    /// Skip the live-backdrop Title Screen overlay on launch and enter the sandbox directly.
    #[serde(default)]
    pub skip_menu: bool,
}

impl LaunchOptions {
    /// Parses standard cross-platform launcher CLI flags.
    pub fn parse_cli_args<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut opts = Self::default();
        for raw in args {
            let arg = raw.as_ref().trim();
            match arg {
                "--safe-mode" | "--safe" => opts.safe_mode = true,
                "--crash-viewer" | "--crashes" => opts.open_crash_viewer = true,
                "--list-crashes" => opts.list_crashes_and_exit = true,
                "--skip-menu" | "--no-menu" => opts.skip_menu = true,
                _ => {
                    if let Some(name) = arg.strip_prefix("--scenario=")
                        && !name.is_empty()
                    {
                        opts.initial_scenario = Some(name.to_string());
                    }
                }
            }
        }
        opts
    }
}

/// Snapshot of one simulation tick retained in the crash ring buffer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationTickRecord {
    pub step_count: u64,
    pub elapsed_years: f64,
    pub body_count: usize,
    pub active_particles: u32,
    pub scenario_name: String,
    pub scenario_seed: u64,
}

/// Structured JSON crash bundle written to `crash_reports/`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrashReportBundle {
    pub schema_version: u32,
    pub timestamp_unix_secs: u64,
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub safe_mode: bool,
    pub panic_message: String,
    pub panic_location: String,
    pub backtrace: String,
    pub active_scenario: String,
    pub scenario_seed: u64,
    pub recent_ticks: Vec<SimulationTickRecord>,
}

#[derive(Default)]
struct CrashTelemetryRing {
    safe_mode: bool,
    ticks: VecDeque<SimulationTickRecord>,
}

fn telemetry_ring() -> &'static Mutex<CrashTelemetryRing> {
    static RING: OnceLock<Mutex<CrashTelemetryRing>> = OnceLock::new();
    RING.get_or_init(|| {
        Mutex::new(CrashTelemetryRing {
            safe_mode: false,
            ticks: VecDeque::with_capacity(MAX_CRASH_TICK_HISTORY),
        })
    })
}

/// Records the active safe-mode launch state into the global crash telemetry buffer.
pub fn set_crash_safe_mode_flag(safe_mode: bool) {
    if let Ok(mut guard) = telemetry_ring().lock() {
        guard.safe_mode = safe_mode;
    }
}

/// Appends a simulation tick snapshot to the global 50-tick ring buffer.
pub fn record_simulation_tick(record: SimulationTickRecord) {
    if let Ok(mut guard) = telemetry_ring().lock() {
        if guard.ticks.len() >= MAX_CRASH_TICK_HISTORY {
            guard.ticks.pop_front();
        }
        guard.ticks.push_back(record);
    }
}

/// Clears the global crash tick ring buffer (primarily for deterministic unit/integration tests).
pub fn clear_simulation_tick_history() {
    if let Ok(mut guard) = telemetry_ring().lock() {
        guard.ticks.clear();
    }
}

/// Builds a [`CrashReportBundle`] combining platform metadata, panic details, and recent ticks.
pub fn build_crash_report_bundle(
    panic_message: &str,
    panic_location: &str,
    backtrace: String,
) -> CrashReportBundle {
    let timestamp_unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());

    let (safe_mode, recent_ticks) = telemetry_ring().lock().map_or_else(
        |_| (false, Vec::new()),
        |guard| (guard.safe_mode, guard.ticks.iter().cloned().collect()),
    );

    let (active_scenario, scenario_seed) = recent_ticks.last().map_or_else(
        || ("Startup".to_string(), 42),
        |t| (t.scenario_name.clone(), t.scenario_seed),
    );

    CrashReportBundle {
        schema_version: 1,
        timestamp_unix_secs,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        safe_mode,
        panic_message: panic_message.to_string(),
        panic_location: panic_location.to_string(),
        backtrace,
        active_scenario,
        scenario_seed,
        recent_ticks,
    }
}

/// Writes a [`CrashReportBundle`] as formatted JSON to `dir`.
pub fn write_crash_report_to_dir(
    dir: &Path,
    bundle: &CrashReportBundle,
) -> std::io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let filename = format!(
        "crash_{}_{}.json",
        bundle.timestamp_unix_secs,
        std::process::id()
    );
    let path = dir.join(filename);
    let json = serde_json::to_string_pretty(bundle).map_err(std::io::Error::other)?;
    fs::write(&path, json)?;
    Ok(path)
}

/// Installs a structured panic hook that persists JSON crash bundles to `dir` before delegating
/// to the previous panic hook.
pub fn install_crash_report_panic_hook(dir: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "Unknown panic payload".to_string());
        let location = info.location().map_or_else(
            || "unknown location".to_string(),
            |loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()),
        );
        let bt = Backtrace::force_capture().to_string();
        let bundle = build_crash_report_bundle(&message, &location, bt);
        let _ = write_crash_report_to_dir(&dir, &bundle);
        previous(info);
    }));
}

/// Scans `dir` for valid JSON crash report bundles, sorted newest-first.
pub fn list_crash_reports_in_dir(dir: &Path) -> Vec<(PathBuf, CrashReportBundle)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut reports: Vec<(PathBuf, CrashReportBundle)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("json"))
        .filter_map(|path| {
            let raw = fs::read_to_string(&path).ok()?;
            let bundle: CrashReportBundle = serde_json::from_str(&raw).ok()?;
            Some((path, bundle))
        })
        .collect();

    reports.sort_by_key(|a| std::cmp::Reverse(a.1.timestamp_unix_secs));
    reports
}

/// Formats a concise multi-line diagnostic summary for a single [`CrashReportBundle`].
pub fn format_crash_report_summary(bundle: &CrashReportBundle) -> String {
    let last_tick = bundle.recent_ticks.last().map_or_else(
        || "No simulation ticks recorded".to_string(),
        |t| {
            format!(
                "Step {} | T+{:.2} yr | {} bodies | {} particles",
                t.step_count, t.elapsed_years, t.body_count, t.active_particles
            )
        },
    );
    format!(
        "Protostellar v{} ({} / {}) | Safe Mode: {}\nScenario: {} (Seed #{})\nPanic: {}\nAt: {}\nLast Tick ({} buffered): {}",
        bundle.app_version,
        bundle.os,
        bundle.arch,
        if bundle.safe_mode { "ON" } else { "OFF" },
        bundle.active_scenario,
        bundle.scenario_seed,
        bundle.panic_message,
        bundle.panic_location,
        bundle.recent_ticks.len(),
        last_tick,
    )
}
