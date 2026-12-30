//! Stage M1 Planetary Physics Hardening Regression Tests (M#4, M#8, M#9).

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::rendering::effects::lagrange::compute_cr3bp_lagrange_points;
use protostellar::simulation::accretion::events::MoonFormationEvent;
use protostellar::simulation::accretion::gas::calculate_gas_capacity_limits;
use protostellar::simulation::accretion::theia::{TheiaImpactState, update_theia_rendezvous};
use protostellar::simulation::components::*;
use protostellar::simulation::disk_migration::{apply_type_i_torque_acc, migration_tangential_acc};
use protostellar::simulation::physics::integrator::{is_body_bound_to_star, kepler_drift_body};
use protostellar::simulation::relativity::{
    GravitationalWaveMergerEvent, KerrBlackHole, RelativisticState, RelativityConfig,
    calculate_kerr_isco_radius, calculate_schwarzschild_radius, update_relativity_evolution,
};
use protostellar::simulation::resources::*;
use protostellar::utils::constants::{
    EARTH_MASS_SOLAR, EARTH_RADIUS_AU, G_ASTRO, JUPITER_MASS_SOLAR,
};

/// M#4: High-eccentricity infalling Oort comet (e = 0.99995) remains bound in Kepler splitting
/// and conserves specific orbital energy across perihelion.
#[test]
fn test_m1_high_eccentricity_oort_comet_stays_bound_and_conserves_energy() {
    let star_pos = DVec3::ZERO;
    let star_mass = 1.0;
    let body_mass = 1e-12;
    let mu = G_ASTRO * (star_mass + body_mass);

    let a = 1000.0;
    let e = 0.99995;
    let q = a * (1.0 - e); // 0.05 AU perihelion
    let v_peri = (mu * (1.0 + e) / q).sqrt();

    let mut pos = DVec3::new(q, 0.0, 0.0);
    let mut vel = DVec3::new(0.0, 0.0, v_peri);

    assert!(
        is_body_bound_to_star(pos, vel, star_pos, star_mass, body_mass),
        "Comet with e=0.99995 must stay bound in Kepler splitting"
    );

    let e_initial = 0.5 * vel.length_squared() - mu / pos.length();
    for _ in 0..20 {
        kepler_drift_body(&mut pos, &mut vel, star_pos, star_mass, body_mass, 0.005);
    }
    let e_final = 0.5 * vel.length_squared() - mu / pos.length();

    let rel_err = ((e_final - e_initial) / e_initial).abs();
    assert!(
        rel_err < 1e-8,
        "Kepler drift must conserve specific energy for e=0.99995 comet: rel_err={rel_err:.3e}"
    );
    assert!(
        pos.length() > q,
        "Comet should have moved away from perihelion along its ellipse"
    );
}

