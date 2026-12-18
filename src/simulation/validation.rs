//! Scientific Validation Benchmark Suite.
//!
//! Runs reproducible reference benchmarks across orbital mechanics, planetary climate,
//! stellar evolution, general relativity, and tidal dynamics—comparing Protostellar's
//! actual simulation functions against established physical reference values while
//! tracking relative errors and energy/angular-momentum conservation drift.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::game::ui::NotificationToast;
use crate::simulation::relativity::post_newtonian::calculate_1pn_precession_rate;
use crate::simulation::scenarios::cluster_evolution::stellar_main_sequence_lifespan_myr;
use crate::simulation::thermodynamics::{
    CarbonSilicateCycleState, step_latitude_ebm_and_carbon_cycle,
};
use crate::simulation::tides::moons::compute_tidal_migration_da_dt;
use crate::utils::constants::{AU_TO_KM, EARTH_MASS_SOLAR, EARTH_RADIUS_KM, G_ASTRO};
use crate::utils::math::state_vectors_to_orbital_elements;

/// Scientific domain covered by a validation benchmark case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValidationBenchmarkDomain {
    OrbitalMechanics,
    ClimateThermodynamics,
    StellarEvolution,
    TidalAndRelativistic,
}

impl ValidationBenchmarkDomain {
    pub const fn label(self) -> &'static str {
        match self {
            Self::OrbitalMechanics => "Orbital Mechanics",
            Self::ClimateThermodynamics => "Climate & Thermodynamics",
            Self::StellarEvolution => "Stellar Evolution",
            Self::TidalAndRelativistic => "Tidal & Relativistic",
        }
    }
}

/// Quantitative comparison of one simulation benchmark against a known physical reference.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationBenchmarkResult {
    pub id: String,
    pub name: String,
    pub domain: ValidationBenchmarkDomain,
    pub reference_source: String,
    pub metric_name: String,
    pub unit: String,
    pub simulated_value: f64,
    pub reference_value: f64,
    pub relative_error_pct: f64,
    pub tolerance_pct: f64,
    pub conservation_drift_pct: Option<f64>,
    pub passed: bool,
    pub notes: String,
}

/// Aggregated report produced by [`run_scientific_validation_suite`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationSuiteReport {
    pub app_version: String,
    pub total_benchmarks: usize,
    pub passed_count: usize,
    pub failed_count: usize,
    pub max_relative_error_pct: f64,
    pub results: Vec<ValidationBenchmarkResult>,
}

impl ValidationSuiteReport {
    /// Formats a publication-friendly Markdown table summarizing every benchmark result.
    pub fn format_markdown_summary(&self) -> String {
        let mut md = format!(
            "# Protostellar v{} — Scientific Validation Benchmark Report\n\n\
             **Status:** {}/{} Passed (Failed: {}) | **Max Relative Error:** {:.4}%\n\n\
             | Benchmark | Domain | Simulated | Reference | Rel Err (%) | Drift (%) | Status |\n\
             |---|---|---:|---:|---:|---:|---|\n",
            self.app_version,
            self.passed_count,
            self.total_benchmarks,
            self.failed_count,
            self.max_relative_error_pct,
        );
        for r in &self.results {
            let drift = r
                .conservation_drift_pct
                .map_or_else(|| "—".to_string(), |d| format!("{d:.5}%"));
            let badge = if r.passed { "PASS" } else { "FAIL" };
            let _ = writeln!(
                md,
                "| {} | {} | {:.4} {} | {:.4} {} | {:.4}% | {} | {} |",
                r.name,
                r.domain.label(),
                r.simulated_value,
                r.unit,
                r.reference_value,
                r.unit,
                r.relative_error_pct,
                drift,
                badge,
            );
        }
        md
    }

    /// Persists both `validation_suite_report.json` and `validation_suite_report.md` to `dir`.
    pub fn write_report_to_dir(&self, dir: &Path) -> std::io::Result<(PathBuf, PathBuf)> {
        fs::create_dir_all(dir)?;
        let json_path = dir.join("validation_suite_report.json");
        let md_path = dir.join("validation_suite_report.md");
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        fs::write(&json_path, json)?;
        fs::write(&md_path, self.format_markdown_summary())?;
        Ok((json_path, md_path))
    }
}

