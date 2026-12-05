//! 3D PBR mesh megastructure visuals for Milestone 16 Orbital Megastructure Upgrades:
//! - **Space Elevator**: Equatorial titanium anchor port, 3D carbon-nanotube core mast with
//!   3 glowing cyan maglev guide rails, periodic stabilizer collars, a LEO transfer ring,
//!   animated 3D climber shuttles, and a monumental rotating GEO counterweight wheel & solar array.
//! - **Ringworld Segments**: 3D golden-emerald curved habitat arcs with raised rim walls and
//!   inner dark-metallic shadow-square panels orbiting Dyson-equipped stars.
//! - **Dyson Power Beaming**: 3D HDR-bloomed collimated laser core + cyan energy sheath cylinder
//!   and glowing thermal receiver torus around the targeted frozen world.

use std::f32::consts::TAU;

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use super::civilizations::CivilizationVisualMarker;
use crate::rendering::origin::RenderOrigin;
use crate::simulation::components::celestial::{
    CelestialBody, CentralStar, Radius, SimPosition, SpinState,
};
use crate::simulation::economy::{DysonPowerBeam, RingworldSegments, SpaceElevator};
use crate::simulation::probes::navigation::compute_planet_spin_frame;
use crate::simulation::resources::{SimTime, SimulationConfig};

/// Root marker for a 3D PBR Space Elevator tower + GEO station hierarchy.
#[derive(Component, Debug, Clone, Copy)]
pub struct SpaceElevatorVisualRoot {
    pub host_entity: Entity,
}

/// Marker for an animated 3D climber shuttle ascending/descending a Space Elevator tether.
#[derive(Component, Debug, Clone, Copy)]
pub struct SpaceElevatorClimber {
    pub phase_offset: f32,
    pub speed: f32,
    pub max_height: f32,
}

/// Marker for the rotating GEO counterweight habitat wheel at the top of a Space Elevator.
#[derive(Component, Debug, Clone, Copy)]
pub struct SpaceElevatorGeoWheel;

/// Root marker for a 3D Ringworld Segments cluster orbiting a star.
#[derive(Component, Debug, Clone, Copy)]
pub struct RingworldVisualRoot {
    pub star_entity: Entity,
    pub built_segments: u8,
}

/// Root marker for a 3D HDR-bloomed collimated Dyson Power Beam cylinder.
#[derive(Component, Debug, Clone, Copy)]
pub struct DysonBeamVisualRoot {
    pub star_entity: Entity,
}

/// Marker for the 3D thermal receiver halo ring around the beamed target planet.
#[derive(Component, Debug, Clone, Copy)]
pub struct DysonBeamHaloVisual {
    pub star_entity: Entity,
}

/// Cached primitive meshes & PBR materials shared across all M16 3D megastructures.
#[derive(Resource, Clone)]
pub struct MegastructureUpgradeAssets {
    pub unit_cyl: Handle<Mesh>,
    pub unit_box: Handle<Mesh>,
    pub torus_thin: Handle<Mesh>,
    pub torus_wheel: Handle<Mesh>,
    pub sphere: Handle<Mesh>,
    pub mat_titanium: Handle<StandardMaterial>,
    pub mat_carbon: Handle<StandardMaterial>,
    pub mat_cyan_rail: Handle<StandardMaterial>,
    pub mat_gold_glow: Handle<StandardMaterial>,
    pub mat_solar: Handle<StandardMaterial>,
    pub mat_ringworld_strip: Handle<StandardMaterial>,
    pub mat_ringworld_rim: Handle<StandardMaterial>,
    pub mat_shadow_square: Handle<StandardMaterial>,
    pub mat_beam_core: Handle<StandardMaterial>,
    pub mat_beam_sheath: Handle<StandardMaterial>,
}

