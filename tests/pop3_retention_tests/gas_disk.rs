#[test]
fn test_gas_disk_dissipation_does_not_freeze_live_particles() {
    let mut app = App::new();
    app.insert_resource(DiskParameters {
        central_star_mass: 1.0,
        inner_radius_au: 0.20,
        outer_radius_au: 45.0,
        disk_mass: 0.00010,
        gas_disk_lifetime_yr: 60_000.0,
        ..default()
    });
    app.insert_resource(SimulationConfig {
        active_particles: 50_000,
        target_particle_count: 50_000,
        gas_density_scale: 1.0,
        ..default()
    });
    app.insert_resource(SimTime {
        elapsed_years: 65_000.0,
        current_dt_yr: 0.05,
        step_count: 100,
        visual_time_secs: 10.0,
    });
    app.insert_resource(TimeWarp {
        multiplier: 100.0,
        is_paused: false,
        step_once: false,
     is_reversed: false, });
    app.insert_resource(ActiveScenarioState {
        current_preset: ScenarioPreset::SolarNebulaMmsn,
        ..default()
    });
    app.add_systems(Update, dissipate_gas_disk);
    app.update();

    let cfg = app.world().resource::<SimulationConfig>();
    assert_eq!(cfg.gas_density_scale, 0.0);
    assert!(
        cfg.active_particles > 0,
        "Expired gas disk must NOT zero active_particles in Solar scenario"
    );

    assert_cpu_particles_continue_after_dissipation(&mut app);
    assert_magnetar_dissipation_stops_particles(&mut app);
    assert_gpu_particles_continue_after_dissipation();
}

fn assert_cpu_particles_continue_after_dissipation(app: &mut App) {
    // Verify CPU swarm continues advancing particles past 60,000 yr
    app.insert_resource(PlayerInteractionState::default());
    app.insert_resource(LateHeavyBombardmentState::default());
    app.insert_resource(Assets::<Mesh>::default());
    app.insert_resource(Assets::<ParticleSwarmMaterial>::default());
    app.insert_resource(ParticleSwarmData {
        positions: vec![[5.0, 0.0, 0.0]],
        velocities: vec![[0.0, 0.0, (G_ASTRO / 5.0_f64).sqrt() as f32]],
        masses: vec![1e-10],
        compositions: vec![Composition::rocky()],
        temperatures: vec![125.0],
        colors: vec![[1.0; 4]],
        mesh_positions: vec![[0.0; 3]; 4],
        mesh_colors: vec![[1.0; 4]; 4],
        bin_heads: vec![-1; 4096],
        bin_next: vec![-1; 1],
        mesh_handle: Handle::default(),
        count: 1,
        base_mass: 1e-10,
        is_dirty: false,
        pending_gpu_accretions: Vec::new(),
    });
    let mut cpu_sched = Schedule::new(Update);
    cpu_sched.add_systems(update_particle_swarm);
    cpu_sched.run(app.world_mut());
    let moved_pos = app.world().resource::<ParticleSwarmData>().positions[0];
    assert!(
        (moved_pos[0] - 5.0).abs() > 1e-3 || moved_pos[2].abs() > 1e-3,
        "CPU particle must continue orbiting after gas dissipation, got {moved_pos:?}"
    );
}

fn assert_magnetar_dissipation_stops_particles(app: &mut App) {
    // Verify MagnetarOutburst (disk_mass == 0.0) still zeroes active_particles
    app.world_mut().resource_mut::<DiskParameters>().disk_mass = 0.0;
    app.world_mut()
        .resource_mut::<DiskParameters>()
        .gas_disk_lifetime_yr = 0.0;
    app.world_mut()
        .resource_mut::<ActiveScenarioState>()
        .current_preset = ScenarioPreset::MagnetarOutburst;
    app.update();
    assert_eq!(
        app.world().resource::<SimulationConfig>().active_particles,
        0
    );
}

fn assert_gpu_particles_continue_after_dissipation() {
    // Verify headless GPU compute also continues orbiting when gas_density_scale == 0.0 & disk_mass > 0.0
    let Some((device, queue, desc)) = create_headless_wgpu_device() else {
        eprintln!("[pop3_retention_tests] SKIP GPU post-dissipation check: no wgpu adapter");
        return;
    };
    println!("[pop3_retention_tests] Post-dissipation GPU check on {desc}");

    let mut render_world = World::new();
    render_world.insert_resource(RenderDevice::from(device.clone()));
    render_world.insert_resource(RenderQueue::new(queue.clone()));
    render_world.insert_resource(GpuSimExtractedParams {
        enable_gpu_compute: true,
        dt: 0.05,
        star_mass: 1.0,
        gas_scale: 0.0,
        inner_radius: 0.20,
        outer_radius: 45.0,
        enable_gas_drag: 1,
        ref_temp_1au: 280.0,
        softening_sq: 0.008 * 0.008,
        count: 50_000,
        active_particles: 0, // even if CPU active_particles were 0, VRAM alive count governs GPU
        disk_mass: 0.00010,
        elapsed_years: 65_000.0,
        reload_generation: 1,
        snow_line_au: 2.7,
        ..default()
    });
    let mut rsched = Schedule::new(Update);
    rsched.add_systems(step_gpu_simulation_render_world);
    rsched.run(&mut render_world); // setup

    let sentinel = GpuParticle {
        pos_mass: [5.0, 0.0, 0.0, 1e-10],
        vel_temp: [0.0, 0.0, (G_ASTRO / 5.0_f64).sqrt() as f32, 125.0],
        composition: [1.0, 0.0, 0.0, 0.0],
    };
    {
        let engine = render_world.resource::<GpuParticleOrbitEngine>();
        queue.write_buffer(&engine.particle_buffer, 0, bytemuck::bytes_of(&sentinel));
    }
    rsched.run(&mut render_world); // step

    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Dissipation Readback"),
        size: std::mem::size_of::<GpuParticle>() as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    {
        let engine = render_world.resource::<GpuParticleOrbitEngine>();
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        enc.copy_buffer_to_buffer(
            &engine.particle_buffer,
            0,
            &readback,
            0,
            std::mem::size_of::<GpuParticle>() as u64,
        );
        queue.submit(Some(enc.finish()));
    }
    readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let mapped = readback.slice(..).get_mapped_range().unwrap();
    let out_p: &GpuParticle = bytemuck::from_bytes(&mapped);
    assert!(
        (out_p.pos_mass[0] - 5.0).abs() > 1e-3 || out_p.pos_mass[2].abs() > 1e-3,
        "GPU particle must continue orbiting past 60,000 yr gas dissipation, got {:?}",
        out_p.pos_mass
    );
}

