//! Publication-ready CSV, JSON, and pure-Rust vector SVG plot exporters for Observatory data.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use bevy::prelude::*;
use serde::Serialize;

use crate::simulation::serialization::DeterministicRunMetadata;

use super::ObservatoryState;
use super::instruments::{DiscoveredCandidate, ObserverPlatform};

/// Message requesting an export of live Observatory time-series, spectra, and SVG plots.
#[derive(Event, Message, Debug, Clone, Default)]
pub struct ExportObservatoryDataEvent {
    /// Optional custom output directory (defaults to `exports/observatory_<host>`).
    pub output_dir: Option<String>,
}

/// Summary returned after writing a publication export bundle.
#[derive(Debug, Clone)]
pub struct ObservatoryExportResult {
    pub dir_path: String,
    pub files_written: Vec<String>,
}

#[derive(Serialize)]
struct ObservatoryExportSummary<'a> {
    host_star_name: &'a str,
    platform: ObserverPlatform,
    observer_distance_pc: f64,
    noise_enabled: bool,
    blind_discovery_mode: bool,
    photometry_sigma_ppm: f64,
    rv_sigma_ms: f64,
    astrometry_sigma_uas: f64,
    sample_count: usize,
    run_metadata: &'a DeterministicRunMetadata,
    discovered_candidates: &'a [DiscoveredCandidate],
}

/// Formats the multi-instrument time-series (`flux`, `RV`, `astrometry`) as CSV.
#[must_use]
pub fn format_observatory_timeseries_csv(state: &ObservatoryState) -> String {
    let sig_f = state.platform.photometry_sigma_ppm();
    let sig_rv = state.platform.rv_sigma_ms();
    let sig_as = state.platform.astrometry_sigma_uas();
    let mut csv = String::from(
        "time_yr,flux_true,flux_noisy,sigma_flux_ppm,rv_true_ms,rv_noisy_ms,sigma_rv_ms,astrom_x_uas,astrom_y_uas,sigma_astrom_uas\n",
    );
    for s in &state.samples {
        let _ = writeln!(
            csv,
            "{:.8},{:.8},{:.8},{:.2},{:.6},{:.6},{:.4},{:.6},{:.6},{:.4}",
            s.time_yr,
            s.flux_true,
            s.flux_noisy,
            sig_f,
            s.rv_true_ms,
            s.rv_noisy_ms,
            sig_rv,
            s.astrom_x_uas,
            s.astrom_y_uas,
            sig_as
        );
    }
    csv
}

/// Formats the active `0.6–14 µm` transmission spectrum as CSV.
#[must_use]
pub fn format_transmission_spectrum_csv(state: &ObservatoryState) -> Option<String> {
    let spec = state.inspected_spectrum.as_ref()?;
    let sig_spec = state.platform.spectroscopy_sigma_ppm();
    let mut csv = String::from("wavelength_um,absorption_norm,transit_depth_ppm,sigma_spec_ppm\n");
    for (&lam, &abs_norm) in spec.wavelengths_um.iter().zip(spec.absorption_norm.iter()) {
        let depth = spec.transit_depth_ppm * (1.0 + 0.15 * f64::from(abs_norm));
        let _ = writeln!(csv, "{lam:.5},{abs_norm:.6},{depth:.4},{sig_spec:.2}");
    }
    Some(csv)
}

