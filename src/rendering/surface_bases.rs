//! Procedural 3D modular surface colony bases anchored to the local terrain tangent frame
//! in First-Person Surface & Rover Horizon mode (`Shift-V`).
//!
//! Spawns geodesic biodomes with warm glowing interiors, articulated solar wing arrays,
//! a circular landing pad with perimeter guide lights, a blinking comm tower beacon,
//! and (at Type I+) a central fusion spire — scaling module density with `kardashev_level`.

use std::f32::consts::TAU;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::rendering::camera::PanOrbitCamera;
use crate::rendering::origin::RenderOrigin;
use crate::rendering::surface_camera::compute_surface_tangent_basis;
use crate::rendering::surface_terrain::SurfaceTerrainState;
use crate::simulation::biology::CivilizationState;
use crate::simulation::components::celestial::SpinState;
use crate::simulation::components::{CelestialBody, Radius, SimPosition};
use crate::simulation::probes::navigation::compute_planet_spin_frame;
use crate::simulation::resources::{SimTime, SimulationConfig};

/// Root marker component for an active 3D surface colony outpost cluster.
#[derive(Component, Debug, Clone, Copy)]
pub struct SurfaceColonyBaseRoot;

/// Marker component for a pulsing comm-tower beacon light inside a surface colony base.
#[derive(Component, Debug, Clone, Copy)]
pub struct SurfaceBaseBeacon {
    pub phase_offset: f32,
}

/// Tracks the currently spawned 3D surface colony base in Surface Horizon Mode.
#[derive(Resource, Default, Debug)]
pub struct SurfaceColonyBaseState {
    pub active_host: Option<Entity>,
    pub root_entity: Option<Entity>,
    pub spawned_tier: u8,
    pub anchor_unspun: Vec3,
}

/// Deterministic modular outpost layout derived from a world's `CivilizationState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColonyBaseLayout {
    pub tier: u8,
    pub dome_count: usize,
    pub solar_wing_count: usize,
    pub has_landing_pad: bool,
    pub has_comm_tower: bool,
    pub has_fusion_spire: bool,
}

/// Computes the modular surface colony base layout for a given `kardashev_level`.
#[must_use]
pub fn compute_colony_base_layout(kardashev_level: f32) -> ColonyBaseLayout {
    if kardashev_level >= 1.35 {
        ColonyBaseLayout {
            tier: 3,
            dome_count: 7,
            solar_wing_count: 8,
            has_landing_pad: true,
            has_comm_tower: true,
            has_fusion_spire: true,
        }
    } else if kardashev_level >= 1.00 {
        ColonyBaseLayout {
            tier: 2,
            dome_count: 5,
            solar_wing_count: 6,
            has_landing_pad: true,
            has_comm_tower: true,
            has_fusion_spire: true,
        }
    } else if kardashev_level >= 0.75 {
        ColonyBaseLayout {
            tier: 1,
            dome_count: 3,
            solar_wing_count: 4,
            has_landing_pad: true,
            has_comm_tower: true,
            has_fusion_spire: false,
        }
    } else {
        ColonyBaseLayout {
            tier: 0,
            dome_count: 1,
            solar_wing_count: 2,
            has_landing_pad: true,
            has_comm_tower: true,
            has_fusion_spire: false,
        }
    }
}

/// Computes the local tangent-frame orientation quaternion where `+Y` aligns with
/// the outward surface normal `world_up`, `+X` is local east, and `+Z` is local north
/// referenced to `spin_axis`.
#[must_use]
pub fn compute_base_tangent_rotation_with_axis(world_up: Vec3, spin_axis: Vec3) -> Quat {
    let up = world_up.normalize_or_zero();
    if up.length_squared() < 0.5 {
        return Quat::IDENTITY;
    }
    let pole = if spin_axis.length_squared() > 0.25 {
        spin_axis.normalize_or_zero()
    } else {
        Vec3::Y
    };
    let (east, u, _) = compute_surface_tangent_basis(up, pole);
    let north = east.cross(u).normalize_or_zero();
    Quat::from_mat3(&Mat3::from_cols(east, u, north))
}

/// Computes the local tangent-frame orientation quaternion where `+Y` aligns with
/// the outward surface normal `world_up`, `+X` is local east, and `+Z` is local north.
#[must_use]
pub fn compute_base_tangent_rotation(world_up: Vec3) -> Quat {
    compute_base_tangent_rotation_with_axis(world_up, Vec3::Y)
}

fn despawn_base_root(commands: &mut Commands, root_ent: Entity, children_query: &Query<&Children>) {
    if let Ok(children) = children_query.get(root_ent) {
        for child in children.iter() {
            if let Ok(mut ec) = commands.get_entity(child) {
                ec.try_despawn();
            }
        }
    }
    if let Ok(mut ec) = commands.get_entity(root_ent) {
        ec.try_despawn();
    }
}

