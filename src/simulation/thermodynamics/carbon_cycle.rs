//! Planetary Environment v2: 1D Latitude-Banded Climate EBM, Carbonate-Silicate Thermostat,
//! Ice-Albedo Hysteresis, and Atmospheric Photochemistry (Milestone 24).
//!
//! Models polar/temperate/equatorial temperature bands, volcanic CO₂ outgassing vs.
//! temperature-dependent silicate weathering (Walker-Hays-Kasting negative feedback), and
//! stellar-XUV-driven abiotic O₂/CH₄ photochemistry (M-dwarf water photolysis false positives).

use std::fmt::Write as _;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::simulation::components::celestial::{
    CelestialBody, CentralStar, Luminosity, SimPosition, Temperature,
};
use crate::simulation::components::planetary::{PlanetaryClimate, VolatileInventory};
use crate::simulation::resources::{SimTime, TimeWarp};

/// 1D three-band latitude Energy Balance Model (Equatorial 0–30°, Temperate 30–60°, Polar 60–90°).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LatitudeClimateBands {
    pub equatorial_temp_k: f32,
    pub temperate_temp_k: f32,
    pub polar_temp_k: f32,
    /// Latitude above which permanent sea/continental ice dominates (`0°` = snowball, `90°` = ice-free).
    pub ice_line_latitude_deg: f32,
    /// Effective planetary Bond albedo incorporating ice-albedo hysteresis.
    pub global_albedo: f32,
}

impl Default for LatitudeClimateBands {
    fn default() -> Self {
        Self {
            equatorial_temp_k: 300.0,
            temperate_temp_k: 286.0,
            polar_temp_k: 256.0,
            ice_line_latitude_deg: 68.0,
            global_albedo: 0.30,
        }
    }
}

/// Component tracking 1D latitude climate bands, carbonate-silicate CO₂ thermostat,
/// and abiotic UV/XUV atmospheric photochemistry for a rocky planet or super-Earth.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CarbonSilicateCycleState {
    pub bands: LatitudeClimateBands,
    /// Atmospheric CO₂ partial pressure in bar (`0.0001..=20.0`; modern Earth ≈ `0.0004` bar).
    pub co2_bar: f32,
    /// Volcanic CO₂ outgassing rate (`bar / Myr`).
    pub volcanic_outgassing_bar_per_myr: f32,
    /// Temperature- and precipitation-dependent silicate weathering sink (`bar / Myr`).
    pub silicate_weathering_bar_per_myr: f32,
    /// Abiotic O₂ accumulated from stellar UV/XUV photolysis of H₂O (`bar`).
    pub abiotic_o2_bar: f32,
    /// Abiotic CH₄ from hydrothermal serpentinization (`ppm`).
    pub abiotic_ch4_ppm: f32,
    /// Photochemical lifetime of CH₄ under host-star XUV flux (`yr`).
    pub ch4_lifetime_years: f32,
    /// True when the planet is trapped on the high-albedo Snowball hysteresis branch.
    pub is_snowball_hysteresis_locked: bool,
}

impl Default for CarbonSilicateCycleState {
    fn default() -> Self {
        Self {
            bands: LatitudeClimateBands::default(),
            co2_bar: 0.0004,
            volcanic_outgassing_bar_per_myr: 0.015,
            silicate_weathering_bar_per_myr: 0.015,
            abiotic_o2_bar: 0.0,
            abiotic_ch4_ppm: 0.2,
            ch4_lifetime_years: 12.0,
            is_snowball_hysteresis_locked: false,
        }
    }
}

impl CarbonSilicateCycleState {
    /// Global area-weighted mean surface temperature across the 3 latitude bands.
    #[must_use]
    pub fn global_mean_temp_k(&self) -> f32 {
        // Area weights for 0–30° (0.50), 30–60° (0.366), 60–90° (0.134)
        0.500 * self.bands.equatorial_temp_k
            + 0.366 * self.bands.temperate_temp_k
            + 0.134 * self.bands.polar_temp_k
    }

