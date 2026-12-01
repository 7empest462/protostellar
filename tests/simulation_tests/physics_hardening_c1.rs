//! Stage C1 Planetary Physics Hardening regression tests:
//! 1. Multi-planet Shkadov inertial frame (Newton's 3rd law + Kepler->Verlet transition).
//! 2. Galactic collision symmetric SMBH softening & non-SMBH NFW dark-matter halo pull.
//! 3. High-warp curved Keplerian swept-arc collision detection (zero crossing-orbit tunneling).

use std::f64::consts::PI;

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::rendering::effects::megastructures::DysonSwarm;
use protostellar::simulation::accretion::{
    AccretionMergeEvent, CollisionBounceEvent, MoonFormationEvent, RocheDisruptionEvent,
    TidalDisruptionEvent, process_accretion_and_collisions,
};
use protostellar::simulation::components::*;
use protostellar::simulation::economy::{
    ShkadovThrustMode, ShkadovThruster, step_shkadov_thrusters_system,
};
use protostellar::simulation::physics::{
    PhysicsBodyEntry, compute_single_body_acc_with_companion, kepler_drift_body,
    step_physics_simulation,
};
use protostellar::simulation::resources::*;
use protostellar::utils::constants::*;
use protostellar::utils::math::state_vectors_to_orbital_elements;

fn spawn_shkadov_multi_planet_test_app() -> (App, Entity, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.init_resource::<SimulationConfig>()
        .init_resource::<DiskParameters>()
        .init_resource::<TimeWarp>()
        .init_resource::<SimTime>()
        .init_resource::<EnergyMonitor>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<protostellar::game::phases::LateHeavyBombardmentState>()
        .add_systems(
            Update,
            (
                step_physics_simulation,
                step_shkadov_thrusters_system.after(step_physics_simulation),
            ),
        );

    {
        let mut cfg = app.world_mut().resource_mut::<SimulationConfig>();
        cfg.enable_gas_drag = false;
        cfg.gas_density_scale = 0.0;
        cfg.base_dt_yr = 0.005;
        let mut warp = app.world_mut().resource_mut::<TimeWarp>();
        warp.multiplier = 200.0;
        warp.is_paused = false;
    }

    let star = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Sol".into(),
                body_type: BodyType::YellowDwarf,
            },
            CentralStar,
            Mass(1.0),
            Radius(SOLAR_RADIUS_AU),
            Luminosity(1.0),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
            SimAcceleration(DVec3::ZERO),
            DysonSwarm {
                completion_fraction: 1.0,
                ..Default::default()
            },
            ShkadovThruster {
                mode: ShkadovThrustMode::Hold,
                throttle: 0.0,
                yaw_deg: 0.0,
                overdrive_multiplier: 2.0e5,
                ..Default::default()
            },
        ))
        .id();

    let v_earth = (G_ASTRO * 1.0 / 1.0).sqrt();
    let earth = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Earth".into(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(EARTH_MASS_SOLAR),
            Radius(EARTH_RADIUS_AU),
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, v_earth)),
            SimAcceleration(DVec3::ZERO),
        ))
        .id();

    let r_jup = 5.2;
    let v_jup = (G_ASTRO * 1.0 / r_jup).sqrt();
    let jupiter = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Jupiter".into(),
                body_type: BodyType::GasGiant,
            },
            Mass(JUPITER_MASS_SOLAR),
            Radius(EARTH_RADIUS_AU * 11.2),
            SimPosition(DVec3::new(0.0, 0.0, r_jup)),
            SimVelocity(DVec3::new(-v_jup, 0.0, 0.0)),
            SimAcceleration(DVec3::ZERO),
        ))
        .id();

    (app, star, earth, jupiter)
}

