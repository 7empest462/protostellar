//! Integration tests for Milestone 27: Live Benchmarks, Auto-Quality Governor & Publication Capture.

use bevy::prelude::*;
use protostellar::game::diagnostics::{
    FrameBudgetTarget, LivePerformanceBenchmark, QualityPresetTier,
};
use protostellar::game::ui::NotificationToast;
use protostellar::rendering::camera::PanOrbitCamera;
use protostellar::rendering::capture::{
    PublicationCaptureMetadata, PublicationCaptureSettings, ScaleBarUnit,
    ToggleSequenceRecordingEvent, TriggerPublicationCaptureEvent, compute_astronomical_scale_bar,
    handle_publication_capture_events_system,
};
use protostellar::simulation::experiments::ExperimentEditorState;
use protostellar::simulation::resources::{ParticleDensityTier, SimTime, SimulationConfig};

#[test]
fn live_benchmark_records_fps_p99_and_auto_quality_steps_down_and_up() {
    let mut bench = LivePerformanceBenchmark {
        auto_quality_enabled: true,
        frame_budget_target: FrameBudgetTarget::Fps60,
        active_quality_tier: QualityPresetTier::Ultra,
        ..default()
    };
    let mut config = SimulationConfig::default();

    // Feed 25 slow frames (28 ms > 16.67 * 1.15) to trigger hysteresis step-down.
    let mut stepped_down = None;
    for _ in 0..25 {
        bench.record_frame_sample(28.0, 4.2, config.active_particles as usize, 14);
        if let Some(tier) = bench.evaluate_auto_quality(&mut config) {
            stepped_down = Some(tier);
        }
    }

    assert_eq!(stepped_down, Some(QualityPresetTier::High));
    assert_eq!(bench.active_quality_tier, QualityPresetTier::High);
    assert_eq!(config.particle_density, ParticleDensityTier::High250k);
    assert_eq!(config.target_particle_count, 250_000);
    assert!(bench.frame_time_p99_ms >= 27.9);
    assert!(bench.format_hud_summary().contains("Auto-Quality: ON"));

    // Feed 180 fast frames (7.5 ms < 16.67 * 0.72) to flush rolling window, pass cooldown, and step back up.
    let mut stepped_up = None;
    for _ in 0..180 {
        bench.record_frame_sample(7.5, 1.0, config.active_particles as usize, 14);
        if let Some(tier) = bench.evaluate_auto_quality(&mut config) {
            stepped_up = Some(tier);
        }
    }

    assert_eq!(stepped_up, Some(QualityPresetTier::Ultra));
    assert_eq!(bench.active_quality_tier, QualityPresetTier::Ultra);
    assert_eq!(config.particle_density, ParticleDensityTier::Ultra500k);
    assert!(bench.quality_adjustments_count >= 2);
}

#[test]
fn astronomical_scale_bar_computes_clean_units_across_scales() {
    let (au_label, au_width) = compute_astronomical_scale_bar(1.0, ScaleBarUnit::AstronomicalUnits);
    assert_eq!(au_label, "0.20 AU");
    assert!((au_width - 0.2).abs() < 1e-6);

    let (km_label, km_width) = compute_astronomical_scale_bar(0.001, ScaleBarUnit::Kilometers);
    assert!(km_label.ends_with("km"));
    assert!(km_width.is_finite() && km_width > 0.0);

    let (re_label, re_width) = compute_astronomical_scale_bar(0.0005, ScaleBarUnit::EarthRadii);
    assert!(re_label.contains("R⊕"));
    assert!(re_width.is_finite() && re_width > 0.0);
}

