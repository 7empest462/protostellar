use bevy::light::{NotShadowCaster, RectLight};
use bevy::prelude::*;

use crate::rendering::materials::*;
use crate::simulation::components::*;
use crate::simulation::resources::*;

use super::palettes::calc_ring_color;
use super::{VisualAssets, VisualBody};

/// Marker component for an instantiated visual planetary ring entity.
#[derive(Component, Debug, Clone, Copy)]
pub struct VisualRingChild;

struct RingVisualGeometry {
    outer_scale: f32,
    inner_ratio_mesh: f32,
    star_dir_local: Vec3,
    star_dir_world: Vec3,
    planet_radius_ratio: f32,
    planet_oblateness: f32,
    shepherd_gap_radii: Vec4,
    shepherd_gap_widths: Vec4,
    shepherd_moon_azimuths: Vec4,
}

/// Projects orbiting moons into normalized ring radius `u`, Hill-sphere gap half-width, and
/// live orbital azimuth `phi_m` (in radians in the host planet's local equatorial ring frame),
/// merging with any static resonance gap slots in `ring_sys`.
#[must_use]
pub fn compute_live_shepherd_moon_slots(
    ring_sys: &PlanetaryRingSystem,
    planet_pos: Vec3,
    planet_rot: Quat,
    planet_vis_radius: f32,
    ring_outer_scale: f32,
    inner_ratio_mesh: f32,
    planet_mass: f64,
    moons: &[(Vec3, f64)],
) -> (Vec4, Vec4, Vec4) {
    let mut radii = [0.0_f32; 4];
    let mut widths = [0.0_f32; 4];
    let mut azimuths = [999.0_f32; 4];
    let mut count = 0_usize;

    let outer_world_r = (planet_vis_radius * ring_outer_scale * 0.5).max(1e-7);
    let inv_rot = planet_rot.inverse();
    let span = (1.0 - inner_ratio_mesh).max(0.05);

    let mut live_candidates: Vec<(f32, f32, f32, f64)> = Vec::new();
    for &(moon_pos, moon_mass) in moons {
        let local_rel = inv_rot * (moon_pos - planet_pos);
        let r_eq = Vec2::new(local_rel.x, local_rel.z).length();
        let r_norm = r_eq / outer_world_r;
        // Include moons embedded inside or immediately bordering the ring plane
        if r_norm > inner_ratio_mesh * 0.96
            && r_norm < 1.03
            && local_rel.y.abs() < outer_world_r * 0.25
        {
            let u = ((r_norm - inner_ratio_mesh) / span).clamp(0.03, 0.97);
            let mass_ratio = (moon_mass / planet_mass.max(1e-12)).clamp(1e-11, 0.05);
            let hill_frac = (mass_ratio / 3.0).cbrt() as f32;
            let gap_hw = (hill_frac * r_norm * 2.6 / span).clamp(0.0055, 0.042);
            let az = local_rel.z.atan2(local_rel.x);
            live_candidates.push((u, gap_hw, az, moon_mass));
        }
    }
    live_candidates.sort_by(|a, b| b.3.total_cmp(&a.3));

    for (u, hw, az, _) in live_candidates.into_iter().take(4) {
        if let (Some(r_slot), Some(w_slot), Some(a_slot)) = (
            radii.get_mut(count),
            widths.get_mut(count),
            azimuths.get_mut(count),
        ) {
            *r_slot = u;
            *w_slot = hw;
            *a_slot = az;
            count += 1;
        }
    }

    // Fill remaining slots with static Lindblad / shepherd resonance gaps from PlanetaryRingSystem
    for i in 0..4 {
        if count >= 4 {
            break;
        }
        let static_r = ring_sys
            .shepherd_gap_radii_norm
            .get(i)
            .copied()
            .unwrap_or(0.0);
        let static_w = ring_sys
            .shepherd_gap_widths_norm
            .get(i)
            .copied()
            .unwrap_or(0.0);
        if static_r > 0.02 && static_w > 0.001 {
            let overlaps = radii
                .iter()
                .take(count)
                .any(|&r| (r - static_r).abs() < 0.035);
            if !overlaps
                && let (Some(r_slot), Some(w_slot), Some(a_slot)) = (
                    radii.get_mut(count),
                    widths.get_mut(count),
                    azimuths.get_mut(count),
                )
            {
                *r_slot = static_r;
                *w_slot = static_w;
                *a_slot = 999.0;
                count += 1;
            }
        }
    }

    (
        Vec4::from_array(radii),
        Vec4::from_array(widths),
        Vec4::from_array(azimuths),
    )
}

