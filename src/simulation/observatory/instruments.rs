//! Constrained exoplanet observation instruments: Radial Velocity (RV), Astrometry,
//! instrument noise floors, SNR detection thresholds, and blind discovery catalog.

use bevy::math::DVec3;
use serde::{Deserialize, Serialize};

use crate::utils::constants::{AU_TO_KM, EARTH_MASS_SOLAR, EARTH_RADIUS_AU, G_ASTRO};

/// Conversion factor from `AU / yr` to `m / s` (`149_597_870.7e3 m / 31_557_600 s`).
pub const AU_PER_YR_TO_M_S: f64 = 4_740.470_463_533_348;

/// Transit photometry SNR threshold (Kepler-standard `7.1σ` false-alarm floor).
pub const TRANSIT_DETECTION_SNR_THRESHOLD: f64 = 7.1;

/// Radial velocity & astrometry SNR threshold (`5.0σ` discovery floor).
pub const RV_ASTROMETRY_SNR_THRESHOLD: f64 = 5.0;

/// Active observing platform determining photon noise, RV precision, and astrometric floor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObserverPlatform {
    /// Ground-based observatory on Earth (scintillation, telluric absorption, ~0.8 m/s RV).
    EarthGround,
    /// Space telescope at L2 (Kepler/JWST-class ~25 ppm photometry, ~0.15 m/s RV, ~15 µas).
    #[default]
    SpaceTelescope,
    /// Dedicated space interferometer / flagship (LIFE/HWO-class ~8 ppm, ~0.05 m/s, ~0.8 µas).
    SpaceInterferometer,
    /// In-system orbiting observatory probe (~4 ppm, ~0.02 m/s, ~0.2 µas).
    InSystemOrbit,
}

impl ObserverPlatform {
    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::EarthGround => Self::SpaceTelescope,
            Self::SpaceTelescope => Self::SpaceInterferometer,
            Self::SpaceInterferometer => Self::InSystemOrbit,
            Self::InSystemOrbit => Self::EarthGround,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::EarthGround => "Earth Ground",
            Self::SpaceTelescope => "Space Telescope",
            Self::SpaceInterferometer => "Interferometer",
            Self::InSystemOrbit => "In-System Orbit",
        }
    }

    /// 1-sigma photometric noise floor in parts per million (ppm).
    #[must_use]
    pub const fn photometry_sigma_ppm(self) -> f64 {
        match self {
            Self::EarthGround => 450.0,
            Self::SpaceTelescope => 25.0,
            Self::SpaceInterferometer => 8.0,
            Self::InSystemOrbit => 4.0,
        }
    }

    /// 1-sigma radial velocity precision in `m/s`.
    #[must_use]
    pub const fn rv_sigma_ms(self) -> f64 {
        match self {
            Self::EarthGround => 0.80,
            Self::SpaceTelescope => 0.15,
            Self::SpaceInterferometer => 0.05,
            Self::InSystemOrbit => 0.02,
        }
    }

    /// 1-sigma astrometric precision in microarcseconds (`µas`).
    #[must_use]
    pub const fn astrometry_sigma_uas(self) -> f64 {
        match self {
            Self::EarthGround => 250.0,
            Self::SpaceTelescope => 15.0,
            Self::SpaceInterferometer => 0.80,
            Self::InSystemOrbit => 0.20,
        }
    }

    /// 1-sigma transmission spectroscopy noise floor in ppm.
    #[must_use]
    pub const fn spectroscopy_sigma_ppm(self) -> f64 {
        match self {
            Self::EarthGround => 180.0,
            Self::SpaceTelescope => 25.0,
            Self::SpaceInterferometer => 8.0,
            Self::InSystemOrbit => 4.0,
        }
    }
}

/// Active display mode tab inside the Observatory UI drawer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObservatoryViewMode {
    #[default]
    TransitAndSpectrum,
    RadialVelocity,
    Astrometry,
    Discoveries,
}

impl ObservatoryViewMode {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::TransitAndSpectrum => "Transit & Spectrum",
            Self::RadialVelocity => "Radial Velocity",
            Self::Astrometry => "Astrometry",
            Self::Discoveries => "Blind Discoveries",
        }
    }
}

/// Single time-stamped multi-instrument observatory measurement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ObservatorySample {
    pub time_yr: f64,
    pub flux_true: f64,
    pub flux_noisy: f64,
    pub rv_true_ms: f64,
    pub rv_noisy_ms: f64,
    pub astrom_x_uas: f64,
    pub astrom_y_uas: f64,
}

/// Exoplanet candidate detected through constrained observational SNR thresholds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiscoveredCandidate {
    pub name: String,
    pub detected_via_transit: bool,
    pub detected_via_rv: bool,
    pub detected_via_astrometry: bool,
    pub best_snr: f64,
    pub est_radius_earth: Option<f64>,
    pub est_m_sin_i_earth: Option<f64>,
    pub est_period_yr: Option<f64>,
    pub discovery_epoch_yr: f64,
}

