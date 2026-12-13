//! Integration tests for Milestone 22: Consequential Civilization Simulation.
//!
//! Verifies industrial pollution warming planetary climate, megastructure upkeep stalling
//! expansion when energy is overcommitted, interplanetary trade/diplomacy & resource wars,
//! and automated refugee migration during stellar brightening / runaway warming.

use bevy::prelude::*;

use protostellar::simulation::biology::{
    CivilizationNetwork, CivilizationSpecialization, CivilizationState, DiplomaticRelation,
    compute_energy_budget, compute_pollution_greenhouse_delta_k,
    step_civilization_demographics_and_climate_system,
    step_civilization_diplomacy_and_migration_system,
};
use protostellar::simulation::components::celestial::{
    BodyType, CelestialBody, CentralStar, Luminosity,
};
use protostellar::simulation::components::planetary::{ClimateRegime, PlanetaryClimate};
use protostellar::simulation::economy::{RingworldSegments, SpaceElevator};
use protostellar::simulation::resources::{SimTime, TimeWarp};
use protostellar::simulation::timeline::{
    CausalEventCategory, CausalEventGraph, TimelineBranchTree,
};

#[test]
fn industrial_pollution_warms_climate_while_ecological_scrubs_it() {
    assert_eq!(compute_pollution_greenhouse_delta_k(0.0), 0.0);
    assert!(compute_pollution_greenhouse_delta_k(1000.0) > 7.5);

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(SimTime {
            elapsed_years: 10.0,
            current_dt_yr: 5.0,
            step_count: 1,
            visual_time_secs: 0.0,
        })
        .insert_resource(TimeWarp {
            multiplier: 1.0,
            is_paused: false,
            step_once: false,
            is_reversed: false,
        })
        .add_systems(Update, step_civilization_demographics_and_climate_system);

    let ind_world = app
        .world_mut()
        .spawn((
            CivilizationState {
                specialization: CivilizationSpecialization::Industrial,
                industrial_pollution_ppm: 50.0,
                population_billions: 8.0,
                ..Default::default()
            },
            PlanetaryClimate {
                surface_temperature_k: 288.0,
                climate_regime: ClimateRegime::TemperateHabitable,
                ..Default::default()
            },
        ))
        .id();

    let eco_world = app
        .world_mut()
        .spawn((
            CivilizationState {
                specialization: CivilizationSpecialization::Ecological,
                industrial_pollution_ppm: 300.0,
                population_billions: 8.0,
                ..Default::default()
            },
            PlanetaryClimate {
                surface_temperature_k: 292.0,
                climate_regime: ClimateRegime::TemperateHabitable,
                ..Default::default()
            },
        ))
        .id();

    for _ in 0..4 {
        app.update();
    }

    let ind_temp = app
        .world()
        .get::<PlanetaryClimate>(ind_world)
        .expect("Industrial world climate")
        .surface_temperature_k;
    let eco_temp = app
        .world()
        .get::<PlanetaryClimate>(eco_world)
        .expect("Ecological world climate")
        .surface_temperature_k;
    let eco_ppm = app
        .world()
        .get::<CivilizationState>(eco_world)
        .expect("Ecological civ")
        .industrial_pollution_ppm;

    assert!(
        ind_temp > 291.0,
        "Industrial pollution must warm planetary surface temperature (got {ind_temp:.2} K)"
    );
    assert!(
        eco_ppm < 100.0 && eco_temp < 290.0,
        "Ecological specialization must scrub CO2 and cool climate (ppm={eco_ppm:.1}, T={eco_temp:.2} K)"
    );
}

