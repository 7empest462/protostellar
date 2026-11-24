#[test]
fn tier1_area_b_gmc_far_field_central_star_gravity_600_bodies() {
    let (mut app_below, probe_below) = spawn_minimal_gmc_far_field_world(599, 100.0);
    let (mut app_above, probe_above) = spawn_minimal_gmc_far_field_world(602, 100.0);

    app_below.update();
    app_above.update();

    let vx_below = app_below
        .world()
        .get::<SimVelocity>(probe_below)
        .expect("probe_below vel")
        .0
        .x;
    let vx_above = app_above
        .world()
        .get::<SimVelocity>(probe_above)
        .expect("probe_above vel")
        .0
        .x;

    assert!(
        vx_below < -1e-4,
        "Below 600 bodies, central star must pull probe inward: vx={vx_below}"
    );
    assert!(
        vx_above < -1e-4,
        "At >= 600 bodies in GMC hybrid mode, central star gravity must NOT be dropped: vx={vx_above} (expected ~{vx_below})"
    );
    let rel_diff = (vx_above - vx_below).abs() / vx_below.abs();
    assert!(
        rel_diff < 0.15,
        "Probe inward acceleration at 602 bodies must match 599 bodies within 15%: below={vx_below}, above={vx_above}"
    );
}

#[test]
fn tier1_area_b_wisdom_holman_pert_kick_and_symplectic_conservation() {
    let mut body = PhysicsBodyEntry {
        entity: Entity::from_bits(1),
        mass: EARTH_MASS_SOLAR,
        pos: DVec3::new(1.0, 0.0, 0.0),
        vel: DVec3::new(0.0, 0.0, TAU),
        acc: DVec3::new(0.2, 0.0, 0.0),
        radius: EARTH_RADIUS_AU,
        body_type: BodyType::TerrestrialPlanet,
        satellite: None,
        is_central_star: false,
        role_flags: 0,
    };

    // half_dt = 0.15 > 0.05 * t_orbit (0.05) — must apply the full kick without silent truncation.
    apply_pert_kick(&mut body, 0.15, DVec3::ZERO, 1.0, true);
    assert!(
        (body.vel.x - 0.03).abs() < 1e-9,
        "apply_pert_kick must not silently truncate half_dt > 0.05 * t_orbit: expected 0.03, got {}",
        body.vel.x
    );

    // Full ECS symplectic energy conservation at 2000x warp.
    let mut app = create_minimal_physics_app(2000.0, ScenarioPreset::SolarNebulaMmsn);
    app.world_mut()
        .resource_mut::<SimulationConfig>()
        .enable_gas_drag = false;

    app.world_mut().spawn((
        CelestialBody {
            name: "Sun".to_string(),
            body_type: BodyType::YellowDwarf,
        },
        CentralStar,
        Mass(1.0),
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
        SimAcceleration::default(),
        Radius(SOLAR_RADIUS_AU),
    ));
    let v_earth = (G_ASTRO / 1.0).sqrt();
    app.world_mut().spawn((
        CelestialBody {
            name: "Earth".to_string(),
            body_type: BodyType::TerrestrialPlanet,
        },
        Mass(EARTH_MASS_SOLAR),
        SimPosition(DVec3::new(1.0, 0.0, 0.0)),
        SimVelocity(DVec3::new(0.0, 0.0, v_earth)),
        SimAcceleration::default(),
        Radius(EARTH_RADIUS_AU),
    ));
    let v_jup = (G_ASTRO / 5.2).sqrt();
    app.world_mut().spawn((
        CelestialBody {
            name: "Jupiter".to_string(),
            body_type: BodyType::GasGiant,
        },
        Mass(JUPITER_MASS_SOLAR),
        SimPosition(DVec3::new(5.2, 0.0, 0.0)),
        SimVelocity(DVec3::new(0.0, 0.0, v_jup)),
        SimAcceleration::default(),
        Radius(0.000_477),
    ));

    for _ in 0..80 {
        app.update();
    }

    let em = app.world().resource::<EnergyMonitor>();
    assert!(em.total_energy.is_finite());
    assert!(
        em.relative_energy_drift < 1e-3,
        "Symplectic drift must stay < 1e-3 at 2000x warp, got {}",
        em.relative_energy_drift
    );
}

#[test]
fn tier1_area_b_satellite_dynamic_period_and_eccentricity() {
    assert_dynamic_satellite_speed_tracks_parent_mass();
    assert_eccentric_satellite_keeps_periapsis_apoapsis_excursion();
}

