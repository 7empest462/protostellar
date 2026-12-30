//! GPU-resident 500k Comoving Cosmic Web compute engine for `ScenarioPreset::BigBangCosmology`.
//!
//! Zero-readback GPU vertex-pulling pipeline mirroring `nbody_galaxy.rs`: updates 75% Cold Dark
//! Matter + 25% Primordial Baryon tracers directly on the GPU and feeds `ParticleRenderPlugin`.

use bevy::prelude::*;
use bevy::render::Extract;
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::gpu::GpuReadbackSender;
use crate::gpu::buffers::{GPU_COMPACT_READBACK_MAGIC, GpuCompactReadback, GpuParticle};
use crate::gpu::compute_node::{MAX_GPU_PARTICLES, send_compact_readback};
use crate::simulation::components::*;
use crate::simulation::cosmology::{
    COSMOLOGY_MODE_COUNT, CosmologicalSeedTelemetry, CosmologyConfig, CosmologyEpoch,
    CosmologyState, SmhbSeedChannel,
};
use crate::simulation::resources::*;
use crate::simulation::scenarios::{ActiveScenarioState, ScenarioPreset, ScenarioReloadGeneration};

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct CosmologyGpuUniforms {
    pub num_particles: u32,
    pub num_modes: u32,
    pub num_nodes: u32,
    pub epoch_index: u32,
    pub cosmo_params: [f32; 4],
    pub time_params: [f32; 4],
    pub expansion_params: [f32; 4],
    pub origin_unit: [f32; 4],
    pub mode_k_amp: [[f32; 4]; COSMOLOGY_MODE_COUNT],
    pub mode_phase: [[f32; 4]; COSMOLOGY_MODE_COUNT],
    pub nodes_pos_kind: [[f32; 4]; 32],
    pub nodes_mass_rad: [[f32; 4]; 32],
}

/// GPU-resident compute engine for the Big Bang & Cosmic Web particle swarm.
#[derive(Resource)]
pub struct GpuCosmologyEngine {
    pub particle_buffer: wgpu::Buffer,
    pub buffer_uid: u64,
    pub uniform_buffer: wgpu::Buffer,
    pub bind_group: wgpu::BindGroup,
    pub pipeline: wgpu::ComputePipeline,
    pub num_particles: u32,
    pub is_ready: bool,
    pub last_reload_generation: u64,
    pub last_uniforms: CosmologyGpuUniforms,
}

/// Extracted cosmology parameters synced from Main World to Render World every frame.
#[derive(Resource, Default, Clone)]
pub struct GpuCosmologyExtractedParams {
    pub count: u32,
    pub enable_gpu_compute: bool,
    pub is_swarm_visible: bool,
    pub particle_render_scale: f32,
    pub universe_visual_radius: f32,
    pub reload_generation: u64,
    pub uniforms: Option<CosmologyGpuUniforms>,
}

fn epoch_to_u32(epoch: CosmologyEpoch) -> u32 {
    match epoch {
        CosmologyEpoch::Inflation => 0,
        CosmologyEpoch::QuarkGluonAndBbn => 1,
        CosmologyEpoch::PhotonBaryonBao => 2,
        CosmologyEpoch::RecombinationCmb => 3,
        CosmologyEpoch::DarkAges => 4,
        CosmologyEpoch::CosmicDawnPopIII => 5,
        CosmologyEpoch::LittleRedDotEra => 6,
        CosmologyEpoch::BigCrunch => 7,
    }
}

fn channel_to_kind(channel: SmhbSeedChannel) -> f32 {
    match channel {
        SmhbSeedChannel::PrimordialBlackHole => 0.0,
        SmhbSeedChannel::PopIIILightSeed => 1.0,
        SmhbSeedChannel::ClusterRunawayMedium => 2.0,
        SmhbSeedChannel::LymanWernerDirectCollapse => 3.0,
    }
}

