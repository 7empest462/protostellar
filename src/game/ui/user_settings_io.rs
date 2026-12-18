//! Persistent user preferences (`settings.json`), Audio Mixer gains, Display Mode, and UI Scale
//! (Road to 1.0 — Stage 2B).
//!
//! Automatically loads user preferences from the OS application-data folder on startup and
//! saves changes whenever units, display mode, UI scale, audio mixer, or accessibility options change.

use std::path::Path;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};
use serde::{Deserialize, Serialize};

use crate::game::audio::CosmicAudioState;
use crate::game::diagnostics::LivePerformanceBenchmark;
use crate::game::ui::settings_panel::{
    TemperatureUnit, UserDisplaySettings, set_active_temperature_unit, set_colorblind_safe_overlays,
};
use crate::game::ui::title_screen::TitleScreenState;
use crate::rendering::camera_bookmarks::{CameraBookmarksState, KeymapProfile};
use crate::rendering::capture::{PublicationCaptureSettings, ScaleBarUnit};
use crate::utils::app_paths;

/// Discrete UI scale presets cycled from the Settings panel.
pub const UI_SCALE_PRESETS: [f32; 4] = [0.85, 1.00, 1.15, 1.30];

/// Discrete volume presets (`0%`, `25%`, `50%`, `75%`, `100%`) cycled from the Settings panel.
pub const VOLUME_STEP_PRESETS: [f32; 5] = [0.0, 0.25, 0.50, 0.75, 1.0];

/// Advances a normalized `[0.0, 1.0]` volume gain to the next discrete mixer step.
#[must_use]
pub fn cycle_volume_step(current: f32) -> f32 {
    for &preset in &VOLUME_STEP_PRESETS {
        if preset > current + 0.04 {
            return preset;
        }
    }
    VOLUME_STEP_PRESETS[0]
}

/// Advances a UI scale factor to the next preset in [`UI_SCALE_PRESETS`].
#[must_use]
pub fn cycle_ui_scale_preset(current: f32) -> f32 {
    for &preset in &UI_SCALE_PRESETS {
        if preset > current + 0.03 {
            return preset;
        }
    }
    UI_SCALE_PRESETS[0]
}

/// Independent audio channel gain multipliers layered on top of `CosmicAudioState::master_volume`.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AudioMixerSettings {
    pub ambient_volume: f32,
    pub sfx_volume: f32,
    pub sonification_volume: f32,
}

impl Default for AudioMixerSettings {
    fn default() -> Self {
        Self {
            ambient_volume: 1.0,
            sfx_volume: 1.0,
            sonification_volume: 1.0,
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_ui_scale() -> f32 {
    1.0
}

fn default_master_volume() -> f32 {
    0.35
}

fn default_channel_volume() -> f32 {
    1.0
}

/// Full on-disk JSON schema persisted to `<app_data_root>/settings.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedUserSettings {
    #[serde(default)]
    pub temperature_unit: TemperatureUnit,
    #[serde(default)]
    pub distance_unit: ScaleBarUnit,
    #[serde(default = "default_true")]
    pub show_scale_bar: bool,
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,
    #[serde(default)]
    pub borderless_fullscreen: bool,
    #[serde(default = "default_true")]
    pub show_title_screen_on_launch: bool,
    #[serde(default)]
    pub colorblind_safe_overlays: bool,
    #[serde(default)]
    pub audio_enabled: bool,
    #[serde(default = "default_master_volume")]
    pub master_volume: f32,
    #[serde(default = "default_channel_volume")]
    pub ambient_volume: f32,
    #[serde(default = "default_channel_volume")]
    pub sfx_volume: f32,
    #[serde(default = "default_channel_volume")]
    pub sonification_volume: f32,
    #[serde(default)]
    pub auto_quality_enabled: bool,
    #[serde(default)]
    pub keymap_profile: KeymapProfile,
    #[serde(default)]
    pub onboarding_completed: bool,
}

impl Default for PersistedUserSettings {
    fn default() -> Self {
        Self {
            temperature_unit: TemperatureUnit::Kelvin,
            distance_unit: ScaleBarUnit::AutoMetric,
            show_scale_bar: true,
            ui_scale: 1.0,
            borderless_fullscreen: false,
            show_title_screen_on_launch: true,
            colorblind_safe_overlays: false,
            audio_enabled: false,
            master_volume: 0.35,
            ambient_volume: 1.0,
            sfx_volume: 1.0,
            sonification_volume: 1.0,
            auto_quality_enabled: false,
            keymap_profile: KeymapProfile::Default,
            onboarding_completed: false,
        }
    }
}

/// Reads and deserializes `settings.json` from `path`, returning `None` if absent or unreadable.
#[must_use]
pub fn load_persisted_settings_from_path(path: &Path) -> Option<PersistedUserSettings> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<PersistedUserSettings>(&raw).ok()
}

/// Writes `settings` as pretty JSON to `path`, creating parent directories as needed.
pub fn save_persisted_settings_to_path(
    path: &Path,
    settings: &PersistedUserSettings,
) -> std::io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(path, json)
}

