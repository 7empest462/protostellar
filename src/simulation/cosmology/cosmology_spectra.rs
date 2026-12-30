//! Analytical live CMB TT Angular Power Spectrum $D_\ell = \ell(\ell+1)C_\ell / 2\pi$ and
//! Linear Matter Power Spectrum $P(k)$ calculators for the `COSMOLOGY LAB` diagnostic workbench.
//!
//! Directly couples every live [`CosmologyConfig`] slider ($\Omega_{cb}$, $\Omega_\Lambda$,
//! $\Omega_b$, $\sigma_8$ amplitude, $n_s$, $\Sigma m_\nu$, and $z_{\text{re}}$) to:
//! - Acoustic horizon angle $\ell_A = \pi D_M(z_*) / r_s(z_*)$ (shifting peaks with curvature $\Omega_k$ & dark energy)
//! - Baryon-loading odd/even acoustic peak asymmetry ($R_* \propto \Omega_b h^2$)
//! - Silk photon-diffusion damping ($\ell_D$) and reionization optical depth damping ($e^{-2\tau}$)
//! - Eisenstein–Hu (1998) matter transfer function $T(k)$ with BAO wiggles
//! - Hu–Eisenstein–Tegmark massive-neutrino free-streaming small-scale suppression ($S_\nu(k)$)

use std::f64::consts::PI;

use super::bbn_recombination::compute_bao_sound_horizon_cmpc;
use super::friedmann::{friedmann_e_squared, omega_gamma_today};
use super::types::{CMB_T0_KELVIN, CosmologyConfig};

/// Number of columns in the Cosmology Lab diagnostic bar chart (shared across $x_e$, $C_\ell$, $P(k)$).
pub const COSMOLOGY_SPECTRUM_BINS: usize = 36;

/// Lowest CMB multipole plotted at bin `0`.
pub const CMB_ELL_MIN: f64 = 2.0;
/// Highest CMB multipole plotted at bin `COSMOLOGY_SPECTRUM_BINS - 1`.
pub const CMB_ELL_MAX: f64 = 2_200.0;

/// Lowest comoving wavenumber $k$ in $h\,\text{Mpc}^{-1}$ plotted at bin `0`.
pub const MATTER_K_MIN_H_MPC: f64 = 1.0e-3;
/// Highest comoving wavenumber $k$ in $h\,\text{Mpc}^{-1}$ plotted at bin `COSMOLOGY_SPECTRUM_BINS - 1`.
pub const MATTER_K_MAX_H_MPC: f64 = 5.0;

const C_KM_S: f64 = 299_792.458;

/// Summary acoustic diagnostics at recombination ($z_*$) for HUD headers and WGSL CMB shell scaling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CmbAcousticSummary {
    /// Hu & Sugiyama (1996) recombination photon-decoupling redshift $z_*$ ($\approx 1090$).
    pub z_star: f64,
    /// Comoving sound horizon at recombination $r_s(z_*)$ in comoving Mpc ($\approx 144.4\text{ cMpc}$).
    pub r_s_cmpc: f64,
    /// Transverse comoving angular diameter distance $D_M(z_*)$ in comoving Mpc.
    pub d_m_cmpc: f64,
    /// Acoustic multipole scale $\ell_A = \pi D_M(z_*) / r_s(z_*)$ ($\approx 301.5$ for Planck 2018).
    pub ell_acoustic: f64,
    /// First acoustic peak multipole $\ell_1 \approx \ell_A (1 - \phi_1)$ ($\approx 220$ for Planck 2018).
    pub ell_first_peak: f64,
    /// Baryon-to-photon momentum density ratio $R_*$ at $z_*$.
    pub baryon_loading_r_star: f64,
    /// Estimated late-time reionization Thomson optical depth $\tau_{\text{reion}}$.
    pub tau_reion: f64,
}

/// Hu & Sugiyama (1996) fitting formula for the CMB photon-decoupling redshift $z_*$.
#[must_use]
pub fn recombination_redshift_z_star(config: &CosmologyConfig) -> f64 {
    let h = config.little_h();
    let obh2 = (config.omega_b * h * h).clamp(0.002, 0.25);
    let omh2 = (config.omega_m * h * h).clamp(0.01, 1.50);
    let g1 = (0.0783 * obh2.powf(-0.238)) / (1.0 + 39.5 * obh2.powf(0.763));
    let g2 = 0.560 / (1.0 + 21.1 * obh2.powf(1.81));
    1048.0 * (1.0 + 0.00124 * obh2.powf(-0.738)) * (1.0 + g1 * omh2.powf(g2))
}