fn build_first_galaxies_uniforms(
    count: u32,
    origin_au: bevy::math::DVec3,
    sim_time: &SimTime,
    galaxy_nuclei_query: &Query<(&SimPosition, &Mass, &Radius, &CelestialBody)>,
) -> (CosmologyGpuUniforms, f32) {
    let mut nuclei: Vec<(f64, bevy::math::DVec3, f64, BodyType)> = galaxy_nuclei_query
        .iter()
        .filter(|(_, m, _, b)| {
            m.0 >= 1.0e5 && matches!(b.body_type, BodyType::QuasiStar | BodyType::BlackHole)
        })
        .map(|(p, m, r, b)| (m.0, p.0, r.0, b.body_type))
        .collect();
    nuclei.sort_by(|a, b| b.0.total_cmp(&a.0));

    let mut nodes_pos_kind = [[0.0_f32; 4]; 32];
    let mut nodes_mass_rad = [[0.0_f32; 4]; 32];
    let mut num_nodes = 0u32;
    for (mass_s, pos, rad, btype) in nuclei.into_iter().take(8) {
        if let (Some(pk_slot), Some(mr_slot)) = (
            nodes_pos_kind.get_mut(num_nodes as usize),
            nodes_mass_rad.get_mut(num_nodes as usize),
        ) {
            let rel = pos - origin_au;
            *pk_slot = [
                rel.x as f32,
                rel.y as f32,
                rel.z as f32,
                if btype == BodyType::QuasiStar {
                    3.0
                } else {
                    2.0
                },
            ];
            *mr_slot = [mass_s as f32, rad as f32, 0.0, 0.0];
            num_nodes += 1;
        }
    }

    let univ_r_f64 = 6_500.0_f64;
    let origin_unit_d = origin_au / univ_r_f64;
    let uniforms = CosmologyGpuUniforms {
        num_particles: count,
        num_modes: 0,
        num_nodes,
        epoch_index: 8, // Dedicated First Galaxies (z = 6 -> 1) GPU merger mode
        cosmo_params: [1.6, 0.0, 15.0, 1.0],
        time_params: [
            16.5,
            144.4,
            (6.0 - (sim_time.elapsed_years * 0.02)).clamp(1.0, 6.0) as f32,
            sim_time.visual_time_secs,
        ],
        expansion_params: [univ_r_f64 as f32, 0.0, 1.0, 0.0],
        origin_unit: [
            origin_unit_d.x as f32,
            origin_unit_d.y as f32,
            origin_unit_d.z as f32,
            1.0,
        ],
        mode_k_amp: [[0.0; 4]; COSMOLOGY_MODE_COUNT],
        mode_phase: [[0.0; 4]; COSMOLOGY_MODE_COUNT],
        nodes_pos_kind,
        nodes_mass_rad,
    };
    (uniforms, univ_r_f64 as f32)
}

fn pack_cosmology_modes(
    cosmo: &CosmologyState,
) -> (
    [[f32; 4]; COSMOLOGY_MODE_COUNT],
    [[f32; 4]; COSMOLOGY_MODE_COUNT],
    usize,
) {
    let mut mode_k_amp = [[0.0_f32; 4]; COSMOLOGY_MODE_COUNT];
    let mut mode_phase = [[0.0_f32; 4]; COSMOLOGY_MODE_COUNT];
    let num_modes = cosmo.modes.len().min(COSMOLOGY_MODE_COUNT);
    for (i, m) in cosmo.modes.iter().take(num_modes).enumerate() {
        if let (Some(ka_slot), Some(ph_slot)) = (mode_k_amp.get_mut(i), mode_phase.get_mut(i)) {
            *ka_slot = [
                m.wavevector[0],
                m.wavevector[1],
                m.wavevector[2],
                m.amplitude,
            ];
            *ph_slot = [m.phase, 0.0, 0.0, 0.0];
        }
    }
    (mode_k_amp, mode_phase, num_modes)
}

fn pack_cosmology_seed_nodes(
    origin_au: bevy::math::DVec3,
    seed_nodes_query: &Extract<Query<(&SimPosition, &Mass, &Radius, &CosmologicalSeedTelemetry)>>,
) -> ([[f32; 4]; 32], [[f32; 4]; 32], u32) {
    let mut nodes_pos_kind = [[0.0_f32; 4]; 32];
    let mut nodes_mass_rad = [[0.0_f32; 4]; 32];
    let mut num_nodes = 0u32;
    for (pos, mass, rad, tele) in seed_nodes_query.iter().take(32) {
        if let (Some(pk_slot), Some(mr_slot)) = (
            nodes_pos_kind.get_mut(num_nodes as usize),
            nodes_mass_rad.get_mut(num_nodes as usize),
        ) {
            let rel = pos.0 - origin_au;
            *pk_slot = [
                rel.x as f32,
                rel.y as f32,
                rel.z as f32,
                channel_to_kind(tele.seed_channel),
            ];
            *mr_slot = [
                mass.0 as f32,
                rad.0 as f32,
                tele.host_halo_mass_solar as f32,
                0.0,
            ];
            num_nodes += 1;
        }
    }
    (nodes_pos_kind, nodes_mass_rad, num_nodes)
}