#[test]
fn test_shkadov_multi_planet_inertial_newton_third_law_and_transition() {
    let (mut app, star, earth, jupiter) = spawn_shkadov_multi_planet_test_app();

    // Phase 1: Run 10 frames in pinned Kepler-splitting mode so Earth/Jupiter have non-zero pert_acc
    for _ in 0..10 {
        app.update();
    }

    // Phase 2: Switch Shkadov thruster ON (triggers Kepler -> inertial Verlet transition)
    {
        let mut thr = app
            .world_mut()
            .get_mut::<ShkadovThruster>(star)
            .expect("star thruster");
        thr.mode = ShkadovThrustMode::CustomHeading;
        thr.yaw_deg = 0.0;
        thr.throttle = 1.0;
    }
    for _ in 0..40 {
        app.update();
    }

    // Check Earth & Jupiter remained tightly bound across activation and sustained thrust
    let s_pos = app.world().get::<SimPosition>(star).unwrap().0;
    let s_vel = app.world().get::<SimVelocity>(star).unwrap().0;
    let cum_dv = app
        .world()
        .get::<ShkadovThruster>(star)
        .unwrap()
        .cumulative_delta_v_kms;
    let st = app.world().resource::<SimTime>();
    assert!(
        s_vel.length() > 1e-4,
        "Shkadov star should have accelerated in inertial space (s_vel={s_vel:?}, s_pos={s_pos:?}, cum_dv={cum_dv:.4} km/s, elapsed={:.6}, dt={:.6})",
        st.elapsed_years,
        st.current_dt_yr
    );

    let e_pos = app.world().get::<SimPosition>(earth).unwrap().0;
    let e_vel = app.world().get::<SimVelocity>(earth).unwrap().0;
    let e_el =
        state_vectors_to_orbital_elements(e_pos - s_pos, e_vel - s_vel, 1.0, EARTH_MASS_SOLAR)
            .expect("Earth should remain bound to accelerating star");
    assert!(
        e_el.eccentricity < 0.02,
        "Earth eccentricity must remain < 0.02 across multi-planet Kepler->Verlet transition (got {:.4})",
        e_el.eccentricity
    );

    // Phase 3: Coast in inertial mode (Hold with non-zero velocity) and verify total linear momentum
    // conservation (proves zero 2x reflex / indirect double-counting between Sun and Jupiter!).
    {
        let mut thr = app
            .world_mut()
            .get_mut::<ShkadovThruster>(star)
            .expect("star thruster");
        thr.mode = ShkadovThrustMode::Hold;
        thr.throttle = 0.0;
    }
    let total_momentum = |world: &World| {
        let mut p = DVec3::ZERO;
        for id in [star, earth, jupiter] {
            let m = world.get::<Mass>(id).unwrap().0;
            let v = world.get::<SimVelocity>(id).unwrap().0;
            p += v * m;
        }
        p
    };
    let p_initial = total_momentum(app.world());
    for _ in 0..60 {
        app.update();
    }
    let p_final = total_momentum(app.world());
    let dp = (p_final - p_initial).length();
    assert!(
        dp < 1e-6,
        "Total inertial momentum must be conserved during coasting (delta_p = {dp:.3e})"
    );
}

#[test]
fn test_galaxy_collision_symmetric_softening_and_star_nfw_halo() {
    let config = SimulationConfig {
        enable_gas_drag: false,
        ..Default::default()
    };
    let smbh_pos = DVec3::ZERO;
    let star_pos = DVec3::new(25_000.0, 0.0, 0.0);
    let smbh_mass = 1.0e8;
    let star_mass = 1.0;

    let smbh_entry = PhysicsBodyEntry {
        entity: Entity::from_bits(1),
        mass: smbh_mass,
        pos: smbh_pos,
        vel: DVec3::ZERO,
        acc: DVec3::ZERO,
        radius: 10.0,
        body_type: BodyType::BlackHole,
        satellite: None,
        is_central_star: false,
        role_flags: 0,
    };
    let star_entry = PhysicsBodyEntry {
        entity: Entity::from_bits(2),
        mass: star_mass,
        pos: star_pos,
        vel: DVec3::ZERO,
        acc: DVec3::ZERO,
        radius: SOLAR_RADIUS_AU,
        body_type: BodyType::YellowDwarf,
        satellite: None,
        is_central_star: false,
        role_flags: 0,
    };
    let massive = [
        (smbh_pos, DVec3::ZERO, smbh_mass, 10.0, 0usize),
        (star_pos, DVec3::ZERO, star_mass, SOLAR_RADIUS_AU, 1usize),
    ];

    // In GalacticCollision, a CPU star at 25,000 AU must feel the SMBH's 1.4e12 M_sun NFW halo
    let acc_star_galaxy = compute_single_body_acc_with_companion(
        1,
        &star_entry,
        &config,
        0.0,
        None,
        0.008 * 0.008,
        &massive,
        None,
        false,
        false,
        (DVec3::ZERO, 0.0),
        0.0,
        None,
        None,
        true,
    );
    let bare_smbh_pull = G_ASTRO * smbh_mass / (25_000.0_f64.powi(2) + 1_000_000.0);
    assert!(
        acc_star_galaxy.length() > bare_smbh_pull * 100.0,
        "CPU star in GalacticCollision must feel the SMBH NFW dark-matter halo (got {:.4e}, bare {:.4e})",
        acc_star_galaxy.length(),
        bare_smbh_pull
    );

    // Outside GalacticCollision (e.g. Sgr A* at 120 AU), an S-star must NOT get 1000 AU softening or NFW halo
    let s2_pos = DVec3::new(120.0, 0.0, 0.0);
    let s2_entry = PhysicsBodyEntry {
        pos: s2_pos,
        ..star_entry
    };
    let massive_sgr = [
        (smbh_pos, DVec3::ZERO, 4.3e6, 0.08, 0usize),
        (s2_pos, DVec3::ZERO, 14.0, SOLAR_RADIUS_AU * 5.0, 1usize),
    ];
    let acc_s2 = compute_single_body_acc_with_companion(
        1,
        &s2_entry,
        &config,
        4.3e6,
        Some(0),
        0.008 * 0.008,
        &massive_sgr,
        None,
        false,
        false,
        (DVec3::ZERO, 0.0),
        0.0,
        None,
        None,
        false,
    );
    let expected_s2 = G_ASTRO * (4.3e6 + 14.0) / (120.0_f64 * 120.0);
    let _ = smbh_entry;
    assert!(
        ((acc_s2.length() - expected_s2) / expected_s2).abs() < 1e-3,
        "Sgr A* S-star should feel unsoftened Newtonian pull without galaxy NFW halo (got {:.4e}, expected {:.4e})",
        acc_s2.length(),
        expected_s2
    );
}

