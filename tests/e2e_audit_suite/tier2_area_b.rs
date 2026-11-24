#[test]
fn tier2_area_b_gmc_599_vs_600_vs_605_body_threshold_continuity() {
    let (mut app_599, p_599) = spawn_minimal_gmc_far_field_world(599, 100.0);
    let (mut app_600, p_600) = spawn_minimal_gmc_far_field_world(600, 100.0);
    let (mut app_605, p_605) = spawn_minimal_gmc_far_field_world(605, 100.0);

    app_599.update();
    app_600.update();
    app_605.update();

    let vx_599 = app_599.world().get::<SimVelocity>(p_599).unwrap().0.x;
    let vx_600 = app_600.world().get::<SimVelocity>(p_600).unwrap().0.x;
    let vx_605 = app_605.world().get::<SimVelocity>(p_605).unwrap().0.x;

    assert!(vx_599 < -1e-4 && vx_600 < -1e-4 && vx_605 < -1e-4);
    assert!(
        (vx_600 - vx_599).abs() / vx_599.abs() < 0.05,
        "599 -> 600 threshold must be continuous: vx_599={vx_599}, vx_600={vx_600}"
    );
    assert!(
        (vx_605 - vx_599).abs() / vx_599.abs() < 0.05,
        "605 body GMC acceleration must match 599: vx_599={vx_599}, vx_605={vx_605}"
    );
}

#[test]
fn tier2_area_b_body_count_300_vs_301_high_time_warp_stability() {
    for count in [300usize, 301usize] {
        let mut app = create_minimal_physics_app(100_000.0, ScenarioPreset::SolarNebulaMmsn);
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
        let merc = app
            .world_mut()
            .spawn((
                CelestialBody {
                    name: "Mercury".to_string(),
                    body_type: BodyType::TerrestrialPlanet,
                },
                Mass(EARTH_MASS_SOLAR * 0.055),
                SimPosition(DVec3::new(0.387, 0.0, 0.0)),
                SimVelocity(DVec3::new(0.0, 0.0, (G_ASTRO / 0.387).sqrt())),
                SimAcceleration::default(),
                Radius(EARTH_RADIUS_AU * 0.38),
            ))
            .id();
        let earth = app
            .world_mut()
            .spawn((
                CelestialBody {
                    name: "Earth".to_string(),
                    body_type: BodyType::TerrestrialPlanet,
                },
                Mass(EARTH_MASS_SOLAR),
                SimPosition(DVec3::new(1.0, 0.0, 0.0)),
                SimVelocity(DVec3::new(0.0, 0.0, (G_ASTRO / 1.0).sqrt())),
                SimAcceleration::default(),
                Radius(EARTH_RADIUS_AU),
            ))
            .id();

        let fillers = count - 3;
        for i in 0..fillers {
            let r = 2.2 + (i as f64 / fillers as f64) * 1.2;
            let phi = (i as f64) * 2.3999;
            let vk = (G_ASTRO / r).sqrt();
            app.world_mut().spawn((
                CelestialBody {
                    name: format!("Asteroid {i}"),
                    body_type: BodyType::Asteroid,
                },
                Mass(1e-12),
                SimPosition(DVec3::new(r * phi.cos(), 0.0, r * phi.sin())),
                SimVelocity(DVec3::new(-vk * phi.sin(), 0.0, vk * phi.cos())),
                SimAcceleration::default(),
                Radius(1e-7),
            ));
        }

        for _ in 0..20 {
            app.update();
        }
        let r_merc = app.world().get::<SimPosition>(merc).unwrap().0.length();
        let r_earth = app.world().get::<SimPosition>(earth).unwrap().0.length();
        let drift = app
            .world()
            .resource::<EnergyMonitor>()
            .relative_energy_drift;
        assert!(
            (r_merc - 0.387).abs() < 0.05,
            "count={count}: Mercury must remain stable at 100,000x, r={r_merc}"
        );
        assert!(
            (r_earth - 1.0).abs() < 0.06,
            "count={count}: Earth must remain stable at 100,000x, r={r_earth}"
        );
        assert!(
            drift < 1e-3,
            "count={count}: Energy drift must remain < 1e-3, got {drift}"
        );
    }
}

#[test]
fn tier2_area_b_orbit_eval_exact_2000_to_20000_au_oort_range() {
    for a in [2000.0, 2001.0, 10_000.0, 20_000.0] {
        for ecc in [0.0, 0.35] {
            let (pos, vel) = keplerian_elements_to_cartesian(a, ecc, 0.2, 0.4, 0.1, 0.0, 1.0);
            let el = state_vectors_to_orbital_elements(pos, vel, 1.0, 1e-12)
                .expect("valid Oort orbital elements");
            let p = a * (1.0 - ecc * ecc);
            let pos_peri = position_at_true_anomaly_dvec_with_p(&el, p, 0.0);
            let pos_apo = position_at_true_anomaly_dvec(&el, PI);
            assert!(
                pos_peri.is_some() && pos_apo.is_some(),
                "Orbit evaluation must succeed for a={a} AU, e={ecc}"
            );
            let r_apo = pos_apo.unwrap().length();
            let expected_apo = a * (1.0 + ecc);
            assert!(
                (r_apo - expected_apo).abs() < 1e-3,
                "Apoapsis mismatch at a={a}, e={ecc}: got {r_apo}, expected {expected_apo}"
            );
        }
    }
}