fn ensure_upgrade_assets(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    existing: Option<&MegastructureUpgradeAssets>,
) -> MegastructureUpgradeAssets {
    if let Some(a) = existing {
        return a.clone();
    }
    let assets = MegastructureUpgradeAssets {
        unit_cyl: meshes.add(Cylinder::new(1.0, 1.0)),
        unit_box: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        torus_thin: meshes.add(Torus::new(0.86, 1.0)),
        torus_wheel: meshes.add(Torus::new(0.84, 1.0)),
        sphere: meshes.add(Sphere::new(1.0).mesh().uv(16, 10)),
        mat_titanium: materials.add(StandardMaterial {
            base_color: Color::srgb(0.76, 0.80, 0.86),
            metallic: 0.88,
            perceptual_roughness: 0.28,
            ..default()
        }),
        mat_carbon: materials.add(StandardMaterial {
            base_color: Color::srgb(0.20, 0.24, 0.30),
            metallic: 0.78,
            perceptual_roughness: 0.34,
            ..default()
        }),
        mat_cyan_rail: materials.add(StandardMaterial {
            base_color: Color::srgb(0.45, 0.95, 1.0),
            emissive: LinearRgba::new(1.2, 4.5, 6.2, 1.0),
            unlit: true,
            ..default()
        }),
        mat_gold_glow: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.86, 0.42),
            emissive: LinearRgba::new(5.5, 3.8, 1.0, 1.0),
            unlit: true,
            ..default()
        }),
        mat_solar: materials.add(StandardMaterial {
            base_color: Color::srgb(0.06, 0.16, 0.38),
            metallic: 0.84,
            perceptual_roughness: 0.18,
            ..default()
        }),
        mat_ringworld_strip: materials.add(StandardMaterial {
            base_color: Color::srgb(0.28, 0.88, 0.62),
            emissive: LinearRgba::new(0.45, 2.2, 1.35, 1.0),
            metallic: 0.25,
            perceptual_roughness: 0.40,
            ..default()
        }),
        mat_ringworld_rim: materials.add(StandardMaterial {
            base_color: Color::srgb(0.92, 0.76, 0.34),
            metallic: 0.92,
            perceptual_roughness: 0.22,
            ..default()
        }),
        mat_shadow_square: materials.add(StandardMaterial {
            base_color: Color::srgb(0.14, 0.16, 0.22),
            metallic: 0.85,
            perceptual_roughness: 0.35,
            ..default()
        }),
        mat_beam_core: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.95, 0.72),
            emissive: LinearRgba::new(9.0, 6.5, 2.2, 1.0),
            unlit: true,
            ..default()
        }),
        mat_beam_sheath: materials.add(StandardMaterial {
            base_color: Color::srgba(0.35, 0.90, 1.0, 0.36),
            emissive: LinearRgba::new(1.0, 3.8, 5.5, 1.0),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        }),
    };
    commands.insert_resource(assets.clone());
    assets
}

fn despawn_hierarchy(commands: &mut Commands, root: Entity, children_query: &Query<&Children>) {
    if let Ok(children) = children_query.get(root) {
        for child in children.iter() {
            despawn_hierarchy(commands, child, children_query);
        }
    }
    if let Ok(mut ec) = commands.get_entity(root) {
        ec.despawn();
    }
}