#[test]
fn publication_capture_event_writes_svg_and_json_bundle() {
    let temp_dir =
        std::env::temp_dir().join(format!("protostellar_m27_capture_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);

    let mut app = App::new();
    app.init_resource::<PublicationCaptureSettings>()
        .init_resource::<SimTime>()
        .init_resource::<SimulationConfig>()
        .init_resource::<ExperimentEditorState>()
        .init_resource::<LivePerformanceBenchmark>()
        .init_resource::<NotificationToast>()
        .add_message::<TriggerPublicationCaptureEvent>()
        .add_message::<ToggleSequenceRecordingEvent>()
        .add_systems(Update, handle_publication_capture_events_system);

    app.world_mut().spawn(PanOrbitCamera {
        radius: 2.5,
        ..default()
    });
    app.world_mut()
        .resource_mut::<ExperimentEditorState>()
        .definition
        .base_seed = 777_424;
    app.world_mut().resource_mut::<SimTime>().elapsed_years = 123.45;

    app.world_mut()
        .write_message(TriggerPublicationCaptureEvent {
            output_dir_override: Some(temp_dir.clone()),
        });
    app.update();

    let json_path = temp_dir.join("capture_0001.json");
    let svg_path = temp_dir.join("capture_0001.svg");
    assert!(json_path.exists(), "JSON sidecar should be written");
    assert!(svg_path.exists(), "SVG publication plate should be written");

    let json_raw = std::fs::read_to_string(&json_path).expect("read capture json");
    let meta: PublicationCaptureMetadata =
        serde_json::from_str(&json_raw).expect("parse capture metadata");
    assert_eq!(meta.capture_id, 1);
    assert_eq!(meta.scenario_seed, 777_424);
    assert!((meta.timestamp_epoch_yr - 123.45).abs() < 1e-6);

    let svg_raw = std::fs::read_to_string(&svg_path).expect("read capture svg");
    assert!(svg_raw.contains("PROTOSTELLAR // PUBLICATION PLATE #0001"));
    assert!(svg_raw.contains("ASTRONOMICAL SCALE BAR"));
    assert!(svg_raw.contains(&format!("0x{:016X}", 777_424_u64)));

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn auto_scale_bar_switches_to_km_or_miles_closeup_and_temperature_units_convert() {
    use protostellar::game::ui::settings_panel::TemperatureUnit;

    // Far out: stays in AU
    let (far_metric, _) = compute_astronomical_scale_bar(5.0, ScaleBarUnit::AutoMetric);
    assert!(
        far_metric.ends_with("AU"),
        "far metric should be AU, got {far_metric}"
    );

    // Close up (e.g. Proto-Jupiter): switches cleanly to km or miles instead of e-4 AU!
    let (close_metric, _) = compute_astronomical_scale_bar(0.002, ScaleBarUnit::AutoMetric);
    assert!(
        close_metric.ends_with("km"),
        "close metric should be km, got {close_metric}"
    );
    let (close_imperial, _) = compute_astronomical_scale_bar(0.002, ScaleBarUnit::AutoImperial);
    assert!(
        close_imperial.ends_with("mi"),
        "close imperial should be mi, got {close_imperial}"
    );

    // Interstellar / Cosmological scale: Auto switches to light-years, and explicit LightYears works!
    let (interstellar_auto, _) =
        compute_astronomical_scale_bar(200_000.0, ScaleBarUnit::AutoMetric);
    assert!(
        interstellar_auto.ends_with("ly"),
        "interstellar AutoMetric should be ly, got {interstellar_auto}"
    );
    let (explicit_ly, ly_au) = compute_astronomical_scale_bar(632_410.0, ScaleBarUnit::LightYears);
    assert!(
        explicit_ly.ends_with("ly") && ly_au > 60_000.0,
        "explicit LightYears should format in ly with positive AU width, got {explicit_ly} ({ly_au})"
    );

    // Temperature unit conversions
    assert_eq!(TemperatureUnit::Kelvin.format_temp(288.15), "288 K");
    assert_eq!(TemperatureUnit::Celsius.format_temp(273.15), "0 °C");
    assert_eq!(TemperatureUnit::Celsius.format_temp(373.15), "100 °C");
    assert_eq!(TemperatureUnit::Fahrenheit.format_temp(273.15), "32 °F");
    assert_eq!(TemperatureUnit::Fahrenheit.format_temp(373.15), "212 °F");
}
