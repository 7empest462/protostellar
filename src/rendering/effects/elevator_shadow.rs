//! Exact analytical ray-sphere shadow projection for Space Elevator towers and GEO hubs.
//!
//! Projects points along a vertical Space Elevator tower onto the curved sunlit hemisphere
//! of the host planet so the shadow hugs the planet's sphere, stays strictly attached to the
//! anchor base, naturally terminates at the day/night terminator, and casts a circular GEO
//! counterweight wheel shadow whenever the hub's anti-solar ray intersects the sunlit surface.

use bevy::prelude::*;

/// Number of curved spherical surface segments forming the Space Elevator's tower shadow.
pub const ELEVATOR_SHADOW_SEGMENTS: usize = 8;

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
    if q.dot(s) <= 0.005 {
        return None;
    }
    Some(q)
}

/// Computes world-space transforms for the 8 curved spherical tower shadow segments
/// plus the 9th GEO counterweight wheel shadow ring (`[Transform; ELEVATOR_SHADOW_SEGMENTS + 1]`).
/// Any hidden segment is returned with `Vec3::ZERO` scale.
#[must_use]
pub fn compute_spherical_elevator_shadow_transforms(
    planet_pos: Vec3,
    vis_rad: f32,
    tether_dir: Vec3,
    star_dir: Vec3,
    tower_height_ratio: f32,
) -> [Transform; ELEVATOR_SHADOW_SEGMENTS + 1] {
    let hidden = Transform::from_scale(Vec3::ZERO);
    let mut out = [hidden; ELEVATOR_SHADOW_SEGMENTS + 1];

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
    let h_hit_max = tower_height_ratio.min(h_term * 0.96);
    if h_hit_max <= 1e-4 {
        return out;
    }

    // Place curved shadow cleanly above max displaced terrain peaks (planet.wesl 0.02 -> 1.020 R_p)
    let surf_r = vis_rad * 1.022;
    let base_width = vis_rad * 0.024;
    for (i, slot) in out.iter_mut().take(ELEVATOR_SHADOW_SEGMENTS).enumerate() {
        let f0 = (i as f32) / (ELEVATOR_SHADOW_SEGMENTS as f32);
        let f1 = ((i + 1) as f32) / (ELEVATOR_SHADOW_SEGMENTS as f32);
        let Some(q0) = project_elevator_point_onto_unit_sphere(n, s, h_hit_max * f0) else {
            continue;
        };
        let Some(q1) = project_elevator_point_onto_unit_sphere(n, s, h_hit_max * f1) else {
            continue;
        };
        let p0 = planet_pos + q0 * surf_r;
        let p1 = planet_pos + q1 * surf_r;
        let seg_vec = p1 - p0;
        let seg_len = seg_vec.length();
        if seg_len <= 1e-6 {
            continue;
        }
        let mid_n = (q0 + q1).normalize_or_zero();
        let fwd = (seg_vec / seg_len).reject_from(mid_n).normalize_or_zero();
        // Right-handed basis: X = fwd, Y = mid_n (up), Z = fwd × mid_n (det = +1)
        let side = fwd.cross(mid_n).normalize_or_zero();
        if fwd.length_squared() < 0.5 || side.length_squared() < 0.5 {
            continue;
        }
        let rot = Quat::from_mat3(&Mat3::from_cols(fwd, mid_n, side));
        // Gently widen slightly as shadow stretches away from the tower (solar angular penumbra)
        let width = base_width * (1.0 + 0.65 * f1);
        *slot = Transform {
            translation: planet_pos + mid_n * surf_r,
            rotation: rot,
            scale: Vec3::new(seg_len * 1.12, vis_rad * 0.0025, width),
        };
    }

    // If the GEO counterweight wheel's shadow hits Earth's sunlit hemisphere, draw its ring shadow!
    if tower_height_ratio <= h_term * 0.96
        && let Some(q_hub) = project_elevator_point_onto_unit_sphere(n, s, tower_height_ratio)
        && let Some(hub_slot) = out.get_mut(ELEVATOR_SHADOW_SEGMENTS)
    {
        let hub_rad = vis_rad * 0.095;
        let rot = Quat::from_rotation_arc(Vec3::Y, q_hub);
        *hub_slot = Transform {
            translation: planet_pos + q_hub * (surf_r * 1.001),
            rotation: rot,
            scale: Vec3::new(hub_rad, vis_rad * 0.0025, hub_rad),
        };
    }

    out
}
