//! Slow-roll Starobinsky inflation, Big Bang Nucleosynthesis (BBN) primordial abundances,
//! HYREC-2 recombination history, and BAO sound horizon $r_s(a)$.

use super::friedmann::{friedmann_e_squared, h0_per_second};
use super::types::{CMB_T0_KELVIN, CosmologyConfig, CosmologyState};
use crate::utils::app_paths;
use bevy::prelude::Resource;
use std::ffi::{CStr, CString, c_char};
use std::sync::OnceLock;

/// Speed of light in $\text{km/s}$.
const C_KM_S: f64 = 299_792.458;
const C_CM_S: f64 = 2.997_924_58e10;
const THOMSON_CROSS_SECTION_CM2: f64 = 6.652_458_732_1e-25;
const RECOMBINATION_MAX_REDSHIFT: f64 = 8_000.0;
const RECOMBINATION_SAMPLE_COUNT: usize = 16_001;
const BBN_YIELD_TABLE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/cosmology/bbn/alterbbn22_sbbn_grid.csv"
));

#[derive(Clone, Copy, Debug)]
struct RecombinationSample {
    redshift: f64,
    ionization_fraction: f64,
    optical_depth: f64,
}

/// Standard BBN abundances and propagated nuclear-rate uncertainties.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BbnAbundances {
    pub x_h_mass: f64,
    pub y_p_he4_mass: f64,
    pub d_over_h: f64,
    pub li7_over_h: f64,
    pub sigma_y_p: f64,
    pub sigma_d_over_h: f64,
    pub sigma_li7_over_h: f64,
}

#[derive(Clone, Copy, Debug)]
struct BbnYieldSample {
    eta10: f64,
    y_p: f64,
    sigma_y_p: f64,
    d_over_h: f64,
    sigma_d_over_h: f64,
    li7_over_h: f64,
    sigma_li7_over_h: f64,
}

fn bbn_yield_table() -> Result<&'static [BbnYieldSample], String> {
    static TABLE: OnceLock<Result<Vec<BbnYieldSample>, String>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            let mut samples = Vec::new();
            for (line_index, line) in BBN_YIELD_TABLE.lines().enumerate().skip(1) {
                if line.trim().is_empty() {
                    continue;
                }
                let values = line
                    .split(',')
                    .map(str::parse::<f64>)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|error| {
                        format!(
                            "Invalid AlterBBN yield table row {}: {error}",
                            line_index + 1
                        )
                    })?;
                let [
                    eta10,
                    y_p,
                    sigma_y_p,
                    d_over_h,
                    sigma_d_over_h,
                    li7_over_h,
                    sigma_li7_over_h,
                ]: [f64; 7] = values.try_into().map_err(|values: Vec<f64>| {
                    format!(
                        "Invalid AlterBBN yield table row {}: expected 7 columns, got {}",
                        line_index + 1,
                        values.len()
                    )
                })?;
                if [
                    eta10,
                    y_p,
                    sigma_y_p,
                    d_over_h,
                    sigma_d_over_h,
                    li7_over_h,
                    sigma_li7_over_h,
                ]
                .iter()
                .any(|value| !value.is_finite() || *value <= 0.0)
                    || y_p >= 1.0
                {
                    return Err(format!(
                        "Invalid AlterBBN yield table values on row {}",
                        line_index + 1
                    ));
                }
                samples.push(BbnYieldSample {
                    eta10,
                    y_p,
                    sigma_y_p,
                    d_over_h,
                    sigma_d_over_h,
                    li7_over_h,
                    sigma_li7_over_h,
                });
            }
            if samples.len() < 2
                || samples.windows(2).any(|pair| {
                    pair.first()
                        .zip(pair.get(1))
                        .is_none_or(|(left, right)| left.eta10 >= right.eta10)
                })
            {
                return Err("AlterBBN yield table must have increasing eta10 samples".to_string());
            }
            Ok(samples)
        })
        .as_deref()
        .map_err(Clone::clone)
}

