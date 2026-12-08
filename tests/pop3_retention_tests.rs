//! M1 Pop-III / O-Star High Time-Warp Retention & GPU/CPU Swarm Verification Tests (F1–F6).

use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::render::MainWorld;
use bevy::render::renderer::{RenderDevice, RenderQueue};
use protostellar::game::phases::LateHeavyBombardmentState;
use protostellar::gpu::buffers::{
    GpuDiskNucleationUniforms, GpuNucleationReadback, GpuParticle, NUCLEATION_CELL_U32S,
    NUCLEATION_NUM_CELLS,
};
use protostellar::gpu::compute_node::{
    GpuParticleOrbitEngine, GpuSimExtractedParams, build_gpu_disk_particles, extract_gpu_sim_data,
    should_reseed_gpu_scenario, step_gpu_simulation_render_world,
};
use protostellar::rendering::particle_swarm::{
    ParticleSwarmData, ParticleSwarmMaterial, SwarmPreStepPositions,
    snapshot_particle_swarm_pre_physics, update_particle_swarm,
};
use protostellar::simulation::components::*;
use protostellar::simulation::disk::planetesimals::dissipate_gas_disk;
use protostellar::simulation::physics::step_physics_simulation;
use protostellar::simulation::resources::*;
use protostellar::simulation::scenarios::{
    ActiveScenarioState, ScenarioPreset, ScenarioReloadGeneration,
};
use protostellar::utils::constants::{G_ASTRO, JUPITER_MASS_SOLAR, SOLAR_RADIUS_AU};

use wgpu::util::DeviceExt;

fn create_headless_wgpu_device() -> Option<(wgpu::Device, wgpu::Queue, String)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = bevy::tasks::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .ok()?;
    let info = adapter.get_info();
    let desc = format!("{} ({:?})", info.name, info.backend);
    let (device, queue) =
        bevy::tasks::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
    Some((device, queue, desc))
}

fn build_solar_with_intruder_world(
    intruder_mass: f64,
    intruder_type: BodyType,
    intruder_name: &str,
    intruder_vel: DVec3,
    warp_multiplier: f64,
    reload_gen: u64,
) -> (World, Entity) {
    let mut world = World::new();
    world.insert_resource(DiskParameters {
        central_star_mass: 1.0,
        inner_radius_au: 0.20,
        outer_radius_au: 45.0,
        disk_mass: 0.00010,
        snow_line_au: 2.7,
        gas_disk_lifetime_yr: 60_000.0,
        reference_temp_1au: 280.0,
        ..default()
    });
    world.insert_resource(SimulationConfig {
        enable_gas_drag: true,
        gas_density_scale: 1.0,
        base_dt_yr: 0.0005,
        max_substeps_per_frame: 48,
        target_particle_count: 50_000,
        active_particles: 50_000,
        enable_gpu_compute: false,
        gpu_compute_active: false,
        ..default()
    });
    world.insert_resource(TimeWarp {
        multiplier: warp_multiplier,
        is_paused: false,
        step_once: false,
        is_reversed: false,
    });
    world.insert_resource(SimTime::default());
    world.insert_resource(EnergyMonitor::default());
    world.insert_resource(PlayerInteractionState::default());
    world.insert_resource(LateHeavyBombardmentState::default());
    world.insert_resource(ActiveScenarioState {
        current_preset: ScenarioPreset::SolarNebulaMmsn,
        ..default()
    });
    world.insert_resource(ScenarioReloadGeneration(reload_gen));

    world.spawn((
        CentralStar,
        CelestialBody {
            name: "Sun".to_string(),
            body_type: BodyType::YellowDwarf,
        },
        Mass(1.0),
        Radius(SOLAR_RADIUS_AU),
        Temperature(5778.0),
        Luminosity(1.0),
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
        SimAcceleration(DVec3::ZERO),
        IgnitionState {
            is_ignited: true,
            fusion_fraction: 1.0,
            ..default()
        },
    ));

    world.spawn((
        CelestialBody {
            name: "Jupiter".to_string(),
            body_type: BodyType::GasGiant,
        },
        Mass(JUPITER_MASS_SOLAR),
        Radius(0.00048),
        Composition::pure_hydrogen(),
        SimPosition(DVec3::new(0.0, 0.0, 5.2)),
        SimVelocity(DVec3::new(-(G_ASTRO / 5.2).sqrt(), 0.0, 0.0)),
        SimAcceleration(DVec3::ZERO),
    ));

    let intruder_pos = DVec3::new(40.0, 0.0, 0.0);
    let intruder = world
        .spawn((
            CelestialBody {
                name: intruder_name.to_string(),
                body_type: intruder_type,
            },
            Mass(intruder_mass),
            Radius(if intruder_mass > 30.0 {
                12.0 * SOLAR_RADIUS_AU
            } else {
                5.0 * SOLAR_RADIUS_AU
            }),
            Composition::solar_gas(),
            Temperature(35_000.0),
            Luminosity(1_000.0),
            SimPosition(intruder_pos),
            SimVelocity(intruder_vel),
            SimAcceleration(DVec3::ZERO),
            IgnitionState {
                is_ignited: true,
                fusion_fraction: 1.0,
                ..default()
            },
        ))
        .id();

    (world, intruder)
}