fn spawn_space_elevator_hierarchy(
    commands: &mut Commands,
    host_entity: Entity,
    assets: &MegastructureUpgradeAssets,
    root_tf: Transform,
) -> Entity {
    let tether_h = 1.45_f32;
    commands
        .spawn((
            SpaceElevatorVisualRoot { host_entity },
            CivilizationVisualMarker,
            root_tf,
            Visibility::Visible,
            InheritedVisibility::default(),
        ))
        .with_children(|root| {
            // 1. Equatorial Sea-Port Anchor Platform & 4 Stabilizer Buttress Pylons
            root.spawn((
                Mesh3d(assets.unit_cyl.clone()),
                MeshMaterial3d(assets.mat_titanium.clone()),
                Transform::from_xyz(0.0, 0.008, 0.0).with_scale(Vec3::new(0.068, 0.016, 0.068)),
                NotShadowCaster,
                NotShadowReceiver,
            ));
            root.spawn((
                Mesh3d(assets.torus_thin.clone()),
                MeshMaterial3d(assets.mat_gold_glow.clone()),
                Transform::from_xyz(0.0, 0.016, 0.0).with_scale(Vec3::splat(0.062)),
                NotShadowCaster,
                NotShadowReceiver,
            ));
            for i in 0..4 {
                let a = (i as f32) * TAU * 0.25 + 0.4;
                let rot = Quat::from_rotation_y(a) * Quat::from_rotation_z(0.58);
                root.spawn((
                    Mesh3d(assets.unit_box.clone()),
                    MeshMaterial3d(assets.mat_titanium.clone()),
                    Transform::from_xyz(a.cos() * 0.032, 0.036, a.sin() * 0.032)
                        .with_rotation(rot)
                        .with_scale(Vec3::new(0.010, 0.072, 0.012)),
                    NotShadowCaster,
                    NotShadowReceiver,
                ));
            }

            // 2. Central 3D Carbon-Nanotube Tether Mast + 3 Illuminated Cyan Maglev Guide Rails
            root.spawn((
                Mesh3d(assets.unit_cyl.clone()),
                MeshMaterial3d(assets.mat_carbon.clone()),
                Transform::from_xyz(0.0, tether_h * 0.5, 0.0)
                    .with_scale(Vec3::new(0.0095, tether_h, 0.0095)),
                NotShadowCaster,
                NotShadowReceiver,
            ));
            for r in 0..3 {
                let a = (r as f32) * TAU / 3.0;
                root.spawn((
                    Mesh3d(assets.unit_cyl.clone()),
                    MeshMaterial3d(assets.mat_cyan_rail.clone()),
                    Transform::from_xyz(a.cos() * 0.0145, tether_h * 0.5, a.sin() * 0.0145)
                        .with_scale(Vec3::new(0.0028, tether_h, 0.0028)),
                    NotShadowCaster,
                    NotShadowReceiver,
                ));
            }

            // 3. Illuminated Stabilizer Collar Rings + LEO Orbital Transfer Waystation
            for step in 1..=9 {
                let y = (step as f32) * (tether_h / 10.0);
                let is_leo_hub = step == 2;
                let ring_r = if is_leo_hub { 0.046 } else { 0.022 };
                root.spawn((
                    Mesh3d(assets.torus_thin.clone()),
                    MeshMaterial3d(if is_leo_hub {
                        assets.mat_gold_glow.clone()
                    } else {
                        assets.mat_titanium.clone()
                    }),
                    Transform::from_xyz(0.0, y, 0.0).with_scale(Vec3::splat(ring_r)),
                    NotShadowCaster,
                    NotShadowReceiver,
                ));
                if is_leo_hub {
                    // Twin solar wings on the LEO transfer waystation
                    root.spawn((
                        Mesh3d(assets.unit_box.clone()),
                        MeshMaterial3d(assets.mat_solar.clone()),
                        Transform::from_xyz(0.0, y, 0.0).with_scale(Vec3::new(0.18, 0.004, 0.032)),
                        NotShadowCaster,
                        NotShadowReceiver,
                    ));
                }
            }

            // 4. Two Animated 3D Climber Shuttles
            for (phase, speed) in [(0.0_f32, 0.14_f32), (0.5_f32, 0.11_f32)] {
                root.spawn((
                    SpaceElevatorClimber {
                        phase_offset: phase,
                        speed,
                        max_height: tether_h - 0.12,
                    },
                    Mesh3d(assets.unit_cyl.clone()),
                    MeshMaterial3d(assets.mat_gold_glow.clone()),
                    Transform::from_xyz(0.0, 0.15, 0.0).with_scale(Vec3::new(0.022, 0.038, 0.022)),
                    NotShadowCaster,
                    NotShadowReceiver,
                ));
            }

            // 5. Monumental 3D Geostationary Counterweight & Docking Wheel Hub
            spawn_elevator_geo_hub(root, assets, tether_h);
        })
        .id()
}

