//! Deterministic headless N-body Monte Carlo batch runner, statistical aggregator,
//! scenario package (`.protostellar.json`) I/O, and CSV/JSON exporter.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use bevy::math::DVec3;
use serde::Serialize;

use crate::simulation::components::BodyType;
use crate::utils::constants::G_ASTRO;

use super::types::*;

#[derive(Clone)]
struct HeadlessBody {
    pos: DVec3,
    vel: DVec3,
    acc: DVec3,
    mass: f64,
    radius: f64,
    body_type: BodyType,
    is_central: bool,
    volatile_frac: f64,
    alive: bool,
}

fn compute_accelerations(bodies: &mut [HeadlessBody], g_eff: f64) {
    let n = bodies.len();
    for b in bodies.iter_mut() {
        b.acc = DVec3::ZERO;
    }
    let eps_sq = 1e-10_f64;
    for i in 0..n {
        let (alive_i, pos_i, mass_i) = match bodies.get(i) {
            Some(b) if b.alive => (true, b.pos, b.mass),
            _ => continue,
        };
        if !alive_i {
            continue;
        }
        for j in (i + 1)..n {
            let (pos_j, mass_j) = match bodies.get(j) {
                Some(b) if b.alive => (b.pos, b.mass),
                _ => continue,
            };
            let diff = pos_j - pos_i;
            let r2 = diff.length_squared() + eps_sq;
            let inv_r3 = 1.0 / (r2 * r2.sqrt());
            let f_dir = diff * (g_eff * inv_r3);
            if let Some(bi) = bodies.get_mut(i) {
                bi.acc += f_dir * mass_j;
            }
            if let Some(bj) = bodies.get_mut(j) {
                bj.acc -= f_dir * mass_i;
            }
        }
    }
}

