//! Real-time planetary ring shadows and moon solar eclipse shadow computations.

use crate::simulation::components::PlanetaryRingSystem;
use bevy::prelude::*;

/// Calculates the planetary shadow factor on a ring fragment (0.0 = full umbra, 1.0 = full sunlight).
pub fn compute_planetary_ring_shadow(
    ring_pos_norm: Vec2,
    star_dir_local: Vec3,
    planet_rad_norm: f32,
) -> f32 {
    let p_ring = Vec3::new(ring_pos_norm.x, 0.0, ring_pos_norm.y);
    let s_closest = -p_ring.dot(star_dir_local);
    if s_closest <= 0.0 {
        return 1.0;
    }
    let p_closest = p_ring + s_closest * star_dir_local;
    let d_closest = p_closest.length();
    let penumbra = 0.022f32;
    let umbra_r = (planet_rad_norm - penumbra).max(0.0);
    let penumbra_r = planet_rad_norm + penumbra;
    if d_closest <= umbra_r {
        0.0
    } else if d_closest >= penumbra_r {
        1.0
    } else {
        let t = (d_closest - umbra_r) / (penumbra_r - umbra_r);
        t * t * (3.0 - 2.0 * t)
    }
}

/// Calculates ring shadow attenuation on a planet surface point (1.0 = unshadowed, 0.0 = total darkness).
pub fn compute_ring_shadow_on_planet(
    surf_norm: Vec3,
    star_dir: Vec3,
    spin_axis: Vec3,
    r_inner: f32,
    r_outer: f32,
    opt_depth: f32,
) -> f32 {
    let n_dot_l = surf_norm.dot(star_dir);
    if n_dot_l <= -0.35 {
        return 1.0;
    }
    let p_sun_facing = if n_dot_l >= 0.0 {
        surf_norm
    } else {
        (surf_norm - n_dot_l * star_dir).normalize_or_zero()
    };
    let l_dot_s = star_dir.dot(spin_axis);
    let p_dot_s = p_sun_facing.dot(spin_axis);
    if l_dot_s.abs() <= 1e-4 {
        return 1.0;
    }
    let t_ring = -p_dot_s / l_dot_s;
    if t_ring <= 0.0 || n_dot_l <= 0.0 {
        return 1.0;
    }
    let p_int = p_sun_facing + t_ring * star_dir;
    let r_int = p_int.length();
    if r_int < r_inner || r_int > r_outer {
        return 1.0;
    }
    let u = ((r_int - r_inner) / (r_outer - r_inner)).clamp(0.0, 1.0);
    let smoothstep = |e0: f32, e1: f32, x: f32| -> f32 {
        let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let c_ring = (0.10 + 0.24 * (u / 0.22).clamp(0.0, 1.0))
        * smoothstep(0.0, 0.035, u)
        * (1.0 - smoothstep(0.195, 0.245, u));
    let b_ring = (0.78 + 0.18 * smoothstep(0.22, 0.38, u))
        * smoothstep(0.195, 0.245, u)
        * (1.0 - smoothstep(0.625, 0.665, u));
    let cassini_floor = 0.08 * smoothstep(0.625, 0.665, u) * (1.0 - smoothstep(0.705, 0.745, u));
    let encke_dip = 1.0 - 0.78 * (-((u - 0.865) / 0.011).powi(2)).exp();
    let a_ring =
        0.74 * encke_dip * smoothstep(0.705, 0.745, u) * (1.0 - smoothstep(0.935, 0.975, u));
    let f_ring = 0.28 * smoothstep(0.935, 0.968, u) * (1.0 - smoothstep(0.968, 1.0, u));
    let ring_density = c_ring + b_ring + cassini_floor + a_ring + f_ring;

    let edge_feather = smoothstep(r_inner, r_inner + 0.035, r_int)
        * (1.0 - smoothstep(r_outer - 0.035, r_outer, r_int));
    let shadow_atten = (ring_density * opt_depth * edge_feather).clamp(0.0, 0.95);
    1.0 - shadow_atten
}

/// Solar angular radius `sin(theta_sun) = R_sun / 1 AU` at 1 AU (`~0.00465047 rad` / `0.2665 deg`).
pub const DEFAULT_SOLAR_SIN_THETA_1AU: f32 = 0.004_650_47;

/// Calculates finite-disc solar eclipse illumination on a normalized target point
/// (`1.0` = full daylight, `1.0 - shadow_depth` = full umbra totality).
///
/// Handles **total** (`moon_rad_norm >= r_sun_proj`), **annular / transit**
/// (`moon_rad_norm < r_sun_proj`, bounded by `(moon_rad_norm / r_sun_proj)^2`),
/// and **partial penumbral** overlap cones at True 1:1 physical scale.
pub fn compute_moon_eclipse_cone_shadow(
    surf_norm: Vec3,
    star_dir: Vec3,
    moon_rel_pos_norm: Vec3,
    moon_rad_norm: f32,
    sin_theta_star: f32,
    shadow_depth: f32,
) -> f32 {
    let v = moon_rel_pos_norm - surf_norm;
    let t_close = v.dot(star_dir);
    if t_close <= 0.0 || moon_rad_norm <= 0.0 {
        return 1.0;
    }
    let sin_theta = if sin_theta_star > 0.0 {
        sin_theta_star.clamp(1e-5, 0.48)
    } else {
        DEFAULT_SOLAR_SIN_THETA_1AU
    };
    let r_sun_proj = (t_close * sin_theta).max(1e-5);
    let r_penumbra = moon_rad_norm + r_sun_proj;
    let d_sq = (v.length_squared() - t_close * t_close).max(0.0);
    if d_sq >= r_penumbra * r_penumbra {
        return 1.0;
    }

    let d_perp = d_sq.sqrt();
    let r_core = (moon_rad_norm - r_sun_proj).abs();
    let max_occ_frac =
        ((moon_rad_norm * moon_rad_norm) / (r_sun_proj * r_sun_proj)).clamp(0.0, 1.0);
    let occ_frac = if d_perp <= r_core {
        max_occ_frac
    } else {
        let u = ((d_perp - r_core) / (r_penumbra - r_core).max(1e-5)).clamp(0.0, 1.0);
        max_occ_frac * (1.0 - u).powf(1.48)
    };
    let depth = shadow_depth.clamp(0.0, 1.0);
    (1.0 - depth * occ_frac).clamp(0.0, 1.0)
}

/// Calculates moon solar eclipse illumination on a planet surface point (1.0 = daylight, 0.04 = total umbra)
/// assuming 1 AU solar angular diameter (`0.533 deg`).
pub fn compute_moon_eclipse_shadow(
    surf_norm: Vec3,
    star_dir: Vec3,
    moon_rel_pos_norm: Vec3,
    moon_rad_norm: f32,
) -> f32 {
    compute_moon_eclipse_cone_shadow(
        surf_norm,
        star_dir,
        moon_rel_pos_norm,
        moon_rad_norm,
        DEFAULT_SOLAR_SIN_THETA_1AU,
        0.96,
    )
}

/// Resolves effective `(inner_ratio, outer_ratio)` in units of host planet radius.
/// Recovers canonical circumplanetary ring proportions (~1.24..2.35 R_p) when a legacy save
/// or rapidly grown gas giant still carries shrunken proto-core ring radii inside the planet.
pub fn resolve_effective_ring_ratios(ring_sys: &PlanetaryRingSystem, radius_au: f64) -> (f32, f32) {
    if ring_sys.outer_radius_au <= 0.0 || radius_au <= 0.0 {
        return (1.24, 2.35);
    }
    let r = radius_au as f32;
    let raw_outer = ring_sys.outer_radius_au / r;
    let raw_inner = ring_sys.inner_radius_au / r;
    if raw_outer < 1.25 {
        let aspect = if raw_inner > 0.0 && raw_outer > raw_inner {
            (raw_outer / raw_inner).clamp(1.75, 2.80)
        } else {
            2.35 / 1.24
        };
        let inner = 1.24;
        let outer = (inner * aspect).clamp(2.25, 2.55);
        (inner, outer)
    } else {
        let outer = raw_outer.clamp(1.35, 12.0);
        let inner = if raw_inner > 0.0 {
            raw_inner.clamp(1.05, (outer - 0.05).max(1.05))
        } else {
            (outer * (1.24 / 2.35)).clamp(1.05, (outer - 0.05).max(1.05))
        };
        (inner, outer)
    }
}

/// Resolves effective `(inner_ratio, outer_ratio)` in units of host planet radius, additionally
/// normalizing canonical Saturn ring systems back to authentic Cassini proportions (`1.24..2.35 R_p`)
/// if a saved state carries shrunken proto-core or ratcheted over-inflated ring radii.
pub fn resolve_effective_ring_ratios_for_body(
    ring_sys: &PlanetaryRingSystem,
    radius_au: f64,
    body_name: &str,
) -> (f32, f32) {
    let (inner, outer) = resolve_effective_ring_ratios(ring_sys, radius_au);
    if crate::game::ui::world_list::contains_ignore_ascii_case(body_name, "saturn")
        && (outer > 2.75 || inner > 1.55)
    {
        return (1.24, 2.35);
    }
    (inner, outer)
}

pub fn compute_ring_shadow_params_for_body(
    opt_rings: Option<&PlanetaryRingSystem>,
    radius_au: f64,
    body_name: &str,
) -> Vec4 {
    if let Some(ring_sys) = opt_rings {
        let (inner_ratio, ring_ratio) =
            resolve_effective_ring_ratios_for_body(ring_sys, radius_au, body_name);
        Vec4::new(inner_ratio, ring_ratio, ring_sys.optical_depth, 1.0)
    } else {
        Vec4::ZERO
    }
}

pub fn compute_ring_shadow_params(opt_rings: Option<&PlanetaryRingSystem>, radius_au: f64) -> Vec4 {
    if let Some(ring_sys) = opt_rings {
        let (inner_ratio, ring_ratio) = resolve_effective_ring_ratios(ring_sys, radius_au);
        Vec4::new(inner_ratio, ring_ratio, ring_sys.optical_depth, 1.0)
    } else {
        Vec4::ZERO
    }
}

/// Computes up to 4 active solar eclipse occluders (or slot-0 night-side parent planetshine)
/// in target-radius-normalized coordinates with physical finite-star angular cone metadata.
///
/// `moons_data[i]` layout:
/// - `x`: active flag (`1.0` active, `0.0` inactive)
/// - `y`: mode (`0.25` solar eclipse occluder, `-1.0` night-side planetshine companion only)
/// - `z`: max shadow depth (`0.985 * star_flux_share`, weighted for multi-star systems)
/// - `w`: stellar angular radius `sin(theta_star) = R_star / dist_to_star`
#[allow(
    clippy::too_many_arguments,
    reason = "Physical eclipse packing combines target geometry, stellar cone angle, flux share, and moon table"
)]
pub fn compute_eclipse_moons_data_physical(
    entity: Entity,
    planet_pos: Vec3,
    visual_radius: f32,
    star_dir: Vec3,
    sin_theta_star: f32,
    star_flux_share: f32,
    min_moon_rad_norm: f32,
    all_moons: &[(Entity, Vec3, f32, Option<Entity>)],
) -> ([Vec4; 4], [Vec4; 4]) {
    let mut moons_pos = [Vec4::ZERO; 4];
    let mut moons_data = [Vec4::ZERO; 4];
    let [mut s0, mut s1, mut s2, mut s3] = [(f32::INFINITY, Vec4::ZERO); 4];
    let inv_vis_r = 1.0 / visual_radius.max(1e-10);
    let max_unbound_moon_dist_sq = (visual_radius * 80.0).max(0.025).powi(2);
    let sin_theta = sin_theta_star.clamp(1e-4, 0.48);

    // If `entity` is a satellite, resolve its host parent entity (`p != Some(e)` filters out
    // self-tagged host planets so planets never treat themselves as having a parent).
    let my_parent = all_moons.iter().find_map(|&(e, _, _, p)| {
        if e == entity && p.is_some_and(|parent| parent != e) {
            p
        } else {
            None
        }
    });
    let mut parent_planetshine: Option<Vec4> = None;

    for &(m_ent, m_pos, m_rad, opt_parent) in all_moons {
        if m_ent == entity {
            continue;
        }
        let d_vec = m_pos - planet_pos;
        let d_len_sq = d_vec.length_squared();
        let is_child_moon = (opt_parent == Some(entity) && m_ent != entity)
            || (opt_parent.is_none() && d_len_sq < max_unbound_moon_dist_sq);
        let is_my_parent = my_parent == Some(m_ent);
        if !is_child_moon && !is_my_parent {
            continue;
        }
        let s = d_vec.dot(star_dir);
        if s <= 0.0 {
            if is_my_parent {
                // Moon's night side faces the sunlit hemisphere of its parent planet -> planetshine
                let mut norm_pos = d_vec * inv_vis_r;
                let s_norm = norm_pos.dot(star_dir);
                if s_norm > -2.50 {
                    norm_pos -= star_dir * (2.50 + s_norm);
                }
                let norm_rad = (m_rad * inv_vis_r).clamp(min_moon_rad_norm, 128.0);
                parent_planetshine = Some(Vec4::new(norm_pos.x, norm_pos.y, norm_pos.z, norm_rad));
            }
            continue;
        }
        let d_perp_sq = (d_len_sq - s * s).max(0.0);
        // Include outer atmospheric shell (1.35 * R_p) + finite-star penumbra growth `s * sin(theta_star)`
        let max_touch_dist = visual_radius * 1.38 + m_rad + s * sin_theta + m_rad * 0.25;
        if d_perp_sq >= max_touch_dist * max_touch_dist || d_perp_sq >= s3.0 {
            continue;
        }

        let mut norm_pos = d_vec * inv_vis_r;
        let s_norm = norm_pos.dot(star_dir);
        if s_norm < 1.30 {
            norm_pos += star_dir * (1.30 - s_norm);
        }
        // Allow gas giants (`R_Jupiter / R_Io = 38.4`, `R_Saturn / R_Enceladus > 100`) to cast full
        // 1:1 lunar-eclipse shadow cones onto their moons instead of truncating at `8.0`.
        let max_norm_rad = if is_my_parent { 256.0 } else { 0.95 };
        let norm_rad = (m_rad * inv_vis_r).clamp(min_moon_rad_norm, max_norm_rad);
        let entry = (
            d_perp_sq,
            Vec4::new(norm_pos.x, norm_pos.y, norm_pos.z, norm_rad),
        );

        if d_perp_sq < s0.0 {
            s3 = s2;
            s2 = s1;
            s1 = s0;
            s0 = entry;
        } else if d_perp_sq < s1.0 {
            s3 = s2;
            s2 = s1;
            s1 = entry;
        } else if d_perp_sq < s2.0 {
            s3 = s2;
            s2 = entry;
        } else {
            s3 = entry;
        }
    }

    let shadow_depth = (0.985 * star_flux_share.clamp(0.05, 1.0)).clamp(0.05, 0.985);
    let active_data = Vec4::new(1.0, 0.25, shadow_depth, sin_theta);
    for ((dst_pos, dst_data), &(dist_sq, pos)) in moons_pos
        .iter_mut()
        .zip(moons_data.iter_mut())
        .zip([s0, s1, s2, s3].iter())
    {
        if dist_sq.is_finite() {
            *dst_pos = pos;
            *dst_data = active_data;
        }
    }

    if let Some(ps_pos) = parent_planetshine
        && let (Some(dst_pos), Some(dst_data)) = (moons_pos.first_mut(), moons_data.first_mut())
        && dst_data.x < 0.5
    {
        *dst_pos = ps_pos;
        *dst_data = Vec4::new(1.0, -1.0, 0.0, sin_theta);
    }
    (moons_pos, moons_data)
}

pub fn compute_eclipse_moons_data(
    entity: Entity,
    planet_pos: Vec3,
    visual_radius: f32,
    star_dir: Vec3,
    all_moons: &[(Entity, Vec3, f32, Option<Entity>)],
) -> ([Vec4; 4], [Vec4; 4]) {
    compute_eclipse_moons_data_physical(
        entity,
        planet_pos,
        visual_radius,
        star_dir,
        DEFAULT_SOLAR_SIN_THETA_1AU,
        1.0,
        0.08,
        all_moons,
    )
}
