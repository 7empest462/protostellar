//! Stage 2 (Road to 1.0) tests: OS app-data paths, persistent settings.json, Audio Mixer, Display & UI Scale.

use protostellar::game::audio::CosmicAudioState;
use protostellar::game::ui::settings_panel::{TemperatureUnit, UserDisplaySettings};
use protostellar::game::ui::title_screen::TitleScreenState;
use protostellar::game::ui::types::{NotificationToast, UiButtonAction};
use protostellar::game::ui::user_settings_io::{
    AudioMixerSettings, PersistedUserSettings, cycle_ui_scale_preset, cycle_volume_step,
    handle_display_and_mixer_settings, load_persisted_settings_from_path,
    save_persisted_settings_to_path,
};
use protostellar::rendering::camera_bookmarks::KeymapProfile;
use protostellar::rendering::capture::ScaleBarUnit;
use protostellar::utils::app_paths::{os_default_data_dir_from_env, resolve_assets_dir};

#[test]
fn os_app_paths_resolve_platform_dirs_and_assets() {
    let dir =
        os_default_data_dir_from_env(Some("/Users/tester"), Some("/xdg"), Some("C:\\AppData"));
    let dir_str = dir.to_string_lossy();
    #[cfg(target_os = "macos")]
    assert!(
        dir_str.ends_with("Library/Application Support/Protostellar"),
        "macOS data dir must end with Library/Application Support/Protostellar, got {dir_str}"
    );
    #[cfg(target_os = "windows")]
    assert!(dir_str.ends_with("Protostellar"));
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    assert!(dir_str.ends_with("protostellar"));

    let assets = resolve_assets_dir();
    assert!(
        assets.is_dir(),
        "resolve_assets_dir() must locate the assets directory in dev workspace"
    );
}

#[test]
fn persisted_settings_round_trip_on_disk() {
    let tmp = std::env::temp_dir().join("protostellar_stage2_settings_test.json");
    let expected = PersistedUserSettings {
        temperature_unit: TemperatureUnit::Fahrenheit,
        distance_unit: ScaleBarUnit::Kilometers,
        show_scale_bar: false,
        ui_scale: 1.15,
        borderless_fullscreen: true,
        show_title_screen_on_launch: false,
        colorblind_safe_overlays: true,
        audio_enabled: true,
        master_volume: 0.75,
        ambient_volume: 0.50,
        sfx_volume: 0.25,
        sonification_volume: 1.0,
        auto_quality_enabled: true,
        keymap_profile: KeymapProfile::KerbalOrbit,
        onboarding_completed: true,
    };

    save_persisted_settings_to_path(&tmp, &expected).expect("save settings.json");
    let loaded = load_persisted_settings_from_path(&tmp).expect("load settings.json");
    let _ = std::fs::remove_file(&tmp);

    assert_eq!(loaded, expected);
}

#[test]
fn display_ui_scale_and_audio_mixer_actions_work_and_have_tooltips() {
    assert!((cycle_ui_scale_preset(1.0) - 1.15).abs() < 1e-4);
    assert!((cycle_ui_scale_preset(1.30) - 0.85).abs() < 1e-4);
    assert!((cycle_volume_step(0.0) - 0.25).abs() < 1e-4);
    assert!((cycle_volume_step(1.0) - 0.0).abs() < 1e-4);

    let mut display = UserDisplaySettings::default();
    let mut title = TitleScreenState::for_desktop_launch(false);
    let mut mixer = AudioMixerSettings::default();
    let mut audio = CosmicAudioState::default();
    let mut toast = NotificationToast::default();

    let actions = [
        UiButtonAction::ToggleBorderlessFullscreen,
        UiButtonAction::CycleUiScale,
        UiButtonAction::CycleAudioMasterVolume,
        UiButtonAction::CycleAudioAmbientVolume,
        UiButtonAction::CycleAudioSfxVolume,
        UiButtonAction::CycleAudioSonificationVolume,
        UiButtonAction::ToggleShowTitleOnLaunch,
        UiButtonAction::ToggleColorblindPalette,
    ];

    for action in actions {
        assert_ne!(action.tooltip_description(), "");
        let handled = handle_display_and_mixer_settings(
            action,
            Some(&mut display),
            Some(&mut title),
            Some(&mut mixer),
            Some(&mut audio),
            &mut toast,
        );
        assert!(handled, "{action:?} must be handled");
    }

    assert!(display.borderless_fullscreen);
    assert!((display.ui_scale - 1.15).abs() < 1e-4);
    assert!(!display.show_title_screen_on_launch);
    assert!(!title.show_on_launch);
    assert!(display.colorblind_safe_overlays);
    assert!(audio.enabled);
    assert!((audio.master_volume - 0.50).abs() < 1e-4);
    assert!((mixer.ambient_volume - 0.0).abs() < 1e-4);
    assert!((mixer.sfx_volume - 0.0).abs() < 1e-4);
    assert!((mixer.sonification_volume - 0.0).abs() < 1e-4);
}
