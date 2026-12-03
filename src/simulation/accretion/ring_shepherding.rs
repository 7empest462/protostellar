//! Real-time Shepherd Moon & 2:1 Lindblad Resonance Planetary Ring Gap Sculpting.
//!
//! Computes dynamic cleared lanes carved by moons orbiting inside a `PlanetaryRingSystem`
//! (e.g., Pan/Daphnis-style Encke/Keeler shepherd gaps) as well as 2:1 inner Lindblad
//! resonance divisions excited by nearby outer moons (Mimas -> Cassini Division).

use bevy::prelude::*;
use smallvec::SmallVec;

use crate::simulation::components::*;
use crate::simulation::resources::*;

/// 2:1 inner Lindblad resonance semi-major axis ratio ($2^{-2/3} \approx 0.62996$).
pub const LINDBLAD_2_TO_1_RATIO: f64 = 0.629_960_524_947;

/// Computes up to 4 `(normalized_radius_u, normalized_half_width)` gaps carved by bound moons
/// around a ringed host planet (`host_mass_solar`, `inner_r_au`, `outer_r_au`).
#[must_use]
pub fn compute_shepherd_ring_gaps(
    host_mass_solar: f64,
    inner_r_au: f64,
    outer_r_au: f64,
    moons: &[(f64, f64)], // (semi_major_axis_au, moon_mass_solar)
) -> ([f32; 4], [f32; 4]) {
    let mut radii = [0.0_f32; 4];
    let mut widths = [0.0_f32; 4];
    let span = outer_r_au - inner_r_au;
    if host_mass_solar <= 1e-12 || span <= 1e-8 || moons.is_empty() {
        return (radii, widths);
    }

    let mut candidates: SmallVec<[(f32, f32); 8]> = SmallVec::new();
    for &(a_moon, m_moon) in moons {
        if a_moon <= 0.0 || m_moon <= 0.0 || !a_moon.is_finite() || !m_moon.is_finite() {
            continue;
        }
        let mass_ratio = (m_moon / (3.0 * host_mass_solar)).max(1e-15);
        let r_hill = a_moon * mass_ratio.cbrt();

        // 1. Direct embedded shepherd moon clearing (~2.4 R_Hill half-width, e.g. Pan/Daphnis)
        if a_moon > inner_r_au && a_moon < outer_r_au {
            let u = ((a_moon - inner_r_au) / span) as f32;
            let w = ((r_hill * 2.4 / span) as f32).clamp(0.010, 0.065);
            if u > 0.03 && u < 0.97 {
                candidates.push((u, w));
            }
        } else {
            // 2. 2:1 Inner Lindblad Resonance gap (e.g. Mimas carving Cassini Division at 0.63 * a_moon)
            let a_res = a_moon * LINDBLAD_2_TO_1_RATIO;
            if a_res > inner_r_au && a_res < outer_r_au {
                let u = ((a_res - inner_r_au) / span) as f32;
                let w = ((r_hill * 1.4 / span) as f32).clamp(0.009, 0.048);
                if u > 0.04 && u < 0.96 {
                    candidates.push((u, w));
                }
            }
        }
    }

    // Prioritize strongest/widest gaps and pack up to 4 non-overlapping slots
    candidates.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut slot = 0usize;
    for (u, w) in candidates {
        if slot >= 4 {
            break;
        }
        let overlaps = radii
            .iter()
            .take(slot)
            .any(|&existing_u| (existing_u - u).abs() < 0.035);
        if !overlaps
            && let (Some(r_slot), Some(w_slot)) = (radii.get_mut(slot), widths.get_mut(slot))
        {
            *r_slot = u;
            *w_slot = w;
            slot += 1;
        }
    }
    (radii, widths)
}

/// Bevy system that continuously updates dynamic shepherd-moon & 2:1 Lindblad resonance gaps
/// on every `PlanetaryRingSystem` based on live bound satellites.
pub fn update_shepherd_moon_ring_gaps(
    time_warp: Res<TimeWarp>,
    satellites_query: Query<(&SatelliteOf, &Mass)>,
    mut ringed_hosts: Query<(Entity, &Mass, &mut PlanetaryRingSystem)>,
) {
    if time_warp.is_paused && !time_warp.step_once {
        return;
    }
    let mut host_moons: SmallVec<[(f64, f64); 8]> = SmallVec::new();
    for (host_ent, host_mass, mut ring) in ringed_hosts.iter_mut() {
        host_moons.clear();
        for (sat, m_sat) in satellites_query.iter() {
            if sat.parent == host_ent {
                host_moons.push((sat.semi_major_axis_au, m_sat.0));
            }
        }
        let (target_r, target_w) = compute_shepherd_ring_gaps(
            host_mass.0,
            f64::from(ring.inner_radius_au),
            f64::from(ring.outer_radius_au),
            &host_moons,
        );
        ring.shepherd_gap_radii_norm = target_r;
        ring.shepherd_gap_widths_norm = target_w;
    }
}
