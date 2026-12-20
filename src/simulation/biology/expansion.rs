//! Player-directed and autonomous interplanetary terraforming directives,
//! Colony Ark archetypes, and civilization expansion policies.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::game::ui::NotificationToast;
use crate::simulation::components::*;
use crate::simulation::probes::{
    FlightComputer, LaunchProbeRequest, ProbeStatus, ProbeType, SpaceProbe,
};
use crate::simulation::resources::{SimTime, TimeWarp};

use super::types::{CivilizationState, ColonyFoundedEvent, technosignature_from_kardashev};

/// Global policy governing how much autonomy K1+ civilizations have when expanding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ExpansionControlMode {
    /// Civilizations autonomously survey, terraform, and colonize suitable worlds.
    Autonomous,
    /// Civilizations prioritize player directives first, then expand autonomously when idle.
    #[default]
    Assisted,
    /// Civilizations only terraform or colonize worlds explicitly designated by the player.
    ManualOnly,
}

impl ExpansionControlMode {
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Assisted => Self::ManualOnly,
            Self::ManualOnly => Self::Autonomous,
            Self::Autonomous => Self::Assisted,
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Autonomous => "Autonomous",
            Self::Assisted => "Assisted",
            Self::ManualOnly => "Manual Only",
        }
    }
}

/// Strategy used when settling non-Earth-like worlds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ColonizationStrategy {
    /// Terraform atmosphere, temperature, and oceans first, then launch an open-air Colony Ark.
    #[default]
    TerraformFirst,
    /// Launch a Colony Ark immediately to establish pressurized domed habitats.
    DomedOutpost,
    /// Open-air on habitable worlds, Terraform-First on Mars/Venus-class worlds, Domed on airless moons.
    AdaptiveAuto,
}

impl ColonizationStrategy {
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::TerraformFirst => Self::DomedOutpost,
            Self::DomedOutpost => Self::AdaptiveAuto,
            Self::AdaptiveAuto => Self::TerraformFirst,
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::TerraformFirst => "Terraform First",
            Self::DomedOutpost => "Domed Outpost",
            Self::AdaptiveAuto => "Adaptive Auto",
        }
    }
}

/// Specialization of a newly founded off-world colony.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ColonyArchetype {
    /// Biosphere & ocean paradise with elevated habitability and high civic stability.
    #[default]
    GardenSanctuary,
    /// Deep-space observatory & astrobiology outpost with elevated tech readiness.
    ResearchStation,
    /// Heavy industry & orbital shipyard world accelerating infrastructure & defense.
    MiningForge,
    /// High-density arcology & automatic orbital habitat ring metropolis.
    OrbitalMetropolis,
}

impl ColonyArchetype {
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::GardenSanctuary => Self::ResearchStation,
            Self::ResearchStation => Self::MiningForge,
            Self::MiningForge => Self::OrbitalMetropolis,
            Self::OrbitalMetropolis => Self::GardenSanctuary,
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::GardenSanctuary => "Garden Sanctuary",
            Self::ResearchStation => "Research Station",
            Self::MiningForge => "Mining Forge",
            Self::OrbitalMetropolis => "Orbital Metropolis",
        }
    }
}

/// Per-planet player directive controlling terraforming and colonization priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WorldExpansionDirective {
    #[default]
    None,
    /// Actively terraform this world to habitable conditions, then dispatch a Colony Ark.
    TerraformThenColonize,
    /// Prioritize this world for immediate Colony Ark launch.
    PriorityColony,
    /// Protected wilderness sanctuary: autonomous civilizations will never terraform or colonize it.
    ProtectedReserve,
}

impl WorldExpansionDirective {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "No Directive",
            Self::TerraformThenColonize => "Terraform -> Colonize",
            Self::PriorityColony => "Priority Colony Target",
            Self::ProtectedReserve => "Protected Reserve (Hands-Off)",
        }
    }
}

/// Global civilization expansion configuration controllable from the Target Inspector.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CivilizationExpansionPolicy {
    pub mode: ExpansionControlMode,
    pub strategy: ColonizationStrategy,
    pub archetype: ColonyArchetype,
}