/// Cached HYREC-2 hydrogen/helium recombination and Thomson optical-depth history.
///
/// The history is integrated once per parameter set and then interpolated by the per-frame
/// cosmology update; it is derived data and is intentionally not part of save files.
#[derive(Resource, Debug, Default)]
pub struct RecombinationHistory {
    config: Option<CosmologyConfig>,
    samples: Vec<RecombinationSample>,
    cached_error: Option<String>,
}

impl RecombinationHistory {
    pub fn sample(
        &mut self,
        redshift: f64,
        config: &CosmologyConfig,
    ) -> Result<(f64, f64), String> {
        if !redshift.is_finite() {
            return Err("HYREC-2 redshift must be finite".to_string());
        }
        if self
            .config
            .is_none_or(|cached| !same_recombination_cosmology(&cached, config))
            && let Err(error) = self.rebuild(config)
        {
            self.config = Some(*config);
            self.samples.clear();
            self.cached_error = Some(error.clone());
            return Err(error);
        }
        if let Some(error) = &self.cached_error {
            return Err(error.clone());
        }
        if self.samples.is_empty() {
            return Err("HYREC-2 history is empty after a successful calculation".to_string());
        }

        if redshift > RECOMBINATION_MAX_REDSHIFT {
            let helium_mass_fraction = compute_bbn_abundances(config.omega_b_h2())?.y_p_he4_mass;
            let helium_to_hydrogen_number_ratio =
                helium_mass_fraction / (3.971_53 * (1.0 - helium_mass_fraction).max(1.0e-12));
            return Ok((1.0 + 2.0 * helium_to_hydrogen_number_ratio, 100.0));
        }
        let z = redshift.max(0.0);
        let upper = self.samples.partition_point(|sample| sample.redshift < z);
        if upper == 0 {
            let sample = self.samples.first().copied().ok_or_else(|| {
                "HYREC-2 history is empty after a successful calculation".to_string()
            })?;
            return Ok((sample.ionization_fraction, sample.optical_depth));
        }
        if upper >= self.samples.len() {
            let sample = self.samples.last().copied().ok_or_else(|| {
                "HYREC-2 history is empty after a successful calculation".to_string()
            })?;
            return Ok((sample.ionization_fraction, sample.optical_depth));
        }

        let lower_index = upper
            .checked_sub(1)
            .ok_or_else(|| "Invalid HYREC-2 interpolation index".to_string())?;
        let (lower_sample, upper_sample) = self
            .samples
            .get(lower_index)
            .copied()
            .zip(self.samples.get(upper).copied())
            .ok_or_else(|| "HYREC-2 interpolation samples are missing".to_string())?;
        let fraction =
            (z - lower_sample.redshift) / (upper_sample.redshift - lower_sample.redshift);
        Ok((
            lower_sample.ionization_fraction
                + fraction * (upper_sample.ionization_fraction - lower_sample.ionization_fraction),
            lower_sample.optical_depth
                + fraction * (upper_sample.optical_depth - lower_sample.optical_depth),
        ))
    }

