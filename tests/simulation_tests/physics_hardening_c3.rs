//! Stage C3 Planetary Physics Hardening regression tests:
//! 1. Satellite real eccentricity & host-raised tidal orbital migration (`da/dt` + spin braking).
//! 2. Realistic core secular cooling (Earth dynamo survives 4.5 Gyr) & tidal core heat equilibrium.
//! 3. Smooth terraforming albedo convergence without 2-frame 360 K flip-flop oscillation.
//! 4. Hot water world surface-ice albedo & Io whole-word volcanism name match.
//! 5. High-warp space weather smoothly averages coronal activity instead of 30 Hz CME strobing.

use std::f64::consts::PI;

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::simulation::components::*;
use protostellar::simulation::resources::*;
use protostellar::simulation::space_weather::{StellarFlareState, update_stellar_flares_system};
use protostellar::simulation::terraforming::{
    TerraformingAtmosphere, update_body_terraforming_climate_with_radius,
};
use protostellar::simulation::thermodynamics::{StarIgnitionEvent, update_thermodynamics};
use protostellar::simulation::tides::{
    TidalConfig, TidalState, calculate_host_tidal_migration_rate_au_yr, compute_volcanic_state,
    update_tidal_evolution,
};
use protostellar::utils::constants::*;

#[test]
fn test_satellite_real_eccentricity_and_host_tidal_migration() {
    // 1. Unit check on Goldreich-Soter host-raised da/dt signs:
    // Super-synchronous Earth-Moon (Omega_Earth > n_Moon) -> da/dt > 0 (recession)
    let n_moon = 2.0 * PI / (27.32 / 365.25);
    let omega_earth = 2.0 * PI / (1.0 / 365.25);
    let da_dt_moon = calculate_host_tidal_migration_rate_au_yr(
        0.003,
        EARTH_MASS_SOLAR * 0.0123,
        EARTH_MASS_SOLAR,
        EARTH_RADIUS_AU,
        0.00257,
        n_moon,
        omega_earth,
    );
    assert!(
        da_dt_moon > 0.0,
        "Super-synchronous Earth-Moon must recede (da/dt > 0, got {da_dt_moon:.3e})"
    );

    // Sub-synchronous Mars-Phobos (Omega_Mars < n_Phobos) -> da/dt < 0 (inspiral)
    let n_phobos = 2.0 * PI / (0.3189 / 365.25);
    let omega_mars = 2.0 * PI / (1.026 / 365.25);
    let da_dt_phobos = calculate_host_tidal_migration_rate_au_yr(
        0.001,
        EARTH_MASS_SOLAR * 1.8e-9,
        EARTH_MASS_SOLAR * 0.107,
        EARTH_RADIUS_AU * 0.532,
        6.27e-5,
        n_phobos,
        omega_mars,
    );
    assert!(
        da_dt_phobos < 0.0,
        "Sub-synchronous Mars-Phobos must inspiral (da/dt < 0, got {da_dt_phobos:.3e})"
    );

    // 2. Integration test: eccentric moon around a fast-spinning planet recedes, slows host spin,
    //    and reports real orbital eccentricity (not hardcoded 0.01).
    let mut app = App::new();
    app.init_resource::<SimulationConfig>()
        .init_resource::<TimeWarp>()
        .init_resource::<SimTime>()
        .init_resource::<TidalConfig>()
        .add_systems(Update, update_tidal_evolution);
    app.world_mut().resource_mut::<SimTime>().current_dt_yr = 50.0;
    app.world_mut().resource_mut::<TimeWarp>().multiplier = 100.0;

    let mut host_spin = SpinState::default();
    host_spin.set_period_and_tilt(8.0, 0.0, EARTH_MASS_SOLAR, EARTH_RADIUS_AU);
    let host = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Proto-Earth".into(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(EARTH_MASS_SOLAR),
            Radius(EARTH_RADIUS_AU),
            Composition::rocky(),
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(DVec3::ZERO),
            host_spin,
        ))
        .id();

    let a_init = EARTH_RADIUS_AU * 6.0;
    let mu = G_ASTRO * (EARTH_MASS_SOLAR * 1.0123);
    let v_ecc = (mu / a_init * 1.25).sqrt(); // periapsis with e = 0.25!
    let moon = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Eccentric Moon".into(),
                body_type: BodyType::Moon,
            },
            Mass(EARTH_MASS_SOLAR * 0.0123),
            Radius(EARTH_RADIUS_AU * 0.27),
            Composition::rocky(),
            SimPosition(DVec3::new(1.0 + a_init, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, v_ecc)),
            SpinState::default(),
            SatelliteOf {
                parent: host,
                semi_major_axis_au: a_init,
                orbital_period_years: 2.0 * PI * (a_init.powi(3) / mu).sqrt(),
                true_anomaly: 0.0,
            },
        ))
        .id();

    app.update();

    let new_sat = app.world().get::<SatelliteOf>(moon).unwrap();
    let new_host_period = app
        .world()
        .get::<SpinState>(host)
        .unwrap()
        .rotation_period_hours;
    let tide = app.world().get::<TidalState>(moon).unwrap();
    assert!(
        new_sat.semi_major_axis_au > a_init,
        "Super-synchronous close moon must recede (before={a_init:.6}, after={:.6})",
        new_sat.semi_major_axis_au
    );
    assert!(
        new_host_period > 8.0,
        "Host planet rotation must slow via spin-orbit angular momentum exchange (got {new_host_period:.4} hr)"
    );
    assert!(
        tide.tidal_heating_flux_w_m2 > 0.1,
        "Eccentric moon (e=0.25) must compute real eccentric tidal heating (got {:.4} W/m^2)",
        tide.tidal_heating_flux_w_m2
    );
}

