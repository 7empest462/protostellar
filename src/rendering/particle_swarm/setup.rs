use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::mesh::PrimitiveTopology;
use std::f64::consts::PI;

use crate::simulation::components::*;
use crate::simulation::disk::sample_disk_radius;
use crate::simulation::resources::*;
use crate::utils::constants::*;
use crate::utils::math::FastRngExt;

use super::{ParticleSwarmData, ParticleSwarmMesh};

/// Procedurally generates a smooth Gaussian radial particle texture for soft protoplanetary dust.
pub fn create_soft_particle_texture() -> Image {
    let size = 64u32;
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    let center = (size as f32 - 1.0) * 0.5;
    let radius = center;

    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 - center) / radius;
            let dy = (y as f32 - center) / radius;
            let dist_sq = dx * dx + dy * dy;

            if dist_sq > 1.0 {
                data.extend_from_slice(&[255, 255, 255, 0]);
            } else {
                let falloff = (-2.2 * dist_sq).exp();
                let edge_fade = (1.0 - dist_sq.powf(2.0)).max(0.0);
                let alpha = (falloff * edge_fade * 255.0).clamp(0.0, 255.0) as u8;
                data.extend_from_slice(&[255, 255, 255, alpha]);
            }
        }
    }

    Image::new_fill(
        bevy::render::render_resource::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        &data,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

/// Helper function to compute realistic particle emission and reflection colors.
pub fn calculate_particle_color(comp: &Composition, temp: f32) -> [f32; 4] {
    let (br, bg, bb) = blackbody_to_srgb(f64::from(temp));
    let (cr, cg, cb) = comp.visual_color_tint();

    if comp.gas_frac > 0.95 && comp.metal_frac == 0.0 {
        // Pristine Primordial Hydrogen Cocoon (JWST Little Red Dot): Deep ruby-crimson luminescence
        [
            (br * 0.40 + 0.95).clamp(0.6, 1.8),
            (bg * 0.15 + 0.18).clamp(0.1, 0.45),
            (bb * 0.15 + 0.12).clamp(0.05, 0.35),
            1.0f32,
        ]
    } else if comp.gas_frac > 0.35 {
        // Primordial gaseous envelope: ethereal cyan-blue glow
        [
            (br * 0.20 + 0.35).clamp(0.2, 1.2),
            (bg * 0.20 + 0.75).clamp(0.4, 1.4),
            (bb * 0.20 + 1.10).clamp(0.6, 1.5),
            1.0f32,
        ]
    } else {
        [
            (br * 0.45 + cr * 0.85).clamp(0.4, 1.4),
            (bg * 0.45 + cg * 0.85).clamp(0.35, 1.4),
            (bb * 0.45 + cb * 0.85).clamp(0.3, 1.4),
            1.0f32,
        ]
    }
}

pub struct SwarmInitialBuffers {
    pub positions: Vec<[f32; 3]>,
    pub velocities: Vec<[f32; 3]>,
    pub masses: Vec<f32>,
    pub compositions: Vec<Composition>,
    pub temperatures: Vec<f32>,
    pub colors: Vec<[f32; 4]>,
    pub mesh_positions: Vec<[f32; 3]>,
    pub mesh_uvs: Vec<[f32; 2]>,
    pub mesh_colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

pub fn generate_initial_swarm_buffers(
    capacity: usize,
    active_count: usize,
    individual_mass: f32,
    disk_params: &DiskParameters,
    config: &SimulationConfig,
) -> SwarmInitialBuffers {
    let mut rng = fastrand::Rng::new();
    let mut positions = Vec::with_capacity(capacity);
    let mut velocities = Vec::with_capacity(capacity);
    let mut masses = Vec::with_capacity(capacity);
    let mut compositions = Vec::with_capacity(capacity);
    let mut temperatures = Vec::with_capacity(capacity);
    let mut colors = Vec::with_capacity(capacity);

    let mut mesh_positions = Vec::with_capacity(capacity * 4);
    let mut mesh_uvs = Vec::with_capacity(capacity * 4);
    let mut mesh_colors = Vec::with_capacity(capacity * 4);
    let mut indices: Vec<u32> = Vec::with_capacity(capacity * 6);

    let scale_mult = (disk_params.outer_radius_au / 45.0).clamp(0.02, 1.0) as f32;
    let base_render_r = 0.080 * config.particle_render_scale * scale_mult;
    let active = active_count.min(capacity);

    for i in 0..active {
        let (r, comp) = sample_disk_radius(&mut rng, disk_params);
        let phi = rng.f64_range(0.0, 2.0 * PI);
        let h_scale = (0.030 * r * (r / 1.0).powf(0.25)).max(1e-4);
        let z_height: f64 = rng.normal_f64(0.0, h_scale);

        let pos = [
            (r * phi.cos()) as f32,
            z_height as f32,
            (r * phi.sin()) as f32,
        ];
        let v_k = if r > 0.0 && disk_params.central_star_mass >= 0.0 {
            (G_ASTRO * disk_params.central_star_mass / r).sqrt()
        } else {
            0.0
        };
        let v_phi = v_k as f32;
        let vel = [(-v_phi * phi.sin() as f32), 0.0, (v_phi * phi.cos() as f32)];
        let temp = if r > 0.0 {
            (disk_params.reference_temp_1au * (r / 1.0).powf(-0.5)) as f32
        } else {
            disk_params.reference_temp_1au as f32
        };
        let final_color = calculate_particle_color(&comp, temp);

        positions.push(pos);
        velocities.push(vel);
        masses.push(individual_mass);
        compositions.push(comp);
        temperatures.push(temp);
        colors.push(final_color);

        let v_idx = (i * 4) as u32;
        mesh_positions.push([pos[0] - base_render_r, pos[1], pos[2] - base_render_r]);
        mesh_positions.push([pos[0] + base_render_r, pos[1], pos[2] - base_render_r]);
        mesh_positions.push([pos[0] + base_render_r, pos[1], pos[2] + base_render_r]);
        mesh_positions.push([pos[0] - base_render_r, pos[1], pos[2] + base_render_r]);

        mesh_uvs.push([0.0, 0.0]);
        mesh_uvs.push([1.0, 0.0]);
        mesh_uvs.push([1.0, 1.0]);
        mesh_uvs.push([0.0, 1.0]);

        let dust_col = [final_color[0], final_color[1], final_color[2], 0.38];
        mesh_colors.push(dust_col);
        mesh_colors.push(dust_col);
        mesh_colors.push(dust_col);
        mesh_colors.push(dust_col);

        indices.push(v_idx);
        indices.push(v_idx + 1);
        indices.push(v_idx + 2);
        indices.push(v_idx);
        indices.push(v_idx + 2);
        indices.push(v_idx + 3);
    }

    for i in active..capacity {
        positions.push([0.0, -5000.0, 0.0]);
        velocities.push([0.0, 0.0, 0.0]);
        masses.push(0.0);
        compositions.push(Composition::default());
        temperatures.push(0.0);
        colors.push([0.0, 0.0, 0.0, 0.0]);

        let v_idx = (i * 4) as u32;
        mesh_positions.push([0.0, -5000.0, 0.0]);
        mesh_positions.push([0.0, -5000.0, 0.0]);
        mesh_positions.push([0.0, -5000.0, 0.0]);
        mesh_positions.push([0.0, -5000.0, 0.0]);

        mesh_uvs.push([0.0, 0.0]);
        mesh_uvs.push([1.0, 0.0]);
        mesh_uvs.push([1.0, 1.0]);
        mesh_uvs.push([0.0, 1.0]);

        mesh_colors.push([0.0, 0.0, 0.0, 0.0]);
        mesh_colors.push([0.0, 0.0, 0.0, 0.0]);
        mesh_colors.push([0.0, 0.0, 0.0, 0.0]);
        mesh_colors.push([0.0, 0.0, 0.0, 0.0]);

        indices.push(v_idx);
        indices.push(v_idx + 1);
        indices.push(v_idx + 2);
        indices.push(v_idx);
        indices.push(v_idx + 2);
        indices.push(v_idx + 3);
    }

    SwarmInitialBuffers {
        positions,
        velocities,
        masses,
        compositions,
        temperatures,
        colors,
        mesh_positions,
        mesh_uvs,
        mesh_colors,
        indices,
    }
}

/// Maximum particle capacity supported by CPU particle swarm buffers (500k Ultra).
pub const MAX_SWARM_PARTICLES: usize = 500_000;

/// Initializes the dense 100k-500k particle visual mesh and zero-allocation data structures.
pub fn setup_particle_swarm(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    opt_materials: Option<ResMut<Assets<super::ParticleSwarmMaterial>>>,
    disk_params: Res<DiskParameters>,
    config: Res<SimulationConfig>,
) {
    let n_particles = config
        .target_particle_count
        .clamp(50_000, MAX_SWARM_PARTICLES);
    let individual_mass = (disk_params.disk_mass / (n_particles as f64)) as f32;

    let buffers = generate_initial_swarm_buffers(
        MAX_SWARM_PARTICLES,
        n_particles,
        individual_mass,
        &disk_params,
        &config,
    );

    let mesh_normals = vec![[0.0f32, 0.0f32, 0.0f32]; MAX_SWARM_PARTICLES * 4];
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, buffers.mesh_positions.clone());
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, mesh_normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, buffers.mesh_uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, buffers.mesh_colors.clone());
    mesh.insert_indices(bevy::render::mesh::Indices::U32(buffers.indices));

    let mesh_handle = meshes.add(mesh);
    // Degenerate 1-triangle placeholder sharing the exact 4 vertex attributes of the full swarm
    // mesh so Bevy's mesh allocator never warns about empty meshes and reuses the same pipeline.
    let mut empty_mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    empty_mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32, -5000.0, 0.0]]);
    empty_mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 0.0, 0.0]]);
    empty_mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32, 0.0]]);
    empty_mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0f32, 0.0, 0.0, 0.0]]);
    empty_mesh.insert_indices(bevy::render::mesh::Indices::U32(vec![0, 0, 0]));
    let empty_mesh_handle = meshes.add(empty_mesh);
    commands.insert_resource(super::ParticleSwarmEmptyMesh(empty_mesh_handle));

    let mut entity_cmd = commands.spawn((
        Mesh3d(mesh_handle.clone()),
        Transform::from_translation(Vec3::ZERO),
        Visibility::default(),
        NotShadowCaster,
        ParticleSwarmMesh,
        bevy::camera::primitives::Aabb::from_min_max(
            Vec3::splat(-3_000_000.0),
            Vec3::splat(3_000_000.0),
        ),
    ));
    if let Some(mut materials) = opt_materials {
        let material = materials.add(super::ParticleSwarmMaterial::new(
            config.particle_render_scale,
        ));
        entity_cmd.insert(MeshMaterial3d(material));
    }

    let mut data = ParticleSwarmData {
        positions: buffers.positions,
        velocities: buffers.velocities,
        masses: buffers.masses,
        compositions: buffers.compositions,
        temperatures: buffers.temperatures,
        colors: buffers.colors,
        mesh_positions: buffers.mesh_positions,
        mesh_colors: buffers.mesh_colors,
        bin_heads: vec![-1; 4096],
        bin_next: vec![-1; MAX_SWARM_PARTICLES],
        mesh_handle,
        count: n_particles,
        base_mass: individual_mass,
        is_dirty: true,
        pending_gpu_accretions: Vec::new(),
    };
    super::update_gpu_billboard_mesh(&mut data, &disk_params, &mut meshes);
    data.is_dirty = false;
    commands.insert_resource(data);
}

