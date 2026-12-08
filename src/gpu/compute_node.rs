//! WGPU Compute Pipeline Engine for 100,000+ particle protoplanetary Keplerian mechanics and gas drag.

use bevy::prelude::*;
use bevy::render::Extract;
use bevy::render::renderer::{RenderDevice, RenderQueue};
use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use wgpu::util::DeviceExt;

use crate::gpu::buffers::*;
use crate::simulation::components::*;
use crate::simulation::resources::*;
use crate::utils::constants::*;
use crate::utils::math::FastRngExt;

mod extraction;
mod readback;
pub use extraction::{GpuExtractPrevState, extract_gpu_sim_data};
pub use readback::{GpuReadbackReceiver, receive_gpu_readback};

pub const STAGING_STATE_IDLE: u8 = 0;
pub const STAGING_STATE_MAPPING: u8 = 1;
pub const STAGING_STATE_MAPPED: u8 = 2;

/// Maximum particle capacity supported by VRAM compute and staging buffers (500k Ultra).
pub const MAX_GPU_PARTICLES: u32 = 500_000;
/// Maximum GPU uniform substeps dispatched per frame for standard disks using dynamic offsets.
pub const MAX_GPU_SUBSTEPS: u32 = 64;
/// Maximum GPU uniform substeps when resolving fast-moving companion/intruder stars at extreme time warp.
pub const MAX_COMPANION_GPU_SUBSTEPS: u32 = 2048;
/// Target simulation time (in years) per GPU orbit substep.
pub const GPU_SUBSTEP_TARGET_DT_YR: f32 = 0.015;
/// Target maximum massive-body displacement (in AU) per outer GPU substep.
pub const GPU_SUBSTEP_MAX_DISP_AU: f32 = 0.25;
/// Bitflag enabling central-star gas drag in `GpuOrbitUniforms::enable_gas_drag`.
pub const ORBIT_FLAG_GAS_DRAG: u32 = 1 << 0;
/// Bitflag skipping alive-particle counting on intermediate substeps so `accretion_summary[32]`
/// records the surviving particle count on the final substep only.
pub const ORBIT_FLAG_SKIP_ALIVE_COUNT: u32 = 1 << 1;

/// Holds WGPU compute pipeline resources and VRAM-resident particle buffers.
#[derive(Resource)]
pub struct GpuParticleOrbitEngine {
    pub particle_buffer: wgpu::Buffer,
    pub buffer_uid: u64,
    pub uniform_buffer: wgpu::Buffer,
    pub uniform_stride: u64,
    pub uniform_capacity_substeps: u32,
    pub uniform_staging: Vec<u8>,
    pub accretion_summary_buffer: wgpu::Buffer,
    pub staging_buffers: [wgpu::Buffer; 2],
    pub staging_states: [Arc<AtomicU8>; 2],
    pub staging_epochs: [u64; 2],
    pub restart_epoch: u64,
    pub last_reload_generation: u64,
    pub current_staging_idx: usize,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub bind_group: wgpu::BindGroup,
    pub pipeline: wgpu::ComputePipeline,
    pub num_particles: u32,
    pub last_gpu_alive_count: u32,
    pub base_mass: f32,
    pub is_ready: bool,
    pub last_disk_outer_r: f32,
    pub last_star_mass: f32,
    pub last_elapsed_years: f64,
}

/// Extracted simulation parameters passed from the main world to the render sub-app every frame.
#[derive(Resource, Default, Clone)]
pub struct GpuSimExtractedParams {
    pub is_paused: bool,
    pub step_once: bool,
    pub is_reversed: bool,
    pub enable_gpu_compute: bool,
    pub is_swarm_visible: bool,
    pub particle_render_scale: f32,
    pub dt: f32,
    pub star_pos: [f32; 3],
    pub prev_star_pos: [f32; 3],
    pub star_mass: f32,
    pub gas_scale: f32,
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub enable_gas_drag: u32,
    pub ref_temp_1au: f32,
    pub shockwave_radius: f32,
    pub softening_sq: f32,
    pub num_massive_bodies: u32,
    pub tractor_pos_mass: [f32; 4],
    pub massive_bodies: [MassiveBodyGpu; 32],
    pub prev_massive_bodies: [MassiveBodyGpu; 32],
    pub has_prev_state: bool,
    pub count: u32,
    pub active_particles: u32,
    pub disk_mass: f32,
    pub elapsed_years: f64,
    pub reload_generation: u64,
    pub snow_line_au: f32,
    pub total_ecs_bodies: u32,
    pub quasar_blown_out: bool,
    pub is_pds70: bool,
}

