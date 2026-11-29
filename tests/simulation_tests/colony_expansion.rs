//! Milestone 9 regression tests: player-directed Terraform-Then-Colonize pipeline,
//! Colony Ark & Terraformer Vanguard flight and arrival, Expansion Policies (`ManualOnly`,
//! `ProtectedReserve`), and Colony Archetypes (`DomedOutpost`, `OrbitalMetropolis`).

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::simulation::biology::{
    CivilizationExpansionPolicy, CivilizationMilestoneEvent, CivilizationState,
    ColonizationStrategy, ColonyArchetype, ColonyFoundedEvent, ExpansionControlMode,
    PlanetaryExpansionDirective, WorldExpansionDirective, evolve_civilizations_system,
    progress_world_terraforming_directives_system,
};
use protostellar::simulation::components::*;
use protostellar::simulation::probes::{
    LaunchProbeRequest, ProbeStatus, ProbeType, ProbesPlugin, SpaceProbe,
};
use protostellar::simulation::resources::{SimTime, SimulationConfig, TimeWarp};
use protostellar::utils::constants::{EARTH_MASS_SOLAR, EARTH_RADIUS_AU};

fn setup_colony_expansion_app() -> (App, Entity, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(ProbesPlugin);
    app.insert_resource(SimulationConfig::default());
    app.insert_resource(CivilizationExpansionPolicy::default());
    app.insert_resource(SimTime {
        elapsed_years: 0.0,
        current_dt_yr: 0.0,
        step_count: 0,
        ..Default::default()
    });
    app.insert_resource(TimeWarp {
        is_paused: false,
        step_once: false,
        ..Default::default()
    });
    app.add_message::<CivilizationMilestoneEvent>();
    app.add_message::<ColonyFoundedEvent>();
    app.add_systems(
        Update,
        (
            evolve_civilizations_system,
            progress_world_terraforming_directives_system.after(evolve_civilizations_system),
        ),
    );

    app.world_mut().spawn((
        CentralStar,
        CelestialBody {
            name: "Sun".to_string(),
            body_type: BodyType::MainSequenceStar,
        },
        Mass(1.0),
        Radius(0.00465),
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
    ));

    let earth = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Earth".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(EARTH_MASS_SOLAR),
            Radius(EARTH_RADIUS_AU),
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(DVec3::ZERO),
            BiosphereState {
                habitability_score: 0.95,
                biomass_coverage_frac: 0.65,
                oxygen_fraction: 0.21,
                technosignature: 1.0,
                ..Default::default()
            },
            CivilizationState {
                kardashev_level: 1.40,
                stability: 0.92,
                colony_cooldown_years: 0.0,
                ..Default::default()
            },
        ))
        .id();

    let mars = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Mars".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(EARTH_MASS_SOLAR * 0.107),
            Radius(EARTH_RADIUS_AU * 0.532),
            SimPosition(DVec3::new(1.52, 0.0, 0.0)),
            SimVelocity(DVec3::ZERO),
            PlanetaryClimate {
                surface_temperature_k: 210.0,
                ..Default::default()
            },
            VolatileInventory {
                atmospheric_pressure_bar: 0.006,
                ocean_coverage_frac: 0.0,
                ..Default::default()
            },
        ))
        .id();

    let moon = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "The Moon".to_string(),
                body_type: BodyType::Moon,
            },
            Mass(EARTH_MASS_SOLAR * 0.0123),
            Radius(EARTH_RADIUS_AU * 0.273),
            SimPosition(DVec3::new(1.003, 0.0, 0.0)),
            SimVelocity(DVec3::ZERO),
            PlanetaryClimate {
                surface_temperature_k: 180.0,
                ..Default::default()
            },
            VolatileInventory::default(),
        ))
        .id();

    (app, earth, mars, moon)
}

