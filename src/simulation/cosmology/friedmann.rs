//! Curved Friedmann–Lemaître expansion solver, linear structure growth $D(a)$,
//! and hybrid logarithmic-to-physical cosmic clock.

use super::types::{
    CMB_T0_KELVIN, COSMOLOGY_SECONDS_PER_YEAR, CosmologyConfig, CosmologyEpoch, CosmologyState,
};
use std::sync::OnceLock;

/// Megaparsec in meters (`3.0856775814913673e22 m`).
const MPC_METERS: f64 = 3.085_677_581_491_367e22;
const EFFECTIVE_NEUTRINO_SPECIES: f64 = 3.044;
const NEUTRINO_TO_PHOTON_RELATIVE_DENSITY: f64 = 0.227_107_317_66;
const NEUTRINO_TEMPERATURE_TODAY_EV: f64 = 1.676e-4;
const FERMI_DIRAC_I2: f64 = 1.5 * 1.202_056_903_159_594;
const FERMI_DIRAC_I3: f64 = 5.682_196_976_983_475;
const FERMI_DIRAC_I4: f64 = 22.5 * 1.036_927_755_143_37;
const FERMI_DIRAC_I6: f64 = 708.75 * 1.008_349_277_381_923;
const NEUTRINO_RATIO_MIN_Y: f64 = 1.0e-5;
const NEUTRINO_RATIO_MAX_Y: f64 = 100.0;
const NEUTRINO_RATIO_TABLE_STEPS: usize = 512;
const FERMI_DIRAC_INTEGRATION_STEPS: usize = 400;

/// Converts $H_0$ in $\text{km s}^{-1}\text{ Mpc}^{-1}$ to $\text{s}^{-1}$.
#[must_use]
pub fn h0_per_second(config: &CosmologyConfig) -> f64 {
    (config.h0_km_s_mpc.max(1.0) * 1000.0) / MPC_METERS
}

/// Present photon density inferred from `omega_r`, which stores photons plus massless-equivalent
/// neutrinos.
#[must_use]
pub fn omega_gamma_today(config: &CosmologyConfig) -> f64 {
    config.omega_r / (1.0 + NEUTRINO_TO_PHOTON_RELATIVE_DENSITY * EFFECTIVE_NEUTRINO_SPECIES)
}

/// Thermal massive-neutrino density parameter at scale factor `a`.
///
/// The distribution is a Fermi-Dirac background with three degenerate masses. `omega_r` defines
/// the relativistic normalization; the returned density transitions continuously from radiation
/// to matter rather than counting the neutrinos as massless at every epoch.
#[must_use]
pub fn massive_neutrino_density(config: &CosmologyConfig, a: f64) -> f64 {
    let omega_gamma = omega_gamma_today(config);
    let omega_nu_relativistic =
        omega_gamma * NEUTRINO_TO_PHOTON_RELATIVE_DENSITY * EFFECTIVE_NEUTRINO_SPECIES;
    let mass_per_species = config.sum_neutrino_mass_ev.max(0.0) / 3.0;
    let y = mass_per_species * a.max(1.0e-30) / NEUTRINO_TEMPERATURE_TODAY_EV;
    omega_nu_relativistic * a.max(1.0e-30).powi(-4) * neutrino_energy_ratio(y)
}

fn neutrino_energy_ratio(y: f64) -> f64 {
    static TABLE: OnceLock<Vec<f64>> = OnceLock::new();

    if y <= NEUTRINO_RATIO_MIN_Y {
        return 1.0;
    }
    if y >= NEUTRINO_RATIO_MAX_Y {
        let integral =
            FERMI_DIRAC_I2 * y + FERMI_DIRAC_I4 / (2.0 * y) - FERMI_DIRAC_I6 / (8.0 * y.powi(3));
        return integral / FERMI_DIRAC_I3;
    }

    let table = TABLE.get_or_init(build_neutrino_energy_ratio_table);
    let log_step = (NEUTRINO_RATIO_MAX_Y / NEUTRINO_RATIO_MIN_Y).ln()
        / (NEUTRINO_RATIO_TABLE_STEPS - 1) as f64;
    let position = (y / NEUTRINO_RATIO_MIN_Y).ln() / log_step;
    let lower = (position.floor() as usize).min(NEUTRINO_RATIO_TABLE_STEPS - 2);
    let fraction = position - lower as f64;
    let Some((lower_ratio, upper_ratio)) = table
        .get(lower)
        .zip(table.get(lower.saturating_add(1)))
        .map(|(lower, upper)| (*lower, *upper))
    else {
        bevy::log::error!("Massive-neutrino lookup table is missing interpolation values at y={y}");
        return integrate_neutrino_energy(y) / FERMI_DIRAC_I3;
    };
    lower_ratio + fraction * (upper_ratio - lower_ratio)
}