#[test]
fn megastructure_upkeep_stalls_expansion_and_degrades_when_overcommitted() {
    let civ = CivilizationState {
        kardashev_level: 0.72,
        population_billions: 2.0,
        orbital_infrastructure: 0.30,
        specialization: CivilizationSpecialization::Industrial,
        ..Default::default()
    };
    let budget = compute_energy_budget(&civ, true, 4, 0.0, true);
    assert!(
        budget.online_ratio < 0.75,
        "Heavy megastructure upkeep without Dyson support must overcommit energy (online={:.2})",
        budget.online_ratio
    );

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(SimTime {
            elapsed_years: 20.0,
            current_dt_yr: 10.0,
            step_count: 1,
            visual_time_secs: 0.0,
        })
        .insert_resource(TimeWarp {
            multiplier: 1.0,
            is_paused: false,
            step_once: false,
            is_reversed: false,
        })
        .add_systems(Update, step_civilization_demographics_and_climate_system);

    app.world_mut().spawn((
        CentralStar,
        RingworldSegments {
            segment_count: 4,
            ..Default::default()
        },
    ));
    let world = app
        .world_mut()
        .spawn((
            CivilizationState {
                kardashev_level: 0.72,
                population_billions: 2.0,
                colony_cooldown_years: 100.0,
                ..Default::default()
            },
            SpaceElevator {
                completion_fraction: 0.80,
                ..Default::default()
            },
        ))
        .id();

    app.update();

    let updated_civ = app
        .world()
        .get::<CivilizationState>(world)
        .expect("Civ state");
    let updated_elev = app.world().get::<SpaceElevator>(world).expect("Elevator");
    assert!(updated_civ.megastructure_online_ratio < 0.80);
    assert!(
        updated_civ.colony_cooldown_years > 100.0,
        "Overcommitted megastructure upkeep must stall colony expansion cooldown"
    );
    assert!(
        updated_elev.completion_fraction < 0.80,
        "Neglected/underpowered Space Elevator must degrade slightly (got {:.3})",
        updated_elev.completion_fraction
    );
}

#[test]
fn diplomacy_trade_and_stellar_brightening_refugee_migration_work() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<CivilizationNetwork>()
        .init_resource::<CausalEventGraph>()
        .init_resource::<TimelineBranchTree>()
        .insert_resource(SimTime {
            elapsed_years: 500.0,
            current_dt_yr: 10.0,
            step_count: 1,
            visual_time_secs: 0.0,
        })
        .insert_resource(TimeWarp {
            multiplier: 1.0,
            is_paused: false,
            step_once: false,
            is_reversed: false,
        })
        .add_systems(Update, step_civilization_diplomacy_and_migration_system);

    // Brightening red-giant-bound host star (2.4 L_sun)
    app.world_mut().spawn((CentralStar, Luminosity(2.4)));

    let earth = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Earth".into(),
                body_type: BodyType::TerrestrialPlanet,
            },
            CivilizationState {
                population_billions: 10.0,
                mineral_stockpile: 120.0,
                stability: 0.82,
                megastructure_online_ratio: 1.0,
                ..Default::default()
            },
            PlanetaryClimate {
                surface_temperature_k: 332.0, // Overheating under stellar brightening
                ..Default::default()
            },
        ))
        .id();

    let mars_refuge = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Mars".into(),
                body_type: BodyType::TerrestrialPlanet,
            },
            CivilizationState {
                population_billions: 1.0,
                mineral_stockpile: 40.0,
                stability: 0.90,
                megastructure_online_ratio: 1.0,
                is_colony: true,
                ..Default::default()
            },
            PlanetaryClimate {
                surface_temperature_k: 285.0,
                ..Default::default()
            },
        ))
        .id();

    app.update();

    let net = app.world().resource::<CivilizationNetwork>();
    assert_eq!(net.active_treaties, 1);
    assert_eq!(net.relations[0].relation, DiplomaticRelation::Alliance);
    assert!(
        !net.trade_corridors.is_empty(),
        "Cooperating worlds must establish a live trade corridor"
    );
    assert!(
        net.total_refugees_relocated_b > 0.5,
        "Stellar brightening must trigger refugee evacuation (relocated={:.2}B)",
        net.total_refugees_relocated_b
    );

    let earth_pop = app
        .world()
        .get::<CivilizationState>(earth)
        .expect("Earth")
        .population_billions;
    let mars_pop = app
        .world()
        .get::<CivilizationState>(mars_refuge)
        .expect("Mars")
        .population_billions;
    assert!(earth_pop < 10.0 && mars_pop > 1.0);

    let summary = net.format_inspector_summary("Earth");
    assert!(summary.contains("DIPLOMACY, TRADE & MIGRATION"));
    assert!(summary.contains("Stellar Brightening"));

    let causal = app.world().resource::<CausalEventGraph>();
    assert!(
        causal
            .events
            .iter()
            .any(|e| e.category == CausalEventCategory::Civilization
                && e.title.contains("Refugee Exodus")),
        "Refugee migration must be recorded in CausalEventGraph"
    );
}

