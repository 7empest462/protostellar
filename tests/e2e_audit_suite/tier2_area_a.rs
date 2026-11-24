#[test]
fn tier2_area_a_time_warp_extremes_min_to_max_speed_dt_sync() {
    let mut app = create_headless_sim_app();
    app.init_resource::<Assets<Mesh>>();
    app.init_resource::<Assets<ParticleSwarmMaterial>>();
    app.add_systems(Update, update_particle_swarm.after(step_physics_simulation));
    app.world_mut()
        .resource_mut::<SimulationConfig>()
        .enable_gpu_compute = false;
    load_scenario_and_flush(&mut app, ScenarioPreset::SolarNebulaMmsn);
    app.world_mut()
        .insert_resource(seed_outer_disk_swarm(128, 1.0, 2.0, 20.0));

    // Paused -> dt == 0.0
    {
        let mut tw = app.world_mut().resource_mut::<TimeWarp>();
        tw.is_paused = true;
        tw.multiplier = 10_000.0;
    }
    app.update();
    assert_eq!(app.world().resource::<SimTime>().current_dt_yr, 0.0);

    for mult in [
        TimeWarp::MIN_SPEED,
        1.0,
        50.0,
        1000.0,
        100_000.0,
        TimeWarp::MAX_SPEED,
    ] {
        {
            let mut tw = app.world_mut().resource_mut::<TimeWarp>();
            tw.is_paused = false;
            tw.multiplier = mult;
        }
        app.update();
        let sim_dt = app.world().resource::<SimTime>().current_dt_yr;
        assert!(
            sim_dt.is_finite() && sim_dt > 0.0,
            "SimTime.current_dt_yr must be positive & finite at mult={mult}: {sim_dt}"
        );
        let swarm = app.world().resource::<ParticleSwarmData>();
        for (i, pos) in swarm.positions.iter().enumerate().take(swarm.count) {
            assert!(
                pos[0].is_finite() && pos[1].is_finite() && pos[2].is_finite(),
                "Swarm particle {i} became non-finite at mult={mult}"
            );
        }
    }
}

#[test]
fn tier2_area_a_zero_star_mass_and_zero_radius_orbit_shader_safety() {
    let mut swarm = make_compact_swarm(16);
    for i in 0..16 {
        swarm.positions[i] = [1.0 + i as f32 * 0.5, 0.0, 0.0];
        swarm.velocities[i] = [0.0, 0.0, 2.0];
        swarm.masses[i] = 1e-10;
    }
    let disk_params = DiskParameters::default();
    let massive = vec![(
        Entity::from_bits(5),
        DVec3::new(3.0, 0.0, 0.0),
        EARTH_MASS_SOLAR,
        BodyType::TerrestrialPlanet,
    )];
    let params = ParticleIntegrationParams {
        star_pos_f32: [0.0; 3],
        star_m: 0.0,
        g_const: G_ASTRO as f32,
        shockwave_r: 0.0,
        enable_gas_drag: true,
        gas_scale: 1.0,
        star_is_ignited: false,
        quasar_blown_out: false,
        tractor_pos_mass: [0.0; 4],
        speed_mult: 100.0,
        visual_flow_dt: 0.02,
        gpu_active: false,
        lhb_active: false,
        lhb_resonance: false,
        disk_params: &disk_params,
        massive_bodies: &massive,
        base_mass: swarm.base_mass,
    };

    let _ = integrate_particles_and_collect_accretions(&mut swarm, &params);
    for i in 0..16 {
        assert!(swarm.positions[i].iter().all(|v| v.is_finite()));
        assert!(swarm.velocities[i].iter().all(|v| v.is_finite()));
        assert!(swarm.temperatures[i].is_finite());
    }

    let orbit_wgsl = std::fs::read_to_string("assets/shaders/particle_orbit.wgsl")
        .expect("read particle_orbit.wgsl");
    assert!(
        !orbit_wgsl.contains("3.0 * uniforms.star_mass"),
        "particle_orbit.wgsl must guard uniforms.star_mass against 0.0 division in Hill radius calculation"
    );
}