fn generate_stolen_disk_ring(
    n: usize,
    intruder_pos: DVec3,
    intruder_vel: DVec3,
    intruder_mass: f64,
) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<f32>) {
    let mut positions = Vec::with_capacity(n);
    let mut velocities = Vec::with_capacity(n);
    let mut masses = Vec::with_capacity(n);

    for i in 0..n {
        let frac = (i as f64) / (n as f64);
        let d = 2.0 + 4.0 * ((i % 16) as f64 / 15.0);
        let phi = frac * std::f64::consts::TAU * 3.0;
        let tilt = ((i % 5) as f64 - 2.0) * 0.06;
        let rel_p = DVec3::new(d * phi.cos(), d * tilt.sin(), d * phi.sin());
        let v_orb = (G_ASTRO * intruder_mass / d).sqrt();
        let tangent = DVec3::new(-phi.sin(), 0.0, phi.cos());
        let rel_v = tangent * v_orb;

        let p = intruder_pos + rel_p;
        let v = intruder_vel + rel_v;
        positions.push([p.x as f32, p.y as f32, p.z as f32]);
        velocities.push([v.x as f32, v.y as f32, v.z as f32]);
        masses.push(1.0e-10_f32);
    }

    (positions, velocities, masses)
}

fn median_sorted(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    if values.is_empty() {
        f64::INFINITY
    } else {
        values[values.len() / 2]
    }
}

