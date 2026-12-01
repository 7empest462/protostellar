mod collisions;
pub use collisions::{build_spatial_hash_bins, process_particle_collisions_and_sticking};

use bevy::math::DVec3;
use bevy::prelude::*;
use rayon::prelude::*;
use std::f64::consts::PI;

use crate::simulation::components::*;
use crate::simulation::resources::*;
use crate::utils::constants::*;

use super::ParticleSwarmData;

pub struct ParticleIntegrationParams<'a> {
    pub star_pos_f32: [f32; 3],
    pub star_m: f32,
    pub g_const: f32,
    pub shockwave_r: f32,
    pub enable_gas_drag: bool,
    pub gas_scale: f32,
    pub star_is_ignited: bool,
    pub quasar_blown_out: bool,
    pub tractor_pos_mass: [f32; 4],
    pub speed_mult: f32,
    pub visual_flow_dt: f32,
    pub gpu_active: bool,
    pub lhb_active: bool,
    pub lhb_resonance: bool,
    pub disk_params: &'a DiskParameters,
    pub massive_bodies: &'a [(Entity, DVec3, f64, BodyType)],
    pub base_mass: f32,
}

#[inline]
pub(crate) fn compute_body_accretion_radius(
    p_m: f64,
    p_dist_au: f32,
    is_major_body: bool,
    star_m: f32,
    speed_mult: f32,
) -> f32 {
    let p_dist_au = if p_dist_au.is_finite() && p_dist_au >= 0.0 {
        p_dist_au
    } else {
        1.0
    };
    let is_inner_terrestrial = p_dist_au < 2.7;
    let safe_speed = if speed_mult.is_finite() && speed_mult > 0.0 {
        speed_mult
    } else {
        1.0
    };
    let warp_sweep = (1.0 + safe_speed.log10().max(0.0) * 0.30).min(2.2);
    let is_massive_disk = star_m > 10.0;
    let safe_star_m = f64::from(star_m).max(1e-4);
    let safe_p_m = if p_m.is_finite() && p_m > 0.0 {
        p_m
    } else {
        0.0
    };

    let hill_r = p_dist_au * ((safe_p_m / (3.0 * safe_star_m)).cbrt() as f32);
    let bondi_r = if is_massive_disk {
        (0.04 * (safe_p_m / JUPITER_MASS_SOLAR).sqrt() as f32).clamp(0.02, 1.2)
    } else {
        0.0
    };
    let effective_grav_r = hill_r.max(bondi_r);
    let physical_r = if safe_p_m >= 0.08 {
        (0.00465 * (safe_p_m / 1.0).powf(0.8) as f32).clamp(0.004, 0.20)
    } else if safe_p_m >= 0.05 * JUPITER_MASS_SOLAR {
        (0.000_042_6 * (safe_p_m / EARTH_MASS_SOLAR).cbrt() as f32).clamp(0.00018, 0.0012)
    } else {
        (0.005 * (safe_p_m / EARTH_MASS_SOLAR).cbrt() as f32).clamp(0.003, 0.040)
    };

    if is_major_body {
        // Giant planets (`0.05 M_Jup .. 0.08 M_sun`) in normal stellar disks preserve their
        // `2.6 R_planet .. 0.45 R_Hill` circumplanetary moon-forming annulus instead of swallowing
        // the entire Hill sphere immediately.
        if !is_massive_disk
            && (0.05 * JUPITER_MASS_SOLAR..0.08).contains(&safe_p_m)
            && hill_r * 0.45 > physical_r * 3.0
        {
            let roche_sink = (physical_r * 2.4).min(hill_r * 0.14);
            return roche_sink.max(physical_r);
        }
        let (factor, base_cap) = if is_inner_terrestrial && !is_massive_disk {
            (0.50 * hill_r, 0.150)
        } else if is_massive_disk {
            (0.35 * effective_grav_r, 0.850)
        } else {
            (0.60 * hill_r, 0.350)
        };
        let max_cap = physical_r.max(base_cap);
        let raw = (physical_r + factor) * warp_sweep;
        let safe_raw = if raw.is_finite() { raw } else { physical_r };
        safe_raw.clamp(physical_r, max_cap)
    } else {
        let raw = (physical_r * 1.5) * warp_sweep;
        let safe_raw = if raw.is_finite() { raw } else { 0.0001 };
        safe_raw.clamp(0.00005, 0.0015)
    }
}