/// Event triggering an in-app execution and export of the scientific validation suite.
#[derive(Message, Debug, Clone, Default)]
pub struct RunScientificValidationEvent {
    pub output_dir_override: Option<PathBuf>,
}

fn build_benchmark(
    id: &str,
    name: &str,
    domain: ValidationBenchmarkDomain,
    reference_source: &str,
    metric_name: &str,
    unit: &str,
    simulated_value: f64,
    reference_value: f64,
    tolerance_pct: f64,
    conservation_drift_pct: Option<f64>,
    notes: String,
) -> ValidationBenchmarkResult {
    let rel_err = if reference_value.abs() > 1e-12 {
        ((simulated_value - reference_value).abs() / reference_value.abs()) * 100.0
    } else {
        (simulated_value - reference_value).abs() * 100.0
    };
    let drift_ok = conservation_drift_pct.is_none_or(|d| d <= 0.05);
    let passed = simulated_value.is_finite() && rel_err <= tolerance_pct && drift_ok;
    ValidationBenchmarkResult {
        id: id.to_string(),
        name: name.to_string(),
        domain,
        reference_source: reference_source.to_string(),
        metric_name: metric_name.to_string(),
        unit: unit.to_string(),
        simulated_value,
        reference_value,
        relative_error_pct: rel_err,
        tolerance_pct,
        conservation_drift_pct,
        passed,
        notes,
    }
}

/// Benchmark 1: Symplectic 5-orbit Earth–Sun integration checking orbital period and energy/L conservation.
fn benchmark_kepler_earth_sun_conservation() -> ValidationBenchmarkResult {
    let mu = G_ASTRO * (1.0 + EARTH_MASS_SOLAR);
    let mut pos = DVec3::new(1.0, 0.0, 0.0);
    let mut vel = DVec3::new(0.0, 0.0, mu.sqrt());
    let e0 = 0.5 * vel.length_squared() - mu / pos.length();
    let l0 = pos.cross(vel).length();

    // 5 full orbits at dt = 0.0005 yr (10,000 symplectic velocity-Verlet steps).
    let dt = 0.0005_f64;
    let steps = 10_000_usize;
    let mut max_e_drift_pct = 0.0_f64;
    let mut max_l_drift_pct = 0.0_f64;
    let mut acc = -mu * pos / pos.length().powi(3);

    for _ in 0..steps {
        let v_half = vel + acc * (0.5 * dt);
        pos += v_half * dt;
        acc = -mu * pos / pos.length().powi(3);
        vel = v_half + acc * (0.5 * dt);

        let e = 0.5 * vel.length_squared() - mu / pos.length();
        let l = pos.cross(vel).length();
        max_e_drift_pct = max_e_drift_pct.max(((e - e0).abs() / e0.abs()) * 100.0);
        max_l_drift_pct = max_l_drift_pct.max(((l - l0).abs() / l0.abs()) * 100.0);
    }

    let els = state_vectors_to_orbital_elements(pos, vel, 1.0, EARTH_MASS_SOLAR);
    let period_yr = els.map_or(0.0, |e| {
        std::f64::consts::TAU * (e.semi_major_axis.powi(3) / mu).sqrt()
    });

    build_benchmark(
        "orb_earth_sun_5yr",
        "Earth–Sun 5-Orbit Symplectic Conservation",
        ValidationBenchmarkDomain::OrbitalMechanics,
        "Kepler's Third Law & Vis-Viva (IAU 2015)",
        "Orbital Period",
        "yr",
        period_yr,
        1.0,
        0.1,
        Some(max_e_drift_pct.max(max_l_drift_pct)),
        format!(
            "Max |ΔE/E0| = {max_e_drift_pct:.6}%, Max |ΔL/L0| = {max_l_drift_pct:.6}% over 5.0 yr"
        ),
    )
}