#[test]
fn test_core_secular_cooling_and_tidal_core_equilibrium() {
    // 1. Earth core retains active geodynamo across 4.5 Gyr of secular cooling
    let mut app = App::new();
    app.init_resource::<SimulationConfig>()
        .init_resource::<TimeWarp>()
        .init_resource::<SimTime>()
        .init_resource::<DiskParameters>()
        .add_message::<StarIgnitionEvent>()
        .add_message::<PlanetaryEngulfmentEvent>()
        .add_message::<SupernovaEvent>()
        .add_systems(Update, update_thermodynamics);

    app.world_mut().spawn((
        CelestialBody {
            name: "Sun".into(),
            body_type: BodyType::YellowDwarf,
        },
        CentralStar,
        Mass(1.0),
        Radius(SOLAR_RADIUS_AU),
        Temperature(5778.0),
        Luminosity(1.0),
        IgnitionState {
            is_ignited: true,
            ..Default::default()
        },
        SimPosition(DVec3::ZERO),
    ));

    let mut diff = InternalDifferentiation::default();
    diff.recalculate(EARTH_MASS_SOLAR, EARTH_RADIUS_AU, &Composition::rocky());
    diff.core_temp_k = 4500.0;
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
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, 2.0 * PI)),
            diff,
            SpinState::default(),
        ))
        .id();

    // Advance 4.5 Gyr in 100 Myr steps
    app.world_mut().resource_mut::<SimTime>().current_dt_yr = 1.0e8;
    for _ in 0..45 {
        app.update();
    }
    let final_diff = app.world().get::<InternalDifferentiation>(earth).unwrap();
    assert!(
        final_diff.core_temp_k > 3500.0 && final_diff.magnetic_field_gauss > 0.1,
        "Earth core must retain active dynamo over 4.5 Gyr (got T_core={:.1} K, B={:.3} G)",
        final_diff.core_temp_k,
        final_diff.magnetic_field_gauss
    );

    // 2. Hyper-tidally heated Io-like moon equilibrates below 6500 K instead of hitting 35,000 K
    let mut tide_app = App::new();
    tide_app
        .init_resource::<SimulationConfig>()
        .init_resource::<TimeWarp>()
        .init_resource::<SimTime>()
        .init_resource::<TidalConfig>()
        .add_systems(Update, update_tidal_evolution);
    tide_app.world_mut().resource_mut::<SimTime>().current_dt_yr = 1.0e6;

    let jup = tide_app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Jupiter".into(),
                body_type: BodyType::GasGiant,
            },
            Mass(JUPITER_MASS_SOLAR),
            Radius(0.000_477),
            Composition::solar_gas(),
            SimPosition(DVec3::new(5.2, 0.0, 0.0)),
            SimVelocity(DVec3::ZERO),
            SpinState::default(),
        ))
        .id();
    let mut io_diff = InternalDifferentiation::default();
    io_diff.recalculate(
        EARTH_MASS_SOLAR * 0.015,
        EARTH_RADIUS_AU * 0.286,
        &Composition::rocky(),
    );
    let a_io = 0.00282;
    let mu_j = G_ASTRO * JUPITER_MASS_SOLAR;
    let io = tide_app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Io (Volcanic Moon)".into(),
                body_type: BodyType::Moon,
            },
            Mass(EARTH_MASS_SOLAR * 0.015),
            Radius(EARTH_RADIUS_AU * 0.286),
            Composition::rocky(),
            SimPosition(DVec3::new(5.2 + a_io, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, (mu_j / a_io * 1.04).sqrt())),
            SpinState::default(),
            io_diff,
            SatelliteOf {
                parent: jup,
                semi_major_axis_au: a_io,
                orbital_period_years: 2.0 * PI * (a_io.powi(3) / mu_j).sqrt(),
                true_anomaly: 0.0,
            },
        ))
        .id();
    for _ in 0..20 {
        tide_app.update();
    }
    let io_core = tide_app
        .world()
        .get::<InternalDifferentiation>(io)
        .unwrap()
        .core_temp_k;
    assert!(
        io_core < 6500.0,
        "Tidally heated Io core must equilibrate below 6500 K instead of runaway 35,000 K (got {io_core:.1} K)"
    );
}