#[test]
fn test_terraform_then_colonize_directive_launches_terraformer_then_colony_ark() {
    let (mut app, _earth, mars, moon) = setup_colony_expansion_app();

    // Protect The Moon so only Mars is targeted; set Mars to Terraform -> Colonize
    app.world_mut()
        .entity_mut(moon)
        .insert(PlanetaryExpansionDirective {
            directive: WorldExpansionDirective::ProtectedReserve,
            ..Default::default()
        });
    app.world_mut()
        .entity_mut(mars)
        .insert(PlanetaryExpansionDirective {
            directive: WorldExpansionDirective::TerraformThenColonize,
            archetype: ColonyArchetype::GardenSanctuary,
            strategy: ColonizationStrategy::TerraformFirst,
            terraforming_progress: 0.0,
            ark_dispatched: false,
            terraformer_dispatched: true,
        });
    app.world_mut().spawn(LaunchProbeRequest::terraformer(mars));

    // Advance simulation: Terraformer arrives, terraforms Mars to 100%, auto-launches Colony Ark,
    // and Colony Ark arrives to found an open-air Garden Sanctuary colony!
    for step in 0..80 {
        let dt = 2.0_f64;
        {
            let mut st = app.world_mut().resource_mut::<SimTime>();
            st.elapsed_years += dt;
            st.current_dt_yr = dt;
            st.step_count = step as u64 + 1;
        }
        app.update();
    }

    let mars_dir = app
        .world()
        .get::<PlanetaryExpansionDirective>(mars)
        .expect("Mars directive");
    assert!(
        mars_dir.terraforming_progress >= 0.99,
        "Mars terraforming progress must reach 100%, got {:.2}",
        mars_dir.terraforming_progress
    );
    assert!(
        mars_dir.ark_dispatched,
        "Completing TerraformThenColonize must automatically dispatch a Colony Ark"
    );

    let mars_civ = app
        .world()
        .get::<CivilizationState>(mars)
        .expect("Colony Ark must found a CivilizationState on terraformed Mars");
    assert!(mars_civ.is_colony);
    assert!(
        !mars_civ.is_domed_colony,
        "Fully terraformed Mars should receive an open-air colony, not a domed outpost"
    );

    let mars_climate = app.world().get::<PlanetaryClimate>(mars).expect("climate");
    assert!(
        mars_climate.surface_temperature_k > 265.0,
        "Terraformed Mars temperature should warm toward 288 K, got {:.1} K",
        mars_climate.surface_temperature_k
    );
    assert!(
        app.world().get::<CivilizationState>(moon).is_none(),
        "ProtectedReserve Moon must never be autonomously colonized"
    );
}

#[test]
fn test_manual_policy_blocks_autonomous_expansion_and_domed_metropolis_ark_sets_ring() {
    let (mut app, _earth, mars, moon) = setup_colony_expansion_app();

    // Set ManualOnly + DomedOutpost + OrbitalMetropolis
    {
        let mut policy = app
            .world_mut()
            .resource_mut::<CivilizationExpansionPolicy>();
        policy.mode = ExpansionControlMode::ManualOnly;
        policy.strategy = ColonizationStrategy::DomedOutpost;
        policy.archetype = ColonyArchetype::OrbitalMetropolis;
    }

    for step in 0..10 {
        {
            let mut st = app.world_mut().resource_mut::<SimTime>();
            st.elapsed_years += 1.0;
            st.current_dt_yr = 1.0;
            st.step_count = step as u64 + 1;
        }
        app.update();
    }

    let probe_count = app
        .world_mut()
        .query::<&SpaceProbe>()
        .iter(app.world())
        .count();
    assert_eq!(
        probe_count, 0,
        "ManualOnly expansion policy must block autonomous Colony Ark launches"
    );
    assert!(app.world().get::<CivilizationState>(mars).is_none());

    // Now manually launch a Colony Ark to The Moon!
    app.world_mut().spawn(LaunchProbeRequest::colony_ark(moon));
    for step in 0..25 {
        {
            let mut st = app.world_mut().resource_mut::<SimTime>();
            st.elapsed_years += 0.25;
            st.current_dt_yr = 0.25;
            st.step_count = 20 + step as u64;
        }
        app.update();
    }

    let mut ark_arrived = false;
    for p in app.world_mut().query::<&SpaceProbe>().iter(app.world()) {
        if p.probe_type == ProbeType::ColonyArk && p.status == ProbeStatus::InOrbit {
            ark_arrived = true;
        }
    }
    assert!(ark_arrived, "Manual Colony Ark must arrive in lunar orbit");

    let moon_civ = app
        .world()
        .get::<CivilizationState>(moon)
        .expect("Manual Colony Ark must establish a colony on The Moon");
    assert!(moon_civ.is_colony);
    assert!(
        moon_civ.is_domed_colony,
        "DomedOutpost strategy must establish a pressurized domed colony"
    );
    assert!(
        moon_civ.force_orbital_ring,
        "OrbitalMetropolis archetype must enable orbital habitat ring infrastructure"
    );
}
