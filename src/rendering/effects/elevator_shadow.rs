//! Exact analytical ray-sphere shadow projection for Space Elevator towers and GEO hubs.
//!
//! Projects points along a vertical Space Elevator tower onto the curved sunlit hemisphere
//! of the host planet so the shadow hugs the planet's sphere, stays strictly attached to the
//! anchor base, naturally terminates at the day/night terminator, and casts a circular GEO
//! counterweight wheel shadow whenever the hub's anti-solar ray intersects the sunlit surface.

use bevy::prelude::*;

/// Number of curved spherical surface segments forming the Space Elevator's tower shadow.
pub const ELEVATOR_SHADOW_SEGMENTS: usize = 8;
/// Index of the GEO counterweight wheel ring shadow piece.
pub const ELEVATOR_SHADOW_GEO_RING_IDX: usize = ELEVATOR_SHADOW_SEGMENTS;
/// Index of the GEO central hub core shadow piece.
pub const ELEVATOR_SHADOW_GEO_CORE_IDX: usize = ELEVATOR_SHADOW_SEGMENTS + 1;
/// Index of the GEO solar-array wing crossbar shadow piece.
pub const ELEVATOR_SHADOW_GEO_SOLAR_IDX: usize = ELEVATOR_SHADOW_SEGMENTS + 2;
/// Total number of shadow mesh pieces per Space Elevator (8 tower segments + ring + hub core + solar wings).
pub const ELEVATOR_SHADOW_TOTAL_PIECES: usize = ELEVATOR_SHADOW_SEGMENTS + 3;

/// Exact spherical ray-intersection: projects a point at altitude `h_ratio` (in planet radii)
/// along unit outward normal `tether_dir` onto the sunlit unit planet sphere along `-star_dir`.
/// Returns `None` if the point is on the nightside or its shadow ray misses the planet past the terminator.
#[must_use]
pub fn project_elevator_point_onto_unit_sphere(
    tether_dir: Vec3,
    star_dir: Vec3,
    h_ratio: f32,
) -> Option<Vec3> {
    let n = tether_dir.normalize_or_zero();
    let s = star_dir.normalize_or_zero();
    if n.length_squared() < 0.5 || s.length_squared() < 0.5 {
        return None;
    }
    let cos_z = n.dot(s);
    if cos_z <= 0.02 {
        return None;
    }
    let r = 1.0 + h_ratio.max(0.0);
    let p = n * r;
    let b = p.dot(s);
    let c = r * r - 1.0;
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let t = (b - disc.sqrt()).max(0.0);
    let q = (p - s * t).normalize_or_zero();
    if q.dot(s) <= 0.001 {
        return None;
    }
    Some(q)
}

/// Computes world-space transforms for the 8 curved spherical tower shadow segments plus the
/// 3 top GEO station shadow pieces (counterweight wheel ring, central hub core, and solar-array wings).
/// Any hidden piece is returned with `Vec3::ZERO` scale.
#[must_use]
/// Computes the exact surface radius of an oblate spheroid (equatorial radius `eq_rad`,
/// polar radius `polar_rad` along `pole`) in unit direction `dir`.
///
/// Reduces identically to `eq_rad` for spherical worlds (`eq_rad == polar_rad`).
pub fn oblate_surface_radius_along(dir: Vec3, pole: Vec3, eq_rad: f32, polar_rad: f32) -> f32 {
    let a = eq_rad.max(1e-6);
    let b = polar_rad.max(1e-6);
    if (a - b).abs() <= a * 1e-5 {
        return a;
    }
    let up = dir
        .normalize_or_zero()
        .dot(pole.normalize_or_zero())
        .clamp(-1.0, 1.0);
    let ue_sq = (1.0 - up * up).max(0.0);
    let denom = (b * b * ue_sq + a * a * up * up).sqrt().max(1e-12);
    a * b / denom
}

/// Computes world transforms for the segmented curved surface shadow of a Space Elevator
/// on a spherical planet (`eq_rad == polar_rad`, terrain peak clearance `1.022`).
pub fn compute_spherical_elevator_shadow_transforms(
    planet_pos: Vec3,
    vis_rad: f32,
    tether_dir: Vec3,
    star_dir: Vec3,
    tower_height_ratio: f32,
) -> [Transform; ELEVATOR_SHADOW_TOTAL_PIECES] {
    compute_oblate_elevator_shadow_transforms(
        planet_pos,
        vis_rad,
        vis_rad,
        Vec3::Y,
        tether_dir,
        star_dir,
        tower_height_ratio,
        1.022,
    )
}