/// Bundled optional settings resources for startup load and continuous persistence.
#[derive(SystemParam)]
pub struct PersistableSettingsParams<'w> {
    pub display: ResMut<'w, UserDisplaySettings>,
    pub mixer: Option<ResMut<'w, AudioMixerSettings>>,
    pub audio: Option<ResMut<'w, CosmicAudioState>>,
    pub capture: Option<ResMut<'w, PublicationCaptureSettings>>,
    pub benchmark: Option<ResMut<'w, LivePerformanceBenchmark>>,
    pub bookmarks: Option<ResMut<'w, CameraBookmarksState>>,
    pub title_screen: Option<ResMut<'w, TitleScreenState>>,
    pub ui_scale: Option<ResMut<'w, UiScale>>,
}

impl PersistableSettingsParams<'_> {
    fn snapshot(&self) -> PersistedUserSettings {
        let mixer = self.mixer.as_deref().copied().unwrap_or_default();
        let (audio_enabled, master_volume) = self
            .audio
            .as_deref()
            .map_or((false, 0.35), |a| (a.enabled, a.master_volume));
        let (distance_unit, show_scale_bar) = self
            .capture
            .as_deref()
            .map_or((ScaleBarUnit::AutoMetric, true), |c| {
                (c.scale_unit, c.show_scale_bar)
            });
        let auto_quality_enabled = self
            .benchmark
            .as_deref()
            .is_some_and(|b| b.auto_quality_enabled);
        let keymap_profile = self
            .bookmarks
            .as_deref()
            .map_or(KeymapProfile::Default, |b| b.keymap_profile);

        PersistedUserSettings {
            temperature_unit: self.display.temperature_unit,
            distance_unit,
            show_scale_bar,
            ui_scale: self.display.ui_scale,
            borderless_fullscreen: self.display.borderless_fullscreen,
            show_title_screen_on_launch: self.display.show_title_screen_on_launch,
            colorblind_safe_overlays: self.display.colorblind_safe_overlays,
            audio_enabled,
            master_volume,
            ambient_volume: mixer.ambient_volume,
            sfx_volume: mixer.sfx_volume,
            sonification_volume: mixer.sonification_volume,
            auto_quality_enabled,
            keymap_profile,
            onboarding_completed: self.display.onboarding_completed,
        }
    }

    fn apply(&mut self, loaded: &PersistedUserSettings) {
        self.display.temperature_unit = loaded.temperature_unit;
        self.display.ui_scale = loaded.ui_scale.clamp(0.75, 1.50);
        self.display.borderless_fullscreen = loaded.borderless_fullscreen;
        self.display.show_title_screen_on_launch = loaded.show_title_screen_on_launch;
        self.display.colorblind_safe_overlays = loaded.colorblind_safe_overlays;
        self.display.onboarding_completed = loaded.onboarding_completed;
        set_active_temperature_unit(loaded.temperature_unit);
        set_colorblind_safe_overlays(loaded.colorblind_safe_overlays);

        if let Some(ref mut mixer) = self.mixer {
            mixer.ambient_volume = loaded.ambient_volume.clamp(0.0, 1.0);
            mixer.sfx_volume = loaded.sfx_volume.clamp(0.0, 1.0);
            mixer.sonification_volume = loaded.sonification_volume.clamp(0.0, 1.0);
        }
        if let Some(ref mut audio) = self.audio {
            audio.enabled = loaded.audio_enabled;
            audio.master_volume = loaded.master_volume.clamp(0.0, 1.0);
        }
        if let Some(ref mut capture) = self.capture {
            capture.scale_unit = loaded.distance_unit;
            capture.show_scale_bar = loaded.show_scale_bar;
        }
        if let Some(ref mut bench) = self.benchmark {
            bench.auto_quality_enabled = loaded.auto_quality_enabled;
        }
        if let Some(ref mut bm) = self.bookmarks {
            bm.keymap_profile = loaded.keymap_profile;
        }
        if let Some(ref mut ts) = self.title_screen {
            ts.show_on_launch = loaded.show_title_screen_on_launch;
            if !loaded.show_title_screen_on_launch {
                ts.visible = false;
            }
        }
        if let Some(ref mut ui_scale) = self.ui_scale {
            ui_scale.0 = self.display.ui_scale;
        }
    }
}

/// Startup system that restores persisted preferences from `settings.json` when present.
pub fn load_persisted_user_settings_on_startup_system(
    mut params: PersistableSettingsParams,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let path = app_paths::settings_file_path();
    if let Some(loaded) = load_persisted_settings_from_path(&path) {
        params.apply(&loaded);
        apply_window_mode(&mut windows, loaded.borderless_fullscreen);
    }
}