/// Parks dormant particles beyond the active count out of view with zero mass and zero alpha.
pub fn park_dormant_particles(data: &mut ParticleSwarmData) {
    let n = data.count;
    let total = data.positions.len();
    if n >= total {
        return;
    }
    for i in n..total {
        if let Some(m) = data.masses.get_mut(i) {
            *m = 0.0;
        }
        if let Some(p) = data.positions.get_mut(i) {
            *p = [0.0, -5000.0, 0.0];
        }
        if let Some(v) = data.velocities.get_mut(i) {
            *v = [0.0, 0.0, 0.0];
        }
        if let Some(c) = data.colors.get_mut(i) {
            *c = [0.0, 0.0, 0.0, 0.0];
        }
        let v_idx = i * 4;
        for k in 0..4 {
            if let Some(mp) = data.mesh_positions.get_mut(v_idx + k) {
                *mp = [0.0, -5000.0, 0.0];
            }
            if let Some(mc) = data.mesh_colors.get_mut(v_idx + k) {
                *mc = [0.0, 0.0, 0.0, 0.0];
            }
        }
    }
}

fn reseed_colliding_galaxies(data: &mut ParticleSwarmData, n: usize) {
    data.base_mass = 1.0;
    let mut rng = fastrand::Rng::new();
    let n_mw = n / 2;
    let rs = 50_000.0_f32;

    for i in 0..n {
        let is_mw = i < n_mw;
        let (center_pos, center_vel, smbh_mass, halo_mass, max_radius, base_col) = if is_mw {
            (
                [-45_000.0_f32, -6_000.0_f32, -22_500.0_f32],
                [90.0_f32, 12.0_f32, 45.0_f32],
                4_300_000.0_f32,
                1.0e12_f32,
                50_000.0_f32,
                [1.0_f32, 0.95_f32, 0.85_f32, 1.0_f32],
            )
        } else {
            (
                [45_000.0_f32, 6_000.0_f32, 22_500.0_f32],
                [-90.0_f32, -12.0_f32, -45.0_f32],
                140_000_000.0_f32,
                1.4e12_f32,
                65_000.0_f32,
                [0.85_f32, 0.92_f32, 1.20_f32, 1.0_f32],
            )
        };

        let r = rng.f32_range(5000.0, max_radius);
        let phi = rng.f32_range(0.0, 2.0 * PI as f32);
        let z = rng.f32_range(-500.0, 500.0);
        let pos = [
            center_pos[0] + r * phi.cos(),
            center_pos[1] + z,
            center_pos[2] + r * phi.sin(),
        ];

        let x = r / rs;
        let mass_enclosed = halo_mass * ((1.0 + x).ln() - x / (1.0 + x));
        let v_circ = (G_ASTRO as f32 * (smbh_mass + mass_enclosed) / r).sqrt();
        let vel = [
            center_vel[0] - v_circ * phi.sin(),
            center_vel[1],
            center_vel[2] + v_circ * phi.cos(),
        ];

        let col_var = rng.f32_range(0.85, 1.15_f32);
        let color = [
            (base_col[0] * col_var).clamp(0.2, 1.5),
            (base_col[1] * col_var).clamp(0.2, 1.5),
            (base_col[2] * col_var).clamp(0.2, 1.5),
            1.0,
        ];

        if let (Some(p), Some(v), Some(m), Some(t), Some(c)) = (
            data.positions.get_mut(i),
            data.velocities.get_mut(i),
            data.masses.get_mut(i),
            data.temperatures.get_mut(i),
            data.colors.get_mut(i),
        ) {
            *p = pos;
            *v = vel;
            *m = 1.0;
            *t = 5000.0;
            *c = color;
        }
    }
}