fn assert_dynamic_satellite_speed_tracks_parent_mass() {
    // Subtest A: Dynamic omega_moon when parent mass increases 100x.
    let mut app_a = create_minimal_physics_app(1.0, ScenarioPreset::SolarNebulaMmsn);
    app_a
        .world_mut()
        .resource_mut::<SimulationConfig>()
        .enable_gas_drag = false;

    app_a.world_mut().spawn((
        CelestialBody {
            name: "Sun".to_string(),
            body_type: BodyType::YellowDwarf,
        },
        CentralStar,
        Mass(1.0),
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
        SimAcceleration::default(),
        Radius(SOLAR_RADIUS_AU),
    ));
    let v_p = (G_ASTRO / 1.0).sqrt();
    let parent = app_a
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Parent".to_string(),
                body_type: BodyType::GasGiant,
            },
            Mass(100.0 * EARTH_MASS_SOLAR),
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, v_p)),
            SimAcceleration::default(),
            Radius(0.0003),
        ))
        .id();

    let a_moon: f64 = 0.002_57;
    // Intentionally stale period computed for 1 M_earth instead of 100 M_earth.
    let stale_period = (a_moon.powi(3) / EARTH_MASS_SOLAR).sqrt();
    let v_moon_expected = (G_ASTRO * 100.0 * EARTH_MASS_SOLAR / a_moon).sqrt();
    let moon = app_a
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Dynamic Moon".to_string(),
                body_type: BodyType::Moon,
            },
            Mass(1e-8),
            SimPosition(DVec3::new(1.0 + a_moon, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, v_p + v_moon_expected)),
            SimAcceleration::default(),
            Radius(1e-5),
            SatelliteOf {
                parent,
                semi_major_axis_au: a_moon,
                orbital_period_years: stale_period,
                true_anomaly: 0.0,
            },
        ))
        .id();

    app_a.update();

    let p_vel = app_a.world().get::<SimVelocity>(parent).unwrap().0;
    let m_vel = app_a.world().get::<SimVelocity>(moon).unwrap().0;
    let rel_speed = (m_vel - p_vel).length();
    assert!(
        (rel_speed - v_moon_expected).abs() / v_moon_expected < 0.05,
        "Satellite speed must dynamically reflect 100x parent mass ({v_moon_expected:.4}), not stale period: got {rel_speed:.4}"
    );
}

fn assert_eccentric_satellite_keeps_periapsis_apoapsis_excursion() {
    let v_p = (G_ASTRO / 1.0).sqrt();
    // Subtest B: Eccentric moon (e = 0.4) must not be locked onto a circular radius.
    let mut app_b = create_minimal_physics_app(1.0, ScenarioPreset::SolarNebulaMmsn);
    app_b
        .world_mut()
        .resource_mut::<SimulationConfig>()
        .enable_gas_drag = false;
    app_b.world_mut().spawn((
        CelestialBody {
            name: "Sun".to_string(),
            body_type: BodyType::YellowDwarf,
        },
        CentralStar,
        Mass(1.0),
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
        SimAcceleration::default(),
        Radius(SOLAR_RADIUS_AU),
    ));
    let m_parent = 10.0 * EARTH_MASS_SOLAR;
    let parent_b = app_b
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Super-Earth".to_string(),
                body_type: BodyType::SuperEarth,
            },
            Mass(m_parent),
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, v_p)),
            SimAcceleration::default(),
            Radius(0.0001),
        ))
        .id();

    let a_ecc = 0.010;
    let ecc = 0.4;
    let r_peri = a_ecc * (1.0 - ecc);
    let mu_m = G_ASTRO * m_parent;
    let v_peri = (mu_m * (2.0 / r_peri - 1.0 / a_ecc)).sqrt();
    let period_ecc = (a_ecc.powi(3) / m_parent).sqrt();
    let moon_b = app_b
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Eccentric Moon".to_string(),
                body_type: BodyType::Moon,
            },
            Mass(1e-9),
            SimPosition(DVec3::new(1.0 + r_peri, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, v_p + v_peri)),
            SimAcceleration::default(),
            Radius(1e-5),
            SatelliteOf {
                parent: parent_b,
                semi_major_axis_au: a_ecc,
                orbital_period_years: period_ecc,
                true_anomaly: 0.0,
            },
        ))
        .id();

    let steps = ((period_ecc * 1.3) / 0.0005).ceil() as usize;
    let mut min_r = f64::INFINITY;
    let mut max_r = 0.0_f64;
    for _ in 0..steps.clamp(30, 600) {
        app_b.update();
        let pp = app_b.world().get::<SimPosition>(parent_b).unwrap().0;
        let mp = app_b.world().get::<SimPosition>(moon_b).unwrap().0;
        let d = (mp - pp).length();
        min_r = min_r.min(d);
        max_r = max_r.max(d);
    }

    assert!(
        min_r < 0.0075 && max_r > 0.0125 && (max_r / min_r) > 1.8,
        "Eccentric moon (e=0.4, a=0.010) must preserve periapsis/apoapsis excursion, got min_r={min_r:.5}, max_r={max_r:.5}"
    );
}

