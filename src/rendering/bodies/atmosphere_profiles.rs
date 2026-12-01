//! Spectral scattering profiles and physical scale height calculations for planetary atmospheres.

use bevy::prelude::*;

use crate::simulation::components::{BodyType, Composition};
use crate::utils::constants::{EARTH_MASS_SOLAR, EARTH_RADIUS_AU};

/// Spectral scattering properties for an atmospheric body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtmosphereSpectralProfile {
    /// Rayleigh scattering cross-sections beta_R (RGB)
    pub rayleigh_beta: Vec3,
    /// Rayleigh scale height H_R (normalized relative to planet radius)
    pub rayleigh_scale_height: f32,
    /// Mie aerosol scattering cross-sections beta_M (RGB)
    pub mie_beta: Vec3,
    /// Mie scale height H_M
    pub mie_scale_height: f32,
    /// Mie forward-scattering asymmetry factor g (0.76 - 0.85)
    pub mie_asymmetry_g: f32,
    /// Outer shell radius scale factor (e.g. 1.045 = 104.5% of planet visual radius)
    pub shell_outer_scale: f32,
}

impl Default for AtmosphereSpectralProfile {
    fn default() -> Self {
        Self {
            rayleigh_beta: Vec3::new(0.28, 0.65, 1.0) * 0.75,
            rayleigh_scale_height: 0.08,
            mie_beta: Vec3::new(0.85, 0.92, 1.0) * 0.30,
            mie_scale_height: 0.03,
            mie_asymmetry_g: 0.82,
            shell_outer_scale: 1.045,
        }
    }
}

/// Computes physical normalized atmospheric scale height $H / R_p \propto T R_p / (\mu M_p)$,
/// anchored at `0.08` for an Earth-like N2/O2 world ($1\,M_\oplus, 1\,R_\oplus, 288\text{ K}, \mu = 28.9$).
pub fn physical_scale_height_ratio(
    body_type: BodyType,
    comp: &Composition,
    temp_k: f64,
    pressure_bar: f32,
    mass_solar: f64,
    radius_au: f64,
) -> f32 {
    let norm = comp.normalized();
    let mu_amu = if body_type == BodyType::GasGiant || norm.gas_frac > 0.25 {
        2.3
    } else if body_type == BodyType::IceGiant {
        2.8
    } else if temp_k >= 380.0 || pressure_bar > 10.0 || pressure_bar < 0.05 {
        44.0 // CO2-dominated Venus/Mars atmosphere
    } else {
        28.9 // N2/O2 terrestrial atmosphere
    };
    let m_earth = (mass_solar / EARTH_MASS_SOLAR).max(0.01);
    let r_earth = if radius_au > 1e-8 {
        radius_au / EARTH_RADIUS_AU
    } else {
        m_earth.cbrt()
    }
    .max(0.1);
    // H / R_p = k_B T R_p / (mu m_u G M_p)
    let rel_h = (temp_k.max(20.0) / 288.0) * (28.9 / mu_amu) * (r_earth / m_earth);
    (0.08 * rel_h.powf(0.45) as f32).clamp(0.02, 0.24)
}

/// Derives the atmospheric spectral profile and scattering parameters based on planet archetype,
/// atmospheric composition, surface pressure, and temperature.
pub fn compute_atmosphere_spectral_profile(
    body_type: BodyType,
    comp: &Composition,
    temp_k: f64,
    pressure_bar: f32,
    cloud_coverage: f32,
) -> AtmosphereSpectralProfile {
    compute_atmosphere_spectral_profile_with_gravity(
        body_type,
        comp,
        temp_k,
        pressure_bar,
        cloud_coverage,
        EARTH_MASS_SOLAR,
        EARTH_RADIUS_AU,
    )
}