#[allow(clippy::too_many_arguments, reason = "Planetary ring geometry helper")]
fn compute_ring_geometry(
    body: &CelestialBody,
    ring_sys: &PlanetaryRingSystem,
    radius: &Radius,
    opt_mass: Option<&Mass>,
    opt_comp: Option<&Composition>,
    opt_diff: Option<&InternalDifferentiation>,
    show_atmospheres: bool,
    planet_trans: &Transform,
    star_world_pos: Vec3,
) -> RingVisualGeometry {
    let is_star = body.body_type.is_star_or_remnant();
    let stripped_r = if show_atmospheres || is_star {
        radius.0
    } else if let (Some(mass), Some(comp)) = (opt_mass, opt_comp) {
        super::view_overrides::stripped_interior_radius_au(
            mass.0,
            radius.0,
            body.body_type,
            comp,
            opt_diff,
        )
    } else {
        radius.0
    };
    let core_ratio_inv = if !is_star && stripped_r > 1e-12 && stripped_r < radius.0 * 0.999 {
        (radius.0 / stripped_r) as f32
    } else {
        1.0
    };
    let (resolved_inner_ratio, resolved_outer_ratio) =
        super::shadows::resolve_effective_ring_ratios_for_body(ring_sys, radius.0, &body.name);
    let ring_outer_scale = if is_star {
        let vis_r = planet_trans.scale.x.max(1e-9);
        let target_outer_r = if ring_sys.outer_radius_au > 0.0 {
            ring_sys.outer_radius_au
        } else {
            (radius.0 as f32 * 8.0).clamp(2.5, 18.0)
        };
        (target_outer_r / vis_r) * 2.0
    } else {
        resolved_outer_ratio * core_ratio_inv * 2.0
    };

    let star_dir_world = if is_star {
        Vec3::Y
    } else {
        let d = (star_world_pos - planet_trans.translation).normalize_or_zero();
        if d.length_squared() < 0.01 {
            Vec3::Y
        } else {
            d
        }
    };
    let star_dir_local = if is_star {
        Vec3::Y
    } else {
        (planet_trans.rotation.inverse() * star_dir_world).normalize_or_zero()
    };
    let planet_radius_ratio = if is_star {
        (planet_trans.scale.x / (ring_outer_scale * 0.5 * planet_trans.scale.x)).clamp(0.01, 0.25)
    } else {
        1.0 / (ring_outer_scale * 0.5)
    };

    let inner_ratio_mesh = if is_star {
        if ring_sys.outer_radius_au > 0.0 && ring_sys.inner_radius_au > 0.0 {
            (ring_sys.inner_radius_au / ring_sys.outer_radius_au).clamp(planet_radius_ratio, 0.95)
        } else {
            (1.24f32 / 2.35f32).clamp(planet_radius_ratio, 0.95)
        }
    } else {
        (resolved_inner_ratio / resolved_outer_ratio).clamp(planet_radius_ratio * 1.02, 0.95)
    };
    let planet_oblateness = if show_atmospheres
        && !is_star
        && matches!(body.body_type, BodyType::GasGiant | BodyType::IceGiant)
    {
        0.098
    } else {
        0.0
    };

    let (shepherd_gap_radii, shepherd_gap_widths, shepherd_moon_azimuths) = if is_star {
        (Vec4::ZERO, Vec4::ZERO, Vec4::splat(999.0))
    } else {
        (
            Vec4::from_array(ring_sys.shepherd_gap_radii_norm),
            Vec4::from_array(ring_sys.shepherd_gap_widths_norm),
            Vec4::splat(999.0),
        )
    };

    RingVisualGeometry {
        outer_scale: ring_outer_scale,
        inner_ratio_mesh,
        star_dir_local,
        star_dir_world,
        planet_radius_ratio,
        planet_oblateness,
        shepherd_gap_radii,
        shepherd_gap_widths,
        shepherd_moon_azimuths,
    }
}

type RingChildQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static ChildOf,
        &'static mut Transform,
        &'static MeshMaterial3d<RingMaterial>,
    ),
    (With<VisualRingChild>, Without<CelestialBody>),
>;

fn update_existing_ring_children(
    opt_children: Option<&Children>,
    ring_children_query: &mut RingChildQuery,
    ring_materials: &mut Assets<RingMaterial>,
    ring_sys: &PlanetaryRingSystem,
    geom: &RingVisualGeometry,
    elapsed_secs: f32,
) -> bool {
    let mut found = false;
    if let Some(children) = opt_children {
        for child in children.iter() {
            if let Ok((_, _, mut transform, mat_handle)) = ring_children_query.get_mut(child) {
                found = true;
                let target_scale = Vec3::new(geom.outer_scale, 1.0, geom.outer_scale);
                if transform.scale != target_scale {
                    transform.scale = target_scale;
                }
                if transform.rotation != Quat::IDENTITY {
                    transform.rotation = Quat::IDENTITY;
                }

                let target_uniforms = RingUniforms {
                    inner_radius: geom.inner_ratio_mesh,
                    outer_radius: 1.0,
                    optical_depth: ring_sys.optical_depth,
                    ice_fraction: ring_sys.ice_fraction,
                    ring_color: calc_ring_color(ring_sys.ice_fraction),
                    star_dir_local: Vec4::new(
                        geom.star_dir_local.x,
                        geom.star_dir_local.y,
                        geom.star_dir_local.z,
                        geom.planet_radius_ratio,
                    ),
                    shadow_params: Vec4::new(0.005, 0.007, 0.995, elapsed_secs),
                    star_dir_world_and_oblateness: Vec4::new(
                        geom.star_dir_world.x,
                        geom.star_dir_world.y,
                        geom.star_dir_world.z,
                        geom.planet_oblateness,
                    ),
                    shepherd_gap_radii: geom.shepherd_gap_radii,
                    shepherd_gap_widths: geom.shepherd_gap_widths,
                    shepherd_moon_azimuths: geom.shepherd_moon_azimuths,
                };
                if let Some(mat) = ring_materials.get(&mat_handle.0)
                    && mat.uniforms != target_uniforms
                    && let Some(mut mat_mut) = ring_materials.get_mut(&mat_handle.0)
                {
                    mat_mut.uniforms = target_uniforms;
                }
            }
        }
    }
    found
}