/// M#4: 1PN + Lense-Thirring precession rotates `SimAcceleration` alongside `SimPosition` and
/// `SimVelocity`, and compact-object mergers project Kerr spin onto orbital angular momentum
/// so retrograde orbits plunge at the larger retrograde ISCO (~8.7 r_g at a*=0.9).
#[test]
fn test_m1_relativity_rotates_acceleration_and_retrograde_kerr_isco() {
    let m_bh = 100.0;
    let r_g = 0.5 * calculate_schwarzschild_radius(m_bh);
    let r_isco_pro = calculate_kerr_isco_radius(m_bh, 0.90);
    let r_isco_retro = calculate_kerr_isco_radius(m_bh, -0.90);
    assert!(
        r_isco_pro < 3.0 * r_g && r_isco_retro > 8.0 * r_g,
        "Prograde ISCO ({:.2} r_g) must be < 3 r_g and retrograde ISCO ({:.2} r_g) > 8 r_g",
        r_isco_pro / r_g,
        r_isco_retro / r_g
    );

    let mut app = App::new();
    app.add_message::<GravitationalWaveMergerEvent>();
    app.insert_resource(RelativityConfig {
        enable_1pn_precession: true,
        enable_lense_thirring: true,
        enable_gw_radiation: false,
        enable_inspiral_decay: false,
        time_scale: 1.0,
    });
    app.insert_resource(SimTime {
        elapsed_years: 0.0,
        current_dt_yr: 1e-4,
        ..default()
    });
    app.insert_resource(SimulationConfig::default());
    app.add_systems(Update, update_relativity_evolution);

    // Central Kerr Black Hole with spin axis +Y, a* = 0.90
    app.world_mut().spawn((
        CentralStar,
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
        Mass(m_bh),
        Radius(2.0 * r_g),
        CelestialBody {
            name: "Kerr BH".into(),
            body_type: BodyType::BlackHole,
        },
        KerrBlackHole {
            spin_param: 0.90,
            spin_axis: DVec3::Y,
            ..default()
        },
        RelativisticState::default(),
    ));

    // Orbit 1: Well outside ISCO (r = 40 r_g), inclined so both 1PN and Lense-Thirring rotate it.
    let r_safe = 40.0 * r_g;
    let v_safe = (G_ASTRO * m_bh / r_safe).sqrt();
    let acc_mag = G_ASTRO * m_bh / (r_safe * r_safe);
    let orbiter = app
        .world_mut()
        .spawn((
            SimPosition(DVec3::new(r_safe, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, v_safe * 0.5, v_safe * 0.866_025_4)),
            SimAcceleration(DVec3::new(-acc_mag, 0.0, 0.0)),
            Mass(1.0),
            Radius(1e-7),
            CelestialBody {
                name: "Precessing Star".into(),
                body_type: BodyType::NeutronStar,
            },
            RelativisticState::default(),
        ))
        .id();

    // Orbit 2 & 3: Prograde vs Retrograde at r = 7.0 r_g (between prograde and retrograde ISCOs).
    // For r = (+x, 0, 0) and v = (0, 0, -v), h = r x v = (0, +x*v, 0) -> aligned with +Y (prograde).
    // For r = (+x, 0, 0) and v = (0, 0, +v), h = r x v = (0, -x*v, 0) -> anti-aligned with +Y (retrograde).
    let r_test = 7.0 * r_g;
    let v_test = (G_ASTRO * m_bh / r_test).sqrt();
    let prograde = app
        .world_mut()
        .spawn((
            SimPosition(DVec3::new(r_test, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, -v_test)),
            SimAcceleration(DVec3::new(-G_ASTRO * m_bh / (r_test * r_test), 0.0, 0.0)),
            Mass(1.4),
            Radius(1e-8),
            CelestialBody {
                name: "Prograde NS".into(),
                body_type: BodyType::NeutronStar,
            },
            RelativisticState::default(),
        ))
        .id();
    let retrograde = app
        .world_mut()
        .spawn((
            SimPosition(DVec3::new(r_test, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, v_test)),
            SimAcceleration(DVec3::new(-G_ASTRO * m_bh / (r_test * r_test), 0.0, 0.0)),
            Mass(1.4),
            Radius(1e-8),
            CelestialBody {
                name: "Retrograde NS".into(),
                body_type: BodyType::NeutronStar,
            },
            RelativisticState::default(),
        ))
        .id();

    app.update();

    let pos_after = app.world().get::<SimPosition>(orbiter).unwrap().0;
    let acc_after = app.world().get::<SimAcceleration>(orbiter).unwrap().0;
    assert!(
        (pos_after - DVec3::new(r_safe, 0.0, 0.0)).length() > 1e-10,
        "1PN + LT precession should have rotated the orbiter position"
    );
    let alignment = pos_after.normalize().dot(acc_after.normalize());
    assert!(
        alignment < -0.999_9,
        "SimAcceleration must rotate with SimPosition during 1PN/LT precession; dot={alignment:.6}"
    );

    assert!(
        app.world().get_entity(prograde).is_ok(),
        "Prograde NS at 7 r_g (outside prograde ISCO ~2.32 r_g) must survive"
    );
    assert!(
        app.world().get_entity(retrograde).is_err(),
        "Retrograde NS at 7 r_g (inside retrograde ISCO ~8.72 r_g) must plunge and merge"
    );
}

