//! Orbital Megastructure Upgrades (Milestone 16):
//! - **Space Elevators**: Carbon-nanotube equatorial tether to geostationary counterweight hub,
//!   boosting colony growth and reducing probe/ark launch cooldowns.
//! - **Ringworld Segments**: Constructible sunlit habitat arcs at the habitable-zone radius
//!   around K2+ Dyson-equipped stars with shadow squares and habitable interior strips.
//! - **Dyson Power Beaming**: Collimated microwave/laser energy beam from a Dyson-equipped star
//!   to any targeted frozen outer planet or icy moon, actively warming its climate into
//!   `ClimateRegime::TemperateHabitable` and thawing surface/subsurface oceans.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::rendering::effects::megastructures::DysonSwarm;
use crate::simulation::biology::CivilizationState;
use crate::simulation::components::celestial::{CentralStar, Luminosity, Radius, Temperature};
use crate::simulation::components::planetary::{
    ClimateRegime, PlanetaryClimate, VolatileInventory,
};
use crate::simulation::resources::{SimTime, TimeWarp};

/// Marker component placed on a world when the player explicitly decommissions its Space Elevator,
/// preventing K0.95+ civilizations from immediately auto-rebuilding it on the next tick.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SpaceElevatorDecommissioned;

/// Carbon-nanotube equatorial tether rising from a civilized world's surface to GEO counterweight.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpaceElevator {
    /// Construction progress in `[0.0, 1.0]`.
    pub completion_fraction: f32,
    /// Equatorial anchor longitude in radians (`0..TAU`).
    pub anchor_longitude_rad: f32,
    /// Geostationary counterweight altitude in planetary radii (default `6.6 R_p`).
    pub geostationary_ratio: f32,
}

impl Default for SpaceElevator {
    fn default() -> Self {
        Self {
            completion_fraction: 0.05,
            anchor_longitude_rad: 0.4,
            geostationary_ratio: 6.6,
        }
    }
}

/// Constructible sunlit Ringworld habitat arcs around a K2+ Dyson-equipped star.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RingworldSegments {
    /// Number of completed `30°` habitat arc segments (`0..=12`, `12` = full closed Ringworld).
    pub segment_count: u8,
    /// Orbital radius of the Ringworld band in AU (typically the star's habitable zone).
    pub orbital_radius_au: f64,
    /// Fractional progress toward the next segment (`0.0..=1.0`).
    pub completion_fraction: f32,
}

impl Default for RingworldSegments {
    fn default() -> Self {
        Self {
            segment_count: 1,
            orbital_radius_au: 1.0,
            completion_fraction: 0.0,
        }
    }
}

/// Active collimated energy beam from a Dyson-equipped star warming a targeted frozen world.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DysonPowerBeam {
    /// Target entity receiving the collimated beam (not serialized directly; resolved by name on load).
    #[serde(skip)]
    pub target_entity: Option<Entity>,
    /// Target world's name for HUD display and save/load resolution.
    pub target_name: String,
    /// Fraction of stellar luminosity collimated onto the target (`0.0..=0.15`).
    pub beam_power_fraction: f32,
    /// Whether the beam is actively firing.
    pub is_active: bool,
}

impl Default for DysonPowerBeam {
    fn default() -> Self {
        Self {
            target_entity: None,
            target_name: String::new(),
            beam_power_fraction: 0.02,
            is_active: false,
        }
    }
}

/// Returns the probe/ark launch cooldown multiplier (`0.40..=1.00`) granted by a Space Elevator.
/// A completed Space Elevator cuts launch cooldowns by 60%.
#[must_use]
pub fn space_elevator_launch_cooldown_multiplier(completion_fraction: f32) -> f64 {
    let c = f64::from(completion_fraction.clamp(0.0, 1.0));
    1.0 - 0.60 * c
}

/// Returns the colony population/infrastructure growth multiplier (`1.00..=1.75`) granted by a Space Elevator.
#[must_use]
pub fn space_elevator_colony_growth_multiplier(completion_fraction: f32) -> f64 {
    let c = f64::from(completion_fraction.clamp(0.0, 1.0));
    1.0 + 0.75 * c
}