fn spawn_planetary_ring_child(
    commands: &mut Commands,
    planet_entity: Entity,
    visual_assets: &VisualAssets,
    ring_materials: &mut Assets<RingMaterial>,
    ring_sys: &PlanetaryRingSystem,
    geom: &RingVisualGeometry,
    elapsed_secs: f32,
) {
    let ring_color = calc_ring_color(ring_sys.ice_fraction);
    let material = ring_materials.add(RingMaterial {
        uniforms: RingUniforms {
            inner_radius: geom.inner_ratio_mesh,
            outer_radius: 1.0,
            optical_depth: ring_sys.optical_depth,
            ice_fraction: ring_sys.ice_fraction,
            ring_color,
            star_dir_local: Vec4::new(
                geom.star_dir_local.x,
                geom.star_dir_local.y,
                geom.star_dir_local.z,
                geom.planet_radius_ratio,
            ),
            shadow_params: Vec4::new(0.005, 0.007, 0.995, elapsed_secs),
            star_dir_world_and_oblateness: Vec4::new(
                geom.star_dir_world.x,
                geom.star_dir_world.y,
                geom.star_dir_world.z,
                geom.planet_oblateness,
            ),
            shepherd_gap_radii: geom.shepherd_gap_radii,
            shepherd_gap_widths: geom.shepherd_gap_widths,
            shepherd_moon_azimuths: geom.shepherd_moon_azimuths,
        },
    });

    if let Ok(mut p_cmd) = commands.get_entity(planet_entity) {
        p_cmd.with_children(|parent| {
            parent.spawn((
                VisualRingChild,
                Mesh3d(visual_assets.ring_mesh.clone()),
                MeshMaterial3d(material),
                Transform::from_scale(Vec3::new(geom.outer_scale, 1.0, geom.outer_scale))
                    .with_rotation(Quat::IDENTITY),
                Visibility::default(),
                NotShadowCaster,
            ));
        });
    }
}

/// Synchronizes 3D planetary ring system meshes, materials, and axial tilt transforms.
#[allow(clippy::type_complexity, reason = "Planetary ring query")]
pub fn sync_planetary_rings(
    mut commands: Commands,
    (time, sim_time, opt_player_state, opt_origin): (
        Res<Time>,
        Option<Res<SimTime>>,
        Option<Res<PlayerInteractionState>>,
        Option<Res<crate::rendering::origin::RenderOrigin>>,
    ),
    _config: Res<SimulationConfig>,
    visual_assets: Res<VisualAssets>,
    mut ring_materials: ResMut<Assets<RingMaterial>>,
    planets_with_rings_query: Query<
        (
            Entity,
            &PlanetaryRingSystem,
            &Radius,
            &CelestialBody,
            &Transform,
            Option<&Mass>,
            Option<&Composition>,
            Option<&SpinState>,
            Option<&InternalDifferentiation>,
            Option<&Children>,
        ),
        With<VisualBody>,
    >,
    stars_query: Query<(&SimPosition, &CelestialBody)>,
    moons_query: Query<
        (&SatelliteOf, &Transform, &Mass),
        (Without<PlanetaryRingSystem>, Without<VisualRingChild>),
    >,
    mut ring_children_query: RingChildQuery,
) {
    let elapsed_secs = sim_time
        .as_deref()
        .map_or_else(|| time.elapsed_secs(), |st| st.visual_time_secs);
    let show_atmospheres = opt_player_state
        .as_deref()
        .is_none_or(PlayerInteractionState::show_atmospheres);
    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let stars: Vec<Vec3> = stars_query
        .iter()
        .filter(|(_, b)| b.body_type.is_star_or_remnant())
        .map(|(pos, _)| origin.to_render(pos.0))
        .collect();

    for (
        planet_entity,
        ring_sys,
        radius,
        body,
        planet_trans,
        opt_mass,
        opt_comp,
        _opt_spin,
        opt_diff,
        opt_children,
    ) in planets_with_rings_query.iter()
    {
        if body.body_type == BodyType::BlackHole {
            if let Some(children) = opt_children {
                for child in children.iter() {
                    if ring_children_query.get(child).is_ok()
                        && let Ok(mut cmd) = commands.get_entity(child)
                    {
                        cmd.try_despawn();
                    }
                }
            }
            continue;
        }

        let star_world_pos = stars
            .iter()
            .copied()
            .filter(|&sp| sp.distance_squared(planet_trans.translation) > 1e-8)
            .min_by(|a, b| {
                a.distance_squared(planet_trans.translation)
                    .total_cmp(&b.distance_squared(planet_trans.translation))
            })
            .unwrap_or(Vec3::ZERO);

        let mut geom = compute_ring_geometry(
            body,
            ring_sys,
            radius,
            opt_mass,
            opt_comp,
            opt_diff,
            show_atmospheres,
            planet_trans,
            star_world_pos,
        );
        if !body.body_type.is_star_or_remnant() {
            let host_moons: Vec<(Vec3, f64)> = moons_query
                .iter()
                .filter(|(sat, _, _)| sat.parent == planet_entity)
                .map(|(_, m_tf, m_mass)| (m_tf.translation, m_mass.0))
                .collect();
            if !host_moons.is_empty() {
                let (r_v, w_v, az_v) = compute_live_shepherd_moon_slots(
                    ring_sys,
                    planet_trans.translation,
                    planet_trans.rotation,
                    planet_trans.scale.x,
                    geom.outer_scale,
                    geom.inner_ratio_mesh,
                    opt_mass.map_or(1e-4, |m| m.0),
                    &host_moons,
                );
                geom.shepherd_gap_radii = r_v;
                geom.shepherd_gap_widths = w_v;
                geom.shepherd_moon_azimuths = az_v;
            }
        }

        let found_child = update_existing_ring_children(
            opt_children,
            &mut ring_children_query,
            &mut ring_materials,
            ring_sys,
            &geom,
            elapsed_secs,
        );

        if !found_child {
            spawn_planetary_ring_child(
                &mut commands,
                planet_entity,
                &visual_assets,
                &mut ring_materials,
                ring_sys,
                &geom,
                elapsed_secs,
            );
        }
    }

    // Despawn orphaned ring meshes whose host lost PlanetaryRingSystem or VisualBody
    for (ring_ent, child_of, _, _) in ring_children_query.iter() {
        if !planets_with_rings_query.contains(child_of.parent())
            && let Ok(mut cmd) = commands.get_entity(ring_ent)
        {
            cmd.try_despawn();
        }
    }
}