/// Runs a single deterministic headless N-body simulation of `def` using Velocity-Verlet
/// integration, merger detection, ejection tracking, and habitable-zone equilibrium evaluation.
#[must_use]
pub fn run_headless_experiment_single(
    def: &ExperimentDefinition,
    run_index: u32,
    seed: u64,
    sweep_value: Option<f64>,
) -> ExperimentRunSummary {
    let save = def.to_system_save_data(seed, sweep_value);
    let g_eff = G_ASTRO * def.constants.gravity_scale.clamp(0.1, 10.0);
    let lum_scale = match (def.sweep_axis, sweep_value) {
        (ParameterSweepAxis::StarLuminosityScale, Some(v)) => v.clamp(0.1, 10.0),
        _ => def.constants.stellar_luminosity_scale.clamp(0.1, 10.0),
    };

    let mut bodies: Vec<HeadlessBody> = save
        .bodies
        .iter()
        .map(|b| HeadlessBody {
            pos: b.position,
            vel: b.velocity,
            acc: DVec3::ZERO,
            mass: b.mass.max(1e-12),
            radius: b.radius.max(1e-6),
            body_type: b.body_type,
            is_central: b.is_central_star,
            volatile_frac: b.composition.ice_frac + b.composition.gas_frac,
            alive: true,
        })
        .collect();

    let initial_planets = bodies.iter().filter(|b| b.body_type.is_planet()).count();
    let dt = def.dt_yr.clamp(1e-4, 0.05);
    let total_steps = ((def.duration_years.clamp(0.1, 500.0)) / dt).ceil() as usize;
    let total_steps = total_steps.min(12_000);

    compute_accelerations(&mut bodies, g_eff);

    let mut mergers_count = 0usize;
    let mut ejected_planets = 0usize;
    let mut first_instability_yr: Option<f64> = None;

    for step in 0..total_steps {
        let half_dt = 0.5 * dt;
        for b in &mut bodies {
            if b.alive {
                b.vel += b.acc * half_dt;
                b.pos += b.vel * dt;
            }
        }
        compute_accelerations(&mut bodies, g_eff);
        for b in &mut bodies {
            if b.alive {
                b.vel += b.acc * half_dt;
            }
        }

        // Check physical contact mergers
        let n = bodies.len();
        for i in 0..n {
            for j in (i + 1)..n {
                let (Some(bi), Some(bj)) = (bodies.get(i), bodies.get(j)) else {
                    continue;
                };
                if !bi.alive || !bj.alive {
                    continue;
                }
                let hit_r = (bi.radius + bj.radius) * 1.15;
                if (bi.pos - bj.pos).length_squared() < hit_r * hit_r {
                    let (winner, loser) = if bi.is_central || (!bj.is_central && bi.mass >= bj.mass)
                    {
                        (i, j)
                    } else {
                        (j, i)
                    };
                    let (lm, lp, lv, l_was_planet) = match bodies.get(loser) {
                        Some(lb) => (lb.mass, lb.pos, lb.vel, lb.body_type.is_planet()),
                        None => continue,
                    };
                    if let Some(wb) = bodies.get_mut(winner) {
                        let new_m = wb.mass + lm;
                        wb.pos = (wb.pos * wb.mass + lp * lm) / new_m;
                        wb.vel = (wb.vel * wb.mass + lv * lm) / new_m;
                        wb.mass = new_m;
                    }
                    if let Some(lb) = bodies.get_mut(loser) {
                        lb.alive = false;
                    }
                    mergers_count += 1;
                    if l_was_planet && first_instability_yr.is_none() {
                        first_instability_yr = Some((step as f64) * dt);
                    }
                }
            }
        }

        // Check unbound ejections every 25 steps
        if step % 25 == 24 {
            let (s_pos, s_vel, s_mass) = bodies
                .iter()
                .find(|b| b.alive && b.is_central)
                .map_or((DVec3::ZERO, DVec3::ZERO, 1.0), |s| (s.pos, s.vel, s.mass));
            for b in &mut bodies {
                if !b.alive || !b.body_type.is_planet() {
                    continue;
                }
                let r_rel = b.pos - s_pos;
                let v_rel = b.vel - s_vel;
                let r = r_rel.length();
                let eps = 0.5 * v_rel.length_squared() - g_eff * (s_mass + b.mass) / r.max(1e-6);
                if r > 80.0 || (r > 15.0 && eps > 0.0) {
                    b.alive = false;
                    ejected_planets += 1;
                    if first_instability_yr.is_none() {
                        first_instability_yr = Some((step as f64) * dt);
                    }
                }
            }
        }
    }

    summarize_headless_outcome(
        &bodies,
        g_eff,
        lum_scale,
        run_index,
        seed,
        sweep_value,
        initial_planets,
        ejected_planets,
        mergers_count,
        first_instability_yr.unwrap_or(def.duration_years),
    )
}

