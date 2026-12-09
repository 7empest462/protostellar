//! Natural-Satellite Dynamics: Hill-Sphere Capture, Laplace Mean-Motion Resonances,
//! Outward/Inward Tidal Migration, Host Obliquity Stabilization & Mutual Eclipses (Milestone 25).

use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::simulation::components::celestial::{
    CelestialBody, CentralStar, Mass, Radius, SatelliteOf, SimPosition, SimVelocity, SpinState,
};
use crate::simulation::resources::{SimTime, TimeWarp};
use crate::utils::constants::G_ASTRO;

/// Detected mutual moon-on-moon or moon-on-planet eclipse event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MutualEclipseEvent {
    pub epoch_yr: f64,
    pub occulter_name: String,
    pub target_name: String,
    /// Fractional stellar flux dip experienced by `target_name` (`0.0..=1.0`).
    pub eclipse_depth_frac: f64,
}

/// Detected mean-motion resonance lock between sibling moons around a host planet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonResonanceLock {
    pub host_name: String,
    pub inner_moon: String,
    pub outer_moon: String,
    pub ratio_label: String,
    pub period_ratio: f64,
}

/// System-wide diagnostic resource tracking natural-satellite resonances, migration, and mutual eclipses.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
pub struct MoonSystemDynamicsState {
    pub resonance_locks: Vec<MoonResonanceLock>,
    pub recent_eclipses: Vec<MutualEclipseEvent>,
    pub total_eclipses_observed: u32,
    pub cumulative_migration_au: f64,
}

/// Evaluates whether a passing minor body satisfies Hill-sphere tidal/gas-drag capture criteria.
///
/// Requires the body to lie deep inside the host's Hill sphere ($r < 0.5\,R_H$) and have
/// negative effective specific orbital energy after `drag_dissipation_frac` energy loss.
#[must_use]
pub fn evaluate_moon_capture_criteria(
    rel_pos_au: DVec3,
    rel_vel_au_yr: DVec3,
    host_mass_solar: f64,
    host_hill_radius_au: f64,
    drag_dissipation_frac: f64,
) -> bool {
    let r = rel_pos_au.length();
    if r <= 1e-9 || r > host_hill_radius_au * 0.50 {
        return false;
    }
    let mu = G_ASTRO * host_mass_solar.max(1e-12);
    let kinetic =
        0.5 * rel_vel_au_yr.length_squared() * (1.0 - drag_dissipation_frac.clamp(0.0, 0.95));
    let potential = -mu / r;
    kinetic + potential < 0.0
}

/// Computes secular tidal orbital migration rate $\mathrm{d}a/\mathrm{d}t$ (AU / yr) for a moon.
///
/// Uses the classic Darwin-Goldreich tidal torque scaling:
/// $$\frac{\mathrm{d}a}{\mathrm{d}t} = \pm 3\,\frac{k_2}{Q}\,\frac{m_{\text{moon}}}{M_{\text{host}}}\left(\frac{R_{\text{host}}}{a}\right)^5 n\,a$$
/// Positive (outward migration, e.g. Earth–Moon) when the host spins faster than the moon orbits;
/// negative (inward decay, e.g. Mars–Phobos) when below synchronous orbit or retrograde.
#[must_use]
pub fn compute_tidal_migration_da_dt(
    semi_major_axis_au: f64,
    host_mass_solar: f64,
    moon_mass_solar: f64,
    host_radius_au: f64,
    host_spin_faster_than_orbit: bool,
    k2_over_q: f64,
) -> f64 {
    let a = semi_major_axis_au.max(host_radius_au * 1.15).max(1e-6);
    let mu = G_ASTRO * (host_mass_solar + moon_mass_solar).max(1e-12);
    let mean_motion = (mu / (a * a * a)).sqrt(); // rad / yr
    let mass_ratio = (moon_mass_solar / host_mass_solar.max(1e-12)).clamp(0.0, 0.5);
    let r_over_a_5 = (host_radius_au / a).clamp(0.0, 0.9).powi(5);
    let sign = if host_spin_faster_than_orbit {
        1.0
    } else {
        -1.0
    };
    sign * 3.0 * k2_over_q.clamp(1e-7, 0.5) * mass_ratio * r_over_a_5 * mean_motion * a
}

/// Computes how strongly a large natural satellite stabilizes its host planet's axial obliquity (`0.0..=1.0`).
///
/// Earth's Moon ($m/M \approx 0.0123$) yields a high stabilization score (`~0.85+`), suppressing chaotic
/// multi-million-year obliquity excursions.
#[must_use]
pub fn compute_host_obliquity_stabilization(
    host_mass_solar: f64,
    moon_mass_solar: f64,
    moon_semi_major_axis_au: f64,
) -> f32 {
    let mass_ratio = (moon_mass_solar / host_mass_solar.max(1e-12)).max(0.0);
    let prox_factor = (0.00257 / moon_semi_major_axis_au.max(1e-4)).clamp(0.1, 3.0);
    let raw = (mass_ratio / 0.0123) * prox_factor.powf(0.4);
    (raw / (raw + 0.18)).clamp(0.0, 1.0) as f32
}

