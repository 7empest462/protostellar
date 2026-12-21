//! Regression tests covering the 22-bug project-wide audit pass.

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::game::ui::types::UiButtonAction;
use protostellar::simulation::biology::CivilizationState;
use protostellar::simulation::components::{
    BodyType, CelestialBody, CentralStar, Composition, IgnitionState, InternalDifferentiation,
    Luminosity, Mass, PlanetaryClimate, Radius, SimAcceleration, SimPosition, SimVelocity,
    SpinState, StellarEvolutionState, Temperature, VolatileInventory,
};
use protostellar::simulation::observatory::{
    AgendaEntry, CandidateHypothesis, FollowUpInstrument, ObserverPlatform, ScienceAgendaState,
    TargetPhysicalTruth, advance_science_agenda, start_followup_observation,
};
use protostellar::simulation::resources::{SimTime, SimulationConfig, TimeWarp};
use protostellar::simulation::scenarios::{
    CatalogSpawnMode, LoadScenarioEvent, REAL_WORLD_CATALOG, ScenarioPreset,
    SpawnCatalogObjectEvent,
};
use protostellar::simulation::serialization::{
    CelestialBodySave, SystemSaveData, load_system_from_file, save_system_to_file,
};
use protostellar::simulation::thermodynamics::{
    CarbonSilicateCycleState, step_latitude_ebm_and_carbon_cycle,
};

#[test]
fn domed_colony_survives_vacuum_and_extreme_cold_without_collapse() {
    let mut app = crate::create_simulation_test_app();
    let world = app.world_mut();
    world.resource_mut::<TimeWarp>().multiplier = 10.0;
    world.resource_mut::<TimeWarp>().is_paused = false;
    world.resource_mut::<SimTime>().current_dt_yr = 10.0;

    let mut domed_civ = CivilizationState::from_technosignature(0.72);
    domed_civ.is_colony = true;
    domed_civ.is_domed_colony = true;
    domed_civ.stability = 0.85;
    domed_civ.population_billions = 1.5;

    let colony_ent = world
        .spawn((
            CelestialBody {
                name: "Europa Dome".to_string(),
                body_type: BodyType::Moon,
            },
            SimPosition(DVec3::new(5.2, 0.0, 0.0)),
            SimVelocity(DVec3::ZERO),
            SimAcceleration::default(),
            Mass(2.4e-8),
            Radius(1.0e-5),
            Temperature(105.0),
            Composition::rocky(),
            VolatileInventory {
                delivered_water_m_earth: 0.2,
                ocean_coverage_frac: 0.0,
                atmospheric_pressure_bar: 0.0,
                cometary_impact_count: 0,
            },
            PlanetaryClimate {
                surface_temperature_k: 105.0,
                ..Default::default()
            },
            domed_civ,
        ))
        .id();

    for _ in 0..10 {
        app.update();
    }

    let civ = app
        .world()
        .get::<CivilizationState>(colony_ent)
        .expect("domed colony must remain present");
    assert!(
        civ.stability >= 0.70,
        "Domed colony should be shielded from vacuum/cold collapse, got stability={}",
        civ.stability
    );
}

#[test]
fn scenario_load_clears_reverse_time_and_step_once_flags() {
    let mut app = crate::create_simulation_test_app();
    {
        let mut tw = app.world_mut().resource_mut::<TimeWarp>();
        tw.is_reversed = true;
        tw.is_paused = true;
        tw.step_once = true;
        tw.multiplier = 5000.0;
    }
    app.world_mut()
        .write_message(LoadScenarioEvent(ScenarioPreset::SolarNebulaMmsn));
    app.update();

    let tw = app.world().resource::<TimeWarp>();
    assert!(
        !tw.is_reversed,
        "Loading a new scenario must clear time_warp.is_reversed"
    );
    assert!(
        !tw.step_once,
        "Loading a new scenario must clear time_warp.step_once"
    );
    assert!(!tw.is_paused, "Loading a new scenario must unpause time");
}

#[test]
fn catalog_spawns_stars_with_ignition_and_planets_with_differentiation() {
    let mut app = crate::create_simulation_test_app();
    app.update();

    let star_spec = REAL_WORLD_CATALOG
        .iter()
        .find(|spec| spec.body_type.is_star_or_remnant())
        .expect("catalog should contain at least one star");
    let planet_spec = REAL_WORLD_CATALOG
        .iter()
        .find(|spec| !spec.body_type.is_star_or_remnant())
        .expect("catalog should contain at least one planet");

    app.world_mut().write_message(SpawnCatalogObjectEvent {
        object_id: star_spec.id.to_string(),
        orbit_au: Some(12.0),
        spawn_mode: CatalogSpawnMode::OrbitStar,
    });
    app.world_mut().write_message(SpawnCatalogObjectEvent {
        object_id: planet_spec.id.to_string(),
        orbit_au: Some(2.0),
        spawn_mode: CatalogSpawnMode::OrbitStar,
    });
    app.update();

    let mut found_star_components = false;
    let mut found_planet_diff = false;
    let world = app.world_mut();
    let mut q = world.query::<(
        &CelestialBody,
        Option<&IgnitionState>,
        Option<&StellarEvolutionState>,
        Option<&InternalDifferentiation>,
        Option<&CentralStar>,
    )>();
    for (body, opt_ign, opt_evo, opt_diff, opt_central) in q.iter(world) {
        if body.name == star_spec.name && opt_central.is_none() {
            found_star_components = opt_ign.is_some() && opt_evo.is_some();
        }
        if body.name == planet_spec.name {
            found_planet_diff = opt_diff.is_some();
        }
    }

    assert!(
        found_star_components,
        "Catalog-spawned star '{}' must have IgnitionState and StellarEvolutionState",
        star_spec.name
    );
    assert!(
        found_planet_diff,
        "Catalog-spawned planet '{}' must have InternalDifferentiation",
        planet_spec.name
    );
}

