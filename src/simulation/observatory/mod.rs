//! Exoplanet Transit Photometry, Radial Velocity, Astrometry & JWST-Style Transmission
//! Spectroscopy Observatory (`Shift+B`).
//!
//! Computes real-time stellar flux dips $\Delta F / F = (R_p / R_\star)^2$ with quadratic limb
//! darkening, stellar reflex radial velocity (m/s), astrometric wobble ($\mu\text{as}$),
//! platform-calibrated instrument noise & SNR discovery thresholds, $0.6\text{–}14\,\mu\text{m}$
//! molecular transmission absorption spectra, and publication-ready CSV/JSON/SVG exports.

pub mod agenda;
pub mod export;
pub mod instruments;

pub use agenda::*;
pub use export::*;
pub use instruments::*;

use std::collections::VecDeque;
use std::path::PathBuf;

use bevy::math::DVec3;
use bevy::prelude::*;
use rustc_hash::FxHashSet;

use crate::game::ui::NotificationToast;
use crate::simulation::components::{
    BiosphereState, BodyType, CelestialBody, CentralStar, ElementalComposition, Mass,
    PlanetaryClimate, Radius, SimPosition, SimVelocity, VolatileInventory,
};
use crate::simulation::economy::ScienceData;
use crate::simulation::resources::{PlayerInteractionState, SimTime};
use crate::simulation::scenarios::ActiveScenarioState;
use crate::simulation::serialization::DeterministicRunMetadata;

/// Rolling light-curve sample buffer capacity (displayed in the Observatory panel).
pub const LIGHT_CURVE_CAPACITY: usize = 96;

/// Number of wavelength bins spanning `0.6..=14.0` µm on a logarithmic grid.
pub const SPECTRUM_BINS: usize = 48;

/// Science Data awarded on first transit detection of a given world.
pub const FIRST_TRANSIT_SCIENCE_BONUS: f64 = 25.0;

/// Science Data awarded on first biosignature (`O2` / `O3`) spectral detection of a living world.
pub const FIRST_BIOSIGNATURE_SCIENCE_BONUS: f64 = 75.0;

/// Spectral species badge detected in a target world's transmission spectrum.
#[derive(Debug, Clone, PartialEq)]
pub struct DetectedSpeciesBadge {
    pub formula: &'static str,
    pub name: &'static str,
    pub peak_micron: f32,
    pub strength: f32,
    pub is_biosignature: bool,
}

/// Synthesized `0.6..=14.0` µm transmission absorption spectrum for a target world.
#[derive(Debug, Clone, PartialEq)]
pub struct TransmissionSpectrum {
    pub target_name: String,
    pub wavelengths_um: [f32; SPECTRUM_BINS],
    /// Normalized relative absorption depth in `[0.0, 1.0]` per wavelength bin.
    pub absorption_norm: [f32; SPECTRUM_BINS],
    /// Baseline geometric transit depth `(R_p / R_star)^2` in parts per million (ppm).
    pub transit_depth_ppm: f64,
    pub detected_species: Vec<DetectedSpeciesBadge>,
}

/// Live state for the Exoplanet Transit, RV, Astrometry & Spectroscopy Observatory (`Shift+B`).
#[derive(Resource, Debug, Clone)]
pub struct ObservatoryState {
    pub is_open: bool,
    pub light_curve_flux: VecDeque<f64>,
    pub current_flux: f64,
    pub current_dip_ppm: f64,
    pub active_transiting_body: Option<String>,
    pub host_star_name: String,
    pub inspected_spectrum: Option<TransmissionSpectrum>,
    pub detected_transits: FxHashSet<String>,
    pub detected_biosignatures: FxHashSet<String>,
    pub sample_accum_secs: f32,
    /// Active observatory platform controlling instrument noise floors.
    pub platform: ObserverPlatform,
    /// Active view tab inside the Observatory drawer.
    pub view_mode: ObservatoryViewMode,
    /// Assumed observer distance in parsecs for astrometric reflex wobble (default `10.0 pc`).
    pub observer_distance_pc: f64,
    /// Whether realistic photon/instrument Gaussian noise is injected into measurements.
    pub noise_enabled: bool,
    /// Whether blind discovery mode hides undetected planets until SNR thresholds are cleared.
    pub blind_discovery_mode: bool,
    /// Deterministic noise seed for reproducible observation series.
    pub noise_seed: u64,
    /// Monotonic sample counter for deterministic noise evaluation.
    pub sample_counter: u64,
    /// Rolling multi-instrument time-series samples (for RV/astrometry charts & CSV/SVG export).
    pub samples: VecDeque<ObservatorySample>,
    /// Latest instantaneous true stellar radial velocity in `m/s`.
    pub current_rv_ms: f64,
    /// Latest noisy stellar radial velocity in `m/s`.
    pub current_rv_noisy_ms: f64,
    /// Latest stellar astrometric wobble amplitude in `µas`.
    pub current_astrom_uas: f64,
    /// Exoplanet candidates confirmed via constrained instrument SNR thresholds.
    pub discovered_candidates: Vec<DiscoveredCandidate>,
    /// Path of the most recent CSV/JSON/SVG export bundle.
    pub last_export_path: Option<String>,
    /// Active science agenda with recharging telescope-time budget and follow-up campaigns.
    pub agenda: ScienceAgendaState,
}

