//! Gravitational acceleration, aerodynamic drag, and planetary migration forces.

use bevy::math::DVec3;
use bevy::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;
use wide::f64x4;

use crate::simulation::components::*;
use crate::simulation::resources::*;
use crate::utils::constants::*;

use super::integrator::*;

/// Spatial-grid near field used together with the GPU far-field gravity (GMC cluster).
pub struct GmcNearField<'a> {
    /// Reciprocal of the grid cell size (cell size == near radius).
    pub inv_cell: f64,
    /// Squared near radius; pairs closer than this are integrated exactly on the CPU.
    pub near_sq: f64,
    /// Indices into `massive_data`, bucketed by cell (central star excluded).
    pub grid: &'a FxHashMap<(i32, i32, i32), SmallVec<[usize; 8]>>,
    /// Index of the central star inside `massive_data`, always evaluated exactly.
    pub star_slot: Option<usize>,
    /// Latest GPU far-field acceleration per body.
    pub far_acc: &'a FxHashMap<Entity, DVec3>,
}

/// Grid cell containing `pos` for the given reciprocal cell size.
pub fn grid_cell(pos: DVec3, inv_cell: f64) -> (i32, i32, i32) {
    (
        (pos.x * inv_cell).floor() as i32,
        (pos.y * inv_cell).floor() as i32,
        (pos.z * inv_cell).floor() as i32,
    )
}

fn compute_gmc_cluster_acc(
    pos: DVec3,
    vel: DVec3,
    b_mass: f64,
    b_type: BodyType,
    cluster_com_mass: (DVec3, f64),
    elapsed_years: f64,
) -> DVec3 {
    let mut pert_acc = DVec3::ZERO;
    let (cluster_com, _cluster_stellar_mass) = cluster_com_mass;
    let r_vec = pos - cluster_com;
    let r_len = r_vec.length();
    let r_core = 65.0;
    // Uncollapsed gaseous cloud core only (50 M_sun); individual stars are summed pairwise.
    let total_core_mass = 50.0;
    let cloud_pull =
        -(G_ASTRO * total_core_mass / (r_len * r_len + r_core * r_core).powf(1.5)) * r_vec;
    pert_acc += cloud_pull;

    // Dark Matter NFW Halo to hold the galaxy structure together in the outer reaches
    let dark_matter_mass =
        crate::simulation::scenarios::molecular_cloud::GMC_DARK_MATTER_MASS_SOLAR;
    let r_s = crate::simulation::scenarios::molecular_cloud::GMC_NFW_SCALE_RADIUS_AU;
    let x = r_len / r_s;
    if x > 1e-4 {
        let ln_1p_x = (1.0 + x).ln();
        let mass_enclosed = dark_matter_mass * (ln_1p_x - x / (1.0 + x));
        pert_acc += -(G_ASTRO * mass_enclosed / (r_len * r_len)) * (r_vec / r_len);
    }

    if b_type.is_remnant() || b_mass >= 2.0 {
        pert_acc += gmc_dynamical_friction_acc(b_type, pos, vel, b_mass, cluster_com);
    }

    // Lin-Shu logarithmic spiral density wave gravitational perturbation
    pert_acc += gmc_spiral_density_wave_acc(pos - cluster_com, elapsed_years);
    pert_acc
}