/// Instantaneously reseeds all particles in the swarm to match a newly loaded scenario's disk parameters.
pub fn reseed_particle_swarm(
    data: &mut ParticleSwarmData,
    disk_params: &DiskParameters,
    config: &SimulationConfig,
) {
    data.pending_gpu_accretions.clear();
    let min_count = if data.positions.len() >= 50_000 {
        50_000
    } else {
        1
    };
    let n = config
        .target_particle_count
        .clamp(min_count, MAX_SWARM_PARTICLES)
        .min(data.positions.len());
    data.count = n;

    if disk_params.disk_mass <= 0.0 {
        data.base_mass = 0.0;
        for (((m, p), v), c) in data
            .masses
            .iter_mut()
            .zip(&mut data.positions)
            .zip(&mut data.velocities)
            .zip(&mut data.colors)
            .take(n)
        {
            *m = 0.0;
            *p = [0.0, -5000.0, 0.0];
            *v = [0.0, 0.0, 0.0];
            *c = [0.0, 0.0, 0.0, 0.0];
        }
        park_dormant_particles(data);
        data.is_dirty = true;
        return;
    }

    if disk_params.outer_radius_au >= 10_000.0 {
        reseed_colliding_galaxies(data, n);
        park_dormant_particles(data);
        data.is_dirty = true;
        return;
    }

    let mut rng = fastrand::Rng::new();
    let individual_mass = (disk_params.disk_mass / (n as f64)) as f32;
    data.base_mass = individual_mass;

    for i in 0..n {
        let (r, comp) = sample_disk_radius(&mut rng, disk_params);
        let phi = rng.f64_range(0.0, 2.0 * PI);
        let h_scale = (0.030 * r * (r / 1.0).powf(0.25)).max(1e-4);
        let z_height: f64 = rng.normal_f64(0.0, h_scale);

        let pos = [
            (r * phi.cos()) as f32,
            z_height as f32,
            (r * phi.sin()) as f32,
        ];
        let v_k = if r > 0.0 && disk_params.central_star_mass >= 0.0 {
            (G_ASTRO * disk_params.central_star_mass / r).sqrt()
        } else {
            0.0
        };
        let v_phi = v_k as f32;
        let vel = [(-v_phi * phi.sin() as f32), 0.0, (v_phi * phi.cos() as f32)];
        let temp = if r > 0.0 {
            (disk_params.reference_temp_1au * (r / 1.0).powf(-0.5)) as f32
        } else {
            disk_params.reference_temp_1au as f32
        };
        let final_color = calculate_particle_color(&comp, temp);

        if let (Some(p), Some(v), Some(m), Some(comp_slot), Some(t), Some(c)) = (
            data.positions.get_mut(i),
            data.velocities.get_mut(i),
            data.masses.get_mut(i),
            data.compositions.get_mut(i),
            data.temperatures.get_mut(i),
            data.colors.get_mut(i),
        ) {
            *p = pos;
            *v = vel;
            *m = individual_mass;
            *comp_slot = comp;
            *t = temp;
            *c = final_color;
        }
    }
    park_dormant_particles(data);
    data.is_dirty = true;
}

/// Clears inner CPU swarm particles within `clear_radius_au` after reseeding a post-ignition save.
pub fn clear_inner_swarm_particles(data: &mut ParticleSwarmData, clear_radius_au: f32) {
    if clear_radius_au <= 0.0 {
        return;
    }
    let clear_r_sq = clear_radius_au * clear_radius_au;
    let n = data.count.min(data.positions.len());
    for (((m, p), v), c) in data
        .masses
        .iter_mut()
        .zip(&mut data.positions)
        .zip(&mut data.velocities)
        .zip(&mut data.colors)
        .take(n)
    {
        if p[0] * p[0] + p[2] * p[2] < clear_r_sq {
            *m = 0.0;
            *p = [0.0, -5000.0, 0.0];
            *v = [0.0, 0.0, 0.0];
            *c = [0.0, 0.0, 0.0, 0.0];
        }
    }
    data.is_dirty = true;
}