impl Default for ObservatoryState {
    fn default() -> Self {
        let mut buf = VecDeque::with_capacity(LIGHT_CURVE_CAPACITY);
        for _ in 0..LIGHT_CURVE_CAPACITY {
            buf.push_back(1.0);
        }
        Self {
            is_open: false,
            light_curve_flux: buf,
            current_flux: 1.0,
            current_dip_ppm: 0.0,
            active_transiting_body: None,
            host_star_name: String::from("Host Star"),
            inspected_spectrum: None,
            detected_transits: FxHashSet::default(),
            detected_biosignatures: FxHashSet::default(),
            sample_accum_secs: 0.0,
            platform: ObserverPlatform::SpaceTelescope,
            view_mode: ObservatoryViewMode::TransitAndSpectrum,
            observer_distance_pc: 10.0,
            noise_enabled: true,
            blind_discovery_mode: false,
            noise_seed: 0x5EED_0B5E_0020,
            sample_counter: 0,
            samples: VecDeque::with_capacity(LIGHT_CURVE_CAPACITY),
            current_rv_ms: 0.0,
            current_rv_noisy_ms: 0.0,
            current_astrom_uas: 0.0,
            discovered_candidates: Vec::new(),
            last_export_path: None,
            agenda: ScienceAgendaState::default(),
        }
    }
}

/// Returns the logarithmic wavelength grid (`0.6..=14.0` µm) used by the transmission spectrograph.
#[must_use]
pub fn spectrum_wavelength_grid() -> [f32; SPECTRUM_BINS] {
    let mut grid = [0.6_f32; SPECTRUM_BINS];
    let log_min = 0.6_f32.ln();
    let log_max = 14.0_f32.ln();
    let denom = (SPECTRUM_BINS - 1) as f32;
    for (i, slot) in grid.iter_mut().enumerate() {
        let frac = (i as f32) / denom;
        *slot = (log_min + frac * (log_max - log_min)).exp();
    }
    grid
}

