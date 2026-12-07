//! Volumetric 3D planetary ring ice-boulder particle field.
//!
//! Spawns a zero-churn pool of tumbling 3D ice/silicate boulders that activate
//! when the camera flies close to a ringed planet (or views the rings from a
//! nearby moon). Boulders orbit at differential Keplerian speeds, clear out of
//! the Cassini/Encke divisions and dynamic shepherd-moon gaps, and darken when
//! crossing the host planet's cylindrical nightside shadow.

use std::f32::consts::TAU;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::rendering::bodies::VisualAssets;
use crate::rendering::bodies::VisualBody;
use crate::rendering::bodies::shadows::resolve_effective_ring_ratios_for_body;
use crate::rendering::bodies::view_overrides::stripped_interior_radius_au;
use crate::rendering::camera::PanOrbitCamera;
use crate::simulation::components::*;
use crate::simulation::resources::{PlayerInteractionState, SimTime};

/// Number of reusable 3D ice-boulder entities in the volumetric ring pool.
pub const VOLUMETRIC_RING_PARTICLE_COUNT: usize = 220;

/// Distance from the camera to the ring disk surface (in multiples of `ring_outer_vis`)
/// below which the 3D ice-boulder field resolves. Keeps full-planet views crisp and
/// activates only when skimming or flying into the ring plane.
pub const RING_PARTICLE_ACTIVATION_MULT: f32 = 0.42;

/// Marker and deterministic orbital seed for a pooled 3D ring boulder.
#[derive(Component, Debug, Clone, Copy)]
pub struct VolumetricRingBoulder {
    pub radial_u: f32,
    pub angle_seed: f32,
    pub height_seed: f32,
    pub size_seed: f32,
    pub tumble_axis: Vec3,
    pub tumble_speed: f32,
    /// True for boulders concentrated in the camera-facing ring arc for dense fly-through parallax.
    pub near_camera_sector: bool,
}

/// Persistent local state holding the zero-churn boulder entity pool and shared materials.
#[derive(Default)]
pub struct VolumetricRingParticlePool {
    pub entities: Vec<Entity>,
    pub lit_material: Option<Handle<StandardMaterial>>,
    pub shadow_material: Option<Handle<StandardMaterial>>,
    pub last_ice_fraction: f32,
}

/// Deterministic hash in `[0.0, 1.0)` for boulder seed generation.
#[inline]
fn hash_seed(index: usize, salt: u32) -> f32 {
    let mut x = (index as u32)
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(salt.wrapping_mul(0x85EB_CA6B));
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    (x & 0x00FF_FFFF) as f32 / 16_777_216.0
}

/// Returns `true` if a normalized radial ring coordinate `u` (`0.0..=1.0`) falls
/// inside a major static division (Cassini, Encke, Roche) or any active dynamic
/// shepherd-moon / 2:1 Lindblad resonance gap.
#[must_use]
pub fn is_ring_boulder_in_gap(u: f32, gap_radii: [f32; 4], gap_widths: [f32; 4]) -> bool {
    // Major static ring divisions matching planetary_rings.wesl
    if (0.640..=0.715).contains(&u) || (0.864..=0.879).contains(&u) || (0.935..=0.974).contains(&u)
    {
        return true;
    }
    for (center, half_width) in gap_radii.into_iter().zip(gap_widths) {
        if center > 0.02 && center < 0.98 && half_width > 0.001 && (u - center).abs() < half_width {
            return true;
        }
    }
    false
}

/// Computes unwrapped differential Keplerian orbital angle (`Omega(r) ~ r^(-3/2)`)
/// for a ring boulder at normalized radial position `u` and visual time `elapsed_secs`.
#[must_use]
pub fn compute_ring_boulder_orbit_angle_unwrapped(
    angle_seed: f32,
    u: f32,
    elapsed_secs: f32,
) -> f32 {
    let r_norm = (1.25 + u.clamp(0.0, 1.0) * 1.10).max(0.5);
    let omega = 0.28 / (r_norm * r_norm.sqrt());
    angle_seed + elapsed_secs * omega
}

/// Computes differential Keplerian orbital angle (`Omega(r) ~ r^(-3/2)`) for a
/// ring boulder at normalized radial position `u` and visual time `elapsed_secs`.
#[must_use]
pub fn compute_ring_boulder_orbit_angle(angle_seed: f32, u: f32, elapsed_secs: f32) -> f32 {
    compute_ring_boulder_orbit_angle_unwrapped(angle_seed, u, elapsed_secs).rem_euclid(TAU)
}