fn step_particle_gpu_mode(
    pos: [f32; 3],
    m: f32,
    temp_slot: &mut f32,
    col_slot: &mut [f32; 4],
    mass_slot: &mut f32,
    pos_slot: &mut [f32; 3],
    params: &ParticleIntegrationParams,
    chunk_accretions: &mut Vec<(Entity, f64)>,
) {
    for &(p_ent, p_pos, p_m, p_type) in params.massive_bodies {
        let is_major_body = p_m >= 0.01 * EARTH_MASS_SOLAR
            && !matches!(p_type, BodyType::Asteroid | BodyType::Comet);

        let pdx = pos[0] - p_pos.x as f32;
        let pdz = pos[2] - p_pos.z as f32;
        let p_dist = (pdx * pdx + pdz * pdz).sqrt().max(0.001);

        let p_dist_au = p_pos.length() as f32;
        let max_gpu_acc = if params.star_m > 10.0 { 0.85 } else { 0.012 };
        let acc_r = compute_body_accretion_radius(
            p_m,
            p_dist_au,
            is_major_body,
            params.star_m,
            params.speed_mult,
        )
        .min(max_gpu_acc);

        if p_dist < acc_r {
            chunk_accretions.push((p_ent, f64::from(m)));
            *mass_slot = 0.0;
            *pos_slot = [0.0, -5000.0, 0.0];
            return;
        }
    }

    let temp = *temp_slot;
    let (br, bg, bb) = blackbody_to_srgb(f64::from(temp));
    col_slot[0] = (br * 0.4 + col_slot[0] * 0.6).clamp(0.25, 1.0);
    col_slot[1] = (bg * 0.4 + col_slot[1] * 0.6).clamp(0.2, 1.0);
    col_slot[2] = (bb * 0.4 + col_slot[2] * 0.6).clamp(0.2, 1.0);
}

#[inline]
pub fn compute_gas_aerodynamic_drift(
    r: f32,
    v_k: f32,
    m: f32,
    b_mass: f32,
    snow_line_au: f32,
    gas_scale: f32,
) -> f32 {
    let r_norm = (r / 1.0).max(0.01);
    let h = 0.033 * r_norm.powf(0.25);
    let eta_0 = 0.5 * h * h * 3.25;

    // Cold-finger water vapor condensation front pressure bump at the snow line (2.7 AU).
    // Creates a localized aerodynamic particle trap where sub-Keplerian headwind reverses (eta <= 0),
    // halting the inward drift and producing the canonical dust ring / pebble traffic jam.
    let dr = r - snow_line_au;
    let trap_factor = 1.0 - 1.80 * (-dr * dr / (2.0 * 0.25 * 0.25)).exp();

    // Inner disk silicate sublimation & magnetospheric pressure trap (~0.35 AU).
    // Halts rapid drain of terrestrial dust and pebbles into the central star,
    // retaining gas and solid material in the inner solar system long enough to form terrestrial worlds.
    let dr_inner = r - 0.35;
    let inner_trap_factor = if r < 1.8 {
        1.0 - 1.60 * (-dr_inner * dr_inner / (2.0 * 0.18 * 0.18)).exp()
    } else {
        1.0
    };

    let eta_eff = eta_0 * trap_factor * inner_trap_factor;

    let mass_ratio = if b_mass > 0.0 {
        (m / b_mass).cbrt().clamp(0.5, 8.0)
    } else {
        1.0
    };
    let stokes = (0.045 * mass_ratio).clamp(0.005, 0.40);
    let drift_factor = (2.0 * stokes) / (1.0 + stokes * stokes);

    // Sub-Keplerian headwind drag + viscous gas inflow
    let alpha_visc = if r < 1.8 { 0.0008 } else { 0.003 };
    let v_visc = if eta_eff <= 0.0 {
        0.0
    } else {
        1.5 * alpha_visc * h * h * v_k
    };
    let v_drift = -drift_factor * eta_eff * v_k - v_visc;

    v_drift * gas_scale
}

#[inline]
fn compute_cpu_newtonian_accel(
    p_pos: Vec3,
    star_v: Vec3,
    is_massive_central: bool,
    max_a: f32,
    params: &ParticleIntegrationParams,
) -> Vec3 {
    let mut acc = Vec3::ZERO;
    let softening_sq = 0.008f32 * 0.008f32;
    if params.star_m > 0.0 {
        let to_star = star_v - p_pos;
        let d2 = (to_star.length_squared() + softening_sq).max(1.0e-8);
        let m_eff = params.star_m * (1.0 - 0.0005);
        acc += to_star * (params.g_const * m_eff / (d2 * d2.sqrt()));
    }
    for &(_ent, mb_pos, mb_mass_f64, _btype) in params.massive_bodies {
        let m_body = mb_mass_f64 as f32;
        if !m_body.is_finite() || m_body <= 0.0 {
            continue;
        }
        let to_body = mb_pos.as_vec3() - p_pos;
        let dist_sq = to_body.length_squared() + softening_sq;
        let min_eff_sq = if is_massive_central {
            0.04
        } else if m_body >= 0.08 {
            0.0004
        } else {
            0.000_001
        };
        let eff_d2 = dist_sq.max(min_eff_sq);
        acc += to_body * (params.g_const * m_body / (eff_d2 * eff_d2.sqrt()));

        // Non-inertial indirect frame acceleration of the pinned central star due to companion `mb`
        if params.star_m > 0.0 {
            let star_to_body = mb_pos.as_vec3() - star_v;
            let sb_d2 = star_to_body.length_squared() + softening_sq;
            if sb_d2 > 1.0e-6 {
                let eff_sb_d2 = sb_d2.max(min_eff_sq);
                acc -= star_to_body * (params.g_const * m_body / (eff_sb_d2 * eff_sb_d2.sqrt()));
            }
        }
    }
    if params.tractor_pos_mass[3] > 0.0 {
        let trac_pos = Vec3::new(
            params.tractor_pos_mass[0],
            params.tractor_pos_mass[1],
            params.tractor_pos_mass[2],
        );
        let to_trac = trac_pos - p_pos;
        let d2 = to_trac.length_squared() + 0.005 * 0.005;
        acc += to_trac * (params.g_const * params.tractor_pos_mass[3] / (d2 * d2.sqrt()));
    }
    let a_mag = acc.length();
    if a_mag > max_a {
        acc *= max_a / a_mag;
    }
    acc
}