/// Computes the habitable interior surface area of `segment_count` Ringworld arcs
/// (assuming a `1.6e6 km` wide habitable strip) in Earth-surface-area equivalents.
#[must_use]
pub fn compute_ringworld_habitable_area_earths(segment_count: u8, orbital_radius_au: f64) -> f64 {
    if segment_count == 0 || !orbital_radius_au.is_finite() || orbital_radius_au <= 0.0 {
        return 0.0;
    }
    let frac_ring = f64::from(segment_count.min(12)) / 12.0;
    let circumference_km = 2.0 * std::f64::consts::PI * orbital_radius_au * 149_597_870.7;
    let strip_width_km = 1.6e6;
    let area_km2 = circumference_km * strip_width_km * frac_ring;
    let earth_surface_km2 = 5.100_72e8;
    area_km2 / earth_surface_km2
}

/// Applies collimated Dyson Power Beam heating to a target world's climate, temperature, and
/// volatile ice/ocean inventory over timestep `dt_yr`, gently warming frozen worlds toward
/// a habitable temperate equilibrium (`~288 K`) without runaway overheating.
pub fn apply_dyson_beam_climate_warming(
    climate: &mut PlanetaryClimate,
    opt_temp: Option<&mut Temperature>,
    opt_vol: Option<&mut VolatileInventory>,
    beam_power_fraction: f32,
    star_luminosity_solar: f64,
    dt_yr: f64,
) {
    if dt_yr <= 0.0 || beam_power_fraction <= 0.0 || star_luminosity_solar <= 0.0 {
        return;
    }
    // Thermostatically regulated habitable target (~288 K) scaled by beam power
    let power_scale =
        (f64::from(beam_power_fraction) * 40.0 * star_luminosity_solar.sqrt()).clamp(0.15, 4.0);
    let target_temp_k = 288.0_f64;
    let cur_temp = f64::from(climate.surface_temperature_k);
    let deficit = (target_temp_k - cur_temp).max(0.0);
    if deficit > 0.01 {
        let rate = (1.0 - (-0.08 * power_scale * dt_yr).exp()).clamp(0.0, 1.0);
        let delta_k = (deficit * rate) as f32;
        climate.surface_temperature_k += delta_k;
        climate.equilibrium_temperature_k =
            (climate.equilibrium_temperature_k + delta_k * 0.85).min(target_temp_k as f32);
    }

    if let Some(temp) = opt_temp {
        temp.0 = temp.0.max(f64::from(climate.surface_temperature_k));
    }

    // Thaw glacial ice cover and surface oceans once warmed above 255 K
    if climate.surface_temperature_k >= 255.0 {
        let thaw_rate = ((1.0 - (-0.06 * power_scale * dt_yr).exp()) as f32).clamp(0.0, 1.0);
        climate.ice_coverage_frac =
            (climate.ice_coverage_frac * (1.0 - thaw_rate) + 0.08 * thaw_rate).clamp(0.05, 1.0);
        if let Some(vol) = opt_vol {
            if vol.delivered_water_m_earth > 1e-6 || vol.ocean_coverage_frac > 0.0 {
                vol.ocean_coverage_frac =
                    (vol.ocean_coverage_frac + 0.45 * thaw_rate).clamp(0.0, 0.85);
            }
            if vol.atmospheric_pressure_bar < 0.35 {
                vol.atmospheric_pressure_bar =
                    (vol.atmospheric_pressure_bar + 0.25 * thaw_rate).min(1.0);
            }
        }
    }

    if (265.0..=315.0).contains(&climate.surface_temperature_k) {
        climate.climate_regime = ClimateRegime::TemperateHabitable;
    }
}