/// Computes the normalized stellar flux `F / F_0` during a planetary transit with quadratic
/// limb darkening `(u1, u2)` at impact parameter `b = d_perp / R_star` and radius ratio
/// `k = R_p / R_star`.
#[must_use]
pub fn compute_quadratic_limb_darkening_flux(
    impact_param_b: f64,
    radius_ratio_k: f64,
    u1: f64,
    u2: f64,
) -> f64 {
    if !impact_param_b.is_finite()
        || !radius_ratio_k.is_finite()
        || radius_ratio_k <= 0.0
        || impact_param_b < 0.0
        || impact_param_b >= 1.0 + radius_ratio_k
    {
        return 1.0;
    }

    let k = radius_ratio_k.min(1.0);
    let overlap = if impact_param_b <= (1.0 - k).max(0.0) {
        1.0
    } else {
        let t = ((1.0 + k - impact_param_b) / (2.0 * k)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };

    let r_proj = impact_param_b.min(0.999);
    let mu = (1.0 - r_proj * r_proj).max(0.0).sqrt();
    let one_minus_mu = 1.0 - mu;
    let i_mu = (1.0 - u1 * one_minus_mu - u2 * one_minus_mu * one_minus_mu).max(0.05);
    let i_avg = (1.0 - u1 / 3.0 - u2 / 6.0).max(0.1);

    let dip = (k * k * overlap * (i_mu / i_avg)).clamp(0.0, 1.0);
    (1.0 - dip).clamp(0.0, 1.0)
}

/// Computes the projected transit impact parameter `b = d_perp / R_star` when a body sits
/// in front of the host star along unit vector `observer_dir` (pointing from star toward observer).
#[must_use]
pub fn compute_transit_impact_parameter(
    star_pos: DVec3,
    body_pos: DVec3,
    observer_dir: DVec3,
    star_radius_au: f64,
) -> Option<f64> {
    if star_radius_au <= 1e-12 {
        return None;
    }
    let dir = observer_dir.normalize_or_zero();
    if dir.length_squared() < 0.5 {
        return None;
    }
    let rel = body_pos - star_pos;
    let along = rel.dot(dir);
    if along <= 0.0 {
        return None;
    }
    let perp = rel - dir * along;
    Some(perp.length() / star_radius_au)
}

#[derive(Clone, Copy)]
struct MolecularAbundances {
    h2o: f32,
    co2: f32,
    ch4: f32,
    o2_o3: f32,
    nh3: f32,
    h2_he: f32,
    n2: f32,
}

fn extract_molecular_abundances(
    body_type: BodyType,
    opt_elem: Option<&ElementalComposition>,
    opt_vol: Option<&VolatileInventory>,
    opt_bio: Option<&BiosphereState>,
    opt_climate: Option<&PlanetaryClimate>,
) -> MolecularAbundances {
    let pressure = opt_vol.map_or(0.0_f32, |v| v.atmospheric_pressure_bar.max(0.0));
    let ocean_cov = opt_vol.map_or(0.0_f32, |v| v.ocean_coverage_frac.clamp(0.0, 1.0));
    let is_giant = matches!(body_type, BodyType::GasGiant | BodyType::IceGiant);

    if !is_giant && pressure < 0.002 && ocean_cov < 0.01 {
        return MolecularAbundances {
            h2o: 0.0,
            co2: 0.0,
            ch4: 0.0,
            o2_o3: 0.0,
            nh3: 0.0,
            h2_he: 0.0,
            n2: 0.0,
        };
    }

    let elem = opt_elem.copied().unwrap_or_default();
    let atmo_scale = if is_giant {
        1.0
    } else {
        ((pressure / 0.01).max(0.1).ln().max(0.0) / 4.5 + 0.35).clamp(0.25, 1.0)
    };

    let h2_he = ((elem.hydrogen + elem.helium) as f32 * 1.25).clamp(0.0, 1.0);
    let h2o_raw = (elem.water as f32 * 180.0).min(0.85)
        + ocean_cov * 0.65
        + opt_climate.map_or(0.0, |c| {
            if c.surface_temperature_k > 250.0 && c.surface_temperature_k < 420.0 {
                0.20 * ocean_cov
            } else {
                0.0
            }
        });
    let h2o = (h2o_raw * atmo_scale).clamp(0.0, 1.0);

    let volatile_sum = (elem.nitrogen
        + elem.carbon_dioxide
        + elem.methane
        + elem.ammonia
        + elem.water
        + elem.hydrogen
        + elem.helium)
        .max(1e-6);

    let co2_rel = (elem.carbon_dioxide / volatile_sum) as f32;
    let co2_boost = if !is_giant && pressure > 5.0 {
        0.55
    } else {
        0.0
    };
    let co2 = ((co2_rel * 1.6 + co2_boost) * atmo_scale).clamp(0.0, 1.0);

    let ch4_rel = (elem.methane / volatile_sum) as f32;
    let ch4 =
        ((ch4_rel * 3.8 + (elem.methane as f32 * 45.0).min(0.55)) * atmo_scale).clamp(0.0, 1.0);

    let nh3_rel = (elem.ammonia / volatile_sum) as f32;
    let nh3 =
        ((nh3_rel * 4.5 + (elem.ammonia as f32 * 110.0).min(0.75)) * atmo_scale).clamp(0.0, 1.0);

    let n2_rel = (elem.nitrogen / volatile_sum) as f32;
    let n2 = (n2_rel * 1.35 * atmo_scale).clamp(0.0, 1.0);

    let o2_o3 = opt_bio.map_or(0.0, |bio| {
        if bio.biomass_coverage_frac > 0.05 && bio.habitability_score > 0.25 {
            (bio.biomass_coverage_frac * 0.95 + bio.habitability_score * 0.25).clamp(0.0, 1.0)
        } else {
            0.0
        }
    });

    MolecularAbundances {
        h2o,
        co2,
        ch4,
        o2_o3,
        nh3,
        h2_he,
        n2,
    }
}

#[inline]
fn gauss_band(lambda: f32, center: f32, width: f32) -> f32 {
    let x = (lambda - center) / width.max(0.01);
    (-0.5 * x * x).exp()
}

/// Synthesizes a `0.6..=14.0` µm transmission absorption spectrum and detected molecular species
/// badges from a world's live chemistry, volatiles, climate, and biosphere.
#[allow(
    clippy::too_many_arguments,
    reason = "Transmission spectroscopy synthesizes molecular bands from chemistry, volatiles, climate, and biosphere"
)]
#[must_use]
pub fn synthesize_transmission_spectrum(
    name: &str,
    body_type: BodyType,
    radius_au: f64,
    star_radius_au: f64,
    opt_elem: Option<&ElementalComposition>,
    opt_vol: Option<&VolatileInventory>,
    opt_bio: Option<&BiosphereState>,
    opt_climate: Option<&PlanetaryClimate>,
) -> TransmissionSpectrum {
    let wavelengths_um = spectrum_wavelength_grid();
    let mut absorption_norm = [0.0_f32; SPECTRUM_BINS];
    let abund = extract_molecular_abundances(body_type, opt_elem, opt_vol, opt_bio, opt_climate);

    for (lam, slot) in wavelengths_um.iter().zip(absorption_norm.iter_mut()) {
        let l = *lam;
        let rayleigh = abund.h2_he * (0.48 * (0.6 / l).powf(2.2) + 0.12);
        let n2_haze = abund.n2 * (0.28 * (0.6 / l).powf(1.5) + 0.06);
        let h2o_band = abund.h2o
            * (0.65 * gauss_band(l, 1.40, 0.14)
                + 0.78 * gauss_band(l, 1.90, 0.18)
                + 0.92 * gauss_band(l, 2.70, 0.28)
                + 0.85 * gauss_band(l, 6.30, 0.65));
        let co2_band = abund.co2
            * (0.45 * gauss_band(l, 2.02, 0.14)
                + 1.00 * gauss_band(l, 4.30, 0.34)
                + 0.72 * gauss_band(l, 13.6, 0.95));
        let ch4_band = abund.ch4
            * (0.62 * gauss_band(l, 2.30, 0.18)
                + 0.95 * gauss_band(l, 3.32, 0.28)
                + 0.88 * gauss_band(l, 7.70, 0.58));
        let o2_o3_band =
            abund.o2_o3 * (0.86 * gauss_band(l, 0.76, 0.065) + 0.94 * gauss_band(l, 9.60, 0.55));
        let nh3_band =
            abund.nh3 * (0.35 * gauss_band(l, 2.00, 0.14) + 0.88 * gauss_band(l, 10.5, 0.65));

        *slot = (rayleigh + n2_haze + h2o_band + co2_band + ch4_band + o2_o3_band + nh3_band)
            .clamp(0.0, 1.0);
    }

    let mut detected_species = Vec::new();
    let candidates = [
        ("H2O", "Water Vapor", 2.70, abund.h2o, false),
        ("CO2", "Carbon Dioxide", 4.30, abund.co2, false),
        ("CH4", "Methane", 3.32, abund.ch4, false),
        ("O2/O3", "Oxygen / Ozone", 9.60, abund.o2_o3, true),
        ("NH3", "Ammonia", 10.5, abund.nh3, false),
        ("H2/He", "Hydrogen-Helium", 0.60, abund.h2_he, false),
        ("N2", "Nitrogen Haze", 0.60, abund.n2, false),
    ];
    for (formula, sp_name, peak, strength, is_bio) in candidates {
        if strength >= 0.18 {
            detected_species.push(DetectedSpeciesBadge {
                formula,
                name: sp_name,
                peak_micron: peak,
                strength,
                is_biosignature: is_bio,
            });
        }
    }
    detected_species.sort_by(|a, b| b.strength.total_cmp(&a.strength));

    let k = if star_radius_au > 1e-12 {
        (radius_au / star_radius_au).clamp(0.0, 1.0)
    } else {
        0.0
    };

    TransmissionSpectrum {
        target_name: name.to_string(),
        wavelengths_um,
        absorption_norm,
        transit_depth_ppm: k * k * 1.0e6,
        detected_species,
    }
}