struct ColonyBaseMaterials {
    hull: Handle<StandardMaterial>,
    dome_glass: Handle<StandardMaterial>,
    dome_glow: Handle<StandardMaterial>,
    solar_panel: Handle<StandardMaterial>,
    fusion_spire: Handle<StandardMaterial>,
}

fn create_beacon_material(materials: &mut Assets<StandardMaterial>) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.32, 0.18),
        emissive: LinearRgba::new(4.0, 1.1, 0.4, 1.0),
        ..default()
    })
}

fn create_base_materials(
    materials: &mut Assets<StandardMaterial>,
    is_domed_colony: bool,
) -> ColonyBaseMaterials {
    let glow_emissive = if is_domed_colony {
        LinearRgba::new(1.4, 2.1, 2.4, 1.0)
    } else {
        LinearRgba::new(2.4, 1.75, 0.85, 1.0)
    };
    ColonyBaseMaterials {
        hull: materials.add(StandardMaterial {
            base_color: Color::srgb(0.76, 0.78, 0.82),
            metallic: 0.55,
            perceptual_roughness: 0.42,
            ..default()
        }),
        dome_glass: materials.add(StandardMaterial {
            base_color: Color::srgba(0.72, 0.88, 0.98, 0.42),
            alpha_mode: AlphaMode::Blend,
            metallic: 0.12,
            perceptual_roughness: 0.12,
            ..default()
        }),
        dome_glow: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.92, 0.75),
            emissive: glow_emissive,
            perceptual_roughness: 0.35,
            ..default()
        }),
        solar_panel: materials.add(StandardMaterial {
            base_color: Color::srgb(0.08, 0.16, 0.36),
            metallic: 0.72,
            perceptual_roughness: 0.22,
            ..default()
        }),
        fusion_spire: materials.add(StandardMaterial {
            base_color: Color::srgb(0.65, 0.92, 1.0),
            emissive: LinearRgba::new(1.2, 3.2, 4.5, 1.0),
            ..default()
        }),
    }
}