struct CompanionDynamics {
    max_mb_mass: f32,
    is_dominated: bool,
    dom_mass: f32,
    dom_d: f32,
    /// Active circumplanetary sub-disk host `(pos, mass, roche_r, outer_cpd_r)` when inside
    /// `2.6 R_planet < d < 0.45 R_Hill` of a giant planet (`0.05 M_Jup .. 0.08 M_sun`).
    cpd_host: Option<(Vec3, f32, f32, f32)>,
}

fn analyze_companion_dynamics(
    pos_v: Vec3,
    star_v: Vec3,
    r_3d: f32,
    safe_star_m: f32,
    params: &ParticleIntegrationParams,
) -> CompanionDynamics {
    let mut dynamics = CompanionDynamics {
        max_mb_mass: 0.0,
        is_dominated: false,
        dom_mass: 0.0,
        dom_d: 1.0,
        cpd_host: None,
    };
    let mut best_comp_score = 0.0;
    let min_cpd_mass = EARTH_MASS_SOLAR as f32;

    for &(_ent, mb_pos, mb_mass_f64, _btype) in params.massive_bodies {
        let m_body = mb_mass_f64 as f32;
        if !m_body.is_finite() || m_body <= 0.0 {
            continue;
        }
        dynamics.max_mb_mass = dynamics.max_mb_mass.max(m_body);
        if m_body >= 0.08 {
            let mb_v = mb_pos.as_vec3();
            let d_comp = (mb_v - pos_v).length().max(0.001);
            let comp_r_star = (mb_v - star_v).length().max(0.001);
            let comp_hill = comp_r_star * (m_body / (3.0 * safe_star_m)).cbrt();
            let grav_dom = (m_body / (d_comp * d_comp)) >= (safe_star_m / (r_3d * r_3d)) * 0.25;
            let in_capture_zone = d_comp < (comp_hill * 1.5).max(4.0).min(comp_r_star * 0.75);
            dynamics.is_dominated |= grav_dom || in_capture_zone;
            let score = m_body / (d_comp * d_comp);
            if score > best_comp_score {
                best_comp_score = score;
                dynamics.dom_mass = m_body;
                dynamics.dom_d = d_comp;
                dynamics.cpd_host = None;
            }
        } else if m_body >= min_cpd_mass {
            let mb_v = mb_pos.as_vec3();
            let d_p = (mb_v - pos_v).length().max(1e-5);
            let p_r_star = (mb_v - star_v).length().max(0.01);
            let hill_r = p_r_star * (m_body / (3.0 * safe_star_m)).cbrt();
            let phys_r = (0.000_042_6 * (mb_mass_f64 / EARTH_MASS_SOLAR).cbrt() as f32)
                .clamp(0.00004, 0.0012);
            let roche_r = phys_r * 2.6;
            // Shield captured Hill-sphere dust (full 1.0 R_Hill) around all >= 1 M_earth planets
            // from stellar wind & ignition shockwaves so moons can coalesce.
            let cpd_outer = hill_r * 1.00;
            if cpd_outer > roche_r * 1.2 && d_p > roche_r && d_p < cpd_outer {
                dynamics.is_dominated = true;
                let score = m_body / (d_p * d_p);
                if score > best_comp_score {
                    best_comp_score = score;
                    dynamics.dom_mass = m_body;
                    dynamics.dom_d = d_p;
                    dynamics.cpd_host = Some((mb_v, m_body, roche_r, cpd_outer));
                }
            }
        }
    }
    dynamics
}

/// Returns `true` if a Keplerian particle is inside a giant planet's `1.35 R_Hill` wind shadow.
#[inline]
pub(crate) fn is_in_giant_wind_shadow(
    pos: [f32; 3],
    safe_star_m: f32,
    params: &ParticleIntegrationParams,
) -> bool {
    if params.shockwave_r <= 0.0 {
        return false;
    }
    let p_v = Vec3::from_array(pos);
    params
        .massive_bodies
        .iter()
        .any(|&(_, p_pos, p_m, _p_type)| {
            (EARTH_MASS_SOLAR..0.08).contains(&p_m) && {
                let p_r = p_pos.length().max(0.01) as f32;
                let hill_r = p_r * ((p_m / (3.0 * f64::from(safe_star_m))).cbrt() as f32);
                (p_v - p_pos.as_vec3()).length() < hill_r * 1.65
            }
        })
}