fn run_cpu_retention_case(
    intruder_mass: f64,
    intruder_type: BodyType,
    intruder_name: &str,
    intruder_vel: DVec3,
    warp_multiplier: f64,
    target_years: f64,
) -> (usize, usize, f64, f64) {
    let n = 128usize;
    let (mut world, intruder) = build_solar_with_intruder_world(
        intruder_mass,
        intruder_type,
        intruder_name,
        intruder_vel,
        warp_multiplier,
        1,
    );
    let (positions, velocities, masses) =
        generate_stolen_disk_ring(n, DVec3::new(40.0, 0.0, 0.0), intruder_vel, intruder_mass);

    world.insert_resource(Assets::<Mesh>::default());
    world.insert_resource(Assets::<ParticleSwarmMaterial>::default());
    world.insert_resource(ParticleSwarmData {
        positions,
        velocities,
        masses,
        compositions: vec![Composition::solar_gas(); n],
        temperatures: vec![1200.0; n],
        colors: vec![[1.0, 0.8, 0.6, 1.0]; n],
        mesh_positions: vec![[0.0; 3]; n * 4],
        mesh_colors: vec![[1.0; 4]; n * 4],
        bin_heads: vec![-1; 4096],
        bin_next: vec![-1; n],
        mesh_handle: Handle::default(),
        count: n,
        base_mass: 1.0e-10,
        is_dirty: false,
        pending_gpu_accretions: Vec::new(),
    });

    world.insert_resource(SwarmPreStepPositions::default());
    let mut schedule = Schedule::new(Update);
    schedule.add_systems(
        (
            snapshot_particle_swarm_pre_physics,
            step_physics_simulation,
            update_particle_swarm,
        )
            .chain(),
    );

    let mut steps = 0usize;
    while world.resource::<SimTime>().elapsed_years < target_years && steps < 20_000 {
        schedule.run(&mut world);
        steps += 1;
    }
    assert!(
        world.resource::<SimTime>().elapsed_years >= target_years,
        "CPU run did not reach {target_years} yr at {warp_multiplier}x"
    );

    let star_pos = world.get::<SimPosition>(intruder).unwrap().0;
    let sun_pos = world
        .query_filtered::<&SimPosition, With<CentralStar>>()
        .single(&world)
        .map_or(DVec3::ZERO, |p| p.0);
    let swarm = world.resource::<ParticleSwarmData>();
    let mut retained = 0usize;
    let mut left_behind = 0usize;
    let mut dists = Vec::with_capacity(n);

    for i in 0..n {
        let m = swarm.masses[i];
        let p = swarm.positions[i];
        if m > 0.0 && p[0].is_finite() && p[1].is_finite() && p[2].is_finite() {
            let pv = DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
            let d = (pv - star_pos).length();
            dists.push(d);
            if d < 20.0 {
                retained += 1;
            }
            if (pv - sun_pos).length() < 60.0 {
                left_behind += 1;
            }
        }
    }

    (
        retained,
        left_behind,
        median_sorted(dists),
        (star_pos - sun_pos).length(),
    )
}

fn run_gpu_retention_case(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    intruder_mass: f64,
    intruder_type: BodyType,
    intruder_name: &str,
    intruder_vel: DVec3,
    warp_multiplier: f64,
    target_years: f64,
) -> (usize, usize, f64, f64) {
    let n = 128usize;
    let (mut main_world_inner, intruder) = build_solar_with_intruder_world(
        intruder_mass,
        intruder_type,
        intruder_name,
        intruder_vel,
        warp_multiplier,
        1,
    );
    {
        let mut cfg = main_world_inner.resource_mut::<SimulationConfig>();
        cfg.enable_gpu_compute = true;
        cfg.gpu_compute_active = true;
    }

    let mut physics_schedule = Schedule::new(Update);
    physics_schedule.add_systems(step_physics_simulation);

    let mut extract_schedule = Schedule::new(ExtractSchedule);
    extract_schedule.add_systems(extract_gpu_sim_data);

    let mut render_world = World::new();
    render_world.insert_resource(RenderDevice::from(device.clone()));
    render_world.insert_resource(RenderQueue::new(queue.clone()));
    render_world.insert_resource(MainWorld::default());

    let mut render_schedule = Schedule::new(Update);
    render_schedule.add_systems(step_gpu_simulation_render_world);

    // Frame 0: extract and initialize GpuParticleOrbitEngine
    {
        let mut mw = render_world.resource_mut::<MainWorld>();
        std::mem::swap(&mut **mw, &mut main_world_inner);
    }
    extract_schedule.run(&mut render_world);
    {
        let mut mw = render_world.resource_mut::<MainWorld>();
        std::mem::swap(&mut **mw, &mut main_world_inner);
    }
    render_schedule.run(&mut render_world);

    // Upload the 128 stolen outer-disk particles + dormant tail into engine.particle_buffer
    let (positions, velocities, masses) =
        generate_stolen_disk_ring(n, DVec3::new(40.0, 0.0, 0.0), intruder_vel, intruder_mass);
    let mut gpu_particles = Vec::with_capacity(50_000);
    for i in 0..n {
        gpu_particles.push(GpuParticle {
            pos_mass: [positions[i][0], positions[i][1], positions[i][2], masses[i]],
            vel_temp: [velocities[i][0], velocities[i][1], velocities[i][2], 1200.0],
            composition: [0.5, 0.3, 0.1, 0.1],
        });
    }
    for _ in n..50_000 {
        gpu_particles.push(GpuParticle {
            pos_mass: [0.0, -5000.0, 0.0, 0.0],
            vel_temp: [0.0, 0.0, 0.0, 0.0],
            composition: [0.0, 0.0, 0.0, 0.0],
        });
    }
    {
        let mut engine = render_world.resource_mut::<GpuParticleOrbitEngine>();
        queue.write_buffer(
            &engine.particle_buffer,
            0,
            bytemuck::cast_slice(&gpu_particles),
        );
        engine.last_gpu_alive_count = 50_000;
        engine.last_elapsed_years = 0.0;
        engine.last_reload_generation = 1;
    }

    let mut steps = 0usize;
    while main_world_inner.resource::<SimTime>().elapsed_years < target_years && steps < 20_000 {
        physics_schedule.run(&mut main_world_inner);
        {
            let mut mw = render_world.resource_mut::<MainWorld>();
            std::mem::swap(&mut **mw, &mut main_world_inner);
        }
        extract_schedule.run(&mut render_world);
        {
            let mut mw = render_world.resource_mut::<MainWorld>();
            std::mem::swap(&mut **mw, &mut main_world_inner);
        }
        render_schedule.run(&mut render_world);
        steps += 1;
    }
    assert!(
        main_world_inner.resource::<SimTime>().elapsed_years >= target_years,
        "GPU run did not reach {target_years} yr at {warp_multiplier}x"
    );

    read_gpu_retention_results(
        device,
        queue,
        &render_world,
        &mut main_world_inner,
        intruder,
        n,
    )
}