fn spawn_colony_base_cluster(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    layout: ColonyBaseLayout,
    is_domed_colony: bool,
    root_tf: Transform,
) -> Entity {
    let mats = create_base_materials(materials, is_domed_colony);
    let pad_beacon_mats: [Handle<StandardMaterial>; 4] =
        std::array::from_fn(|_| create_beacon_material(materials));
    let comm_beacon_mat = create_beacon_material(materials);
    let dome_mesh = meshes.add(Sphere::new(1.0).mesh().uv(20, 12));
    let cyl_mesh = meshes.add(Cylinder::new(1.0, 1.0));
    let panel_mesh = meshes.add(Cuboid::new(1.0, 0.06, 0.45));
    let beacon_mesh = meshes.add(Sphere::new(0.18).mesh().uv(10, 6));

    commands
        .spawn((
            SurfaceColonyBaseRoot,
            root_tf,
            Visibility::Visible,
            InheritedVisibility::default(),
        ))
        .with_children(|parent| {
            // 1. Central + radial ring of geodesic biodomes with warm glowing interiors
            for i in 0..layout.dome_count {
                let (dx, dz, rad) = if i == 0 {
                    (0.0, 0.0, 1.35)
                } else {
                    let ring_idx = (i - 1) as f32;
                    let ring_total = (layout.dome_count - 1).max(1) as f32;
                    let angle = ring_idx * TAU / ring_total + 0.35;
                    let dist = 3.2 + (i % 2) as f32 * 0.7;
                    (angle.cos() * dist, angle.sin() * dist, 0.88)
                };
                // Pressurized base foundation collar
                parent.spawn((
                    Mesh3d(cyl_mesh.clone()),
                    MeshMaterial3d(mats.hull.clone()),
                    Transform::from_xyz(dx, 0.14, dz).with_scale(Vec3::new(
                        rad * 1.06,
                        0.28,
                        rad * 1.06,
                    )),
                    NotShadowCaster,
                ));
                // Glowing interior habitat core
                parent.spawn((
                    Mesh3d(cyl_mesh.clone()),
                    MeshMaterial3d(mats.dome_glow.clone()),
                    Transform::from_xyz(dx, 0.38, dz).with_scale(Vec3::new(
                        rad * 0.68,
                        0.44,
                        rad * 0.68,
                    )),
                    NotShadowCaster,
                ));
                // Translucent geodesic dome shell
                parent.spawn((
                    Mesh3d(dome_mesh.clone()),
                    MeshMaterial3d(mats.dome_glass.clone()),
                    Transform::from_xyz(dx, 0.26, dz).with_scale(Vec3::new(rad, rad * 0.68, rad)),
                    NotShadowCaster,
                ));
            }

            // 2. Articulated solar wing arrays arranged along the colony flank
            for s in 0..layout.solar_wing_count {
                let side = if s % 2 == 0 { 1.0 } else { -1.0 };
                let row = (s / 2) as f32;
                let sx = -4.2 - row * 1.35;
                let sz = side * (1.8 + row * 0.65);
                // Support mast
                parent.spawn((
                    Mesh3d(cyl_mesh.clone()),
                    MeshMaterial3d(mats.hull.clone()),
                    Transform::from_xyz(sx, 0.42, sz).with_scale(Vec3::new(0.08, 0.84, 0.08)),
                    NotShadowCaster,
                ));
                // Tilted photovoltaic wing
                parent.spawn((
                    Mesh3d(panel_mesh.clone()),
                    MeshMaterial3d(mats.solar_panel.clone()),
                    Transform::from_xyz(sx, 0.86, sz)
                        .with_rotation(Quat::from_rotation_x(0.32))
                        .with_scale(Vec3::new(1.55, 1.0, 1.45)),
                    NotShadowCaster,
                ));
            }

            // 3. Flat circular landing pad with 4 perimeter guide lights
            if layout.has_landing_pad {
                let (px, pz) = (5.0, -2.4);
                parent.spawn((
                    Mesh3d(cyl_mesh.clone()),
                    MeshMaterial3d(mats.hull.clone()),
                    Transform::from_xyz(px, 0.08, pz).with_scale(Vec3::new(1.85, 0.16, 1.85)),
                    NotShadowCaster,
                ));
                for (b, beacon_mat) in pad_beacon_mats.into_iter().enumerate() {
                    let a = (b as f32) * TAU * 0.25;
                    parent.spawn((
                        SurfaceBaseBeacon {
                            phase_offset: (b as f32) * 1.1,
                        },
                        Mesh3d(beacon_mesh.clone()),
                        MeshMaterial3d(beacon_mat),
                        Transform::from_xyz(px + a.cos() * 1.72, 0.24, pz + a.sin() * 1.72)
                            .with_scale(Vec3::splat(0.55)),
                        NotShadowCaster,
                    ));
                }
            }

            // 4. Blinking communications tower beacon
            if layout.has_comm_tower {
                let (tx, tz) = (2.2, 3.6);
                parent.spawn((
                    Mesh3d(cyl_mesh.clone()),
                    MeshMaterial3d(mats.hull.clone()),
                    Transform::from_xyz(tx, 1.9, tz).with_scale(Vec3::new(0.10, 3.8, 0.10)),
                    NotShadowCaster,
                ));
                parent.spawn((
                    SurfaceBaseBeacon { phase_offset: 0.0 },
                    Mesh3d(beacon_mesh.clone()),
                    MeshMaterial3d(comm_beacon_mat),
                    Transform::from_xyz(tx, 3.9, tz),
                    NotShadowCaster,
                ));
            }

            // 5. Type I+ central fusion energy spire
            if layout.has_fusion_spire {
                parent.spawn((
                    Mesh3d(cyl_mesh),
                    MeshMaterial3d(mats.fusion_spire),
                    Transform::from_xyz(0.0, 2.4, 0.0).with_scale(Vec3::new(0.22, 4.6, 0.22)),
                    NotShadowCaster,
                ));
            }
        })
        .id()
}

type BaseWorldQueryItem<'a> = (
    &'a SimPosition,
    &'a Radius,
    &'a CelestialBody,
    Option<&'a SpinState>,
    Option<&'a Transform>,
    Option<&'a CivilizationState>,
);