/// Computes the transverse comoving angular diameter distance $D_M(z)$ in comoving Mpc,
/// accounting for spatial curvature $\Omega_k$ (open $\sinh$, flat linear, closed $\sin$).
#[must_use]
pub fn transverse_comoving_distance_cmpc(z: f64, config: &CosmologyConfig) -> f64 {
    let z_clamped = z.max(1.0e-4);
    let a_min = (1.0 / (1.0 + z_clamped)).clamp(1.0e-8, 0.999_99);
    let ln_min = a_min.ln();
    let steps = 96usize;
    let d_ln = -ln_min / (steps as f64);
    let mut integral = 0.0_f64;
    for i in 0..steps {
        let a_mid = (ln_min + (i as f64 + 0.5) * d_ln).exp();
        let e2 = friedmann_e_squared(a_mid, config);
        if e2 <= 1.0e-12 {
            break;
        }
        // dz / E(z) = da / (a^2 E(a)) = d(ln a) / (a E(a))
        integral += d_ln / (a_mid * e2.sqrt());
    }
    let d_h = C_KM_S / config.h0_km_s_mpc.max(1.0);
    let chi = d_h * integral;
    let ok = config.omega_k();
    if ok.abs() < 1.0e-5 {
        chi
    } else if ok > 0.0 {
        let r_k = d_h / ok.sqrt();
        r_k * (chi / r_k).min(12.0).sinh()
    } else {
        let r_k = d_h / ok.abs().sqrt();
        // Clamp below pi so extreme closed universes maintain positive finite projection distance
        r_k * (chi / r_k).clamp(0.02, 2.95).sin()
    }
}

/// Evaluates recombination acoustic scale summary parameters for `config`.
#[must_use]
pub fn compute_cmb_acoustic_summary(config: &CosmologyConfig) -> CmbAcousticSummary {
    let z_star = recombination_redshift_z_star(config);
    let a_star = 1.0 / (1.0 + z_star);
    let r_s_cmpc = compute_bao_sound_horizon_cmpc(a_star, config).max(20.0);
    let d_m_cmpc = transverse_comoving_distance_cmpc(z_star, config).max(100.0);
    let ell_acoustic = (PI * d_m_cmpc / r_s_cmpc).clamp(60.0, 1_400.0);

    let omega_gamma = omega_gamma_today(config).max(1.0e-7);
    let baryon_loading_r_star = (0.75 * config.omega_b / (omega_gamma * (1.0 + z_star))).max(0.02);
    let r_rad = (1.0 + z_star) / (1.0 + config.z_equality().max(1.0));
    let phase_shift = 0.267 * (r_rad / 0.32).clamp(0.2, 4.0).powf(0.10);
    let ell_first_peak = (ell_acoustic * (1.0 - phase_shift)).clamp(40.0, 1_200.0);

    let obh2 = config.omega_b_h2();
    let z_re = config.reionization_midpoint_redshift.clamp(2.0, 25.0);
    let tau_reion = (0.0040 * (obh2 / 0.02239) * ((1.0 + z_re).powf(1.5) - 1.0)
        / (config.omega_m / 0.3136).max(0.08).sqrt())
    .clamp(0.0, 0.35);

    CmbAcousticSummary {
        z_star,
        r_s_cmpc,
        d_m_cmpc,
        ell_acoustic,
        ell_first_peak,
        baryon_loading_r_star,
        tau_reion,
    }
}

fn bin_fraction(bin: usize) -> f64 {
    (bin as f64) / ((COSMOLOGY_SPECTRUM_BINS - 1).max(1) as f64)
}

fn fraction_to_bin(frac: f64) -> usize {
    ((frac.clamp(0.0, 1.0) * ((COSMOLOGY_SPECTRUM_BINS - 1) as f64)).round() as usize)
        .min(COSMOLOGY_SPECTRUM_BINS - 1)
}

