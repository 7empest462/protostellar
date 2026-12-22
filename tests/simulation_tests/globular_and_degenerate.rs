//! Regression tests for Scenario #4 (Globular Cluster Core Collapse) and
//! Scenario #5 (The Degenerate & Black Hole Era).

use protostellar::simulation::components::{BodyType, CelestialBody, Mass};
use protostellar::simulation::resources::TimeWarp;
use protostellar::simulation::scenarios::{
    ActiveScenarioState, DeepTimeEpoch, DeepTimeRemnant, DegenerateEraState, GlobularClusterMember,
    GlobularClusterState, LoadScenarioEvent, ScenarioPreset, hawking_evap_log10_years,
    hawking_temperature_kelvin,
};

#[test]
fn test_globular_cluster_spawns_64_bodies_and_evolves_core_collapse() {
    let mut app = crate::create_simulation_test_app();
    app.world_mut().write_message(LoadScenarioEvent(
        ScenarioPreset::GlobularClusterCoreCollapse,
    ));
    app.update();
    app.update();

    assert_eq!(
        app.world().resource::<ActiveScenarioState>().current_preset,
        ScenarioPreset::GlobularClusterCoreCollapse
    );
    let member_count = {
        let world = app.world_mut();
        let mut q = world.query::<(&CelestialBody, &Mass, &GlobularClusterMember)>();
        q.iter(world).count()
    };
    assert_eq!(
        member_count, 64,
        "Globular Cluster must spawn 64 self-gravitating Plummer-sphere members"
    );

    // Unpause at high time warp (1000x) and verify the cluster stays bound around the central IMBH
    {
        let mut tw = app.world_mut().resource_mut::<TimeWarp>();
        tw.is_paused = false;
        tw.multiplier = 1000.0;
    }
    for _ in 0..30 {
        app.update();
    }
    let state = app.world().resource::<GlobularClusterState>();
    assert!(state.active);
    assert!(
        state.current_core_radius_au.is_finite() && state.current_core_radius_au > 0.0,
        "Core radius must stay finite and positive, got {}",
        state.current_core_radius_au
    );
    assert!(
        state.half_mass_radius_au < 2_500.0,
        "Globular cluster must remain gravitationally bound at high warp, got r_h = {:.1} AU",
        state.half_mass_radius_au
    );
    assert!(
        state.runaway_ejection_count <= 6,
        "Runaway ejections must stay rare instead of unbinding the whole cluster, got {}",
        state.runaway_ejection_count
    );
    assert!(
        state.central_imbh_mass_solar >= 45.0,
        "Central IMBH seed must be >= 45 M_sun, got {}",
        state.central_imbh_mass_solar
    );
}

#[test]
fn test_degenerate_era_hawking_physics_brown_dwarf_ignition_and_evaporation() {
    // 1. Verify Hawking temperature & evaporation timescale formulas
    let t_solar = hawking_temperature_kelvin(1.0);
    assert!((t_solar - 6.169e-8).abs() < 1e-10);
    let log_tau_solar = hawking_evap_log10_years(1.0);
    assert!((log_tau_solar - 67.3201).abs() < 0.01);

    // 2. Load Degenerate & Black Hole Era and verify initial population
    let mut app = crate::create_simulation_test_app();
    app.world_mut()
        .write_message(LoadScenarioEvent(ScenarioPreset::DegenerateBlackHoleEra));
    app.update();
    app.update();

    assert_eq!(
        app.world().resource::<ActiveScenarioState>().current_preset,
        ScenarioPreset::DegenerateBlackHoleEra
    );
    let initial_remnants = {
        let world = app.world_mut();
        let mut q = world.query::<(&CelestialBody, &DeepTimeRemnant)>();
        q.iter(world).count()
    };
    assert_eq!(
        initial_remnants, 28,
        "Degenerate Era must spawn 10 WDs + 6 Brown Dwarfs + 12 Black Holes = 28 remnants"
    );

    // 3. Advance through Degenerate Era -> Iron Star Epoch -> Black Hole Era
    {
        let mut tw = app.world_mut().resource_mut::<TimeWarp>();
        tw.is_paused = false;
        tw.multiplier = 100.0;
    }
    // Jump log10_years past brown-dwarf ignition & into Iron Star / Black Hole era
    app.world_mut()
        .resource_mut::<DegenerateEraState>()
        .log10_years = 34.0;
    app.update();
    app.update();

    let mid = app.world().resource::<DegenerateEraState>();
    assert_eq!(mid.epoch, DeepTimeEpoch::IronStarEpoch);
    assert_eq!(
        mid.brown_dwarf_ignitions, 3,
        "All 3 converging brown-dwarf pairs must ignite into late-era M-dwarfs"
    );
    assert!(
        mid.iron_star_count >= 10,
        "White dwarfs must transmute into Iron Stars by 10^34 yr"
    );

    // 4. Advance into Black Hole Era (10^72 yr): primordial & stellar BHs must evaporate in Hawking flashes!
    app.world_mut()
        .resource_mut::<DegenerateEraState>()
        .log10_years = 72.0;
    app.update();
    app.update();

    let late = app.world().resource::<DegenerateEraState>();
    assert_eq!(late.epoch, DeepTimeEpoch::BlackHoleEra);
    assert!(
        late.hawking_evaporations >= 5,
        "Micro/stellar black holes must evaporate via Hawking radiation by 10^72 yr, got {}",
        late.hawking_evaporations
    );
    assert!(
        late.active_black_holes > 0 && late.active_black_holes < 12,
        "Supermassive black holes must survive past 10^72 yr while smaller BHs evaporate, got {}",
        late.active_black_holes
    );
    let expected_bhs = late.active_black_holes;
    let remaining_bhs = {
        let world = app.world_mut();
        let mut q = world.query::<&CelestialBody>();
        q.iter(world)
            .filter(|b| b.body_type == BodyType::BlackHole)
            .count()
    };
    assert_eq!(remaining_bhs as u32, expected_bhs);
}