/// Detects near-integer Laplace / mean-motion orbital period resonances (`2:1`, `3:2`, `4:3`)
/// among sibling moons sorted by ascending orbital period.
#[must_use]
pub fn detect_laplace_resonance_ratios(
    periods_days: &[f64],
) -> Vec<(usize, usize, &'static str, f64)> {
    const TARGETS: [(&str, f64); 3] = [("2:1", 2.0), ("3:2", 1.5), ("4:3", 4.0 / 3.0)];
    let mut locks = Vec::new();
    for (i, &p_in) in periods_days.iter().enumerate() {
        if p_in <= 1e-6 {
            continue;
        }
        for (j, &p_out) in periods_days.iter().enumerate().skip(i + 1) {
            let ratio = p_out / p_in;
            for (label, target) in TARGETS {
                if (ratio - target).abs() / target <= 0.04 {
                    locks.push((i, j, label, ratio));
                    break;
                }
            }
        }
    }
    locks
}

/// Checks 3D shadow-cone overlap to detect a mutual moon-on-moon or moon-on-planet eclipse.
///
/// Returns `Some(eclipse_depth_frac)` in `(0.0, 1.0]` when `occulter` lies between `star_pos` and
/// `target_pos` and casts an umbra/penumbra across `target`'s disk.
#[must_use]
pub fn check_mutual_eclipse_geometry(
    star_pos: DVec3,
    occulter_pos: DVec3,
    occulter_radius_au: f64,
    target_pos: DVec3,
    target_radius_au: f64,
) -> Option<f64> {
    let to_target = target_pos - star_pos;
    let d_target = to_target.length();
    let to_occ = occulter_pos - star_pos;
    let d_occ = to_occ.length();
    if d_target <= 1e-6 || d_occ <= 1e-6 || d_occ >= d_target {
        return None;
    }
    let ray_dir = to_target / d_target;
    let proj = to_occ.dot(ray_dir);
    if proj <= 0.0 || proj >= d_target {
        return None;
    }
    let perp_dist = (to_occ - ray_dir * proj).length();
    let sum_r = occulter_radius_au + target_radius_au;
    if perp_dist >= sum_r || target_radius_au <= 1e-12 {
        return None;
    }
    let overlap_frac = ((sum_r - perp_dist) / (2.0 * target_radius_au)).clamp(0.0, 1.0);
    let area_ratio = (occulter_radius_au / target_radius_au).powi(2).min(1.0);
    let depth = (overlap_frac * area_ratio).clamp(1e-4, 1.0);
    Some(depth)
}

/// ECS system stepping natural-satellite tidal migration, Laplace resonance detection,
/// and mutual eclipse geometry checks.
pub fn update_moon_system_dynamics_system(
    time_warp: Option<Res<TimeWarp>>,
    sim_time: Option<Res<SimTime>>,
    mut moon_state: ResMut<MoonSystemDynamicsState>,
    stars: Query<&SimPosition, (With<CentralStar>, Without<SatelliteOf>)>,
    hosts: Query<
        (
            Entity,
            &CelestialBody,
            &Mass,
            &Radius,
            &SimPosition,
            &SimVelocity,
            Option<&SpinState>,
        ),
        Without<SatelliteOf>,
    >,
    mut moons: Query<(
        Entity,
        &CelestialBody,
        &Mass,
        &Radius,
        &mut SimPosition,
        &mut SimVelocity,
        &mut SatelliteOf,
    )>,
) {
    if time_warp
        .as_ref()
        .is_some_and(|tw| tw.is_paused && !tw.step_once)
    {
        return;
    }
    let dt_yr = sim_time.as_ref().map_or(0.0, |st| st.current_dt_yr);
    if !dt_yr.is_finite() || dt_yr <= 0.0 {
        return;
    }
    let epoch_yr = sim_time.as_ref().map_or(0.0, |st| st.elapsed_years);
    let star_pos = stars.iter().next().map_or(DVec3::ZERO, |p| p.0);

    // 1. Tidal migration & group moons by host for resonance & eclipse checks
    let mut by_host: rustc_hash::FxHashMap<Entity, Vec<(String, f64, DVec3, f64)>> =
        rustc_hash::FxHashMap::default();
    for (_ent, body, mass, rad, mut pos, mut vel, mut sat) in &mut moons {
        if let Ok((_, host_body, host_mass, host_rad, host_pos, host_vel, opt_spin)) =
            hosts.get(sat.parent)
        {
            if host_body.body_type.is_star_or_remnant() {
                continue;
            }
            let period_days = apply_moon_tidal_step(
                host_body.body_type,
                host_mass.0,
                host_rad.0,
                host_pos.0,
                host_vel.0,
                opt_spin,
                mass.0,
                &mut pos.0,
                &mut vel.0,
                &mut sat,
                dt_yr,
                &mut moon_state.cumulative_migration_au,
            );

            // Check moon-on-planet eclipse
            if let Some(depth) =
                check_mutual_eclipse_geometry(star_pos, pos.0, rad.0, host_pos.0, host_rad.0)
            {
                record_eclipse(
                    &mut moon_state,
                    epoch_yr,
                    &body.name,
                    &host_body.name,
                    depth,
                );
            }

            by_host.entry(sat.parent).or_default().push((
                body.name.clone(),
                period_days,
                pos.0,
                rad.0,
            ));
        }
    }

    // 2. Detect Laplace resonances & moon-on-moon mutual eclipses
    moon_state.resonance_locks.clear();
    for (host_ent, mut siblings) in by_host {
        if siblings.len() < 2 {
            continue;
        }
        siblings.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let host_name = hosts
            .get(host_ent)
            .map_or_else(|_| "Host".to_string(), |(_, b, ..)| b.name.clone());
        let periods: Vec<f64> = siblings.iter().map(|s| s.1).collect();
        for (i, j, label, ratio) in detect_laplace_resonance_ratios(&periods) {
            if let (Some(in_m), Some(out_m)) = (siblings.get(i), siblings.get(j)) {
                moon_state.resonance_locks.push(MoonResonanceLock {
                    host_name: host_name.clone(),
                    inner_moon: in_m.0.clone(),
                    outer_moon: out_m.0.clone(),
                    ratio_label: label.to_string(),
                    period_ratio: ratio,
                });
            }
        }
        for (i, occ) in siblings.iter().enumerate() {
            for (j, tgt) in siblings.iter().enumerate() {
                if i == j {
                    continue;
                }
                if let Some(depth) =
                    check_mutual_eclipse_geometry(star_pos, occ.2, occ.3, tgt.2, tgt.3)
                {
                    record_eclipse(&mut moon_state, epoch_yr, &occ.0, &tgt.0, depth);
                }
            }
        }
    }
}

