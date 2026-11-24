#[test]
fn tier1_area_a_pop3_solar_outer_disk_steal_slow_vs_fast_warp() {
    let (mut slow_app, slow_pop3) = build_pop3_solar_swarm_app(10.0, 240);
    let (mut fast_app, fast_pop3) = build_pop3_solar_swarm_app(10_000.0, 240);

    // Run slow branch for 4.5 yr (900 frames at 0.005 yr/frame).
    for _ in 0..900 {
        slow_app.update();
    }
    let slow_dt_sync = slow_app.world().resource::<SimTime>().current_dt_yr;
    assert!(
        (slow_dt_sync - 0.005).abs() < 1e-6,
        "SimTime.current_dt_yr must match slow 10x step (0.005), got {slow_dt_sync}"
    );

    // Run fast branch for equivalent ~5.0 yr (1 frame at 10,000x = 5.0 yr).
    fast_app.update();
    let fast_dt_sync = fast_app.world().resource::<SimTime>().current_dt_yr;
    assert!(
        (fast_dt_sync - 5.0).abs() < 1e-4,
        "SimTime.current_dt_yr must match fast 10,000x step (5.0 yr), got {fast_dt_sync}"
    );

    let (slow_retained, slow_pos) = count_particles_near_entity(&slow_app, slow_pop3, 30.0);
    let (fast_retained, fast_pos) = count_particles_near_entity(&fast_app, fast_pop3, 30.0);

    assert!(
        slow_pos.length() > 90.0 && fast_pos.length() > 90.0,
        "Both escaping Pop-III stars must travel past 90 AU: slow={slow_pos:?}, fast={fast_pos:?}"
    );
    assert!(
        slow_retained >= 8,
        "Slow-warp Pop-III should retain stolen outer-disk particles, got {slow_retained}"
    );
    assert!(
        fast_retained >= slow_retained / 2 && fast_retained >= 8,
        "Fast-warp (10,000x) Pop-III must retain stolen outer-disk particles comparably to slow-warp: fast={fast_retained}, slow={slow_retained}"
    );
}

#[test]
fn tier1_area_a_companion_captured_particles_bypass_central_circularization() {
    let mut swarm = make_compact_swarm(32);
    let comp_pos = DVec3::new(110.0, 0.0, 0.0);
    let comp_vel = DVec3::new(12.0, 0.0, 6.0);
    let comp_mass = 120.0;

    for i in 0..32 {
        let r_rel = 3.0 + (i as f64) * 0.25;
        let phi = (i as f64) * TAU / 32.0;
        let v_rel = (G_ASTRO * comp_mass / r_rel).sqrt();
        // Inclined 3D orbit around the escaping companion at 110 AU.
        let rel_pos = DVec3::new(r_rel * phi.cos(), 1.5, r_rel * phi.sin());
        let rel_vel = DVec3::new(-v_rel * phi.sin(), 2.0, v_rel * phi.cos());
        let p = comp_pos + rel_pos;
        let v = comp_vel + rel_vel;
        swarm.positions[i] = [p.x as f32, p.y as f32, p.z as f32];
        swarm.velocities[i] = [v.x as f32, v.y as f32, v.z as f32];
        swarm.masses[i] = 1e-10;
    }

    let disk_params = DiskParameters::default();
    let comp_ent = Entity::from_bits(77);
    let massive = vec![(comp_ent, comp_pos, comp_mass, BodyType::PopulationIIIStar)];
    let params = ParticleIntegrationParams {
        star_pos_f32: [0.0, 0.0, 0.0],
        star_m: 1.0,
        g_const: G_ASTRO as f32,
        shockwave_r: 0.0,
        enable_gas_drag: true,
        gas_scale: 1.0,
        star_is_ignited: true,
        quasar_blown_out: false,
        tractor_pos_mass: [0.0; 4],
        speed_mult: 1000.0,
        visual_flow_dt: 0.05,
        gpu_active: false,
        lhb_active: false,
        lhb_resonance: false,
        disk_params: &disk_params,
        massive_bodies: &massive,
        base_mass: swarm.base_mass,
    };

    let _ = integrate_particles_and_collect_accretions(&mut swarm, &params);

    let expected_comp_pos = comp_pos + comp_vel * 0.05;
    let mut co_moving_non_planar = 0usize;
    for pos in swarm.positions.iter().take(32) {
        let p = DVec3::new(f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2]));
        let dist_to_comp = p.distance(expected_comp_pos);
        if dist_to_comp < 15.0 && pos[1].abs() > 0.5 {
            co_moving_non_planar += 1;
        }
    }

    assert!(
        co_moving_non_planar >= 20,
        "Companion-captured particles must bypass central-star circularization and vertical h_disk clamping: only {co_moving_non_planar}/32 remained co-moving & inclined"
    );
}