fn build_neutrino_energy_ratio_table() -> Vec<f64> {
    (0..NEUTRINO_RATIO_TABLE_STEPS)
        .map(|index| {
            let fraction = index as f64 / (NEUTRINO_RATIO_TABLE_STEPS - 1) as f64;
            let y =
                NEUTRINO_RATIO_MIN_Y * (NEUTRINO_RATIO_MAX_Y / NEUTRINO_RATIO_MIN_Y).powf(fraction);
            integrate_neutrino_energy(y) / FERMI_DIRAC_I3
        })
        .collect()
}

fn integrate_neutrino_energy(y: f64) -> f64 {
    let step = 40.0 / FERMI_DIRAC_INTEGRATION_STEPS as f64;
    let mut sum = 0.0;
    for index in 0..=FERMI_DIRAC_INTEGRATION_STEPS {
        let q = index as f64 * step;
        let weight = if index == 0 || index == FERMI_DIRAC_INTEGRATION_STEPS {
            1.0
        } else if index % 2 == 0 {
            2.0
        } else {
            4.0
        };
        sum += weight * q * q * q.hypot(y) / (q.exp() + 1.0);
    }
    sum * step / 3.0
}

/// Evaluates the dimensionless squared Hubble function
/// with photons, thermal massive neutrinos, cold matter, curvature, and dark energy.
/// Returns a negative value beyond a closed universe's turnaround scale factor.
#[must_use]
pub fn friedmann_e_squared(a: f64, config: &CosmologyConfig) -> f64 {
    let a_safe = a.max(1.0e-30);
    let inv_a = 1.0 / a_safe;
    let inv_a2 = inv_a * inv_a;
    let inv_a3 = inv_a2 * inv_a;
    let inv_a4 = inv_a2 * inv_a2;
    omega_gamma_today(config) * inv_a4
        + massive_neutrino_density(config, a_safe)
        + config.omega_m * inv_a3
        + config.omega_k() * inv_a2
        + config.omega_lambda
}

/// Evaluates the Hubble parameter $H(a)$ in $\text{km s}^{-1}\text{ Mpc}^{-1}$.
#[must_use]
pub fn hubble_km_s_mpc(a: f64, config: &CosmologyConfig, is_contracting: bool) -> f64 {
    let e2 = friedmann_e_squared(a, config);
    if e2 <= 0.0 {
        return 0.0;
    }
    let sign = if is_contracting { -1.0 } else { 1.0 };
    sign * config.h0_km_s_mpc * e2.sqrt()
}

/// Computes the cosmic proper age $t(a)$ in seconds from the Big Bang to scale factor `a`
/// by integrating $\int_0^a da' / (a' H(a'))$ in $\ln a'$ coordinates.
#[must_use]
pub fn cosmic_age_seconds_at_scale_factor(a_target: f64, config: &CosmologyConfig) -> f64 {
    let a = a_target.max(1.0e-30);
    let h0_s = h0_per_second(config);
    // Analytic radiation-dominated floor for a_min = min(a, 1e-9)
    let a_min = a.min(1.0e-9);
    let t_rad_floor = if config.omega_r > 0.0 {
        0.5 * a_min * a_min / (h0_s * config.omega_r.sqrt())
    } else {
        0.0
    };
    if a <= 1.0e-9 {
        return t_rad_floor;
    }

    let ln_min = a_min.ln();
    let ln_max = a.ln();
    let steps = 256usize;
    let d_ln = (ln_max - ln_min) / (steps as f64);
    let mut sum = 0.0_f64;
    for i in 0..steps {
        let ln_mid = ln_min + (i as f64 + 0.5) * d_ln;
        let a_mid = ln_mid.exp();
        let e2 = friedmann_e_squared(a_mid, config);
        if e2 <= 1.0e-12 {
            break;
        }
        sum += d_ln / e2.sqrt();
    }
    t_rad_floor + sum / h0_s
}

/// Computes the cosmic age at redshift `z` in Gigayears ($\text{Gyr}$).
#[must_use]
pub fn cosmic_age_at_redshift_gyr(z: f64, config: &CosmologyConfig) -> f64 {
    let a = 1.0 / (1.0 + z.max(0.0));
    cosmic_age_seconds_at_scale_factor(a, config) / (COSMOLOGY_SECONDS_PER_YEAR * 1.0e9)
}