/// Renders a clean publication-style vector SVG line + scatter plot.
#[must_use]
pub fn render_publication_svg_plot(
    title: &str,
    x_label: &str,
    y_label: &str,
    xs: &[f64],
    ys_true: &[f64],
    ys_noisy: Option<&[f64]>,
    line_color: &str,
) -> String {
    let (w, h) = (760.0_f64, 420.0_f64);
    let (ml, mr, mt, mb) = (76.0_f64, 28.0_f64, 46.0_f64, 54.0_f64);
    let pw = w - ml - mr;
    let ph = h - mt - mb;

    let (x_min, x_max) = xs
        .iter()
        .copied()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        });
    let all_y = ys_true
        .iter()
        .copied()
        .chain(ys_noisy.into_iter().flatten().copied());
    let (y_min_raw, y_max_raw) = all_y.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
        (lo.min(v), hi.max(v))
    });

    let (x0, x1) = if x_min.is_finite() && (x_max - x_min).abs() > 1e-12 {
        (x_min, x_max)
    } else {
        (0.0, 1.0)
    };
    let (y0, y1) = if y_min_raw.is_finite() && (y_max_raw - y_min_raw).abs() > 1e-12 {
        let pad = (y_max_raw - y_min_raw) * 0.10;
        (y_min_raw - pad, y_max_raw + pad)
    } else {
        let base = if y_min_raw.is_finite() {
            y_min_raw
        } else {
            0.0
        };
        (base - 1.0, base + 1.0)
    };

    let map_x = |x: f64| ml + ((x - x0) / (x1 - x0)) * pw;
    let map_y = |y: f64| mt + ph - ((y - y0) / (y1 - y0)) * ph;

    let mut svg = String::with_capacity(4096);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">"
    );
    let _ = writeln!(
        svg,
        "  <rect width=\"100%\" height=\"100%\" fill=\"#0b111d\"/>"
    );
    let _ = writeln!(
        svg,
        "  <rect x=\"{ml}\" y=\"{mt}\" width=\"{pw}\" height=\"{ph}\" fill=\"#10192b\" stroke=\"#334866\" stroke-width=\"1\"/>"
    );
    let _ = writeln!(
        svg,
        "  <text x=\"{}\" y=\"28\" fill=\"#e2f1ff\" font-family=\"monospace\" font-size=\"15\" text-anchor=\"middle\">{title}</text>",
        w * 0.5
    );
    let _ = writeln!(
        svg,
        "  <text x=\"{}\" y=\"{}\" fill=\"#9fb8d4\" font-family=\"monospace\" font-size=\"12\" text-anchor=\"middle\">{x_label}</text>",
        ml + pw * 0.5,
        h - 14.0
    );
    let _ = writeln!(
        svg,
        "  <text x=\"20\" y=\"{}\" fill=\"#9fb8d4\" font-family=\"monospace\" font-size=\"12\" text-anchor=\"middle\" transform=\"rotate(-90 20 {})\">{y_label}</text>",
        mt + ph * 0.5,
        mt + ph * 0.5
    );

    // Axis ticks (min, mid, max)
    for i in 0..=2 {
        let frac = f64::from(i) * 0.5;
        let xv = x0 + frac * (x1 - x0);
        let yv = y0 + frac * (y1 - y0);
        let px = map_x(xv);
        let py = map_y(yv);
        let _ = writeln!(
            svg,
            "  <text x=\"{px:.1}\" y=\"{:.1}\" fill=\"#7e97b5\" font-family=\"monospace\" font-size=\"10\" text-anchor=\"middle\">{xv:.3}</text>",
            mt + ph + 16.0
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#7e97b5\" font-family=\"monospace\" font-size=\"10\" text-anchor=\"end\">{yv:.4}</text>",
            ml - 8.0,
            py + 4.0
        );
    }

    if !xs.is_empty() && xs.len() == ys_true.len() {
        let mut pts = String::new();
        for (&x, &y) in xs.iter().zip(ys_true.iter()) {
            let _ = write!(pts, "{:.2},{:.2} ", map_x(x), map_y(y));
        }
        let _ = writeln!(
            svg,
            "  <polyline fill=\"none\" stroke=\"{line_color}\" stroke-width=\"2\" points=\"{}\"/>",
            pts.trim_end()
        );
    }

    if let Some(noisy) = ys_noisy {
        for (&x, &y) in xs.iter().zip(noisy.iter()) {
            let _ = writeln!(
                svg,
                "  <circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"2.4\" fill=\"#ffd166\" fill-opacity=\"0.85\"/>",
                map_x(x),
                map_y(y)
            );
        }
    }

    svg.push_str("</svg>\n");
    svg
}

