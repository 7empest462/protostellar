//! Stage 4B: 3D Voronoi-Fractured Tumbling Collision Shards & Post-Impact Volumetric Synestia Veils.
//!
//! Lives in its own sibling module (keeping `impact_debris.rs` strictly `< 1,000` lines):
//! - Generates 4 reusable low-poly 3D Voronoi-sliced angular rock/magma shard meshes with
//!   flat cleavage planes and sharp creased normals.
//! - Spawns bounded bursts of tumbling 3D shards with physical blackbody-cooling magma emissive
//!   fracture glow `T(t) = T_0 * (1 + t / tau)^(-1/3)` whenever `ImpactEjectaPool` records a
//!   planetary collision or shattering event.
//! - Spawns a 3D raymarched toroidal **synestia / silicate-vapor veil** (`synestia_veil.wesl`)
//!   around giant post-impact remnant bodies.

use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::simulation::components::{CelestialBody, SimPosition, SpinState};
use crate::simulation::resources::ImpactEjectaPool;

/// Maximum globally active 3D Voronoi collision shards to keep GPU/ECS budgets bounded.
const MAX_ACTIVE_FRACTURED_SHARDS: usize = 72;
/// Number of tumbling 3D Voronoi shards spawned per planetary impact event.
const SHARDS_PER_IMPACT: usize = 16;

/// Uniform buffer for the 3D volumetric toroidal post-impact synestia / silicate-vapor veil shader.
#[derive(Clone, ShaderType, Debug, PartialEq)]
pub struct SynestiaVeilUniforms {
    pub center_and_radius: Vec4,
    pub state_params: Vec4,
    pub star_dir_and_inner: Vec4,
    pub spin_axis_and_flat: Vec4,
}

impl Default for SynestiaVeilUniforms {
    fn default() -> Self {
        Self {
            center_and_radius: Vec4::new(0.0, 0.0, 0.0, 0.05),
            state_params: Vec4::new(0.0, 3200.0, 0.0, 0.85),
            star_dir_and_inner: Vec4::new(1.0, 0.0, 0.0, 0.30),
            spin_axis_and_flat: Vec4::new(0.0, 1.0, 0.0, 0.42),
        }
    }
}

/// Custom volumetric material rendering an expanding, differentially rotating post-impact synestia veil.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub struct SynestiaVeilMaterial {
    #[uniform(0)]
    pub uniforms: SynestiaVeilUniforms,
}

impl Material for SynestiaVeilMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/synestia_veil.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        if let Some(depth_stencil) = descriptor.depth_stencil.as_mut() {
            depth_stencil.depth_write_enabled = Some(false);
        }
        Ok(())
    }
}

/// Cached reusable 3D Voronoi-sliced angular shard meshes and synestia bounding sphere mesh.
#[derive(Resource, Debug, Clone)]
pub struct FracturedShardAssets {
    pub shard_meshes: [Handle<Mesh>; 4],
    pub synestia_sphere_mesh: Handle<Mesh>,
}

/// Tracks impact host entities that have already spawned their 3D fractured shard burst.
#[derive(Resource, Debug, Default)]
pub struct FracturedShardTracker {
    pub spawned_impacts: FxHashSet<Entity>,
}

/// Live tumbling 3D Voronoi rock/magma collision shard entity.
#[derive(Component, Debug, Clone)]
pub struct FracturedCollisionShard {
    pub primary_entity: Entity,
    pub local_offset: Vec3,
    pub local_velocity: Vec3,
    pub spin_axis: Vec3,
    pub spin_rate: f32,
    pub age: f32,
    pub lifetime: f32,
    pub initial_temp_k: f32,
    pub cooling_tau_s: f32,
    pub base_scale: f32,
}

/// Live 3D volumetric toroidal synestia / silicate-vapor veil attached to a giant impact remnant.
#[derive(Component, Debug, Clone, Copy)]
pub struct SynestiaVeilVisual {
    pub primary_entity: Entity,
}

fn deterministic_hash(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    x = ((x >> ((x >> 28).wrapping_add(4))) ^ x).wrapping_mul(277_803_737);
    x ^= x >> 22;
    (x as f32) / (u32::MAX as f32)
}