/// M#8: Snow-line corotation trap, Type-II disk-to-planet inertia suppression, Tanaka-Ward
/// radial/vertical wave damping, and snow-line-scaled gas accretion zones.
#[test]
fn test_m1_disk_migration_trap_type_ii_inertia_and_wave_damping() {
    let disk = DiskParameters::default();
    let r_snow = disk.snow_line_au;

    // 1. Corotation trap reduces inward torque right at the snow line
    let a_trap = migration_tangential_acc(
        EARTH_MASS_SOLAR,
        r_snow,
        1.0,
        1.0,
        BodyType::TerrestrialPlanet,
        &disk,
    )
    .abs();
    let a_outside = migration_tangential_acc(
        EARTH_MASS_SOLAR,
        r_snow * 1.6,
        1.0,
        1.0,
        BodyType::TerrestrialPlanet,
        &disk,
    )
    .abs();
    assert!(
        a_trap < a_outside * 0.65,
        "Snow-line corotation trap should strongly reduce inward torque: trap={a_trap:.3e}, outside={a_outside:.3e}"
    );

    // 2. Type-II inertia suppression: 10 M_J must NOT migrate 10x faster than 1 M_J
    let a_1mj =
        migration_tangential_acc(JUPITER_MASS_SOLAR, 5.2, 1.0, 1.0, BodyType::GasGiant, &disk)
            .abs();
    let a_10mj = migration_tangential_acc(
        10.0 * JUPITER_MASS_SOLAR,
        5.2,
        1.0,
        1.0,
        BodyType::GasGiant,
        &disk,
    )
    .abs();
    assert!(
        a_10mj < a_1mj * 3.0,
        "Type-II inertia suppression must prevent linear runaway migration for 10 M_J: 1Mj={a_1mj:.3e}, 10Mj={a_10mj:.3e}"
    );

    // 3. Tanaka-Ward resonant wave damping opposes radial & vertical velocities
    let pos = DVec3::new(1.5, 0.05, 0.0);
    let v_k = (G_ASTRO / 1.5_f64).sqrt();
    let vel = DVec3::new(0.8, 0.4, v_k);
    let mut acc = DVec3::ZERO;
    apply_type_i_torque_acc(
        pos,
        vel,
        5.0 * EARTH_MASS_SOLAR,
        BodyType::SuperEarth,
        false,
        false,
        1.0,
        1.0,
        &disk,
        &mut acc,
    );
    assert!(
        acc.x < 0.0 && acc.y < 0.0,
        "Tanaka-Ward wave damping must oppose outward v_rad and upward v_y: acc={acc:?}"
    );

    // 4. Snow-line scaled gas capacity limits allow gas giants at 0.6 AU around an M-dwarf
    let m_dwarf_disk = DiskParameters {
        snow_line_au: 0.27,
        ..DiskParameters::default()
    };
    let (cap_mdwarf, ..) = calculate_gas_capacity_limits(0.6, false, &m_dwarf_disk);
    let (cap_solar, ..) = calculate_gas_capacity_limits(0.6, false, &disk);
    assert!(
        cap_mdwarf > JUPITER_MASS_SOLAR && cap_solar < 2.0 * EARTH_MASS_SOLAR,
        "Gas capacity zones must scale with snow_line_au: M-dwarf={cap_mdwarf:.3e}, Solar={cap_solar:.3e}"
    );
}