/// Deterministic seeded standard-normal sample `N(0, 1)` via splitmix64 + Box–Muller.
#[must_use]
pub fn deterministic_gaussian(seed: u64, sample_idx: u64, salt: u64) -> f64 {
    fn splitmix64(mut x: u64) -> u64 {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    let h1 = splitmix64(seed ^ sample_idx.wrapping_mul(0xD1B5_4A32_D192_ED03) ^ salt);
    let h2 = splitmix64(h1 ^ 0x94D0_49BB_1331_11EB);
    let u1 = (((h1 >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))).clamp(1e-12, 1.0 - 1e-12);
    let u2 = ((h2 >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
    let r = (-2.0 * u1.ln()).sqrt();
    let theta = std::f64::consts::TAU * u2;
    (r * theta.cos()).clamp(-5.0, 5.0)
}

/// Computes the analytical Keplerian radial-velocity semi-amplitude `K` in `m/s`.
///
/// For a 1 $M_J$ planet at 1 AU around a 1 $M_\odot$ star viewed edge-on ($\sin i = 1, e = 0$),
/// this returns $\approx 28.43\text{ m/s}$.
#[must_use]
pub fn compute_rv_semi_amplitude_ms(
    star_mass_solar: f64,
    planet_mass_solar: f64,
    semi_major_axis_au: f64,
    eccentricity: f64,
    sin_i: f64,
) -> f64 {
    if star_mass_solar <= 1e-12
        || planet_mass_solar <= 0.0
        || semi_major_axis_au <= 1e-12
        || !eccentricity.is_finite()
    {
        return 0.0;
    }
    let e = eccentricity.clamp(0.0, 0.99);
    let m_tot = star_mass_solar + planet_mass_solar;
    let v_orb_au_yr = (G_ASTRO * m_tot / semi_major_axis_au).sqrt();
    let k_au_yr = (planet_mass_solar / m_tot) * v_orb_au_yr * sin_i.abs().clamp(0.0, 1.0)
        / (1.0 - e * e).sqrt();
    k_au_yr * AU_PER_YR_TO_M_S
}

/// Computes the instantaneous stellar reflex radial velocity (in `m/s`) along `observer_dir`
/// induced by all non-star bodies `(mass_solar, rel_vel_au_yr)`.
#[must_use]
pub fn compute_instantaneous_rv_ms(
    star_mass_solar: f64,
    bodies: impl IntoIterator<Item = (f64, DVec3)>,
    observer_dir: DVec3,
) -> f64 {
    if star_mass_solar <= 1e-12 {
        return 0.0;
    }
    let dir = observer_dir.normalize_or_zero();
    if dir.length_squared() < 0.5 {
        return 0.0;
    }
    let mut reflex_vel_au_yr = DVec3::ZERO;
    for (mass_solar, rel_vel) in bodies {
        if mass_solar > 0.0 && rel_vel.is_finite() {
            reflex_vel_au_yr -= (mass_solar / star_mass_solar) * rel_vel;
        }
    }
    // Positive RV = star receding away from observer (`-observer_dir` projection)
    (-reflex_vel_au_yr.dot(dir)) * AU_PER_YR_TO_M_S
}

/// Computes the instantaneous stellar astrometric reflex wobble `(x_uas, y_uas, radius_uas)`
/// in microarcseconds at observer distance `distance_pc` parsecs.
///
/// For an Earth-mass planet at 1 AU around a 1 $M_\odot$ star at 10 pc, the wobble amplitude is
/// $\alpha = (m_p / M_\star)(a / d) \times 10^6 \approx 0.300\ \mu\text{as}$.
#[must_use]
pub fn compute_astrometric_wobble_uas(
    star_mass_solar: f64,
    bodies: impl IntoIterator<Item = (f64, DVec3)>,
    observer_dir: DVec3,
    distance_pc: f64,
) -> (f64, f64, f64) {
    if star_mass_solar <= 1e-12 || distance_pc <= 1e-6 {
        return (0.0, 0.0, 0.0);
    }
    let dir = observer_dir.normalize_or_zero();
    if dir.length_squared() < 0.5 {
        return (0.0, 0.0, 0.0);
    }
    let up_ref = if dir.y.abs() < 0.9 {
        DVec3::Y
    } else {
        DVec3::X
    };
    let sky_x = dir.cross(up_ref).normalize_or_zero();
    let sky_y = sky_x.cross(dir).normalize_or_zero();

    let mut star_offset_au = DVec3::ZERO;
    for (mass_solar, rel_pos) in bodies {
        if mass_solar > 0.0 && rel_pos.is_finite() {
            star_offset_au -= (mass_solar / star_mass_solar) * rel_pos;
        }
    }
    // 1 AU subtends 1 arcsec = 1e6 microarcseconds at 1 parsec
    let scale_uas_per_au = 1.0e6 / distance_pc;
    let x_uas = star_offset_au.dot(sky_x) * scale_uas_per_au;
    let y_uas = star_offset_au.dot(sky_y) * scale_uas_per_au;
    (x_uas, y_uas, x_uas.hypot(y_uas))
}

/// Evaluates whether a planet exceeds the active platform's SNR thresholds across Transit,
/// Radial Velocity, and Astrometry, returning `(transit_snr, rv_snr, astrom_snr)`.
#[must_use]
pub fn evaluate_planet_detection_snrs(
    platform: ObserverPlatform,
    distance_pc: f64,
    star_mass_solar: f64,
    star_radius_au: f64,
    planet_mass_solar: f64,
    planet_radius_au: f64,
    orbital_radius_au: f64,
    is_currently_transiting: bool,
) -> (f64, f64, f64) {
    let transit_snr = if is_currently_transiting && star_radius_au > 1e-12 {
        let k = (planet_radius_au / star_radius_au).clamp(0.0, 1.0);
        let depth_ppm = k * k * 1.0e6;
        depth_ppm / platform.photometry_sigma_ppm().max(1e-6)
    } else {
        0.0
    };

    let rv_k_ms = compute_rv_semi_amplitude_ms(
        star_mass_solar,
        planet_mass_solar,
        orbital_radius_au,
        0.0,
        1.0,
    );
    let rv_snr = rv_k_ms / platform.rv_sigma_ms().max(1e-6);

    let astrom_amp_uas = if star_mass_solar > 1e-12 && distance_pc > 1e-6 {
        (planet_mass_solar / star_mass_solar) * (orbital_radius_au / distance_pc) * 1.0e6
    } else {
        0.0
    };
    let astrom_snr = astrom_amp_uas / platform.astrometry_sigma_uas().max(1e-6);

    (transit_snr, rv_snr, astrom_snr)
}

/// Updates or inserts a [`DiscoveredCandidate`] when any instrument clears its SNR threshold.
#[allow(
    clippy::too_many_arguments,
    reason = "Candidate discovery integrates transit, RV, and astrometry SNR estimates"
)]
pub fn record_candidate_if_detected(
    candidates: &mut Vec<DiscoveredCandidate>,
    name: &str,
    transit_snr: f64,
    rv_snr: f64,
    astrom_snr: f64,
    planet_radius_au: f64,
    planet_mass_solar: f64,
    orbital_radius_au: f64,
    star_mass_solar: f64,
    epoch_yr: f64,
) {
    let hit_transit = transit_snr >= TRANSIT_DETECTION_SNR_THRESHOLD;
    let hit_rv = rv_snr >= RV_ASTROMETRY_SNR_THRESHOLD;
    let hit_astrom = astrom_snr >= RV_ASTROMETRY_SNR_THRESHOLD;
    if !hit_transit && !hit_rv && !hit_astrom {
        return;
    }

    let best_snr = transit_snr.max(rv_snr).max(astrom_snr);
    let radius_earth = (planet_radius_au / EARTH_RADIUS_AU.max(1e-12)).max(0.0);
    let mass_earth = (planet_mass_solar / EARTH_MASS_SOLAR.max(1e-12)).max(0.0);
    let period_yr = if star_mass_solar > 1e-12 && orbital_radius_au > 1e-9 {
        Some((orbital_radius_au.powi(3) / star_mass_solar).sqrt())
    } else {
        None
    };

    if let Some(existing) = candidates.iter_mut().find(|c| c.name == name) {
        existing.detected_via_transit |= hit_transit;
        existing.detected_via_rv |= hit_rv;
        existing.detected_via_astrometry |= hit_astrom;
        existing.best_snr = existing.best_snr.max(best_snr);
        if hit_transit {
            existing.est_radius_earth = Some(radius_earth);
        }
        if hit_rv || hit_astrom {
            existing.est_m_sin_i_earth = Some(mass_earth);
        }
        if period_yr.is_some() {
            existing.est_period_yr = period_yr;
        }
    } else {
        candidates.push(DiscoveredCandidate {
            name: name.to_string(),
            detected_via_transit: hit_transit,
            detected_via_rv: hit_rv,
            detected_via_astrometry: hit_astrom,
            best_snr,
            est_radius_earth: hit_transit.then_some(radius_earth),
            est_m_sin_i_earth: (hit_rv || hit_astrom).then_some(mass_earth),
            est_period_yr: period_yr,
            discovery_epoch_yr: epoch_yr,
        });
    }
    let _ = AU_TO_KM;
}
