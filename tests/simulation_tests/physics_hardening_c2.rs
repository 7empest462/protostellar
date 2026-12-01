//! Stage C2 Planetary Physics Hardening regression tests:
//! 1. Unified equilibrium mass-radius law prevents Gas/Ice giant radius bloating on mergers.
//! 2. Giant-planet minor-body capture routes to non-destructive `GiantMoonCapture`.
//! 3. Bound sub-Roche moons shatter into rings & `insert_sub_roche_moon` uses astrophysical units.
//! 4. Moon impacting Earth triggers real merger, magma-ocean heating, and large impact basin scar.

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::simulation::accretion::impact_regimes::{
    ImpactParams, ImpactRegime, classify_impact,
};
use protostellar::simulation::accretion::{
    AccretionMergeEvent, CollisionBounceEvent, MoonFormationEvent, RocheDisruptionEvent,
    TidalDisruptionEvent, process_accretion_and_collisions,
};
use protostellar::simulation::components::*;
use protostellar::simulation::resources::*;
use protostellar::utils::constants::*;

fn create_collision_test_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.init_resource::<SimulationConfig>()
        .init_resource::<DiskParameters>()
        .init_resource::<TimeWarp>()
        .init_resource::<SimTime>()
        .init_resource::<EnergyMonitor>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<TidalDisruptionPool>()
        .add_message::<AccretionMergeEvent>()
        .add_message::<MoonFormationEvent>()
        .add_message::<CollisionBounceEvent>()
        .add_message::<RocheDisruptionEvent>()
        .add_message::<TidalDisruptionEvent>()
        .add_systems(Update, process_accretion_and_collisions);
    app.world_mut().resource_mut::<SimTime>().current_dt_yr = 0.001;
    app.world_mut().resource_mut::<TimeWarp>().is_paused = false;
    app
}

#[test]
fn test_gas_and_ice_giant_merger_no_radius_bloat() {
    let mut app = create_collision_test_app();

    let jup_r = 0.000_477;
    let jupiter = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Jupiter".into(),
                body_type: BodyType::GasGiant,
            },
            Mass(JUPITER_MASS_SOLAR),
            Radius(jup_r),
            Temperature(165.0),
            Composition::solar_gas(),
            SimPosition(DVec3::new(5.2, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, 2.75)),
            SimAcceleration(DVec3::ZERO),
            SpinState::default(),
        ))
        .id();
    // Plunging comet right inside Jupiter's core
    app.world_mut().spawn((
        CelestialBody {
            name: "Shoemaker-Levy".into(),
            body_type: BodyType::Comet,
        },
        Mass(EARTH_MASS_SOLAR * 1e-6),
        Radius(EARTH_RADIUS_AU * 0.02),
        Temperature(110.0),
        Composition::icy(),
        SimPosition(DVec3::new(5.2 + jup_r * 0.2, 0.0, 0.0)),
        SimVelocity(DVec3::new(-1.0, 0.0, 2.75)),
        SimAcceleration(DVec3::ZERO),
        SpinState::default(),
    ));

    app.update();

    let new_r = app.world().get::<Radius>(jupiter).unwrap().0;
    assert!(
        (new_r - jup_r).abs() / jup_r < 0.05,
        "Jupiter must not bloat to 2.7 R_J on comet impact (expected ~{jup_r:.6} AU, got {new_r:.6} AU)"
    );

    // Also verify IceGiant equilibrium radius matches compressed 1400 kg/m^3 envelope
    let neptune_comp = Composition {
        metal_frac: 0.05,
        silicate_frac: 0.15,
        ice_frac: 0.65,
        organics_frac: 0.0,
        gas_frac: 0.15,
    };
    let r_nep = compute_planetary_equilibrium_radius_au(
        EARTH_MASS_SOLAR * 17.15,
        BodyType::IceGiant,
        &neptune_comp,
        EARTH_RADIUS_AU * 0.2,
    );
    let r_nep_re = r_nep / EARTH_RADIUS_AU;
    assert!(
        (3.0..=5.0).contains(&r_nep_re),
        "Neptune-mass IceGiant equilibrium radius should be ~3.8 R_earth (got {r_nep_re:.2} R_earth)"
    );
}

#[test]
fn test_giant_moon_capture_regime_is_non_destructive() {
    let params = ImpactParams {
        primary_mass: JUPITER_MASS_SOLAR,
        secondary_mass: EARTH_MASS_SOLAR * 1e-4,
        primary_radius_au: 0.000_477,
        secondary_radius_au: EARTH_RADIUS_AU * 0.05,
        primary_type: BodyType::GasGiant,
        secondary_type: BodyType::Comet,
        min_dist: 0.003,
        b: 0.5,
        v_rel: 1.5,
        v_esc: 12.0,
    };
    let regime = classify_impact(params, 0.0012);
    assert_eq!(
        regime,
        ImpactRegime::GiantMoonCapture,
        "Small comet outside gas giant Roche limit must classify as non-destructive GiantMoonCapture"
    );
}