fn record_eclipse(
    state: &mut MoonSystemDynamicsState,
    epoch_yr: f64,
    occulter: &str,
    target: &str,
    depth: f64,
) {
    let dup = state.recent_eclipses.iter().rev().take(6).any(|e| {
        e.occulter_name == occulter
            && e.target_name == target
            && (epoch_yr - e.epoch_yr).abs() < 0.02
    });
    if dup {
        return;
    }
    state.total_eclipses_observed = state.total_eclipses_observed.saturating_add(1);
    state.recent_eclipses.push(MutualEclipseEvent {
        epoch_yr,
        occulter_name: occulter.to_string(),
        target_name: target.to_string(),
        eclipse_depth_frac: depth,
    });
    if state.recent_eclipses.len() > 8 {
        state.recent_eclipses.remove(0);
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Updates moon Keplerian state and tidal migration metrics in a single coherent step"
)]
fn apply_moon_tidal_step(
    host_type: crate::simulation::components::celestial::BodyType,
    host_mass: f64,
    host_rad: f64,
    host_pos: DVec3,
    host_vel: DVec3,
    opt_spin: Option<&SpinState>,
    moon_mass: f64,
    moon_pos: &mut DVec3,
    moon_vel: &mut DVec3,
    sat: &mut SatelliteOf,
    dt_yr: f64,
    cumulative_migration_au: &mut f64,
) -> f64 {
    let mu = G_ASTRO * (host_mass + moon_mass).max(1e-12);
    let a_old = sat.semi_major_axis_au.max(host_rad * 1.2);
    let period_yr = std::f64::consts::TAU * (a_old * a_old * a_old / mu).sqrt();
    let period_days = period_yr * 365.25;
    let host_spin_faster = opt_spin.is_none_or(|s| {
        s.axial_tilt_degrees < 90.0
            && s.rotation_period_hours > 0.0
            && (s.rotation_period_hours / 24.0) < period_days
    });
    let k2_over_q = if matches!(
        host_type,
        crate::simulation::components::celestial::BodyType::GasGiant
            | crate::simulation::components::celestial::BodyType::IceGiant
    ) {
        4.0e-5
    } else {
        0.025
    };
    let da_dt = compute_tidal_migration_da_dt(
        a_old,
        host_mass,
        moon_mass,
        host_rad,
        host_spin_faster,
        k2_over_q,
    );
    let da = (da_dt * dt_yr).clamp(-a_old * 1.0e-4, a_old * 1.0e-4);
    let a_new = (a_old + da).max(host_rad * 1.15);
    let scale = a_new / a_old;
    if (scale - 1.0).abs() > 1e-12 {
        let rel_pos = *moon_pos - host_pos;
        let rel_vel = *moon_vel - host_vel;
        *moon_pos = host_pos + rel_pos * scale;
        *moon_vel = host_vel + rel_vel / scale.sqrt();
        sat.semi_major_axis_au = a_new;
        sat.orbital_period_years =
            (std::f64::consts::TAU * (a_new * a_new * a_new / mu).sqrt()).max(1e-6);
    }
    *cumulative_migration_au += (a_new - a_old).abs();
    period_days
}