    /// Formats a concise climate-band & carbon-cycle block for the Target Inspector.
    #[must_use]
    pub fn format_telemetry(&self) -> String {
        let mut out = String::from("\n━━━ ⟪ CARBON-SILICATE & 1D CLIMATE BANDS ⟫ ━━━");
        let hyst = if self.is_snowball_hysteresis_locked {
            "SNOWBALL HYSTERESIS"
        } else {
            "TEMPERATE BRANCH"
        };
        let _ = write!(
            out,
            "\n▸ Bands: Eq {:.0}K | Temp {:.0}K | Polar {:.0}K | Ice Line: {:.0}° ({hyst})\n\
             ▸ CO₂ Thermostat: {:.4} bar (Volc +{:.3} / Weath -{:.3} bar/Myr) | Albedo: {:.2}\n\
             ▸ Photochemistry: Abiotic O₂ {:.3} bar | Abiotic CH₄ {:.1} ppm (τ_CH4: {:.1} yr)",
            self.bands.equatorial_temp_k,
            self.bands.temperate_temp_k,
            self.bands.polar_temp_k,
            self.bands.ice_line_latitude_deg,
            self.co2_bar,
            self.volcanic_outgassing_bar_per_myr,
            self.silicate_weathering_bar_per_myr,
            self.bands.global_albedo,
            self.abiotic_o2_bar,
            self.abiotic_ch4_ppm,
            self.ch4_lifetime_years,
        );
        out
    }
}

/// Computes CO₂ greenhouse warming ($\Delta T$ in K) from `co2_bar` relative to a CO₂-free dry atmosphere.
#[must_use]
pub fn co2_greenhouse_warming_k(co2_bar: f32) -> f32 {
    let p = co2_bar.clamp(1e-5, 20.0);
    // Logarithmic forcing calibrated so 0.0004 bar ≈ +14 K (above baseline) and 1.0 bar ≈ +55 K
    (14.0 + 5.35 * (p / 0.0004).ln()).clamp(0.0, 95.0)
}

