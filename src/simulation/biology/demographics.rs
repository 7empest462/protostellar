//! Consequential Civilization Demographics, Resource Economy, Pollution & Megastructure Upkeep (M22).
//!
//! Replaces passive Kardashev climbing with real energy/mineral budgets, specialization trade-offs,
//! anthropogenic greenhouse warming coupled into [`PlanetaryClimate`], and earned megastructure upkeep.

use bevy::prelude::*;

use crate::rendering::effects::megastructures::DysonSwarm;
use crate::simulation::components::celestial::{CentralStar, Temperature};
use crate::simulation::components::planetary::{ClimateRegime, PlanetaryClimate};
use crate::simulation::economy::{DysonPowerBeam, RingworldSegments, SpaceElevator};
use crate::simulation::resources::{SimTime, TimeWarp};

use super::types::{CivilizationPolicy, CivilizationSpecialization, CivilizationState};

/// Computed energy & upkeep balance for a single planetary civilization.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CivilizationEnergyBudget {
    pub production_tw: f64,
    pub demand_tw: f64,
    pub upkeep_tw: f64,
    pub online_ratio: f32,
}

/// Computes anthropogenic greenhouse warming ($\Delta T$ in Kelvin) from industrial pollution (`ppm` CO₂-eq).
///
/// Uses a logarithmic radiative-forcing law ($\Delta T \approx 5.35 \ln(1 + \text{ppm}/280)$),
/// yielding `0 K` at `0 ppm`, `~3.7 K` at `280 ppm`, `~8.1 K` at `1000 ppm`, and `~12.3 K` at `2500 ppm`.
#[must_use]
pub fn compute_pollution_greenhouse_delta_k(pollution_ppm: f32) -> f32 {
    let p = pollution_ppm.clamp(0.0, 2500.0);
    if p <= 0.01 {
        return 0.0;
    }
    (5.35 * (1.0 + p / 280.0).ln()).clamp(0.0, 25.0)
}

/// Computes energy production, demand, megastructure upkeep, and online fraction for a civilization.
#[must_use]
pub fn compute_energy_budget(
    civ: &CivilizationState,
    has_elevator: bool,
    ring_segments: u8,
    dyson_completion: f32,
    has_beam: bool,
) -> CivilizationEnergyBudget {
    let k_excess = f64::from((civ.kardashev_level - 0.60).max(0.0));
    let spec_prod_mult = match civ.specialization {
        CivilizationSpecialization::Industrial => 1.20,
        CivilizationSpecialization::Ecological => 0.92,
        CivilizationSpecialization::Voidfarer => 1.05,
        CivilizationSpecialization::Research => 1.12,
    };
    let spec_upkeep_mult = match civ.specialization {
        CivilizationSpecialization::Voidfarer => 0.70,
        CivilizationSpecialization::Industrial => 1.05,
        CivilizationSpecialization::Ecological | CivilizationSpecialization::Research => 1.0,
    };

    let policy_prod_mult = match civ.policy {
        CivilizationPolicy::Growth => 1.30,
        CivilizationPolicy::Conservation => 0.94,
        CivilizationPolicy::Balanced
        | CivilizationPolicy::Defense
        | CivilizationPolicy::Exploration => 1.0,
    };
    let policy_upkeep_mult = match civ.policy {
        CivilizationPolicy::Defense => 1.20,
        CivilizationPolicy::Exploration => 1.08,
        CivilizationPolicy::Balanced
        | CivilizationPolicy::Growth
        | CivilizationPolicy::Conservation => 1.0,
    };

    let base_prod_tw = (4.0 + civ.population_billions * 2.6)
        * 10.0_f64.powf((k_excess * 2.2).min(4.0))
        * (0.75 + 0.50 * f64::from(civ.orbital_infrastructure))
        * spec_prod_mult
        * policy_prod_mult;
    let dyson_bonus_tw = f64::from(dyson_completion.clamp(0.0, 1.0)) * 2500.0;
    let production_tw = (base_prod_tw + dyson_bonus_tw).clamp(1.0, 1e9);

    let mut upkeep_tw = 0.0;
    if has_elevator {
        upkeep_tw += 18.0;
    }
    if civ.force_orbital_ring || civ.orbital_infrastructure >= 0.70 {
        upkeep_tw += 14.0;
    }
    if ring_segments > 0 {
        upkeep_tw += f64::from(ring_segments) * 45.0;
    }
    if has_beam {
        upkeep_tw += 30.0;
    }
    if civ.force_planetary_shield || civ.shield_overdrive_secs > 0.0 {
        upkeep_tw += 12.0;
    }
    upkeep_tw *= spec_upkeep_mult * policy_upkeep_mult;

    let base_demand_tw =
        (3.0 + civ.population_billions * 2.1) * 10.0_f64.powf((k_excess * 2.05).min(4.0));
    let demand_tw = (base_demand_tw + upkeep_tw).max(1.0);
    let online_ratio = (production_tw / demand_tw).clamp(0.0, 1.0) as f32;

    CivilizationEnergyBudget {
        production_tw,
        demand_tw,
        upkeep_tw,
        online_ratio,
    }
}