/// Direct co-moving circumplanetary Keplerian step: locks captured dust to the moving
/// giant planet so neither high time warp nor stellar ignition shockwaves strip the sub-disk.
#[inline]
fn step_particle_circumplanetary(
    pos_v: Vec3,
    star_v: Vec3,
    dt: f32,
    params: &ParticleIntegrationParams,
    cpd_host: (Vec3, f32, f32, f32),
) -> (Vec3, Vec3) {
    let (cpd_pos, cpd_mass, cpd_roche, cpd_outer) = cpd_host;
    let safe_star_m = params.star_m.max(1.0e-9);
    let rel_p = pos_v - cpd_pos;
    let r_cpd_raw = (rel_p.x * rel_p.x + rel_p.z * rel_p.z)
        .sqrt()
        .max(cpd_roche * 1.10);
    let r_cpd = (r_cpd_raw * (-0.06 * dt).exp()).clamp(cpd_roche * 1.12, cpd_outer * 0.82);
    let phi_cpd_0 = rel_p.z.atan2(rel_p.x);
    let omega_cpd = (params.g_const * cpd_mass / (r_cpd * r_cpd * r_cpd)).sqrt();
    let v_cpd = omega_cpd * r_cpd;
    let phi_cpd = (phi_cpd_0 + omega_cpd * dt).rem_euclid(std::f32::consts::TAU);
    let y_rel = (rel_p.y * (-1.2 * dt).exp()).clamp(-r_cpd * 0.12, r_cpd * 0.12);

    let star_rel = cpd_pos - star_v;
    let r_p = (star_rel.x * star_rel.x + star_rel.z * star_rel.z)
        .sqrt()
        .max(0.01);
    let v_p_mag = (params.g_const * safe_star_m / r_p).sqrt();
    let p_vel = Vec3::new(
        -v_p_mag * (star_rel.z / r_p),
        0.0,
        v_p_mag * (star_rel.x / r_p),
    );
    let omega_p = v_p_mag / r_p;
    let phi_p = star_rel.z.atan2(star_rel.x) + omega_p * dt;
    let next_cpd_pos = Vec3::new(
        star_v.x + r_p * phi_p.cos(),
        cpd_pos.y,
        star_v.z + r_p * phi_p.sin(),
    );
    let next_pos = next_cpd_pos + Vec3::new(r_cpd * phi_cpd.cos(), y_rel, r_cpd * phi_cpd.sin());
    let next_vel = p_vel + Vec3::new(-v_cpd * phi_cpd.sin(), 0.0, v_cpd * phi_cpd.cos());
    (next_pos, next_vel)
}

