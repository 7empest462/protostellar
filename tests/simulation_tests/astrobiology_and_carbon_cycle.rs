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

#[test]
fn biosphere_evolution_progresses_through_goe_complex_life_extinction_and_biosignatures() {
    use protostellar::simulation::biology::{
        BiosignatureFalsePositive, BiosphereEnvironmentInput, BiosphereEra,
        BiosphereEvolutionState, FollowUpMissionTier, apply_biosphere_evolution_to_assessment,
        evaluate_biosignature_assessment, step_biosphere_evolution,
    };
    use protostellar::simulation::components::BiosphereState;

    let mut evo = BiosphereEvolutionState::default();
    let temperate_env = BiosphereEnvironmentInput {
        surface_temp_k: 288.0,
        ocean_coverage_frac: 0.65,
        volcanic_activity: 0.6,
        impact_shock: 0.0,
        stellar_flux_earth: 1.0,
        industrial_pollution_ppm: 0.0,
        habitability_score: 0.90,
    };

    // 1. First step: abiogenesis -> ChemotrophicMicrobes (anoxic CH4 world, ambiguous remotely).
    let m1 = step_biosphere_evolution(&mut evo, &temperate_env, 1.0);
    assert!(m1.is_some());
    assert_eq!(evo.dominant_era, BiosphereEra::ChemotrophicMicrobes);

    let bio_stub = BiosphereState {
        biomass_coverage_frac: 0.10,
        ..Default::default()
    };
    let mut remote_assess = evaluate_biosignature_assessment(
        Some(&bio_stub),
        None,
        FollowUpMissionTier::RemoteSpectroscopy,
    );
    apply_biosphere_evolution_to_assessment(&mut remote_assess, &evo);
    assert_eq!(
        remote_assess.false_positive_flag,
        BiosignatureFalsePositive::SerpentinizationCh4
    );

    // 2. Long-term temperate evolution -> Great Oxidation Event -> ComplexMulticellular + Red-Edge.
    for _ in 0..45 {
        let _ = step_biosphere_evolution(&mut evo, &temperate_env, 1.5);
    }
    assert!(evo.great_oxidation_triggered);
    assert_eq!(evo.dominant_era, BiosphereEra::ComplexMulticellular);
    assert!(evo.biogenic_o2_bar >= 0.14);
    assert!(evo.red_edge_strength >= 0.40);
    assert!(evo.format_telemetry().contains("BIOSPHERE EVOLUTION"));

    // 3. Acute impact shock -> Mass Extinction & PostExtinctionRecovery.
    let pre_ext_bio = evo.biodiversity_index;
    let impact_env = BiosphereEnvironmentInput {
        impact_shock: 0.90,
        ..temperate_env
    };
    let ext_note = step_biosphere_evolution(&mut evo, &impact_env, 0.5);
    assert!(ext_note.is_some_and(|n| n.contains("Mass Extinction")));
    assert_eq!(evo.dominant_era, BiosphereEra::PostExtinctionRecovery);
    assert_eq!(evo.extinction_events_count, 1);
    assert!(evo.biodiversity_index < pre_ext_bio * 0.70);

    // 4. Recovery under stable temperate conditions rebounds out of PostExtinctionRecovery.
    for _ in 0..25 {
        let _ = step_biosphere_evolution(&mut evo, &temperate_env, 1.0);
    }
    assert_ne!(evo.dominant_era, BiosphereEra::PostExtinctionRecovery);
    assert!(evo.ecosystem_health > 0.65);
}

#[test]
fn mass_extinctions_scale_with_resilience_cause_and_recovery_time() {
    use protostellar::simulation::biology::{
        BiosphereEnvironmentInput, BiosphereEra, BiosphereEvolutionState, step_biosphere_evolution,
    };

    let healthy = |resilience: f32| BiosphereEvolutionState {
        dominant_era: BiosphereEra::ComplexMulticellular,
        biodiversity_index: 0.80,
        ecosystem_health: 0.85,
        net_primary_productivity: 0.90,
        resilience,
        ..Default::default()
    };
    let impact_env = BiosphereEnvironmentInput {
        surface_temp_k: 288.0,
        ocean_coverage_frac: 0.40,
        volcanic_activity: 0.5,
        impact_shock: 0.9,
        stellar_flux_earth: 1.0,
        industrial_pollution_ppm: 0.0,
        habitability_score: 0.90,
    };

    // Fragile vs resilient biospheres under the same impact.
    let mut fragile = healthy(0.10);
    let mut robust = healthy(0.90);
    step_biosphere_evolution(&mut fragile, &impact_env, 0.5);
    step_biosphere_evolution(&mut robust, &impact_env, 0.5);
    assert!(fragile.last_extinction_severity > robust.last_extinction_severity);
    assert!(fragile.recovery_timer_myr > robust.recovery_timer_myr);
    assert_eq!(fragile.last_extinction_cause, "Impact Winter");
    assert_eq!(fragile.dominant_era, BiosphereEra::PostExtinctionRecovery);

    // Flood-basalt volcanism triggers its own extinction with the right cause.
    let mut traps = healthy(0.4);
    let volcanic_env = BiosphereEnvironmentInput {
        impact_shock: 0.0,
        volcanic_activity: 2.0,
        ..impact_env
    };
    let note = step_biosphere_evolution(&mut traps, &volcanic_env, 0.5).expect("extinction note");
    assert!(note.contains("Mass Extinction") && note.contains("Flood-Basalt Volcanism"));
    assert!(traps.format_telemetry().contains("Resilience"));
}