/// Awards deduplicated Science Data bonuses when first detecting a transiting exoplanet
/// or an atmospheric biosignature (`O2/O3`). Returns newly awarded Science Data points.
pub fn award_observatory_discoveries(
    state: &mut ObservatoryState,
    science: &mut ScienceData,
    body_name: &str,
    has_biosignature: bool,
    elapsed_years: f64,
) -> f64 {
    let mut awarded = 0.0;
    if state.detected_transits.insert(body_name.to_string()) {
        science.record_discovery(
            format!("Transit Detected: {body_name}"),
            format!("Photometric transit dip recorded for {body_name}"),
            FIRST_TRANSIT_SCIENCE_BONUS,
            elapsed_years,
        );
        awarded += FIRST_TRANSIT_SCIENCE_BONUS;
    }
    if has_biosignature && state.detected_biosignatures.insert(body_name.to_string()) {
        science.record_discovery(
            format!("Biosignature Spectrum: {body_name}"),
            format!("O2/O3 atmospheric absorption bands detected on {body_name}"),
            FIRST_BIOSIGNATURE_SCIENCE_BONUS,
            elapsed_years,
        );
        awarded += FIRST_BIOSIGNATURE_SCIENCE_BONUS;
    }
    awarded
}

type ObservatoryBodyQueryItem<'a> = (
    Entity,
    &'a CelestialBody,
    &'a SimPosition,
    Option<&'a SimVelocity>,
    Option<&'a Mass>,
    &'a Radius,
    Option<&'a ElementalComposition>,
    Option<&'a VolatileInventory>,
    Option<&'a BiosphereState>,
    Option<&'a PlanetaryClimate>,
);