fn step_particle_cpu_newtonian(
    mut pos_v: Vec3,
    mut vel_v_cur: Vec3,
    star_v: Vec3,
    m: f32,
    dt: f32,
    r_3d: f32,
    outer_radius: f32,
    max_mb_mass: f32,
    is_massive_central: bool,
    max_a: f32,
    max_speed: f32,
    dom_mass: f32,
    dom_d: f32,
    cpd_host: Option<(Vec3, f32, f32, f32)>,
    temp_slot: &mut f32,
    col_slot: &mut [f32; 4],
    mass_slot: &mut f32,
    pos_slot: &mut [f32; 3],
    vel_slot: &mut [f32; 3],
    params: &ParticleIntegrationParams,
    chunk_accretions: &mut Vec<(Entity, f64)>,
) {
    if let Some(cpd) = cpd_host {
        (pos_v, vel_v_cur) = step_particle_circumplanetary(pos_v, star_v, dt, params, cpd);
    } else {
        let mut min_period: f32 = 1.0e9;
        if dom_mass > 0.0 {
            min_period = min_period.min(
                2.0 * PI as f32
                    * ((dom_d * dom_d * dom_d) / (params.g_const * dom_mass).max(1.0e-9)).sqrt(),
            );
        }
        if params.star_m > 0.0 {
            min_period = min_period.min(
                2.0 * PI as f32
                    * ((r_3d * r_3d * r_3d) / (params.g_const * params.star_m).max(1.0e-9)).sqrt(),
            );
        }
        let inner_steps = ((dt / (min_period * 0.05).max(1.0e-4)).ceil() as u32).clamp(1, 32);
        let h = dt / (inner_steps as f32);
        let half_h = 0.5 * h;
        let mut acc = compute_cpu_newtonian_accel(pos_v, star_v, is_massive_central, max_a, params);

        for _ in 0..inner_steps {
            vel_v_cur += acc * half_h;
            let v_half_mag = vel_v_cur.length();
            if v_half_mag > max_speed {
                vel_v_cur *= max_speed / v_half_mag;
            }
            pos_v += vel_v_cur * h;

            acc = compute_cpu_newtonian_accel(pos_v, star_v, is_massive_central, max_a, params);
            vel_v_cur += acc * half_h;
            let v_end_mag = vel_v_cur.length();
            if v_end_mag > max_speed {
                vel_v_cur *= max_speed / v_end_mag;
            }

            for &(p_ent, p_pos, p_m, p_type) in params.massive_bodies {
                if !p_m.is_finite() || p_m <= 0.0 {
                    continue;
                }
                let is_major_body = p_m >= 0.01 * EARTH_MASS_SOLAR
                    && !matches!(p_type, BodyType::Asteroid | BodyType::Comet);
                let dist = (p_pos.as_vec3() - pos_v).length().max(0.001);
                let p_dist_au = (p_pos.as_vec3() - star_v).length().max(0.001);
                let acc_r = compute_body_accretion_radius(
                    p_m,
                    p_dist_au,
                    is_major_body,
                    params.star_m.max(max_mb_mass),
                    params.speed_mult,
                );
                if dist < acc_r {
                    chunk_accretions.push((p_ent, f64::from(m)));
                    *mass_slot = 0.0;
                    *pos_slot = [0.0, -5000.0, 0.0];
                    *vel_slot = [0.0, 0.0, 0.0];
                    return;
                }
            }
        }
    }

    let rel_after = pos_v - star_v;
    let p_r = (rel_after.x * rel_after.x + rel_after.z * rel_after.z).sqrt();
    let p_r_3d = rel_after.length();
    let deep_space_limit = (outer_radius * 12.0).max(600.0);
    if (params.quasar_blown_out && p_r_3d < 25.0)
        || p_r > deep_space_limit
        || p_r_3d > deep_space_limit
    {
        *mass_slot = 0.0;
        *pos_slot = [0.0, -5000.0, 0.0];
        *vel_slot = [0.0, 0.0, 0.0];
        if let Some(alpha) = col_slot.get_mut(3) {
            *alpha = 0.0;
        }
        return;
    }
    let inner_floor = params.disk_params.inner_radius_au as f32 * 0.85;
    if p_r_3d < inner_floor {
        let clamped_r = params.disk_params.inner_radius_au as f32 * 0.95;
        let unit_dir = if p_r > 1e-5 {
            [rel_after.x / p_r, rel_after.z / p_r]
        } else {
            [1.0, 0.0]
        };
        pos_v.x = star_v.x + unit_dir[0] * clamped_r;
        pos_v.z = star_v.z + unit_dir[1] * clamped_r;
        let v_rad = vel_v_cur.x * unit_dir[0] + vel_v_cur.z * unit_dir[1];
        if v_rad < 0.0 {
            vel_v_cur.x -= unit_dir[0] * v_rad * 0.85;
            vel_v_cur.z -= unit_dir[1] * v_rad * 0.85;
        }
    }

    let r_temp = (pos_v - star_v).length().max(0.01);
    let temp = (params.disk_params.reference_temp_1au as f32) * r_temp.powf(-0.5);
    *temp_slot = temp;
    let (br, bg, bb) = blackbody_to_srgb(f64::from(temp));
    col_slot[0] = (br * 0.4 + col_slot[0] * 0.6).clamp(0.25, 1.0);
    col_slot[1] = (bg * 0.4 + col_slot[1] * 0.6).clamp(0.2, 1.0);
    col_slot[2] = (bb * 0.4 + col_slot[2] * 0.6).clamp(0.2, 1.0);
    *pos_slot = pos_v.to_array();
    *vel_slot = vel_v_cur.to_array();
}

fn step_particle_cpu_mode(
    mut pos: [f32; 3],
    mut vel: [f32; 3],
    m: f32,
    temp_slot: &mut f32,
    col_slot: &mut [f32; 4],
    mass_slot: &mut f32,
    pos_slot: &mut [f32; 3],
    vel_slot: &mut [f32; 3],
    params: &ParticleIntegrationParams,
    chunk_accretions: &mut Vec<(Entity, f64)>,
) {
    let dt = params.visual_flow_dt.max(0.0);
    if dt <= 0.0 || !dt.is_finite() {
        return;
    }

    let star_v = Vec3::from_array(params.star_pos_f32);
    let pos_v = Vec3::from_array(pos);
    let vel_v = Vec3::from_array(vel);
    let rel_star = pos_v - star_v;
    let dx = rel_star.x;
    let dz = rel_star.z;
    let min_r = (params.disk_params.inner_radius_au as f32 * 0.5).max(0.001);
    let r = (dx * dx + dz * dz).sqrt().max(min_r);
    let r_3d = rel_star.length().max(min_r);
    let safe_star_m = params.star_m.max(1.0e-9);
    let is_massive_central = params.star_m > 10.0;
    let prev_phi = dz.atan2(dx);
    let phi = prev_phi;
    let m_eff = params.star_m.max(0.0) * (1.0 - 0.0005);
    let omega = (params.g_const * m_eff / (r * r * r)).sqrt();
    let v_k = omega * r;
    let v_circ_prev = Vec3::new(-v_k * prev_phi.sin(), 0.0, v_k * prev_phi.cos());
    let cur_vel = if vel_v.length_squared() > 1.0e-10 {
        vel_v
    } else {
        v_circ_prev
    };

    let companions = analyze_companion_dynamics(pos_v, star_v, r_3d, safe_star_m, params);

    let is_massive_system = params.star_m.max(companions.max_mb_mass) > 10.0;
    let max_a: f32 = if is_massive_system { 45_000.0 } else { 2_500.0 };
    let max_speed: f32 = if is_massive_system { 8_000.0 } else { 300.0 };
    let outer_radius = params.disk_params.outer_radius_au as f32;
    let specific_energy =
        0.5 * cur_vel.length_squared() - params.g_const * params.star_m.max(0.0) / r_3d;
    let is_unbound = specific_energy >= 0.0;
    let use_newtonian = companions.is_dominated || (r > outer_radius * 1.10) || is_unbound;

    if use_newtonian {
        step_particle_cpu_newtonian(
            pos_v,
            cur_vel,
            star_v,
            m,
            dt,
            r_3d,
            outer_radius,
            companions.max_mb_mass,
            is_massive_central,
            max_a,
            max_speed,
            companions.dom_mass,
            companions.dom_d,
            companions.cpd_host,
            temp_slot,
            col_slot,
            mass_slot,
            pos_slot,
            vel_slot,
            params,
            chunk_accretions,
        );
        return;
    }

    super::step_particle_cpu_keplerian(
        &mut pos,
        &mut vel,
        m,
        temp_slot,
        col_slot,
        mass_slot,
        pos_slot,
        vel_slot,
        params,
        chunk_accretions,
        super::CpuKeplerianContext {
            dt,
            r,
            phi,
            omega,
            v_k,
            safe_star_m,
            outer_radius,
        },
    );
}