/// Gravity- and composition-aware atmospheric spectral profile using physical scale height
/// $H / R_p \propto T R_p / (\mu M_p)$.
pub fn compute_atmosphere_spectral_profile_with_gravity(
    body_type: BodyType,
    comp: &Composition,
    temp_k: f64,
    pressure_bar: f32,
    cloud_coverage: f32,
    mass_solar: f64,
    radius_au: f64,
) -> AtmosphereSpectralProfile {
    let norm = comp.normalized();
    let base_scale_height =
        physical_scale_height_ratio(body_type, comp, temp_k, pressure_bar, mass_solar, radius_au);

    match body_type {
        BodyType::GasGiant => {
            let jup_scale = 1.045 + (base_scale_height * 0.35).min(0.04);
            AtmosphereSpectralProfile {
                rayleigh_beta: Vec3::new(0.65, 0.75, 0.92) * 0.65,
                rayleigh_scale_height: base_scale_height,
                mie_beta: Vec3::new(0.95, 0.90, 0.80) * 0.45,
                mie_scale_height: base_scale_height * 0.40,
                mie_asymmetry_g: 0.83,
                shell_outer_scale: jup_scale,
            }
        }
        BodyType::IceGiant => {
            // Methane absorption in red/orange imparts deep aquamarine-azure scattering
            let nep_scale = 1.050 + (base_scale_height * 0.30).min(0.04);
            AtmosphereSpectralProfile {
                rayleigh_beta: Vec3::new(0.15, 0.75, 1.0) * 0.85,
                rayleigh_scale_height: base_scale_height,
                mie_beta: Vec3::new(0.45, 0.85, 1.0) * 0.35,
                mie_scale_height: base_scale_height * 0.35,
                mie_asymmetry_g: 0.84,
                shell_outer_scale: nep_scale,
            }
        }
        BodyType::SuperEarth | BodyType::TerrestrialPlanet | BodyType::Protoplanet => {
            if temp_k >= 380.0 || pressure_bar > 10.0 {
                // Venusian dense runaway greenhouse: sulfuric acid and dense CO2 shroud
                let v_scale = 1.055 + (pressure_bar * 0.0005).min(0.03);
                AtmosphereSpectralProfile {
                    rayleigh_beta: Vec3::new(0.95, 0.88, 0.65) * 1.35,
                    rayleigh_scale_height: base_scale_height * 1.2,
                    mie_beta: Vec3::new(0.98, 0.95, 0.80) * 0.85,
                    mie_scale_height: base_scale_height * 0.50,
                    mie_asymmetry_g: 0.80,
                    shell_outer_scale: v_scale,
                }
            } else if norm.organics_frac > 0.15 || (norm.ice_frac > 0.35 && temp_k < 180.0) {
                // Titan-like photochemical tholin smog: dense amber-orange limb
                let t_scale = 1.065 + (base_scale_height * 0.25).min(0.04);
                AtmosphereSpectralProfile {
                    rayleigh_beta: Vec3::new(1.0, 0.68, 0.22) * 0.95,
                    rayleigh_scale_height: base_scale_height * 1.4,
                    mie_beta: Vec3::new(1.0, 0.75, 0.35) * 0.55,
                    mie_scale_height: base_scale_height * 0.60,
                    mie_asymmetry_g: 0.85,
                    shell_outer_scale: t_scale,
                }
            } else if pressure_bar < 0.05 {
                // Martian thin CO2 + suspended ferric dust: butterscotch sky, blue sunset forward scattering
                AtmosphereSpectralProfile {
                    rayleigh_beta: Vec3::new(0.85, 0.65, 0.45) * 0.35,
                    rayleigh_scale_height: base_scale_height * 0.8,
                    mie_beta: Vec3::new(0.45, 0.65, 0.95) * 0.20,
                    mie_scale_height: base_scale_height * 0.30,
                    mie_asymmetry_g: 0.76,
                    shell_outer_scale: 1.030,
                }
            } else {
                // Earth-like / N2-O2 / Habitable water world
                let clouds = cloud_coverage.clamp(0.0, 1.0);
                let e_scale = 1.040 + (base_scale_height * 0.20).min(0.03);
                AtmosphereSpectralProfile {
                    rayleigh_beta: Vec3::new(0.28, 0.65, 1.0) * (0.70 + clouds * 0.15),
                    rayleigh_scale_height: base_scale_height,
                    mie_beta: Vec3::new(0.85, 0.92, 1.0) * (0.25 + clouds * 0.35),
                    mie_scale_height: base_scale_height * 0.35,
                    mie_asymmetry_g: 0.82,
                    shell_outer_scale: e_scale,
                }
            }
        }
        _ => AtmosphereSpectralProfile::default(),
    }
}