#[test]
fn science_agenda_blocks_repeat_farming_once_candidate_is_resolved() {
    let mut agenda = ScienceAgendaState {
        available_hours: 100.0,
        max_hours: 100.0,
        selected_instrument: FollowUpInstrument::TransmissionSpec,
        ..Default::default()
    };
    agenda.entries.push(AgendaEntry {
        target_name: "Kepler-442b".to_string(),
        initial_hypothesis: CandidateHypothesis::AmbiguousBiosignature,
        current_hypothesis: CandidateHypothesis::AmbiguousBiosignature,
        uncertainty_pct: 10.0,
        follow_ups_completed: 0,
        was_overturned: false,
        resolution_note: String::new(),
    });

    let truth = TargetPhysicalTruth {
        is_gas_or_ice_giant: false,
        has_liquid_ocean: true,
        has_living_biosphere: false,
        has_strong_volcanism: true,
    };

    assert!(start_followup_observation(&mut agenda).is_ok());
    let first = advance_science_agenda(&mut agenda, ObserverPlatform::InSystemOrbit, 50.0, |_| {
        truth
    })
    .expect("first follow-up should complete");
    assert!(first.was_overturned);
    assert_eq!(agenda.total_overturns, 1);

    let repeat = start_followup_observation(&mut agenda);
    assert!(
        repeat.is_err(),
        "Resolved candidate with <= 5% uncertainty must reject repeat follow-ups"
    );
    assert_eq!(agenda.total_overturns, 1);
}

#[test]
fn carbon_cycle_save_roundtrip_and_bare_filename_save() {
    let mut body = CelestialBodySave {
        name: "Terra Nova".to_string(),
        carbon_cycle: Some(CarbonSilicateCycleState {
            co2_bar: 0.042,
            abiotic_o2_bar: 0.15,
            abiotic_ch4_ppm: 2.8,
            is_snowball_hysteresis_locked: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    body.body_type = BodyType::TerrestrialPlanet;

    let mut save = SystemSaveData::default();
    save.bodies.push(body);

    let json = serde_json::to_string(&save).expect("serialize SystemSaveData");
    let decoded: SystemSaveData = serde_json::from_str(&json).expect("deserialize SystemSaveData");
    let restored = decoded.bodies[0]
        .carbon_cycle
        .as_ref()
        .expect("carbon_cycle must round-trip in CelestialBodySave");
    assert!((restored.co2_bar - 0.042).abs() < 1e-6);
    assert!(restored.is_snowball_hysteresis_locked);

    let tmp_dir = std::env::temp_dir().join("protostellar_bare_save_test");
    std::fs::create_dir_all(&tmp_dir).expect("create temp test dir");
    let orig_dir = std::env::current_dir().expect("read cwd");
    std::env::set_current_dir(&tmp_dir).expect("chdir to temp dir");
    let res = save_system_to_file(&save, "bare_test_save.json");
    let loaded = load_system_from_file("bare_test_save.json");
    let _ = std::fs::remove_file("bare_test_save.json");
    std::env::set_current_dir(&orig_dir).expect("restore cwd");
    let _ = std::fs::remove_dir(&tmp_dir);

    assert!(
        res.is_ok(),
        "save_system_to_file must succeed on bare filenames: {res:?}"
    );
    assert!(
        loaded.is_ok(),
        "load_system_from_file must reload bare file"
    );
}

#[test]
fn carbon_cycle_small_dt_does_not_snap_relax() {
    let mut cycle = CarbonSilicateCycleState::default();
    cycle.bands.equatorial_temp_k = 600.0;
    let before = cycle.bands.equatorial_temp_k;
    step_latitude_ebm_and_carbon_cycle(&mut cycle, 1.0, 5778.0, true, 1.0, 1.0e-9);
    let delta = (before - cycle.bands.equatorial_temp_k).abs();
    assert!(
        delta < 1.0e-4,
        "Small dt must not snap-relax band temperature by 5%; delta={delta}"
    );
}

#[test]
fn all_recent_scenario_buttons_have_tooltips() {
    let actions = [
        UiButtonAction::LoadScenarioTidalDisruption,
        UiButtonAction::LoadScenarioStellarFlybyTheft,
        UiButtonAction::LoadScenarioPds70MoonFactory,
        UiButtonAction::LoadScenarioAlphaCentauriTriple,
        UiButtonAction::LoadScenarioDyingSunExodus,
        UiButtonAction::LoadScenarioBinaryWhiteDwarfTypeIa,
        UiButtonAction::LoadScenarioNeutronStarBlackHoleMerger,
        UiButtonAction::LoadScenarioBigBangCosmology,
    ];
    for action in actions {
        let tip = action.tooltip_description();
        assert!(
            !tip.is_empty(),
            "Scenario button {action:?} must have a non-empty hover tooltip"
        );
    }
}

#[test]
fn simulation_config_and_luminosity_types_available() {
    let _ = (
        SimulationConfig::default(),
        Luminosity(1.0),
        SpinState::default(),
    );
}
