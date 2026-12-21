//! Slow-roll Starobinsky inflation, Big Bang Nucleosynthesis (BBN) primordial abundances,
//! Saha/Peebles recombination ionization fraction $x_e(z)$, and BAO sound horizon $r_s(a)$.

use super::friedmann::friedmann_e_squared;
use super::types::{CMB_T0_KELVIN, CosmologyConfig, CosmologyState};

/// Hydrogen ionization energy in Kelvin ($13.5984\text{ eV} / k_B$).
const HYDROGEN_IONIZATION_K: f64 = 157_803.0;

/// Speed of light in $\text{km/s}$.
const C_KM_S: f64 = 299_792.458;

/// Starobinsky slow-roll inflation metrics `(efolds_completed, epsilon_v, tensor_to_scalar_r)`.
#[must_use]
pub fn compute_starobinsky_inflation(log10_sec: f64) -> (f64, f64, f64) {
    if log10_sec >= -32.0 {
        return (60.0, 1.0, 0.0033);
    }
    let frac = ((log10_sec + 36.0) / 4.0).clamp(0.0, 1.0);
    let efolds_done = 60.0 * frac;
    let n_rem = (60.0 - efolds_done).max(0.85);
    // Starobinsky R^2 plateau: epsilon_V ~ 3 / (4 * N^2), r = 16 * epsilon_V ~ 12 / N^2
    let epsilon = (0.75 / (n_rem * n_rem)).clamp(0.0002, 1.0);
    let r_tensor = (16.0 * epsilon).min(1.0);
    (efolds_done, epsilon, r_tensor)
}

/// Primordial Big Bang Nucleosynthesis mass/number fractions as a function of $\Omega_b h^2$.
/// Returns `(x_h_mass, y_p_he4_mass, d_over_h, li7_over_h)` calibrated to Planck 2018 / Pitrou et al. (2018).
#[must_use]
pub fn compute_bbn_abundances(omega_b_h2: f64) -> (f64, f64, f64, f64) {
    let obh2 = omega_b_h2.clamp(0.002, 0.15);
    let eta_10 = (273.9 * obh2).clamp(0.5, 45.0);
    let ratio = eta_10 / 6.10;

    // Helium-4 mass fraction Y_p: weakly logarithmic in baryon-to-photon ratio (~0.2471 at Planck)
    let y_p = (0.2471 + 0.0102 * ratio.ln()).clamp(0.12, 0.36);
    let x_h = (1.0 - y_p).clamp(0.64, 0.88);

    // Deuterium-to-hydrogen ratio: sensitive baryometer (~2.53e-5 at Planck, decreases monotonically with Omega_b)
    let d_over_h = (2.55e-5 * ratio.powf(-1.62)).clamp(1.0e-7, 5.0e-3);

    // Lithium-7 valley around eta_10 ~ 2.5, rising to ~4.7e-10 at Planck eta_10 ~ 6.1
    let li7_over_h = (1.1e-10 * (0.35 * (eta_10 / 2.6).powf(-2.1) + (eta_10 / 2.6).powf(1.85)))
        .clamp(5.0e-11, 5.0e-8);

    (x_h, y_p, d_over_h, li7_over_h)
}

