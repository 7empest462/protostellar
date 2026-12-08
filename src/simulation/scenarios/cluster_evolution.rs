//! Close-Binary & Open-Cluster Stellar Population Evolution (Milestone 25).
//!
//! Tracks age-dependent main-sequence turnoff lifespans, dynamical mass segregation,
//! close-binary hardening (Heggie's Law), and cluster evaporation / ejection accounting
//! across multi-star and cluster scenarios (`MolecularCloudCluster`, `AlphaCentauriTriple`, etc.).

use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::simulation::components::celestial::{
    BodyType, CelestialBody, Mass, SimPosition, SimVelocity,
};
use crate::simulation::resources::{SimTime, TimeWarp};
use crate::utils::constants::G_ASTRO;

/// Snapshot of one star/remnant used by the cluster evolution analyzer.
#[derive(Debug, Clone)]
pub struct ClusterStarSample {
    pub name: String,
    pub mass_solar: f64,
    pub pos_au: DVec3,
    pub vel_au_yr: DVec3,
    pub is_remnant: bool,
}

/// Resource tracking dynamical evolution of multi-star clusters and close binaries.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClusterEvolutionState {
    pub cluster_age_myr: f64,
    pub initial_star_count: u32,
    pub bound_star_count: u32,
    pub ejected_star_count: u32,
    pub remnant_count: u32,
    pub hardened_binary_pairs: u32,
    pub half_mass_radius_au: f64,
    /// Fraction of massive stars (`>= 2.0 M☉`) residing inside the cluster half-mass radius.
    pub mass_segregation_index: f32,
    /// Fraction of initial cluster members dynamically evaporated / unbound (`0.0..=1.0`).
    pub evaporation_fraction: f32,
}

/// Approximate main-sequence hydrogen-burning lifespan in Myr: $\tau_{\text{MS}} \approx 10{,}000 \cdot M^{-2.5}$.
#[must_use]
pub fn stellar_main_sequence_lifespan_myr(mass_solar: f64) -> f64 {
    let m = mass_solar.clamp(0.08, 120.0);
    (10_000.0 * m.powf(-2.5)).clamp(2.5, 1_000_000.0)
}

/// Evaluates cluster mass segregation, dynamical ejections, close-binary pairs, and age-dependent turnoff.
pub fn evaluate_cluster_evolution_step(
    stars: &[ClusterStarSample],
    dt_myr: f64,
    state: &mut ClusterEvolutionState,
) {
    if stars.len() < 2 {
        return;
    }
    state.cluster_age_myr += dt_myr.max(0.0);
    let n = stars.len() as u32;
    if state.initial_star_count == 0 {
        state.initial_star_count = n;
    }

    let total_mass: f64 = stars.iter().map(|s| s.mass_solar.max(0.01)).sum();
    let com_pos = stars.iter().fold(DVec3::ZERO, |acc, s| {
        acc + s.pos_au * s.mass_solar.max(0.01)
    }) / total_mass.max(1e-6);
    let com_vel = stars.iter().fold(DVec3::ZERO, |acc, s| {
        acc + s.vel_au_yr * s.mass_solar.max(0.01)
    }) / total_mass.max(1e-6);

    // Compute radial distances & half-mass radius
    let mut radial: Vec<(f64, f64, usize)> = stars
        .iter()
        .enumerate()
        .map(|(idx, s)| ((s.pos_au - com_pos).length(), s.mass_solar.max(0.01), idx))
        .collect();
    radial.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut cum_m = 0.0;
    let mut half_mass_r = 10.0;
    for &(r, m, _) in &radial {
        cum_m += m;
        if cum_m >= total_mass * 0.5 {
            half_mass_r = r.max(1.0);
            break;
        }
    }
    state.half_mass_radius_au = half_mass_r;

    // Count bound vs dynamically ejected stars, remnants, and massive-star segregation
    let mut bound = 0u32;
    let mut ejected = 0u32;
    let mut remnants = 0u32;
    let mut massive_total = 0u32;
    let mut massive_core = 0u32;

    for s in stars {
        if s.is_remnant || state.cluster_age_myr > stellar_main_sequence_lifespan_myr(s.mass_solar)
        {
            remnants += 1;
        }
        let r = (s.pos_au - com_pos).length().max(0.1);
        let v_rel_sq = (s.vel_au_yr - com_vel).length_squared();
        let v_esc_sq = 2.0 * G_ASTRO * total_mass / r;
        let is_unbound = v_rel_sq > v_esc_sq * 1.05 || r > half_mass_r * 12.0;
        if is_unbound {
            ejected += 1;
        } else {
            bound += 1;
        }
        if s.mass_solar >= 2.0 {
            massive_total += 1;
            if r <= half_mass_r {
                massive_core += 1;
            }
        }
    }

    // Count close-hardened binary pairs (negative pairwise two-body binding energy & sep < 0.25 * half_mass_r)
    let mut hard_pairs = 0u32;
    for (i, a) in stars.iter().enumerate() {
        for b in stars.iter().skip(i + 1) {
            let dr = (b.pos_au - a.pos_au).length();
            if dr <= 1e-6 || dr > (half_mass_r * 0.35).max(5.0) {
                continue;
            }
            let dv_sq = (b.vel_au_yr - a.vel_au_yr).length_squared();
            let mu = G_ASTRO * (a.mass_solar + b.mass_solar).max(1e-6);
            if 0.5 * dv_sq - mu / dr < 0.0 {
                hard_pairs += 1;
            }
        }
    }

    state.bound_star_count = bound;
    state.ejected_star_count = ejected;
    state.remnant_count = remnants;
    state.hardened_binary_pairs = hard_pairs;
    state.mass_segregation_index = if massive_total > 0 {
        massive_core as f32 / massive_total as f32
    } else {
        0.0
    };
    state.evaporation_fraction =
        (f64::from(ejected) / f64::from(state.initial_star_count.max(1))).clamp(0.0, 1.0) as f32;
}

/// ECS system updating [`ClusterEvolutionState`] whenever a multi-star or cluster scenario is active.
pub fn update_cluster_evolution_system(
    time_warp: Option<Res<TimeWarp>>,
    sim_time: Option<Res<SimTime>>,
    mut state: ResMut<ClusterEvolutionState>,
    stars: Query<(&CelestialBody, &Mass, &SimPosition, &SimVelocity)>,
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

    let samples: Vec<ClusterStarSample> = stars
        .iter()
        .filter(|(b, ..)| b.body_type.is_star_or_remnant())
        .map(|(b, m, p, v)| ClusterStarSample {
            name: b.name.clone(),
            mass_solar: m.0,
            pos_au: p.0,
            vel_au_yr: v.0,
            is_remnant: matches!(
                b.body_type,
                BodyType::WhiteDwarf
                    | BodyType::BlackDwarf
                    | BodyType::NeutronStar
                    | BodyType::BlackHole
            ),
        })
        .collect();

    if samples.len() >= 2 {
        evaluate_cluster_evolution_step(&samples, dt_yr / 1_000_000.0, &mut state);
    }
}