#[test]
fn test_high_warp_crossing_orbit_collision_no_tunneling() {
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

    // Construct two 1 AU bodies that intersected exactly 0.06 yr ago (mid-frame of a 0.12 yr step),
    // so at the end of the frame they are > 0.7 AU apart (well outside the 0.005 yr linear chord!).
    let r = 1.0;
    let v_circ = (G_ASTRO * 1.0 / r).sqrt();
    let mut p1 = DVec3::new(r, 0.0, 0.0);
    let mut v1 = DVec3::new(0.0, 0.0, v_circ);
    let mut p2 = DVec3::new(r, 0.0, 0.0);
    let mut v2 = DVec3::new(0.0, 0.0, -v_circ); // retrograde crossing orbit at 1 AU

    kepler_drift_body(&mut p1, &mut v1, DVec3::ZERO, 1.0, EARTH_MASS_SOLAR, 0.06);
    kepler_drift_body(
        &mut p2,
        &mut v2,
        DVec3::ZERO,
        1.0,
        EARTH_MASS_SOLAR * 0.1,
        0.06,
    );
    assert!(
        (p1 - p2).length() > 0.5,
        "Bodies must be well-separated at frame end to test mid-frame tunneling"
    );

    {
        let mut sim_time = app.world_mut().resource_mut::<SimTime>();
        sim_time.current_dt_yr = 0.12;
        let mut warp = app.world_mut().resource_mut::<TimeWarp>();
        warp.is_paused = false;
    }

    app.world_mut().spawn((
        CelestialBody {
            name: "Sun".into(),
            body_type: BodyType::YellowDwarf,
        },
        CentralStar,
        Mass(1.0),
        Radius(SOLAR_RADIUS_AU),
        Temperature(5778.0),
        Composition::solar_gas(),
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
        SimAcceleration(DVec3::ZERO),
        SpinState::default(),
    ));
    app.world_mut().spawn((
        CelestialBody {
            name: "Proto-A".into(),
            body_type: BodyType::TerrestrialPlanet,
        },
        Mass(EARTH_MASS_SOLAR),
        Radius(EARTH_RADIUS_AU),
        Temperature(300.0),
        Composition::rocky(),
        SimPosition(p1),
        SimVelocity(v1),
        SimAcceleration(DVec3::ZERO),
        SpinState::default(),
    ));
    app.world_mut().spawn((
        CelestialBody {
            name: "Proto-B".into(),
            body_type: BodyType::Protoplanet,
        },
        Mass(EARTH_MASS_SOLAR * 0.1),
        Radius(EARTH_RADIUS_AU * 0.5),
        Temperature(300.0),
        Composition::rocky(),
        SimPosition(p2),
        SimVelocity(v2),
        SimAcceleration(DVec3::ZERO),
        SpinState::default(),
    ));

    let _ = PI;
    app.update();

    let merges = app
        .world()
        .resource::<Messages<AccretionMergeEvent>>()
        .len();
    let bounces = app
        .world()
        .resource::<Messages<CollisionBounceEvent>>()
        .len();
    let moons = app.world().resource::<Messages<MoonFormationEvent>>().len();
    assert!(
        merges + bounces + moons > 0,
        "Curved high-warp swept-arc collision detector must catch mid-frame crossing-orbit impact (got 0 events)"
    );
}