#[test]
fn test_terraforming_albedo_converges_without_360k_flip_flop() {
    let mut vol = VolatileInventory {
        delivered_water_m_earth: 0.0004,
        ocean_coverage_frac: 0.5,
        atmospheric_pressure_bar: 1.2,
        cometary_impact_count: 10,
    };
    let mut terra = TerraformingAtmosphere {
        co2_pressure_bar: 0.5,
        nitrogen_pressure_bar: 0.7,
        surface_liquid_water_m_earth: 0.0003,
        atmospheric_water_m_earth: 0.0001,
        ..Default::default()
    };
    let mut climate = PlanetaryClimate {
        albedo: 0.30,
        surface_temperature_k: 355.0,
        ..Default::default()
    };
    let mut comp = Composition::rocky();

    let mut last_deltas = Vec::new();
    for step in 0..40 {
        let prev_alb = climate.albedo;
        climate.equilibrium_temperature_k =
            (278.62 * (f64::from(1.0 - climate.albedo) / (0.72 * 0.72)).powf(0.25)) as f32;
        update_body_terraforming_climate_with_radius(
            &mut vol,
            &mut terra,
            &mut climate,
            &mut comp,
            EARTH_MASS_SOLAR,
            Some(EARTH_RADIUS_AU),
            0.2,
        );
        if step >= 25 {
            last_deltas.push((climate.albedo - prev_alb).abs());
        }
    }
    let max_tail_delta = last_deltas.into_iter().fold(0.0_f32, f32::max);
    assert!(
        max_tail_delta < 0.02,
        "Terraforming albedo near 360 K must converge smoothly without 2-frame flip-flop (max delta = {max_tail_delta:.4})"
    );
}

#[test]
fn test_io_whole_word_match_and_high_warp_space_weather_no_strobe() {
    // 1. Io whole-word match works for "Io (Volcanic Moon)" while rejecting Dione / Hyperion / Orion
    let rocky = Composition::rocky();
    let io_state = compute_volcanic_state("Io (Volcanic Moon)", &rocky, 0.0001, None);
    assert!(
        io_state.is_some_and(|v| v.activity_type == VolcanicActivityType::IoSulfurVolcanism),
        "\"Io (Volcanic Moon)\" must retain IoSulfurVolcanism on Frame 1"
    );
    for non_io in ["Dione", "Hyperion", "Orion Companion"] {
        assert!(
            compute_volcanic_state(non_io, &rocky, 0.0001, None).is_none(),
            "{non_io} must NOT false-match Io volcanism"
        );
    }

    // 2. High-warp space weather stays smooth without 2-frame CME strobing
    let mut app = App::new();
    app.init_resource::<TimeWarp>()
        .init_resource::<SimTime>()
        .add_systems(Update, update_stellar_flares_system);
    app.world_mut().resource_mut::<SimTime>().current_dt_yr = 5.0;
    let star = app
        .world_mut()
        .spawn((
            CentralStar,
            CelestialBody {
                name: "Sun".into(),
                body_type: BodyType::YellowDwarf,
            },
            StellarFlareState::default(),
        ))
        .id();

    for frame in 0..10 {
        app.world_mut().resource_mut::<SimTime>().elapsed_years = f64::from(frame) * 5.0;
        app.update();
        let flare = app.world().get::<StellarFlareState>(star).unwrap();
        assert!(
            !flare.cme_active && flare.current_flare_intensity <= 1.5,
            "High-warp space weather must not strobe discrete CMEs (frame={frame}, cme_active={}, intensity={:.2})",
            flare.cme_active,
            flare.current_flare_intensity
        );
    }
}
