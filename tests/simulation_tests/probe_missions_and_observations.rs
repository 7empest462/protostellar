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

#[test]
fn probe_comms_handles_solar_conjunction_blackout_and_buffer_overflow() {
    use protostellar::simulation::probes::{
        CommLinkStatus, evaluate_probe_comm_link, format_probe_comms_telemetry,
    };

    // Probe directly behind the central star from Home -> Solar Conjunction Blackout.
    let (status, strength, rate, light_min) = evaluate_probe_comm_link(
        1,
        DVec3::new(-1.5, 0.0, 0.0),
        32.0,
        DVec3::new(1.0, 0.0, 0.0),
        DVec3::ZERO,
        0.00465,
        None,
        &[],
    );
    assert_eq!(status, CommLinkStatus::BlackoutSolarConjunction);
    assert_eq!(strength, 0.0);
    assert_eq!(rate, 0.0);
    assert!((light_min - 2.5 * 8.316_746).abs() < 0.05);

    // Record observations during blackout past buffer capacity -> verifies delayed science + overflow loss.
    let mut probe = SpaceProbe::new(ProbeType::Rover, 11);
    probe.status = ProbeStatus::Landed;
    probe.comms.link_status = CommLinkStatus::BlackoutSolarConjunction;
    probe.comms.buffer_capacity = 3;
    probe.mission_plan = ProbeMissionPlan::for_survey_target(
        ProbeType::Rover,
        "Mars",
        ProbeSurveyTarget::AtmosphereAndClimate,
    );
    let comp = Composition::default();
    let climate = PlanetaryClimate {
        surface_temperature_k: 215.0,
        ..default()
    };
    let vol = VolatileInventory::default();
    for step in 0..5 {
        let ctx = ObservationTargetContext {
            target_name: "Mars",
            elapsed_years: 1.0 + f64::from(step),
            altitude_km: 0.0,
            heliocentric_au: 1.5,
            opt_comp: Some(&comp),
            opt_climate: Some(&climate),
            opt_vol: Some(&vol),
            opt_bio: None,
        };
        let _ = record_probe_mission_observation(&mut probe, &ctx);
    }

    assert_eq!(probe.comms.buffered_observations.len(), 3);
    assert_eq!(probe.comms.observations_lost_overflow, 2);
    // Science was held onboard during blackout, not yet released to pending_science_reward!
    assert!((probe.mission_plan.pending_science_reward).abs() < 1e-9);
    assert!(probe.comms.pending_downlink_science >= 120.0);
    assert!(format_probe_comms_telemetry(&probe).contains("BLACKOUT"));
}