/// Steps the 1D latitude-banded EBM, ice-albedo hysteresis, carbonate-silicate thermostat,
/// and stellar-XUV atmospheric photochemistry by `dt_myr` million years.
pub fn step_latitude_ebm_and_carbon_cycle(
    state: &mut CarbonSilicateCycleState,
    insolation_earth: f32,
    stellar_temp_k: f32,
    has_ocean: bool,
    volcanic_activity: f32,
    dt_myr: f32,
) {
    let dt = dt_myr.clamp(0.0, 5.0);
    let s_eff = insolation_earth.clamp(0.05, 8.0);
    let gh_k = co2_greenhouse_warming_k(state.co2_bar);

    // 1. Ice-albedo hysteresis: snowball branch retains high albedo until equatorial band exceeds 276 K
    let eq_albedo = if state.is_snowball_hysteresis_locked {
        0.62
    } else if state.bands.equatorial_temp_k < 263.0 {
        0.58
    } else {
        0.24
    };
    let temp_albedo = if state.bands.temperate_temp_k < 266.0 {
        0.58
    } else {
        0.30
    };
    let polar_albedo = if state.bands.polar_temp_k < 268.0 {
        0.64
    } else {
        0.34
    };

    // Band equilibrium temperatures with meridional heat diffusion toward global mean
    let eq_raw = 278.5 * (s_eff * 1.18 * (1.0 - eq_albedo) / 0.70).powf(0.25) + gh_k * 0.95;
    let mid_raw = 278.5 * (s_eff * 0.94 * (1.0 - temp_albedo) / 0.70).powf(0.25) + gh_k * 1.00;
    let pol_raw = 278.5 * (s_eff * 0.56 * (1.0 - polar_albedo) / 0.70).powf(0.25) + gh_k * 1.05;
    let raw_mean = 0.500 * eq_raw + 0.366 * mid_raw + 0.134 * pol_raw;

    let diff_coeff = if has_ocean { 0.34 } else { 0.18 };
    let eq_target = eq_raw + (raw_mean - eq_raw) * diff_coeff;
    let mid_target = mid_raw + (raw_mean - mid_raw) * diff_coeff;
    let pol_target = pol_raw + (raw_mean - pol_raw) * diff_coeff;

    let relax = (dt * 2.5).clamp(0.0, 1.0);
    state.bands.equatorial_temp_k += (eq_target - state.bands.equatorial_temp_k) * relax;
    state.bands.temperate_temp_k += (mid_target - state.bands.temperate_temp_k) * relax;
    state.bands.polar_temp_k += (pol_target - state.bands.polar_temp_k) * relax;

    // Hysteresis lock/unlock transitions
    if !state.is_snowball_hysteresis_locked && state.bands.equatorial_temp_k < 260.0 {
        state.is_snowball_hysteresis_locked = true;
    } else if state.is_snowball_hysteresis_locked && state.bands.equatorial_temp_k > 276.0 {
        state.is_snowball_hysteresis_locked = false;
    }

    state.bands.global_albedo = 0.500 * eq_albedo + 0.366 * temp_albedo + 0.134 * polar_albedo;
    state.bands.ice_line_latitude_deg = if state.is_snowball_hysteresis_locked {
        0.0
    } else if state.bands.polar_temp_k >= 273.0 {
        90.0
    } else if state.bands.temperate_temp_k < 268.0 {
        ((state.bands.equatorial_temp_k - 260.0) * 1.5).clamp(5.0, 35.0)
    } else {
        (45.0 + (state.bands.polar_temp_k - 245.0) * 1.5).clamp(35.0, 88.0)
    };

    // 2. Walker-Hays-Kasting Carbonate-Silicate Thermostat:
    //    Warming accelerates silicate weathering (drawing down CO2); cooling slows it so volcanic CO2 builds up.
    let mean_t = state.global_mean_temp_k();
    let outgassing = (0.015 * volcanic_activity.clamp(0.2, 4.0)).max(0.002);
    let weathering = if has_ocean && !state.is_snowball_hysteresis_locked && mean_t > 260.0 {
        let temp_factor = ((mean_t - 288.0) / 13.7).exp().clamp(0.05, 25.0);
        let co2_factor = (state.co2_bar / 0.0004).powf(0.30).clamp(0.2, 10.0);
        0.015 * temp_factor * co2_factor
    } else {
        // Frozen or dry planet: minimal silicate weathering allows volcanic CO2 to accumulate
        0.001
    };
    state.volcanic_outgassing_bar_per_myr = outgassing;
    state.silicate_weathering_bar_per_myr = weathering;
    state.co2_bar = (state.co2_bar + (outgassing - weathering) * dt).clamp(0.0001, 20.0);

    // 3. Atmospheric Photochemistry:
    //    Cool M-dwarf host stars (< 3800 K) emit intense prolonged XUV, photolyzing H2O into abiotic O2
    //    false positives, while also modulating CH4 photochemical lifetime.
    let is_mdwarf_xuv = stellar_temp_k > 100.0 && stellar_temp_k < 3800.0;
    let xuv_factor = if is_mdwarf_xuv {
        ((3800.0 - stellar_temp_k) / 1200.0).clamp(0.3, 2.5) * s_eff.clamp(0.3, 3.0)
    } else {
        0.08 * s_eff.clamp(0.2, 2.0)
    };
    let photolysis_o2_rate = if has_ocean && (is_mdwarf_xuv || mean_t > 335.0) {
        0.04 * xuv_factor
    } else {
        -0.01
    };
    state.abiotic_o2_bar = (state.abiotic_o2_bar + photolysis_o2_rate * dt).clamp(0.0, 4.0);

    // CH4 lifetime is longer around quiet cool M-dwarfs (less NUV/OH radical destruction) unless flaring
    state.ch4_lifetime_years = if is_mdwarf_xuv {
        (120.0 / xuv_factor.max(0.5)).clamp(15.0, 250.0)
    } else {
        (12.0 / s_eff.max(0.2)).clamp(2.0, 45.0)
    };
    let serp_ch4_target = if has_ocean {
        (0.5 + 1.8 * volcanic_activity.clamp(0.2, 3.0)) * (state.ch4_lifetime_years / 12.0).min(4.0)
    } else {
        0.1
    };
    state.abiotic_ch4_ppm += (serp_ch4_target - state.abiotic_ch4_ppm) * relax;
}