/// Finds the maximum turnaround scale factor $a_{\max}$ for a closed, recollapsing universe
/// ($\Omega_k < 0$ and $E^2(a) = 0$ has a finite root). Returns `None` for eternally expanding models.
#[must_use]
pub fn closed_universe_turnaround_scale_factor(config: &CosmologyConfig) -> Option<f64> {
    if config.omega_k() >= -1.0e-6 {
        return None;
    }
    // Scan log-spaced scale factors up to a = 50 for the first sign change of E^2(a).
    let mut a_lo = 1.0e-4_f64;
    let mut found_hi = None;
    let mut a_probe = a_lo;
    for _ in 0..240 {
        a_probe *= 1.06;
        if friedmann_e_squared(a_probe, config) <= 0.0 {
            found_hi = Some(a_probe);
            break;
        }
        a_lo = a_probe;
    }
    let mut a_hi = found_hi?;
    for _ in 0..48 {
        let mid = f64::midpoint(a_lo, a_hi);
        if friedmann_e_squared(mid, config) > 0.0 {
            a_lo = mid;
        } else {
            a_hi = mid;
        }
    }
    Some(f64::midpoint(a_lo, a_hi))
}

/// Inverts $t(a)$ to find the scale factor $a(t)$ (and whether a closed universe is contracting)
/// for a given cosmic proper time `t_sec` in seconds.
#[must_use]
pub fn scale_factor_from_cosmic_seconds(t_sec: f64, config: &CosmologyConfig) -> (f64, bool) {
    let t = t_sec.max(1.0e-36);
    let h0_s = h0_per_second(config);

    // Inflation epoch (10^-36 s to 10^-32 s): exponential de Sitter expansion over ~60 e-folds.
    if t < 1.0e-32 {
        let log_t = t.log10().clamp(-36.0, -32.0);
        let frac = (log_t + 36.0) / 4.0;
        let a_end_inf = (2.0 * h0_s * config.omega_r.max(1e-8).sqrt() * 1.0e-32).sqrt();
        let efolds_remaining = 60.0 * (1.0 - frac);
        let a = (a_end_inf * (-efolds_remaining).exp()).max(1.0e-30);
        return (a, false);
    }

    // Pure radiation era fast analytic solution (t < 10^8 s, z > 10^5).
    if t < 1.0e8 {
        let a = (2.0 * h0_s * config.omega_r.max(1e-8).sqrt() * t).sqrt();
        return (a.clamp(1.0e-30, 1.0e-3), false);
    }

    // Handle closed-universe turnaround & Big Crunch contraction symmetrically around t_max.
    if let Some(a_turn) = closed_universe_turnaround_scale_factor(config) {
        let t_turn = cosmic_age_seconds_at_scale_factor(a_turn, config);
        if t > t_turn {
            let t_mirror = (2.0 * t_turn - t).max(1.0e-12);
            let (a_contract, _) = solve_expanding_scale_factor(t_mirror, a_turn, config);
            return (a_contract, true);
        }
        return solve_expanding_scale_factor(t, a_turn, config);
    }

    solve_expanding_scale_factor(t, 4.0, config)
}

