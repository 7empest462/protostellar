//! 36-bin native bar-chart samplers for the Exoplanet Observatory drawer (`v1.2.0`).

use bevy::prelude::Color;

use crate::simulation::observatory::{ObservatoryState, ObservatoryViewMode};

/// Number of vertical bars rendered in the native Observatory primary & spectrum charts.
pub const OBSERVATORY_CHART_BINS: usize = 36;

fn sample_rv_bars(
    obs: &ObservatoryState,
    alpha: f32,
) -> (
    [f32; OBSERVATORY_CHART_BINS],
    [Color; OBSERVATORY_CHART_BINS],
) {
    let mut heights = [0.06_f32; OBSERVATORY_CHART_BINS];
    let mut colors = [Color::srgba(0.28, 0.84, 1.0, 0.85); OBSERVATORY_CHART_BINS];
    let n = obs.samples.len();
    if n == 0 {
        return (heights, colors);
    }
    let max_abs = obs
        .samples
        .iter()
        .map(|s| {
            if obs.noise_enabled {
                s.rv_noisy_ms
            } else {
                s.rv_true_ms
            }
        })
        .filter(|v| v.is_finite())
        .map(f64::abs)
        .fold(0.5_f64, f64::max);
    for i in 0..OBSERVATORY_CHART_BINS {
        let start = (i * n) / OBSERVATORY_CHART_BINS;
        let end = (((i + 1) * n) / OBSERVATORY_CHART_BINS)
            .max(start + 1)
            .min(n);
        let mut v_peak = 0.0_f64;
        for idx in start..end {
            if let Some(s) = obs.samples.get(idx) {
                let v = if obs.noise_enabled {
                    s.rv_noisy_ms
                } else {
                    s.rv_true_ms
                };
                if v.is_finite() && v.abs() >= v_peak.abs() {
                    v_peak = v;
                }
            }
        }
        let norm = ((v_peak / max_abs) * 0.46 + 0.52).clamp(0.06, 1.0) as f32;
        if let Some(h) = heights.get_mut(i) {
            *h = if norm.is_finite() { norm } else { 0.06 };
        }
        if let Some(c) = colors.get_mut(i) {
            *c = if v_peak >= 0.0 {
                Color::srgba(1.0, 0.46, 0.24, alpha)
            } else {
                Color::srgba(0.32, 0.74, 1.0, alpha)
            };
        }
    }
    (heights, colors)
}

fn sample_astrometry_bars(
    obs: &ObservatoryState,
) -> (
    [f32; OBSERVATORY_CHART_BINS],
    [Color; OBSERVATORY_CHART_BINS],
) {
    let mut heights = [0.06_f32; OBSERVATORY_CHART_BINS];
    let mut colors = [Color::srgba(0.74, 0.52, 1.0, 0.90); OBSERVATORY_CHART_BINS];
    let n = obs.samples.len();
    if n == 0 {
        return (heights, colors);
    }
    let max_w = obs
        .samples
        .iter()
        .map(|s| s.astrom_x_uas.hypot(s.astrom_y_uas))
        .filter(|v| v.is_finite())
        .fold(0.5_f64, f64::max);
    for i in 0..OBSERVATORY_CHART_BINS {
        let start = (i * n) / OBSERVATORY_CHART_BINS;
        let end = (((i + 1) * n) / OBSERVATORY_CHART_BINS)
            .max(start + 1)
            .min(n);
        let mut v_max = 0.0_f64;
        for idx in start..end {
            if let Some(s) = obs.samples.get(idx) {
                let w = s.astrom_x_uas.hypot(s.astrom_y_uas);
                if w.is_finite() {
                    v_max = v_max.max(w);
                }
            }
        }
        if let Some(h) = heights.get_mut(i) {
            let norm = (v_max / max_w).clamp(0.08, 1.0) as f32;
            *h = if norm.is_finite() { norm } else { 0.08 };
        }
        if let Some(c) = colors.get_mut(i) {
            *c = Color::srgba(0.74, 0.52, 1.0, 0.90);
        }
    }
    (heights, colors)
}

fn sample_discovery_bars(
    obs: &ObservatoryState,
) -> (
    [f32; OBSERVATORY_CHART_BINS],
    [Color; OBSERVATORY_CHART_BINS],
) {
    let mut heights = [0.06_f32; OBSERVATORY_CHART_BINS];
    let mut colors = [Color::srgba(0.35, 0.85, 0.65, 0.85); OBSERVATORY_CHART_BINS];
    let max_snr = obs
        .discovered_candidates
        .iter()
        .map(|c| c.best_snr)
        .filter(|v| v.is_finite())
        .fold(10.0_f64, f64::max);
    for (i, cand) in obs
        .discovered_candidates
        .iter()
        .take(OBSERVATORY_CHART_BINS)
        .enumerate()
    {
        let norm = (cand.best_snr / max_snr).clamp(0.10, 1.0) as f32;
        if let Some(h) = heights.get_mut(i) {
            *h = if norm.is_finite() { norm } else { 0.10 };
        }
        if let Some(c) = colors.get_mut(i) {
            *c = if cand.best_snr >= 7.1 {
                Color::srgba(0.32, 0.96, 0.66, 0.92)
            } else {
                Color::srgba(0.98, 0.80, 0.34, 0.90)
            };
        }
    }
    (heights, colors)
}