/// Extracts active `CosmologyState` modes and collapsed halo/LRD nodes (or live `FirstGalaxies`
/// merging protogalactic nuclei) into the Render World for `cosmology_web.wgsl`.
#[allow(
    clippy::too_many_arguments,
    reason = "Extracts cosmology state, mode table, and active collapsed halo/LRD or FirstGalaxies nuclei for GPU compute"
)]
pub fn extract_cosmology_sim_data(
    mut commands: Commands,
    config: Extract<Res<SimulationConfig>>,
    sim_time: Extract<Res<SimTime>>,
    scenario_state: Extract<Option<Res<ActiveScenarioState>>>,
    reload_gen: Extract<Option<Res<ScenarioReloadGeneration>>>,
    cosmo_config: Extract<Option<Res<CosmologyConfig>>>,
    cosmo_state: Extract<Option<Res<CosmologyState>>>,
    opt_origin: Extract<Option<Res<crate::rendering::origin::RenderOrigin>>>,
    swarm_vis_query: Extract<
        Query<&Visibility, With<crate::rendering::particle_swarm::ParticleSwarmMesh>>,
    >,
    seed_nodes_query: Extract<Query<(&SimPosition, &Mass, &Radius, &CosmologicalSeedTelemetry)>>,
    galaxy_nuclei_query: Extract<Query<(&SimPosition, &Mass, &Radius, &CelestialBody)>>,
) {
    let preset = scenario_state.as_deref().map(|s| s.current_preset);
    let is_cosmology = preset == Some(ScenarioPreset::BigBangCosmology);
    let is_first_galaxies = preset == Some(ScenarioPreset::FirstGalaxies);
    if !is_cosmology && !is_first_galaxies {
        commands.remove_resource::<GpuCosmologyExtractedParams>();
        commands.remove_resource::<GpuCosmologyEngine>();
        return;
    }

    let count = (config.target_particle_count as u32).clamp(16_384, MAX_GPU_PARTICLES.min(120_000));
    let is_swarm_visible = swarm_vis_query
        .iter()
        .next()
        .is_none_or(|v| *v != Visibility::Hidden);
    let origin_au = opt_origin.as_deref().copied().unwrap_or_default().0;

    if is_first_galaxies {
        let (uniforms, universe_visual_radius) =
            build_first_galaxies_uniforms(count, origin_au, &sim_time, &galaxy_nuclei_query);
        commands.insert_resource(GpuCosmologyExtractedParams {
            count,
            enable_gpu_compute: config.enable_gpu_compute,
            is_swarm_visible,
            particle_render_scale: config.particle_render_scale,
            universe_visual_radius,
            reload_generation: reload_gen.as_deref().map_or(0, |g| g.0),
            uniforms: Some(uniforms),
        });
        return;
    }

    let Some(cosmo) = cosmo_state.as_deref() else {
        return;
    };

    let (mode_k_amp, mode_phase, num_modes) = pack_cosmology_modes(cosmo);
    let univ_r_f64 = cosmo.universe_visual_radius.max(0.5);
    let origin_unit_d = origin_au / univ_r_f64;
    let (nodes_pos_kind, nodes_mass_rad, num_nodes) =
        pack_cosmology_seed_nodes(origin_au, &seed_nodes_query);

    let highlight_web = cosmo_config
        .as_deref()
        .is_some_and(|c| c.highlight_cosmic_web);
    let show_cmb_map = cosmo_config
        .as_deref()
        .is_some_and(|c| c.show_cmb_anisotropy_map);
    let ell_scale = cosmo_config.as_deref().map_or(1.0_f32, |cfg| {
        (crate::simulation::cosmology::compute_cmb_acoustic_summary(cfg).ell_acoustic / 301.5)
            .clamp(0.45, 2.40) as f32
    });
    let uniforms = CosmologyGpuUniforms {
        num_particles: count,
        num_modes: num_modes as u32,
        num_nodes,
        epoch_index: epoch_to_u32(cosmo.epoch),
        cosmo_params: [
            cosmo.growth_factor_d as f32,
            cosmo.ionization_xe as f32,
            cosmo.cmb_temp_k.min(1.0e8) as f32,
            cosmo.reionized_fraction as f32,
        ],
        time_params: [
            cosmo.log10_cosmic_seconds as f32,
            cosmo.sound_horizon_cmpc as f32,
            cosmo.redshift.min(1.0e9) as f32,
            sim_time.visual_time_secs,
        ],
        expansion_params: [
            univ_r_f64 as f32,
            cosmo.explosion_intensity as f32,
            if highlight_web { 1.0 } else { 0.0 },
            if show_cmb_map { 1.0 } else { 0.0 },
        ],
        origin_unit: [
            origin_unit_d.x as f32,
            origin_unit_d.y as f32,
            origin_unit_d.z as f32,
            ell_scale,
        ],
        mode_k_amp,
        mode_phase,
        nodes_pos_kind,
        nodes_mass_rad,
    };

    commands.insert_resource(GpuCosmologyExtractedParams {
        count,
        enable_gpu_compute: config.enable_gpu_compute,
        is_swarm_visible,
        particle_render_scale: config.particle_render_scale,
        universe_visual_radius: cosmo.universe_visual_radius as f32,
        reload_generation: reload_gen.as_deref().map_or(0, |g| g.0),
        uniforms: Some(uniforms),
    });
}