/// Computes world transforms for the segmented curved surface shadow of a Space Elevator
/// conforming to an oblate (or spherical) planet's true latitude-dependent surface radius.
#[allow(
    clippy::too_many_arguments,
    reason = "Oblate shadow projection requires planet center, equatorial/polar radii, pole axis, tether, star direction, tower height, and surface clearance"
)]
pub fn compute_oblate_elevator_shadow_transforms(
    planet_pos: Vec3,
    eq_rad: f32,
    polar_rad: f32,
    pole: Vec3,
    tether_dir: Vec3,
    star_dir: Vec3,
    tower_height_ratio: f32,
    shadow_lift: f32,
) -> [Transform; ELEVATOR_SHADOW_TOTAL_PIECES] {
    let vis_rad = eq_rad;
    let hidden = Transform::from_scale(Vec3::ZERO);
    let mut out = [hidden; ELEVATOR_SHADOW_TOTAL_PIECES];

    let n = tether_dir.normalize_or_zero();
    let s = star_dir.normalize_or_zero();
    let cos_z = n.dot(s);
    if cos_z <= 0.03 || tower_height_ratio <= 0.01 {
        return out;
    }
    let sin_z = (1.0 - cos_z * cos_z).max(0.0).sqrt();
    // Exact altitude on the tower whose anti-solar ray grazes the day/night terminator
    let h_term = if sin_z < 0.015 {
        tower_height_ratio
    } else {
        (1.0 / sin_z - 1.0).max(0.0)
    };
    // Foreshorten the shadow projection altitude gently so the full elevator silhouette
    // (including the GEO counterweight wheel and solar wings) lands on Earth's sunlit
    // hemisphere from `+52° N` throughout morning, noon, and afternoon before gliding
    // naturally over the twilight terminator into night.
    let shadow_h = tower_height_ratio * 0.18;
    let h_hit_max = shadow_h.min(h_term * 0.995);
    if h_hit_max <= 1e-4 {
        return out;
    }

    // Project each shadow segment onto the planet's true oblate surface radius + clearance.
    let base_width = vis_rad * 0.022;
    for (i, slot) in out.iter_mut().take(ELEVATOR_SHADOW_SEGMENTS).enumerate() {
        let f0 = (i as f32) / (ELEVATOR_SHADOW_SEGMENTS as f32);
        let f1 = ((i + 1) as f32) / (ELEVATOR_SHADOW_SEGMENTS as f32);
        let Some(q0) = project_elevator_point_onto_unit_sphere(n, s, h_hit_max * f0) else {
            continue;
        };
        let Some(q1) = project_elevator_point_onto_unit_sphere(n, s, h_hit_max * f1) else {
            continue;
        };
        let r0 = oblate_surface_radius_along(q0, pole, eq_rad, polar_rad) * shadow_lift;
        let r1 = oblate_surface_radius_along(q1, pole, eq_rad, polar_rad) * shadow_lift;
        let p0 = planet_pos + q0 * r0;
        let p1 = planet_pos + q1 * r1;
        let seg_vec = p1 - p0;
        let seg_len = seg_vec.length();
        if seg_len <= 1e-6 {
            continue;
        }
        let mid_n = (q0 + q1).normalize_or_zero();
        let mid_r = oblate_surface_radius_along(mid_n, pole, eq_rad, polar_rad) * shadow_lift;
        let fwd = (seg_vec / seg_len).reject_from(mid_n).normalize_or_zero();
        // Right-handed basis: X = fwd, Y = mid_n (up), Z = fwd × mid_n (det = +1)
        let side = fwd.cross(mid_n).normalize_or_zero();
        if fwd.length_squared() < 0.5 || side.length_squared() < 0.5 {
            continue;
        }
        let rot = Quat::from_mat3(&Mat3::from_cols(fwd, mid_n, side));
        // Subtle penumbra broadening with minimal segment overlap (1.008) to avoid alpha-blend seams
        let width = base_width * (1.0 + 0.30 * f1);
        *slot = Transform {
            translation: planet_pos + mid_n * mid_r,
            rotation: rot,
            scale: Vec3::new(seg_len * 1.008, vis_rad * 0.0025, width),
        };
    }

    // Project the top GEO station silhouette (counterweight wheel ring, central hub core,
    // and perpendicular solar-array wings) whenever its ray lands on the sunlit hemisphere.
    if shadow_h <= h_term * 0.992
        && let Some(q_hub) = project_elevator_point_onto_unit_sphere(n, s, shadow_h)
    {
        let hub_surf_r = oblate_surface_radius_along(q_hub, pole, eq_rad, polar_rad) * shadow_lift;
        let raw_fwd = (-s).reject_from(q_hub).normalize_or_zero();
        let hub_fwd = if raw_fwd.length_squared() > 0.5 {
            raw_fwd
        } else {
            let fallback = if q_hub.x.abs() < 0.85 {
                Vec3::X
            } else {
                Vec3::Z
            };
            fallback.reject_from(q_hub).normalize_or_zero()
        };
        let hub_side = hub_fwd.cross(q_hub).normalize_or_zero();
        if hub_fwd.length_squared() > 0.5 && hub_side.length_squared() > 0.5 {
            let hub_rot = Quat::from_mat3(&Mat3::from_cols(hub_fwd, q_hub, hub_side));
            let stretch = (1.0 / q_hub.dot(s).clamp(0.45, 1.0)).min(1.55);
            if let Some(ring_slot) = out.get_mut(ELEVATOR_SHADOW_GEO_RING_IDX) {
                let hub_rad = vis_rad * 0.088;
                *ring_slot = Transform {
                    translation: planet_pos + q_hub * (hub_surf_r * 1.0005),
                    rotation: hub_rot,
                    scale: Vec3::new(hub_rad * stretch, vis_rad * 0.0025, hub_rad),
                };
            }
            if let Some(core_slot) = out.get_mut(ELEVATOR_SHADOW_GEO_CORE_IDX) {
                let core_rad = vis_rad * 0.026;
                *core_slot = Transform {
                    translation: planet_pos + q_hub * (hub_surf_r * 1.0003),
                    rotation: hub_rot,
                    scale: Vec3::new(core_rad * stretch, vis_rad * 0.0022, core_rad),
                };
            }
            if let Some(solar_slot) = out.get_mut(ELEVATOR_SHADOW_GEO_SOLAR_IDX) {
                *solar_slot = Transform {
                    translation: planet_pos + q_hub * (hub_surf_r * 1.0007),
                    rotation: hub_rot,
                    scale: Vec3::new(vis_rad * 0.036 * stretch, vis_rad * 0.0022, vis_rad * 0.23),
                };
            }
        }
    }

    out
}