type ObservatoryStarQueryItem<'a> = (
    &'a CelestialBody,
    &'a SimPosition,
    Option<&'a SimVelocity>,
    Option<&'a Mass>,
    &'a Radius,
);

fn resolve_observer_direction(
    star_pos: DVec3,
    opt_origin: Option<&crate::rendering::origin::RenderOrigin>,
    camera_query: &Query<&Transform, With<Camera3d>>,
) -> DVec3 {
    let origin = opt_origin.copied().unwrap_or_default();
    camera_query.iter().next().map_or(DVec3::Z, |tf| {
        let cam_sim = origin.to_sim(tf.translation);
        let v = DVec3::new(cam_sim.x - star_pos.x, 0.0, cam_sim.z - star_pos.z);
        if v.length_squared() > 1e-6 {
            v.normalize()
        } else {
            DVec3::Z
        }
    })
}

fn sample_multi_instrument_telemetry(
    state: &mut ObservatoryState,
    total_flux: f64,
    rv_true_ms: f64,
    astrom_x_uas: f64,
    astrom_y_uas: f64,
    elapsed_yr: f64,
    dt_secs: f32,
    is_paused: bool,
) {
    let noise_scale = if state.noise_enabled { 1.0 } else { 0.0 };
    let idx = state.sample_counter;
    let flux_noise = deterministic_gaussian(state.noise_seed, idx, 1)
        * (state.platform.photometry_sigma_ppm() * 1e-6)
        * noise_scale;
    let rv_noise = deterministic_gaussian(state.noise_seed, idx, 2)
        * state.platform.rv_sigma_ms()
        * noise_scale;
    let astrom_nx = deterministic_gaussian(state.noise_seed, idx, 3)
        * state.platform.astrometry_sigma_uas()
        * noise_scale;
    let astrom_ny = deterministic_gaussian(state.noise_seed, idx, 4)
        * state.platform.astrometry_sigma_uas()
        * noise_scale;

    let flux_noisy = (total_flux + flux_noise).clamp(0.0, 1.05);
    let rv_noisy = rv_true_ms + rv_noise;
    state.current_rv_ms = rv_true_ms;
    state.current_rv_noisy_ms = rv_noisy;
    state.current_astrom_uas = astrom_x_uas.hypot(astrom_y_uas);

    if !is_paused {
        state.sample_accum_secs += dt_secs;
        if state.sample_accum_secs >= 0.125 {
            state.sample_accum_secs = 0.0;
            state.sample_counter = state.sample_counter.saturating_add(1);
            if state.light_curve_flux.len() >= LIGHT_CURVE_CAPACITY {
                state.light_curve_flux.pop_front();
            }
            state.light_curve_flux.push_back(if state.noise_enabled {
                flux_noisy
            } else {
                total_flux
            });
            if state.samples.len() >= LIGHT_CURVE_CAPACITY {
                state.samples.pop_front();
            }
            state.samples.push_back(ObservatorySample {
                time_yr: elapsed_yr,
                flux_true: total_flux,
                flux_noisy,
                rv_true_ms,
                rv_noisy_ms: rv_noisy,
                astrom_x_uas: astrom_x_uas + astrom_nx,
                astrom_y_uas: astrom_y_uas + astrom_ny,
            });
        }
    }
}