/// Computes the planet-local cylindrical shadow illumination factor `[0.06, 1.0]`
/// for a boulder at `local_pos` relative to a host planet of radius `planet_radius_local`.
#[must_use]
pub fn compute_ring_boulder_shadow_factor(
    local_pos: Vec3,
    star_dir_local: Vec3,
    planet_radius_local: f32,
) -> f32 {
    let dir = star_dir_local.normalize_or_zero();
    if dir.length_squared() < 0.01 || planet_radius_local <= 1e-6 {
        return 1.0;
    }
    let s_closest = -local_pos.dot(dir);
    if s_closest <= 0.0 {
        return 1.0;
    }
    let closest_pt = local_pos + dir * s_closest;
    let d_closest = closest_pt.length();
    let penumbra = (planet_radius_local * 0.04).max(1e-4);
    let umbra_r = (planet_radius_local - penumbra).max(0.0);
    let t = ((d_closest - umbra_r) / (2.0 * penumbra)).clamp(0.0, 1.0);
    let smooth = t * t * (3.0 - 2.0 * t);
    0.06 + 0.94 * smooth
}

/// Computes the planet-local 3D position of a ring boulder from cylindrical coordinates.
#[must_use]
pub fn compute_ring_boulder_local_pos(
    u: f32,
    theta: f32,
    height_seed: f32,
    inner_vis: f32,
    outer_vis: f32,
) -> Vec3 {
    let r = inner_vis + u.clamp(0.0, 1.0) * (outer_vis - inner_vis).max(0.0);
    // Slightly thicker vertical dispersion in the dusty C-ring and braided F-ring
    let thickness_mult = if (0.24..=0.935).contains(&u) {
        0.0065
    } else {
        0.012
    };
    let y = height_seed * outer_vis * thickness_mult;
    Vec3::new(r * theta.cos(), y, r * theta.sin())
}

fn ensure_boulder_pool(
    commands: &mut Commands,
    pool: &mut VolumetricRingParticlePool,
    visual_assets: &VisualAssets,
    materials: &mut Assets<StandardMaterial>,
) {
    if !pool.entities.is_empty() {
        return;
    }
    let lit_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.88, 0.80),
        perceptual_roughness: 0.72,
        metallic: 0.04,
        ..default()
    });
    let shadow_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.07, 0.07, 0.09),
        perceptual_roughness: 0.92,
        metallic: 0.0,
        ..default()
    });
    pool.lit_material = Some(lit_mat.clone());
    pool.shadow_material = Some(shadow_mat);
    pool.last_ice_fraction = -1.0;

    let mesh_choices = [
        visual_assets.asteroid_potato_mesh.clone(),
        visual_assets.asteroid_rubble_mesh.clone(),
        visual_assets.asteroid_faceted_shard_mesh.clone(),
        visual_assets.asteroid_cratered_spheroid_mesh.clone(),
    ];

    pool.entities.reserve(VOLUMETRIC_RING_PARTICLE_COUNT);
    for i in 0..VOLUMETRIC_RING_PARTICLE_COUNT {
        // Bias slightly toward the dense luminous B-ring and A-ring while populating C and F
        let raw_u = hash_seed(i, 1);
        let radial_u = 0.03 + raw_u * 0.96;
        let angle_seed = hash_seed(i, 2) * TAU;
        let height_seed = hash_seed(i, 3) * 2.0 - 1.0;
        let size_seed = 0.25 + hash_seed(i, 4).powi(3) * 1.10;
        let axis = Vec3::new(
            hash_seed(i, 5) * 2.0 - 1.0,
            hash_seed(i, 6) * 2.0 - 1.0,
            hash_seed(i, 7) * 2.0 - 1.0,
        )
        .normalize_or_zero();
        let tumble_axis = if axis.length_squared() < 0.01 {
            Vec3::Y
        } else {
            axis
        };
        let tumble_speed = 0.25 + hash_seed(i, 8) * 1.15;
        let near_camera_sector = i < (VOLUMETRIC_RING_PARTICLE_COUNT * 60 / 100);
        let mesh = mesh_choices
            .get(i % mesh_choices.len())
            .cloned()
            .unwrap_or_else(|| visual_assets.asteroid_potato_mesh.clone());

        let entity = commands
            .spawn((
                VolumetricRingBoulder {
                    radial_u,
                    angle_seed,
                    height_seed,
                    size_seed,
                    tumble_axis,
                    tumble_speed,
                    near_camera_sector,
                },
                Mesh3d(mesh),
                MeshMaterial3d(lit_mat.clone()),
                Transform::default(),
                Visibility::Hidden,
                NotShadowCaster,
            ))
            .id();
        pool.entities.push(entity);
    }
}

struct ActiveRingHost {
    transform: Transform,
    planet_vis_r: f32,
    inner_vis: f32,
    outer_vis: f32,
    ice_fraction: f32,
    gap_radii: [f32; 4],
    gap_widths: [f32; 4],
    proximity_alpha: f32,
}