/// Synchronizes the 3D modular surface colony base when in Surface Horizon Mode (`Shift-V`).
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Surface colony base sync reads camera, terrain state, world transforms, and spawns modular assets"
)]
pub fn sync_surface_colony_bases(
    mut commands: Commands,
    mut base_state: ResMut<SurfaceColonyBaseState>,
    terrain_state: Res<SurfaceTerrainState>,
    (time, sim_time, config, opt_origin): (
        Res<Time>,
        Option<Res<SimTime>>,
        Res<SimulationConfig>,
        Option<Res<RenderOrigin>>,
    ),
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    camera_query: Query<&PanOrbitCamera, With<Camera3d>>,
    worlds_query: Query<
        BaseWorldQueryItem,
        (Without<SurfaceColonyBaseRoot>, Without<SurfaceBaseBeacon>),
    >,
    mut root_tf_query: Query<&mut Transform, With<SurfaceColonyBaseRoot>>,
    beacons_query: Query<(&SurfaceBaseBeacon, &MeshMaterial3d<StandardMaterial>)>,
    children_query: Query<&Children>,
) {
    let surface_active = camera_query.iter().any(|cam| cam.surface_horizon_mode);
    let Some(host_ent) = surface_active
        .then_some(terrain_state.active_host)
        .flatten()
    else {
        if let Some(old_root) = base_state.root_entity.take() {
            despawn_base_root(&mut commands, old_root, &children_query);
        }
        base_state.active_host = None;
        return;
    };

    let Ok((pos, radius, body, opt_spin, opt_world_tf, Some(civ))) = worlds_query.get(host_ent)
    else {
        if let Some(old_root) = base_state.root_entity.take() {
            despawn_base_root(&mut commands, old_root, &children_query);
        }
        base_state.active_host = None;
        return;
    };

    let layout = compute_colony_base_layout(civ.kardashev_level);
    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let elapsed_years = sim_time.as_deref().map_or(0.0, |st| st.elapsed_years);
    let (spin_dir, spin_angle) = compute_planet_spin_frame(opt_spin, elapsed_years);
    let spin_rot = Quat::from_axis_angle(spin_dir.as_vec3(), spin_angle as f32);
    let planet_pos = origin.to_render(pos.0);
    let vis_rad = opt_world_tf
        .map(|tf| tf.scale.x)
        .filter(|&r| r > 1e-8)
        .unwrap_or_else(|| config.calc_visual_radius_for_type(radius.0, body.body_type))
        .max(1e-6);

    let needs_rebuild = base_state.root_entity.is_none()
        || base_state.active_host != Some(host_ent)
        || base_state.spawned_tier != layout.tier;

    if needs_rebuild {
        if let Some(old_root) = base_state.root_entity.take() {
            despawn_base_root(&mut commands, old_root, &children_query);
        }
        // Offset slightly along local east/north from the camera's initial landing normal
        // so the outpost sits prominently on the horizon and can be driven around in Rover mode.
        let center_n = terrain_state.last_unspun_center.normalize_or_zero();
        let safe_n = if center_n.length_squared() < 0.5 {
            Vec3::Y
        } else {
            center_n
        };
        let (east, _, north) = compute_surface_tangent_basis(safe_n, Vec3::Y);
        let anchor_unspun = (safe_n + east * 0.0045 + north * 0.0075).normalize_or_zero();
        let world_up = (spin_rot * anchor_unspun).normalize_or_zero();
        let base_unit_scale = (vis_rad * 0.00055).max(1e-6);
        let spin_pole = spin_dir.as_vec3();
        let root_tf = Transform {
            translation: planet_pos + world_up * (vis_rad * 1.0002),
            rotation: compute_base_tangent_rotation_with_axis(world_up, spin_pole),
            scale: Vec3::splat(base_unit_scale),
        };
        let root_ent = spawn_colony_base_cluster(
            &mut commands,
            &mut meshes,
            &mut materials,
            layout,
            civ.is_domed_colony,
            root_tf,
        );
        base_state.active_host = Some(host_ent);
        base_state.root_entity = Some(root_ent);
        base_state.spawned_tier = layout.tier;
        base_state.anchor_unspun = anchor_unspun;
    } else if let Some(root_ent) = base_state.root_entity {
        let world_up = (spin_rot * base_state.anchor_unspun).normalize_or_zero();
        let base_unit_scale = (vis_rad * 0.00055).max(1e-6);
        let spin_pole = spin_dir.as_vec3();
        if let Ok(mut root_tf) = root_tf_query.get_mut(root_ent) {
            root_tf.translation = planet_pos + world_up * (vis_rad * 1.0002);
            root_tf.rotation = compute_base_tangent_rotation_with_axis(world_up, spin_pole);
            root_tf.scale = Vec3::splat(base_unit_scale);
        }
    }

    // Pulse comm tower and landing pad beacon lights (pauses cleanly when SimTime is paused)
    let elapsed_secs = sim_time
        .as_deref()
        .map_or_else(|| time.elapsed_secs(), |st| st.visual_time_secs);
    for (beacon, mat_handle) in beacons_query.iter() {
        let pulse = 0.35 + 0.65 * (elapsed_secs * 3.4 + beacon.phase_offset).sin().max(0.0);
        let next_emissive = LinearRgba::new(4.5 * pulse, 1.15 * pulse, 0.35 * pulse, 1.0);
        if let Some(mat) = materials.get(&mat_handle.0)
            && (mat.emissive.red - next_emissive.red).abs() > 0.01
            && let Some(mut mat_mut) = materials.get_mut(&mat_handle.0)
        {
            mat_mut.emissive = next_emissive;
        }
    }
}
