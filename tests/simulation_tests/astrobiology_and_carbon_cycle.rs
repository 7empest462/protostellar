//! Integration tests for Milestone 24: Planetary Environment v2 & Astrobiology Ambiguity.
//!
//! Verifies carbonate-silicate negative feedback stabilization, 1D latitude-banded ice-albedo
//! hysteresis, M-dwarf UV photolysis abiotic O₂ false positives, and progressive follow-up
//! mission resolution (`RemoteSpectroscopy` → `Orbiter` → `AtmosphericProbe` → `SurfaceRover`).

use bevy::prelude::*;

use protostellar::simulation::biology::{
    AdvanceAstrobiologyMissionEvent, BiosignatureAssessment, BiosignatureFalsePositive,
    BiosignatureVerdict, FollowUpMissionTier, evaluate_biosignature_assessment,
    update_astrobiology_assessments_system,
};
use protostellar::simulation::components::celestial::{BodyType, CelestialBody};
use protostellar::simulation::components::planetary::BiosphereState;
use protostellar::simulation::thermodynamics::{
    CarbonSilicateCycleState, step_latitude_ebm_and_carbon_cycle,
};

#[test]
fn carbonate_silicate_thermostat_and_ice_albedo_hysteresis_work() {
    // 1. Warm planet: silicate weathering accelerates and draws down CO₂
    let mut warm_world = CarbonSilicateCycleState {
        co2_bar: 0.25,
        ..Default::default()
    };
    for _ in 0..8 {
        step_latitude_ebm_and_carbon_cycle(&mut warm_world, 1.35, 5778.0, true, 1.0, 0.5);
    }
    assert!(
        warm_world.silicate_weathering_bar_per_myr > warm_world.volcanic_outgassing_bar_per_myr,
        "Warm ocean world must weather CO₂ faster than volcanic outgassing"
    );
    assert!(
        warm_world.co2_bar < 0.25,
        "Carbonate-silicate negative feedback must draw down CO₂ on warm world (got {:.4} bar)",
        warm_world.co2_bar
    );

    // 2. Cold/snowball world: ice-albedo hysteresis locks high albedo and volcanic CO₂ builds up
    let mut cold_world = CarbonSilicateCycleState {
        co2_bar: 0.0004,
        ..Default::default()
    };
    for _ in 0..10 {
        step_latitude_ebm_and_carbon_cycle(&mut cold_world, 0.45, 5778.0, true, 1.5, 0.5);
    }
    assert!(
        cold_world.is_snowball_hysteresis_locked,
        "Low-insolation world must enter Snowball ice-albedo hysteresis branch"
    );
    assert!(
        cold_world.bands.global_albedo > 0.55,
        "Snowball world must exhibit elevated Bond albedo (got {:.2})",
        cold_world.bands.global_albedo
    );
    assert!(
        cold_world.co2_bar > 0.01,
        "Frozen planet must accumulate volcanic CO₂ while silicate weathering is halted (got {:.4} bar)",
        cold_world.co2_bar
    );
    assert!(cold_world.format_telemetry().contains("CARBON-SILICATE"));
}

#[test]
fn mdwarf_uv_photolysis_false_positive_is_flagged_ambiguous_and_debunked_by_rover() {
    // Simulate sterile ocean planet orbiting a cool 3000 K M-dwarf
    let mut mdwarf_world = CarbonSilicateCycleState::default();
    for _ in 0..6 {
        step_latitude_ebm_and_carbon_cycle(&mut mdwarf_world, 1.0, 3000.0, true, 1.0, 1.0);
    }
    assert!(
        mdwarf_world.abiotic_o2_bar >= 0.05,
        "M-dwarf UV photolysis must generate abiotic O₂ buildup (got {:.3} bar)",
        mdwarf_world.abiotic_o2_bar
    );

    // At RemoteSpectroscopy, the sterile M-dwarf world looks like an ambiguous candidate
    let remote = evaluate_biosignature_assessment(
        None,
        Some(&mdwarf_world),
        FollowUpMissionTier::RemoteSpectroscopy,
    );
    assert_eq!(remote.verdict, BiosignatureVerdict::AmbiguousCandidate);
    assert_eq!(
        remote.false_positive_flag,
        BiosignatureFalsePositive::AbioticO2Photolysis
    );
    assert!(remote.life_confidence_pct >= 30.0 && remote.life_confidence_pct <= 55.0);

    // Follow-up Surface Rover resolves the ambiguity and debunks the false positive
    let rover = evaluate_biosignature_assessment(
        None,
        Some(&mdwarf_world),
        FollowUpMissionTier::SurfaceRover,
    );
    assert_eq!(rover.verdict, BiosignatureVerdict::DebunkedFalsePositive);
    assert!(rover.life_confidence_pct < 10.0);
}

#[test]
fn ecs_follow_up_missions_confirm_living_biosphere_and_debunk_sterile_false_positive() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_message::<AdvanceAstrobiologyMissionEvent>()
        .add_systems(Update, update_astrobiology_assessments_system);

    let living_world = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Kepler-442b".into(),
                body_type: BodyType::SuperEarth,
            },
            BiosphereState {
                habitability_score: 0.90,
                biomass_coverage_frac: 0.72,
                oxygen_fraction: 0.21,
                ..Default::default()
            },
            CarbonSilicateCycleState::default(),
        ))
        .id();

    let false_pos_world = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "TRAPPIST-1d".into(),
                body_type: BodyType::TerrestrialPlanet,
            },
            CarbonSilicateCycleState {
                abiotic_o2_bar: 0.35,
                ..Default::default()
            },
        ))
        .id();

    // Initial pass attaches RemoteSpectroscopy assessments (both ambiguous!)
    app.update();
    let live_r0 = app
        .world()
        .get::<BiosignatureAssessment>(living_world)
        .expect("Living world assessment");
    let fp_r0 = app
        .world()
        .get::<BiosignatureAssessment>(false_pos_world)
        .expect("False-positive assessment");
    assert_eq!(live_r0.verdict, BiosignatureVerdict::AmbiguousCandidate);
    assert_eq!(fp_r0.verdict, BiosignatureVerdict::AmbiguousCandidate);

    // Dispatch 3 follow-up missions (Orbiter -> AtmosphericProbe -> SurfaceRover) to both worlds
    for _ in 0..3 {
        app.world_mut()
            .resource_mut::<Messages<AdvanceAstrobiologyMissionEvent>>()
            .write(AdvanceAstrobiologyMissionEvent {
                world_entity: living_world,
            });
        app.world_mut()
            .resource_mut::<Messages<AdvanceAstrobiologyMissionEvent>>()
            .write(AdvanceAstrobiologyMissionEvent {
                world_entity: false_pos_world,
            });
        app.update();
    }

    let live_final = app
        .world()
        .get::<BiosignatureAssessment>(living_world)
        .expect("Living final assessment");
    let fp_final = app
        .world()
        .get::<BiosignatureAssessment>(false_pos_world)
        .expect("False-positive final assessment");

    assert_eq!(live_final.mission_tier, FollowUpMissionTier::SurfaceRover);
    assert_eq!(live_final.verdict, BiosignatureVerdict::ConfirmedBiosphere);
    assert!(live_final.life_confidence_pct >= 95.0);
    assert!(live_final.n2o_detected);
    assert!(live_final.format_telemetry().contains("CONFIRMED LIFE"));

    assert_eq!(fp_final.mission_tier, FollowUpMissionTier::SurfaceRover);
    assert_eq!(fp_final.verdict, BiosignatureVerdict::DebunkedFalsePositive);
    assert!(fp_final.life_confidence_pct < 10.0);
}