fn update_inspected_transmission_spectrum(
    state: &mut ObservatoryState,
    star_rad_au: f64,
    elapsed_yr: f64,
    transiting_ent: Option<Entity>,
    player_state: Option<&PlayerInteractionState>,
    science: &mut Option<ResMut<ScienceData>>,
    bodies_query: &Query<ObservatoryBodyQueryItem, Without<CentralStar>>,
) {
    if let Some(t_ent) = transiting_ent
        && let Ok((_, t_body, _, _, _, t_rad, t_elem, t_vol, t_bio, t_climate)) =
            bodies_query.get(t_ent)
        && let Some(sci) = science.as_deref_mut()
    {
        let t_spec = synthesize_transmission_spectrum(
            &t_body.name,
            t_body.body_type,
            t_rad.0,
            star_rad_au,
            t_elem,
            t_vol,
            t_bio,
            t_climate,
        );
        let t_bio_flag = t_spec.detected_species.iter().any(|s| s.is_biosignature);
        award_observatory_discoveries(state, sci, &t_body.name, t_bio_flag, elapsed_yr);
    }

    let target_ent = player_state
        .and_then(|ps| ps.selected_entity)
        .filter(|&e| {
            bodies_query
                .get(e)
                .is_ok_and(|(_, b, ..)| !b.body_type.is_star_or_remnant())
        })
        .or(transiting_ent);

    if let Some(ent) = target_ent
        && let Ok((_, body, _, _, _, rad, opt_elem, opt_vol, opt_bio, opt_climate)) =
            bodies_query.get(ent)
    {
        let spec = synthesize_transmission_spectrum(
            &body.name,
            body.body_type,
            rad.0,
            star_rad_au,
            opt_elem,
            opt_vol,
            opt_bio,
            opt_climate,
        );
        let has_bio = spec.detected_species.iter().any(|s| s.is_biosignature);
        if let Some(sci) = science.as_deref_mut()
            && state.is_open
            && has_bio
            && state.detected_biosignatures.insert(body.name.clone())
        {
            sci.record_discovery(
                format!("Biosignature Spectrum: {}", body.name),
                format!(
                    "O2/O3 atmospheric absorption bands detected on {}",
                    body.name
                ),
                FIRST_BIOSIGNATURE_SCIENCE_BONUS,
                elapsed_yr,
            );
        }
        state.inspected_spectrum = Some(spec);
    } else {
        state.inspected_spectrum = None;
    }
}

fn reset_empty_observatory_state(state: &mut ObservatoryState) {
    state.host_star_name.clear();
    state.current_flux = 1.0;
    state.current_dip_ppm = 0.0;
    state.current_rv_ms = 0.0;
    state.current_rv_noisy_ms = 0.0;
    state.current_astrom_uas = 0.0;
    state.active_transiting_body = None;
    state.inspected_spectrum = None;
}