fn spawn_elevator_geo_hub(
    root: &mut ChildSpawnerCommands,
    assets: &MegastructureUpgradeAssets,
    tether_h: f32,
) {
    root.spawn((
        Mesh3d(assets.unit_cyl.clone()),
        MeshMaterial3d(assets.mat_titanium.clone()),
        Transform::from_xyz(0.0, tether_h, 0.0).with_scale(Vec3::new(0.044, 0.16, 0.044)),
        NotShadowCaster,
        NotShadowReceiver,
    ));
    root.spawn((
        Mesh3d(assets.unit_box.clone()),
        MeshMaterial3d(assets.mat_solar.clone()),
        Transform::from_xyz(0.0, tether_h + 0.045, 0.0).with_scale(Vec3::new(0.42, 0.006, 0.072)),
        NotShadowCaster,
        NotShadowReceiver,
    ));
    root.spawn((
        Mesh3d(assets.sphere.clone()),
        MeshMaterial3d(assets.mat_gold_glow.clone()),
        Transform::from_xyz(0.0, tether_h + 0.10, 0.0).with_scale(Vec3::splat(0.026)),
        NotShadowCaster,
        NotShadowReceiver,
    ));
    // Rotating O'Neill counterweight docking wheel with radial spokes
    root.spawn((
        SpaceElevatorGeoWheel,
        Transform::from_xyz(0.0, tether_h, 0.0),
        Visibility::Visible,
        InheritedVisibility::default(),
    ))
    .with_children(|wheel| {
        wheel.spawn((
            Mesh3d(assets.torus_wheel.clone()),
            MeshMaterial3d(assets.mat_titanium.clone()),
            Transform::from_scale(Vec3::splat(0.155)),
            NotShadowCaster,
            NotShadowReceiver,
        ));
        wheel.spawn((
            Mesh3d(assets.torus_thin.clone()),
            MeshMaterial3d(assets.mat_cyan_rail.clone()),
            Transform::from_scale(Vec3::splat(0.132)),
            NotShadowCaster,
            NotShadowReceiver,
        ));
        for s in 0..2 {
            let rot = Quat::from_rotation_y((s as f32) * std::f32::consts::FRAC_PI_2);
            wheel.spawn((
                Mesh3d(assets.unit_box.clone()),
                MeshMaterial3d(assets.mat_titanium.clone()),
                Transform::from_rotation(rot).with_scale(Vec3::new(0.28, 0.012, 0.014)),
                NotShadowCaster,
                NotShadowReceiver,
            ));
        }
    });
}