/// Generates a procedural low-poly 3D Voronoi-fractured angular rock/magma shard mesh
/// by clipping vertices of a subdivided icosphere against 8 deterministic 3D cleavage planes
/// and computing crisp per-face flat/creased normals.
#[must_use]
pub fn generate_voronoi_fractured_shard_mesh(seed: u32, aspect: Vec3) -> Mesh {
    // 8 pseudo-random 3D Voronoi fracture cleavage planes (normal, half-space distance)
    let mut planes: [(Vec3, f32); 8] = [(Vec3::Y, 0.7); 8];
    for (idx, slot) in planes.iter_mut().enumerate() {
        let base = seed.wrapping_mul(97).wrapping_add((idx as u32) * 31 + 11);
        let u = deterministic_hash(base) * 2.0 - 1.0;
        let theta = deterministic_hash(base + 1) * TAU;
        let r_xy = (1.0 - u * u).max(0.0).sqrt();
        let n = Vec3::new(r_xy * theta.cos(), u, r_xy * theta.sin()).normalize_or(Vec3::Y);
        let d = 0.48 + deterministic_hash(base + 2) * 0.42;
        *slot = (n, d);
    }

    // Start from a compact icosphere (subdivision 1 -> 80 triangles, crisp angular facets)
    let base_mesh = Sphere::new(1.0)
        .mesh()
        .ico(1)
        .unwrap_or_else(|_| Sphere::new(1.0).mesh().uv(10, 6));

    let raw_positions: Vec<[f32; 3]> = base_mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .and_then(|attr| attr.as_float3())
        .map_or_else(Vec::new, <[[f32; 3]]>::to_vec);

    let raw_indices: Vec<u32> = match base_mesh.indices() {
        Some(Indices::U32(v)) => v.clone(),
        Some(Indices::U16(v)) => v.iter().map(|&i| u32::from(i)).collect(),
        None => (0..raw_positions.len() as u32).collect(),
    };

    // Clip every vertex smoothly against the 8 Voronoi half-spaces to carve flat fracture faces
    let fractured_verts: Vec<Vec3> = raw_positions
        .iter()
        .map(|&p| {
            let mut v = Vec3::from_array(p);
            for &(n, d) in &planes {
                let proj = v.dot(n);
                if proj > d {
                    v -= n * (proj - d);
                }
            }
            // Add subtle crystalline edge chipping & anisotropic slab/splinter aspect ratio
            v * aspect
        })
        .collect();

    // Unweld triangles for razor-sharp flat-faceted fracture plane normals
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(raw_indices.len());
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(raw_indices.len());
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(raw_indices.len());
    let mut indices: Vec<u32> = Vec::with_capacity(raw_indices.len());

    for tri in raw_indices.chunks_exact(3) {
        let (Some(&i0), Some(&i1), Some(&i2)) = (tri.first(), tri.get(1), tri.get(2)) else {
            continue;
        };
        let (Some(&v0), Some(&v1), Some(&v2)) = (
            fractured_verts.get(i0 as usize),
            fractured_verts.get(i1 as usize),
            fractured_verts.get(i2 as usize),
        ) else {
            continue;
        };
        let face_n = (v1 - v0).cross(v2 - v0).normalize_or(Vec3::Y);
        let base_idx = positions.len() as u32;
        for (k, v) in [v0, v1, v2].iter().enumerate() {
            positions.push(v.to_array());
            normals.push(face_n.to_array());
            let uv = match k {
                0 => [0.0, 0.0],
                1 => [1.0, 0.0],
                _ => [0.5, 1.0],
            };
            uvs.push(uv);
        }
        indices.push(base_idx);
        indices.push(base_idx + 1);
        indices.push(base_idx + 2);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// Evaluates radiative cooling temperature `T(t) = T_0 * (1 + t / tau)^(-1/3)` (Stefan-Boltzmann
/// blackbody cooling of freshly fractured incandescent magma-rock shards).
#[must_use]
pub fn compute_shard_blackbody_temp_k(
    initial_temp_k: f32,
    age_secs: f32,
    cooling_tau_s: f32,
) -> f32 {
    let tau = cooling_tau_s.max(0.25);
    let t = age_secs.max(0.0);
    (initial_temp_k * (1.0 + t / tau).powf(-1.0 / 3.0)).max(250.0)
}

/// Maps a cooling fractured shard's magma-crack temperature (K) to HDR `LinearRgba` emissive radiance.
#[must_use]
pub fn shard_temp_to_emissive_rgba(temp_k: f32) -> LinearRgba {
    if temp_k < 850.0 {
        return LinearRgba::BLACK;
    }
    let u = ((temp_k - 850.0) / 3150.0).clamp(0.0, 1.0);
    let intensity = u * u * 14.0;
    let r = (0.85 + 0.55 * u) * intensity;
    let g = (0.12 + 0.82 * u * u) * intensity;
    let b = (0.02 + 0.52 * u.powi(3)) * intensity;
    LinearRgba::rgb(r, g, b)
}

/// Startup system generating the 4 reusable Voronoi shard meshes and synestia bounding sphere.
pub fn setup_fractured_shard_assets_system(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let aspects = [
        Vec3::new(1.35, 0.55, 0.95), // Crustal slab
        Vec3::new(1.10, 0.85, 0.65), // Basaltic wedge
        Vec3::new(0.85, 1.25, 0.80), // Jagged mantle chunk
        Vec3::new(1.55, 0.42, 0.52), // Metallic core splinter
    ];
    let shard_meshes = [
        meshes.add(generate_voronoi_fractured_shard_mesh(101, aspects[0])),
        meshes.add(generate_voronoi_fractured_shard_mesh(217, aspects[1])),
        meshes.add(generate_voronoi_fractured_shard_mesh(389, aspects[2])),
        meshes.add(generate_voronoi_fractured_shard_mesh(547, aspects[3])),
    ];
    let synestia_sphere_mesh = meshes.add(Sphere::new(1.0).mesh().uv(28, 16));
    commands.insert_resource(FracturedShardAssets {
        shard_meshes,
        synestia_sphere_mesh,
    });
}

fn spawn_fractured_shard_burst(
    commands: &mut Commands,
    assets: &FracturedShardAssets,
    std_materials: &mut Assets<StandardMaterial>,
    primary_entity: Entity,
    max_timer: f32,
    impact_dir: Option<Vec3>,
    center: Vec3,
    host_r: f32,
    existing_count: usize,
) {
    let available = MAX_ACTIVE_FRACTURED_SHARDS.saturating_sub(existing_count);
    let to_spawn = SHARDS_PER_IMPACT.min(available);
    if to_spawn == 0 {
        return;
    }

    let host_r = host_r.max(1e-6);
    let seed_base = primary_entity.index_u32().wrapping_mul(131);

    for i in 0..to_spawn {
        let s = seed_base.wrapping_add((i as u32) * 19 + 7);
        let az = deterministic_hash(s) * TAU;
        let elev = (deterministic_hash(s + 1) * 2.0 - 1.0) * 0.55;
        let raw_dir = Vec3::new(az.cos() * elev.cos(), elev.sin(), az.sin() * elev.cos())
            .normalize_or(Vec3::X);
        // Bias ejecta cone toward the actual crater impact direction when known
        let dir = if let Some(imp_d) = impact_dir {
            (imp_d * 0.68 + raw_dir * 0.72).normalize_or(imp_d)
        } else {
            raw_dir
        };

        let launch_r = host_r * (1.06 + deterministic_hash(s + 2) * 0.28);
        let local_offset = dir * launch_r;
        let speed = host_r * (0.65 + deterministic_hash(s + 3) * 1.65);
        let tang = Vec3::new(-dir.z, 0.15 * (deterministic_hash(s + 4) - 0.5), dir.x)
            .normalize_or(Vec3::Z);
        let local_velocity = dir * (speed * 0.72) + tang * (speed * 0.45);

        let spin_axis = Vec3::new(
            deterministic_hash(s + 5) * 2.0 - 1.0,
            deterministic_hash(s + 6) * 2.0 - 1.0,
            deterministic_hash(s + 7) * 2.0 - 1.0,
        )
        .normalize_or(Vec3::Y);
        let spin_rate = 1.6 + deterministic_hash(s + 8) * 4.4;
        let base_scale = host_r * (0.055 + deterministic_hash(s + 9) * 0.095);
        let initial_temp_k = 2600.0 + deterministic_hash(s + 10) * 1800.0;
        let cooling_tau_s = 1.4 + deterministic_hash(s + 11) * 2.4;
        let lifetime = (max_timer * 0.92).clamp(4.0, 14.0);

        let mesh_handle = assets
            .shard_meshes
            .get(i % assets.shard_meshes.len())
            .cloned()
            .unwrap_or_else(|| assets.shard_meshes[0].clone());

        let mat_handle = std_materials.add(StandardMaterial {
            base_color: Color::srgb(0.22, 0.19, 0.17),
            emissive: shard_temp_to_emissive_rgba(initial_temp_k),
            perceptual_roughness: 0.88,
            metallic: if i % 4 == 3 { 0.45 } else { 0.08 },
            ..default()
        });

        commands.spawn((
            FracturedCollisionShard {
                primary_entity,
                local_offset,
                local_velocity,
                spin_axis,
                spin_rate,
                age: 0.0,
                lifetime,
                initial_temp_k,
                cooling_tau_s,
                base_scale,
            },
            Mesh3d(mesh_handle),
            MeshMaterial3d(mat_handle),
            Transform::from_translation(center + local_offset).with_scale(Vec3::splat(base_scale)),
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }
}

fn build_synestia_veil_uniforms(
    timer: f32,
    max_timer: f32,
    center: Vec3,
    host_r: f32,
    star_dir: Vec3,
    spin_axis: Vec3,
    elapsed_secs: f32,
) -> (f32, SynestiaVeilUniforms) {
    let age = (timer / max_timer.max(0.1)).clamp(0.0, 1.0);
    let host_r = host_r.max(1e-6);
    let outer_r = host_r * (2.2 + age * 2.4);
    let inner_ratio = (host_r / outer_r).clamp(0.18, 0.55);
    let temp_k = compute_shard_blackbody_temp_k(3900.0, timer, 2.2);
    let opacity = ((1.0 - age).powf(0.85) * 0.92).clamp(0.0, 1.0);

    (
        outer_r,
        SynestiaVeilUniforms {
            center_and_radius: Vec4::new(center.x, center.y, center.z, outer_r),
            state_params: Vec4::new(age, temp_k, elapsed_secs, opacity),
            star_dir_and_inner: Vec4::new(star_dir.x, star_dir.y, star_dir.z, inner_ratio),
            spin_axis_and_flat: Vec4::new(spin_axis.x, spin_axis.y, spin_axis.z, 0.44),
        },
    )
}

#[derive(Clone, Copy)]
struct ActiveImpactState {
    timer: f32,
    max_timer: f32,
    center: Vec3,
    spin_axis: Vec3,
    host_r: f32,
    impact_dir: Option<Vec3>,
    spawn_synestia: bool,
}

type ActiveImpactMap = FxHashMap<Entity, ActiveImpactState>;

type ImpactBodyQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static Transform,
        Option<&'static SpinState>,
        &'static CelestialBody,
        &'static SimPosition,
    ),
    (
        Without<FracturedCollisionShard>,
        Without<SynestiaVeilVisual>,
    ),
>;

type ActiveShardQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut FracturedCollisionShard,
        &'static mut Transform,
        &'static MeshMaterial3d<StandardMaterial>,
    ),
    Without<SynestiaVeilVisual>,
>;

fn step_active_fractured_shards(
    commands: &mut Commands,
    dt: f32,
    active_impacts: &ActiveImpactMap,
    body_q: &ImpactBodyQuery,
    shard_q: &mut ActiveShardQuery,
    std_materials: &mut Assets<StandardMaterial>,
) -> usize {
    let mut live_shard_count = 0_usize;
    for (ent, mut shard, mut tf, mat_handle) in shard_q.iter_mut() {
        shard.age += dt;
        if shard.age >= shard.lifetime {
            if let Ok(mut cmd) = commands.get_entity(ent) {
                cmd.try_despawn();
            }
            continue;
        }
        live_shard_count += 1;

        let host_center = active_impacts
            .get(&shard.primary_entity)
            .map(|s| s.center)
            .or_else(|| {
                body_q
                    .get(shard.primary_entity)
                    .ok()
                    .map(|(t, _, _, _)| t.translation)
            })
            .unwrap_or(tf.translation - shard.local_offset);

        let r_len = shard.local_offset.length().max(1e-6);
        let grav_pull =
            -shard.local_offset / (r_len * r_len * r_len).max(1e-12) * (shard.base_scale * 0.18);
        shard.local_velocity += grav_pull * dt;
        let vel = shard.local_velocity;
        shard.local_offset += vel * dt;

        tf.translation = host_center + shard.local_offset;
        tf.rotate_axis(
            Dir3::new(shard.spin_axis).unwrap_or(Dir3::Y),
            shard.spin_rate * dt,
        );

        let life_frac = (shard.age / shard.lifetime.max(0.1)).clamp(0.0, 1.0);
        let scale_fade = if life_frac > 0.78 {
            1.0 - ((life_frac - 0.78) / 0.22).clamp(0.0, 1.0)
        } else {
            1.0
        };
        tf.scale = Vec3::splat((shard.base_scale * scale_fade).max(1e-7));

        let temp_k =
            compute_shard_blackbody_temp_k(shard.initial_temp_k, shard.age, shard.cooling_tau_s);
        if let Some(mut mat) = std_materials.get_mut(&mat_handle.0) {
            mat.emissive = shard_temp_to_emissive_rgba(temp_k);
        }
    }
    live_shard_count
}

fn collect_active_impacts(
    pool: &ImpactEjectaPool,
    body_q: &ImpactBodyQuery,
    origin: crate::rendering::origin::RenderOrigin,
) -> ActiveImpactMap {
    let mut active_impacts: ActiveImpactMap = FxHashMap::default();
    let resolve_host = |ent: Entity, fallback_pos: Vec3| {
        body_q.get(ent).map_or_else(
            |_| (origin.shift_vec3(fallback_pos), Vec3::Y, 1e-4),
            |(tf, opt_spin, _, _)| {
                let axis =
                    opt_spin.map_or(Vec3::Y, |s| s.spin_vector.as_vec3().normalize_or(Vec3::Y));
                (tf.translation, axis, tf.scale.x.max(1e-6))
            },
        )
    };
    for ring in &pool.rings {
        let (center, spin_axis, host_r) = resolve_host(ring.primary_entity, ring.primary_pos);
        active_impacts.insert(
            ring.primary_entity,
            ActiveImpactState {
                timer: ring.timer,
                max_timer: ring.max_timer,
                center,
                spin_axis,
                host_r,
                impact_dir: None,
                spawn_synestia: true,
            },
        );
    }
    for frag in &pool.fragments {
        if active_impacts.contains_key(&frag.primary_entity) {
            continue;
        }
        let (center, spin_axis, host_r) = resolve_host(frag.primary_entity, frag.position);
        active_impacts.insert(
            frag.primary_entity,
            ActiveImpactState {
                timer: frag.age,
                max_timer: frag.max_age,
                center,
                spin_axis,
                host_r,
                impact_dir: Some(frag.local_position.normalize_or(Vec3::X)),
                spawn_synestia: true,
            },
        );
    }
    active_impacts
}

/// Synchronizes tumbling 3D Voronoi-fractured collision shards and volumetric post-impact
/// silicate-vapor synestia veils with active giant impacts in `ImpactEjectaPool`.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Coordinates fractured shard bursts, radiative cooling, and volumetric synestia veils"
)]
pub fn sync_fractured_shards_and_synestia_system(
    mut commands: Commands,
    time: Res<Time>,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
    ejecta_pool: Option<Res<ImpactEjectaPool>>,
    shard_assets: Option<Res<FracturedShardAssets>>,
    mut tracker: ResMut<FracturedShardTracker>,
    mut std_materials: ResMut<Assets<StandardMaterial>>,
    mut synestia_materials: ResMut<Assets<SynestiaVeilMaterial>>,
    body_q: ImpactBodyQuery,
    mut shard_q: ActiveShardQuery,
    mut veil_q: Query<
        (
            Entity,
            &SynestiaVeilVisual,
            &mut Transform,
            &MeshMaterial3d<SynestiaVeilMaterial>,
        ),
        Without<FracturedCollisionShard>,
    >,
) {
    let (Some(pool), Some(assets)) = (ejecta_pool, shard_assets) else {
        return;
    };
    let dt = time.delta_secs().clamp(0.0, 0.05);
    let elapsed = time.elapsed_secs();
    let origin = opt_origin.as_deref().copied().unwrap_or_default();

    // Locate nearest star in render coordinates for illuminating outer cooling silicate smoke
    let star_pos = body_q
        .iter()
        .find(|(_, _, b, _)| b.body_type.is_star_or_remnant())
        .map_or(Vec3::ZERO, |(tf, _, _, _)| tf.translation);

    let active_impacts = collect_active_impacts(&pool, &body_q, origin);

    tracker
        .spawned_impacts
        .retain(|ent| active_impacts.contains_key(ent));

    // 1. Step tumbling 3D Voronoi collision shards & cool their blackbody magma cracks
    let mut live_shard_count = step_active_fractured_shards(
        &mut commands,
        dt,
        &active_impacts,
        &body_q,
        &mut shard_q,
        &mut std_materials,
    );

    // 2. Update or despawn active volumetric synestia silicate-vapor veils
    let mut existing_veils: FxHashSet<Entity> = FxHashSet::default();
    for (ent, veil, mut tf, mat_handle) in veil_q.iter_mut() {
        let Some(&state) = active_impacts.get(&veil.primary_entity) else {
            if let Ok(mut cmd) = commands.get_entity(ent) {
                cmd.try_despawn();
            }
            continue;
        };
        existing_veils.insert(veil.primary_entity);
        let star_dir = (star_pos - state.center).normalize_or(Vec3::X);
        let (outer_r, uniforms) = build_synestia_veil_uniforms(
            state.timer,
            state.max_timer,
            state.center,
            state.host_r,
            star_dir,
            state.spin_axis,
            elapsed,
        );
        tf.translation = state.center;
        tf.scale = Vec3::splat(outer_r);
        if let Some(mut mat) = synestia_materials.get_mut(&mat_handle.0) {
            mat.uniforms = uniforms;
        }
    }

    // 3. Spawn new fractured shard bursts & volumetric synestia veils for newly active impacts
    for (&primary_ent, &state) in &active_impacts {
        if tracker.spawned_impacts.insert(primary_ent) {
            spawn_fractured_shard_burst(
                &mut commands,
                &assets,
                &mut std_materials,
                primary_ent,
                state.max_timer,
                state.impact_dir,
                state.center,
                state.host_r,
                live_shard_count,
            );
            live_shard_count += SHARDS_PER_IMPACT;
        }
        if state.spawn_synestia && !existing_veils.contains(&primary_ent) {
            let star_dir = (star_pos - state.center).normalize_or(Vec3::X);
            let (outer_r, uniforms) = build_synestia_veil_uniforms(
                state.timer,
                state.max_timer,
                state.center,
                state.host_r,
                star_dir,
                state.spin_axis,
                elapsed,
            );
            let mat_handle = synestia_materials.add(SynestiaVeilMaterial { uniforms });
            commands.spawn((
                SynestiaVeilVisual {
                    primary_entity: primary_ent,
                },
                Mesh3d(assets.synestia_sphere_mesh.clone()),
                MeshMaterial3d(mat_handle),
                Transform::from_translation(state.center).with_scale(Vec3::splat(outer_r)),
                NotShadowCaster,
                NotShadowReceiver,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_voronoi_fractured_shard_mesh_is_valid_and_faceted() {
        for seed in [101_u32, 217, 389, 547] {
            let mesh = generate_voronoi_fractured_shard_mesh(seed, Vec3::new(1.3, 0.6, 0.9));
            let positions = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .and_then(|a| a.as_float3())
                .expect("shard mesh must have positions");
            let normals = mesh
                .attribute(Mesh::ATTRIBUTE_NORMAL)
                .and_then(|a| a.as_float3())
                .expect("shard mesh must have normals");
            assert!(
                positions.len() >= 60,
                "shard mesh must contain faceted triangles"
            );
            assert_eq!(positions.len(), normals.len());
            for (&p, &n) in positions.iter().zip(normals.iter()) {
                assert!(p[0].is_finite() && p[1].is_finite() && p[2].is_finite());
                let n_len = Vec3::from_array(n).length();
                assert!((n_len - 1.0).abs() < 1e-3, "normal must be unit length");
            }
        }
    }

    #[test]
    fn test_shard_blackbody_cooling_decays_monotonically() {
        let t0 = compute_shard_blackbody_temp_k(3800.0, 0.0, 1.5);
        let t1 = compute_shard_blackbody_temp_k(3800.0, 2.0, 1.5);
        let t2 = compute_shard_blackbody_temp_k(3800.0, 10.0, 1.5);
        assert!((t0 - 3800.0).abs() < 1e-3);
        assert!(
            t1 < t0 && t2 < t1,
            "Radiative cooling must decrease temperature monotonically"
        );

        let hot_glow = shard_temp_to_emissive_rgba(3800.0);
        let cool_glow = shard_temp_to_emissive_rgba(1200.0);
        let cold_glow = shard_temp_to_emissive_rgba(600.0);
        assert!(hot_glow.red > cool_glow.red);
        assert_eq!(cold_glow, LinearRgba::BLACK);
    }
}