fn deterministic_gpu_reseed_seed(
    reload_generation: u64,
    num_particles: u32,
    star_mass: f32,
    outer_radius: f32,
) -> u64 {
    let mut x = 0x5052_4F54_4F5F_4750u64
        ^ reload_generation.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (u64::from(num_particles) << 32)
        ^ u64::from(star_mass.to_bits())
        ^ (u64::from(outer_radius.to_bits()) << 16);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Deterministically generates GPU disk particles for the given capacity, active count, and scenario parameters.
pub fn build_gpu_disk_particles(
    capacity: u32,
    active_count: u32,
    params: &GpuSimExtractedParams,
) -> (Vec<GpuParticle>, f32, u32) {
    let active = active_count.min(capacity);
    let is_empty_disk = params.disk_mass <= 0.0;
    let disk_mass = if is_empty_disk {
        0.0
    } else if params.star_mass > 10.0 {
        500.0
    } else {
        f64::from(params.disk_mass)
    };

    let mut particles = Vec::with_capacity(capacity as usize);
    let mut base_mass = 0.0f32;
    let mut alive_count = 0u32;

    if !is_empty_disk && active > 0 {
        let inner_r = f64::from(params.inner_radius).max(0.01);
        let outer_r = f64::from(params.outer_radius).max(inner_r + 0.1);
        let snow_line = if params.snow_line_au > 0.0 {
            f64::from(params.snow_line_au)
        } else {
            2.7
        };
        let ref_temp = if params.ref_temp_1au > 0.0 {
            f64::from(params.ref_temp_1au)
        } else {
            280.0
        };
        let safe_star_mass = f64::from(params.star_mass).max(1e-9);
        let disk_params = DiskParameters {
            central_star_mass: safe_star_mass,
            disk_mass,
            inner_radius_au: inner_r,
            outer_radius_au: outer_r,
            snow_line_au: snow_line,
            reference_temp_1au: ref_temp,
            ..default()
        };

        let seed = deterministic_gpu_reseed_seed(
            params.reload_generation,
            active,
            params.star_mass,
            params.outer_radius,
        );
        let mut rng = fastrand::Rng::with_seed(seed);
        let individual_mass = (disk_mass / f64::from(active)) as f32;
        base_mass = individual_mass;

        if params.is_pds70 {
            extraction::push_pds70_gpu_particles(&mut particles, active, individual_mass, &mut rng);
            alive_count = active;
        } else {
            let inner_clear_r = f64::from(params.shockwave_radius.min(2.2));
            for _ in 0..active {
                let (r, comp_struct) =
                    crate::simulation::disk::sample_disk_radius(&mut rng, &disk_params);
                if inner_clear_r > 0.0 && r < inner_clear_r {
                    particles.push(GpuParticle {
                        pos_mass: [0.0, -5000.0, 0.0, 0.0],
                        vel_temp: [0.0, 0.0, 0.0, 0.0],
                        composition: [0.0, 0.0, 0.0, 0.0],
                    });
                    continue;
                }
                alive_count += 1;
                let phi = rng.f64_range(0.0, 2.0 * PI);
                let h_scale = (0.030 * r * (r / 1.0).powf(0.25)).max(1e-4);
                let z_height: f64 = rng.normal_f64(0.0, h_scale);

                let pos = [
                    (r * phi.cos()) as f32,
                    z_height as f32,
                    (r * phi.sin()) as f32,
                    individual_mass,
                ];

                let v_k = (G_ASTRO * safe_star_mass / r.max(1e-6)).sqrt();
                let v_phi = v_k as f32;
                let vel = [
                    (-v_phi * phi.sin() as f32),
                    0.0,
                    (v_phi * phi.cos() as f32),
                    (ref_temp * (r.max(1e-6) / 1.0).powf(-0.5)) as f32,
                ];

                let comp = [
                    comp_struct.silicate_frac as f32,
                    comp_struct.ice_frac as f32,
                    comp_struct.metal_frac as f32,
                    comp_struct.gas_frac as f32,
                ];

                particles.push(GpuParticle {
                    pos_mass: pos,
                    vel_temp: vel,
                    composition: comp,
                });
            }
        }
    }

    for _ in particles.len()..(capacity as usize) {
        particles.push(GpuParticle {
            pos_mass: [0.0, -5000.0, 0.0, 0.0],
            vel_temp: [0.0, 0.0, 0.0, 0.0],
            composition: [0.0, 0.0, 0.0, 0.0],
        });
    }

    (particles, base_mass, alive_count)
}

fn create_gpu_orbit_pipeline(
    device: &wgpu::Device,
) -> (wgpu::BindGroupLayout, wgpu::ComputePipeline) {
    let orbit_shader_src = include_str!("../../assets/shaders/particle_orbit.wgsl");
    let orbit_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Particle Orbit Compute Module"),
        source: wgpu::ShaderSource::Wgsl(orbit_shader_src.into()),
    });

    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Protostellar Orbit Compute Bind Group Layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: std::num::NonZeroU64::new(
                        std::mem::size_of::<GpuOrbitUniforms>() as u64,
                    ),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });

    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Protostellar Orbit Pipeline Layout"),
        bind_group_layouts: &[Some(&bind_group_layout)],
        immediate_size: 0,
    });

    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("Particle Orbit Pipeline"),
        layout: Some(&pipeline_layout),
        module: &orbit_module,
        entry_point: Some("main"),
        compilation_options: default(),
        cache: None,
    });

    (bind_group_layout, pipeline)
}