type StarMegastructureQuery<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static DysonSwarm>,
        Option<&'static RingworldSegments>,
        Option<&'static DysonPowerBeam>,
    ),
    With<CentralStar>,
>;

type CivDemographicsQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut CivilizationState,
        Option<&'static mut Temperature>,
        Option<&'static mut PlanetaryClimate>,
        Option<&'static mut SpaceElevator>,
    ),
>;

fn compute_policy_mining_and_pollution(
    civ: &CivilizationState,
    budget: &CivilizationEnergyBudget,
) -> (f64, f64, f32) {
    let policy_mining_mult = match civ.policy {
        CivilizationPolicy::Growth => 1.30,
        CivilizationPolicy::Conservation => 0.78,
        CivilizationPolicy::Balanced
        | CivilizationPolicy::Defense
        | CivilizationPolicy::Exploration => 1.0,
    };
    let policy_min_upkeep_mult = match civ.policy {
        CivilizationPolicy::Exploration => 1.15,
        CivilizationPolicy::Defense => 1.10,
        CivilizationPolicy::Balanced
        | CivilizationPolicy::Growth
        | CivilizationPolicy::Conservation => 1.0,
    };
    let mining_rate = match civ.specialization {
        CivilizationSpecialization::Industrial => 3.8,
        CivilizationSpecialization::Voidfarer => 2.6,
        CivilizationSpecialization::Research => 1.8,
        CivilizationSpecialization::Ecological => 1.4,
    } * (0.5 + 0.5 * f64::from(civ.stability))
        * policy_mining_mult;
    let mineral_upkeep = (budget.upkeep_tw * 0.035 * policy_min_upkeep_mult).min(14.0);

    let base_pollution_rate = match civ.specialization {
        CivilizationSpecialization::Industrial => {
            (14.0 + civ.population_billions as f32 * 2.2)
                * (1.15 - civ.orbital_infrastructure * 0.4)
        }
        CivilizationSpecialization::Voidfarer => 3.5,
        CivilizationSpecialization::Research => 2.0,
        CivilizationSpecialization::Ecological => -24.0,
    };
    let pollution_rate_per_yr = match civ.policy {
        CivilizationPolicy::Growth => {
            if base_pollution_rate >= 0.0 {
                base_pollution_rate * 1.45 + 6.0
            } else {
                base_pollution_rate * 0.55 + 6.0
            }
        }
        CivilizationPolicy::Conservation => {
            if base_pollution_rate >= 0.0 {
                base_pollution_rate * 0.45 - 12.0
            } else {
                base_pollution_rate - 14.0
            }
        }
        CivilizationPolicy::Balanced
        | CivilizationPolicy::Defense
        | CivilizationPolicy::Exploration => base_pollution_rate,
    };
    (mining_rate, mineral_upkeep, pollution_rate_per_yr)
}