/// Marker component for an instantiated visual accretion disk entity attached to a black hole.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct VisualBlackHoleDiskChild;
/// Synchronizes relativistic accretion disks, Keplerian Doppler beaming, and gravitational lensing on black holes.
#[allow(clippy::type_complexity, reason = "Black hole accretion disk query")]
pub fn sync_black_hole_accretion_disks(
    mut commands: Commands,
    sim_time: Option<Res<SimTime>>,
    visual_assets: Option<Res<VisualAssets>>,
    mut disk_materials: ResMut<Assets<BlackHoleDiskMaterial>>,
    camera_query: Query<
        &Transform,
        (
            With<crate::rendering::camera::PanOrbitCamera>,
            Without<VisualBlackHoleDiskChild>,
        ),
    >,
    black_holes_query: Query<
        (
            Entity,
            &Mass,
            &Radius,
            &CelestialBody,
            &Transform,
            Option<&SpinState>,
            Option<&RelativisticJetState>,
            Option<&crate::simulation::relativity::kerr::KerrBlackHole>,
            Option<&BlackHoleStarState>,
            Option<&Children>,
        ),
        (With<VisualBody>, Without<VisualBlackHoleDiskChild>),
    >,
    mut disk_children_query: Query<
        (
            &mut Transform,
            &MeshMaterial3d<BlackHoleDiskMaterial>,
            Option<&mut RectLight>,
        ),
        (
            With<VisualBlackHoleDiskChild>,
            Without<CelestialBody>,
            Without<crate::rendering::camera::PanOrbitCamera>,
        ),
    >,
) {
    let Some(assets) = visual_assets else {
        return;
    };
    let visual_time = sim_time.as_deref().map_or(0.0, |st| st.visual_time_secs);
    let cam_pos = camera_query
        .iter()
        .next()
        .map_or(Vec3::new(0.0, 5.0, 10.0), |t| t.translation);

    for (
        bh_entity,
        mass,
        _radius,
        body,
        bh_trans,
        _opt_spin,
        opt_jet,
        opt_kerr,
        opt_bhs,
        opt_children,
    ) in black_holes_query.iter()
    {
        let is_black_hole = body.body_type == BodyType::BlackHole
            || (body.body_type == BodyType::QuasiStar && opt_bhs.is_some_and(|s| s.is_blown_out));
        if !is_black_hole {
            if let Some(children) = opt_children {
                for child in children.iter() {
                    if disk_children_query.get(child).is_ok()
                        && let Ok(mut c_cmd) = commands.get_entity(child)
                    {
                        c_cmd.try_despawn();
                    }
                }
            }
            continue;
        }

        let (target_transform, uniforms) = calculate_disk_geometry_and_uniforms(
            cam_pos,
            bh_trans,
            mass,
            opt_jet,
            opt_kerr,
            visual_time,
        );

        let mut found_child = false;
        if let Some(children) = opt_children {
            for child in children.iter() {
                if let Ok((mut transform, mat_handle, mut opt_light)) =
                    disk_children_query.get_mut(child)
                {
                    found_child = true;
                    if *transform != target_transform {
                        *transform = target_transform;
                    }
                    if let Some(mat) = disk_materials.get(&mat_handle.0)
                        && mat.uniforms != uniforms
                        && let Some(mut mat_mut) = disk_materials.get_mut(&mat_handle.0)
                    {
                        mat_mut.uniforms = uniforms.clone();
                    }
                    if let Some(ref mut light) = opt_light {
                        let target_range = (target_transform.scale.x * 2.5).max(1.0);
                        let target_width = (target_transform.scale.x * 1.5).max(0.5);
                        let target_height = (target_transform.scale.z * 1.5).max(0.5);
                        if (light.range - target_range).abs() > 1e-4 {
                            light.range = target_range;
                        }
                        if (light.width - target_width).abs() > 1e-4 {
                            light.width = target_width;
                        }
                        if (light.height - target_height).abs() > 1e-4 {
                            light.height = target_height;
                        }
                    }
                }
            }
        }

        if !found_child {
            let material = disk_materials.add(BlackHoleDiskMaterial { uniforms });

            if let Ok(mut bh_cmd) = commands.get_entity(bh_entity) {
                bh_cmd.with_children(|parent| {
                    parent.spawn((
                        VisualBlackHoleDiskChild,
                        Mesh3d(assets.accretion_disk_mesh.clone()),
                        MeshMaterial3d(material),
                        target_transform,
                        NotShadowCaster,
                        RectLight {
                            color: Color::srgb(1.0, 0.78, 0.45),
                            intensity: 25_000.0,
                            range: (target_transform.scale.x * 2.5).max(1.0),
                            width: (target_transform.scale.x * 1.5).max(0.5),
                            height: (target_transform.scale.z * 1.5).max(0.5),
                        },
                    ));
                });
            }
        }
    }
}