#[test]
fn tier1_area_b_orbit_eval_above_2000_au_sagittarius_s_stars() {
    let mut world = World::new();
    let mut disk = DiskParameters::default();
    let mut cmds = world.commands();
    let sgr_a = spawn_sagittarius_a_star_scenario(&mut cmds, &mut disk);
    world.flush();

    let m_sgr = world.get::<Mass>(sgr_a).expect("Sgr A* mass").0;
    let mut pistol_state = None;
    let mut q = world.query::<(&CelestialBody, &SimPosition, &SimVelocity, &Mass)>();
    for (body, pos, vel, mass) in q.iter(&world) {
        if body.name.contains("Pistol Star") {
            pistol_state = Some((pos.0, vel.0, mass.0));
            break;
        }
    }
    let (pos, vel, m_star) = pistol_state.expect("Pistol Star must exist in Sgr A* scenario");
    let elements = state_vectors_to_orbital_elements(pos, vel, m_sgr, m_star)
        .expect("Pistol Star orbital elements");

    assert!(
        elements.semi_major_axis > 9000.0,
        "Pistol Star a should be ~9800 AU, got {}",
        elements.semi_major_axis
    );

    for nu in [0.0, PI * 0.5, PI, PI * 1.5] {
        let p = position_at_true_anomaly_dvec(&elements, nu);
        assert!(
            p.is_some(),
            "position_at_true_anomaly_dvec must succeed above 2000 AU for Pistol Star (nu={nu})"
        );
    }
    let (peri, apo) = apsides_positions_dvec(&elements);
    assert!(
        peri.is_some() && apo.is_some(),
        "Apsides must succeed > 2000 AU"
    );
    let pts = generate_orbit_points(&elements, 64);
    assert_eq!(
        pts.len(),
        65,
        "generate_orbit_points must emit full 65-point closed orbit for Pistol Star (> 2000 AU)"
    );
}

#[test]
fn tier1_area_b_multi_star_flux_weighted_thermodynamics() {
    assert_multistar_irradiance_dominates();
    assert_symmetric_dual_star_additivity();
}

fn assert_multistar_irradiance_dominates() {
    let mut app = App::new();
    app.init_resource::<TimeWarp>();
    app.insert_resource(SimTime {
        elapsed_years: 10.0,
        current_dt_yr: 0.01,
        step_count: 10,
        visual_time_secs: 0.1,
    });
    app.init_resource::<SimulationConfig>();
    app.add_message::<StarIgnitionEvent>();
    app.add_message::<PlanetaryEngulfmentEvent>();
    app.add_message::<SupernovaEvent>();
    app.add_systems(Update, update_thermodynamics);

    // Dim M-dwarf close to planet (d = 0.2 AU, L = 0.001 -> F = 0.025).
    app.world_mut().spawn((
        CelestialBody {
            name: "Dim Red Dwarf".to_string(),
            body_type: BodyType::RedDwarf,
        },
        Mass(0.15),
        SimPosition(DVec3::new(0.8, 0.0, 0.0)),
        SimVelocity(DVec3::ZERO),
        Radius(SOLAR_RADIUS_AU * 0.15),
        Temperature(2800.0),
        Luminosity(0.001),
        IgnitionState {
            core_temperature: 1e7,
            fusion_fraction: 1.0,
            is_ignited: true,
            shockwave_radius: 0.0,
        },
    ));

    // Luminous O/B star further away (d = 3.0 AU, L = 10_000 -> F = 1111.1).
    app.world_mut().spawn((
        CelestialBody {
            name: "Bright O-Star".to_string(),
            body_type: BodyType::BlueSupergiant,
        },
        CentralStar,
        Mass(10.0),
        SimPosition(DVec3::new(-2.0, 0.0, 0.0)),
        SimVelocity(DVec3::ZERO),
        Radius(SOLAR_RADIUS_AU * 5.0),
        Temperature(25_000.0),
        Luminosity(10_000.0),
        IgnitionState {
            core_temperature: 4e7,
            fusion_fraction: 1.0,
            is_ignited: true,
            shockwave_radius: 0.0,
        },
    ));

    let planet = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Irradiated World".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(EARTH_MASS_SOLAR),
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(DVec3::ZERO),
            Radius(EARTH_RADIUS_AU),
            Temperature(100.0),
            Composition::rocky(),
            PlanetaryClimate::default(),
        ))
        .id();

    app.update();

    let temp_k = app.world().get::<Temperature>(planet).unwrap().0;
    assert!(
        temp_k > 1000.0,
        "Multi-star thermodynamics must sum L_i / r_i^2 across all stars (O-star dominates over closer dim M-dwarf), got T={temp_k:.1} K"
    );
}