fn compute_gas_drag_acc(
    pos: DVec3,
    vel: DVec3,
    b_mass: f64,
    b_type: BodyType,
    config: &SimulationConfig,
    star_mass: f64,
) -> DVec3 {
    let mut pert_acc = DVec3::ZERO;
    if config.enable_gas_drag && config.gas_density_scale > 0.001 {
        let r_cyl = (pos.x * pos.x + pos.z * pos.z).sqrt().max(0.005);
        let v_k = (G_ASTRO * star_mass / r_cyl).sqrt();
        let v_gas_mag = v_k * 0.998;
        let phi = pos.z.atan2(pos.x);
        let v_gas = DVec3::new(-v_gas_mag * phi.sin(), 0.0, v_gas_mag * phi.cos());

        let rel_v = vel - v_gas;
        let rel_speed = rel_v.length();
        let gas_density = 1e-4 * (r_cyl / 1.0).powf(-2.25) * f64::from(config.gas_density_scale);

        let m_earth = b_mass / EARTH_MASS_SOLAR;
        let inertia_suppression = (1.0 / (1.0 + m_earth * 150.0)).clamp(0.0, 1.0);
        let drag_coeff = 0.025 * gas_density * inertia_suppression;
        pert_acc -= drag_coeff * rel_speed * rel_v;

        let r_unit = DVec3::new(pos.x / r_cyl, 0.0, pos.z / r_cyl);
        let v_radial = vel.dot(r_unit);
        let damp_rate = 0.08 * gas_density * inertia_suppression;
        pert_acc -= r_unit * (v_radial * damp_rate);
        pert_acc.y -= vel.y * damp_rate * 2.0;
    }

    if matches!(b_type, BodyType::DustGrain) {
        let r_cyl = (pos.x * pos.x + pos.z * pos.z).sqrt().max(0.005);
        if r_cyl < 2.0 && config.gas_density_scale < 0.95 {
            let r_unit = DVec3::new(pos.x / r_cyl, 0.0, pos.z / r_cyl);
            let push_mag =
                0.35 * (1.0 - (r_cyl / 2.0)).max(0.0) / (1.0 + b_mass / (EARTH_MASS_SOLAR * 0.001));
            pert_acc += r_unit * push_mag;
        }
    }
    pert_acc
}

fn compute_smbh_halo_and_friction_pull(
    r_vec: DVec3,
    dist: f64,
    _dist_sq: f64,
    _eff_softening_sq: f64,
    vel: DVec3,
    m_vel: DVec3,
    b_mass: f64,
    m_mass: f64,
) -> DVec3 {
    let m_halo = if m_mass > 50_000_000.0 {
        1.4e12
    } else {
        1.0e12
    };
    let rs = 50_000.0;
    // Unified 500 AU NFW halo core softening (r_sq + 250_000) matching GPU `nbody_galaxy.wgsl`
    let halo_r_sq = r_vec.length_squared() + 250_000.0;
    let halo_r = halo_r_sq.sqrt();
    let x = halo_r / rs;
    let ln_term = (1.0 + x).ln();
    let mass_enc = m_halo * (ln_term - x / (1.0 + x));
    let mut pull = -(r_vec / halo_r) * (G_ASTRO * mass_enc / halo_r_sq);

    // Chandrasekhar dynamical friction as two dark matter halos interpenetrate (SMBH–SMBH pairs only)
    let r_halo_overlap = 180_000.0;
    if b_mass > 1_000_000.0 && dist < r_halo_overlap {
        let v_rel = vel - m_vel;
        let overlap_frac = (1.0 - dist / r_halo_overlap).clamp(0.0, 1.0);
        let gamma = 0.045 * overlap_frac * overlap_frac;
        pull -= v_rel * gamma;
    }
    pull
}

/// Evaluates 4-wide SIMD (`wide::f64x4`) gravitational pulls and indirect frame terms
/// for a 4-body chunk of `massive_data` (excluding `m_idx == i` and `Some(m_idx) == star_index`).
#[inline]
fn accumulate_massive_chunk_simd(
    pos: DVec3,
    star_pos: DVec3,
    i: usize,
    star_index: Option<usize>,
    eff_softening_sq: f64,
    chunk: &[(DVec3, DVec3, f64, f64, usize); 4],
) -> DVec3 {
    let mut gm_lanes = [0.0_f64; 4];
    for (lane, &(_, _, m_mass, _, m_idx)) in gm_lanes.iter_mut().zip(chunk.iter()) {
        if m_idx != i && Some(m_idx) != star_index {
            *lane = G_ASTRO * m_mass;
        }
    }
    let gm = f64x4::new(gm_lanes);
    let mx = f64x4::new([chunk[0].0.x, chunk[1].0.x, chunk[2].0.x, chunk[3].0.x]);
    let my = f64x4::new([chunk[0].0.y, chunk[1].0.y, chunk[2].0.y, chunk[3].0.y]);
    let mz = f64x4::new([chunk[0].0.z, chunk[1].0.z, chunk[2].0.z, chunk[3].0.z]);
    let soft = f64x4::splat(eff_softening_sq);

    let dx = f64x4::splat(pos.x) - mx;
    let dy = f64x4::splat(pos.y) - my;
    let dz = f64x4::splat(pos.z) - mz;
    let dist_sq = (dx * dx + dy * dy + dz * dz + soft).max(f64x4::splat(1e-24));
    let dist = dist_sq.sqrt();
    let dir_scale = -gm / (dist_sq * dist);

    let mut ax = (dir_scale * dx).reduce_add();
    let mut ay = (dir_scale * dy).reduce_add();
    let mut az = (dir_scale * dz).reduce_add();

    if star_index.is_some_and(|s_idx| i != s_idx) {
        let mrx = mx - f64x4::splat(star_pos.x);
        let mry = my - f64x4::splat(star_pos.y);
        let mrz = mz - f64x4::splat(star_pos.z);
        let m_r_sq = (mrx * mrx + mry * mry + mrz * mrz + soft).max(f64x4::splat(1e-24));
        let m_dist = m_r_sq.sqrt();
        let ind_scale = -gm / (m_r_sq * m_dist);
        ax += (ind_scale * mrx).reduce_add();
        ay += (ind_scale * mry).reduce_add();
        az += (ind_scale * mrz).reduce_add();
    }

    DVec3::new(ax, ay, az)
}