/// Initializes the 100k-500k particle VRAM storage buffers and compiles WGSL compute pipelines in RenderApp.
pub fn setup_gpu_simulation(
    commands: &mut Commands,
    render_dev: &RenderDevice,
    params: &GpuSimExtractedParams,
) {
    let device = render_dev.wgpu_device();
    let n_particles = params.count.clamp(50_000, MAX_GPU_PARTICLES);

    let (initial_particles, base_mass, alive_count) =
        build_gpu_disk_particles(MAX_GPU_PARTICLES, n_particles, params);

    let particle_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Protostellar Particle Storage Buffer"),
        contents: bytemuck::cast_slice(&initial_particles),
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_SRC
            | wgpu::BufferUsages::COPY_DST,
    });

    let uniform_size = std::mem::size_of::<GpuOrbitUniforms>() as u64;
    let align = u64::from(device.limits().min_uniform_buffer_offset_alignment.max(16));
    let uniform_stride = uniform_size.div_ceil(align) * align;
    let total_uniform_bytes = (uniform_stride * u64::from(MAX_GPU_SUBSTEPS)) as usize;
    let mut uniform_staging = vec![0u8; total_uniform_bytes];

    let initial_uniforms = GpuOrbitUniforms {
        star_pos: params.star_pos,
        star_mass: params.star_mass,
        dt: params.dt.max(0.0),
        gas_scale: params.gas_scale,
        inner_radius: params.inner_radius,
        outer_radius: params.outer_radius,
        g_const: G_ASTRO as f32,
        enable_gas_drag: params.enable_gas_drag & ORBIT_FLAG_GAS_DRAG,
        num_particles: n_particles,
        ref_temp_1au: params.ref_temp_1au,
        shockwave_radius: params.shockwave_radius,
        softening_sq: params.softening_sq,
        num_massive_bodies: params.num_massive_bodies,
        snow_line_au: params.snow_line_au,
        tractor_pos_mass: params.tractor_pos_mass,
        massive_bodies: params.massive_bodies,
    };
    if let Some(staging) = uniform_staging.get_mut(..uniform_size as usize) {
        staging.copy_from_slice(bytemuck::bytes_of(&initial_uniforms));
    }

    let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Protostellar Orbit Uniform Buffer"),
        contents: &uniform_staging,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    let summary_bytes = (GPU_ACCRETION_SUMMARY_SLOTS * std::mem::size_of::<u32>()) as u64;
    let accretion_summary_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Protostellar Accretion Summary Buffer"),
        contents: bytemuck::cast_slice(&[0u32; GPU_ACCRETION_SUMMARY_SLOTS]),
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_SRC
            | wgpu::BufferUsages::COPY_DST,
    });

    let (bind_group_layout, pipeline) = create_gpu_orbit_pipeline(device);

    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Protostellar Orbit Compute Bind Group"),
        layout: &bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: particle_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &uniform_buffer,
                    offset: 0,
                    size: std::num::NonZeroU64::new(uniform_size),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: accretion_summary_buffer.as_entire_binding(),
            },
        ],
    });

    // Compact 132-byte staging buffers replace the legacy 24 MB/frame full-particle readback
    let staging_buffer_0 = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Protostellar Compact Accretion Staging Buffer 0"),
        size: summary_bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let staging_buffer_1 = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Protostellar Compact Accretion Staging Buffer 1"),
        size: summary_bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let staging_states = [
        Arc::new(AtomicU8::new(STAGING_STATE_IDLE)),
        Arc::new(AtomicU8::new(STAGING_STATE_IDLE)),
    ];

    commands.insert_resource(GpuParticleOrbitEngine {
        particle_buffer,
        buffer_uid: crate::gpu::particle_pipeline::next_gpu_buffer_uid(),
        uniform_buffer,
        uniform_stride,
        uniform_capacity_substeps: MAX_GPU_SUBSTEPS,
        uniform_staging,
        accretion_summary_buffer,
        staging_buffers: [staging_buffer_0, staging_buffer_1],
        staging_states,
        staging_epochs: [0, 0],
        restart_epoch: 0,
        last_reload_generation: params.reload_generation,
        current_staging_idx: 0,
        bind_group_layout,
        bind_group,
        pipeline,
        num_particles: n_particles,
        last_gpu_alive_count: alive_count,
        base_mass,
        is_ready: true,
        last_disk_outer_r: params.outer_radius,
        last_star_mass: params.star_mass,
        last_elapsed_years: params.elapsed_years,
    });
}