type RingHostQueryItem<'a> = (
    &'a CelestialBody,
    &'a PlanetaryRingSystem,
    &'a Radius,
    &'a Transform,
    Option<&'a Mass>,
    Option<&'a Composition>,
    Option<&'a InternalDifferentiation>,
);

fn find_closest_ring_host(
    cam_pos: Vec3,
    surface_horizon_mode: bool,
    show_atmospheres: bool,
    ring_hosts: &Query<RingHostQueryItem, (With<VisualBody>, Without<VolumetricRingBoulder>)>,
) -> Option<ActiveRingHost> {
    let mut best: Option<(f32, ActiveRingHost)> = None;
    for (body, ring_sys, radius, tf, opt_mass, opt_comp, opt_diff) in ring_hosts.iter() {
        if body.body_type.is_star_or_remnant() || ring_sys.optical_depth < 0.05 {
            continue;
        }
        let planet_vis_r = tf.scale.x.max(1e-6);
        let stripped_r = if !show_atmospheres && let (Some(mass), Some(comp)) = (opt_mass, opt_comp)
        {
            stripped_interior_radius_au(mass.0, radius.0, body.body_type, comp, opt_diff)
        } else {
            radius.0
        };
        let core_ratio_inv = if stripped_r > 1e-12 && stripped_r < radius.0 * 0.999 {
            (radius.0 / stripped_r) as f32
        } else {
            1.0
        };
        let (inner_ratio, outer_ratio) =
            resolve_effective_ring_ratios_for_body(ring_sys, radius.0, &body.name);
        let inner_vis = planet_vis_r * inner_ratio * core_ratio_inv;
        let outer_vis = planet_vis_r * outer_ratio * core_ratio_inv;
        let cam_local = tf.rotation.inverse() * (cam_pos - tf.translation);
        let cam_r = cam_local.x.hypot(cam_local.z);
        let radial_gap = (cam_r - cam_r.clamp(inner_vis, outer_vis)).abs();
        let dist_to_ring = radial_gap.hypot(cam_local.y);
        let fade_hi = if surface_horizon_mode {
            RING_PARTICLE_ACTIVATION_MULT * 1.35
        } else {
            RING_PARTICLE_ACTIVATION_MULT
        };
        let ratio = dist_to_ring / outer_vis.max(1e-6);
        if ratio > fade_hi {
            continue;
        }
        let fade_lo = fade_hi * 0.38;
        let t = ((fade_hi - ratio) / (fade_hi - fade_lo).max(0.05)).clamp(0.0, 1.0);
        let proximity_alpha = t * t * (3.0 - 2.0 * t);

        if best.as_ref().is_none_or(|(d, _)| dist_to_ring < *d) {
            best = Some((
                dist_to_ring,
                ActiveRingHost {
                    transform: *tf,
                    planet_vis_r,
                    inner_vis,
                    outer_vis,
                    ice_fraction: ring_sys.ice_fraction,
                    gap_radii: ring_sys.shepherd_gap_radii_norm,
                    gap_widths: ring_sys.shepherd_gap_widths_norm,
                    proximity_alpha,
                },
            ));
        }
    }
    best.map(|(_, host)| host)
}

fn find_nearest_star_local_dir(
    host_tf: &Transform,
    stars_query: &Query<
        (&Transform, &CelestialBody),
        (With<VisualBody>, Without<VolumetricRingBoulder>),
    >,
) -> Vec3 {
    let mut star_world = Vec3::ZERO;
    let mut min_star_d2 = f32::MAX;
    for (s_tf, s_body) in stars_query.iter() {
        if s_body.body_type.is_star_or_remnant() {
            let d2 = s_tf.translation.distance_squared(host_tf.translation);
            if d2 < min_star_d2 {
                min_star_d2 = d2;
                star_world = s_tf.translation;
            }
        }
    }
    let inv_rot = host_tf.rotation.inverse();
    let star_dir_world = (star_world - host_tf.translation).normalize_or_zero();
    if star_dir_world.length_squared() < 0.01 {
        Vec3::Y
    } else {
        (inv_rot * star_dir_world).normalize_or_zero()
    }
}