pub fn integrate_particles_and_collect_accretions(
    data: &mut ParticleSwarmData,
    params: &ParticleIntegrationParams,
) -> Vec<(Entity, f64)> {
    data.positions
        .par_chunks_mut(4096)
        .zip(data.velocities.par_chunks_mut(4096))
        .zip(data.masses.par_chunks_mut(4096))
        .zip(data.temperatures.par_chunks_mut(4096))
        .zip(data.colors.par_chunks_mut(4096))
        .map(
            |((((pos_chunk, vel_chunk), mass_chunk), temp_chunk), col_chunk)| {
                let mut chunk_accretions = Vec::new();
                for ((((pos_slot, vel_slot), mass_slot), temp_slot), col_slot) in pos_chunk
                    .iter_mut()
                    .zip(vel_chunk.iter_mut())
                    .zip(mass_chunk.iter_mut())
                    .zip(temp_chunk.iter_mut())
                    .zip(col_chunk.iter_mut())
                {
                    let m = *mass_slot;
                    if m <= 0.0 {
                        continue;
                    }
                    let pos = *pos_slot;
                    let vel = *vel_slot;

                    if params.gpu_active {
                        step_particle_gpu_mode(
                            pos,
                            m,
                            temp_slot,
                            col_slot,
                            mass_slot,
                            pos_slot,
                            params,
                            &mut chunk_accretions,
                        );
                    } else {
                        step_particle_cpu_mode(
                            pos,
                            vel,
                            m,
                            temp_slot,
                            col_slot,
                            mass_slot,
                            pos_slot,
                            vel_slot,
                            params,
                            &mut chunk_accretions,
                        );
                    }
                }
                chunk_accretions
            },
        )
        .flatten()
        .collect()
}