fn create_cosmology_engine(
    device: &wgpu::Device,
    count: u32,
    uniforms: &CosmologyGpuUniforms,
    reload_generation: u64,
) -> GpuCosmologyEngine {
    let shader_src = include_str!("../../assets/shaders/cosmology_web.wgsl");
    let (bind_group_layout, pipeline) = crate::gpu::create_two_buffer_compute_pipeline(
        device,
        shader_src,
        "Cosmology Web Compute Shader",
        "Cosmology Web Bind Group Layout",
        "Cosmology Web Compute Pipeline",
    );

    let buffer_bytes = u64::from(count) * (std::mem::size_of::<GpuParticle>() as u64);
    let particle_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Cosmology Web Particle Buffer"),
        size: buffer_bytes.max(std::mem::size_of::<GpuParticle>() as u64),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Cosmology Web Uniform Buffer"),
        contents: bytemuck::bytes_of(uniforms),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Cosmology Web Bind Group"),
        layout: &bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: particle_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: uniform_buffer.as_entire_binding(),
            },
        ],
    });

    GpuCosmologyEngine {
        particle_buffer,
        buffer_uid: crate::gpu::particle_pipeline::next_gpu_buffer_uid(),
        uniform_buffer,
        bind_group,
        pipeline,
        num_particles: count,
        is_ready: true,
        last_reload_generation: reload_generation,
        last_uniforms: *uniforms,
    }
}

/// Dispatches the `cosmology_web.wgsl` compute pass in the Render World.
pub fn step_cosmology_simulation_render_world(
    mut commands: Commands,
    params_opt: Option<Res<GpuCosmologyExtractedParams>>,
    engine_opt: Option<ResMut<GpuCosmologyEngine>>,
    render_dev: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
    sender: Option<Res<GpuReadbackSender>>,
) {
    let Some(params) = params_opt else {
        return;
    };
    if !params.enable_gpu_compute || !params.is_swarm_visible {
        return;
    }
    let Some(uniforms) = params.uniforms else {
        return;
    };

    let device = render_dev.wgpu_device();
    let needs_rebuild = engine_opt.as_ref().is_none_or(|eng| {
        eng.num_particles != params.count || eng.last_reload_generation != params.reload_generation
    });

    if needs_rebuild {
        let engine =
            create_cosmology_engine(device, params.count, &uniforms, params.reload_generation);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Cosmology Web Init Encoder"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Cosmology Web Init Pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&engine.pipeline);
            pass.set_bind_group(0, &engine.bind_group, &[]);
            pass.dispatch_workgroups(engine.num_particles.div_ceil(64), 1, 1);
        }
        render_queue.submit(Some(encoder.finish()));
        if let Some(ref s) = sender {
            send_compact_readback(
                s,
                &GpuCompactReadback {
                    magic: GPU_COMPACT_READBACK_MAGIC,
                    active_particles: engine.num_particles,
                    is_galaxy: 1,
                    generation_lo: engine.last_reload_generation as u32,
                    accreted_per_body: [0; 32],
                },
            );
        }
        commands.insert_resource(engine);
        return;
    }

    let Some(mut engine) = engine_opt else {
        return;
    };
    if let Some(ref s) = sender {
        send_compact_readback(
            s,
            &GpuCompactReadback {
                magic: GPU_COMPACT_READBACK_MAGIC,
                active_particles: engine.num_particles,
                is_galaxy: 1,
                generation_lo: engine.last_reload_generation as u32,
                accreted_per_body: [0; 32],
            },
        );
    }
    // Skip redundant 500k-particle GPU compute dispatch while paused / state unchanged
    if bytemuck::bytes_of(&engine.last_uniforms) == bytemuck::bytes_of(&uniforms) {
        return;
    }
    engine.last_uniforms = uniforms;
    render_queue.write_buffer(&engine.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Cosmology Web Step Encoder"),
    });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Cosmology Web Step Pass"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&engine.pipeline);
        pass.set_bind_group(0, &engine.bind_group, &[]);
        pass.dispatch_workgroups(engine.num_particles.div_ceil(64), 1, 1);
    }
    render_queue.submit(Some(encoder.finish()));
}