#[allow(
    clippy::too_many_arguments,
    reason = "Pairwise gravity evaluator requires frame, softening, and galaxy-halo context"
)]
fn accumulate_massive_body_pulls(
    i: usize,
    body: &PhysicsBodyEntry,
    star_index: Option<usize>,
    star_pos: DVec3,
    eff_softening_sq: f64,
    massive_data: &[(DVec3, DVec3, f64, f64, usize)],
    near_field: Option<&GmcNearField>,
    is_galaxy_collision: bool,
) -> (DVec3, DVec3) {
    let pos = body.pos;
    let vel = body.vel;
    let b_mass = body.mass;
    let mut pert_acc = DVec3::ZERO;
    let mut star_acc = DVec3::ZERO;

    let far = near_field.and_then(|nf| nf.far_acc.get(&body.entity).map(|f| (nf, *f)));
    let mut accumulate_pair =
        |&(m_pos, m_vel, m_mass, _m_rad, m_idx): &(DVec3, DVec3, f64, f64, usize)| {
            if m_idx == i {
                return;
            }
            let r_vec = pos - m_pos;
            // Symmetric pairwise softening in galactic collisions: whenever either body is an
            // SMBH (> 1e6 M_sun), both bodies use 1000 AU softening so F_ij == -F_ji.
            let pair_softening_sq =
                if is_galaxy_collision && (b_mass > 1_000_000.0 || m_mass > 1_000_000.0) {
                    1_000_000.0
                } else {
                    eff_softening_sq
                };
            let dist_sq = (r_vec.length_squared() + pair_softening_sq).max(1e-24);
            let dist = dist_sq.sqrt();
            let mut pull = -(G_ASTRO * m_mass / (dist_sq * dist)) * r_vec;

            // In galactic collisions, any CPU body (SMBH, star, or planet) pulled by an SMBH
            // feels its NFW dark-matter halo (matching GPU `nbody_galaxy.wgsl`); dynamical
            // friction stays gated on SMBH–SMBH pairs.
            if is_galaxy_collision && m_mass > 1_000_000.0 {
                pull += compute_smbh_halo_and_friction_pull(
                    r_vec,
                    dist,
                    dist_sq,
                    pair_softening_sq,
                    vel,
                    m_vel,
                    b_mass,
                    m_mass,
                );
            }

            if let Some(s_idx) = star_index {
                if m_idx == s_idx {
                    let reduced_factor = if m_mass > 1e-12 {
                        (m_mass + b_mass.max(0.0)) / m_mass
                    } else {
                        1.0
                    };
                    star_acc += pull * reduced_factor;
                } else {
                    pert_acc += pull;
                    if i != s_idx {
                        let m_rel = m_pos - star_pos;
                        let m_r_sq = (m_rel.length_squared() + eff_softening_sq).max(1e-24);
                        let m_dist = m_r_sq.sqrt();
                        pert_acc -= (G_ASTRO * m_mass / (m_r_sq * m_dist)) * m_rel;
                    }
                }
            } else {
                pert_acc += pull;
            }
        };

    let has_galaxy_smbh_source =
        is_galaxy_collision && massive_data.iter().any(|&(_, _, m, _, _)| m > 1_000_000.0);
    if let Some((nf, far_acc)) = far {
        // Exact near field via the spatial grid; the GPU supplies everything beyond `near_sq`.
        if let Some(star) = nf.star_slot.and_then(|slot| massive_data.get(slot)) {
            accumulate_pair(star);
        }
        let (cx, cy, cz) = grid_cell(pos, nf.inv_cell);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(list) = nf.grid.get(&(cx + dx, cy + dy, cz + dz)) else {
                        continue;
                    };
                    for m in list.iter().filter_map(|&k| massive_data.get(k)) {
                        if (m.0 - pos).length_squared() < nf.near_sq {
                            accumulate_pair(m);
                        }
                    }
                }
            }
        }
        pert_acc += far_acc;
    } else if !has_galaxy_smbh_source && b_mass <= 1_000_000.0 && massive_data.len() >= 4 {
        // 4-wide SIMD evaluation across `massive_data` chunks of 4
        if let Some(s_idx) = star_index
            && let Some(star_entry) = massive_data.iter().find(|&&(.., m_idx)| m_idx == s_idx)
        {
            accumulate_pair(star_entry);
        }
        let mut chunks = massive_data.chunks_exact(4);
        let mut simd_acc = DVec3::ZERO;
        for slice in &mut chunks {
            if let Ok(chunk) = slice.try_into() {
                simd_acc += accumulate_massive_chunk_simd(
                    pos,
                    star_pos,
                    i,
                    star_index,
                    eff_softening_sq,
                    chunk,
                );
            }
        }
        for m in chunks.remainder() {
            if Some(m.4) != star_index {
                accumulate_pair(m);
            }
        }
        pert_acc += simd_acc;
    } else {
        for m in massive_data {
            accumulate_pair(m);
        }
    }

    (pert_acc, star_acc)
}