fn read_gpu_retention_results(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    render_world: &World,
    main_world: &mut World,
    intruder: Entity,
    n: usize,
) -> (usize, usize, f64, f64) {
    // Read back the 128 particle slots from VRAM
    let read_size = (n * std::mem::size_of::<GpuParticle>()) as u64;
    let readback_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Pop3 Retention Readback Staging"),
        size: read_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    {
        let engine = render_world.resource::<GpuParticleOrbitEngine>();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Pop3 Retention Readback Encoder"),
        });
        encoder.copy_buffer_to_buffer(&engine.particle_buffer, 0, &readback_buf, 0, read_size);
        queue.submit(Some(encoder.finish()));
    }
    readback_buf
        .slice(..)
        .map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::PollType::wait_indefinitely());

    let mapped = readback_buf.slice(..).get_mapped_range().unwrap();
    let particles: &[GpuParticle] = bytemuck::cast_slice(&mapped);
    let star_pos = main_world.get::<SimPosition>(intruder).unwrap().0;
    let sun_pos = main_world
        .query_filtered::<&SimPosition, With<CentralStar>>()
        .single(main_world)
        .map_or(DVec3::ZERO, |p| p.0);

    let mut retained = 0usize;
    let mut left_behind = 0usize;
    let mut dists = Vec::with_capacity(n);
    for p in particles {
        assert!(
            p.pos_mass[0].is_finite()
                && p.pos_mass[1].is_finite()
                && p.pos_mass[2].is_finite()
                && p.vel_temp[0].is_finite()
                && p.vel_temp[1].is_finite()
                && p.vel_temp[2].is_finite(),
            "GPU particle produced non-finite state: {p:?}"
        );
        if p.pos_mass[3] > 0.0 {
            let pv = DVec3::new(
                f64::from(p.pos_mass[0]),
                f64::from(p.pos_mass[1]),
                f64::from(p.pos_mass[2]),
            );
            let d = (pv - star_pos).length();
            dists.push(d);
            if d < 20.0 {
                retained += 1;
            }
            if (pv - sun_pos).length() < 60.0 {
                left_behind += 1;
            }
        }
    }
    drop(mapped);
    readback_buf.unmap();

    (
        retained,
        left_behind,
        median_sorted(dists),
        (star_pos - sun_pos).length(),
    )
}

include!("pop3_retention_tests/retention.rs");

include!("pop3_retention_tests/gas_disk.rs");

include!("pop3_retention_tests/nucleation.rs");