#[allow(
    clippy::too_many_arguments,
    reason = "Growing body physics updates mass, radius, composition, and endogenous water inventory"
)]
fn update_growing_body_physics(
    mass: &mut Mass,
    radius: &mut Radius,
    comp: &mut Composition,
    body: &mut CelestialBody,
    mut opt_vol: Option<&mut VolatileInventory>,
    gain: f64,
    r_au: f64,
    star_mass: f64,
    gas_scale: f32,
    disk_params: &DiskParameters,
) {
    let old_mass = mass.0;
    if matches!(body.body_type, BodyType::Asteroid | BodyType::Comet) {
        mass.0 = (mass.0 + gain).min(0.0005 * EARTH_MASS_SOLAR);
        let avg_density = comp.average_density();
        radius.0 = ((3.0 * mass.0 / avg_density) / (4.0 * PI)).cbrt();
        return;
    }

    let is_beyond_snowline = r_au >= 2.7;
    let is_massive_disk = star_mass > 10.0;

    if !is_beyond_snowline && !is_massive_disk {
        if mass.0 < 1.05 * EARTH_MASS_SOLAR {
            let m_earth_ratio = (mass.0 / EARTH_MASS_SOLAR).clamp(0.1, 1.0);
            let runaway_mult = 1.0 + 0.35 * m_earth_ratio;
            mass.0 = (mass.0 + gain * runaway_mult).min(1.02 * EARTH_MASS_SOLAR);
        }
    } else if !is_massive_disk {
        let max_body_mass = if r_au < 4.5 {
            // Main Asteroid belt barrier
            0.005 * EARTH_MASS_SOLAR
        } else if r_au < 11.5 {
            // Gas Giant zone (Jupiter & Saturn)
            2.5 * JUPITER_MASS_SOLAR
        } else if r_au < 45.0 {
            // Ice Giant zone (Uranus, Neptune, Planet Nine)
            25.0 * EARTH_MASS_SOLAR
        } else {
            // Outer Kuiper belt & Oort cloud dwarf planets (Pluto, etc.)
            0.05 * EARTH_MASS_SOLAR
        };

        if mass.0 < max_body_mass {
            let m_earth = mass.0 / EARTH_MASS_SOLAR;
            let runaway_mult = if m_earth < 10.0 {
                1.0 + 0.05 * m_earth
            } else if r_au < 11.5 {
                1.5 + 0.15 * m_earth.clamp(10.0, 350.0).powf(0.30)
            } else {
                1.0
            };
            mass.0 = (mass.0 + gain * runaway_mult).min(max_body_mass);
        }
    } else {
        let max_ring_mass = crate::simulation::accretion::circum_nuclear_ring_mass_capacity(
            r_au,
            disk_params.inner_radius_au,
            disk_params.outer_radius_au,
        );
        if mass.0 < max_ring_mass {
            let growth_factor = (1.0 - (mass.0 / max_ring_mass)).clamp(0.0, 1.0);
            let mult = if mass.0 < 0.08 {
                let m_earth = (mass.0 / EARTH_MASS_SOLAR).clamp(0.1, 3000.0);
                1.0 + 0.10 * m_earth.powf(0.18)
            } else {
                1.0 + 0.25 * growth_factor
            };
            mass.0 = (mass.0 + gain * mult).min(max_ring_mass);
        }
    }

    let updated_type = if body.body_type == BodyType::BlackHole {
        BodyType::BlackHole
    } else if body.body_type == BodyType::Moon {
        BodyType::Moon
    } else {
        crate::simulation::components::classify_body_by_mass_and_comp(mass.0, comp, false)
    };
    body.body_type = updated_type;

    let new_radius = if updated_type == BodyType::BlackHole {
        (1.97e-8 * mass.0).max(1e-6)
    } else if mass.0 >= 0.08 {
        (0.00465 * (mass.0 / 1.0).powf(0.8)).clamp(0.003, 10.0)
    } else {
        crate::simulation::components::compute_planetary_equilibrium_radius_au(
            mass.0,
            updated_type,
            comp,
            EARTH_RADIUS_AU * 0.2,
        )
    };
    radius.0 = new_radius;

    if is_beyond_snowline
        && (4.5..11.5).contains(&r_au)
        && mass.0 >= 6.0 * EARTH_MASS_SOLAR
        && comp.gas_frac < 0.85
    {
        comp.gas_frac = (comp.gas_frac + 0.08).min(0.92);
        comp.ice_frac = (comp.ice_frac * 0.90).max(0.04);
    } else if is_beyond_snowline && r_au >= 11.5 {
        // Outer Ice Giant zone: particle accretion adds volatile ices and silicates, not hydrogen/helium gas
        let ice_add = 0.65;
        let rock_add = 0.35;
        let old_m = (mass.0 - gain).max(1e-12);
        if mass.0 > 0.0 {
            comp.ice_frac = ((comp.ice_frac * old_m + ice_add * gain) / mass.0).clamp(0.20, 0.85);
            comp.silicate_frac =
                ((comp.silicate_frac * old_m + rock_add * gain) / mass.0).clamp(0.10, 0.60);
            comp.gas_frac = comp.gas_frac.min(0.20);
        }
    }
    if mass.0 >= 13.0 * JUPITER_MASS_SOLAR {
        comp.gas_frac = (comp.gas_frac + 0.15).min(0.99);
    }
    if !is_beyond_snowline && !is_massive_disk && (mass.0 >= 0.02 * EARTH_MASS_SOLAR) {
        comp.gas_frac = comp.gas_frac.min(0.035);
    }

    let actual_delta_mass = (mass.0 - old_mass).max(0.0);
    if actual_delta_mass > 0.0
        && r_au > 0.30
        && matches!(
            body.body_type,
            BodyType::Planetesimal
                | BodyType::Protoplanet
                | BodyType::TerrestrialPlanet
                | BodyType::SuperEarth
        )
        && let Some(ref mut vol) = opt_vol
    {
        let water_gain = compute_endogenous_water_m_earth(actual_delta_mass, comp, r_au, gas_scale);
        vol.delivered_water_m_earth += water_gain;
        if water_gain > 0.0 && vol.atmospheric_pressure_bar < 1.0 {
            vol.atmospheric_pressure_bar =
                (vol.atmospheric_pressure_bar + (water_gain / 0.0005) as f32 * 0.85).min(1.0);
        }
    }
}

