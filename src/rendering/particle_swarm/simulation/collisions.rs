use std::f64::consts::PI;

use crate::simulation::resources::*;
use crate::utils::constants::*;

use super::ParticleSwarmData;

pub fn build_spatial_hash_bins(data: &mut ParticleSwarmData, disk_params: &DiskParameters) {
    let n = data.count;
    let r_min = disk_params.inner_radius_au as f32;
    let r_max = disk_params.outer_radius_au as f32;
    let r_span = (r_max - r_min).max(1.0);
    data.bin_heads.fill(-1);

    for i in 0..n {
        let Some(&m) = data.masses.get(i) else {
            continue;
        };
        if m <= 0.0 {
            continue;
        }
        let Some(&pos) = data.positions.get(i) else {
            continue;
        };
        let r = (pos[0] * pos[0] + pos[2] * pos[2]).sqrt();
        let phi = pos[2].atan2(pos[0]).rem_euclid(2.0 * PI as f32);
        let r_norm = ((r - r_min) / r_span).clamp(0.0, 0.999);
        let phi_norm = (phi / (2.0 * PI as f32)).clamp(0.0, 0.999);
        let bin_idx = ((r_norm * 64.0) as usize) * 64 + ((phi_norm * 64.0) as usize);
        if let Some(&head) = data.bin_heads.get(bin_idx)
            && let Some(next) = data.bin_next.get_mut(i)
        {
            *next = head;
        }
        #[allow(clippy::cast_possible_wrap, reason = "index wrapping is safe here")]
        let i_i32 = i as i32;
        if let Some(head) = data.bin_heads.get_mut(bin_idx) {
            *head = i_i32;
        }
    }
}

pub fn process_particle_collisions_and_sticking(
    data: &mut ParticleSwarmData,
    disk_params: &DiskParameters,
    speed_mult: f32,
) {
    process_particle_collisions_and_sticking_impl(data, disk_params, speed_mult);
}

pub(crate) fn process_particle_collisions_and_sticking_impl(
    data: &mut ParticleSwarmData,
    disk_params: &DiskParameters,
    speed_mult: f32,
) {
    let b_mass = data.base_mass;
    for r_b in 0..64usize {
        for p_b in 0..64usize {
            let bin_idx = r_b * 64 + p_b;
            let mut curr = data.bin_heads.get(bin_idx).copied().unwrap_or(-1);

            while curr >= 0 {
                let idx_a = curr as usize;
                let mut neighbor = data.bin_next.get(idx_a).copied().unwrap_or(-1);
                let mut depth = 0;

                while neighbor >= 0 && depth < 8 {
                    let idx_b = neighbor as usize;

                    let (m_a_opt, m_b_opt) = (
                        data.masses.get(idx_a).copied(),
                        data.masses.get(idx_b).copied(),
                    );
                    if let (Some(m_a), Some(m_b)) = (m_a_opt, m_b_opt)
                        && m_a > 0.0
                        && m_b > 0.0
                    {
                        let (pos_a_opt, pos_b_opt) = (
                            data.positions.get(idx_a).copied(),
                            data.positions.get(idx_b).copied(),
                        );
                        if let (Some(pos_a), Some(pos_b)) = (pos_a_opt, pos_b_opt) {
                            let dx = pos_a[0] - pos_b[0];
                            let dy = pos_a[1] - pos_b[1];
                            let dz = pos_a[2] - pos_b[2];
                            let dist_sq = dx * dx + dy * dy + dz * dz;

                            let r_body = (pos_a[0] * pos_a[0] + pos_a[2] * pos_a[2]).sqrt();
                            let is_beyond_snowline = r_body > disk_params.snow_line_au as f32;

                            let comp_a_val = data.compositions.get(idx_a).copied();
                            let dist_to_snow = (r_body - disk_params.snow_line_au as f32).abs();
                            let snow_trap_boost = if dist_to_snow < 0.45 {
                                2.2 * (1.0 - dist_to_snow / 0.45)
                            } else {
                                0.0
                            };
                            let inner_electrostatic_boost = if r_body < 2.0 {
                                // Warm dense inner disk: electrostatic dipole sticking and high silicate/iron surface energy
                                2.4 * (1.0 - (r_body / 2.0).clamp(0.0, 1.0)) + 1.2
                            } else {
                                0.0
                            };
                            let sticky_boost = if is_beyond_snowline {
                                2.5 * (1.0 + comp_a_val.map_or(0.0, |c| c.ice_frac as f32) * 1.5)
                                    + snow_trap_boost
                            } else {
                                1.0 + snow_trap_boost + inner_electrostatic_boost
                            };
                            let r_body_safe = if r_body.is_finite() && r_body > 0.0 {
                                r_body
                            } else {
                                1.0
                            };
                            let zone_boost = if r_body_safe < 2.0 {
                                (2.0 / r_body_safe).powf(0.35).clamp(1.2, 2.5)
                            } else {
                                (r_body_safe / 1.0).powf(0.55).clamp(1.0, 4.5)
                            };
                            let m_a_safe = if m_a.is_finite() && m_a > 0.0 {
                                m_a
                            } else {
                                b_mass
                            };
                            let mass_factor = (m_a_safe / b_mass).cbrt().clamp(1.0, 6.0);
                            let speed_mult_safe = if speed_mult.is_finite() && speed_mult > 0.0 {
                                speed_mult
                            } else {
                                1.0
                            };
                            let warp_stick_boost =
                                (1.0 + speed_mult_safe.log10().max(0.0) * 0.22).min(1.8);
                            let raw_acc =
                                0.012 * sticky_boost * zone_boost * mass_factor * warp_stick_boost;
                            let r_acc = if raw_acc.is_finite() {
                                raw_acc.clamp(0.005, 0.080)
                            } else {
                                0.012
                            };

                            if dist_sq < r_acc * r_acc {
                                try_merge_particles(
                                    data,
                                    idx_a,
                                    idx_b,
                                    m_a,
                                    m_b,
                                    b_mass,
                                    is_beyond_snowline,
                                );
                            }
                        }
                    }
                    neighbor = data.bin_next.get(neighbor as usize).copied().unwrap_or(-1);
                    depth += 1;
                }
                curr = data.bin_next.get(curr as usize).copied().unwrap_or(-1);
            }
        }
    }
}