/// Maps a chart column `0..COSMOLOGY_SPECTRUM_BINS` to a $\sqrt{\ell}$-spaced CMB multipole
/// ($\ell = 2 \to 2200$), giving crisp visual resolution across both the low-$\ell$ Sachs-Wolfe
/// plateau and acoustic peaks 1 through 5.
#[must_use]
pub fn bin_to_cmb_multipole(bin: usize) -> f64 {
    let s_min = CMB_ELL_MIN.sqrt();
    let s = s_min + bin_fraction(bin) * (CMB_ELL_MAX.sqrt() - s_min);
    s * s
}

/// Maps a CMB multipole $\ell$ back to its nearest chart column `0..COSMOLOGY_SPECTRUM_BINS`.
#[must_use]
pub fn cmb_multipole_to_bin(ell: f64) -> usize {
    let s_min = CMB_ELL_MIN.sqrt();
    fraction_to_bin(
        (ell.clamp(CMB_ELL_MIN, CMB_ELL_MAX).sqrt() - s_min) / (CMB_ELL_MAX.sqrt() - s_min),
    )
}

fn smoothstep_f64(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Evaluates the CMB TT angular power spectrum $D_\ell = \frac{\ell(\ell+1)}{2\pi} C_\ell$ in $\mu\text{K}^2$.
#[must_use]
pub fn compute_cmb_tt_dl_uk2(
    ell: f64,
    config: &CosmologyConfig,
    summary: &CmbAcousticSummary,
) -> f64 {
    let l = ell.max(2.0);
    let h = config.little_h();
    let obh2 = (config.omega_b * h * h).max(0.002);
    let omh2 = (config.omega_m * h * h).max(0.01);

    let amp2 = config.fluctuation_amp_mult.clamp(0.1, 6.0).powi(2);
    let tilt = (l / 220.0).powf(config.spectral_index_ns - 1.0);

    // Reionization optical depth damps sub-horizon acoustic peaks while sparing low-l plateau
    let reion_damp = 1.0 - (1.0 - (-2.0 * summary.tau_reion).exp()) * smoothstep_f64(8.0, 45.0, l);

    // Low-l Sachs-Wolfe plateau + late Integrated Sachs-Wolfe (ISW) dark-energy rise
    let de_weight =
        config.omega_lambda.powi(2) / (config.omega_lambda.powi(2) + config.omega_m.powi(2) + 1e-6);
    let dl_sw =
        920.0 * (1.0 + 0.36 * de_weight * (2.0 / l).powf(0.85)) / (1.0 + (l / 115.0).powf(2.2));

    // Driven baryon-photon oscillator with baryon drag zero-point offset
    let r_rad = (1.0 + summary.z_star) / (1.0 + config.z_equality().max(1.0));
    let phase_shift = 0.267 * (r_rad / 0.32).clamp(0.2, 4.0).powf(0.10);
    let x = l / summary.ell_acoustic + phase_shift;
    let r_b = summary.baryon_loading_r_star;
    let baryon_shift = 0.32 * r_b / (1.0 + 0.30 * r_b);

    // cos(pi * x) = -1 at odd compression peaks (boosted by baryon_shift), +1 at even rarefaction peaks
    let osc_monopole = ((PI * x).cos() - baryon_shift).powi(2);
    let osc_doppler = 0.23 * (PI * x).sin().powi(2) / (1.0 + 0.65 * r_b);

    // Early-ISW radiation driving envelope boosting the first acoustic peak near z_eq
    let early_isw = 1.0 + 1.55 * r_rad * (-0.5 * ((x - 1.03) / 0.58).powi(2)).exp();
    let sub_horizon = (l / 72.0).powi(2) / (1.0 + (l / 72.0).powi(2));

    // Silk photon-diffusion damping envelope
    let ell_d = 1_350.0
        * (omh2 / 0.1424).powf(0.12)
        * (obh2 / 0.02239).powf(0.14)
        * (summary.ell_acoustic / 301.5);
    let silk_damp = (-(l / ell_d.max(180.0)).powf(1.32)).exp();

    let dl_acoustic =
        3_680.0 * sub_horizon * early_isw * (osc_monopole + osc_doppler) * silk_damp * reion_damp;

    (amp2 * tilt * (dl_sw + dl_acoustic)).max(1.0)
}

/// Samples normalized bar heights `[0.06, 1.0]` for the 36-bin CMB TT $D_\ell$ chart,
/// returning `(normalized_heights, multipoles_ell, summary)`.
#[must_use]
pub fn sample_cmb_cl_bins(
    config: &CosmologyConfig,
) -> (
    [f32; COSMOLOGY_SPECTRUM_BINS],
    [f64; COSMOLOGY_SPECTRUM_BINS],
    CmbAcousticSummary,
) {
    let summary = compute_cmb_acoustic_summary(config);
    let mut heights = [0.06_f32; COSMOLOGY_SPECTRUM_BINS];
    let mut ells = [CMB_ELL_MIN; COSMOLOGY_SPECTRUM_BINS];
    // Fixed reference ceiling (6500 uK^2) so live amplitude / reionization / baryon-peak changes
    // visibly raise and lower the bars rather than being auto-renormalized away.
    for i in 0..COSMOLOGY_SPECTRUM_BINS {
        let ell = bin_to_cmb_multipole(i);
        let dl = compute_cmb_tt_dl_uk2(ell, config, &summary);
        if let Some(e_slot) = ells.get_mut(i) {
            *e_slot = ell;
        }
        if let Some(h_slot) = heights.get_mut(i) {
            *h_slot = (dl / 6_500.0).clamp(0.06, 1.0) as f32;
        }
    }
    (heights, ells, summary)
}

/// Maps a chart column `0..COSMOLOGY_SPECTRUM_BINS` to a log-spaced comoving wavenumber $k$
/// in $h\,\text{Mpc}^{-1}$ ($10^{-3} \to 5.0$).
#[must_use]
pub fn bin_to_matter_wavenumber_k(bin: usize) -> f64 {
    MATTER_K_MIN_H_MPC * (MATTER_K_MAX_H_MPC / MATTER_K_MIN_H_MPC).powf(bin_fraction(bin))
}

/// Maps a comoving wavenumber $k$ ($h\,\text{Mpc}^{-1}$) to its nearest chart column `0..COSMOLOGY_SPECTRUM_BINS`.
#[must_use]
pub fn matter_wavenumber_k_to_bin(k_h_mpc: f64) -> usize {
    let ratio = k_h_mpc.clamp(MATTER_K_MIN_H_MPC, MATTER_K_MAX_H_MPC) / MATTER_K_MIN_H_MPC;
    fraction_to_bin(ratio.ln() / (MATTER_K_MAX_H_MPC / MATTER_K_MIN_H_MPC).ln())
}

/// Evaluates the linear matter power spectrum $P(k)$ in $(h^{-1}\text{Mpc})^3$ (at $z = 0$
/// growth normalization) using an Eisenstein & Hu (1998) transfer function with BAO wiggles and
/// Hu–Eisenstein–Tegmark massive-neutrino free-streaming suppression.
#[must_use]
pub fn compute_matter_power_pk(k_h_mpc: f64, config: &CosmologyConfig) -> f64 {
    let k = k_h_mpc.max(1.0e-5);
    let h = config.little_h();
    let om = config.omega_m.max(0.02);
    let ob = config.omega_b.clamp(0.001, om * 0.90);
    let omh2 = om * h * h;
    let obh2 = ob * h * h;
    let f_b = (ob / om).clamp(0.0, 0.85);

    let z_star = recombination_redshift_z_star(config);
    let r_s_cmpc = compute_bao_sound_horizon_cmpc(1.0 / (1.0 + z_star), config).max(20.0);
    let s_h = r_s_cmpc * h; // Sound horizon in h^-1 Mpc

    // Eisenstein & Hu (1998) effective shape parameter Gamma_eff with baryon suppression
    let alpha_gamma = (1.0 - 0.328 * (431.0 * omh2).max(1.1).ln() * f_b
        + 0.38 * (22.3 * omh2).max(1.05).ln() * f_b * f_b)
        .clamp(0.15, 1.25);
    let gamma_eff =
        (om * h * (alpha_gamma + (1.0 - alpha_gamma) / (1.0 + (0.43 * k * s_h).powi(4))))
            .max(0.008);

    let theta_cmb = CMB_T0_KELVIN / 2.7;
    let q = k * theta_cmb * theta_cmb / gamma_eff;
    let l0 = (2.0 * std::f64::consts::E + 1.8 * q).ln();
    let c0 = 14.2 + 731.0 / (1.0 + 62.5 * q);
    let t0 = l0 / (l0 + c0 * q * q);

    // Baryon Acoustic Oscillation (BAO) wiggle modulation damped below Silk scale
    let k_silk_h =
        (1.6 * obh2.powf(0.52) * omh2.powf(0.73) * (1.0 + (10.4 * omh2).powf(-0.95)) / h).max(0.05);
    let x_s = (k * s_h).max(1.0e-4);
    let wiggle_env = 0.42
        * f_b
        * ((x_s / 5.0).powi(2) / (1.0 + (x_s / 5.0).powi(2)))
        * (-(k / k_silk_h).powf(1.4)).exp();
    let t_k = (t0 * (1.0 + wiggle_env * x_s.sin() / x_s.powf(0.75))).max(1.0e-6);

    // Massive neutrino free-streaming suppression: S_nu(k) -> exp(-8 f_nu) on small scales (k >> k_fs)
    let m_nu = config.sum_neutrino_mass_ev.max(0.0);
    let s_nu = if m_nu > 1.0e-5 {
        let omega_nu = m_nu / (93.14 * h * h);
        let f_nu = (omega_nu / (om + omega_nu)).clamp(0.0, 0.45);
        let k_fs = 0.018 * om.sqrt() * m_nu.sqrt();
        (-8.0 * f_nu / (1.0 + (k_fs / k).powf(1.5))).exp()
    } else {
        1.0
    };

    let amp2 = config.fluctuation_amp_mult.clamp(0.1, 6.0).powi(2);
    let tilt = (k / 0.05).powf(config.spectral_index_ns - 1.0);
    (2.6e6 * amp2 * k * tilt * t_k * t_k * s_nu).max(1.0e-3)
}

/// Computes the comoving Hubble horizon wavenumber $k_H(z) = \frac{a H(a)}{c h}$ in $h\,\text{Mpc}^{-1}$
/// for highlighting the active horizon-entry scale on the $P(k)$ chart.
#[must_use]
pub fn comoving_horizon_wavenumber_k_h_mpc(redshift: f64, config: &CosmologyConfig) -> f64 {
    let a = (1.0 / (1.0 + redshift.max(0.0))).max(1.0e-12);
    let e = friedmann_e_squared(a, config).max(1.0e-12).sqrt();
    // a * H(a) / (c * h) = a * (100 * h * E(a)) / (c * h) = 100 * a * E(a) / c
    100.0 * a * e / C_KM_S
}

/// Samples normalized log-scale bar heights `[0.06, 1.0]` across `COSMOLOGY_SPECTRUM_BINS`
/// for the linear matter power spectrum $P(k)$, spanning $\log_{10} P(k) \in [0.2, 4.75]$.
#[must_use]
pub fn sample_matter_pk_bins(
    config: &CosmologyConfig,
) -> (
    [f32; COSMOLOGY_SPECTRUM_BINS],
    [f64; COSMOLOGY_SPECTRUM_BINS],
    f64,
) {
    let mut heights = [0.06_f32; COSMOLOGY_SPECTRUM_BINS];
    let mut ks = [MATTER_K_MIN_H_MPC; COSMOLOGY_SPECTRUM_BINS];
    let mut k_peak = MATTER_K_MIN_H_MPC;
    let mut pk_max = 0.0_f64;
    for i in 0..COSMOLOGY_SPECTRUM_BINS {
        let k = bin_to_matter_wavenumber_k(i);
        let pk = compute_matter_power_pk(k, config);
        if pk > pk_max {
            pk_max = pk;
            k_peak = k;
        }
        if let Some(k_slot) = ks.get_mut(i) {
            *k_slot = k;
        }
        let norm = ((pk.log10() - 0.20) / 4.55).clamp(0.06, 1.0) as f32;
        if let Some(h_slot) = heights.get_mut(i) {
            *h_slot = norm;
        }
    }
    (heights, ks, k_peak)
}