/// Benchmark 2: Mars eccentric orbit state-vector to orbital-elements round-trip vs NASA Fact Sheet.
fn benchmark_mars_orbital_elements() -> ValidationBenchmarkResult {
    let a_ref = 1.523_679_f64;
    let e_ref = 0.093_4_f64;
    let m_mars = 0.1074 * EARTH_MASS_SOLAR;
    let mu = G_ASTRO * (1.0 + m_mars);
    let r_peri = a_ref * (1.0 - e_ref);
    let v_peri = (mu * (1.0 + e_ref) / (a_ref * (1.0 - e_ref))).sqrt();

    let els = state_vectors_to_orbital_elements(
        DVec3::new(r_peri, 0.0, 0.0),
        DVec3::new(0.0, 0.0, v_peri),
        1.0,
        m_mars,
    );
    let sim_period = els.map_or(0.0, |el| {
        std::f64::consts::TAU * (el.semi_major_axis.powi(3) / mu).sqrt()
    });
    let ref_period = 1.8808;

    build_benchmark(
        "orb_mars_elements",
        "Mars Eccentric Orbit Period (NASA Fact Sheet)",
        ValidationBenchmarkDomain::OrbitalMechanics,
        "NASA Planetary Fact Sheet (a=1.5237 AU, e=0.0934)",
        "Sidereal Period",
        "yr",
        sim_period,
        ref_period,
        0.15,
        None,
        format!(
            "Recovered a={:.4} AU, e={:.4}",
            els.map_or(0.0, |el| el.semi_major_axis),
            els.map_or(0.0, |el| el.eccentricity)
        ),
    )
}

/// Benchmark 3: Earth 1D latitude-banded climate EBM & carbonate–silicate thermostat equilibrium.
fn benchmark_earth_climate_ebm() -> ValidationBenchmarkResult {
    let mut cycle = CarbonSilicateCycleState::default();
    for _ in 0..80 {
        step_latitude_ebm_and_carbon_cycle(&mut cycle, 1.0, 5778.0, true, 1.0, 0.25);
    }
    let mean_t = f64::from(cycle.global_mean_temp_k());
    build_benchmark(
        "clim_earth_1d_ebm",
        "Earth 1D Latitude EBM & CO₂ Thermostat",
        ValidationBenchmarkDomain::ClimateThermodynamics,
        "Kasting et al. (1993) Habitable Zone Reference (288 K)",
        "Global Mean Surface Temp",
        "K",
        mean_t,
        288.0,
        8.0,
        None,
        format!(
            "Equilibrium pCO2 = {:.4} bar, Polar/Eq = {:.1}/{:.1} K",
            cycle.co2_bar, cycle.bands.polar_temp_k, cycle.bands.equatorial_temp_k
        ),
    )
}

/// Benchmark 4: Solar main-sequence lifetime vs Kippenhahn & Weigert textbook reference (10 Gyr).
fn benchmark_solar_main_sequence_lifetime() -> ValidationBenchmarkResult {
    let sim_myr = stellar_main_sequence_lifespan_myr(1.0);
    let ob_myr = stellar_main_sequence_lifespan_myr(10.0);
    build_benchmark(
        "stel_solar_ms_lifetime",
        "1.0 M☉ Main-Sequence Lifetime",
        ValidationBenchmarkDomain::StellarEvolution,
        "Kippenhahn & Weigert Solar Reference (10,000 Myr)",
        "Main-Sequence Lifespan",
        "Myr",
        sim_myr,
        10_000.0,
        5.0,
        None,
        format!("10 M☉ B-star lifetime = {ob_myr:.1} Myr (expected ~20–35 Myr)"),
    )
}