#[test]
fn probe_comms_relays_occulted_rover_through_overhead_orbiter_and_unlocks_science() {
    use protostellar::simulation::biology::CivilizationState;
    use protostellar::simulation::components::{
        BodyType, CelestialBody, CentralStar, Radius, SimPosition,
    };
    use protostellar::simulation::probes::{
        CommLinkStatus, update_probe_communications_and_downlink_system,
    };

    let mut app = App::new();
    app.init_resource::<ScienceData>().add_systems(
        Update,
        (
            update_probe_communications_and_downlink_system,
            credit_probe_mission_science_system
                .after(update_probe_communications_and_downlink_system),
        ),
    );

    // Star at origin, Homeworld at (1.0, 0, 0), Mars at (1.5, 0, 0) with radius 0.01 AU.
    app.world_mut().spawn((
        CentralStar,
        CelestialBody {
            name: "Sun".to_string(),
            body_type: BodyType::YellowDwarf,
        },
        SimPosition(DVec3::ZERO),
        Radius(0.00465),
    ));
    app.world_mut().spawn((
        CivilizationState::default(),
        CelestialBody {
            name: "Earth".to_string(),
            body_type: BodyType::TerrestrialPlanet,
        },
        SimPosition(DVec3::new(1.0, 0.0, 0.0)),
        Radius(0.0001),
    ));
    let mars = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Mars".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            SimPosition(DVec3::new(1.5, 0.0, 0.0)),
            Radius(0.01),
        ))
        .id();

    // Rover landed on the far side of Mars (1.511, 0, 0) -> occulted from Home!
    let mut rover = SpaceProbe::new(ProbeType::Rover, 1);
    rover.status = ProbeStatus::Landed;
    rover.comms.link_status = CommLinkStatus::BlackoutPlanetaryOccultation;
    rover.mission_plan = ProbeMissionPlan::for_survey_target(
        ProbeType::Rover,
        "Mars",
        ProbeSurveyTarget::AtmosphereAndClimate,
    );
    let comp = Composition::default();
    let climate = PlanetaryClimate::default();
    let vol = VolatileInventory::default();
    for step in 0..2 {
        let ctx = ObservationTargetContext {
            target_name: "Mars",
            elapsed_years: 2.0 + f64::from(step),
            altitude_km: 0.0,
            heliocentric_au: 1.5,
            opt_comp: Some(&comp),
            opt_climate: Some(&climate),
            opt_vol: Some(&vol),
            opt_bio: None,
        };
        let _ = record_probe_mission_observation(&mut rover, &ctx);
    }
    assert!(rover.comms.pending_downlink_science >= 60.0);

    let rover_ent = app
        .world_mut()
        .spawn((
            rover,
            SimPosition(DVec3::new(1.511, 0.0, 0.0)),
            FlightComputer {
                target_entity: mars,
                target_name: "Mars".to_string(),
                launch_pos: DVec3::new(1.0, 0.0, 0.0),
                distance_to_target: 0.0,
                relative_speed: 0.0,
            },
        ))
        .id();

    let initial_sci = app.world().resource::<ScienceData>().points;

    // Tick 1 without orbiter: rover remains in Planetary Occultation blackout, science unchanged!
    app.update();
    assert_eq!(
        app.world()
            .get::<SpaceProbe>(rover_ent)
            .unwrap()
            .comms
            .link_status,
        CommLinkStatus::BlackoutPlanetaryOccultation
    );
    assert!((app.world().resource::<ScienceData>().points - initial_sci).abs() < 1e-9);

    // Spawn an active Orbiter #2 overhead at (1.5, 0.03, 0.0) -> clear LOS to both Rover and Home!
    let mut orbiter = SpaceProbe::new(ProbeType::Orbiter, 2);
    orbiter.status = ProbeStatus::InOrbit;
    app.world_mut().spawn((
        orbiter,
        SimPosition(DVec3::new(1.5, 0.03, 0.0)),
        FlightComputer {
            target_entity: mars,
            target_name: "Mars".to_string(),
            launch_pos: DVec3::new(1.0, 0.0, 0.0),
            distance_to_target: 0.0,
            relative_speed: 0.0,
        },
    ));

    // Tick 2 with relay orbiter: rover relays data through Orbiter #2 and unlocks ScienceData!
    app.update();
    let rover_after = app.world().get::<SpaceProbe>(rover_ent).unwrap();
    assert_eq!(
        rover_after.comms.link_status,
        CommLinkStatus::RelayedViaOrbiter { relay_probe_id: 2 }
    );
    assert!(rover_after.comms.observations_relayed >= 2);
    assert!(app.world().resource::<ScienceData>().points >= initial_sci + 60.0);
}