#[test]
fn test_bound_sub_roche_moon_shatters_into_ring() {
    let mut app = create_collision_test_app();

    let jup_r = 0.000_477;
    let jupiter = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Saturn".into(),
                body_type: BodyType::GasGiant,
            },
            Mass(JUPITER_MASS_SOLAR * 0.30),
            Radius(jup_r * 0.84),
            Temperature(135.0),
            Composition::solar_gas(),
            SimPosition(DVec3::new(9.5, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, 2.0)),
            SimAcceleration(DVec3::ZERO),
            SpinState::default(),
        ))
        .id();

    let moon_dist = jup_r * 1.45; // Well outside physical contact (0.84*jup_r) but deeply inside Roche limit (~2.3*jup_r)
    app.world_mut().spawn((
        CelestialBody {
            name: "Sub-Roche Moon (Saturn)".into(),
            body_type: BodyType::Moon,
        },
        Mass(EARTH_MASS_SOLAR * 0.002),
        Radius(EARTH_RADIUS_AU * 0.12),
        Temperature(100.0),
        Composition::icy(),
        SimPosition(DVec3::new(9.5 + moon_dist, 0.0, 0.0)),
        SimVelocity(DVec3::new(0.0, 0.0, 2.0 + 3.5)),
        SimAcceleration(DVec3::ZERO),
        SatelliteOf {
            parent: jupiter,
            semi_major_axis_au: moon_dist,
            orbital_period_years: 0.002,
            true_anomaly: 0.0,
        },
    ));

    app.update();

    let roche_events = app
        .world()
        .resource::<Messages<RocheDisruptionEvent>>()
        .len();
    assert_eq!(
        roche_events, 1,
        "Bound sub-Roche moon must trigger RocheDisruptionEvent"
    );
    let ring = app
        .world()
        .get::<PlanetaryRingSystem>(jupiter)
        .expect("Parent giant must gain a PlanetaryRingSystem after sub-Roche moon disruption");
    assert!(ring.ring_mass_earth > 0.001);
}

#[test]
fn test_moon_impacting_earth_produces_magma_heating_and_giant_basin() {
    let mut app = create_collision_test_app();

    let earth = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Earth".into(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(EARTH_MASS_SOLAR),
            Radius(EARTH_RADIUS_AU),
            Temperature(288.0),
            Composition::rocky(),
            PlanetaryClimate {
                surface_temperature_k: 288.0,
                ..Default::default()
            },
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, 2.0 * std::f64::consts::PI)),
            SimAcceleration(DVec3::ZERO),
            SpinState::default(),
        ))
        .id();

    let moon_r = EARTH_RADIUS_AU * 0.59; // ~3800 km like the user's screenshot
    let moon = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "The Moon".into(),
                body_type: BodyType::Moon,
            },
            Mass(EARTH_MASS_SOLAR * 0.07),
            Radius(moon_r),
            Temperature(250.0),
            Composition::rocky(),
            SimPosition(DVec3::new(1.0 + EARTH_RADIUS_AU + moon_r * 0.6, 0.0, 0.0)),
            SimVelocity(DVec3::new(-1.5, 0.0, 2.0 * std::f64::consts::PI)),
            SimAcceleration(DVec3::ZERO),
            SatelliteOf {
                parent: earth,
                semi_major_axis_au: EARTH_RADIUS_AU + moon_r * 0.6,
                orbital_period_years: 0.001,
                true_anomaly: 0.0,
            },
        ))
        .id();

    app.update();

    let merges = app
        .world()
        .resource::<Messages<AccretionMergeEvent>>()
        .len();
    assert_eq!(
        merges, 1,
        "Moon colliding with Earth must trigger AccretionMergeEvent"
    );
    assert!(
        app.world().get_entity(moon).is_err(),
        "Impacted Moon must be despawned after merging into Earth"
    );

    let earth_temp = app.world().get::<Temperature>(earth).unwrap().0;
    let earth_clim_temp = app
        .world()
        .get::<PlanetaryClimate>(earth)
        .unwrap()
        .surface_temperature_k;
    assert!(
        earth_temp > 1000.0 && earth_clim_temp > 1000.0,
        "0.07 M_earth Moon striking Earth must heat crust into magma ocean (>1000 K; got T={earth_temp:.1} K, climate={earth_clim_temp:.1} K)"
    );

    let basins = app
        .world()
        .get::<PlanetaryBasins>(earth)
        .expect("Earth must record a PlanetaryBasins impact scar");
    let scar = basins.basins.last().expect("Latest impact scar present");
    assert!(
        scar.angular_radius > 0.25 && scar.melt_glow_fraction > 0.95,
        "Moon-scale impact must leave a massive glowing magma basin (radius={:.3} rad, glow={:.2})",
        scar.angular_radius,
        scar.melt_glow_fraction
    );
}