/// Returns `true` only when the GPU particle buffer should be reseeded (scenario restart/rewind or
/// explicit particle tier count change), never on continuous `star_mass` or `outer_radius` drift.
pub fn should_reseed_gpu_scenario(
    engine: &GpuParticleOrbitEngine,
    params: &GpuSimExtractedParams,
) -> bool {
    let clamped_count = params.count.clamp(50_000, MAX_GPU_PARTICLES);
    let count_changed = params.count > 0 && clamped_count != engine.num_particles;
    let rewound_time = !params.is_reversed && params.elapsed_years < engine.last_elapsed_years;
    let scenario_restarted =
        params.reload_generation != engine.last_reload_generation || rewound_time;
    scenario_restarted || count_changed
}

fn check_and_reseed_scenario(
    engine: &mut GpuParticleOrbitEngine,
    params: &GpuSimExtractedParams,
    queue: &RenderQueue,
) {
    let clamped_count = params.count.clamp(50_000, MAX_GPU_PARTICLES);
    let count_changed = params.count > 0 && clamped_count != engine.num_particles;
    let reseed = should_reseed_gpu_scenario(engine, params);
    engine.last_reload_generation = params.reload_generation;
    engine.last_elapsed_years = params.elapsed_years;
    if !reseed {
        engine.last_disk_outer_r = params.outer_radius;
        engine.last_star_mass = params.star_mass;
        return;
    }

    if count_changed {
        engine.num_particles = clamped_count;
    }
    engine.restart_epoch = engine.restart_epoch.wrapping_add(1);
    for (state, staging_buf) in std::iter::zip(&engine.staging_states, &engine.staging_buffers) {
        if state.load(Ordering::Acquire) == STAGING_STATE_MAPPED {
            staging_buf.unmap();
            state.store(STAGING_STATE_IDLE, Ordering::Release);
        }
    }

    let (reseed_particles, base_mass, alive_count) =
        build_gpu_disk_particles(MAX_GPU_PARTICLES, engine.num_particles, params);
    queue.write_buffer(
        &engine.particle_buffer,
        0,
        bytemuck::cast_slice(&reseed_particles),
    );
    engine.base_mass = base_mass;
    engine.last_gpu_alive_count = alive_count;
    engine.last_disk_outer_r = params.outer_radius;
    engine.last_star_mass = params.star_mass;
}