fn spawn_ringworld_hierarchy(
    commands: &mut Commands,
    star_entity: Entity,
    rw: &RingworldSegments,
    assets: &MegastructureUpgradeAssets,
    root_tf: Transform,
) -> Entity {
    let r = rw.orbital_radius_au as f32;
    let shadow_r = r * 0.72;
    let seg_angle = TAU / 12.0;
    let sub_panels = 6usize;
    let panel_arc = (seg_angle * 0.92) / (sub_panels as f32);
    let chord_len = 2.0 * r * (panel_arc * 0.5).sin() * 1.03;
    let strip_h = (r * 0.032).max(0.010);
    let strip_thick = (r * 0.008).max(0.003);

    commands
        .spawn((
            RingworldVisualRoot {
                star_entity,
                built_segments: rw.segment_count,
            },
            CivilizationVisualMarker,
            root_tf,
            Visibility::Visible,
            InheritedVisibility::default(),
        ))
        .with_children(|root| {
            for seg in 0..usize::from(rw.segment_count.min(12)) {
                let a0 = (seg as f32) * seg_angle;
                for p in 0..sub_panels {
                    let th = a0 + ((p as f32) + 0.5) * panel_arc;
                    let pos = Vec3::new(r * th.cos(), 0.0, r * th.sin());
                    let rot = Quat::from_rotation_y(-th);
                    // Sunlit green-emerald habitable interior strip
                    root.spawn((
                        Mesh3d(assets.unit_box.clone()),
                        MeshMaterial3d(assets.mat_ringworld_strip.clone()),
                        Transform::from_translation(pos)
                            .with_rotation(rot)
                            .with_scale(Vec3::new(strip_thick, strip_h, chord_len)),
                        NotShadowCaster,
                        NotShadowReceiver,
                    ));
                    // Upper & lower golden-titanium rim walls
                    for sign in [-1.0_f32, 1.0_f32] {
                        root.spawn((
                            Mesh3d(assets.unit_box.clone()),
                            MeshMaterial3d(assets.mat_ringworld_rim.clone()),
                            Transform::from_translation(pos + Vec3::Y * (sign * strip_h * 0.56))
                                .with_rotation(rot)
                                .with_scale(Vec3::new(
                                    strip_thick * 1.6,
                                    strip_h * 0.16,
                                    chord_len,
                                )),
                            NotShadowCaster,
                            NotShadowReceiver,
                        ));
                    }
                    // Inner dark-metallic shadow-square panel on alternating panels
                    if p % 2 == 0 {
                        let s_pos = Vec3::new(shadow_r * th.cos(), 0.0, shadow_r * th.sin());
                        let s_len = 2.0 * shadow_r * (panel_arc * 0.45).sin();
                        root.spawn((
                            Mesh3d(assets.unit_box.clone()),
                            MeshMaterial3d(assets.mat_shadow_square.clone()),
                            Transform::from_translation(s_pos)
                                .with_rotation(rot)
                                .with_scale(Vec3::new(strip_thick * 0.7, strip_h * 0.78, s_len)),
                            NotShadowCaster,
                            NotShadowReceiver,
                        ));
                    }
                }
            }
        })
        .id()
}

type ElevatorHostQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimPosition,
        &'static Radius,
        &'static CelestialBody,
        Option<&'static SpinState>,
        Option<&'static Transform>,
        &'static SpaceElevator,
    ),
    (
        Without<SpaceElevatorVisualRoot>,
        Without<SpaceElevatorClimber>,
        Without<SpaceElevatorGeoWheel>,
        Without<RingworldVisualRoot>,
        Without<DysonBeamVisualRoot>,
        Without<DysonBeamHaloVisual>,
    ),
>;

type StarUpgradeQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimPosition,
        Option<&'static RingworldSegments>,
        Option<&'static DysonPowerBeam>,
    ),
    With<CentralStar>,
>;

type BeamTargetQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimPosition,
        &'static Radius,
        &'static CelestialBody,
        Option<&'static Transform>,
    ),
    (
        Without<SpaceElevatorVisualRoot>,
        Without<SpaceElevatorClimber>,
        Without<SpaceElevatorGeoWheel>,
        Without<RingworldVisualRoot>,
        Without<DysonBeamVisualRoot>,
        Without<DysonBeamHaloVisual>,
    ),
>;

type ElevVisQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SpaceElevatorVisualRoot,
        &'static mut Transform,
    ),
    (
        Without<SpaceElevatorClimber>,
        Without<SpaceElevatorGeoWheel>,
        Without<RingworldVisualRoot>,
        Without<DysonBeamVisualRoot>,
        Without<DysonBeamHaloVisual>,
    ),
>;

type ClimberVisQuery<'w, 's> = Query<
    'w,
    's,
    (&'static SpaceElevatorClimber, &'static mut Transform),
    (
        Without<SpaceElevatorVisualRoot>,
        Without<SpaceElevatorGeoWheel>,
        Without<RingworldVisualRoot>,
        Without<DysonBeamVisualRoot>,
        Without<DysonBeamHaloVisual>,
    ),
>;

type GeoWheelVisQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut Transform,
    (
        With<SpaceElevatorGeoWheel>,
        Without<SpaceElevatorVisualRoot>,
        Without<SpaceElevatorClimber>,
        Without<RingworldVisualRoot>,
        Without<DysonBeamVisualRoot>,
        Without<DysonBeamHaloVisual>,
    ),
>;