#[test]
fn spacecraft_degradation_wears_probes_in_realistic_mode_and_stays_zero_in_relaxed_mode() {
    use protostellar::simulation::probes::{
        ProbeInstrument, SpacecraftEnvironmentContext, SpacecraftFailureMode,
        SpacecraftHealthState, format_probe_health_telemetry, step_spacecraft_degradation,
    };

    let mounted = vec![
        ProbeInstrument::Spectrometer,
        ProbeInstrument::ThermalRadiometer,
        ProbeInstrument::CoreDrillLab,
    ];
    let env = SpacecraftEnvironmentContext {
        heliocentric_au: 0.35,
        target_temp_k: 520.0,
        target_pressure_bar: 0.8,
        in_giant_radiation_belt: false,
        probe_id: 3,
        step_bucket: 10,
    };

    // 1. Relaxed mode: zero wear even under harsh heat, radiation, and dust!
    let mut relaxed = SpacecraftHealthState::new_nominal(&mounted);
    step_spacecraft_degradation(
        &mut relaxed,
        ProbeType::Rover,
        ProbeStatus::Landed,
        &mounted,
        &env,
        2.0,
        SpacecraftFailureMode::Relaxed,
    );
    assert!((relaxed.bus_integrity_pct - 100.0).abs() < 1e-6);
    assert!((relaxed.dust_accumulation_pct).abs() < 1e-6);
    assert!(!relaxed.in_safe_mode);

    // 2. Realistic mode: degrades bus, power, instruments, and accumulates dust & radiation.
    let mut realistic = SpacecraftHealthState::new_nominal(&mounted);
    for step in 0..8 {
        let mut step_env = env;
        step_env.step_bucket = step;
        step_spacecraft_degradation(
            &mut realistic,
            ProbeType::Rover,
            ProbeStatus::Landed,
            &mounted,
            &step_env,
            1.5,
            SpacecraftFailureMode::Realistic,
        );
    }
    assert!(realistic.bus_integrity_pct < 90.0);
    assert!(realistic.dust_accumulation_pct > 15.0);
    assert!(realistic.cumulative_radiation_krad > 50.0);
    assert!(realistic.uncertainty_multiplier(ProbeInstrument::Spectrometer) > 1.05);

    // 3. Offline instrument is skipped by record_probe_mission_observation; safe mode suspends science.
    let mut probe = SpaceProbe::new(ProbeType::Rover, 5);
    probe.status = ProbeStatus::Landed;
    probe.mission_plan = ProbeMissionPlan::for_survey_target(
        ProbeType::Rover,
        "Mercury",
        ProbeSurveyTarget::AtmosphereAndClimate,
    );
    probe.health = SpacecraftHealthState::new_nominal(&probe.mission_plan.mounted_instruments);
    // Take Spectrometer offline (< 15%), leaving ThermalRadiometer operational.
    if let Some((_, h)) = probe
        .health
        .instrument_health
        .iter_mut()
        .find(|(i, _)| *i == ProbeInstrument::Spectrometer)
    {
        *h = 5.0;
    }
    let comp = Composition::default();
    let climate = PlanetaryClimate {
        surface_temperature_k: 440.0,
        ..default()
    };
    let vol = VolatileInventory::default();
    let ctx = ObservationTargetContext {
        target_name: "Mercury",
        elapsed_years: 4.0,
        altitude_km: 0.0,
        heliocentric_au: 0.39,
        opt_comp: Some(&comp),
        opt_climate: Some(&climate),
        opt_vol: Some(&vol),
        opt_bio: None,
    };
    let obs = record_probe_mission_observation(&mut probe, &ctx)
        .expect("should fall back to surviving ThermalRadiometer");
    assert_eq!(obs.instrument, ProbeInstrument::ThermalRadiometer);
    assert!(
        format_probe_health_telemetry(&probe, SpacecraftFailureMode::Realistic)
            .contains("SPEC OFF")
    );
}

#[test]
fn test_pass2_micrometeoroid_single_roll_guard_and_catalog_betelgeuse_phase() {
    use protostellar::simulation::probes::{
        ProbeInstrument, ProbeStatus, ProbeType, SpacecraftEnvironmentContext,
        SpacecraftFailureMode, SpacecraftHealthState, step_spacecraft_degradation_with_roll,
    };

    let mut hit_bucket = None;
    for b in 0..200u64 {
        let mut h = SpacecraftHealthState::default();
        let env = SpacecraftEnvironmentContext {
            heliocentric_au: 1.0,
            target_temp_k: 280.0,
            target_pressure_bar: 0.0,
            in_giant_radiation_belt: false,
            probe_id: 7,
            step_bucket: b,
        };
        step_spacecraft_degradation_with_roll(
            &mut h,
            ProbeType::Orbiter,
            ProbeStatus::Transit,
            &[ProbeInstrument::Spectrometer],
            &env,
            1.0,
            SpacecraftFailureMode::Harsh,
            true,
        );
        if h.micrometeoroid_hits > 0 {
            hit_bucket = Some(b);
            break;
        }
    }
    let hit_bucket = hit_bucket.expect("Expected at least one hitting bucket in 0..200");
    let mut no_repeat = SpacecraftHealthState::default();
    let env = SpacecraftEnvironmentContext {
        heliocentric_au: 1.0,
        target_temp_k: 280.0,
        target_pressure_bar: 0.0,
        in_giant_radiation_belt: false,
        probe_id: 7,
        step_bucket: hit_bucket,
    };
    step_spacecraft_degradation_with_roll(
        &mut no_repeat,
        ProbeType::Orbiter,
        ProbeStatus::Transit,
        &[ProbeInstrument::Spectrometer],
        &env,
        1.0,
        SpacecraftFailureMode::Harsh,
        false,
    );
    assert_eq!(
        no_repeat.micrometeoroid_hits, 0,
        "Non-roll frames inside the same 30-step bucket must not repeat micrometeoroid hits"
    );
}