/// M#9: CR3BP L3 sits at R*(1 - 7/12*mu) from the primary, and Theia Moon formation conserves
/// exact total mass and linear momentum with an iron-depleted silicate Moon.
#[test]
fn test_m1_cr3bp_l3_position_and_theia_conservation() {
    // 1. CR3BP L3 and Hill radius
    let r = 10.0_f32;
    let m1 = 0.9;
    let m2 = 0.1;
    let mu = (m2 / (m1 + m2)) as f32;
    let coords = compute_cr3bp_lagrange_points(
        Vec3::ZERO,
        Vec3::ZERO,
        m1,
        Vec3::new(r, 0.0, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
        m2,
    )
    .expect("valid CR3BP system");

    let expected_l3_dist = r * (1.0 - (7.0 / 12.0) * mu);
    let actual_l3_dist = coords.l3.length();
    assert!(
        (actual_l3_dist - expected_l3_dist).abs() < 1e-4 && coords.l3.x < 0.0,
        "L3 must lie on opposite side of primary at R*(1 - 7/12*mu)={expected_l3_dist:.5}, got {:?}",
        coords.l3
    );
    let expected_hill = r * (mu / 3.0).cbrt();
    assert!(
        (coords.hill_radius - expected_hill).abs() < 1e-4,
        "Hill radius must equal R*(mu/3)^(1/3)={expected_hill:.5}, got {:.5}",
        coords.hill_radius
    );

    // 2. Theia giant impact conservation & Moon composition
    let mut app = App::new();
    app.insert_resource(TimeWarp::default());
    app.insert_resource(TheiaImpactState {
        manual_trigger_requested: true,
        ..default()
    });
    app.add_message::<MoonFormationEvent>();
    app.insert_resource(SimTime {
        elapsed_years: 80.0,
        current_dt_yr: 0.01,
        ..default()
    });
    app.add_systems(Update, update_theia_rendezvous);

    app.world_mut().spawn((
        CentralStar,
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
        Mass(1.0),
        Radius(0.00465),
        CelestialBody {
            name: "Sun".into(),
            body_type: BodyType::MainSequenceStar,
        },
    ));

    let m_earth_pre = 0.90 * EARTH_MASS_SOLAR;
    let m_theia_pre = 0.12 * EARTH_MASS_SOLAR;
    let v_earth_pre = DVec3::new(0.0, 0.0, std::f64::consts::TAU);
    let v_theia_pre = DVec3::new(-0.35, 0.05, 6.10);

    let earth_ent = app
        .world_mut()
        .spawn((
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(v_earth_pre),
            Mass(m_earth_pre),
            Radius(EARTH_RADIUS_AU),
            CelestialBody {
                name: "Proto-Earth".into(),
                body_type: BodyType::Protoplanet,
            },
            InternalDifferentiation::default(),
            SpinState::default(),
        ))
        .id();

    let theia_ent = app
        .world_mut()
        .spawn((
            SimPosition(DVec3::new(1.001, 0.0, 0.0)),
            SimVelocity(v_theia_pre),
            Mass(m_theia_pre),
            Radius(EARTH_RADIUS_AU * 0.53),
            CelestialBody {
                name: "Theia".into(),
                body_type: BodyType::Protoplanet,
            },
            InternalDifferentiation::default(),
            SpinState::default(),
        ))
        .id();

    let total_mass_pre = m_earth_pre + m_theia_pre;
    let total_mom_pre = v_earth_pre * m_earth_pre + v_theia_pre * m_theia_pre;

    app.update();

    assert!(
        app.world().resource::<TheiaImpactState>().moon_formed,
        "Theia impact should resolve and form The Moon"
    );

    let m_earth_post = app.world().get::<Mass>(earth_ent).unwrap().0;
    let v_earth_post = app.world().get::<SimVelocity>(earth_ent).unwrap().0;
    let m_moon_post = app.world().get::<Mass>(theia_ent).unwrap().0;
    let v_moon_post = app.world().get::<SimVelocity>(theia_ent).unwrap().0;
    let moon_comp = app.world().get::<Composition>(theia_ent).unwrap();

    let total_mass_post = m_earth_post + m_moon_post;
    let total_mom_post = v_earth_post * m_earth_post + v_moon_post * m_moon_post;

    assert!(
        ((total_mass_post - total_mass_pre) / total_mass_pre).abs() < 1e-12,
        "Theia impact must conserve exact total mass: pre={total_mass_pre:.6e}, post={total_mass_post:.6e}"
    );
    assert!(
        (total_mom_post - total_mom_pre).length() / total_mom_pre.length() < 1e-12,
        "Theia impact must conserve exact linear momentum: pre={total_mom_pre:?}, post={total_mom_post:?}"
    );
    assert!(
        moon_comp.metal_frac < 0.15 && moon_comp.silicate_frac > 0.80,
        "The Moon must have an iron-depleted silicate composition: {moon_comp:?}"
    );
}