type RingworldVisQuery<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static RingworldVisualRoot, &'static mut Transform),
    (
        Without<SpaceElevatorVisualRoot>,
        Without<SpaceElevatorClimber>,
        Without<SpaceElevatorGeoWheel>,
        Without<DysonBeamVisualRoot>,
        Without<DysonBeamHaloVisual>,
    ),
>;

type BeamVisQuery<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static DysonBeamVisualRoot, &'static mut Transform),
    (
        Without<SpaceElevatorVisualRoot>,
        Without<SpaceElevatorClimber>,
        Without<SpaceElevatorGeoWheel>,
        Without<RingworldVisualRoot>,
        Without<DysonBeamHaloVisual>,
    ),
>;

type HaloVisQuery<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static DysonBeamHaloVisual, &'static mut Transform),
    (
        Without<SpaceElevatorVisualRoot>,
        Without<SpaceElevatorClimber>,
        Without<SpaceElevatorGeoWheel>,
        Without<RingworldVisualRoot>,
        Without<DysonBeamVisualRoot>,
    ),
>;

struct CollectedUpgradeTargets {
    elevators: FxHashMap<Entity, Transform>,
    ringworlds: FxHashMap<Entity, (RingworldSegments, Transform)>,
    beams: FxHashMap<Entity, (Transform, Transform)>,
}

fn collect_upgrade_targets(
    origin: RenderOrigin,
    elapsed: f32,
    elapsed_years: f64,
    config: &SimulationConfig,
    elevators_query: &ElevatorHostQuery<'_, '_>,
    stars_query: &StarUpgradeQuery<'_, '_>,
    targets_query: &BeamTargetQuery<'_, '_>,
) -> CollectedUpgradeTargets {
    let mut elevators = FxHashMap::default();
    for (ent, pos, rad, body, opt_spin, opt_tf, elev) in elevators_query.iter() {
        if elev.completion_fraction <= 0.01 {
            continue;
        }
        let planet_pos = origin.to_render(pos.0);
        let vis_rad = opt_tf
            .map(|tf| tf.scale.x)
            .filter(|&r| r > 1e-7)
            .unwrap_or_else(|| config.calc_visual_radius_for_type(rad.0, body.body_type))
            .max(1e-6);
        let (spin_dir, spin_angle) = compute_planet_spin_frame(opt_spin, elapsed_years);
        let spin_rot = Quat::from_axis_angle(spin_dir.as_vec3(), spin_angle as f32);
        let eq_local = Vec3::new(
            elev.anchor_longitude_rad.cos(),
            0.0,
            elev.anchor_longitude_rad.sin(),
        );
        let tether_dir = (spin_rot * eq_local).normalize_or_zero();
        if tether_dir.length_squared() < 0.5 {
            continue;
        }
        let rot = Quat::from_rotation_arc(Vec3::Y, tether_dir);
        let height_scale = elev.completion_fraction.clamp(0.15, 1.0);
        elevators.insert(
            ent,
            Transform {
                translation: planet_pos + tether_dir * (vis_rad * 0.996),
                rotation: rot,
                scale: Vec3::new(vis_rad, vis_rad * height_scale, vis_rad),
            },
        );
    }

    let mut ringworlds = FxHashMap::default();
    let mut beams = FxHashMap::default();
    for (star_ent, star_pos, opt_rw, opt_beam) in stars_query.iter() {
        let star_world = origin.to_render(star_pos.0);
        if let Some(rw) = opt_rw
            && rw.segment_count > 0
        {
            ringworlds.insert(
                star_ent,
                (
                    *rw,
                    Transform::from_translation(star_world)
                        .with_rotation(Quat::from_rotation_y(elapsed * 0.04)),
                ),
            );
        }
        if let Some(beam) = opt_beam
            && beam.is_active
            && let Some(target_ent) = beam.target_entity
            && let Ok((t_pos, t_rad, t_body, opt_tf)) = targets_query.get(target_ent)
        {
            let target_world = origin.to_render(t_pos.0);
            let delta = target_world - star_world;
            let dist = delta.length();
            if dist > 1e-5 {
                let dir = delta / dist;
                let target_vis_r = opt_tf
                    .map(|tf| tf.scale.x)
                    .filter(|&r| r > 1e-7)
                    .unwrap_or_else(|| {
                        config.calc_visual_radius_for_type(t_rad.0, t_body.body_type)
                    })
                    .max(1e-6);
                let pulse = 0.88 + 0.12 * (elapsed * 7.5).sin();
                let beam_rad = (target_vis_r * 0.24 * pulse).max(4e-4);
                let beam_tf = Transform {
                    translation: star_world + delta * 0.5,
                    rotation: Quat::from_rotation_arc(Vec3::Y, dir),
                    scale: Vec3::new(beam_rad, dist, beam_rad),
                };
                let halo_tf = Transform {
                    translation: target_world,
                    rotation: Quat::from_rotation_arc(Vec3::Y, dir),
                    scale: Vec3::splat(target_vis_r * 1.38 * pulse),
                };
                beams.insert(star_ent, (beam_tf, halo_tf));
            }
        }
    }

    CollectedUpgradeTargets {
        elevators,
        ringworlds,
        beams,
    }
}