    fn rebuild(&mut self, config: &CosmologyConfig) -> Result<(), String> {
        validate_recombination_cosmology(config)?;

        let helium_mass_fraction = compute_bbn_abundances(config.omega_b_h2())?.y_p_he4_mass;
        let hydrogen_mass_fraction = (1.0 - helium_mass_fraction).max(1.0e-12);
        let hydrogen_number_density_today_cm3 =
            11.223_846_333_047e-6 * config.omega_b_h2() * hydrogen_mass_fraction;
        let primordial_xe = hyrec_hydrogen_helium_history(config, helium_mass_fraction)?;
        let helium_to_hydrogen_number_ratio =
            helium_mass_fraction / (3.971_53 * (1.0 - helium_mass_fraction).max(1.0e-12));
        let dz = RECOMBINATION_MAX_REDSHIFT / (RECOMBINATION_SAMPLE_COUNT - 1) as f64;
        let mut ascending = Vec::with_capacity(RECOMBINATION_SAMPLE_COUNT);
        for (index, xe_primordial) in primordial_xe.into_iter().enumerate() {
            let redshift = index as f64 * dz;
            let hydrogen_reionized = reionization_fraction(
                redshift,
                config.reionization_midpoint_redshift,
                config.reionization_width_redshift,
            );
            let helium_double_ionized = reionization_fraction(
                redshift,
                config.helium_double_ionization_midpoint_redshift,
                config.helium_double_ionization_width_redshift,
            );
            let hydrogen_electrons = (1.0 - xe_primordial.min(1.0)) * hydrogen_reionized;
            let xe = xe_primordial
                + hydrogen_electrons
                + helium_to_hydrogen_number_ratio * hydrogen_reionized
                + helium_to_hydrogen_number_ratio * helium_double_ionized;
            ascending.push(RecombinationSample {
                redshift,
                ionization_fraction: xe,
                optical_depth: 0.0,
            });
        }

        let mut optical_depth = 0.0;
        for index in 1..ascending.len() {
            let previous_index = index
                .checked_sub(1)
                .ok_or_else(|| "Invalid HYREC-2 integration index".to_string())?;
            let (previous, current) = ascending
                .get(previous_index)
                .copied()
                .zip(ascending.get(index).copied())
                .ok_or_else(|| "HYREC-2 optical-depth samples are missing".to_string())?;
            let previous_rate = optical_depth_rate(
                previous.redshift,
                previous.ionization_fraction,
                hydrogen_number_density_today_cm3,
                config,
            );
            let current_rate = optical_depth_rate(
                current.redshift,
                current.ionization_fraction,
                hydrogen_number_density_today_cm3,
                config,
            );
            optical_depth +=
                (current.redshift - previous.redshift) * (previous_rate + current_rate) * 0.5;
            let current_sample = ascending
                .get_mut(index)
                .ok_or_else(|| "HYREC-2 optical-depth sample is missing".to_string())?;
            current_sample.optical_depth = optical_depth.min(100.0);
        }

        self.config = Some(*config);
        self.samples = ascending;
        self.cached_error = None;
        Ok(())
    }
}

fn same_recombination_cosmology(left: &CosmologyConfig, right: &CosmologyConfig) -> bool {
    left.omega_m.to_bits() == right.omega_m.to_bits()
        && left.omega_b.to_bits() == right.omega_b.to_bits()
        && left.omega_lambda.to_bits() == right.omega_lambda.to_bits()
        && left.omega_r.to_bits() == right.omega_r.to_bits()
        && left.h0_km_s_mpc.to_bits() == right.h0_km_s_mpc.to_bits()
        && left.sum_neutrino_mass_ev.to_bits() == right.sum_neutrino_mass_ev.to_bits()
        && left.reionization_midpoint_redshift.to_bits()
            == right.reionization_midpoint_redshift.to_bits()
        && left.reionization_width_redshift.to_bits() == right.reionization_width_redshift.to_bits()
        && left.helium_double_ionization_midpoint_redshift.to_bits()
            == right.helium_double_ionization_midpoint_redshift.to_bits()
        && left.helium_double_ionization_width_redshift.to_bits()
            == right.helium_double_ionization_width_redshift.to_bits()
}