/// Synchronizes the pooled 3D volumetric ice-boulder field around the nearest ringed planet.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Volumetric ring boulder sync reads camera, star, ring hosts, and pooled boulder transforms"
)]
pub fn sync_volumetric_ring_particles(
    mut commands: Commands,
    mut pool: Local<VolumetricRingParticlePool>,
    (time, sim_time, opt_player_state, visual_assets): (
        Res<Time>,
        Option<Res<SimTime>>,
        Option<Res<PlayerInteractionState>>,
        Res<VisualAssets>,
    ),
    mut materials: ResMut<Assets<StandardMaterial>>,
    camera_query: Query<
        (&Transform, Option<&PanOrbitCamera>),
        (With<Camera3d>, Without<VolumetricRingBoulder>),
    >,
    stars_query: Query<
        (&Transform, &CelestialBody),
        (With<VisualBody>, Without<VolumetricRingBoulder>),
    >,
    ring_hosts_query: Query<RingHostQueryItem, (With<VisualBody>, Without<VolumetricRingBoulder>)>,
    mut boulders_query: Query<
        (
            &VolumetricRingBoulder,
            &mut Transform,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        (Without<VisualBody>, Without<Camera3d>),
    >,
) {
    let Some((cam_tf, opt_cam)) = camera_query.iter().next() else {
        return;
    };
    let surface_mode = opt_cam.is_some_and(|c| c.surface_horizon_mode);
    let show_atmospheres = opt_player_state
        .as_deref()
        .is_none_or(PlayerInteractionState::show_atmospheres);
    let Some(host) = find_closest_ring_host(
        cam_tf.translation,
        surface_mode,
        show_atmospheres,
        &ring_hosts_query,
    ) else {
        for (_, _, mut vis, _) in boulders_query.iter_mut() {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
        }
        return;
    };

    ensure_boulder_pool(&mut commands, &mut pool, &visual_assets, &mut materials);
    let (Some(lit_handle), Some(shadow_handle)) =
        (pool.lit_material.clone(), pool.shadow_material.clone())
    else {
        return;
    };

    if (pool.last_ice_fraction - host.ice_fraction).abs() > 0.02 {
        pool.last_ice_fraction = host.ice_fraction;
        if let Some(mut mat) = materials.get_mut(&lit_handle) {
            let ice = host.ice_fraction.clamp(0.0, 1.0);
            mat.base_color = Color::srgb(0.76 + 0.20 * ice, 0.66 + 0.26 * ice, 0.50 + 0.36 * ice);
        }
    }

    let elapsed = sim_time
        .as_deref()
        .map_or_else(|| time.elapsed_secs(), |st| st.visual_time_secs);

    // Find nearest star for cylindrical planet-shadow test
    let inv_rot = host.transform.rotation.inverse();
    let star_dir_local = find_nearest_star_local_dir(&host.transform, &stars_query);

    // Camera azimuth in planet-local equatorial plane for dense near-camera sector clustering
    let cam_local = inv_rot * (cam_tf.translation - host.transform.translation);
    let cam_theta = cam_local.z.atan2(cam_local.x);
    let base_boulder_scale = (host.outer_vis * 0.00055).max(1e-6) * host.proximity_alpha;

    for (boulder, mut tf, mut vis, mut mat_handle) in boulders_query.iter_mut() {
        if host.proximity_alpha <= 0.01
            || is_ring_boulder_in_gap(boulder.radial_u, host.gap_radii, host.gap_widths)
        {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
            continue;
        }

        let unwrapped_theta = compute_ring_boulder_orbit_angle_unwrapped(
            boulder.angle_seed,
            boulder.radial_u,
            elapsed,
        );
        let theta = if boulder.near_camera_sector {
            // Wrap unwrapped Keplerian motion smoothly inside a tight ±0.30 rad arc around the camera
            // without TAU-modulo jump discontinuities inside the camera's field of view.
            let arc_half = 0.30_f32;
            let wrapped = (unwrapped_theta.rem_euclid(arc_half * 2.0)) - arc_half;
            cam_theta + wrapped
        } else {
            unwrapped_theta.rem_euclid(TAU)
        };

        let local_pos = compute_ring_boulder_local_pos(
            boulder.radial_u,
            theta,
            boulder.height_seed,
            host.inner_vis,
            host.outer_vis,
        );
        let world_pos = host.transform.translation + host.transform.rotation * local_pos;
        let shadow =
            compute_ring_boulder_shadow_factor(local_pos, star_dir_local, host.planet_vis_r);

        let target_mat = if shadow < 0.35 {
            &shadow_handle
        } else {
            &lit_handle
        };
        if mat_handle.0 != *target_mat {
            mat_handle.0 = target_mat.clone();
        }

        let spin_angle = elapsed * boulder.tumble_speed + boulder.angle_seed;
        tf.translation = world_pos;
        tf.rotation =
            host.transform.rotation * Quat::from_axis_angle(boulder.tumble_axis, spin_angle);
        tf.scale = Vec3::splat(base_boulder_scale * boulder.size_seed);

        if *vis != Visibility::Visible {
            *vis = Visibility::Visible;
        }
    }
}