#[test]
fn civilization_policy_tradeoffs_shape_economy_pollution_defense_and_diplomacy() {
    use protostellar::simulation::biology::{CivilizationPolicy, compute_policy_trust_modifier};

    // 1. Policy diplomacy alignment vs friction
    assert!(
        compute_policy_trust_modifier(
            CivilizationPolicy::Conservation,
            CivilizationPolicy::Exploration
        ) > 0.0
    );
    assert!(
        compute_policy_trust_modifier(CivilizationPolicy::Growth, CivilizationPolicy::Conservation)
            < 0.0
    );
    assert!(
        compute_policy_trust_modifier(CivilizationPolicy::Defense, CivilizationPolicy::Defense)
            < -0.05
    );

    // 2. Demographics trade-offs across Growth, Conservation, Defense, and Exploration
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(SimTime {
            elapsed_years: 100.0,
            current_dt_yr: 10.0,
            step_count: 1,
            visual_time_secs: 0.0,
        })
        .insert_resource(TimeWarp {
            multiplier: 1.0,
            is_paused: false,
            step_once: false,
            is_reversed: false,
        })
        .add_systems(Update, step_civilization_demographics_and_climate_system);

    let spawn_with_policy = |world: &mut World, policy: CivilizationPolicy| {
        world
            .spawn((
                CivilizationState {
                    policy,
                    mineral_stockpile: 100.0,
                    industrial_pollution_ppm: 120.0,
                    stability: 0.75,
                    defense_readiness: 0.40,
                    colony_cooldown_years: 100.0,
                    ..Default::default()
                },
                PlanetaryClimate {
                    surface_temperature_k: 288.0,
                    ..Default::default()
                },
            ))
            .id()
    };

    let growth = spawn_with_policy(app.world_mut(), CivilizationPolicy::Growth);
    let cons = spawn_with_policy(app.world_mut(), CivilizationPolicy::Conservation);
    let defense = spawn_with_policy(app.world_mut(), CivilizationPolicy::Defense);
    let explore = spawn_with_policy(app.world_mut(), CivilizationPolicy::Exploration);

    app.update();

    let g = app
        .world()
        .get::<CivilizationState>(growth)
        .expect("growth");
    let c = app.world().get::<CivilizationState>(cons).expect("cons");
    let d = app.world().get::<CivilizationState>(defense).expect("def");
    let e = app.world().get::<CivilizationState>(explore).expect("exp");

    assert!(
        g.mineral_stockpile > c.mineral_stockpile
            && g.industrial_pollution_ppm > c.industrial_pollution_ppm,
        "Growth must mine more and pollute more than Conservation"
    );
    assert!(
        c.stability > g.stability,
        "Conservation must boost stability relative to Growth"
    );
    assert!(
        d.defense_readiness > g.defense_readiness,
        "Defense policy must increase planetary defense readiness"
    );
    assert!(
        e.colony_cooldown_years < g.colony_cooldown_years,
        "Exploration policy must shorten colony launch cooldown"
    );
    assert!(g.format_telemetry().contains("Policy: Growth"));
}