fn apply_window_mode(
    windows: &mut Query<&mut Window, With<PrimaryWindow>>,
    borderless_fullscreen: bool,
) {
    let target = if borderless_fullscreen {
        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
    } else {
        WindowMode::Windowed
    };
    for mut win in windows.iter_mut() {
        if win.mode != target {
            win.mode = target;
        }
    }
}

/// Live system synchronizing UI scale / window display mode and saving `settings.json` on change.
pub fn sync_and_persist_user_settings_system(
    mut params: PersistableSettingsParams,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut last_saved: Local<Option<PersistedUserSettings>>,
) {
    if let Some(ref mut ui_scale) = params.ui_scale
        && (ui_scale.0 - params.display.ui_scale).abs() > 1e-3
    {
        ui_scale.0 = params.display.ui_scale.clamp(0.75, 1.50);
    }
    apply_window_mode(&mut windows, params.display.borderless_fullscreen);

    let current = params.snapshot();
    match last_saved.as_ref() {
        None => {
            *last_saved = Some(current);
        }
        Some(prev) if *prev != current => {
            *last_saved = Some(current.clone());
            // Avoid polluting the user's real OS settings.json during unit tests unless explicitly redirected.
            let allow_write = !cfg!(test)
                || std::env::var(app_paths::DATA_DIR_ENV_VAR).is_ok_and(|v| !v.trim().is_empty());
            if allow_write {
                let path = app_paths::settings_file_path();
                let _ = save_persisted_settings_to_path(&path, &current);
            }
        }
        Some(_) => {}
    }
}

/// Dispatches display mode, UI scale, audio mixer, and accessibility Settings actions.
pub fn handle_display_and_mixer_settings(
    action: crate::game::ui::types::UiButtonAction,
    display_settings: Option<&mut UserDisplaySettings>,
    title_screen: Option<&mut TitleScreenState>,
    audio_mixer: Option<&mut AudioMixerSettings>,
    audio_state: Option<&mut CosmicAudioState>,
    toast: &mut crate::game::ui::types::NotificationToast,
) -> bool {
    use crate::game::ui::types::UiButtonAction;
    match action {
        UiButtonAction::ToggleBorderlessFullscreen => {
            if let Some(ds) = display_settings {
                ds.borderless_fullscreen = !ds.borderless_fullscreen;
                toast.message = if ds.borderless_fullscreen {
                    "🖥️ Display Mode: Borderless Fullscreen".to_string()
                } else {
                    "🖥️ Display Mode: Windowed".to_string()
                };
                toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::CycleUiScale => {
            if let Some(ds) = display_settings {
                ds.ui_scale = cycle_ui_scale_preset(ds.ui_scale);
                toast.message = format!("🔎 UI Scale: {:.0}%", ds.ui_scale * 100.0);
                toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::CycleAudioMasterVolume => {
            if let Some(audio) = audio_state {
                audio.master_volume = cycle_volume_step(audio.master_volume);
                if audio.master_volume > 0.0 {
                    audio.enabled = true;
                }
                toast.message = format!("🔊 Master Volume: {:.0}%", audio.master_volume * 100.0);
                toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::CycleAudioAmbientVolume => {
            if let Some(mixer) = audio_mixer {
                mixer.ambient_volume = cycle_volume_step(mixer.ambient_volume);
                toast.message = format!("🌌 Ambient Volume: {:.0}%", mixer.ambient_volume * 100.0);
                toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::CycleAudioSfxVolume => {
            if let Some(mixer) = audio_mixer {
                mixer.sfx_volume = cycle_volume_step(mixer.sfx_volume);
                toast.message = format!("💥 SFX Volume: {:.0}%", mixer.sfx_volume * 100.0);
                toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::CycleAudioSonificationVolume => {
            if let Some(mixer) = audio_mixer {
                mixer.sonification_volume = cycle_volume_step(mixer.sonification_volume);
                toast.message = format!(
                    "📡 Sonification Volume: {:.0}%",
                    mixer.sonification_volume * 100.0
                );
                toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::ToggleShowTitleOnLaunch => {
            if let Some(ds) = display_settings {
                ds.show_title_screen_on_launch = !ds.show_title_screen_on_launch;
                if let Some(ts) = title_screen {
                    ts.show_on_launch = ds.show_title_screen_on_launch;
                }
                toast.message = format!(
                    "🏠 Title Screen on Launch: {}",
                    if ds.show_title_screen_on_launch {
                        "ON"
                    } else {
                        "OFF"
                    }
                );
                toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::ToggleColorblindPalette => {
            if let Some(ds) = display_settings {
                ds.colorblind_safe_overlays = !ds.colorblind_safe_overlays;
                set_colorblind_safe_overlays(ds.colorblind_safe_overlays);
                toast.message = format!(
                    "🎨 Overlay Palette: {}",
                    if ds.colorblind_safe_overlays {
                        "Colorblind-Safe"
                    } else {
                        "Standard"
                    }
                );
                toast.timer = 2.5;
            }
            true
        }
        _ => false,
    }
}