#[allow(
    clippy::too_many_arguments,
    reason = "Physics kernel requires all integration state explicitly for performance"
)]
pub fn compute_single_body_acc(
    i: usize,
    body: &PhysicsBodyEntry,
    config: &SimulationConfig,
    star_mass: f64,
    star_index: Option<usize>,
    softening_sq: f64,
    massive_data: &[(DVec3, DVec3, f64, f64, usize)],
    tractor: Option<(DVec3, f64)>,
    is_little_red_dot: bool,
    is_gmc_cluster: bool,
    cluster_com_mass: (DVec3, f64),
    elapsed_years: f64,
    near_field: Option<&GmcNearField>,
) -> DVec3 {
    compute_single_body_acc_with_companion(
        i,
        body,
        config,
        star_mass,
        star_index,
        softening_sq,
        massive_data,
        tractor,
        is_little_red_dot,
        is_gmc_cluster,
        cluster_com_mass,
        elapsed_years,
        near_field,
        None,
        false,
    )
}

#[allow(
    clippy::too_many_arguments,
    reason = "Physics kernel requires all integration state explicitly for performance"
)]
pub fn compute_single_body_acc_with_companion(
    i: usize,
    body: &PhysicsBodyEntry,
    config: &SimulationConfig,
    star_mass: f64,
    star_index: Option<usize>,
    softening_sq: f64,
    massive_data: &[(DVec3, DVec3, f64, f64, usize)],
    tractor: Option<(DVec3, f64)>,
    is_little_red_dot: bool,
    is_gmc_cluster: bool,
    cluster_com_mass: (DVec3, f64),
    elapsed_years: f64,
    near_field: Option<&GmcNearField>,
    inner_companion_radius: Option<f64>,
    is_galaxy_collision: bool,
) -> DVec3 {
    let mut pert_acc = DVec3::ZERO;
    let pos = body.pos;
    let vel = body.vel;
    let b_mass = body.mass;
    let b_type = body.body_type;

    if is_gmc_cluster {
        pert_acc +=
            compute_gmc_cluster_acc(pos, vel, b_mass, b_type, cluster_com_mass, elapsed_years);
    }

    if !is_gmc_cluster && !b_type.is_star_or_remnant() && b_mass <= 1_000_000.0 {
        pert_acc += compute_gas_drag_acc(pos, vel, b_mass, b_type, config, star_mass);
    }

    let eff_softening_sq = if is_gmc_cluster {
        2.25 // 1.5 AU Plummer softening between stars in the open cluster
    } else if is_galaxy_collision && b_mass > 1_000_000.0 {
        1_000_000.0 // 1000 AU softening for supermassive black holes in galactic collisions
    } else {
        softening_sq
    };

    let star_pos = if let Some(s_idx) = star_index {
        massive_data
            .iter()
            .find(|(.., idx)| *idx == s_idx)
            .map_or(DVec3::ZERO, |(p, ..)| *p)
    } else {
        DVec3::ZERO
    };

    let (pair_pert_acc, star_acc) = accumulate_massive_body_pulls(
        i,
        body,
        star_index,
        star_pos,
        eff_softening_sq,
        massive_data,
        near_field,
        is_galaxy_collision,
    );
    pert_acc += pair_pert_acc;

    if let Some((t_pos, t_mass)) = tractor {
        let r_vec = pos - t_pos;
        let dist_sq = r_vec.length_squared() + eff_softening_sq;
        let dist = dist_sq.sqrt();
        pert_acc -= (G_ASTRO * t_mass / (dist_sq * dist)) * r_vec;
    }

    let use_kepler = !is_gmc_cluster
        && !is_galaxy_collision
        && star_index.is_some()
        && should_use_kepler_splitting(
            pos,
            vel,
            body.mass,
            b_type,
            star_pos,
            star_mass,
            inner_companion_radius,
        );
    let mut acc = if use_kepler {
        pert_acc
    } else {
        pert_acc + star_acc
    };

    let acc_mag = acc.length();
    let max_acc = if star_mass > 100_000.0 {
        1.0e12
    } else if is_little_red_dot {
        25_000_000.0
    } else if is_gmc_cluster {
        // Bound cluster accelerations safely above real OB/IMBH gravity without truncating Plummer-softened pulls
        5_000.0
    } else {
        500_000.0
    };
    if acc_mag > max_acc {
        acc *= max_acc / acc_mag;
    }

    if acc.is_finite() { acc } else { DVec3::ZERO }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Planetary LHB migration system gates on scenario flags"
)]
pub fn apply_planetary_migration_and_lhb(
    body_data: &mut [PhysicsBodyEntry],
    lhb_state: &mut crate::game::phases::LateHeavyBombardmentState,
    jupiter_entity: Option<Entity>,
    saturn_entity: Option<Entity>,
    ice_giant_entities: &FxHashSet<Entity>,
    sub_dt: f64,
    step_idx: usize,
    is_compact_system: bool,
    is_gmc_cluster: bool,
    is_galaxy_collision: bool,
) {
    if is_compact_system || is_gmc_cluster || is_galaxy_collision || !lhb_state.is_active {
        return;
    }
    lhb_state.time_active_years += sub_dt;
    let progress = (lhb_state.time_active_years / 2500.0).clamp(0.0, 1.0);
    lhb_state.migration_progress = progress;

    let jupiter_idx = jupiter_entity.and_then(|je| {
        body_data
            .iter()
            .enumerate()
            .find(|(_, b)| b.entity == je)
            .map(|(i, b)| (i, (b.pos.x * b.pos.x + b.pos.z * b.pos.z).sqrt()))
    });
    let saturn_idx = saturn_entity.and_then(|se| {
        body_data
            .iter()
            .enumerate()
            .find(|(_, b)| b.entity == se)
            .map(|(i, b)| (i, (b.pos.x * b.pos.x + b.pos.z * b.pos.z).sqrt()))
    });

    if let (Some((j_i, r_j)), Some((s_i, r_s))) = (jupiter_idx, saturn_idx) {
        let p_ratio = (r_s / r_j.max(0.1)).powf(1.5);
        lhb_state.resonance_ratio = p_ratio;

        if (p_ratio >= 2.0 || progress >= 0.05) && !lhb_state.resonance_crossed {
            lhb_state.resonance_crossed = true;
            let v_j = body_data.get(j_i).map(|b| b.vel);
            let v_s = body_data.get(s_i).map(|b| b.vel);
            if let Some(v_j) = v_j
                && let Some(j_b) = body_data.get_mut(j_i)
            {
                j_b.vel += v_j.cross(DVec3::Y).normalize_or_zero() * (0.02 * v_j.length());
            }
            if let Some(v_s) = v_s
                && let Some(s_b) = body_data.get_mut(s_i)
            {
                s_b.vel -= v_s.cross(DVec3::Y).normalize_or_zero() * (0.03 * v_s.length());
            }
        }

        if r_j > 5.2
            && progress < 0.95
            && let Some(j_b) = body_data.get_mut(j_i)
        {
            let v_dir = j_b.vel.normalize_or_zero();
            j_b.acc -= v_dir * 0.0004;
        }
        if r_s < 9.58
            && progress < 0.95
            && let Some(s_b) = body_data.get_mut(s_i)
        {
            let v_dir = s_b.vel.normalize_or_zero();
            s_b.acc += v_dir * 0.0006;
        }
    } else if progress >= 0.05 && !lhb_state.resonance_crossed {
        lhb_state.resonance_crossed = true;
    }

    for (i, b) in body_data.iter_mut().enumerate() {
        let r = (b.pos.x * b.pos.x + b.pos.z * b.pos.z).sqrt();
        let v_dir = b.vel.normalize_or_zero();

        if matches!(b.body_type, BodyType::IceGiant) || ice_giant_entities.contains(&b.entity) {
            if r < 32.0 && progress < 0.95 {
                b.acc += v_dir * 0.0012;
            }
        } else if matches!(b.body_type, BodyType::Asteroid | BodyType::Planetesimal)
            && (1.9..=3.8).contains(&r)
        {
            if lhb_state.resonance_crossed && progress < 0.92 {
                let inward = -b.pos.normalize_or_zero();
                let retrograde = -v_dir;
                let inclination_perturb = DVec3::new(0.0, ((i % 7) as f64 - 3.0) * 0.05, 0.0);
                let kick_dir =
                    (inward * 0.65 + retrograde * 0.35 + inclination_perturb).normalize_or_zero();
                b.acc += kick_dir * 0.006;
                if step_idx == 0 && lhb_state.scattered_bodies.insert(b.entity) {
                    lhb_state.comets_scattered = lhb_state.scattered_bodies.len().min(100_000);
                }
            }
        } else if matches!(
            b.body_type,
            BodyType::Comet | BodyType::Planetesimal | BodyType::Asteroid
        ) && r >= 12.0
            && lhb_state.resonance_crossed
            && progress < 0.92
        {
            let inward = -b.pos.normalize_or_zero();
            let retrograde = -v_dir;
            let inclination_perturb = DVec3::new(0.0, (i % 5) as f64 * 0.08 - 0.16, 0.0);
            let kick_dir =
                (inward * 0.80 + retrograde * 0.20 + inclination_perturb).normalize_or_zero();
            b.acc += kick_dir * 0.0055;
            if step_idx == 0 && lhb_state.scattered_bodies.insert(b.entity) {
                lhb_state.comets_scattered = lhb_state.scattered_bodies.len().min(100_000);
            }
        }
    }
}