#[test]
fn ecological_succession_orders_guilds_and_differentiates_extinction_shocks() {
    use protostellar::simulation::biology::{
        BiosphereEnvironmentInput, BiosphereEra, BiosphereEvolutionState, EcologicalGuilds,
        apply_guild_extinction_shock, step_biosphere_evolution_with_uv,
    };

    let temperate = BiosphereEnvironmentInput {
        surface_temp_k: 288.0,
        ocean_coverage_frac: 0.65,
        volcanic_activity: 0.6,
        impact_shock: 0.0,
        stellar_flux_earth: 1.0,
        industrial_pollution_ppm: 0.0,
        habitability_score: 0.90,
    };

    // 1. Succession from abiotic -> microbes -> marine producers -> land plants -> consumers.
    let mut evo = BiosphereEvolutionState::default();
    step_biosphere_evolution_with_uv(&mut evo, &temperate, 0.0, 1.0);
    assert!(evo.guilds.microbes > 0.20);
    assert_eq!(evo.guilds.land_plants, 0.0);
    assert_eq!(evo.guilds.consumers, 0.0);

    for _ in 0..18 {
        step_biosphere_evolution_with_uv(&mut evo, &temperate, 0.0, 2.0);
    }
    assert_eq!(evo.dominant_era, BiosphereEra::ComplexMulticellular);
    assert!(evo.guilds.marine_producers > 0.45);
    assert!(evo.guilds.land_plants > 0.35);
    assert!(evo.guilds.consumers > 0.25);
    assert!(evo.red_edge_strength > 0.30);
    assert!(evo.format_telemetry().contains("Guilds:"));

    // 2. Impact winter hits land_plants & consumers far harder than microbes.
    let mut impact_guilds = EcologicalGuilds::seed_for_era(BiosphereEra::ComplexMulticellular);
    let pre_micro = impact_guilds.microbes;
    let pre_fauna = impact_guilds.consumers;
    apply_guild_extinction_shock(&mut impact_guilds, 0.65, "Impact Winter");
    let micro_survival = impact_guilds.microbes / pre_micro;
    let fauna_survival = impact_guilds.consumers / pre_fauna;
    assert!(
        micro_survival > fauna_survival + 0.40,
        "Microbes ({micro_survival:.2}) must survive impact winter far better than fauna ({fauna_survival:.2})"
    );

    // 3. Supernova UV / ozone depletion selectively suppresses land_plants over marine_producers.
    let mut uv_guilds = EcologicalGuilds::seed_for_era(BiosphereEra::ComplexMulticellular);
    let pre_marine = uv_guilds.marine_producers;
    let pre_flora = uv_guilds.land_plants;
    apply_guild_extinction_shock(&mut uv_guilds, 0.60, "Supernova UV / Ozone Loss");
    assert!(
        uv_guilds.marine_producers / pre_marine > uv_guilds.land_plants / pre_flora + 0.30,
        "Deep marine producers must act as UV refugia over exposed land plants"
    );
}

#[test]
fn complete_biosphere_collapse_is_recorded_as_sterilization_event() {
    use protostellar::simulation::biology::{
        BiosphereEnvironmentInput, BiosphereEra, BiosphereEvolutionState, step_biosphere_evolution,
    };
    use protostellar::simulation::timeline::{CausalEventCategory, CausalEventGraph};

    let mut state = BiosphereEvolutionState {
        dominant_era: BiosphereEra::ComplexMulticellular,
        ecosystem_health: 0.10,
        biodiversity_index: 0.15,
        net_primary_productivity: 0.10,
        ..Default::default()
    };
    let hostile_environment = BiosphereEnvironmentInput {
        surface_temp_k: 400.0,
        ocean_coverage_frac: 0.0,
        volcanic_activity: 0.0,
        impact_shock: 0.0,
        stellar_flux_earth: 3.0,
        industrial_pollution_ppm: 0.0,
        habitability_score: 0.0,
    };

    let note = (0..40)
        .find_map(|_| step_biosphere_evolution(&mut state, &hostile_environment, 0.5))
        .expect("Collapse should emit a sterilization transition");
    assert!(note.contains("Complete biosphere sterilization"));
    assert_eq!(state.dominant_era, BiosphereEra::Abiotic);

    let mut causal = CausalEventGraph::default();
    protostellar::simulation::biology::biosphere_evolution::record_biosphere_timeline_event(
        &mut causal,
        1_000_000.0,
        "Main",
        "Gaia",
        &state,
        &note,
        None,
    );
    assert_eq!(
        causal.events[0].category,
        CausalEventCategory::BiosphereSterilization
    );
    assert!(causal.events[0].detail.contains("Ecosystem health"));
}