/// Updates planetary civilization energy budgets, mineral stockpiles, industrial pollution,
/// anthropogenic greenhouse warming, and megastructure upkeep degradation.
pub fn step_civilization_demographics_and_climate_system(
    time_warp: Option<Res<TimeWarp>>,
    sim_time: Option<Res<SimTime>>,
    stars: StarMegastructureQuery<'_, '_>,
    mut civs: CivDemographicsQuery<'_, '_>,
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
    let dt_eff = dt_yr.clamp(0.0, 25.0);

    let (dyson_frac, ring_segments, has_beam) = stars.iter().fold(
        (0.0_f32, 0_u8, false),
        |(d, r, b), (opt_d, opt_r, opt_b)| {
            (
                d.max(opt_d.map_or(0.0, |s| s.completion_fraction)),
                r.max(opt_r.map_or(0, |rw| rw.segment_count)),
                b || opt_b.is_some_and(|bm| bm.is_active),
            )
        },
    );

    for (mut civ, mut opt_temp, mut opt_climate, mut opt_elevator) in &mut civs {
        let has_elevator = opt_elevator.is_some();
        let budget = compute_energy_budget(&civ, has_elevator, ring_segments, dyson_frac, has_beam);
        civ.energy_production_tw = budget.production_tw;
        civ.energy_demand_tw = budget.demand_tw;
        civ.megastructure_upkeep_tw = budget.upkeep_tw;
        civ.megastructure_online_ratio = budget.online_ratio;

        // 1. Mineral extraction & industrial pollution under specialization + policy
        let (mining_rate, mineral_upkeep, pollution_rate_per_yr) =
            compute_policy_mining_and_pollution(&civ, &budget);
        civ.mineral_stockpile =
            (civ.mineral_stockpile + (mining_rate - mineral_upkeep) * dt_eff).clamp(0.0, 10_000.0);
        let scrubber_bonus = if civ.climate_stabilizer_secs > 0.0 {
            -35.0
        } else {
            0.0
        };
        let prev_pollution = civ.industrial_pollution_ppm;
        civ.industrial_pollution_ppm = (civ.industrial_pollution_ppm
            + (pollution_rate_per_yr + scrubber_bonus) * (dt_eff as f32))
            .clamp(0.0, 2500.0);

        // 3. Couple anthropogenic greenhouse delta directly into PlanetaryClimate
        let prev_gh = compute_pollution_greenhouse_delta_k(prev_pollution);
        let next_gh = compute_pollution_greenhouse_delta_k(civ.industrial_pollution_ppm);
        let delta_gh = next_gh - prev_gh;
        if let Some(climate) = opt_climate.as_deref_mut()
            && delta_gh.abs() > 1e-4
        {
            climate.surface_temperature_k =
                (climate.surface_temperature_k + delta_gh).clamp(40.0, 1200.0);
            if let Some(ref mut temp) = opt_temp {
                temp.0 = f64::from(climate.surface_temperature_k);
            }
            if climate.surface_temperature_k > 350.0
                && climate.climate_regime == ClimateRegime::TemperateHabitable
            {
                climate.climate_regime = ClimateRegime::RunawayVenusian;
            }
        }

        // 4. Policy direct effects on stability, defense readiness, and colony cooldown
        match civ.policy {
            CivilizationPolicy::Conservation => {
                civ.stability = (civ.stability + 0.012 * (dt_eff as f32)).clamp(0.05, 1.0);
            }
            CivilizationPolicy::Defense => {
                civ.defense_readiness =
                    (civ.defense_readiness + 0.035 * (dt_eff as f32)).clamp(0.0, 1.0);
            }
            CivilizationPolicy::Exploration => {
                civ.colony_cooldown_years = (civ.colony_cooldown_years - dt_eff * 0.30).max(0.0);
            }
            CivilizationPolicy::Balanced | CivilizationPolicy::Growth => {}
        }

        // 5. Earned space expansion & megastructure upkeep consequences
        if budget.online_ratio < 0.80 {
            let deficit = 0.80 - budget.online_ratio;
            civ.stability = (civ.stability - deficit * 0.04 * (dt_eff as f32)).max(0.05);
            civ.colony_cooldown_years = (civ.colony_cooldown_years + dt_eff * 0.85).min(500.0);
            if let Some(elev) = opt_elevator.as_deref_mut() {
                elev.completion_fraction =
                    (elev.completion_fraction - deficit * 0.025 * (dt_eff as f32)).max(0.05);
            }
        } else if civ.mineral_stockpile < 10.0 {
            // Insufficient structural minerals stalls colony launch preparation
            civ.colony_cooldown_years = (civ.colony_cooldown_years + dt_eff * 0.70).min(500.0);
        }
    }
}