/// Computes Chandrasekhar dynamical friction deceleration for massive stars and remnants
/// moving through the Giant Molecular Cloud background gas.
///
/// Formula: a_DF = -4 * pi * G^2 * M * rho(r) * ln(Lambda) * [erf(X) - 2X/sqrt(pi) * exp(-X^2)] / v^3 * v
pub fn gmc_dynamical_friction_acc(
    b_type: BodyType,
    pos: DVec3,
    vel: DVec3,
    mass_solar: f64,
    center_pos: DVec3,
) -> DVec3 {
    let speed = vel.length();
    if speed < 1e-6 || mass_solar < 2.0 {
        return DVec3::ZERO;
    }

    let r_vec = pos - center_pos;
    let r_len = r_vec.length();
    let r_core = 35.0;

    // Plummer gas density profile: rho(r) = rho_0 / (1 + (r/r_c)^2)^1.5
    let rho_0 = 3.4e-11; // M_sun / AU^3
    let rho = rho_0 / (1.0 + (r_len / r_core).powi(2)).powf(1.5);

    // Typical cloud turbulent velocity dispersion: sigma_v ~ 0.15 AU/yr (~0.7 km/s)
    let sigma_v = 0.15;
    let x = speed / (std::f64::consts::SQRT_2 * sigma_v);

    // Error function approximation: erf(x) ~ tanh(1.1987 * x)
    let erf_x = (1.1987 * x).tanh();
    let f_x = (erf_x - (2.0 * x / std::f64::consts::PI.sqrt()) * (-x * x).exp()).max(0.0);

    let ln_lambda = 3.2; // Coulomb logarithm

    // Massive black holes sink very rapidly to form a galactic nucleus,
    // while ordinary stars only experience a small amount of realistic drag.
    let boost = if b_type == BodyType::BlackHole {
        80_000.0 // Supermassive black hole seeds experience extreme dynamical friction
    } else if mass_solar > 20.0 {
        800.0
    } else {
        2.0
    };

    // a_DF = -4 * pi * G^2 * M * rho * ln_lambda * (F(X) / v^3) * v
    let factor =
        4.0 * std::f64::consts::PI * G_ASTRO * G_ASTRO * mass_solar * rho * ln_lambda * boost;

    let drag_mag = factor * (f_x / (speed * speed * speed));

    if r_len > 1e-4 {
        let r_hat = r_vec / r_len;
        let v_radial = vel.dot(r_hat);
        let v_tangential = vel - r_hat * v_radial;

        // 1. Tangential drag: rapidly removes orbital angular momentum, causing orbits to plunge inward
        let a_tan = -v_tangential * drag_mag;

        // 2. Radial motion:
        // - If moving outward (v_radial > 0), decelerate the outward escape
        // - If falling inward (v_radial <= 0), DO NOT oppose inward gravitational collapse!
        let a_rad = if v_radial > 0.0 {
            -r_hat * (v_radial * drag_mag)
        } else {
            DVec3::ZERO
        };

        // 3. Dynamical mass segregation drift: massive remnants experience inward gravitational drift toward the center of mass
        let seg_mass = if b_type == BodyType::BlackHole {
            mass_solar.max(30.0) // Black holes do not get clamped, they sink fast
        } else {
            mass_solar.clamp(2.0, 30.0)
        };
        let a_seg = -r_hat * (G_ASTRO * seg_mass * 0.18 / (r_len * r_len + 36.0));

        let mut a_tot = a_tan + a_rad + a_seg;

        // Extreme artificial orbital decay for Black Holes to ensure they plunge and merge within human gameplay time!
        if b_type == BodyType::BlackHole {
            // Remove 5% of tangential velocity per year to guarantee rapid orbit decay
            a_tot -= v_tangential * 0.20;

            // Also damp radial velocity slightly to prevent excessive slingshotting if it misses the exact center
            if v_radial < 0.0 {
                a_tot -= r_hat * (v_radial * 0.02);
            }
        }

        // When inside the central core, damp remaining speed to settle and park firmly at the COM
        let capture_radius = if b_type == BodyType::BlackHole {
            25.0
        } else {
            2.5
        };
        if r_len < capture_radius {
            // Massive damping for BHs hitting the center so they instantly park and merge
            let damping_factor = if b_type == BodyType::BlackHole {
                5.0
            } else {
                0.85
            };
            a_tot -= vel * damping_factor;
        }

        let a_mag = a_tot.length();
        if a_mag > 30.0 {
            a_tot * (30.0 / a_mag)
        } else {
            a_tot
        }
    } else {
        let a_origin = -vel * drag_mag.min(5.0);
        let a_mag = a_origin.length();
        if a_mag > 30.0 {
            a_origin * (30.0 / a_mag)
        } else {
            a_origin
        }
    }
}
/// Computes the Lin-Shu logarithmic spiral density wave gravitational perturbation.
///
/// In disk galaxies, spiral arms are rotating non-axisymmetric density wave perturbations:
///   Phi_spiral(R, phi, y, t) = -A(R, t) * cos(m * (phi - Omega_p * t) - k * ln(R / R_0)) * sech^2(y / z_0)
///
/// The acceleration is a = -grad(Phi_spiral), guiding stellar orbits into trailing grand-design spiral arms.
pub fn gmc_spiral_density_wave_acc(pos: DVec3, elapsed_years: f64) -> DVec3 {
    let r_cyl = (pos.x * pos.x + pos.z * pos.z).sqrt();
    if r_cyl < 25.0 || r_cyl > 1080.0 || elapsed_years < 600.0 {
        return DVec3::ZERO;
    }

    // Pattern speed: ~0.00028 rad/year matching expanded 1100 AU galactic disk scale
    let omega_p = 0.00028;
    let pattern_angle = omega_p * elapsed_years;

    let m = 4.0; // 4-armed grand-design spiral (Milky Way style)

    // Logarithmic trailing spiral wavenumber tuned for long sweeping arms across 110..980 AU
    let k = 7.2;
    let r_0 = 110.0; // Reference radius in AU

    let phi = pos.z.atan2(pos.x);
    // Spiral phase: xi = m * (phi - Omega_p * t) - k * ln(R / R_0)
    let xi = m * (phi - pattern_angle) - k * (r_cyl / r_0).ln();
    let sin_xi = xi.sin();
    let cos_xi = xi.cos();

    // Vertical profile: sech^2(y / z_0) = 1 / cosh^2(y / z_0)
    let z_0 = 60.0; // Vertical scale height in AU
    let y_scaled = pos.y / z_0;
    let cosh_y = y_scaled.cosh();
    let sech2_y = 1.0 / (cosh_y * cosh_y).max(1e-6);

    // Radial amplitude: vanishes at center (protects bulge/SMBH), peaks in mid-disk, tapers toward halo edge
    let r_scale = 240.0;
    let r_disk = 640.0;
    let u = r_cyl / r_scale;
    let radial_profile = (u / (1.0 + u * u)) * (-r_cyl / r_disk).exp();

    // Temporal emergence: starts gentle at ~600 yr and reaches full strength by ~2,000 yr
    let t_factor = ((elapsed_years - 600.0) / 1400.0).clamp(0.0, 1.0);
    let smooth_t = t_factor * t_factor * (3.0 - 2.0 * t_factor); // smoothstep

    if smooth_t <= 0.001 {
        return DVec3::ZERO;
    }

    // Perturbation amplitude (~12-15% of background NFW halo force)
    let a_0 = -(G_ASTRO * 950.0 * smooth_t); // Negative so particles fall into the visual arms
    let phi_amp = a_0 * radial_profile * sech2_y;

    // Derivative d(radial_profile)/dr including the exp(-r_cyl / r_disk) product-rule factor:
    let exp_disk = (-r_cyl / r_disk).exp();
    let d_rad_prof =
        exp_disk * (1.0 - u * u) / (r_scale * (1.0 + u * u).powi(2)) - radial_profile / r_disk;
    let d_phi_dr = a_0 * sech2_y * (d_rad_prof * cos_xi + radial_profile * sin_xi * (k / r_cyl));

    // (1 / R) * dPhi/dphi = - (m / R) * phi_amp * sin(xi)
    let inv_r_d_phi_dphi = -(m / r_cyl) * phi_amp * sin_xi;

    // dPhi/dy = - 2 / z_0 * tanh(y / z_0) * phi_amp * cos(xi)
    let d_phi_dy = -(2.0 / z_0) * y_scaled.tanh() * phi_amp * cos_xi;

    // a = -grad(Phi)
    let a_r = -d_phi_dr;
    let a_phi = -inv_r_d_phi_dphi;
    let a_y = -d_phi_dy;

    // Convert cylindrical (a_r, a_phi) to Cartesian (a_x, a_z) in the XZ galactic plane:
    let cos_phi = pos.x / r_cyl;
    let sin_phi = pos.z / r_cyl;

    let a_x = a_r * cos_phi - a_phi * sin_phi;
    let a_z = a_r * sin_phi + a_phi * cos_phi;

    DVec3::new(a_x, a_y, a_z)
}