/// Writes CSV time-series, spectrum CSV, JSON summary, and SVG figures to `target_dir`.
pub fn export_observatory_bundle(
    state: &ObservatoryState,
    target_dir: &Path,
    run_meta: &DeterministicRunMetadata,
) -> Result<ObservatoryExportResult, String> {
    fs::create_dir_all(target_dir).map_err(|e| {
        format!(
            "Failed to create export directory {}: {e}",
            target_dir.display()
        )
    })?;

    let mut files_written = Vec::new();

    // 1. Time-series CSV
    let ts_path = target_dir.join("timeseries.csv");
    fs::write(&ts_path, format_observatory_timeseries_csv(state))
        .map_err(|e| format!("Failed writing timeseries.csv: {e}"))?;
    files_written.push(ts_path.display().to_string());

    // 2. JSON Summary
    let summary = ObservatoryExportSummary {
        host_star_name: &state.host_star_name,
        platform: state.platform,
        observer_distance_pc: state.observer_distance_pc,
        noise_enabled: state.noise_enabled,
        blind_discovery_mode: state.blind_discovery_mode,
        photometry_sigma_ppm: state.platform.photometry_sigma_ppm(),
        rv_sigma_ms: state.platform.rv_sigma_ms(),
        astrometry_sigma_uas: state.platform.astrometry_sigma_uas(),
        sample_count: state.samples.len(),
        run_metadata: run_meta,
        discovered_candidates: &state.discovered_candidates,
    };
    let json_path = target_dir.join("observatory_summary.json");
    let json_str = serde_json::to_string_pretty(&summary)
        .map_err(|e| format!("Failed serializing observatory summary JSON: {e}"))?;
    fs::write(&json_path, json_str)
        .map_err(|e| format!("Failed writing observatory_summary.json: {e}"))?;
    files_written.push(json_path.display().to_string());

    // 3. Light curve & RV SVG plots
    let xs: Vec<f64> = state.samples.iter().map(|s| s.time_yr).collect();
    let f_true: Vec<f64> = state.samples.iter().map(|s| s.flux_true).collect();
    let f_noisy: Vec<f64> = state.samples.iter().map(|s| s.flux_noisy).collect();
    let lc_svg = render_publication_svg_plot(
        &format!(
            "Transit Light Curve — {} ({})",
            state.host_star_name,
            state.platform.label()
        ),
        "Simulation Time (yr)",
        "Normalized Flux (F/F0)",
        &xs,
        &f_true,
        state.noise_enabled.then_some(f_noisy.as_slice()),
        "#38bdf8",
    );
    let lc_path = target_dir.join("light_curve.svg");
    fs::write(&lc_path, lc_svg).map_err(|e| format!("Failed writing light_curve.svg: {e}"))?;
    files_written.push(lc_path.display().to_string());

    let rv_true: Vec<f64> = state.samples.iter().map(|s| s.rv_true_ms).collect();
    let rv_noisy: Vec<f64> = state.samples.iter().map(|s| s.rv_noisy_ms).collect();
    let rv_svg = render_publication_svg_plot(
        &format!(
            "Radial Velocity Curve — {} ({})",
            state.host_star_name,
            state.platform.label()
        ),
        "Simulation Time (yr)",
        "Radial Velocity (m/s)",
        &xs,
        &rv_true,
        state.noise_enabled.then_some(rv_noisy.as_slice()),
        "#fb923c",
    );
    let rv_path = target_dir.join("radial_velocity.svg");
    fs::write(&rv_path, rv_svg).map_err(|e| format!("Failed writing radial_velocity.svg: {e}"))?;
    files_written.push(rv_path.display().to_string());

    // 4. Transmission spectrum CSV & SVG (if available)
    if let Some(spec_csv) = format_transmission_spectrum_csv(state) {
        let sp_csv_path = target_dir.join("spectrum.csv");
        fs::write(&sp_csv_path, spec_csv)
            .map_err(|e| format!("Failed writing spectrum.csv: {e}"))?;
        files_written.push(sp_csv_path.display().to_string());
    }
    if let Some(ref spec) = state.inspected_spectrum {
        let lam_f64: Vec<f64> = spec.wavelengths_um.iter().map(|&v| f64::from(v)).collect();
        let abs_f64: Vec<f64> = spec
            .absorption_norm
            .iter()
            .map(|&v| f64::from(v) * 100.0)
            .collect();
        let sp_svg = render_publication_svg_plot(
            &format!("Transmission Spectrum — {} (0.6-14 um)", spec.target_name),
            "Wavelength (um)",
            "Relative Absorption (%)",
            &lam_f64,
            &abs_f64,
            None,
            "#34d399",
        );
        let sp_svg_path = target_dir.join("transmission_spectrum.svg");
        fs::write(&sp_svg_path, sp_svg)
            .map_err(|e| format!("Failed writing transmission_spectrum.svg: {e}"))?;
        files_written.push(sp_svg_path.display().to_string());
    }

    Ok(ObservatoryExportResult {
        dir_path: target_dir.display().to_string(),
        files_written,
    })
}