fn sync_dyson_beams_and_halos(
    commands: &mut Commands,
    beam_targets: FxHashMap<Entity, (Transform, Transform)>,
    assets: Option<&MegastructureUpgradeAssets>,
    beam_vis_q: &mut BeamVisQuery<'_, '_>,
    halo_vis_q: &mut HaloVisQuery<'_, '_>,
    children_query: &Query<&Children>,
) {
    let mut seen_beams: FxHashSet<Entity> = FxHashSet::default();
    for (vis_ent, root, mut tf) in beam_vis_q.iter_mut() {
        if let Some(&(beam_tf, _)) = beam_targets.get(&root.star_entity) {
            seen_beams.insert(root.star_entity);
            *tf = beam_tf;
        } else {
            despawn_hierarchy(commands, vis_ent, children_query);
        }
    }
    let mut seen_halos: FxHashSet<Entity> = FxHashSet::default();
    for (vis_ent, root, mut tf) in halo_vis_q.iter_mut() {
        if let Some(&(_, halo_tf)) = beam_targets.get(&root.star_entity) {
            seen_halos.insert(root.star_entity);
            *tf = halo_tf;
        } else {
            despawn_hierarchy(commands, vis_ent, children_query);
        }
    }
    if let Some(a) = assets {
        for (star_ent, (beam_tf, halo_tf)) in beam_targets {
            if !seen_beams.contains(&star_ent) {
                commands
                    .spawn((
                        DysonBeamVisualRoot {
                            star_entity: star_ent,
                        },
                        CivilizationVisualMarker,
                        beam_tf,
                        Visibility::Visible,
                        InheritedVisibility::default(),
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Mesh3d(a.unit_cyl.clone()),
                            MeshMaterial3d(a.mat_beam_core.clone()),
                            Transform::from_scale(Vec3::new(0.45, 1.0, 0.45)),
                            NotShadowCaster,
                            NotShadowReceiver,
                        ));
                        b.spawn((
                            Mesh3d(a.unit_cyl.clone()),
                            MeshMaterial3d(a.mat_beam_sheath.clone()),
                            Transform::from_scale(Vec3::ONE),
                            NotShadowCaster,
                            NotShadowReceiver,
                        ));
                    });
            }
            if !seen_halos.contains(&star_ent) {
                commands.spawn((
                    DysonBeamHaloVisual {
                        star_entity: star_ent,
                    },
                    CivilizationVisualMarker,
                    Mesh3d(a.torus_thin.clone()),
                    MeshMaterial3d(a.mat_gold_glow.clone()),
                    halo_tf,
                    NotShadowCaster,
                    NotShadowReceiver,
                ));
            }
        }
    }
}