type CarbonCyclePlanetItem<'a> = (
    Entity,
    &'a CelestialBody,
    &'a SimPosition,
    Option<&'a mut Temperature>,
    &'a mut PlanetaryClimate,
    Option<&'a VolatileInventory>,
    Option<&'a mut CarbonSilicateCycleState>,
);

/// ECS system stepping 1D climate bands, carbon-silicate thermostat, and photochemistry on rocky worlds.
pub fn update_carbon_cycle_and_photochemistry_system(
    mut commands: Commands,
    time_warp: Option<Res<TimeWarp>>,
    sim_time: Option<Res<SimTime>>,
    stars: Query<(&SimPosition, &Luminosity, &Temperature), With<CentralStar>>,
    mut planets: Query<CarbonCyclePlanetItem, Without<CentralStar>>,
) {
    if time_warp
        .as_ref()
        .is_some_and(|tw| tw.is_paused && !tw.step_once)
    {
        return;
    }
    let dt_yr = sim_time.as_ref().map_or(0.0, |st| st.current_dt_yr);
    if !dt_yr.is_finite() || dt_yr <= 0.0 {
        return;
    }
    let dt_myr = (dt_yr / 1_000_000.0) as f32;

    let (star_pos, star_lum, star_temp) = stars
        .iter()
        .next()
        .map_or((bevy::math::DVec3::ZERO, 1.0, 5778.0), |(p, l, t)| {
            (p.0, l.0.max(1e-4), t.0.max(2000.0))
        });

    for (ent, body, pos, mut opt_temp, mut climate, opt_vol, opt_cycle) in &mut planets {
        if !body.body_type.is_planet()
            || matches!(
                body.body_type,
                crate::simulation::components::celestial::BodyType::GasGiant
                    | crate::simulation::components::celestial::BodyType::IceGiant
            )
        {
            continue;
        }
        let dist_au = (pos.0 - star_pos).length().max(0.02);
        let insolation_earth = (star_lum / (dist_au * dist_au)) as f32;
        let has_ocean = opt_vol.is_some_and(|v| v.ocean_coverage_frac > 0.02);
        let volcanism = if climate.surface_temperature_k > 200.0 {
            1.0
        } else {
            0.5
        };

        if let Some(mut cycle) = opt_cycle {
            step_latitude_ebm_and_carbon_cycle(
                &mut cycle,
                insolation_earth,
                star_temp as f32,
                has_ocean,
                volcanism,
                dt_myr,
            );
            // Gently nudge PlanetaryClimate toward the carbon-silicate thermostat equilibrium
            // scaled by physical simulation dt so heated planets do not snap-freeze in real time.
            let target_t = cycle.global_mean_temp_k();
            let relax = ((dt_yr as f32) * 0.02).clamp(0.0, 0.04);
            let nudge = ((target_t - climate.surface_temperature_k) * relax).clamp(-3.0, 3.0);
            climate.surface_temperature_k =
                (climate.surface_temperature_k + nudge).clamp(35.0, 1500.0);
            if let Some(ref mut temp) = opt_temp {
                temp.0 = f64::from(climate.surface_temperature_k);
            }
        } else {
            let mut initial = CarbonSilicateCycleState::default();
            step_latitude_ebm_and_carbon_cycle(
                &mut initial,
                insolation_earth,
                star_temp as f32,
                has_ocean,
                volcanism,
                0.05,
            );
            if let Ok(mut cmd) = commands.get_entity(ent) {
                cmd.try_insert(initial);
            }
        }
    }
}