fn update_growing_body_name(body: &mut CelestialBody, mass: f64, r_au: f64) {
    let is_canonical_solar = body.name == "Earth"
        || body.name == "Venus"
        || body.name == "Mars"
        || body.name == "Mercury"
        || body.name.starts_with("Proto-")
        || body.name.starts_with("Theia")
        || body.name == "Jupiter"
        || body.name == "Saturn"
        || body.name == "Uranus"
        || body.name == "Neptune"
        || body.name.starts_with("S4")
        || body.name.starts_with("S2")
        || body.name.starts_with("S6")
        || body.name.starts_with("S5")
        || body.name.starts_with("S3")
        || body.name.starts_with("S1")
        || body.name == "S8"
        || body.name == "S9"
        || body.name.starts_with("Pistol")
        || body.name.starts_with("G1")
        || body.name.starts_with("G2");

    if is_canonical_solar {
        return;
    }

    body.name = match body.body_type {
        BodyType::BlackHole => {
            if mass >= 100.0 {
                format!("Intermediate Black Hole ({mass:.1} M☉)")
            } else {
                format!("Orbiting Stellar Black Hole ({mass:.1} M☉)")
            }
        }
        BodyType::Hypergiant => format!("Pop-III Hypergiant ({mass:.1} M☉)"),
        BodyType::BlueSupergiant => format!("Pop-III Blue Supergiant ({mass:.1} M☉)"),
        BodyType::BlueGiant => format!("Pop-III Blue Giant ({mass:.1} M☉)"),
        BodyType::YellowDwarf => format!("Pop-III Yellow Star ({mass:.2} M☉)"),
        BodyType::RedDwarf => format!("Red Dwarf ({mass:.2} M☉)"),
        BodyType::BrownDwarf => format!("Brown Dwarf ({:.1} M_J)", mass / JUPITER_MASS_SOLAR),
        BodyType::GasGiant => {
            if mass >= JUPITER_MASS_SOLAR {
                format!("Super-Jupiter ({:.1} M_J)", mass / JUPITER_MASS_SOLAR)
            } else {
                format!("Planet-{r_au:.0}AU (Gas Giant)")
            }
        }
        BodyType::IceGiant => format!("Planet-{r_au:.0}AU (Ice Giant)"),
        BodyType::SuperEarth => format!("Planet-{r_au:.0}AU (Super-Earth)"),
        BodyType::TerrestrialPlanet => format!("Planet-{r_au:.0}AU (Terrestrial)"),
        BodyType::Protoplanet => format!("Protoplanet-{r_au:.0}AU"),
        BodyType::Planetesimal => format!("Planetesimal-{r_au:.0}AU"),
        BodyType::Comet => format!("Comet-{:.0}AU", r_au * 10.0),
        _ => body.name.clone(),
    };
}

#[allow(
    clippy::too_many_arguments,
    reason = "Applies accumulated particle accretion mass to a single celestial body"
)]
pub(crate) fn apply_single_body_accretion(
    mass: &mut Mass,
    radius: &mut Radius,
    comp: &mut Composition,
    body: &mut CelestialBody,
    opt_vol: Option<&mut VolatileInventory>,
    gain: f64,
    r_au: f64,
    star_mass: f64,
    gas_scale: f32,
    disk_params: &DiskParameters,
) {
    update_growing_body_physics(
        mass,
        radius,
        comp,
        body,
        opt_vol,
        gain,
        r_au,
        star_mass,
        gas_scale,
        disk_params,
    );
    update_growing_body_name(body, mass.0, r_au);
}

pub fn apply_particle_accretion_to_bodies(
    massive_query: &mut Query<
        (
            Entity,
            &SimPosition,
            &mut Mass,
            &mut Radius,
            &mut Composition,
            &mut CelestialBody,
            Option<&mut VolatileInventory>,
        ),
        Without<CentralStar>,
    >,
    massive_bodies: &[(Entity, DVec3, f64, BodyType)],
    accreted_events: Vec<(Entity, f64)>,
    pending_gpu_accretions: &mut Vec<(usize, f32)>,
    star_mass: f64,
    gas_scale: f32,
    disk_params: &DiskParameters,
) {
    if accreted_events.is_empty() && pending_gpu_accretions.is_empty() {
        return;
    }
    let mut mass_gains: rustc_hash::FxHashMap<Entity, f64> = rustc_hash::FxHashMap::default();
    for (ent, delta_m) in accreted_events {
        *mass_gains.entry(ent).or_insert(0.0) += delta_m;
    }
    for (body_idx, delta_m) in pending_gpu_accretions.drain(..) {
        if let Some(&(ent, ..)) = massive_bodies.get(body_idx) {
            *mass_gains.entry(ent).or_insert(0.0) += f64::from(delta_m);
        }
    }

    for (ent, pos, mut mass, mut radius, mut comp, mut body, mut opt_vol) in
        massive_query.iter_mut()
    {
        if let Some(&gain) = mass_gains.get(&ent) {
            let r_au = pos.0.length();
            update_growing_body_physics(
                &mut mass,
                &mut radius,
                &mut comp,
                &mut body,
                opt_vol.as_deref_mut(),
                gain,
                r_au,
                star_mass,
                gas_scale,
                disk_params,
            );
            update_growing_body_name(&mut body, mass.0, r_au);
        }
    }
}