#[test]
fn tier1_area_a_uncommitted_limits_hill_exclusion_and_1to1_moons() {
    let orbit_wgsl = std::fs::read_to_string("assets/shaders/particle_orbit.wgsl")
        .expect("read particle_orbit.wgsl");
    assert!(
        orbit_wgsl.contains("max(uniforms.outer_radius * 12.0, 600.0)"),
        "particle_orbit.wgsl must retain uncommitted 12x outer_radius / 600 AU escape/deep_space limit"
    );
    assert!(
        orbit_wgsl.contains("uniforms.outer_radius * 1.10"),
        "particle_orbit.wgsl must retain 1.10 * outer_radius central gas-drag cutoff"
    );
    assert!(
        !orbit_wgsl.contains("clamped_r = uniforms.outer_radius * 1.05"),
        "particle_orbit.wgsl must not reintroduce outer_radius * 1.05 radial clamp"
    );

    let nuc_wgsl = std::fs::read_to_string("assets/shaders/particle_nucleate.wgsl")
        .expect("read particle_nucleate.wgsl");
    assert!(
        nuc_wgsl.contains("nu.outer_radius * 4.0, 200.0"),
        "particle_nucleate.wgsl must retain 4x outer_radius / 200 AU nucleation bound"
    );
    assert!(
        nuc_wgsl.contains("mb.w >= 0.08") && nuc_wgsl.contains("1.5"),
        "particle_nucleate.wgsl must retain companion >= 0.08 M_sun Hill exclusion cap (1.5 AU)"
    );

    // Verify 1:1 physical moon orbital distances in Solar & Kepler-16 scenarios.
    let mut world = World::new();
    let mut disk = DiskParameters::default();
    let mut cmds = world.commands();
    spawn_solar_nebula_mmsn(&mut cmds, &mut disk);
    spawn_kepler_16_system(&mut cmds, &mut disk);
    world.flush();

    let mut moons: FxHashMap<String, f64> = FxHashMap::default();
    let mut q = world.query::<(&CelestialBody, &SatelliteOf)>();
    for (body, sat) in q.iter(&world) {
        moons.insert(body.name.clone(), sat.semi_major_axis_au);
    }
    let find_moon = |prefix: &str| -> f64 {
        moons
            .iter()
            .find_map(|(k, &v)| k.starts_with(prefix).then_some(v))
            .unwrap_or_else(|| panic!("Missing moon starting with '{prefix}'"))
    };

    assert!((find_moon("Io ") - 0.002_819).abs() < 1e-4);
    assert!((find_moon("Europa ") - 0.004_486).abs() < 1e-4);
    assert!((find_moon("Ganymede ") - 0.007_155).abs() < 1e-4);
    assert!((find_moon("Callisto ") - 0.012_585).abs() < 1e-4);
    assert!((find_moon("Enceladus ") - 0.001_591).abs() < 1e-4);
    assert!((find_moon("Kepler-16b I") - 0.0045).abs() < 1e-4);
}

#[test]
fn tier1_area_a_gas_disk_dissipation_does_not_freeze_particles() {
    let mut app = App::new();
    app.insert_resource(SimulationConfig {
        enable_gpu_compute: true,
        gpu_compute_active: true,
        active_particles: 500_000,
        gas_density_scale: 0.5,
        ..default()
    });
    app.insert_resource(DiskParameters {
        gas_disk_lifetime_yr: 100.0,
        ..default()
    });
    app.insert_resource(SimTime {
        elapsed_years: 1_000.0,
        current_dt_yr: 10.0,
        step_count: 100,
        visual_time_secs: 1.0,
    });
    app.insert_resource(TimeWarp::default());
    app.add_message::<StarIgnitionEvent>();
    app.add_systems(Update, dissipate_gas_disk);

    app.world_mut().spawn((
        CentralStar,
        CelestialBody {
            name: "Sun".to_string(),
            body_type: BodyType::YellowDwarf,
        },
        Mass(1.0),
        IgnitionState {
            core_temperature: 1.5e7,
            fusion_fraction: 1.0,
            is_ignited: true,
            shockwave_radius: 0.0,
        },
    ));

    for _ in 0..5 {
        app.update();
    }

    let cfg = app.world().resource::<SimulationConfig>();
    assert!(
        cfg.gas_density_scale <= 0.01,
        "Gas disk should dissipate at elapsed=1000 yr"
    );
    assert!(
        cfg.active_particles > 0,
        "dissipate_gas_disk must NOT clamp active_particles to 0 while VRAM particles remain active (got {})",
        cfg.active_particles
    );
}

#[test]
fn tier1_area_a_gpu_uniforms_592_bytes_and_reseed_drift_guard() {
    assert_eq!(size_of::<GpuOrbitUniforms>(), 592);
    assert_eq!(size_of::<GpuDiskNucleationUniforms>(), 592);
    assert_eq!(size_of::<GpuCompactReadback>(), 144);
    assert_eq!(size_of::<GpuNucleationReadback>(), 272);

    let orbit_wgsl = std::fs::read_to_string("assets/shaders/particle_orbit.wgsl")
        .expect("read particle_orbit.wgsl");
    validate_wgsl_str(&orbit_wgsl, "assets/shaders/particle_orbit.wgsl");

    let nuc_wgsl = std::fs::read_to_string("assets/shaders/particle_nucleate.wgsl")
        .expect("read particle_nucleate.wgsl");
    validate_wgsl_str(&nuc_wgsl, "assets/shaders/particle_nucleate.wgsl");

    // Verify F4: compute_node.rs must NOT reseed the 500k buffer on star_mass or outer_radius drift.
    let compute_node_src =
        std::fs::read_to_string("src/gpu/compute_node.rs").expect("read compute_node.rs");
    assert!(
        !compute_node_src.contains("(params.star_mass - engine.last_star_mass).abs() > 0.05")
            && !compute_node_src.contains("(params.outer_radius - engine.last_disk_outer_r).abs()"),
        "compute_node.rs must not wipe the 500k GPU particle buffer on continuous star_mass or outer_radius drift"
    );

    // Verify F5: particle_nucleate.wgsl deposit_cells prevents i32 atomicAdd overflow above 8,191 particles/cell.
    assert!(
        !nuc_wgsl.contains("i32(round(p_rel.x * 512.0)) * wi"),
        "particle_nucleate.wgsl still multiplies 512.0 * wi (up to 128) in signed i32 atomicAdd, overflowing above 8,191 dense particles/cell"
    );
}