/// Synchronizes 3D PBR meshes for Space Elevators, Ringworld Segments, and Dyson Power Beams.
#[allow(
    clippy::too_many_arguments,
    reason = "Coordinates 3D PBR mesh spawning, animation, and teardown for Space Elevators, Ringworlds, and Dyson Beams"
)]
pub fn sync_megastructure_upgrades_visuals(
    mut commands: Commands,
    (time, sim_time, config, opt_origin): (
        Res<Time>,
        Option<Res<SimTime>>,
        Res<SimulationConfig>,
        Option<Res<RenderOrigin>>,
    ),
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    opt_assets: Option<Res<MegastructureUpgradeAssets>>,
    elevators_query: ElevatorHostQuery<'_, '_>,
    stars_query: StarUpgradeQuery<'_, '_>,
    targets_query: BeamTargetQuery<'_, '_>,
    mut elev_vis_q: ElevVisQuery<'_, '_>,
    mut climbers_q: ClimberVisQuery<'_, '_>,
    mut wheels_q: GeoWheelVisQuery<'_, '_>,
    mut rw_vis_q: RingworldVisQuery<'_, '_>,
    mut beam_vis_q: BeamVisQuery<'_, '_>,
    mut halo_vis_q: HaloVisQuery<'_, '_>,
    children_query: Query<&Children>,
) {
    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let elapsed = time.elapsed_secs();
    let elapsed_years = sim_time.as_deref().map_or(0.0, |st| st.elapsed_years);

    let targets = collect_upgrade_targets(
        origin,
        elapsed,
        elapsed_years,
        &config,
        &elevators_query,
        &stars_query,
        &targets_query,
    );
    let needs_assets = !targets.elevators.is_empty()
        || !targets.ringworlds.is_empty()
        || !targets.beams.is_empty();
    let assets = if needs_assets {
        Some(ensure_upgrade_assets(
            &mut commands,
            &mut meshes,
            &mut materials,
            opt_assets.as_deref(),
        ))
    } else {
        None
    };

    let mut seen_elev: FxHashSet<Entity> = FxHashSet::default();
    for (vis_ent, root, mut tf) in elev_vis_q.iter_mut() {
        if let Some(&next_tf) = targets.elevators.get(&root.host_entity) {
            seen_elev.insert(root.host_entity);
            *tf = next_tf;
        } else {
            despawn_hierarchy(&mut commands, vis_ent, &children_query);
        }
    }
    if let Some(ref a) = assets {
        for (host_ent, tf) in targets.elevators {
            if !seen_elev.contains(&host_ent) {
                spawn_space_elevator_hierarchy(&mut commands, host_ent, a, tf);
            }
        }
    }

    for (climber, mut tf) in climbers_q.iter_mut() {
        let cycle = (elapsed * climber.speed + climber.phase_offset).fract();
        let ping_pong = if cycle < 0.5 {
            cycle * 2.0
        } else {
            (1.0 - cycle) * 2.0
        };
        tf.translation.y = 0.05 + ping_pong * climber.max_height;
    }
    let wheel_rot = Quat::from_rotation_y(elapsed * 0.85);
    for mut tf in wheels_q.iter_mut() {
        tf.rotation = wheel_rot;
    }

    let mut seen_rw: FxHashSet<Entity> = FxHashSet::default();
    for (vis_ent, root, mut tf) in rw_vis_q.iter_mut() {
        if let Some((rw, next_tf)) = targets.ringworlds.get(&root.star_entity)
            && root.built_segments == rw.segment_count
        {
            seen_rw.insert(root.star_entity);
            *tf = *next_tf;
        } else {
            despawn_hierarchy(&mut commands, vis_ent, &children_query);
        }
    }
    if let Some(ref a) = assets {
        for (star_ent, (rw, tf)) in targets.ringworlds {
            if !seen_rw.contains(&star_ent) {
                spawn_ringworld_hierarchy(&mut commands, star_ent, &rw, a, tf);
            }
        }
    }

    sync_dyson_beams_and_halos(
        &mut commands,
        targets.beams,
        assets.as_ref(),
        &mut beam_vis_q,
        &mut halo_vis_q,
        &children_query,
    );
}