fn validate_recombination_cosmology(config: &CosmologyConfig) -> Result<(), String> {
    if !config.h0_km_s_mpc.is_finite()
        || config.h0_km_s_mpc < 10.0
        || !config.omega_b.is_finite()
        || !config.omega_m.is_finite()
        || !config.omega_lambda.is_finite()
        || !config.omega_r.is_finite()
        || !config.sum_neutrino_mass_ev.is_finite()
        || !config.reionization_midpoint_redshift.is_finite()
        || !config.reionization_width_redshift.is_finite()
        || !config
            .helium_double_ionization_midpoint_redshift
            .is_finite()
        || !config.helium_double_ionization_width_redshift.is_finite()
        || config.omega_b <= 0.0
        || config.omega_m < config.omega_b
        || config.omega_r < 0.0
        || config.sum_neutrino_mass_ev < 0.0
        || !(0.0..=30.0).contains(&config.reionization_midpoint_redshift)
        || !(0.01..=10.0).contains(&config.reionization_width_redshift)
        || !(0.0..=30.0).contains(&config.helium_double_ionization_midpoint_redshift)
        || !(0.01..=10.0).contains(&config.helium_double_ionization_width_redshift)
        || config.helium_double_ionization_midpoint_redshift
            >= config.reionization_midpoint_redshift
    {
        return Err(
            "Cosmology requires finite H0 >= 10, Omega_r >= 0, 0 < Omega_b <= Omega_m, nonnegative neutrino mass, bounded reionization midpoints/widths, and helium reionization before hydrogen".to_string(),
        );
    }
    let omega_b_h2 = config.omega_b_h2();
    let eta10 = 273.9 * omega_b_h2;
    if !(0.5..=45.0).contains(&eta10) {
        return Err(format!(
            "AlterBBN yield table requires 0.5 <= eta10 <= 45 (eta10=273.9 Omega_b h^2), got eta10={eta10}"
        ));
    }
    let ln_a_min = (1.0 / (1.0 + RECOMBINATION_MAX_REDSHIFT)).ln();
    for index in 0..=512 {
        let ln_a = ln_a_min + (0.0 - ln_a_min) * f64::from(index) / 512.0;
        let scale_factor = ln_a.exp();
        let e2 = friedmann_e_squared(scale_factor, config);
        if !e2.is_finite() || e2 <= 0.0 {
            let redshift = 1.0 / scale_factor - 1.0;
            return Err(format!(
                "HYREC-2 requires an expanding background through recombination; E^2(z={redshift:.1}) <= 0"
            ));
        }
    }
    Ok(())
}

fn hyrec_hydrogen_helium_history(
    config: &CosmologyConfig,
    helium_mass_fraction: f64,
) -> Result<Vec<f64>, String> {
    unsafe extern "C" {
        fn protostellar_hyrec_compute_history(
            h: f64,
            t0: f64,
            omega_b: f64,
            omega_m: f64,
            omega_lambda: f64,
            omega_k: f64,
            omega_r: f64,
            y_he: f64,
            data_directory: *const c_char,
            sample_count: usize,
            xe_output: *mut f64,
            error_output: *mut c_char,
            error_capacity: usize,
        ) -> i32;
    }

    let data_directory_path = app_paths::resolve_assets_dir()
        .join("cosmology")
        .join("hyrec2");
    let data_directory = CString::new(format!(
        "{}{}",
        data_directory_path.display(),
        std::path::MAIN_SEPARATOR
    ))
    .map_err(|error| format!("Invalid HYREC-2 data path: {error}"))?;
    let mut xe = vec![0.0; RECOMBINATION_SAMPLE_COUNT];
    let mut error_buffer = [0 as c_char; 2_048];
    let result = unsafe {
        protostellar_hyrec_compute_history(
            config.little_h(),
            CMB_T0_KELVIN,
            config.omega_b,
            config.omega_m,
            config.omega_lambda,
            config.omega_k(),
            config.omega_r,
            helium_mass_fraction,
            data_directory.as_ptr(),
            xe.len(),
            xe.as_mut_ptr(),
            error_buffer.as_mut_ptr(),
            error_buffer.len(),
        )
    };
    if result != 0 {
        let message = unsafe { CStr::from_ptr(error_buffer.as_ptr()) }.to_string_lossy();
        return Err(if message.is_empty() {
            format!("HYREC-2 calculation failed with status {result}")
        } else {
            format!("HYREC-2 calculation failed: {message}")
        });
    }
    if xe
        .iter()
        .any(|value| !value.is_finite() || *value < 0.0 || *value > 1.5)
    {
        return Err("HYREC-2 returned an invalid free-electron history".to_string());
    }
    Ok(xe)
}

