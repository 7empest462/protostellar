//! Integration tests for Milestone 28: Cross-Platform Launcher & Crash-Report Viewer.

use bevy::prelude::*;
use protostellar::game::ui::NotificationToast;
use protostellar::game::ui::crash_viewer::{
    CrashViewerPanelState, apply_safe_mode_launch_options_system,
};
use protostellar::simulation::resources::{ParticleDensityTier, SimulationConfig, TimeWarp};
use protostellar::utils::crash_report::{
    LaunchOptions, MAX_CRASH_TICK_HISTORY, SimulationTickRecord, build_crash_report_bundle,
    clear_simulation_tick_history, format_crash_report_summary, list_crash_reports_in_dir,
    record_simulation_tick, set_crash_safe_mode_flag, write_crash_report_to_dir,
};

#[test]
fn launch_options_parse_safe_mode_and_crash_viewer_flags() {
    let opts = LaunchOptions::parse_cli_args([
        "--safe-mode",
        "--crash-viewer",
        "--scenario=Trappist1System",
    ]);
    assert!(opts.safe_mode);
    assert!(opts.open_crash_viewer);
    assert!(!opts.list_crashes_and_exit);
    assert_eq!(opts.initial_scenario.as_deref(), Some("Trappist1System"));

    let list_opts = LaunchOptions::parse_cli_args(["--list-crashes"]);
    assert!(list_opts.list_crashes_and_exit);
    assert!(!list_opts.safe_mode);
}

#[test]
fn crash_report_ring_buffer_caps_at_50_ticks_and_roundtrips_json_bundle() {
    let temp_dir =
        std::env::temp_dir().join(format!("protostellar_m28_crashes_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);

    clear_simulation_tick_history();
    set_crash_safe_mode_flag(true);
    for step in 1_u64..=65 {
        record_simulation_tick(SimulationTickRecord {
            step_count: step,
            elapsed_years: (step as f64) * 0.5,
            body_count: 12,
            active_particles: 100_000,
            scenario_name: "SolarSystem".to_string(),
            scenario_seed: 98_765,
        });
    }

    let bundle = build_crash_report_bundle(
        "synthetic orbital panic test",
        "src/simulation/physics.rs:42:9",
        "frame 0: synthetic_bt".to_string(),
    );
    assert_eq!(bundle.recent_ticks.len(), MAX_CRASH_TICK_HISTORY);
    assert_eq!(bundle.recent_ticks.first().map(|t| t.step_count), Some(16));
    assert_eq!(bundle.recent_ticks.last().map(|t| t.step_count), Some(65));
    assert_eq!(bundle.scenario_seed, 98_765);
    assert!(bundle.safe_mode);

    let written = write_crash_report_to_dir(&temp_dir, &bundle).expect("write crash bundle");
    assert!(written.exists());

    let loaded = list_crash_reports_in_dir(&temp_dir);
    assert_eq!(loaded.len(), 1);
    let summary = format_crash_report_summary(&loaded[0].1);
    assert!(summary.contains("synthetic orbital panic test"));
    assert!(summary.contains("Seed #98765"));

    let mut viewer = CrashViewerPanelState::default();
    viewer.refresh_from_dir(&temp_dir);
    assert_eq!(viewer.reports.len(), 1);
    viewer.cycle_selected(1);
    assert_eq!(viewer.selected_index, 0);
    assert!(
        viewer
            .format_panel_body()
            .contains("synthetic orbital panic test")
    );

    set_crash_safe_mode_flag(false);
    clear_simulation_tick_history();
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn safe_mode_startup_system_disables_gpu_caps_swarm_and_pauses_sim() {
    let mut app = App::new();
    app.insert_resource(LaunchOptions {
        safe_mode: true,
        open_crash_viewer: true,
        list_crashes_and_exit: false,
        initial_scenario: None,
        skip_menu: false,
    })
    .init_resource::<SimulationConfig>()
    .init_resource::<TimeWarp>()
    .init_resource::<CrashViewerPanelState>()
    .init_resource::<NotificationToast>()
    .add_systems(Startup, apply_safe_mode_launch_options_system);

    app.update();

    let cfg = app.world().resource::<SimulationConfig>();
    assert!(!cfg.enable_gpu_compute);
    assert_eq!(cfg.particle_density, ParticleDensityTier::Standard100k);
    assert_eq!(cfg.target_particle_count, 100_000);

    let warp = app.world().resource::<TimeWarp>();
    assert!(warp.is_paused);

    let viewer = app.world().resource::<CrashViewerPanelState>();
    assert!(viewer.safe_mode_active);
    assert!(viewer.is_open);

    set_crash_safe_mode_flag(false);
}