fn assert_symmetric_dual_star_additivity() {
    // Symmetric dual-star additivity check: 2 equal 1 L_sun stars at (+-1, 0, 0) raise T_eq by 2^0.25.
    let mut single_app = App::new();
    single_app.init_resource::<TimeWarp>();
    single_app.insert_resource(SimTime {
        current_dt_yr: 0.01,
        ..default()
    });
    single_app.init_resource::<SimulationConfig>();
    single_app.add_message::<StarIgnitionEvent>();
    single_app.add_message::<PlanetaryEngulfmentEvent>();
    single_app.add_message::<SupernovaEvent>();
    single_app.add_systems(Update, update_thermodynamics);
    single_app.world_mut().spawn((
        CelestialBody {
            name: "Star 1".to_string(),
            body_type: BodyType::YellowDwarf,
        },
        CentralStar,
        Mass(1.0),
        SimPosition(DVec3::new(1.0, 0.0, 0.0)),
        SimVelocity(DVec3::ZERO),
        Radius(SOLAR_RADIUS_AU),
        Temperature(5778.0),
        Luminosity(1.0),
        IgnitionState {
            is_ignited: true,
            fusion_fraction: 1.0,
            ..default()
        },
    ));
    let p1 = single_app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "P1".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(EARTH_MASS_SOLAR),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
            Radius(EARTH_RADIUS_AU),
            Temperature(100.0),
            Composition::rocky(),
            PlanetaryClimate::default(),
        ))
        .id();
    single_app.update();
    let t_one = f64::from(
        single_app
            .world()
            .get::<PlanetaryClimate>(p1)
            .unwrap()
            .equilibrium_temperature_k,
    );

    let mut dual_app = App::new();
    dual_app.init_resource::<TimeWarp>();
    dual_app.insert_resource(SimTime {
        current_dt_yr: 0.01,
        ..default()
    });
    dual_app.init_resource::<SimulationConfig>();
    dual_app.add_message::<StarIgnitionEvent>();
    dual_app.add_message::<PlanetaryEngulfmentEvent>();
    dual_app.add_message::<SupernovaEvent>();
    dual_app.add_systems(Update, update_thermodynamics);
    for (name, x) in [("Star A", 1.0), ("Star B", -1.0)] {
        dual_app.world_mut().spawn((
            CelestialBody {
                name: name.to_string(),
                body_type: BodyType::YellowDwarf,
            },
            Mass(1.0),
            SimPosition(DVec3::new(x, 0.0, 0.0)),
            SimVelocity(DVec3::ZERO),
            Radius(SOLAR_RADIUS_AU),
            Temperature(5778.0),
            Luminosity(1.0),
            IgnitionState {
                is_ignited: true,
                fusion_fraction: 1.0,
                ..default()
            },
        ));
    }
    let p2 = dual_app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "P2".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(EARTH_MASS_SOLAR),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
            Radius(EARTH_RADIUS_AU),
            Temperature(100.0),
            Composition::rocky(),
            PlanetaryClimate::default(),
        ))
        .id();
    dual_app.update();
    let t_two = f64::from(
        dual_app
            .world()
            .get::<PlanetaryClimate>(p2)
            .unwrap()
            .equilibrium_temperature_k,
    );

    let ratio = t_two / t_one.max(1.0);
    let expected = 2.0_f64.powf(0.25);
    assert!(
        (ratio - expected).abs() < 0.03,
        "Dual symmetric 1 L_sun stars must scale T_eq by 2^(1/4)={expected:.4}, got {ratio:.4} (t_one={t_one:.1}, t_two={t_two:.1})"
    );
}