/// Benchmark 5: General Relativistic 1PN perihelion precession of Mercury (42.98″/century).
fn benchmark_mercury_gr_precession() -> ValidationBenchmarkResult {
    let (_, sim_arcsec_per_century) = calculate_1pn_precession_rate(1.0, 0.387_098, 0.205_630);
    build_benchmark(
        "rel_mercury_1pn",
        "Mercury GR 1PN Perihelion Precession",
        ValidationBenchmarkDomain::TidalAndRelativistic,
        "Einstein (1915) / IAU Reference (42.98″/century)",
        "Perihelion Advance",
        "″/century",
        sim_arcsec_per_century,
        42.98,
        1.5,
        None,
        "Evaluated via simulation::relativity::post_newtonian::calculate_1pn_precession_rate"
            .to_string(),
    )
}

/// Benchmark 6: Earth–Moon secular tidal recession rate vs Lunar Laser Ranging (+3.8 cm/yr).
fn benchmark_earth_moon_tidal_recession() -> ValidationBenchmarkResult {
    let a_moon_au = 384_400.0 / AU_TO_KM;
    let r_earth_au = EARTH_RADIUS_KM / AU_TO_KM;
    let m_moon_solar = 0.0123 * EARTH_MASS_SOLAR;
    let da_dt_au_yr = compute_tidal_migration_da_dt(
        a_moon_au,
        EARTH_MASS_SOLAR,
        m_moon_solar,
        r_earth_au,
        true,
        0.025,
    );
    // Convert AU/yr to cm/yr: 1 AU = 1.495978707e13 cm
    let cm_per_yr = da_dt_au_yr * AU_TO_KM * 100_000.0;
    build_benchmark(
        "tide_earth_moon_llr",
        "Earth–Moon Secular Tidal Recession",
        ValidationBenchmarkDomain::TidalAndRelativistic,
        "Lunar Laser Ranging (+3.82 cm/yr, k2/Q ≈ 0.025)",
        "Semi-Major Axis Drift",
        "cm/yr",
        cm_per_yr,
        3.82,
        25.0,
        None,
        "Darwin–Goldreich tidal torque scaling at Earth ocean dissipation k2/Q = 0.025".to_string(),
    )
}

/// Runs all 6 scientific validation benchmarks and returns an aggregated [`ValidationSuiteReport`].
pub fn run_scientific_validation_suite() -> ValidationSuiteReport {
    let results = vec![
        benchmark_kepler_earth_sun_conservation(),
        benchmark_mars_orbital_elements(),
        benchmark_earth_climate_ebm(),
        benchmark_solar_main_sequence_lifetime(),
        benchmark_mercury_gr_precession(),
        benchmark_earth_moon_tidal_recession(),
    ];
    let total = results.len();
    let passed = results.iter().filter(|r| r.passed).count();
    let max_err = results
        .iter()
        .map(|r| r.relative_error_pct)
        .fold(0.0_f64, f64::max);

    ValidationSuiteReport {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        total_benchmarks: total,
        passed_count: passed,
        failed_count: total.saturating_sub(passed),
        max_relative_error_pct: max_err,
        results,
    }
}

/// ECS system executing the scientific validation benchmark suite and exporting JSON + Markdown reports.
pub fn handle_run_scientific_validation_system(
    mut events: MessageReader<RunScientificValidationEvent>,
    mut toast: Option<ResMut<NotificationToast>>,
) {
    for ev in events.read() {
        let report = run_scientific_validation_suite();
        let dir = ev
            .output_dir_override
            .clone()
            .unwrap_or_else(|| crate::utils::app_paths::exports_dir().join("validation"));
        match report.write_report_to_dir(&dir) {
            Ok((json_path, md_path)) => {
                if let Some(ref mut t) = toast {
                    t.message = format!(
                        "🧪 Scientific Validation: {}/{} Passed (Max Err: {:.2}%) → {} + {}",
                        report.passed_count,
                        report.total_benchmarks,
                        report.max_relative_error_pct,
                        md_path.display(),
                        json_path.display()
                    );
                    t.timer = 4.5;
                }
            }
            Err(err) => {
                if let Some(ref mut t) = toast {
                    t.message = format!("⚠️ Validation export failed: {err}");
                    t.timer = 3.0;
                }
            }
        }
    }
}
