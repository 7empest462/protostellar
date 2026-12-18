//! Cross-platform OS user-data, settings, and executable-relative asset path resolution
//! (Road to 1.0 — Stage 2A).
//!
//! Ensures packaged `.app` bundles (macOS), Windows installers, and Linux AppImages store
//! writable data (`saves/`, `exports/`, `crash_reports/`, `settings.json`) in OS-standard
//! user directories rather than read-only application directories, while keeping dev/test
//! runs inside a Cargo workspace seamlessly compatible with relative `./saves/` paths.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Environment variable overriding the writable data directory (useful for portable installs & tests).
pub const DATA_DIR_ENV_VAR: &str = "PROTOSTELLAR_DATA_DIR";

static USE_OS_DATA_DIRS: AtomicBool = AtomicBool::new(false);

/// Enables OS-standard user directories for `saves/`, `exports/`, and `crash_reports/`
/// when running outside a Cargo development workspace (e.g. from a macOS `.app` bundle).
pub fn init_desktop_app_paths() {
    let in_cargo_workspace = Path::new("Cargo.toml").is_file();
    if !in_cargo_workspace {
        USE_OS_DATA_DIRS.store(true, Ordering::Relaxed);
    }
}

/// Explicitly sets whether `saves/`, `exports/`, and `crash_reports/` use OS user dirs.
pub fn set_use_os_data_dirs(enabled: bool) {
    USE_OS_DATA_DIRS.store(enabled, Ordering::Relaxed);
}

/// Resolves the platform-standard application data directory from explicit environment values.
///
/// - **macOS:** `<HOME>/Library/Application Support/Protostellar`
/// - **Windows:** `<APPDATA>\Protostellar` (falling back to `<HOME>\AppData\Roaming\Protostellar`)
/// - **Linux / Unix:** `<XDG_DATA_HOME>/protostellar` (falling back to `<HOME>/.local/share/protostellar`)
#[must_use]
pub fn os_default_data_dir_from_env(
    home: Option<&str>,
    xdg_data_home: Option<&str>,
    appdata: Option<&str>,
) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        let _ = (xdg_data_home, appdata);
        if let Some(h) = home.filter(|s| !s.trim().is_empty()) {
            return PathBuf::from(h)
                .join("Library")
                .join("Application Support")
                .join("Protostellar");
        }
        PathBuf::from(".")
    }

    #[cfg(target_os = "windows")]
    {
        let _ = xdg_data_home;
        if let Some(ad) = appdata.filter(|s| !s.trim().is_empty()) {
            return PathBuf::from(ad).join("Protostellar");
        }
        if let Some(h) = home.filter(|s| !s.trim().is_empty()) {
            return PathBuf::from(h)
                .join("AppData")
                .join("Roaming")
                .join("Protostellar");
        }
        PathBuf::from(".")
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = appdata;
        if let Some(xdg) = xdg_data_home.filter(|s| !s.trim().is_empty()) {
            return PathBuf::from(xdg).join("protostellar");
        }
        if let Some(h) = home.filter(|s| !s.trim().is_empty()) {
            return PathBuf::from(h)
                .join(".local")
                .join("share")
                .join("protostellar");
        }
        PathBuf::from(".")
    }
}

/// Returns the platform-standard user data root (honoring `PROTOSTELLAR_DATA_DIR` if set).
#[must_use]
pub fn os_data_root() -> PathBuf {
    if let Ok(override_dir) = std::env::var(DATA_DIR_ENV_VAR)
        && !override_dir.trim().is_empty()
    {
        return PathBuf::from(override_dir.trim());
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .ok();
    let xdg = std::env::var("XDG_DATA_HOME").ok();
    let appdata = std::env::var("APPDATA").ok();
    os_default_data_dir_from_env(home.as_deref(), xdg.as_deref(), appdata.as_deref())
}

fn active_subdir(local_name: &str) -> PathBuf {
    if std::env::var(DATA_DIR_ENV_VAR).is_ok_and(|v| !v.trim().is_empty())
        || USE_OS_DATA_DIRS.load(Ordering::Relaxed)
    {
        os_data_root().join(local_name)
    } else {
        PathBuf::from(local_name)
    }
}

/// Returns the writable directory for saved solar systems (`saves/`).
#[must_use]
pub fn saves_dir() -> PathBuf {
    active_subdir("saves")
}

/// Returns the writable directory for exported telemetry, captures, plots, and mission reports (`exports/`).
#[must_use]
pub fn exports_dir() -> PathBuf {
    active_subdir("exports")
}

/// Returns the writable directory for structured panic crash reports (`crash_reports/`).
#[must_use]
pub fn crash_reports_dir() -> PathBuf {
    active_subdir("crash_reports")
}

/// Returns the path to the persistent user preferences file (`settings.json`).
#[must_use]
pub fn settings_file_path() -> PathBuf {
    os_data_root().join("settings.json")
}

/// Resolves the `assets` directory for Bevy's `AssetPlugin`, checking packaged bundle locations
/// relative to the running executable before falling back to `./assets`:
///
/// 1. `<exe_dir>/../Resources/assets` (macOS `.app` bundle)
/// 2. `<exe_dir>/assets` (Windows / Linux standalone release folder)
/// 3. `./assets` (Cargo development workspace)
#[must_use]
pub fn resolve_assets_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        let macos_resources = exe_dir.join("..").join("Resources").join("assets");
        if macos_resources.is_dir() {
            return macos_resources;
        }
        let side_by_side = exe_dir.join("assets");
        if side_by_side.is_dir() {
            return side_by_side;
        }
    }
    PathBuf::from("assets")
}