/// Updates live exoplanet transit photometry, radial velocity, astrometry, SNR detections,
/// rolling light curves, and transmission spectroscopy.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Observatory system reads stars, planets, camera line-of-sight, and awards ScienceData"
)]
pub fn update_observatory_system(
    mut state: ResMut<ObservatoryState>,
    time: Res<Time>,
    sim_time: Option<Res<SimTime>>,
    time_warp: Option<Res<crate::simulation::resources::TimeWarp>>,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
    player_state: Option<Res<PlayerInteractionState>>,
    mut science: Option<ResMut<ScienceData>>,
    mut toast: Option<ResMut<NotificationToast>>,
    mut causal: Option<ResMut<crate::simulation::timeline::CausalEventGraph>>,
    timeline: Option<Res<crate::simulation::timeline::TimelineBranchTree>>,
    camera_query: Query<&Transform, With<Camera3d>>,
    stars_query: Query<ObservatoryStarQueryItem, With<CentralStar>>,
    bodies_query: Query<ObservatoryBodyQueryItem, Without<CentralStar>>,
) {
    let Some((star_body, star_pos, opt_star_vel, opt_star_mass, star_rad)) =
        stars_query.iter().next()
    else {
        reset_empty_observatory_state(&mut state);
        return;
    };
    state.host_star_name.clone_from(&star_body.name);

    let star_vel = opt_star_vel.map_or(DVec3::ZERO, |v| v.0);
    let star_mass = opt_star_mass.map_or(1.0, |m| m.0.max(1e-6));
    let observer_dir = resolve_observer_direction(star_pos.0, opt_origin.as_deref(), &camera_query);
    let elapsed_yr = sim_time.as_deref().map_or(0.0, |st| st.elapsed_years);

    let mut total_flux = 1.0_f64;
    let mut deepest_dip = 0.0_f64;
    let mut transiting_name: Option<String> = None;
    let mut transiting_ent: Option<Entity> = None;
    let mut rv_inputs: Vec<(f64, DVec3)> = Vec::new();
    let mut astrom_inputs: Vec<(f64, DVec3)> = Vec::new();

    for (ent, body, pos, opt_vel, opt_mass, rad, ..) in bodies_query.iter() {
        if body.body_type.is_star_or_remnant() {
            continue;
        }
        let m_solar = opt_mass.map_or(0.0, |m| m.0.max(0.0));
        let rel_pos = pos.0 - star_pos.0;
        let rel_vel = opt_vel.map_or(DVec3::ZERO, |v| v.0) - star_vel;
        if m_solar > 0.0 {
            rv_inputs.push((m_solar, rel_vel));
            astrom_inputs.push((m_solar, rel_pos));
        }

        let mut is_transiting = false;
        if let Some(b) =
            compute_transit_impact_parameter(star_pos.0, pos.0, observer_dir, star_rad.0)
        {
            let k = (rad.0 / star_rad.0.max(1e-12)).clamp(0.0, 1.0);
            if b < 1.0 + k {
                is_transiting = true;
                let flux = compute_quadratic_limb_darkening_flux(b, k, 0.42, 0.22);
                let dip = 1.0 - flux;
                total_flux = (total_flux - dip).max(0.0);
                if dip > deepest_dip {
                    deepest_dip = dip;
                    transiting_name = Some(body.name.clone());
                    transiting_ent = Some(ent);
                }
            }
        }

        if body.body_type.is_planet() && m_solar > 0.0 {
            let (t_snr, r_snr, a_snr) = evaluate_planet_detection_snrs(
                state.platform,
                state.observer_distance_pc,
                star_mass,
                star_rad.0,
                m_solar,
                rad.0,
                rel_pos.length().max(1e-6),
                is_transiting,
            );
            record_candidate_if_detected(
                &mut state.discovered_candidates,
                &body.name,
                t_snr,
                r_snr,
                a_snr,
                rad.0,
                m_solar,
                rel_pos.length().max(1e-6),
                star_mass,
                elapsed_yr,
            );
        }
    }

    state.current_flux = total_flux;
    state.current_dip_ppm = (1.0 - total_flux).max(0.0) * 1.0e6;
    state.active_transiting_body = transiting_name;

    let rv_true_ms = compute_instantaneous_rv_ms(star_mass, rv_inputs, observer_dir);
    let (ax_uas, ay_uas, _) = compute_astrometric_wobble_uas(
        star_mass,
        astrom_inputs,
        observer_dir,
        state.observer_distance_pc,
    );
    let is_paused = time_warp
        .as_deref()
        .is_some_and(|tw| tw.is_paused && !tw.step_once);
    sample_multi_instrument_telemetry(
        &mut state,
        total_flux,
        rv_true_ms,
        ax_uas,
        ay_uas,
        elapsed_yr,
        time.delta_secs(),
        is_paused,
    );

    update_inspected_transmission_spectrum(
        &mut state,
        star_rad.0,
        elapsed_yr,
        transiting_ent,
        player_state.as_deref(),
        &mut science,
        &bodies_query,
    );

    step_observatory_science_agenda(
        &mut state,
        if is_paused { 0.0 } else { time.delta_secs() },
        elapsed_yr,
        &bodies_query,
        science.as_deref_mut(),
        toast.as_deref_mut(),
        causal.as_deref_mut(),
        timeline.as_deref(),
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Coordinates observatory agenda progression with science data, toast alerts, and causal timeline"
)]
fn step_observatory_science_agenda(
    state: &mut ObservatoryState,
    dt_secs: f32,
    elapsed_yr: f64,
    bodies_query: &Query<ObservatoryBodyQueryItem, Without<CentralStar>>,
    science: Option<&mut ScienceData>,
    toast: Option<&mut NotificationToast>,
    causal: Option<&mut crate::simulation::timeline::CausalEventGraph>,
    timeline: Option<&crate::simulation::timeline::TimelineBranchTree>,
) {
    let seed = state.noise_seed;
    let platform = state.platform;
    let cands = state.discovered_candidates.clone();
    sync_agenda_from_candidates(&mut state.agenda, &cands, seed);

    let res = advance_science_agenda(&mut state.agenda, platform, dt_secs, |target| {
        bodies_query
            .iter()
            .find(|(_, body, ..)| body.name == target)
            .map_or_else(
                TargetPhysicalTruth::default,
                |(_, body, _, _, _, _, _, opt_vol, opt_bio, _)| TargetPhysicalTruth {
                    is_gas_or_ice_giant: matches!(
                        body.body_type,
                        BodyType::GasGiant | BodyType::IceGiant
                    ),
                    has_liquid_ocean: opt_vol.is_some_and(|v| v.ocean_coverage_frac >= 0.05),
                    has_living_biosphere: opt_bio.is_some_and(|b| {
                        b.biomass_coverage_frac >= 0.02 || b.oxygen_fraction >= 0.01
                    }),
                    has_strong_volcanism: opt_vol.is_some_and(|v| {
                        v.atmospheric_pressure_bar >= 0.5 && v.ocean_coverage_frac < 0.05
                    }),
                },
            )
    });

    if let Some(outcome) = res {
        let title = if outcome.was_overturned {
            format!("Observatory Overturn: {}", outcome.target_name)
        } else {
            format!("Observatory Follow-Up: {}", outcome.target_name)
        };
        if let Some(t) = toast {
            t.message = format!(
                "🔭 {} (+{:.0} Science)",
                outcome.summary, outcome.science_reward
            );
            t.timer = 4.5;
        }
        if let Some(cg) = causal {
            let branch = timeline.map_or("Main", |tl| tl.active_branch.as_str());
            cg.record_event(
                elapsed_yr,
                branch,
                crate::simulation::timeline::CausalEventCategory::Civilization,
                title.clone(),
                outcome.summary.clone(),
                outcome.target_name.clone(),
                None,
            );
        }
        if let Some(sci) = science {
            sci.record_discovery(title, outcome.summary, outcome.science_reward, elapsed_yr);
        }
    }
}