/// Attached to planets/moons that the player has designated for terraforming, colonization, or protection.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct PlanetaryExpansionDirective {
    pub directive: WorldExpansionDirective,
    pub archetype: ColonyArchetype,
    pub strategy: ColonizationStrategy,
    /// Normalized terraforming completion (`0.0..=1.0`) when `directive == TerraformThenColonize`.
    pub terraforming_progress: f32,
    /// True once a Colony Ark has been dispatched for this directive.
    pub ark_dispatched: bool,
    /// True once a Terraformer Vanguard ship has been dispatched for this directive.
    pub terraformer_dispatched: bool,
}

/// Returns `true` if a world has enough gravity (`>= 0.05 M_earth`) and stellar insolation
/// (`115 K <= T_eq <= 450 K`) for atmospheric processors & orbital mirrors/sunshades to sustain
/// an open-air temperate biosphere. Outer frozen moons/embryos (`T_eq < 115 K`) and tiny airless
/// bodies cannot be open-air terraformed and instead establish pressurized Domed Colonies.
#[must_use]
pub fn is_world_terraformable(mass_solar: f64, equilibrium_temp_k: f32) -> bool {
    let min_mass = 0.05 * crate::utils::constants::EARTH_MASS_SOLAR;
    mass_solar >= min_mass && (115.0..=450.0).contains(&equilibrium_temp_k)
}

/// Establishes a new off-world colony when a `ColonyArk` arrives at its destination world.
#[allow(
    clippy::too_many_arguments,
    reason = "Colony founding configures CivilizationState, BiosphereState, archetype perks, and HUD notifications"
)]
pub fn establish_colony_from_ark(
    commands: &mut Commands,
    target_entity: Entity,
    target_name: &str,
    elapsed_years: f64,
    surface_temp_k: f64,
    has_liquid_water: bool,
    opt_existing_bio: Option<&BiosphereState>,
    opt_directive: Option<&PlanetaryExpansionDirective>,
    policy: Option<&CivilizationExpansionPolicy>,
    toast: &mut Option<ResMut<NotificationToast>>,
) -> bool {
    let archetype = opt_directive
        .map(|d| d.archetype)
        .or_else(|| policy.map(|p| p.archetype))
        .unwrap_or_default();
    let strategy = opt_directive
        .map(|d| d.strategy)
        .or_else(|| policy.map(|p| p.strategy))
        .unwrap_or_default();

    let temp_open_habitable = (245.0..=345.0).contains(&surface_temp_k);
    let is_open_habitable = temp_open_habitable
        && (opt_existing_bio
            .is_some_and(|b| b.biomass_coverage_frac > 0.05 || b.habitability_score > 0.45)
            || has_liquid_water
            || opt_directive.is_some_and(|d| {
                d.directive == WorldExpansionDirective::TerraformThenColonize
                    && d.terraforming_progress >= 0.95
            }));
    let is_domed = match strategy {
        ColonizationStrategy::DomedOutpost => true,
        ColonizationStrategy::TerraformFirst | ColonizationStrategy::AdaptiveAuto => {
            !is_open_habitable
        }
    };

    let mut civ = CivilizationState::from_technosignature(0.65);
    civ.is_colony = true;
    civ.is_domed_colony = is_domed;
    civ.kardashev_level = 0.90;
    civ.population_billions = if is_domed { 0.18 } else { 0.45 };
    civ.stability = 0.84;

    match archetype {
        ColonyArchetype::GardenSanctuary => {
            civ.stability = 0.94;
            civ.population_billions *= 1.25;
        }
        ColonyArchetype::ResearchStation => {
            civ.kardashev_level = 0.96;
            civ.defense_readiness = 0.65;
        }
        ColonyArchetype::MiningForge => {
            civ.orbital_infrastructure = 0.65;
            civ.defense_readiness = 0.72;
        }
        ColonyArchetype::OrbitalMetropolis => {
            civ.population_billions *= 1.80;
            civ.orbital_infrastructure = 0.82;
            civ.force_orbital_ring = true;
        }
    }

    let mut bio = opt_existing_bio.copied().unwrap_or_default();
    bio.emergence_year = bio.emergence_year.or(Some(elapsed_years));
    bio.technosignature = technosignature_from_kardashev(civ.kardashev_level);
    if !is_domed {
        bio.habitability_score = bio.habitability_score.max(0.82);
        bio.biomass_coverage_frac =
            bio.biomass_coverage_frac
                .max(if archetype == ColonyArchetype::GardenSanctuary {
                    0.55
                } else {
                    0.30
                });
        bio.oxygen_fraction = bio.oxygen_fraction.max(0.20);
    }

    if let Ok(mut cmd) = commands.get_entity(target_entity) {
        cmd.try_insert((civ, bio));
    }

    let kind_str = if is_domed {
        "Domed Colony"
    } else {
        "Open-Air Colony"
    };
    if let Some(t) = toast {
        t.message = format!(
            "🏙️ Colony Ark landed on {target_name}! Founded {} ({kind_str})",
            archetype.label()
        );
        t.timer = 7.0;
    }
    bevy::log::info!(
        "🏙️ Colony Ark founded {} ({}) on {}",
        archetype.label(),
        kind_str,
        target_name
    );
    true
}