fn try_merge_particles(
    data: &mut ParticleSwarmData,
    idx_a: usize,
    idx_b: usize,
    m_a: f32,
    m_b: f32,
    b_mass: f32,
    is_beyond_snowline: bool,
) {
    if b_mass > 0.0 && m_a >= 32.0 * b_mass {
        return;
    }
    let (vel_a_opt, vel_b_opt) = (
        data.velocities.get(idx_a).copied(),
        data.velocities.get(idx_b).copied(),
    );
    let (Some(vel_a), Some(vel_b)) = (vel_a_opt, vel_b_opt) else {
        return;
    };

    let dvx = vel_a[0] - vel_b[0];
    let dvy = vel_a[1] - vel_b[1];
    let dvz = vel_a[2] - vel_b[2];
    let v_rel_sq = dvx * dvx + dvy * dvy + dvz * dvz;

    let v_crit = if is_beyond_snowline { 0.85 } else { 0.50 };
    if v_rel_sq >= v_crit * v_crit {
        return;
    }

    let stick_prob = if is_beyond_snowline { 0.90 } else { 0.75 };
    if fastrand::f32() >= stick_prob {
        return;
    }

    let merged_vel = [
        (vel_a[0] * m_a + vel_b[0] * m_b) / (m_a + m_b),
        (vel_a[1] * m_a + vel_b[1] * m_b) / (m_a + m_b),
        (vel_a[2] * m_a + vel_b[2] * m_b) / (m_a + m_b),
    ];

    let comp_a_val = data.compositions.get(idx_a).copied();
    let comp_b_val = data.compositions.get(idx_b).copied();
    let (Some(comp_a), Some(comp_b)) = (comp_a_val, comp_b_val) else {
        return;
    };

    let mut merged_comp = comp_a.mass_weighted_merge(f64::from(m_a), &comp_b, f64::from(m_b));
    if is_beyond_snowline && (m_a + m_b) > (2.0 * b_mass) {
        merged_comp.gas_frac = (merged_comp.gas_frac + 0.06).min(0.92);
        merged_comp.ice_frac = (merged_comp.ice_frac * 0.95).max(0.05);
    }

    let temp_a = data.temperatures.get(idx_a).copied().unwrap_or(300.0);
    let temp_b = data.temperatures.get(idx_b).copied().unwrap_or(300.0);
    let merged_temp = temp_a.max(temp_b) + 75.0;

    if let Some(m_slot) = data.masses.get_mut(idx_a) {
        *m_slot += m_b;
    }
    if let Some(v_slot) = data.velocities.get_mut(idx_a) {
        *v_slot = merged_vel;
    }
    if let Some(c_slot) = data.compositions.get_mut(idx_a) {
        *c_slot = merged_comp;
    }
    if let Some(t_slot) = data.temperatures.get_mut(idx_a) {
        *t_slot = merged_temp;
    }

    let (br, bg, bb) = blackbody_to_srgb(f64::from(merged_temp));
    let (cr, cg, cb) = merged_comp.visual_color_tint();
    if let Some(col_slot) = data.colors.get_mut(idx_a) {
        *col_slot = [
            (br * 0.4 + cr * 0.85).clamp(0.4, 1.4),
            (bg * 0.4 + cg * 0.85).clamp(0.35, 1.4),
            (bb * 0.4 + cb * 0.85).clamp(0.3, 1.4),
            1.0,
        ];
    }

    if let Some(m_slot) = data.masses.get_mut(idx_b) {
        *m_slot = 0.0;
    }
    if let Some(p_slot) = data.positions.get_mut(idx_b) {
        *p_slot = [0.0, -5000.0, 0.0];
    }
    if let Some(v_slot) = data.velocities.get_mut(idx_b) {
        *v_slot = [0.0, 0.0, 0.0];
    }
}
