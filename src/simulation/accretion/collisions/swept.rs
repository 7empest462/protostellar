//! High-warp curved Keplerian swept-arc closest-approach refinement for collision detection.

use bevy::math::DVec3;

use crate::simulation::components::BodyType;
use crate::utils::constants::G_ASTRO;

use super::types::BodySnapshot;

/// Fast radial-band `(periapsis, apoapsis, orbital_period)` helper for circumstellar orbits.
/// Returns `None` for unbound/near-parabolic orbits (`e >= 0.99` or `a <= 1e-5`).
fn circumstellar_radial_band(
    pos: DVec3,
    vel: DVec3,
    star_mass: f64,
    body_mass: f64,
) -> Option<(f64, f64, f64)> {
    let r = pos.length();
    if r < 1e-5 || star_mass <= 1e-6 {
        return None;
    }
    let mu = G_ASTRO * (star_mass + body_mass.max(0.0));
    let specific_energy = 0.5 * vel.length_squared() - mu / r;
    if specific_energy >= -1e-9 {
        return None;
    }
    let a = -mu / (2.0 * specific_energy);
    if !a.is_finite() || a <= 1e-5 {
        return None;
    }
    let h_vec = pos.cross(vel);
    let e_vec = vel.cross(h_vec) / mu - pos / r;
    let e = e_vec.length();
    if !e.is_finite() || e >= 0.99 {
        return None;
    }
    let period = 2.0 * std::f64::consts::PI * (a * a * a / mu).sqrt();
    Some((a * (1.0 - e), a * (1.0 + e), period))
}

/// Samples backward curved 2-body Keplerian arcs when `dt_yr > max_linear_dt` so crossing
/// orbits at high time warp do not tunnel past each other between collision checks.
#[allow(
    clippy::too_many_arguments,
    reason = "Curved high-warp swept-arc proximity check requires both body states and threshold"
)]
pub(super) fn refine_high_warp_closest_approach(
    b1: &BodySnapshot,
    b2: &BodySnapshot,
    star_mass: f64,
    dt_yr: f64,
    max_linear_dt: f64,
    effective_collision_radius: f64,
    mut min_dist: f64,
    mut r_closest: DVec3,
) -> (f64, DVec3) {
    if min_dist <= effective_collision_radius
        || dt_yr <= max_linear_dt
        || star_mass <= 1e-6
        || b1.is_central
        || b2.is_central
        || b1.satellite_parent.is_some()
        || b2.satellite_parent.is_some()
        || b1.body_type == BodyType::BlackHole
        || b2.body_type == BodyType::BlackHole
    {
        return (min_dist, r_closest);
    }

    let (Some((q1, ap1, p1_yr)), Some((q2, ap2, p2_yr))) = (
        circumstellar_radial_band(b1.pos, b1.vel, star_mass, b1.mass),
        circumstellar_radial_band(b2.pos, b2.vel, star_mass, b2.mass),
    ) else {
        return (min_dist, r_closest);
    };

    // O(1) radial shell rejection for non-crossing orbits (e.g. Earth vs Mars/Jupiter)
    if q1 > ap2 + effective_collision_radius || q2 > ap1 + effective_collision_radius {
        return (min_dist, r_closest);
    }

    let p_inner = p1_yr.min(p2_yr).max(1e-4);
    let cover_dt = dt_yr.min(0.5 * p_inner);
    if cover_dt <= max_linear_dt {
        return (min_dist, r_closest);
    }
    let seg_cap = (0.04 * p_inner).max(max_linear_dt);
    let n_segs = ((cover_dt / seg_cap).ceil() as usize).clamp(2, 16);
    let seg_dt = cover_dt / n_segs as f64;

    let mut pos1 = b1.pos;
    let mut vel1 = b1.vel;
    let mut pos2 = b2.pos;
    let mut vel2 = b2.vel;

    for _ in 0..n_segs {
        let r_end = pos1 - pos2;
        crate::simulation::physics::kepler_drift_body(
            &mut pos1,
            &mut vel1,
            DVec3::ZERO,
            star_mass,
            b1.mass,
            -seg_dt,
        );
        crate::simulation::physics::kepler_drift_body(
            &mut pos2,
            &mut vel2,
            DVec3::ZERO,
            star_mass,
            b2.mass,
            -seg_dt,
        );
        let r_start = pos1 - pos2;
        let seg_vec = r_end - r_start;
        let seg_len_sq = seg_vec.length_squared();
        let s = if seg_len_sq > 1e-18 {
            (-r_start.dot(seg_vec) / seg_len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let r_at_s = r_start + seg_vec * s;
        let d_at_s = r_at_s.length();
        if d_at_s < min_dist {
            min_dist = d_at_s;
            r_closest = r_at_s;
            if min_dist <= effective_collision_radius {
                break;
            }
        }
    }

    (min_dist, r_closest)
}
