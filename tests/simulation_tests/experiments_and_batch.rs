//! Integration tests for Milestone 21: Scenario & Experiment Editor, Deterministic Seeds,
//! Scenario Packages, and Headless Monte Carlo Batch Runner.

use std::fs;
use std::path::PathBuf;

use bevy::prelude::*;
use protostellar::game::ui::experiment_editor_panel::{
    format_experiment_compare_text, format_experiment_config_text, format_experiment_stats_text,
};
use protostellar::game::ui::{ActiveModalKind, ModalPanelStates, PlanetBuilderState};
use protostellar::simulation::experiments::*;
use protostellar::simulation::serialization::ImportSystemSeedJsonEvent;

#[test]
fn experiment_headless_runs_are_bit_deterministic_for_same_seed() {
    let mut def = ExperimentDefinition::from_template(ExperimentTemplate::OrbitalStabilityTest);
    def.duration_years = 4.0;
    def.dt_yr = 0.01;
    def.ensemble_runs = 6;

    let (runs_a, stats_a) = run_headless_experiment_batch(&def);
    let (runs_b, stats_b) = run_headless_experiment_batch(&def);

    assert_eq!(runs_a.len(), 6);
    assert_eq!(
        runs_a, runs_b,
        "Identical ExperimentDefinition + seed must be bit-identical"
    );
    assert_eq!(stats_a, stats_b);
    assert!(stats_a.mean_surviving_planets > 0.0);
    assert!(stats_a.p10_surviving_planets <= stats_a.median_surviving_planets);
    assert!(stats_a.median_surviving_planets <= stats_a.p90_surviving_planets);
}

#[test]
fn experiment_templates_generate_valid_live_3d_system_save_data() {
    for template in [
        ExperimentTemplate::OrbitalStabilityTest,
        ExperimentTemplate::HabitableZoneSweep,
        ExperimentTemplate::GiantImpactLab,
        ExperimentTemplate::CircumbinarySurvival,
    ] {
        let def = ExperimentDefinition::from_template(template);
        let save = def.to_system_save_data(def.base_seed, None);
        assert!(
            save.bodies.iter().any(|b| b.is_central_star),
            "{template:?} must contain a central star"
        );
        assert_eq!(
            save.bodies.len(),
            def.bodies.len() + def.constants.comet_swarm_count as usize
        );
        assert_eq!(save.run_metadata.seed, def.base_seed);
        for b in &save.bodies {
            assert!(b.position.is_finite());
            assert!(b.velocity.is_finite());
            assert!(b.mass > 0.0);
        }
    }
}

#[test]
fn experiment_package_roundtrip_and_batch_csv_json_export() {
    let mut def = ExperimentDefinition::from_template(ExperimentTemplate::HabitableZoneSweep);
    def.duration_years = 2.0;
    def.dt_yr = 0.01;
    def.ensemble_runs = 5;

    let out_dir = PathBuf::from(format!(
        "/tmp/protostellar_m21_exp_test_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&out_dir);

    let pkg_path = out_dir.join("hz_sweep.protostellar.json");
    save_experiment_package(&def, &pkg_path).expect("save package");
    let loaded = load_experiment_package(&pkg_path).expect("load package");
    assert_eq!(loaded.name, def.name);
    assert_eq!(loaded.template, def.template);
    assert_eq!(loaded.base_seed, def.base_seed);
    assert_eq!(loaded.bodies.len(), def.bodies.len());
    for (a, b) in loaded.bodies.iter().zip(def.bodies.iter()) {
        assert_eq!(a.name, b.name);
        assert!((a.mass_solar - b.mass_solar).abs() < 1e-18);
        assert!((a.semi_major_axis_au - b.semi_major_axis_au).abs() < 1e-12);
    }

    let (runs, stats) = run_headless_experiment_batch(&loaded);
    let files = export_experiment_batch_bundle(&loaded, &runs, &stats, &out_dir)
        .expect("export batch bundle");
    assert_eq!(files.len(), 3);

    let csv = fs::read_to_string(out_dir.join("batch_runs.csv")).unwrap();
    assert!(csv.starts_with("run_index,seed,sweep_value"));
    assert_eq!(csv.lines().count(), 6);

    let summary = fs::read_to_string(out_dir.join("batch_summary.json")).unwrap();
    assert!(summary.contains("\"total_runs\": 5"));

    let _ = fs::remove_dir_all(&out_dir);
}

#[test]
fn experiment_ecs_launch_and_batch_systems_and_ui_formatting() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_message::<ImportSystemSeedJsonEvent>()
        .add_plugins(ExperimentsPlugin);

    {
        let mut editor = app.world_mut().resource_mut::<ExperimentEditorState>();
        editor.definition.duration_years = 2.0;
        editor.definition.dt_yr = 0.01;
        editor.definition.ensemble_runs = 4;
    }

    // 1. Launch single 3D run emits ImportSystemSeedJsonEvent
    app.world_mut()
        .resource_mut::<Messages<LaunchExperimentRunEvent>>()
        .write(LaunchExperimentRunEvent::default());
    app.update();
    assert_eq!(
        app.world()
            .resource::<Messages<ImportSystemSeedJsonEvent>>()
            .len(),
        1
    );

    // 2. Run headless Monte Carlo batch populates stats and A/B comparison
    app.world_mut()
        .resource_mut::<Messages<RunExperimentBatchEvent>>()
        .write(RunExperimentBatchEvent);
    app.update();

    let editor = app.world().resource::<ExperimentEditorState>();
    assert_eq!(editor.last_batch_runs.len(), 4);
    assert!(editor.last_batch_stats.is_some());
    assert!(format_experiment_config_text(editor).contains("EXPERIMENT:"));
    assert!(format_experiment_stats_text(editor).contains("MONTE CARLO DISTRIBUTION (4 Runs)"));
    assert!(format_experiment_compare_text(editor).contains("SIDE-BY-SIDE COMPARISON: Run #0"));

    // 3. Modal exclusion check
    let mut builder = PlanetBuilderState {
        is_open: true,
        ..default()
    };
    let mut exp_state = ExperimentEditorState {
        is_open: true,
        ..default()
    };
    {
        let mut states = ModalPanelStates {
            builder: Some(&mut builder),
            experiment_editor: Some(&mut exp_state),
            ..Default::default()
        };
        assert!(states.close_conflicting_modals(ActiveModalKind::ExperimentEditor));
    }
    assert!(!builder.is_open);
    assert!(exp_state.is_open);
}