fn reionization_fraction(redshift: f64, midpoint: f64, width: f64) -> f64 {
    0.5 * (1.0 - ((redshift - midpoint) / width).tanh())
}

fn optical_depth_rate(
    redshift: f64,
    electron_fraction_per_hydrogen: f64,
    hydrogen_number_density_today_cm3: f64,
    config: &CosmologyConfig,
) -> f64 {
    let n_e_cm3 = hydrogen_number_density_today_cm3
        * (1.0 + redshift).powi(3)
        * electron_fraction_per_hydrogen;
    let h_s = h0_per_second(config) * friedmann_e_squared(1.0 / (1.0 + redshift), config).sqrt();
    C_CM_S * THOMSON_CROSS_SECTION_CM2 * n_e_cm3 / (h_s * (1.0 + redshift))
}

/// Starobinsky slow-roll inflation metrics `(efolds_completed, epsilon_v, tensor_to_scalar_r)`.
/// The tensor ratio is the model prediction at the CMB pivot ($N_* = 60$ e-folds before
/// inflation ends); `epsilon_v` is the instantaneous potential parameter at the displayed epoch.
#[must_use]
pub fn compute_starobinsky_inflation(log10_sec: f64) -> (f64, f64, f64) {
    const CMB_PIVOT_EFOLDS: f64 = 60.0;
    let r_at_cmb_pivot = 12.0 / (CMB_PIVOT_EFOLDS * CMB_PIVOT_EFOLDS);
    if log10_sec >= -32.0 {
        return (CMB_PIVOT_EFOLDS, 1.0, r_at_cmb_pivot);
    }
    let frac = ((log10_sec + 36.0) / 4.0).clamp(0.0, 1.0);
    let efolds_done = CMB_PIVOT_EFOLDS * frac;
    let n_rem = (CMB_PIVOT_EFOLDS - efolds_done).max(0.85);
    // Starobinsky R^2 plateau: epsilon_V ~ 3 / (4 * N^2).
    let epsilon = (0.75 / (n_rem * n_rem)).clamp(0.0002, 1.0);
    (efolds_done, epsilon, r_at_cmb_pivot)
}

/// Interpolates standard BBN yields from the bundled AlterBBN 2.2 network table.
///
/// The table covers `0.5 <= eta10 <= 45`, where `eta10 = 273.9 * Omega_b h^2`. Positive
/// number ratios and their propagated nuclear-rate uncertainties are interpolated logarithmically;
/// helium mass fraction is interpolated linearly. Values outside the tabulated range are errors,
/// not silently clamped or extrapolated.
pub fn compute_bbn_abundances(omega_b_h2: f64) -> Result<BbnAbundances, String> {
    if !omega_b_h2.is_finite() || omega_b_h2 <= 0.0 {
        return Err("BBN requires a finite, positive Omega_b h^2".to_string());
    }
    let eta10 = 273.9 * omega_b_h2;
    let samples = bbn_yield_table()?;
    let first = samples
        .first()
        .copied()
        .ok_or_else(|| "AlterBBN yield table is empty".to_string())?;
    let last = samples
        .last()
        .copied()
        .ok_or_else(|| "AlterBBN yield table is empty".to_string())?;
    let eta_min = first.eta10;
    let eta_max = last.eta10;
    if eta10 < eta_min || eta10 > eta_max {
        return Err(format!(
            "AlterBBN yield table covers eta10=[{eta_min}, {eta_max}], got eta10={eta10}"
        ));
    }

    let upper = samples.partition_point(|sample| sample.eta10 < eta10);
    let (lower, higher, boundary_sample) = if upper == 0 {
        (first, first, true)
    } else if upper == samples.len() {
        (last, last, true)
    } else {
        let lower_index = upper
            .checked_sub(1)
            .ok_or_else(|| "Invalid AlterBBN interpolation index".to_string())?;
        let lower = samples
            .get(lower_index)
            .copied()
            .ok_or_else(|| "AlterBBN lower interpolation sample is missing".to_string())?;
        let higher = samples
            .get(upper)
            .copied()
            .ok_or_else(|| "AlterBBN upper interpolation sample is missing".to_string())?;
        (lower, higher, false)
    };
    let fraction = if boundary_sample {
        0.0
    } else {
        (eta10.ln() - lower.eta10.ln()) / (higher.eta10.ln() - lower.eta10.ln())
    };
    let interpolate_log =
        |left: f64, right: f64| (left.ln() + fraction * (right.ln() - left.ln())).exp();
    let y_p = lower.y_p + fraction * (higher.y_p - lower.y_p);
    Ok(BbnAbundances {
        x_h_mass: 1.0 - y_p,
        y_p_he4_mass: y_p,
        d_over_h: interpolate_log(lower.d_over_h, higher.d_over_h),
        li7_over_h: interpolate_log(lower.li7_over_h, higher.li7_over_h),
        sigma_y_p: lower.sigma_y_p + fraction * (higher.sigma_y_p - lower.sigma_y_p),
        sigma_d_over_h: interpolate_log(lower.sigma_d_over_h, higher.sigma_d_over_h),
        sigma_li7_over_h: interpolate_log(lower.sigma_li7_over_h, higher.sigma_li7_over_h),
    })
}