fn calculate_disk_geometry_and_uniforms(
    cam_pos: Vec3,
    bh_trans: &Transform,
    mass: &Mass,
    opt_jet: Option<&RelativisticJetState>,
    opt_kerr: Option<&crate::simulation::relativity::kerr::KerrBlackHole>,
    visual_time: f32,
) -> (Transform, BlackHoleDiskUniforms) {
    let disk_scale = 12.0f32;
    let accretion_rate = opt_jet.map_or(1.0, |jet| {
        if jet.is_accreting {
            1.0
        } else {
            (jet.accretion_timer_years / 5.0).clamp(0.4, 1.0)
        }
    });

    let world_spin_axis = opt_kerr.map_or(Vec3::Y, |k| {
        let v = k.spin_axis.as_vec3();
        if v.length_squared() > 0.5 {
            v.normalize()
        } else {
            Vec3::Y
        }
    });
    let spin_axis = (bh_trans.rotation.inverse() * world_spin_axis).normalize_or(Vec3::Y);

    let cam_dir_world = (cam_pos - bh_trans.translation).normalize_or(Vec3::Z);
    let cam_dir_local = (bh_trans.rotation.inverse() * cam_dir_world).normalize_or(Vec3::Z);

    let mut u_right = spin_axis.cross(cam_dir_local);
    if u_right.length_squared() < 1e-6 {
        let fallback = if cam_dir_local.dot(Vec3::X).abs() < 0.9 {
            Vec3::X
        } else {
            Vec3::Y
        };
        u_right = fallback.cross(cam_dir_local).normalize();
    } else {
        u_right = u_right.normalize();
    }

    let z_screen_col = u_right.cross(cam_dir_local).normalize();
    let disk_rotation = Quat::from_mat3(&Mat3::from_cols(u_right, cam_dir_local, z_screen_col));
    let cos_theta = cam_dir_local.dot(spin_axis).clamp(-1.0, 1.0);

    let target_transform = Transform::from_translation(cam_dir_local * 0.001)
        .with_scale(Vec3::new(disk_scale, 1.0, disk_scale))
        .with_rotation(disk_rotation);

    let (inner_radius, schwa_radius, spin_axis_w) = if let Some(kerr) = opt_kerr {
        let a_star = kerr.spin_param as f32;
        let a2 = (a_star * a_star).min(0.9998);
        let r_plus_ratio = f32::midpoint(1.0, (1.0 - a2).max(0.0).sqrt());
        let m = mass.0.max(1.0);
        let r_isco_kerr =
            crate::simulation::relativity::kerr::calculate_kerr_isco_radius(m, kerr.spin_param);
        let r_isco_schwa = crate::simulation::relativity::post_newtonian::calculate_isco_radius(m);
        let isco_ratio = (r_isco_kerr / r_isco_schwa.max(1e-6)) as f32;
        let r_inner = (0.16 * isco_ratio).clamp(0.055 * r_plus_ratio * 1.05, 0.45);
        (r_inner, 0.055 * r_plus_ratio, a_star)
    } else {
        (0.16, 0.055, 0.0)
    };

    let uniforms = BlackHoleDiskUniforms {
        inner_radius,
        outer_radius: 1.0,
        schwa_radius,
        time: visual_time,
        disk_color: Vec4::new(1.0, 0.90, 0.70, 1.0),
        spin_axis: Vec4::new(spin_axis.x, spin_axis.y, spin_axis.z, spin_axis_w),
        cam_dir_local: Vec4::new(cam_dir_local.x, cam_dir_local.y, cam_dir_local.z, cos_theta),
        cam_up_local: Vec4::new(
            z_screen_col.x,
            z_screen_col.y,
            z_screen_col.z,
            accretion_rate,
        ),
    };

    (target_transform, uniforms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_live_shepherd_moon_slots_project_radius_hill_width_and_azimuth() {
        let ring_sys = PlanetaryRingSystem::default();
        // Host planet at origin, vis_radius = 1.0, outer_scale = 4.0 -> outer_world_r = 2.0, inner_ratio_mesh = 0.5
        // Moon at (1.5, 0.0, 0.0) -> r_norm = 0.75 -> u = (0.75 - 0.5) / 0.5 = 0.5, azimuth = 0.0
        let moons = [(Vec3::new(1.5, 0.0, 0.0), 1.0e-10)];
        let (radii, widths, azimuths) = compute_live_shepherd_moon_slots(
            &ring_sys,
            Vec3::ZERO,
            Quat::IDENTITY,
            1.0,
            4.0,
            0.5,
            3.0e-4,
            &moons,
        );
        assert!(
            (radii.x - 0.5).abs() < 1e-4,
            "Expected moon at mid-ring u=0.5, got {}",
            radii.x
        );
        assert!(
            widths.x >= 0.0055 && widths.x <= 0.042,
            "Hill gap width out of bounds: {}",
            widths.x
        );
        assert!(
            azimuths.x.abs() < 1e-4,
            "Expected moon azimuth near 0 rad, got {}",
            azimuths.x
        );
        assert!(
            azimuths.y > 100.0,
            "Unused slot must carry static sentinel azimuth"
        );
    }
}