fn solve_expanding_scale_factor(t_sec: f64, a_upper: f64, config: &CosmologyConfig) -> (f64, bool) {
    let mut lo = 1.0e-9_f64;
    let mut hi = a_upper.max(1.0e-6);
    while cosmic_age_seconds_at_scale_factor(hi, config) < t_sec && hi < 100.0 {
        hi *= 2.0;
    }
    for _ in 0..42 {
        let mid = (lo * hi).sqrt();
        if cosmic_age_seconds_at_scale_factor(mid, config) < t_sec {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    ((lo * hi).sqrt(), false)
}

/// Evaluates the linear matter perturbation growth factor $D(a)$ using the
/// Carroll–Press–Turner (1992) approximation with radiation-era Meszaros suppression,
/// normalized so $D(a=1) \approx 1$ for flat Planck 2018 $\Lambda\text{CDM}$.
///
/// This scale-independent approximation does not model massive-neutrino free streaming.
#[must_use]
pub fn linear_growth_factor(a: f64, config: &CosmologyConfig) -> f64 {
    let a_safe = a.clamp(1.0e-12, 10.0);
    let e2 = friedmann_e_squared(a_safe, config);
    if e2 <= 1.0e-12 {
        return a_safe;
    }
    let om_a = (config.omega_m / (a_safe * a_safe * a_safe)) / e2;
    let ol_a = config.omega_lambda / e2;
    let denom = (om_a.max(1e-6).powf(4.0 / 7.0) - ol_a + (1.0 + 0.5 * om_a) * (1.0 + ol_a / 70.0))
        .max(0.05);
    let g_a = (2.5 * om_a / denom).clamp(0.0, 2.5);

    // Meszaros stagnation before matter-radiation equality
    let a_eq = (config.omega_r / config.omega_m.max(1e-5)).max(1.0e-7);
    let meszaros = (a_safe / (a_safe + 0.65 * a_eq)).clamp(0.0, 1.0);

    // Normalize relative to Planck g(a=1) ~ 0.787 so D(1) ~ 1.0 for fiducial model
    let raw = a_safe * g_a * meszaros;
    (raw / 0.787).max(0.0)
}

/// Classifies the active [`CosmologyEpoch`] from cosmic proper time, redshift, and contraction state.
#[must_use]
pub fn classify_cosmology_epoch(
    log10_sec: f64,
    redshift: f64,
    is_contracting: bool,
) -> CosmologyEpoch {
    if is_contracting {
        return CosmologyEpoch::BigCrunch;
    }
    if log10_sec < -30.5 {
        CosmologyEpoch::Inflation
    } else if log10_sec < 3.4 {
        CosmologyEpoch::QuarkGluonAndBbn
    } else if redshift > 1300.0 {
        CosmologyEpoch::PhotonBaryonBao
    } else if redshift > 850.0 {
        CosmologyEpoch::RecombinationCmb
    } else if redshift > 28.0 {
        CosmologyEpoch::DarkAges
    } else if redshift > 12.0 {
        CosmologyEpoch::CosmicDawnPopIII
    } else {
        CosmologyEpoch::LittleRedDotEra
    }
}

/// Advances the hybrid cosmic clock by one frame (`real_dt_secs` scaled by `warp_speed_factor`)
/// with slow, dramatic pacing during key physical events (Singularity & Inflation explosion,
/// BBN fusion, hydrogen-recombination CMB flash, and Pop-III / Little Red Dot emergence) and brisk
/// cruising across quiet intermediate stretches.
pub fn advance_hybrid_cosmic_clock(
    state: &mut CosmologyState,
    config: &CosmologyConfig,
    real_dt_secs: f64,
    warp_speed_factor: f64,
    direction_sign: f64,
) {
    let dt = real_dt_secs.clamp(0.0, 0.1) * warp_speed_factor.clamp(0.05, 16.0);
    let decades_per_sec = if state.log10_cosmic_seconds < -31.8 {
        0.26 // ~16 s to watch the singularity detonate and inflate magnificently
    } else if state.log10_cosmic_seconds < 0.4 {
        8.5 // Fast cruise across quiet early radiation era (10^-31 s -> 2 s)
    } else if state.log10_cosmic_seconds < 3.4 {
        0.48 // ~6 s to watch BBN nucleosynthesis fuse H/4He/D/7Li
    } else if state.log10_cosmic_seconds < 10.8 {
        3.4 // Brisk sweep through quiet mid-radiation era
    } else if state.log10_cosmic_seconds < 13.45 {
        0.22 // ~12 s to watch BAO ripples and the hydrogen-recombination CMB flash
    } else if state.log10_cosmic_seconds < 15.1 {
        0.72 // Smooth cruise through early Dark Ages
    } else if state.log10_cosmic_seconds < 17.28 {
        0.095 // ~22 s to watch Cosmic Web filaments, Pop-III ignition & Little Red Dots form
    } else {
        0.012 // Endless post-Cosmic-Noon sandbox: slow, steady Dark-Energy expansion
    };

    let max_log_sec = if closed_universe_turnaround_scale_factor(config).is_some() {
        17.75
    } else {
        // Stop cleanly at ~1.0 Gyr (z ≈ 5.6): Reionization complete, JWST Little Red Dots &
        // protogalactic clusters formed, right before mature spiral galaxies take over.
        16.50
    };
    state.log10_cosmic_seconds = (state.log10_cosmic_seconds
        + direction_sign * decades_per_sec * dt)
        .clamp(-36.0, max_log_sec);

    sync_friedmann_state_from_clock(state, config);
}

/// Computes the true 1:1 physical universe radius **in AU** (`1 render unit = 1 AU`)
/// and inflationary explosion flash intensity (`0..1`) from `log10_cosmic_seconds` and `a(t)`.
///
/// Because every star, black hole, Little Red Dot, and the Observable Universe share the exact
/// same true 1:1 AU coordinate space (with `f64` floating-origin rendering):
/// - Singularity (`10^-36 s`): `10^-6 AU` near-invisible pinpoint
/// - Inflation detonation (`10^-32 s`): erupts to `100,000 AU` (`~1.6 ly`)
/// - Recombination (`z = 1090`): `~2.70e12 AU` (`85 Mly` proper diameter)
/// - Cosmic Dawn (`z = 20`): `~1.40e14 AU` (`4.4 Gly` proper diameter)
/// - Little Red Dots (`z = 8.5`): `~3.10e14 AU` (`9.8 Gly` proper diameter)
/// - Present Day (`z = 0`, `a = 1`): `~2.94e15 AU` (`93.0 Gly` proper diameter)
/// - Dark Energy future (`a > 1`): expands past `1.0e16+ AU` (`300+ Gly`)
#[must_use]
pub fn compute_universe_visual_expansion(
    log10_sec: f64,
    is_contracting: bool,
    a: f64,
) -> (f64, f64) {
    // True 1:1 AU radius of the 93.0 Gly Observable Universe at a = 1.0:
    // 0.5 * 28,500 cMpc * 3.261563777e6 ly/Mpc * 63,241.077084 AU/ly ≈ 2.9393e15 AU
    const PRESENT_RADIUS_AU: f64 =
        0.5 * super::types::COSMOLOGY_BOX_SIZE_CMPC * 3_261_563.777 * 63_241.077_084_266_28;
    const SINGULARITY_RADIUS_AU: f64 = 1.0e-6;
    const INFLATION_VISUAL_RADIUS_AU: f64 = 100_000.0;

    let true_radius = (PRESENT_RADIUS_AU * a.max(0.0)).clamp(1.0e-6, 2.0e16);

    if is_contracting {
        let flash = (1.0 - (true_radius / 1.0e9).clamp(0.0, 1.0)).powi(2);
        return (true_radius.max(100.0), flash);
    }

    // Keep the singularity pointlike, then let the cinematic inflation front expand to 100,000 AU.
    // Hold that visual floor until the physical FLRW radius catches up, avoiding a sudden collapse
    // when the inflation-era scale-factor approximation transitions to radiation domination.
    let inflation_floor = if log10_sec < -31.8 {
        let u = ((log10_sec + 36.0) / 4.2).clamp(0.0, 1.0);
        SINGULARITY_RADIUS_AU + (INFLATION_VISUAL_RADIUS_AU - SINGULARITY_RADIUS_AU) * u.powf(2.6)
    } else {
        INFLATION_VISUAL_RADIUS_AU
    };
    let radius = true_radius.max(inflation_floor);

    // Let the blast ignite just after the initial singularity, peak early in inflation, then fade.
    let flash = if log10_sec < -31.8 {
        let u = ((log10_sec + 36.0) / 4.2).clamp(0.0, 1.0);
        let ignition = (u / 0.12).clamp(0.0, 1.0);
        let ignition = ignition * ignition * (3.0 - 2.0 * ignition);
        (ignition * (1.0 - 0.55 * u)).clamp(0.0, 1.0)
    } else if log10_sec < -30.0 {
        0.45
    } else {
        let fade = ((log10_sec + 30.0) / 14.0).clamp(0.0, 1.0);
        (0.45 * (1.0 - fade) * (1.0 - fade)).clamp(0.0, 1.0)
    };

    (radius, flash)
}

/// Recomputes all Friedmann quantities on `state` from its current `log10_cosmic_seconds`.
pub fn sync_friedmann_state_from_clock(state: &mut CosmologyState, config: &CosmologyConfig) {
    let t_sec = 10.0_f64.powf(state.log10_cosmic_seconds);
    state.cosmic_time_years = t_sec / COSMOLOGY_SECONDS_PER_YEAR;

    let (a, is_contracting) = scale_factor_from_cosmic_seconds(t_sec, config);
    state.scale_factor = a;
    state.is_contracting = is_contracting;
    state.redshift = (1.0 / a - 1.0).max(0.0);
    state.hubble_km_s_mpc = hubble_km_s_mpc(a, config, is_contracting);
    state.growth_factor_d = linear_growth_factor(a, config);
    state.cmb_temp_k = (CMB_T0_KELVIN * (1.0 + state.redshift)).min(1.0e28);
    state.epoch =
        classify_cosmology_epoch(state.log10_cosmic_seconds, state.redshift, is_contracting);
    let (vis_r, exp_flash) =
        compute_universe_visual_expansion(state.log10_cosmic_seconds, is_contracting, a);
    state.universe_visual_radius = vis_r;
    state.explosion_intensity = exp_flash;
}