/// Evaluates the HYREC-2 free-electron fraction $x_e(z)$, integrated Thomson optical depth
/// $\tau_T(z)$, and comoving BAO sound horizon $r_s(a)$ in comoving Mpc.
///
/// This one-shot convenience function builds a fresh history; repeated runtime queries should
/// reuse [`RecombinationHistory`] to avoid rebuilding HYREC-2's cached table.
pub fn compute_recombination_state(
    z: f64,
    config: &CosmologyConfig,
) -> Result<(f64, f64, f64), String> {
    let z_clamped = z.max(0.0);
    // Comoving BAO sound horizon r_s(a) = integral_0^a c_s / (a'^2 H(a')) da' in cMpc
    let a_max = (1.0 / (1.0 + z_clamped)).min(1.0 / 1090.0);
    let r_s_cmpc = compute_bao_sound_horizon_cmpc(a_max, config);

    let mut history = RecombinationHistory::default();
    let (xe, tau) = history.sample(z_clamped, config)?;
    Ok((xe, tau, r_s_cmpc))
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
pub fn sync_thermal_history_state(
    state: &mut CosmologyState,
    config: &CosmologyConfig,
    recombination_history: &mut RecombinationHistory,
) -> Result<(), String> {
    let (xe, tau) = recombination_history.sample(state.redshift, config)?;
    let (efolds, eps, r_tens) = compute_starobinsky_inflation(state.log10_cosmic_seconds);
    state.inflaton_efolds = efolds;
    state.inflaton_epsilon = eps;
    state.tensor_to_scalar_r = r_tens;

    // BBN ramps smoothly from t = 1 s (log10 = 0.0) to t = 20 min (log10 = 3.08)
    let bbn_progress = ((state.log10_cosmic_seconds - 0.5) / 2.2).clamp(0.0, 1.0);
    let abundances = compute_bbn_abundances(config.omega_b_h2())?;
    let x_h_f = abundances.x_h_mass;
    let y_p_f = abundances.y_p_he4_mass;
    let d_h_f = abundances.d_over_h;
    let li7_f = abundances.li7_over_h;
    state.bbn_h_mass_frac = 1.0 + (x_h_f - 1.0) * bbn_progress;
    state.bbn_he4_mass_frac = y_p_f * bbn_progress;
    state.bbn_d_over_h = d_h_f * bbn_progress;
    state.bbn_li7_over_h = li7_f * bbn_progress;

    let a_max = (1.0 / (1.0 + state.redshift)).min(1.0 / 1090.0);
    let r_s = compute_bao_sound_horizon_cmpc(a_max, config);
    state.ionization_xe = xe;
    state.thomson_tau = tau;
    state.sound_horizon_cmpc = r_s;
    Ok(())
}