/// Sends a compact 144-byte [`GpuCompactReadback`] packet over the recycled channel.
pub(crate) fn send_compact_readback(
    sender: &crate::gpu::GpuReadbackSender,
    packet: &GpuCompactReadback,
) {
    let bytes = bytemuck::bytes_of(packet);
    let mut buf = sender.recycle_rx.try_recv().unwrap_or_default();
    if buf.capacity() < bytes.len() {
        buf.reserve_exact(bytes.len().saturating_sub(buf.capacity()));
    }
    buf.clear();
    buf.extend_from_slice(bytes);
    let _ = sender.tx.try_send(buf);
}

fn drain_mapped_staging_buffers(
    engine: &mut GpuParticleOrbitEngine,
    sender: Option<&Res<crate::gpu::GpuReadbackSender>>,
) {
    let expected_bytes = GPU_ACCRETION_SUMMARY_SLOTS * std::mem::size_of::<u32>();
    for i in 0..2 {
        if let (Some(state), Some(staging_buf)) =
            (engine.staging_states.get(i), engine.staging_buffers.get(i))
            && state.load(Ordering::Acquire) == STAGING_STATE_MAPPED
        {
            let is_fresh = engine.staging_epochs.get(i).copied() == Some(engine.restart_epoch);
            if is_fresh
                && let Ok(mapped) = staging_buf.slice(..).get_mapped_range()
                && let Some(slice) = mapped.get(..expected_bytes)
            {
                let counts: &[u32] = bytemuck::cast_slice(slice);
                let active_particles = counts.get(32).copied().unwrap_or(0);
                engine.last_gpu_alive_count = active_particles;
                if let Some(sender) = sender {
                    let mut packet = GpuCompactReadback {
                        magic: GPU_COMPACT_READBACK_MAGIC,
                        active_particles,
                        is_galaxy: 0,
                        generation_lo: engine.last_reload_generation as u32,
                        accreted_per_body: [0; 32],
                    };
                    if let Some(body_counts) = counts.get(..32) {
                        packet.accreted_per_body.copy_from_slice(body_counts);
                    }
                    send_compact_readback(sender, &packet);
                }
            }
            staging_buf.unmap();
            state.store(STAGING_STATE_IDLE, Ordering::Release);
        }
    }
}

fn dispatch_compute_and_stage(
    device: &wgpu::Device,
    queue: &RenderQueue,
    engine: &mut GpuParticleOrbitEngine,
    n_substeps: u32,
) {
    // Reset the 132-byte atomic accretion + active-count summary buffer before dispatching
    queue.write_buffer(
        &engine.accretion_summary_buffer,
        0,
        bytemuck::cast_slice(&[0u32; GPU_ACCRETION_SUMMARY_SLOTS]),
    );

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Protostellar GPU Orbit Compute Encoder"),
    });

    let workgroups = engine.num_particles.div_ceil(64);
    {
        let mut compute_pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Protostellar Particle Orbit Pass"),
            timestamp_writes: None,
        });
        compute_pass.set_pipeline(&engine.pipeline);
        for s in 0..n_substeps {
            let dyn_offset = (u64::from(s) * engine.uniform_stride) as u32;
            compute_pass.set_bind_group(0, &engine.bind_group, &[dyn_offset]);
            compute_pass.dispatch_workgroups(workgroups, 1, 1);
        }
    }

    let write_idx = engine.current_staging_idx;
    let mut copy_initiated = false;

    if let (Some(write_state), Some(write_buf)) = (
        engine.staging_states.get(write_idx),
        engine.staging_buffers.get(write_idx),
    ) {
        if write_state
            .compare_exchange(
                STAGING_STATE_IDLE,
                STAGING_STATE_MAPPING,
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .is_ok()
        {
            let summary_bytes = (GPU_ACCRETION_SUMMARY_SLOTS * std::mem::size_of::<u32>()) as u64;
            encoder.copy_buffer_to_buffer(
                &engine.accretion_summary_buffer,
                0,
                write_buf,
                0,
                summary_bytes,
            );
            if let Some(epoch_slot) = engine.staging_epochs.get_mut(write_idx) {
                *epoch_slot = engine.restart_epoch;
            }
            copy_initiated = true;
        }

        queue.submit(Some(encoder.finish()));

        if copy_initiated {
            let state_flag = write_state.clone();
            write_buf
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |result| {
                    if result.is_ok() {
                        state_flag.store(STAGING_STATE_MAPPED, Ordering::Release);
                    } else {
                        state_flag.store(STAGING_STATE_IDLE, Ordering::Release);
                    }
                });

            engine.current_staging_idx = write_idx ^ 1;
        }
    } else {
        queue.submit(Some(encoder.finish()));
    }
}

