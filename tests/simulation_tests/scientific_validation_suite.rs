//! Integration tests for the Scientific Validation Benchmark Suite (#4).

use bevy::prelude::*;
use protostellar::game::ui::NotificationToast;
use protostellar::simulation::validation::{
    RunScientificValidationEvent, ValidationSuiteReport, handle_run_scientific_validation_system,
    run_scientific_validation_suite,
};

#[test]
fn scientific_validation_suite_passes_all_reference_benchmarks_and_conservation_bounds() {
    let report = run_scientific_validation_suite();
    assert_eq!(report.total_benchmarks, 6);
    assert_eq!(
        report.failed_count,
        0,
        "All validation benchmarks must pass; failures: {:?}",
        report
            .results
            .iter()
            .filter(|r| !r.passed)
            .collect::<Vec<_>>()
    );
    assert_eq!(report.passed_count, 6);

    let orb = report
        .results
        .iter()
        .find(|r| r.id == "orb_earth_sun_5yr")
        .expect("Earth-Sun conservation benchmark");
    assert!(
        orb.conservation_drift_pct.is_some_and(|d| d < 0.01),
        "Symplectic energy/L drift should be < 0.01%, got {:?}",
        orb.conservation_drift_pct
    );

    let gr = report
        .results
        .iter()
        .find(|r| r.id == "rel_mercury_1pn")
        .expect("Mercury GR benchmark");
    assert!(gr.relative_error_pct < 1.0);

    let md = report.format_markdown_summary();
    assert!(md.contains("Scientific Validation Benchmark Report"));
    assert!(md.contains("6/6 Passed"));
}

#[test]
fn scientific_validation_event_exports_json_and_markdown_reports() {
    let temp_dir = std::env::temp_dir().join(format!(
        "protostellar_validation_suite_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&temp_dir);

    let mut app = App::new();
    app.init_resource::<NotificationToast>()
        .add_message::<RunScientificValidationEvent>()
        .add_systems(Update, handle_run_scientific_validation_system);

    app.world_mut().write_message(RunScientificValidationEvent {
        output_dir_override: Some(temp_dir.clone()),
    });
    app.update();

    let json_path = temp_dir.join("validation_suite_report.json");
    let md_path = temp_dir.join("validation_suite_report.md");
    assert!(json_path.exists());
    assert!(md_path.exists());

    let parsed: ValidationSuiteReport =
        serde_json::from_str(&std::fs::read_to_string(&json_path).expect("read validation json"))
            .expect("parse validation json");
    assert_eq!(parsed.passed_count, 6);
    assert_eq!(parsed.failed_count, 0);

    let toast = app.world().resource::<NotificationToast>();
    assert!(toast.message.contains("6/6 Passed"));

    let _ = std::fs::remove_dir_all(&temp_dir);
}