#[allow(
    clippy::too_many_arguments,
    reason = "Aggregates final surviving planets, habitability, eccentricities, and composition fractions"
)]
fn summarize_headless_outcome(
    bodies: &[HeadlessBody],
    g_eff: f64,
    lum_scale: f64,
    run_index: u32,
    seed: u64,
    sweep_value: Option<f64>,
    initial_planets: usize,
    ejected_planets: usize,
    mergers_count: usize,
    stability_duration_yr: f64,
) -> ExperimentRunSummary {
    let (s_pos, s_vel, s_mass) = bodies
        .iter()
        .find(|b| b.alive && b.is_central)
        .map_or((DVec3::ZERO, DVec3::ZERO, 1.0), |s| (s.pos, s.vel, s.mass));
    let star_lum = s_mass.powf(3.5).clamp(0.01, 1000.0) * lum_scale;
    let hz_inner = 0.78 * star_lum.sqrt();
    let hz_outer = 1.48 * star_lum.sqrt();

    let mut surviving_planets = 0usize;
    let mut habitable_worlds = 0usize;
    let mut ecc_sum = 0.0_f64;
    let mut ecc_count = 0usize;
    let mut inner_rocky = 0usize;
    let mut inner_total = 0usize;
    let mut outer_vol = 0usize;
    let mut outer_total = 0usize;

    for b in bodies.iter().filter(|b| b.alive && b.body_type.is_planet()) {
        surviving_planets += 1;
        let r_rel = b.pos - s_pos;
        let v_rel = b.vel - s_vel;
        let r = r_rel.length().max(1e-6);
        let mu = g_eff * (s_mass + b.mass);
        let h = r_rel.cross(v_rel);
        let e = (v_rel.cross(h) / mu.max(1e-12) - r_rel / r).length();
        let specific_e = 0.5 * v_rel.length_squared() - mu / r;
        let a = if specific_e < -1e-9 {
            (-mu / (2.0 * specific_e)).clamp(0.01, 100.0)
        } else {
            r
        };
        if e.is_finite() && e < 1.5 {
            ecc_sum += e;
            ecc_count += 1;
        }
        if a >= hz_inner
            && a <= hz_outer
            && e < 0.35
            && matches!(
                b.body_type,
                BodyType::TerrestrialPlanet | BodyType::SuperEarth
            )
        {
            habitable_worlds += 1;
        }
        if a < 2.0 {
            inner_total += 1;
            if b.volatile_frac < 0.35 {
                inner_rocky += 1;
            }
        } else {
            outer_total += 1;
            if b.volatile_frac >= 0.35 {
                outer_vol += 1;
            }
        }
    }

    ExperimentRunSummary {
        run_index,
        seed,
        sweep_value,
        initial_planets,
        surviving_planets,
        ejected_planets,
        mergers_count,
        habitable_worlds,
        mean_eccentricity: if ecc_count > 0 {
            ecc_sum / (ecc_count as f64)
        } else {
            0.0
        },
        inner_rocky_fraction: if inner_total > 0 {
            (inner_rocky as f64) / (inner_total as f64)
        } else {
            0.0
        },
        outer_volatile_fraction: if outer_total > 0 {
            (outer_vol as f64) / (outer_total as f64)
        } else {
            0.0
        },
        stability_duration_yr,
    }
}

/// Executes an entire deterministic Monte Carlo / parameter-grid batch headlessly
/// and computes distribution statistics (`mean`, `median`, `p10`, `p90`).
#[must_use]
pub fn run_headless_experiment_batch(
    def: &ExperimentDefinition,
) -> (Vec<ExperimentRunSummary>, BatchDistributionStats) {
    let n_runs = def.ensemble_runs.clamp(1, 100);
    let mut runs = Vec::with_capacity(n_runs as usize);

    for i in 0..n_runs {
        let seed = def
            .base_seed
            .wrapping_add(u64::from(i).wrapping_mul(104_729));
        let sweep_val = if def.sweep_axis == ParameterSweepAxis::RandomSeedsOnly {
            None
        } else {
            let frac = if n_runs > 1 {
                f64::from(i) / f64::from(n_runs - 1)
            } else {
                0.5
            };
            Some(def.sweep_min + frac * (def.sweep_max - def.sweep_min))
        };
        runs.push(run_headless_experiment_single(def, i, seed, sweep_val));
    }

    let stats = aggregate_batch_stats(&runs);
    (runs, stats)
}