/// Dispatches GPU compute passes inside the RenderApp every frame with compact 132-byte readback.
pub fn step_gpu_simulation_render_world(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
    sender: Option<Res<crate::gpu::GpuReadbackSender>>,
    gpu_engine: Option<ResMut<GpuParticleOrbitEngine>>,
    params: Option<Res<GpuSimExtractedParams>>,
    galaxy_params: Option<Res<crate::gpu::nbody_galaxy::GpuGalaxyExtractedParams>>,
) {
    let Some(params) = params else {
        return;
    };
    if !params.enable_gpu_compute || galaxy_params.is_some() {
        return;
    }

    let Some(mut engine) = gpu_engine else {
        setup_gpu_simulation(&mut commands, &render_device, &params);
        return;
    };
    if !engine.is_ready {
        return;
    }

    let queue = &render_queue;
    let device = render_device.wgpu_device();
    let prev_epoch = engine.restart_epoch;
    check_and_reseed_scenario(&mut engine, &params, queue);
    let reseeded = engine.restart_epoch != prev_epoch;
    drain_mapped_staging_buffers(&mut engine, sender.as_ref());
    send_reseed_readback_if_needed(reseeded, &engine, &params, sender.as_ref());

    if should_skip_gpu_step(&params, &engine, reseeded) {
        let _ = render_device.poll(wgpu::PollType::Poll);
        return;
    }

    let n_substeps = gpu_substep_count(&params);
    ensure_uniform_capacity(device, &mut engine, n_substeps);
    write_substep_uniforms(&mut engine, &params, n_substeps, queue);
    dispatch_compute_and_stage(device, queue, &mut engine, n_substeps);
    let _ = render_device.poll(wgpu::PollType::Poll);
}

fn send_reseed_readback_if_needed(
    reseeded: bool,
    engine: &GpuParticleOrbitEngine,
    params: &GpuSimExtractedParams,
    sender: Option<&Res<crate::gpu::GpuReadbackSender>>,
) {
    let Some(sender) = sender.filter(|_| reseeded) else {
        return;
    };
    let active_particles = if params.disk_mass <= 0.0 {
        0
    } else {
        engine.num_particles
    };
    send_compact_readback(
        sender,
        &GpuCompactReadback {
            magic: GPU_COMPACT_READBACK_MAGIC,
            active_particles,
            is_galaxy: 0,
            generation_lo: engine.last_reload_generation as u32,
            accreted_per_body: [0; 32],
        },
    );
}

fn should_skip_gpu_step(
    params: &GpuSimExtractedParams,
    engine: &GpuParticleOrbitEngine,
    reseeded: bool,
) -> bool {
    (params.is_paused && !params.step_once)
        || params.disk_mass <= 0.0
        || !params.dt.is_finite()
        || params.dt <= 0.0
        || (engine.last_gpu_alive_count == 0 && !reseeded)
}