/// Evaluates the Saha/Peebles free-electron ionization fraction $x_e(z)$, Thomson optical depth
/// $\tau_T(z)$, and comoving BAO sound horizon $r_s(a)$ in comoving Mpc.
#[must_use]
pub fn compute_recombination_state(z: f64, config: &CosmologyConfig) -> (f64, f64, f64) {
    let z_clamped = z.max(0.0);
    let obh2 = config.omega_b_h2();

    // Free-electron fraction x_e(z):
    // Above z = 1800, hydrogen is fully ionized (x_e = 1.0).
    // Around z_* ~ 1090 (T ~ 2970 K), Saha/Peebles two-photon bottleneck drops x_e from ~0.95 to ~2.5e-4.
    let xe = if z_clamped > 2200.0 {
        1.0
    } else {
        let t_k = (CMB_T0_KELVIN * (1.0 + z_clamped)).max(2.7255);
        // Effective Peebles bottleneck temperature factor aligns visibility peak to z_* ~ 1090
        let t_eff = t_k * 1.245;
        let n_b_cm3 = 1.123e-5 * obh2 * (1.0 + z_clamped).powi(3);
        let thermal_density = 2.415e15 * t_eff.powf(1.5);
        let rhs = (thermal_density / n_b_cm3.max(1e-12)) * (-HYDROGEN_IONIZATION_K / t_eff).exp();
        let saha_xe = if rhs > 1.0e6 {
            1.0
        } else {
            f64::midpoint(-rhs, (rhs * rhs + 4.0 * rhs).sqrt())
        };
        let freeze_floor = (2.5e-4 * (0.0224 / obh2.max(0.003))).clamp(5.0e-5, 5.0e-3);
        saha_xe.clamp(freeze_floor, 1.0)
    };

    // Thomson optical depth tau_T(z): crosses unity right at the last scattering surface z_* ~ 1090
    let tau = if z_clamped > 2000.0 {
        100.0
    } else {
        let z_norm = (z_clamped / 1090.0).max(0.0);
        (xe * z_norm.powi(3) * 4.2 * (obh2 / 0.0224)).min(100.0)
    };

    // Comoving BAO sound horizon r_s(a) = integral_0^a c_s / (a'^2 H(a')) da' in cMpc
    let a_max = (1.0 / (1.0 + z_clamped)).min(1.0 / 1090.0);
    let r_s_cmpc = compute_bao_sound_horizon_cmpc(a_max, config);

    (xe, tau, r_s_cmpc)
}

/// Integrates the comoving BAO sound horizon $r_s(a)$ in comoving Mpc up to scale factor `a_cap`.
#[must_use]
pub fn compute_bao_sound_horizon_cmpc(a_cap: f64, config: &CosmologyConfig) -> f64 {
    let a_end = a_cap.clamp(1.0e-10, 1.0e-2);
    let a_start = a_end.min(1.0e-9);
    if a_end <= a_start * 1.01 {
        return 0.0;
    }
    let h = config.little_h();
    let omega_gamma = 2.469e-5 / (h * h);
    let r_b_coeff = 0.75 * config.omega_b / omega_gamma.max(1e-8);

    let ln_lo = a_start.ln();
    let ln_hi = a_end.ln();
    let steps = 64usize;
    let d_ln = (ln_hi - ln_lo) / (steps as f64);
    let mut integral = 0.0_f64;
    for i in 0..steps {
        let a_mid = (ln_lo + (i as f64 + 0.5) * d_ln).exp();
        let e2 = friedmann_e_squared(a_mid, config);
        if e2 <= 1.0e-12 {
            break;
        }
        let r_b = r_b_coeff * a_mid;
        let c_s_over_c = 1.0 / (3.0 * (1.0 + r_b)).sqrt();
        // da / (a^2 H) = d(ln a) / (a H)
        integral += (c_s_over_c * d_ln) / (a_mid * e2.sqrt());
    }
    (C_KM_S / config.h0_km_s_mpc.max(1.0)) * integral
}

/// Synchronizes inflation, BBN, and recombination telemetry onto `state`.
pub fn sync_thermal_history_state(state: &mut CosmologyState, config: &CosmologyConfig) {
    let (efolds, eps, r_tens) = compute_starobinsky_inflation(state.log10_cosmic_seconds);
    state.inflaton_efolds = efolds;
    state.inflaton_epsilon = eps;
    state.tensor_to_scalar_r = r_tens;

    // BBN ramps smoothly from t = 1 s (log10 = 0.0) to t = 20 min (log10 = 3.08)
    let bbn_progress = ((state.log10_cosmic_seconds - 0.5) / 2.2).clamp(0.0, 1.0);
    let (x_h_f, y_p_f, d_h_f, li7_f) = compute_bbn_abundances(config.omega_b_h2());
    state.bbn_h_mass_frac = 1.0 + (x_h_f - 1.0) * bbn_progress;
    state.bbn_he4_mass_frac = y_p_f * bbn_progress;
    state.bbn_d_over_h = d_h_f * bbn_progress;
    state.bbn_li7_over_h = li7_f * bbn_progress;

    let (xe, tau, r_s) = compute_recombination_state(state.redshift, config);
    state.ionization_xe = xe;
    state.thomson_tau = tau;
    state.sound_horizon_cmpc = r_s;
}