/// Computes distribution summary statistics across a batch of [`ExperimentRunSummary`] results.
#[must_use]
pub fn aggregate_batch_stats(runs: &[ExperimentRunSummary]) -> BatchDistributionStats {
    if runs.is_empty() {
        return BatchDistributionStats::default();
    }
    let n = runs.len() as f64;
    let mut surv_sorted: Vec<f64> = runs.iter().map(|r| r.surviving_planets as f64).collect();
    surv_sorted.sort_by(f64::total_cmp);

    let percentile = |p: f64| -> f64 {
        let idx =
            ((p * ((surv_sorted.len() - 1) as f64)).round() as usize).min(surv_sorted.len() - 1);
        surv_sorted.get(idx).copied().unwrap_or(0.0)
    };

    let full_surv = runs
        .iter()
        .filter(|r| r.surviving_planets >= r.initial_planets && r.initial_planets > 0)
        .count() as f64;

    BatchDistributionStats {
        total_runs: runs.len(),
        mean_surviving_planets: runs.iter().map(|r| r.surviving_planets as f64).sum::<f64>() / n,
        median_surviving_planets: percentile(0.50),
        p10_surviving_planets: percentile(0.10),
        p90_surviving_planets: percentile(0.90),
        mean_habitable_worlds: runs.iter().map(|r| r.habitable_worlds as f64).sum::<f64>() / n,
        full_survival_rate: full_surv / n,
        mean_eccentricity: runs.iter().map(|r| r.mean_eccentricity).sum::<f64>() / n,
        total_mergers: runs.iter().map(|r| r.mergers_count).sum(),
        total_ejections: runs.iter().map(|r| r.ejected_planets).sum(),
    }
}

/// Saves a shareable `.protostellar.json` scenario/experiment package to disk.
pub fn save_experiment_package(def: &ExperimentDefinition, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(def)
        .map_err(|e| format!("Failed serializing experiment package: {e}"))?;
    fs::write(path, json).map_err(|e| format!("Failed writing {}: {e}", path.display()))
}

/// Loads a `.protostellar.json` scenario/experiment package from disk.
pub fn load_experiment_package(path: &Path) -> Result<ExperimentDefinition, String> {
    let raw =
        fs::read_to_string(path).map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("Failed parsing experiment package: {e}"))
}

#[derive(Serialize)]
struct BatchExportJson<'a> {
    definition: &'a ExperimentDefinition,
    stats: &'a BatchDistributionStats,
    runs: &'a [ExperimentRunSummary],
}

/// Exports Monte Carlo batch runs to CSV, JSON summary, and shareable `.protostellar.json` package.
pub fn export_experiment_batch_bundle(
    def: &ExperimentDefinition,
    runs: &[ExperimentRunSummary],
    stats: &BatchDistributionStats,
    target_dir: &Path,
) -> Result<Vec<String>, String> {
    fs::create_dir_all(target_dir)
        .map_err(|e| format!("Failed to create {}: {e}", target_dir.display()))?;
    let mut files = Vec::new();

    let mut csv = String::from(
        "run_index,seed,sweep_value,initial_planets,surviving_planets,ejected_planets,mergers,habitable_worlds,mean_eccentricity,inner_rocky_frac,outer_volatile_frac,stability_yr\n",
    );
    for r in runs {
        let sw = r
            .sweep_value
            .map_or_else(String::new, |v| format!("{v:.6}"));
        let _ = writeln!(
            csv,
            "{},{},{},{},{},{},{},{},{:.6},{:.4},{:.4},{:.3}",
            r.run_index,
            r.seed,
            sw,
            r.initial_planets,
            r.surviving_planets,
            r.ejected_planets,
            r.mergers_count,
            r.habitable_worlds,
            r.mean_eccentricity,
            r.inner_rocky_fraction,
            r.outer_volatile_fraction,
            r.stability_duration_yr
        );
    }
    let csv_path = target_dir.join("batch_runs.csv");
    fs::write(&csv_path, csv).map_err(|e| format!("Failed writing batch_runs.csv: {e}"))?;
    files.push(csv_path.display().to_string());

    let json_path = target_dir.join("batch_summary.json");
    let json = serde_json::to_string_pretty(&BatchExportJson {
        definition: def,
        stats,
        runs,
    })
    .map_err(|e| format!("Failed serializing batch_summary.json: {e}"))?;
    fs::write(&json_path, json).map_err(|e| format!("Failed writing batch_summary.json: {e}"))?;
    files.push(json_path.display().to_string());

    let pkg_path = target_dir.join(format!("{}.protostellar.json", def.template.slug()));
    save_experiment_package(def, &pkg_path)?;
    files.push(pkg_path.display().to_string());

    Ok(files)
}