/// Handles [`ExportObservatoryDataEvent`] by writing publication CSV, JSON, and SVG plots to disk.
pub fn handle_export_observatory_events_system(
    mut events: MessageReader<ExportObservatoryDataEvent>,
    mut state: ResMut<ObservatoryState>,
    scenario_state: Option<Res<ActiveScenarioState>>,
    mut toast: Option<ResMut<NotificationToast>>,
) {
    for ev in events.read() {
        let slug = scenario_state.as_deref().map_or_else(
            || "custom_system".to_string(),
            |s| s.current_preset.save_slot_slug().to_string(),
        );
        let dir = ev.output_dir.as_ref().map_or_else(
            || PathBuf::from(format!("exports/observatory_{slug}")),
            PathBuf::from,
        );
        let meta = DeterministicRunMetadata {
            seed: state.noise_seed,
            scenario_id: slug,
            ..Default::default()
        };
        match export_observatory_bundle(&state, &dir, &meta) {
            Ok(res) => {
                state.last_export_path = Some(res.dir_path.clone());
                if let Some(ref mut t) = toast {
                    t.message = format!(
                        "💾 Exported {} Observatory files (CSV/JSON/SVG) → {}",
                        res.files_written.len(),
                        res.dir_path
                    );
                    t.timer = 4.5;
                }
            }
            Err(e) => {
                warn!("Observatory export failed: {e}");
                if let Some(ref mut t) = toast {
                    t.message = format!("❌ Observatory Export Failed: {e}");
                    t.timer = 4.5;
                }
            }
        }
    }
}