#[test]
fn tier2_area_b_oort_single_large_dt_vs_subcycled_invariance() {
    let make_oort_app = |dt_yr: f64| {
        let mut app = App::new();
        app.init_resource::<TimeWarp>();
        app.insert_resource(SimTime {
            elapsed_years: 0.0,
            current_dt_yr: dt_yr,
            step_count: 1,
            visual_time_secs: 0.1,
        });
        app.add_plugins(OortPlugin);
        app.insert_resource(OortCloudConfig {
            secular_accel_factor: 1000.0,
            ..default()
        });
        app.world_mut().spawn((
            CelestialBody {
                name: "Sun".to_string(),
                body_type: BodyType::YellowDwarf,
            },
            CentralStar,
            Mass(1.0),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
        ));
        let (pos, vel) = keplerian_elements_to_cartesian(
            5000.0,
            0.5,
            65.0_f64.to_radians(),
            45.0_f64.to_radians(),
            0.0,
            0.0,
            1.0,
        );
        let comet = app
            .world_mut()
            .spawn((
                CelestialBody {
                    name: "Oort Comet".to_string(),
                    body_type: BodyType::Comet,
                },
                Mass(1e-15),
                SimPosition(pos),
                SimVelocity(vel),
                Radius(1e-7),
                Temperature(30.0),
                OortComet {
                    semi_major_axis_au: 5000.0,
                    eccentricity: 0.5,
                    inclination_rad: 65.0_f64.to_radians(),
                    argument_of_periapsis_rad: 45.0_f64.to_radians(),
                    original_perihelion_au: 2500.0,
                    current_perihelion_au: 2500.0,
                    volatile_ice_fraction: 0.9,
                    outgassing_rate: 0.0,
                    is_infall_trajectory: false,
                    is_sungrazer: false,
                    is_active_sublimating: false,
                    cumulative_volatile_loss_kg: 0.0,
                },
            ))
            .id();
        (app, comet)
    };

    let (mut app_coarse, c_coarse) = make_oort_app(100.0);
    app_coarse.update();

    let (mut app_fine, c_fine) = make_oort_app(1.0);
    for _ in 0..100 {
        app_fine.update();
    }

    let e_coarse = app_coarse
        .world()
        .get::<OortComet>(c_coarse)
        .unwrap()
        .eccentricity;
    let e_fine = app_fine
        .world()
        .get::<OortComet>(c_fine)
        .unwrap()
        .eccentricity;
    assert!(
        (e_coarse - e_fine).abs() < 0.02,
        "Oort single 100 yr step must subcycle cleanly to match 100 x 1 yr steps: e_coarse={e_coarse}, e_fine={e_fine}"
    );
}

#[test]
fn tier2_area_b_alfven_blast_wave_large_dt_radius_age_consistency() {
    let mut app = App::new();
    app.init_resource::<TimeWarp>();
    app.insert_resource(SimTime {
        elapsed_years: 0.0,
        current_dt_yr: 5.0,
        step_count: 1,
        visual_time_secs: 0.1,
    });
    app.add_plugins(NeutronStarPlugin);

    let r0 = 0.05;
    let speed = C_LIGHT_AU_YR * 0.999;
    let wave = app
        .world_mut()
        .spawn(AlfvenBlastWave {
            source_entity: Entity::PLACEHOLDER,
            origin_au: DVec3::ZERO,
            radius_au: r0,
            expansion_speed_au_yr: speed,
            energy_erg: 1e45,
            luminosity_solar: 1e8,
            synchrotron_brightness: 1.0,
            age_seconds: 0.0,
            max_radius_au: 200.0,
        })
        .id();

    app.update();

    let w = app
        .world()
        .get::<AlfvenBlastWave>(wave)
        .expect("wave survives within max_radius_au=200");
    let delta_r = w.radius_au - r0;
    let age_yr = w.age_seconds / YEAR_SECONDS;
    assert!(age_yr > 0.0);
    let implied_speed = delta_r / age_yr;
    let rel_err = (implied_speed - speed).abs() / speed;
    assert!(
        rel_err < 1e-3,
        "Alfvén age_seconds must advance synchronously with clamped radius step: implied_speed={implied_speed:.2}, expected={speed:.2}"
    );
}