/// Advances Space Elevator construction, Ringworld Segment assembly, and active Dyson Power Beaming.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Megastructure upgrade system coordinates civilizations, Dyson stars, and beamed climate targets"
)]
pub fn update_orbital_megastructures_system(
    mut commands: Commands,
    sim_time: Res<SimTime>,
    time_warp: Res<TimeWarp>,
    mut civ_worlds: Query<(
        Entity,
        &mut CivilizationState,
        Option<&mut SpaceElevator>,
        Has<SpaceElevatorDecommissioned>,
    )>,
    mut stars: Query<
        (
            Entity,
            &DysonSwarm,
            Option<&Luminosity>,
            Option<&mut RingworldSegments>,
            Option<&mut DysonPowerBeam>,
        ),
        With<CentralStar>,
    >,
    mut beam_targets: Query<
        (
            Entity,
            &crate::simulation::components::CelestialBody,
            Option<&mut PlanetaryClimate>,
            Option<&mut Temperature>,
            Option<&mut VolatileInventory>,
            Option<&Radius>,
        ),
        Without<CentralStar>,
    >,
) {
    if time_warp.is_paused && !time_warp.step_once {
        return;
    }
    let dt_yr = sim_time.current_dt_yr.max(0.0);
    if dt_yr <= 0.0 {
        return;
    }

    // 1. Space Elevator construction, colony growth & launch cooldown bonus on K0.95+ worlds
    for (ent, mut civ, opt_elev, is_decommissioned) in civ_worlds.iter_mut() {
        if let Some(mut elev) = opt_elev {
            elev.completion_fraction =
                (elev.completion_fraction + (0.04 * dt_yr) as f32).clamp(0.0, 1.0);
            let cd_mult = space_elevator_launch_cooldown_multiplier(elev.completion_fraction);
            let bonus_reduction = ((1.0 / cd_mult.max(0.1)) - 1.0) * dt_yr;
            civ.colony_cooldown_years = (civ.colony_cooldown_years - bonus_reduction).max(0.0);
            let growth_mult = space_elevator_colony_growth_multiplier(elev.completion_fraction);
            let infra_boost = ((growth_mult - 1.0) * 0.002 * dt_yr) as f32;
            civ.orbital_infrastructure = (civ.orbital_infrastructure + infra_boost).clamp(0.0, 1.0);
        } else if !is_decommissioned
            && civ.kardashev_level >= 0.95
            && let Ok(mut ecmd) = commands.get_entity(ent)
        {
            ecmd.insert(SpaceElevator::default());
        }
    }

    // 2. Ringworld Segments assembly & Dyson Power Beaming on Dyson-equipped stars
    for (star_ent, swarm, opt_lum, opt_rw, opt_beam) in stars.iter_mut() {
        let lum = opt_lum.map_or(1.0, |l| l.0.max(0.01));
        if swarm.completion_fraction >= 0.25 {
            if let Some(mut rw) = opt_rw {
                if rw.segment_count < 12 {
                    rw.completion_fraction +=
                        (0.015 * dt_yr * f64::from(swarm.completion_fraction)) as f32;
                    if rw.completion_fraction >= 1.0 {
                        rw.completion_fraction -= 1.0;
                        rw.segment_count = (rw.segment_count + 1).min(12);
                    }
                }
            } else if let Ok(mut ecmd) = commands.get_entity(star_ent) {
                ecmd.insert(RingworldSegments {
                    segment_count: 1,
                    orbital_radius_au: lum.sqrt().clamp(0.4, 2.5),
                    completion_fraction: 0.0,
                });
            }
        }

        if let Some(mut beam) = opt_beam
            && beam.is_active
            && swarm.completion_fraction > 0.05
        {
            // Resolve target by name if entity reference was cleared across save/load
            if beam.target_entity.is_none() && !beam.target_name.is_empty() {
                for (ent, body, ..) in beam_targets.iter() {
                    if body.name == beam.target_name {
                        beam.target_entity = Some(ent);
                        break;
                    }
                }
            }
            if let Some(target_ent) = beam.target_entity {
                if let Ok((_, _, opt_climate, mut opt_temp, mut opt_vol, _)) =
                    beam_targets.get_mut(target_ent)
                {
                    if let Some(mut climate) = opt_climate {
                        apply_dyson_beam_climate_warming(
                            &mut climate,
                            opt_temp.as_deref_mut(),
                            opt_vol.as_deref_mut(),
                            beam.beam_power_fraction * swarm.completion_fraction.max(0.25),
                            lum,
                            dt_yr,
                        );
                    }
                } else {
                    // Target world was destroyed, absorbed, or despawned — shut down beam cleanly
                    beam.target_entity = None;
                    beam.target_name.clear();
                    beam.is_active = false;
                }
            }
        }
    }
}