fn gpu_substep_count(params: &GpuSimExtractedParams) -> u32 {
    let prev_star = Vec3::from_array(params.prev_star_pos);
    let curr_star = Vec3::from_array(params.star_pos);
    let safe_star_mass = params.star_mass.max(0.01);
    let mut max_companion_disp = 0.0f32;
    let mut max_giant_substeps = 1u32;

    if params.has_prev_state {
        if prev_star.is_finite() && curr_star.is_finite() {
            max_companion_disp = curr_star.distance(prev_star);
        }
        let n_bodies = (params.num_massive_bodies as usize).min(32);
        for j in 0..n_bodies {
            let (Some(curr), Some(prev)) = (
                params.massive_bodies.get(j),
                params.prev_massive_bodies.get(j),
            ) else {
                break;
            };
            let m_body = curr.pos_mass[3];
            if m_body <= 0.0 || prev.pos_mass[3] <= 0.0 {
                continue;
            }
            let p0 = Vec3::new(prev.pos_mass[0], prev.pos_mass[1], prev.pos_mass[2]);
            let p1 = Vec3::new(curr.pos_mass[0], curr.pos_mass[1], curr.pos_mass[2]);
            if !p0.is_finite() || !p1.is_finite() {
                continue;
            }
            let disp = p1.distance(p0);
            if m_body >= 0.08 {
                max_companion_disp = max_companion_disp.max(disp);
            } else if m_body >= 0.000_014_0 {
                let p_r = (p1 - curr_star).length().max(0.1);
                let hill_r = p_r * (m_body / (3.0 * safe_star_mass)).cbrt();
                let target_step = (hill_r * 0.45).max(0.15);
                if disp > target_step {
                    let needed = ((disp / target_step).ceil() as u32).min(256);
                    max_giant_substeps = max_giant_substeps.max(needed);
                }
            }
        }
    }

    let base_substeps =
        ((params.dt / GPU_SUBSTEP_TARGET_DT_YR).ceil() as u32).clamp(1, MAX_GPU_SUBSTEPS);
    let disp_substeps = if max_companion_disp > GPU_SUBSTEP_MAX_DISP_AU {
        (max_companion_disp / GPU_SUBSTEP_MAX_DISP_AU).ceil() as u32
    } else {
        1
    };
    base_substeps
        .max(disp_substeps)
        .max(max_giant_substeps)
        .min(MAX_COMPANION_GPU_SUBSTEPS)
}

fn ensure_uniform_capacity(
    device: &wgpu::Device,
    engine: &mut GpuParticleOrbitEngine,
    n_substeps: u32,
) {
    if n_substeps <= engine.uniform_capacity_substeps {
        return;
    }

    let uniform_size = std::mem::size_of::<GpuOrbitUniforms>();
    let new_cap = n_substeps
        .next_power_of_two()
        .min(MAX_COMPANION_GPU_SUBSTEPS);
    let stride = engine.uniform_stride as usize;
    let new_total_bytes = (new_cap as usize) * stride;
    engine.uniform_staging.resize(new_total_bytes, 0);
    engine.uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Protostellar Orbit Uniform Buffer (Expanded)"),
        size: new_total_bytes as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    engine.bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Protostellar Orbit Compute Bind Group"),
        layout: &engine.bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: engine.particle_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &engine.uniform_buffer,
                    offset: 0,
                    size: std::num::NonZeroU64::new(uniform_size as u64),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: engine.accretion_summary_buffer.as_entire_binding(),
            },
        ],
    });
    engine.uniform_capacity_substeps = new_cap;
}