#[test]
fn tier2_area_a_gas_drag_110_percent_outer_radius_cutoff_boundary() {
    let disk_params = DiskParameters {
        central_star_mass: 1.0,
        outer_radius_au: 40.0,
        ..default()
    };

    // Place two identical eccentric particles: one at 1.09 * R_out (inside drag), one at 1.11 * R_out (outside drag).
    let r_in = 40.0 * 1.09;
    let r_out = 40.0 * 1.11;
    let mut swarm = make_compact_swarm(2);
    swarm.positions[0] = [r_in as f32, 0.0, 0.0];
    swarm.positions[1] = [r_out as f32, 0.0, 0.0];
    let v_in = (G_ASTRO / r_in).sqrt() as f32;
    let v_out = (G_ASTRO / r_out).sqrt() as f32;
    // Give both a non-zero radial velocity to observe aerodynamic damping vs pure Keplerian.
    swarm.velocities[0] = [0.5, 0.0, v_in];
    swarm.velocities[1] = [0.5, 0.0, v_out];
    swarm.masses = vec![1e-10, 1e-10];

    let massive: Vec<(Entity, DVec3, f64, BodyType)> = Vec::new();
    let params = ParticleIntegrationParams {
        star_pos_f32: [0.0; 3],
        star_m: 1.0,
        g_const: G_ASTRO as f32,
        shockwave_r: 0.0,
        enable_gas_drag: true,
        gas_scale: 1.0,
        star_is_ignited: true,
        quasar_blown_out: false,
        tractor_pos_mass: [0.0; 4],
        speed_mult: 100.0,
        visual_flow_dt: 0.05,
        gpu_active: false,
        lhb_active: false,
        lhb_resonance: false,
        disk_params: &disk_params,
        massive_bodies: &massive,
        base_mass: swarm.base_mass,
    };

    let _ = integrate_particles_and_collect_accretions(&mut swarm, &params);
    assert!(swarm.positions[0].iter().all(|v| v.is_finite()));
    assert!(swarm.positions[1].iter().all(|v| v.is_finite()));

    // Inside 1.10 * R_out, radial perturbation is damped; outside, radial motion is undamped.
    let p_in = DVec3::new(
        f64::from(swarm.positions[0][0]),
        0.0,
        f64::from(swarm.positions[0][2]),
    );
    let p_out = DVec3::new(
        f64::from(swarm.positions[1][0]),
        0.0,
        f64::from(swarm.positions[1][2]),
    );
    let dr_in = (p_in.length() - r_in).abs();
    let dr_out = (p_out.length() - r_out).abs();
    assert!(
        dr_out > dr_in,
        "Particle outside 1.10 * R_out ({r_out}) must be free of central gas drag damping compared to {r_in}: dr_in={dr_in}, dr_out={dr_out}"
    );
}

#[test]
fn tier2_area_a_nucleation_dense_cell_above_8191_particles_no_i32_overflow() {
    let mut last_yr = 0.0;
    let params = GpuSimExtractedParams {
        star_mass: 1.0,
        inner_radius: 0.2,
        outer_radius: 45.0,
        disk_mass: 0.01,
        gas_scale: 1.0,
        elapsed_years: 100.0,
        snow_line_au: 2.7,
        ..default()
    };
    let u = build_nucleation_uniforms(&params, 500_000, 1e-9, &mut last_yr, 7);
    assert_eq!(u.enable_promotion, 1);

    let nuc_wgsl = std::fs::read_to_string("assets/shaders/particle_nucleate.wgsl")
        .expect("read particle_nucleate.wgsl");
    validate_wgsl_str(&nuc_wgsl, "assets/shaders/particle_nucleate.wgsl");
    assert!(
        !nuc_wgsl.contains("i32(round(p_rel.x * 512.0)) * wi"),
        "deposit_cells must not overflow signed i32 atomics when > 8,191 particles fall into one cell"
    );
}

#[test]
fn tier2_area_a_deep_space_retirement_and_promotion_bounds() {
    let disk_params = DiskParameters {
        central_star_mass: 1.0,
        outer_radius_au: 45.0,
        ..default()
    };
    let mut swarm = make_compact_swarm(3);
    // 0: 180 AU (active, inside promotion bound 200 AU)
    // 1: 250 AU (active, between 200 AU and 600 AU retirement bound)
    // 2: 650 AU (beyond max(12*45, 600) = 600 AU -> must retire)
    let radii = [180.0_f64, 250.0_f64, 650.0_f64];
    for (i, &r) in radii.iter().enumerate() {
        let vk = (G_ASTRO / r).sqrt() as f32;
        swarm.positions[i] = [r as f32, 0.0, 0.0];
        swarm.velocities[i] = [0.0, 0.0, vk];
        swarm.masses[i] = 1e-8;
    }

    let massive: Vec<(Entity, DVec3, f64, BodyType)> = Vec::new();
    let params = ParticleIntegrationParams {
        star_pos_f32: [0.0; 3],
        star_m: 1.0,
        g_const: G_ASTRO as f32,
        shockwave_r: 0.0,
        enable_gas_drag: false,
        gas_scale: 0.0,
        star_is_ignited: true,
        quasar_blown_out: false,
        tractor_pos_mass: [0.0; 4],
        speed_mult: 100.0,
        visual_flow_dt: 0.01,
        gpu_active: false,
        lhb_active: false,
        lhb_resonance: false,
        disk_params: &disk_params,
        massive_bodies: &massive,
        base_mass: swarm.base_mass,
    };

    let _ = integrate_particles_and_collect_accretions(&mut swarm, &params);
    assert!(swarm.masses[0] > 0.0, "180 AU particle must remain active");
    assert!(
        swarm.masses[1] > 0.0,
        "250 AU particle must remain active below 600 AU retirement limit"
    );
    assert_eq!(
        swarm.masses[2], 0.0,
        "650 AU particle beyond 600 AU limit must be retired"
    );

    // Check promotion boundary: 180 AU (< 200 AU) is promoted, while 250 AU (> 200 AU) stays active.
    let (promoted, active_count) =
        check_clump_promotions(&mut swarm, &disk_params, 2, false, 100.0);
    assert_eq!(
        promoted.len(),
        1,
        "180 AU clump inside 200 AU bound must promote"
    );
    assert_eq!(
        active_count, 1,
        "250 AU particle outside 200 AU promotion bound must remain active"
    );
}
