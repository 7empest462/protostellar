//! Integration tests for Probe Mission Plans & Stored Scientific Observations.

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::game::ui::NotificationToast;
use protostellar::simulation::components::{
    BiosphereState, Composition, PlanetaryClimate, VolatileInventory,
};
use protostellar::simulation::economy::ScienceData;
use protostellar::simulation::probes::{
    ExportProbeMissionReportEvent, FlightComputer, ObservationTargetContext, ProbeMissionPlan,
    ProbeMissionPlannerState, ProbeMissionReport, ProbeStatus, ProbeSurveyTarget, ProbeType,
    SpaceProbe, credit_probe_mission_science_system, format_probe_mission_telemetry,
    handle_export_probe_mission_report_system, record_probe_mission_observation,
    summarize_observation_comparisons,
};

#[test]
fn probe_mission_plan_executes_instruments_consumes_budgets_and_completes_objectives() {
    let mut probe = SpaceProbe::new(ProbeType::Rover, 4);
    probe.status = ProbeStatus::Landed;
    probe.mission_plan = ProbeMissionPlan::for_survey_target(
        ProbeType::Rover,
        "Kepler-442b",
        ProbeSurveyTarget::BiosignaturesAndHabitats,
    );

    let comp = Composition::default();
    let climate = PlanetaryClimate {
        surface_temperature_k: 288.0,
        ..default()
    };
    let vol = VolatileInventory {
        atmospheric_pressure_bar: 1.05,
        ocean_coverage_frac: 0.62,
        ..default()
    };
    let bio = BiosphereState {
        biomass_coverage_frac: 0.35,
        ..default()
    };

    let initial_fuel = probe.mission_plan.fuel_dv_remaining_ms;
    // 3 mounted instruments × 2 target samples each = 6 observations to finish all objectives.
    for step in 0..6 {
        let ctx = ObservationTargetContext {
            target_name: "Kepler-442b",
            elapsed_years: 10.0 + f64::from(step) * 0.25,
            altitude_km: 0.0,
            heliocentric_au: 1.0,
            opt_comp: Some(&comp),
            opt_climate: Some(&climate),
            opt_vol: Some(&vol),
            opt_bio: Some(&bio),
        };
        let obs = record_probe_mission_observation(&mut probe, &ctx);
        assert!(obs.is_some(), "observation {step} should succeed");
    }

    assert_eq!(probe.observations.len(), 6);
    assert!(probe.mission_plan.fuel_dv_remaining_ms < initial_fuel);
    assert!(probe.mission_plan.mission_complete);
    assert_eq!(probe.mission_plan.objective_progress(), (3, 3));
    assert!(probe.mission_plan.pending_science_reward >= 200.0);

    // Verify ECS system credits pending mission science into ScienceData.
    let mut app = App::new();
    app.init_resource::<ScienceData>()
        .add_systems(Update, credit_probe_mission_science_system);
    let probe_ent = app.world_mut().spawn(probe).id();
    app.update();

    let sci = app.world().resource::<ScienceData>();
    assert!(sci.points >= 200.0);
    let updated_probe = app.world().get::<SpaceProbe>(probe_ent).unwrap();
    assert!((updated_probe.mission_plan.pending_science_reward).abs() < 1e-9);

    // Exhaust fuel and verify observation enters standby cleanly.
    let mut depleted = updated_probe.clone();
    depleted.mission_plan.fuel_dv_remaining_ms = 0.0;
    let ctx = ObservationTargetContext {
        target_name: "Kepler-442b",
        elapsed_years: 12.0,
        altitude_km: 0.0,
        heliocentric_au: 1.0,
        opt_comp: Some(&comp),
        opt_climate: Some(&climate),
        opt_vol: Some(&vol),
        opt_bio: Some(&bio),
    };
    assert!(record_probe_mission_observation(&mut depleted, &ctx).is_none());
    assert!(depleted.latest_assay.contains("Standby"));
}