fn interpolated_massive_bodies(
    params: &GpuSimExtractedParams,
    star_pos: [f32; 3],
    t: f32,
) -> [MassiveBodyGpu; 32] {
    let mut bodies = params.massive_bodies;
    if params.has_prev_state {
        let prev_star = Vec3::from_array(params.prev_star_pos);
        let curr_star = Vec3::from_array(params.star_pos);
        let interp_star = Vec3::from_array(star_pos);
        let n_bodies = (params.num_massive_bodies as usize).min(32);
        for j in 0..n_bodies {
            let (Some(curr), Some(prev)) = (
                params.massive_bodies.get(j),
                params.prev_massive_bodies.get(j),
            ) else {
                break;
            };
            if prev.pos_mass[3] > 0.0 {
                let p0 = Vec3::new(prev.pos_mass[0], prev.pos_mass[1], prev.pos_mass[2]);
                let p1 = Vec3::new(curr.pos_mass[0], curr.pos_mass[1], curr.pos_mass[2]);
                if p0.is_finite() && p1.is_finite() {
                    let rel0 = p0 - prev_star;
                    let rel1 = p1 - curr_star;
                    let r0 = (rel0.x * rel0.x + rel0.z * rel0.z).sqrt();
                    let r1 = (rel1.x * rel1.x + rel1.z * rel1.z).sqrt();
                    // Use polar arc interpolation for orbiting planets so high time warp
                    // never cuts a straight chord away from a giant planet's circumplanetary disk.
                    let pm = if curr.pos_mass[3] < 0.08 && r0 > 0.05 && r1 > 0.05 {
                        let phi0 = rel0.z.atan2(rel0.x);
                        let phi1 = rel1.z.atan2(rel1.x);
                        let mut dphi = phi1 - phi0;
                        let tau = std::f32::consts::TAU;
                        let pi = std::f32::consts::PI;
                        if dphi > pi {
                            dphi -= tau;
                        } else if dphi < -pi {
                            dphi += tau;
                        }
                        let r_m = r0 + (r1 - r0) * t;
                        let y_m = rel0.y + (rel1.y - rel0.y) * t;
                        let phi_m = phi0 + dphi * t;
                        interp_star + Vec3::new(r_m * phi_m.cos(), y_m, r_m * phi_m.sin())
                    } else {
                        p0.lerp(p1, t)
                    };
                    if let Some(interp) = bodies.get_mut(j) {
                        interp.pos_mass = [pm.x, pm.y, pm.z, curr.pos_mass[3]];
                    }
                }
            }
        }
    }
    bodies
}

fn substep_uniforms(
    params: &GpuSimExtractedParams,
    num_particles: u32,
    n_substeps: u32,
    step: u32,
) -> GpuOrbitUniforms {
    let prev_star = Vec3::from_array(params.prev_star_pos);
    let curr_star = Vec3::from_array(params.star_pos);
    let t = (step as f32 + 0.5) / n_substeps as f32;
    let star_pos = if params.has_prev_state && prev_star.is_finite() && curr_star.is_finite() {
        prev_star.lerp(curr_star, t).to_array()
    } else {
        params.star_pos
    };
    let base_flags = params.enable_gas_drag & ORBIT_FLAG_GAS_DRAG;
    let step_flags = if step + 1 < n_substeps {
        base_flags | ORBIT_FLAG_SKIP_ALIVE_COUNT
    } else {
        base_flags
    };

    GpuOrbitUniforms {
        star_pos,
        star_mass: params.star_mass,
        dt: params.dt / n_substeps as f32,
        gas_scale: params.gas_scale,
        inner_radius: params.inner_radius,
        outer_radius: params.outer_radius,
        g_const: G_ASTRO as f32,
        enable_gas_drag: step_flags,
        num_particles,
        ref_temp_1au: params.ref_temp_1au,
        shockwave_radius: params.shockwave_radius,
        softening_sq: params.softening_sq,
        num_massive_bodies: params.num_massive_bodies,
        snow_line_au: params.snow_line_au,
        tractor_pos_mass: params.tractor_pos_mass,
        massive_bodies: interpolated_massive_bodies(params, star_pos, t),
    }
}

fn write_substep_uniforms(
    engine: &mut GpuParticleOrbitEngine,
    params: &GpuSimExtractedParams,
    n_substeps: u32,
    queue: &RenderQueue,
) {
    let stride = engine.uniform_stride as usize;
    let uniform_size = std::mem::size_of::<GpuOrbitUniforms>();
    let required_bytes = (n_substeps as usize) * stride;
    if engine.uniform_staging.len() < required_bytes {
        engine.uniform_staging.resize(required_bytes, 0);
    }

    for step in 0..n_substeps {
        let uniforms = substep_uniforms(params, engine.num_particles, n_substeps, step);
        let offset = (step as usize) * stride;
        if let Some(staging) = engine
            .uniform_staging
            .get_mut(offset..offset.saturating_add(uniform_size))
        {
            staging.copy_from_slice(bytemuck::bytes_of(&uniforms));
        }
    }

    if let Some(staging) = engine.uniform_staging.get(..required_bytes) {
        queue.write_buffer(&engine.uniform_buffer, 0, staging);
    }
}