fn sample_transit_bars(
    obs: &ObservatoryState,
) -> (
    [f32; OBSERVATORY_CHART_BINS],
    [Color; OBSERVATORY_CHART_BINS],
) {
    let mut heights = [0.06_f32; OBSERVATORY_CHART_BINS];
    let mut colors = [Color::srgba(0.28, 0.84, 1.0, 0.85); OBSERVATORY_CHART_BINS];
    let n = obs.light_curve_flux.len();
    if n == 0 {
        return (heights, colors);
    }
    let min_flux = obs
        .light_curve_flux
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(1.0_f64, f64::min);
    let max_flux = obs
        .light_curve_flux
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(1.0_f64, f64::max);
    let sigma_flux = if obs.noise_enabled {
        obs.platform.photometry_sigma_ppm() * 1.0e-6
    } else {
        0.0
    };
    let dip_thresh = (3.0 * sigma_flux).max(1.0e-5);
    let span = (max_flux - min_flux).max(4.0 * sigma_flux).max(1.0e-4);
    for i in 0..OBSERVATORY_CHART_BINS {
        let start = (i * n) / OBSERVATORY_CHART_BINS;
        let end = (((i + 1) * n) / OBSERVATORY_CHART_BINS)
            .max(start + 1)
            .min(n);
        let mut f_min = max_flux;
        for idx in start..end {
            if let Some(&v) = obs.light_curve_flux.get(idx)
                && v.is_finite()
            {
                f_min = f_min.min(v);
            }
        }
        let norm = ((f_min - (max_flux - span)) / span).clamp(0.08, 1.0) as f32;
        let is_dip = (1.0 - f_min) > dip_thresh && (1.0 - f_min) > span * 0.25;
        if let Some(h) = heights.get_mut(i) {
            *h = if norm.is_finite() { norm } else { 0.08 };
        }
        if let Some(c) = colors.get_mut(i) {
            *c = if is_dip {
                Color::srgba(1.0, 0.56, 0.22, 0.94)
            } else {
                Color::srgba(0.28, 0.84, 1.0, 0.84)
            };
        }
    }
    (heights, colors)
}

/// Samples normalized bar heights `[0.06, 1.0]` and colors for the 36-bin primary Observatory chart.
#[must_use]
pub fn sample_observatory_primary_bars(
    obs: &ObservatoryState,
) -> (
    [f32; OBSERVATORY_CHART_BINS],
    [Color; OBSERVATORY_CHART_BINS],
) {
    match obs.view_mode {
        ObservatoryViewMode::TransitAndSpectrum => sample_transit_bars(obs),
        ObservatoryViewMode::RadialVelocity => sample_rv_bars(obs, 0.92),
        ObservatoryViewMode::Astrometry => sample_astrometry_bars(obs),
        ObservatoryViewMode::Discoveries => sample_discovery_bars(obs),
    }
}

/// Samples normalized bar heights `[0.06, 1.0]` and spectral-band colors for the 36-bin secondary
/// Observatory chart, matched to `obs.view_mode`.
#[must_use]
pub fn sample_observatory_spectrum_bars(
    obs: &ObservatoryState,
) -> (
    [f32; OBSERVATORY_CHART_BINS],
    [Color; OBSERVATORY_CHART_BINS],
) {
    match obs.view_mode {
        ObservatoryViewMode::TransitAndSpectrum => sample_transmission_spectrum_bars(obs),
        ObservatoryViewMode::RadialVelocity => sample_astrometry_bars(obs),
        ObservatoryViewMode::Astrometry => sample_rv_bars(obs, 0.88),
        ObservatoryViewMode::Discoveries => sample_discovery_bars(obs),
    }
}

fn sample_transmission_spectrum_bars(
    obs: &ObservatoryState,
) -> (
    [f32; OBSERVATORY_CHART_BINS],
    [Color; OBSERVATORY_CHART_BINS],
) {
    let mut heights = [0.06_f32; OBSERVATORY_CHART_BINS];
    let mut colors = [Color::srgba(0.35, 0.85, 0.65, 0.85); OBSERVATORY_CHART_BINS];
    let Some(spec) = &obs.inspected_spectrum else {
        return (heights, colors);
    };
    let src_len = spec.absorption_norm.len();
    if src_len == 0 {
        return (heights, colors);
    }
    for i in 0..OBSERVATORY_CHART_BINS {
        let start = (i * src_len) / OBSERVATORY_CHART_BINS;
        let end = (((i + 1) * src_len) / OBSERVATORY_CHART_BINS)
            .max(start + 1)
            .min(src_len);
        // Max-pool each bin slice so narrow O2 (0.76 um) and CO2 (14 um) lines never drop out
        let mut val = 0.0_f32;
        let mut wl = 1.0_f32;
        for src_idx in start..end {
            let v = spec.absorption_norm.get(src_idx).copied().unwrap_or(0.0);
            if v.is_finite() && v >= val {
                val = v;
                wl = spec.wavelengths_um.get(src_idx).copied().unwrap_or(1.0);
            }
        }
        if let Some(h) = heights.get_mut(i) {
            *h = val.clamp(0.06, 1.0);
        }
        if let Some(c) = colors.get_mut(i) {
            *c = if wl < 2.5 {
                Color::srgba(0.30, 0.88, 1.0, 0.90)
            } else if wl < 5.5 {
                Color::srgba(1.0, 0.68, 0.24, 0.92)
            } else if wl < 10.5 {
                Color::srgba(0.32, 0.96, 0.66, 0.94)
            } else {
                Color::srgba(0.84, 0.48, 0.98, 0.90)
            };
        }
    }
    (heights, colors)
}