type TerraformingDirectiveWorldItem<'a> = (
    Entity,
    &'a CelestialBody,
    &'a Mass,
    &'a mut PlanetaryExpansionDirective,
    Option<&'a mut Temperature>,
    Option<&'a mut PlanetaryClimate>,
    Option<&'a mut VolatileInventory>,
    Option<&'a mut BiosphereState>,
    Option<&'a CivilizationState>,
);

/// Advances active `TerraformThenColonize` directives over simulation time (3× faster with an
/// orbiting `TerraformerShip` on station) and automatically dispatches a `ColonyArk` upon completion.
#[allow(
    clippy::too_many_arguments,
    reason = "Terraforming progression updates climate, volatiles, biosphere, and dispatches Colony Ark launches"
)]
pub fn progress_world_terraforming_directives_system(
    mut commands: Commands,
    sim_time: Option<Res<SimTime>>,
    time_warp: Option<Res<TimeWarp>>,
    policy: Option<Res<CivilizationExpansionPolicy>>,
    probes_q: Query<(&SpaceProbe, &FlightComputer)>,
    mut worlds_q: Query<TerraformingDirectiveWorldItem<'_>>,
    mut toast: Option<ResMut<NotificationToast>>,
    mut _colony_events: MessageWriter<ColonyFoundedEvent>,
) {
    if time_warp
        .as_deref()
        .is_some_and(|tw| tw.is_paused && !tw.step_once)
    {
        return;
    }
    let dt_yr = sim_time.as_deref().map_or(0.0, |st| st.current_dt_yr);
    if dt_yr <= 0.0 {
        return;
    }
    let elapsed_years = sim_time.as_deref().map_or(0.0, |st| st.elapsed_years);

    for (entity, body, mass, mut dir, mut opt_temp, opt_climate, opt_vol, opt_bio, opt_civ) in
        worlds_q.iter_mut()
    {
        if opt_civ.is_some() {
            dir.ark_dispatched = true;
            continue;
        }
        if dir.directive != WorldExpansionDirective::TerraformThenColonize {
            continue;
        }

        // Check physical terraformability: outer frozen moons/embryos (< 115 K eq) or tiny
        // low-gravity bodies (< 0.05 M_earth) cannot sustain open-air atmospheres and are
        // automatically routed to Pressurized Domed Outposts instead of faking 288 K climate.
        let eq_temp_k = opt_climate.as_deref().map_or_else(
            || opt_temp.as_deref().map_or(288.0, |t| t.0 as f32),
            |c| {
                if c.equilibrium_temperature_k > 1.0 {
                    c.equilibrium_temperature_k
                } else {
                    c.surface_temperature_k
                }
            },
        );
        if !is_world_terraformable(mass.0, eq_temp_k) {
            dir.strategy = ColonizationStrategy::DomedOutpost;
            dir.directive = WorldExpansionDirective::PriorityColony;
            dir.terraforming_progress = 0.0;
            continue;
        }

        let has_orbiting_terraformer = probes_q.iter().any(|(p, fc)| {
            p.probe_type == ProbeType::TerraformerShip
                && p.status == ProbeStatus::InOrbit
                && fc.target_entity == entity
        });

        // Base terraforming completes over ~120 sim-years, or ~40 sim-years with an on-station Terraformer Vanguard
        let rate_per_yr = if has_orbiting_terraformer {
            1.0 / 40.0
        } else {
            1.0 / 120.0
        };
        let step = (dt_yr * rate_per_yr).clamp(0.0, 0.25) as f32;
        dir.terraforming_progress = (dir.terraforming_progress + step).clamp(0.0, 1.0);
        let prog = dir.terraforming_progress;

        // Smoothly engineer planetary climate, actual Temperature, pressure, oceans, and flora
        // toward Earth-like habitability (warming cold Mars-like worlds, cooling hot Venus-like worlds).
        let mut next_surface_temp_k: Option<f32> = None;
        if let Some(mut climate) = opt_climate {
            let target_t = 288.0_f32;
            let blend = (step * 2.5).min(1.0);
            climate.surface_temperature_k += (target_t - climate.surface_temperature_k) * blend;
            let desired_gh = (target_t - climate.equilibrium_temperature_k).clamp(-40.0, 180.0);
            climate.greenhouse_delta_k += (desired_gh - climate.greenhouse_delta_k) * blend;
            climate.albedo += (0.30 - climate.albedo) * blend;
            next_surface_temp_k = Some(climate.surface_temperature_k);
        }
        if let Some(ref mut temp_comp) = opt_temp {
            if let Some(t_k) = next_surface_temp_k {
                temp_comp.0 = f64::from(t_k);
            } else {
                let blend = f64::from((step * 2.5).min(1.0));
                temp_comp.0 += (288.0 - temp_comp.0) * blend;
            }
        }
        if let Some(mut vol) = opt_vol {
            let target_bar = 1.0_f32;
            vol.atmospheric_pressure_bar +=
                (target_bar - vol.atmospheric_pressure_bar) * (step * 2.5).min(1.0);
            if prog > 0.30 {
                let target_ocean = 0.55_f32;
                vol.ocean_coverage_frac +=
                    (target_ocean - vol.ocean_coverage_frac) * (step * 2.0).min(1.0);
                vol.delivered_water_m_earth =
                    vol.delivered_water_m_earth.max(0.00025 * f64::from(prog));
            }
        }
        if prog > 0.55 {
            if let Some(mut bio) = opt_bio {
                bio.habitability_score = bio.habitability_score.max(0.40 + 0.50 * prog);
                bio.biomass_coverage_frac = bio.biomass_coverage_frac.max((prog - 0.55) * 1.1);
                bio.oxygen_fraction = bio.oxygen_fraction.max((prog - 0.55) * 0.45);
                bio.emergence_year = bio.emergence_year.or(Some(elapsed_years));
            } else if let Ok(mut cmd) = commands.get_entity(entity) {
                cmd.try_insert(BiosphereState {
                    habitability_score: 0.40 + 0.50 * prog,
                    biomass_coverage_frac: (prog - 0.55) * 1.1,
                    oxygen_fraction: (prog - 0.55) * 0.45,
                    emergence_year: Some(elapsed_years),
                    ..Default::default()
                });
            }
        }

        // Once terraforming completes, automatically launch a Colony Ark to settle the newly verdant world!
        if prog >= 0.999 && !dir.ark_dispatched {
            let allow_auto_ark = policy
                .as_deref()
                .is_none_or(|p| p.mode != ExpansionControlMode::ManualOnly)
                || dir.directive == WorldExpansionDirective::TerraformThenColonize;
            if allow_auto_ark {
                dir.ark_dispatched = true;
                commands.spawn(LaunchProbeRequest::colony_ark(entity));
                if let Some(ref mut t) = toast {
                    t.message = format!(
                        "🌿 Terraforming complete on {}! Launching Colony Ark ({})!",
                        body.name,
                        dir.archetype.label()
                    );
                    t.timer = 7.0;
                }
            }
        }
    }
}