#[test]
fn test_gpu_engine_does_not_wipe_particles_on_star_mass_or_outer_radius_drift() {
    let Some((device, queue, desc)) = create_headless_wgpu_device() else {
        eprintln!("[pop3_retention_tests] SKIP F4 GPU test: no wgpu adapter");
        return;
    };
    println!("[pop3_retention_tests] F4 non-wipe test on {desc}");

    let mut render_world = World::new();
    render_world.insert_resource(RenderDevice::from(device.clone()));
    render_world.insert_resource(RenderQueue::new(queue.clone()));
    let mut params = GpuSimExtractedParams {
        enable_gpu_compute: true,
        dt: 0.005,
        star_mass: 1.0,
        gas_scale: 1.0,
        inner_radius: 0.20,
        outer_radius: 45.0,
        enable_gas_drag: 1,
        ref_temp_1au: 280.0,
        softening_sq: 0.008 * 0.008,
        count: 50_000,
        active_particles: 50_000,
        disk_mass: 0.00010,
        elapsed_years: 1.0,
        reload_generation: 3,
        snow_line_au: 2.7,
        ..default()
    };
    render_world.insert_resource(params.clone());

    let mut rsched = Schedule::new(Update);
    rsched.add_systems(step_gpu_simulation_render_world);
    rsched.run(&mut render_world); // setup

    // Verify pure helper rejects star_mass and outer_radius drift
    params.star_mass = 1.50;
    params.outer_radius = 52.0;
    params.elapsed_years = 2.0;
    {
        let engine = render_world.resource::<GpuParticleOrbitEngine>();
        assert!(
            !should_reseed_gpu_scenario(engine, &params),
            "Continuous star_mass/outer_radius drift must NOT trigger GPU reseed"
        );
    }

    // Write sentinel particle at r = 123.45 AU (outside outer_radius = 45..52 AU)
    let sentinel = GpuParticle {
        pos_mass: [123.45, 0.0, 0.0, 1.0e-8],
        vel_temp: [0.0, 0.0, (G_ASTRO * 1.5 / 123.45_f64).sqrt() as f32, 30.0],
        composition: [0.5, 0.5, 0.0, 0.0],
    };
    {
        let engine = render_world.resource::<GpuParticleOrbitEngine>();
        queue.write_buffer(&engine.particle_buffer, 0, bytemuck::bytes_of(&sentinel));
    }

    render_world.insert_resource(params.clone());
    let epoch_before = render_world
        .resource::<GpuParticleOrbitEngine>()
        .restart_epoch;
    rsched.run(&mut render_world);
    let epoch_after = render_world
        .resource::<GpuParticleOrbitEngine>()
        .restart_epoch;
    assert_eq!(
        epoch_before, epoch_after,
        "restart_epoch must not increment on star_mass/outer_radius drift"
    );

    // Read back sentinel particle 0 and verify it stayed near r ~ 123.45 AU (not wiped to 0.2..45 AU)
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("F4 Sentinel Readback"),
        size: std::mem::size_of::<GpuParticle>() as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    {
        let engine = render_world.resource::<GpuParticleOrbitEngine>();
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        enc.copy_buffer_to_buffer(
            &engine.particle_buffer,
            0,
            &readback,
            0,
            std::mem::size_of::<GpuParticle>() as u64,
        );
        queue.submit(Some(enc.finish()));
    }
    readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    {
        let mapped = readback.slice(..).get_mapped_range().unwrap();
        let out_p: &GpuParticle = bytemuck::from_bytes(&mapped);
        let r_out =
            (out_p.pos_mass[0] * out_p.pos_mass[0] + out_p.pos_mass[2] * out_p.pos_mass[2]).sqrt();
        assert!(
            (r_out - 123.45).abs() < 1.0,
            "Sentinel particle was wiped! Expected r ~ 123.45 AU, got {r_out:.2}"
        );
    }
    readback.unmap();

    // Now increment reload_generation and verify reseed DOES trigger
    params.reload_generation = 4;
    {
        let engine = render_world.resource::<GpuParticleOrbitEngine>();
        assert!(
            should_reseed_gpu_scenario(engine, &params),
            "Scenario reload_generation bump MUST trigger GPU reseed"
        );
    }
    render_world.insert_resource(params);
    rsched.run(&mut render_world);
    assert_eq!(
        render_world
            .resource::<GpuParticleOrbitEngine>()
            .restart_epoch,
        epoch_before + 1
    );
}