#[test]
fn stored_observations_preserve_time_series_uncertainty_and_comparisons() {
    let mut probe = SpaceProbe::new(ProbeType::Orbiter, 9);
    probe.status = ProbeStatus::InOrbit;
    probe.mission_plan = ProbeMissionPlan::for_survey_target(
        ProbeType::Orbiter,
        "Venus Prime",
        ProbeSurveyTarget::AtmosphereAndClimate,
    );

    let comp = Composition::default();
    let vol = VolatileInventory {
        atmospheric_pressure_bar: 1.4,
        ..default()
    };

    for (idx, temp_k) in [285.0_f32, 295.0, 315.0, 345.0].into_iter().enumerate() {
        let climate = PlanetaryClimate {
            surface_temperature_k: temp_k,
            ..default()
        };
        let ctx = ObservationTargetContext {
            target_name: "Venus Prime",
            elapsed_years: 5.0 + (idx as f64) * 2.0,
            altitude_km: 850.0,
            heliocentric_au: 0.85,
            opt_comp: Some(&comp),
            opt_climate: Some(&climate),
            opt_vol: Some(&vol),
            opt_bio: None,
        };
        let _ = record_probe_mission_observation(&mut probe, &ctx);
    }

    assert_eq!(probe.observations.len(), 4);
    assert!(probe.observations[0].provenance.contains("Probe #9"));

    let comps = summarize_observation_comparisons(&probe.observations);
    let temp_comp = comps
        .iter()
        .find(|c| c.metric_name == "Surface Temperature")
        .expect("should compare first vs latest surface temperature");
    assert!(temp_comp.delta_value > 20.0);
    assert!(temp_comp.significance_sigma > 3.0);

    let hud = format_probe_mission_telemetry(&probe);
    assert!(hud.contains("MISSION PLAN"));
    assert!(hud.contains("Stored Observations: 4 records"));
    assert!(hud.contains("Trend ("));
}

#[test]
fn probe_mission_report_exports_json_and_csv_via_event() {
    let temp_dir = std::env::temp_dir().join(format!(
        "protostellar_probe_mission_export_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&temp_dir);

    let mut probe = SpaceProbe::new(ProbeType::Orbiter, 7);
    probe.status = ProbeStatus::InOrbit;
    probe.mission_plan = ProbeMissionPlan::for_survey_target(
        ProbeType::Orbiter,
        "Europa",
        ProbeSurveyTarget::SurfaceAndInterior,
    );
    let comp = Composition::default();
    let climate = PlanetaryClimate {
        surface_temperature_k: 110.0,
        ..default()
    };
    let vol = VolatileInventory {
        ocean_coverage_frac: 0.45,
        ..default()
    };
    for step in 0..3 {
        let ctx = ObservationTargetContext {
            target_name: "Europa",
            elapsed_years: 1.0 + f64::from(step),
            altitude_km: 500.0,
            heliocentric_au: 5.2,
            opt_comp: Some(&comp),
            opt_climate: Some(&climate),
            opt_vol: Some(&vol),
            opt_bio: None,
        };
        let _ = record_probe_mission_observation(&mut probe, &ctx);
    }

    let mut app = App::new();
    app.init_resource::<ProbeMissionPlannerState>()
        .init_resource::<NotificationToast>()
        .add_message::<ExportProbeMissionReportEvent>()
        .add_systems(Update, handle_export_probe_mission_report_system);

    let dummy_target = app.world_mut().spawn_empty().id();
    let probe_ent = app
        .world_mut()
        .spawn((
            probe,
            FlightComputer {
                target_entity: dummy_target,
                target_name: "Europa".to_string(),
                launch_pos: DVec3::ZERO,
                distance_to_target: 0.0,
                relative_speed: 0.0,
            },
        ))
        .id();

    app.world_mut()
        .write_message(ExportProbeMissionReportEvent {
            probe_entity: probe_ent,
            output_dir_override: Some(temp_dir.clone()),
        });
    app.update();

    let json_path = temp_dir.join("probe_007_mission_report.json");
    let csv_path = temp_dir.join("probe_007_observations.csv");
    assert!(json_path.exists());
    assert!(csv_path.exists());

    let report: ProbeMissionReport =
        serde_json::from_str(&std::fs::read_to_string(&json_path).expect("read json"))
            .expect("parse report json");
    assert_eq!(report.probe_id, 7);
    assert_eq!(report.target_name, "Europa");
    assert_eq!(report.observation_count, 3);

    let csv_raw = std::fs::read_to_string(&csv_path).expect("read csv");
    assert!(csv_raw.starts_with("seq_id,epoch_yr,probe_id,target,instrument"));
    assert_eq!(csv_raw.lines().count(), 4);

    let _ = std::fs::remove_dir_all(&temp_dir);
}
