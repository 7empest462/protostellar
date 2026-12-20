//! Long-Term Biosphere Evolution, Ecosystem Health, Biodiversity & Evolving Biosignatures.
//!
//! Tracks broad life domains (`Abiotic` → `ChemotrophicMicrobes` → `PhotosyntheticOceans`
//! → `ComplexMulticellular`, plus `PostExtinctionRecovery`) with measurable ecosystem
//! variables (`ecosystem_health`, `biodiversity_index`, `net_primary_productivity`,
//! `biogenic_o2_bar`, `biogenic_ch4_ppm`, `red_edge_strength`) coupled to climate,
//! ocean loss, volcanism, impacts, stellar flux, astrobiology, and civilizations.

use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::succession::{
    EcologicalGuilds, apply_guild_extinction_shock, step_ecological_succession,
};
use crate::simulation::VolcanicState;
use crate::simulation::biology::CivilizationState;
use crate::simulation::components::celestial::{
    BodyType, CelestialBody, CentralStar, Luminosity, SimPosition,
};
use crate::simulation::components::planetary::{
    BiosphereState, PlanetaryClimate, VolatileInventory,
};
use crate::simulation::resources::{SimTime, TimeWarp};
use crate::simulation::thermodynamics::CarbonSilicateCycleState;
use crate::simulation::timeline::{CausalEventCategory, CausalEventGraph, TimelineBranchTree};

/// Broad evolutionary regime of a planet's living biosphere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BiosphereEra {
    #[default]
    Abiotic,
    ChemotrophicMicrobes,
    PhotosyntheticOceans,
    ComplexMulticellular,
    PostExtinctionRecovery,
}

impl BiosphereEra {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Abiotic => "Abiotic / Pre-Biotic",
            Self::ChemotrophicMicrobes => "Chemotrophic Microbes (Methanogens)",
            Self::PhotosyntheticOceans => "Photosynthetic Oceans (Oxygenic)",
            Self::ComplexMulticellular => "Complex Multicellular Flora & Fauna",
            Self::PostExtinctionRecovery => "Post-Extinction Recovery",
        }
    }
}

/// Measurable long-term biosphere state attached to habitable or life-bearing worlds.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BiosphereEvolutionState {
    pub dominant_era: BiosphereEra,
    /// Overall ecosystem vitality and resilience (`0.0..=1.0`).
    pub ecosystem_health: f32,
    /// Ecological niche richness & biodiversity (`0.0..=1.0`).
    pub biodiversity_index: f32,
    /// Net primary productivity relative to modern Earth (`0.0..=2.0`, Earth = `1.0`).
    pub net_primary_productivity: f32,
    /// Biogenic atmospheric $\text{O}_2$ partial pressure in bar (`0.0..=0.45`).
    pub biogenic_o2_bar: f32,
    /// Biogenic atmospheric $\text{CH}_4$ concentration in ppm (`0.0..=2000.0`).
    pub biogenic_ch4_ppm: f32,
    /// Land-plant NIR vegetation red-edge reflectance strength (`0.0..=1.0`).
    pub red_edge_strength: f32,
    pub extinction_events_count: u32,
    pub recovery_timer_myr: f32,
    pub great_oxidation_triggered: bool,
    pub evolutionary_age_myr: f64,
    pub last_transition_note: String,
    /// Tracks previous cometary impact count to detect fresh impact shocks.
    #[serde(default)]
    pub last_observed_impacts: u32,
    /// Ability to absorb shocks without collapse (`0.0..=1.0`); grows with biodiversity and
    /// survived extinctions, and softens losses / shortens recoveries.
    #[serde(default = "default_resilience")]
    pub resilience: f32,
    /// Fraction of biodiversity lost in the most recent mass extinction (`0.0..=1.0`).
    #[serde(default)]
    pub last_extinction_severity: f32,
    /// Dominant cause of the most recent mass extinction.
    #[serde(default)]
    pub last_extinction_cause: String,
    /// Interacting trophic guild abundances (microbes, marine producers, land plants, consumers).
    #[serde(default)]
    pub guilds: EcologicalGuilds,
}

fn default_resilience() -> f32 {
    0.3
}

impl Default for BiosphereEvolutionState {
    fn default() -> Self {
        Self {
            dominant_era: BiosphereEra::Abiotic,
            ecosystem_health: 0.0,
            biodiversity_index: 0.0,
            net_primary_productivity: 0.0,
            biogenic_o2_bar: 0.0,
            biogenic_ch4_ppm: 0.0,
            red_edge_strength: 0.0,
            extinction_events_count: 0,
            recovery_timer_myr: 0.0,
            great_oxidation_triggered: false,
            evolutionary_age_myr: 0.0,
            last_transition_note: "Pre-biotic chemistry; awaiting stable habitable niche"
                .to_string(),
            last_observed_impacts: 0,
            resilience: default_resilience(),
            last_extinction_severity: 0.0,
            last_extinction_cause: String::new(),
            guilds: EcologicalGuilds::default(),
        }
    }
}

impl BiosphereEvolutionState {
    /// Initializes a matching evolutionary state from an existing [`BiosphereState`].
    #[must_use]
    pub fn seed_from_biosphere(bio: &BiosphereState) -> Self {
        if bio.biomass_coverage_frac >= 0.45 {
            Self {
                dominant_era: BiosphereEra::ComplexMulticellular,
                ecosystem_health: 0.88,
                biodiversity_index: 0.78,
                resilience: 0.62,
                net_primary_productivity: 1.05,
                biogenic_o2_bar: 0.21,
                biogenic_ch4_ppm: 1.8,
                red_edge_strength: 0.72,
                great_oxidation_triggered: true,
                last_transition_note: "Mature complex biosphere with strong O₂ + red-edge signal"
                    .to_string(),
                guilds: EcologicalGuilds::seed_for_era(BiosphereEra::ComplexMulticellular),
                ..Default::default()
            }
        } else if bio.biomass_coverage_frac >= 0.08 {
            Self {
                dominant_era: BiosphereEra::PhotosyntheticOceans,
                ecosystem_health: 0.65,
                biodiversity_index: 0.36,
                net_primary_productivity: 0.55,
                biogenic_o2_bar: 0.05,
                biogenic_ch4_ppm: 48.0,
                red_edge_strength: 0.08,
                great_oxidation_triggered: true,
                last_transition_note: "Oxygenic marine blooms actively oxidizing the atmosphere"
                    .to_string(),
                guilds: EcologicalGuilds::seed_for_era(BiosphereEra::PhotosyntheticOceans),
                ..Default::default()
            }
        } else if bio.biomass_coverage_frac > 0.005 || bio.hydrothermal_biomass > 0.02 {
            Self {
                dominant_era: BiosphereEra::ChemotrophicMicrobes,
                ecosystem_health: 0.42,
                biodiversity_index: 0.16,
                net_primary_productivity: 0.18,
                biogenic_o2_bar: 0.001,
                biogenic_ch4_ppm: 320.0,
                red_edge_strength: 0.0,
                last_transition_note:
                    "Anaerobic chemotrophic microbes; methane-rich anoxic atmosphere".to_string(),
                guilds: EcologicalGuilds::seed_for_era(BiosphereEra::ChemotrophicMicrobes),
                ..Default::default()
            }
        } else {
            Self::default()
        }
    }

    /// Formats a concise Biosphere Evolution block for the Target Inspector.
    #[must_use]
    pub fn format_telemetry(&self) -> String {
        format!(
            "\n━━━ ⟪ BIOSPHERE EVOLUTION ⟫ ━━━\n\
             ▸ Era: {} | Health: {:.0}% | Biodiversity: {:.0}%\n\
             ▸ NPP: {:.2}× Earth | O₂: {:.3} bar | CH₄: {:.1} ppm | Red-Edge: {:.0}%\n\
             ▸ Guilds: {}\n\
             ▸ Resilience: {:.0}% | Extinctions: {}{} | {}",
            self.dominant_era.label(),
            self.ecosystem_health * 100.0,
            self.biodiversity_index * 100.0,
            self.net_primary_productivity,
            self.biogenic_o2_bar,
            self.biogenic_ch4_ppm,
            self.red_edge_strength * 100.0,
            self.guilds.format_compact(),
            self.resilience * 100.0,
            self.extinction_events_count,
            if self.last_extinction_cause.is_empty() {
                String::new()
            } else {
                format!(
                    " (last: {} -{:.0}%)",
                    self.last_extinction_cause,
                    self.last_extinction_severity * 100.0
                )
            },
            self.last_transition_note,
        )
    }
}

/// Environmental forcing inputs driving a single biosphere evolution step.
#[derive(Debug, Clone, Copy)]
pub struct BiosphereEnvironmentInput {
    pub surface_temp_k: f32,
    pub ocean_coverage_frac: f32,
    pub volcanic_activity: f32,
    pub impact_shock: f32,
    pub stellar_flux_earth: f32,
    pub industrial_pollution_ppm: f32,
    pub habitability_score: f32,
}

/// Records a named-world biosphere milestone and its ecological state in causal history.
pub fn record_biosphere_timeline_event(
    causal: &mut CausalEventGraph,
    epoch_yr: f64,
    branch: &str,
    world_name: &str,
    state: &BiosphereEvolutionState,
    note: &str,
    related_cause: Option<&str>,
) {
    let is_mass_extinction = note.contains("Mass Extinction") || note.contains("UV Extinction");
    let is_sterilization = note.contains("Complete biosphere sterilization");
    let category = if is_sterilization {
        CausalEventCategory::BiosphereSterilization
    } else if is_mass_extinction {
        CausalEventCategory::MassExtinction
    } else {
        CausalEventCategory::BiosphereTransition
    };
    let driver = if state.last_extinction_cause.is_empty() {
        String::new()
    } else {
        format!(" | Driver: {}", state.last_extinction_cause)
    };
    let detail = format!(
        "{note} | Era: {} | Ecosystem health: {:.0}% | Biodiversity: {:.0}% | Resilience: {:.0}% | Extinctions: {} | Recovery: {:.1} Myr{driver}",
        state.dominant_era.label(),
        state.ecosystem_health * 100.0,
        state.biodiversity_index * 100.0,
        state.resilience * 100.0,
        state.extinction_events_count,
        state.recovery_timer_myr,
    );
    causal.record_event(
        epoch_yr,
        branch,
        category,
        format!(
            "{}: {world_name}",
            if is_sterilization {
                "Biosphere Sterilized"
            } else if is_mass_extinction {
                "Mass Extinction"
            } else {
                "Biosphere Transition"
            }
        ),
        detail,
        world_name.to_string(),
        related_cause.map(str::to_string),
    );
}

fn compute_carrying_capacity(env: &BiosphereEnvironmentInput) -> f32 {
    let thermal_fit = (1.0 - ((env.surface_temp_k - 288.0).abs() / 68.0).powf(1.6)).clamp(0.0, 1.0);
    let ocean_fit = (env.ocean_coverage_frac / 0.25).clamp(0.0, 1.0);
    let volcanic_nutrient = if env.volcanic_activity <= 1.2 {
        0.75 + 0.35 * env.volcanic_activity.clamp(0.0, 1.0)
    } else {
        (1.1 - (env.volcanic_activity - 1.2) * 0.85).clamp(0.15, 1.1)
    };
    let stellar_fit = if env.stellar_flux_earth > 1.5 {
        (1.0 - (env.stellar_flux_earth - 1.5) * 0.75).clamp(0.05, 1.0)
    } else if env.stellar_flux_earth < 0.35 {
        (env.stellar_flux_earth / 0.35).clamp(0.05, 1.0)
    } else {
        1.0
    };
    let pollution_penalty = (env.industrial_pollution_ppm / 3200.0).clamp(0.0, 0.65);

    ((thermal_fit * 0.45 + ocean_fit * 0.35 + env.habitability_score * 0.20)
        * volcanic_nutrient
        * stellar_fit
        * (1.0 - pollution_penalty))
        .clamp(0.0, 1.25)
}

/// Sums acute stressors and reports the dominant cause.
fn acute_stress_with_cause(
    state: &BiosphereEvolutionState,
    env: &BiosphereEnvironmentInput,
) -> (f32, &'static str) {
    let impact = env.impact_shock.clamp(0.0, 1.0);
    let thermal = if env.surface_temp_k > 355.0 || env.surface_temp_k < 215.0 {
        0.45
    } else {
        0.0
    };
    let ocean = if env.ocean_coverage_frac < 0.03 && state.dominant_era != BiosphereEra::Abiotic {
        0.55
    } else {
        0.0
    };
    // Flood-basalt style volcanism (Siberian-Traps analog): extreme sustained eruptions.
    let volcanic = if env.volcanic_activity > 1.6 {
        (0.4 + (env.volcanic_activity - 1.6) * 1.2).min(0.8)
    } else {
        0.0
    };
    let cause = [
        (impact, "Impact Winter"),
        (thermal, "Climate Shock"),
        (ocean, "Ocean Loss"),
        (volcanic, "Flood-Basalt Volcanism"),
    ]
    .into_iter()
    .max_by(|a, b| a.0.total_cmp(&b.0))
    .map_or("Unknown", |(_, label)| label);
    (impact + thermal + ocean + volcanic, cause)
}

/// Applies a mass extinction scaled by resilience and ocean refugia; longer recoveries follow
/// deeper losses. Returns the milestone note.
fn apply_mass_extinction(
    state: &mut BiosphereEvolutionState,
    env: &BiosphereEnvironmentInput,
    acute_stress: f32,
    cause: &str,
) -> String {
    let base = (acute_stress * 0.55).clamp(0.30, 0.80);
    let refugia = (env.ocean_coverage_frac / 0.5).clamp(0.0, 1.0);
    let loss_frac =
        (base * (1.20 - 0.5 * state.resilience) * (1.0 - 0.15 * refugia)).clamp(0.20, 0.92);
    state.biodiversity_index = (state.biodiversity_index * (1.0 - loss_frac)).max(0.05);
    state.ecosystem_health = (state.ecosystem_health * (1.0 - loss_frac * 0.75)).max(0.08);
    state.net_primary_productivity *= 1.0 - loss_frac * 0.8;
    state.red_edge_strength *= 1.0 - loss_frac * 0.7;
    state.extinction_events_count = state.extinction_events_count.saturating_add(1);
    state.recovery_timer_myr = (4.0 + loss_frac * 22.0) * (1.25 - 0.5 * state.resilience);
    state.last_extinction_severity = loss_frac;
    state.last_extinction_cause = cause.to_string();
    state.dominant_era = BiosphereEra::PostExtinctionRecovery;
    apply_guild_extinction_shock(&mut state.guilds, loss_frac, cause);
    let class = if loss_frac >= 0.70 {
        "Big-Five class"
    } else if loss_frac >= 0.50 {
        "Major"
    } else {
        "Minor"
    };
    let note = format!(
        "Mass Extinction #{} ({class}, {cause}): -{:.0}% biodiversity; recovery ~{:.0} Myr",
        state.extinction_events_count,
        loss_frac * 100.0,
        state.recovery_timer_myr
    );
    state.last_transition_note.clone_from(&note);
    note
}

fn evaluate_era_transitions(
    state: &mut BiosphereEvolutionState,
    ocean_coverage_frac: f32,
) -> Option<String> {
    if state.dominant_era == BiosphereEra::ChemotrophicMicrobes
        && state.ecosystem_health >= 0.48
        && state.biodiversity_index >= 0.22
        && ocean_coverage_frac >= 0.12
    {
        state.dominant_era = BiosphereEra::PhotosyntheticOceans;
        state.great_oxidation_triggered = true;
        let note =
            "Great Oxidation Event: Oxygenic photosynthesis transforming atmosphere".to_string();
        state.last_transition_note.clone_from(&note);
        return Some(note);
    }
    if matches!(
        state.dominant_era,
        BiosphereEra::PhotosyntheticOceans | BiosphereEra::PostExtinctionRecovery
    ) && state.recovery_timer_myr <= 0.0
        && state.biogenic_o2_bar >= 0.08
        && state.biodiversity_index >= 0.50
        && state.ecosystem_health >= 0.60
    {
        state.dominant_era = BiosphereEra::ComplexMulticellular;
        let note =
            "Cambrian-like Radiation: Complex multicellular life & vegetation red-edge".to_string();
        state.last_transition_note.clone_from(&note);
        return Some(note);
    }
    if state.dominant_era == BiosphereEra::PostExtinctionRecovery
        && state.recovery_timer_myr <= 0.0
        && state.ecosystem_health >= 0.45
    {
        state.dominant_era = if state.great_oxidation_triggered {
            BiosphereEra::PhotosyntheticOceans
        } else {
            BiosphereEra::ChemotrophicMicrobes
        };
        state.last_transition_note =
            "Biosphere rebounded from mass extinction bottleneck".to_string();
    }
    None
}

/// Advances a world's [`BiosphereEvolutionState`] over `dt_myr` (million years) in response to
/// climate, ocean loss, volcanism, impacts, stellar flux, and industrial pollution.
///
/// Returns `Some(transition_title)` whenever a major evolutionary milestone or mass extinction occurs.
pub fn step_biosphere_evolution(
    state: &mut BiosphereEvolutionState,
    env: &BiosphereEnvironmentInput,
    dt_myr: f32,
) -> Option<String> {
    step_biosphere_evolution_with_uv(state, env, 0.0, dt_myr)
}

/// Advances a world's [`BiosphereEvolutionState`] and [`EcologicalGuilds`] over `dt_myr`,
/// including optional stratospheric ozone-depletion UV stress (`0.0..=0.95`).
pub fn step_biosphere_evolution_with_uv(
    state: &mut BiosphereEvolutionState,
    env: &BiosphereEnvironmentInput,
    ozone_depletion_frac: f32,
    dt_myr: f32,
) -> Option<String> {
    if !dt_myr.is_finite() || dt_myr <= 0.0 {
        return None;
    }
    let dt = dt_myr.min(25.0);
    state.evolutionary_age_myr += f64::from(dt);

    let carrying_capacity = compute_carrying_capacity(env);
    let (acute_stress, cause) = acute_stress_with_cause(state, env);

    let mut milestone: Option<String> = None;
    if acute_stress >= 0.55 && state.biodiversity_index >= 0.20 && state.recovery_timer_myr <= 0.0 {
        milestone = Some(apply_mass_extinction(state, env, acute_stress, cause));
    }

    let relax = (dt * 0.22).clamp(0.002, 0.35);
    let resilience_target = (0.15
        + 0.60 * state.biodiversity_index
        + 0.04 * state.extinction_events_count.min(5) as f32)
        .clamp(0.10, 0.95);
    state.resilience += (resilience_target - state.resilience) * (relax * 0.5);
    state.ecosystem_health += (carrying_capacity.clamp(0.0, 1.0) - state.ecosystem_health) * relax;
    if state.recovery_timer_myr > 0.0 {
        state.recovery_timer_myr = (state.recovery_timer_myr - dt).max(0.0);
    }

    if state.dominant_era == BiosphereEra::Abiotic && carrying_capacity >= 0.35 {
        state.ecosystem_health = state.ecosystem_health.max(0.28);
        state.biodiversity_index = state.biodiversity_index.max(0.10);
        state.net_primary_productivity = state.net_primary_productivity.max(0.12);
        state.dominant_era = BiosphereEra::ChemotrophicMicrobes;
        state.guilds.microbes = state.guilds.microbes.max(0.28);
        let note = "Abiogenesis: Chemotrophic microbes colonized hydrothermal & coastal niches"
            .to_string();
        state.last_transition_note.clone_from(&note);
        milestone = Some(note);
    }

    if state.dominant_era != BiosphereEra::Abiotic {
        step_ecological_succession(
            &mut state.guilds,
            env,
            state.biogenic_o2_bar,
            ozone_depletion_frac,
            dt,
        );
        let bio_rate = if state.recovery_timer_myr > 0.0 {
            relax * 0.45
        } else {
            relax * 0.65
        };
        let guild_div = state.guilds.composite_diversity();
        let target_bio =
            (carrying_capacity * state.ecosystem_health * 0.65 + guild_div * 0.35).clamp(0.02, 1.0);
        state.biodiversity_index += (target_bio - state.biodiversity_index) * bio_rate;
        let producer_drive = (state.guilds.marine_producers * 0.55
            + state.guilds.land_plants * 0.70)
            .clamp(0.0, 1.2);
        let target_npp = (carrying_capacity
            * (0.20 + 0.65 * state.biodiversity_index + 0.35 * producer_drive)
            * state.ecosystem_health)
            .clamp(0.02, 2.0);
        state.net_primary_productivity += (target_npp - state.net_primary_productivity) * relax;

        if let Some(trans) = evaluate_era_transitions(state, env.ocean_coverage_frac) {
            milestone = Some(trans);
        }

        if carrying_capacity < 0.04 && state.ecosystem_health < 0.05 {
            state.dominant_era = BiosphereEra::Abiotic;
            state.biodiversity_index = 0.0;
            state.net_primary_productivity = 0.0;
            state.guilds = EcologicalGuilds::default();
            state.biogenic_o2_bar *= 0.2;
            state.biogenic_ch4_ppm *= 0.2;
            state.red_edge_strength = 0.0;
            state.last_transition_note =
                "Complete biosphere sterilization following habitable collapse".to_string();
            milestone = Some(state.last_transition_note.clone());
        } else {
            update_evolving_biosignature_gases(state, relax);
        }
    }

    milestone
}

fn update_evolving_biosignature_gases(state: &mut BiosphereEvolutionState, relax: f32) {
    let (target_o2, target_ch4, target_red_edge) = match state.dominant_era {
        BiosphereEra::Abiotic => (0.0, 0.0, 0.0),
        BiosphereEra::ChemotrophicMicrobes => {
            // Anoxic methanogen world: strong biogenic CH4 driven by microbial guild, negligible O2.
            (
                0.001,
                (140.0 + state.guilds.microbes * 420.0 + state.net_primary_productivity * 450.0)
                    .min(1200.0),
                0.0,
            )
        }
        BiosphereEra::PhotosyntheticOceans => {
            // Oxygenating ocean world: rising O2 driven by marine producers, early shoreline flora.
            (
                (0.02
                    + state.guilds.marine_producers * 0.14
                    + state.net_primary_productivity * 0.08)
                    .min(0.24),
                (12.0 + state.guilds.microbes * 45.0).min(120.0),
                (state.guilds.land_plants * 0.45 + state.biodiversity_index * 0.12)
                    .clamp(0.0, 0.35),
            )
        }
        BiosphereEra::ComplexMulticellular => {
            // Mature Earth-like world: O2 from marine+land producers, red-edge tied to land_plants.
            let o2_prod =
                (state.guilds.marine_producers * 0.14 + state.guilds.land_plants * 0.16).min(0.32);
            (
                (0.08 + o2_prod).min(0.32),
                (2.0 + state.biodiversity_index * 12.0).min(35.0),
                (state.guilds.land_plants * 0.90 + state.biodiversity_index * 0.10).clamp(0.0, 1.0),
            )
        }
        BiosphereEra::PostExtinctionRecovery => {
            // Transient anoxic / methanogenic rebound during recovery.
            (
                (state.biogenic_o2_bar * 0.72).max(0.01),
                (65.0 + state.net_primary_productivity * 180.0).min(400.0),
                (state.red_edge_strength * 0.5).max(0.02),
            )
        }
    };

    state.biogenic_o2_bar += (target_o2 - state.biogenic_o2_bar) * relax;
    state.biogenic_ch4_ppm += (target_ch4 - state.biogenic_ch4_ppm) * relax;
    state.red_edge_strength += (target_red_edge - state.red_edge_strength) * relax;
}

/// ECS system stepping long-term biosphere evolution and coupling feedbacks back into
/// [`BiosphereState`], [`CarbonSilicateCycleState`], [`CivilizationState`], and [`CausalEventGraph`].
#[allow(
    clippy::type_complexity,
    clippy::too_many_arguments,
    reason = "Couples biosphere evolution with climate, volcanism, impacts, carbon cycle, civilizations, and causal timeline"
)]
pub fn update_biosphere_evolution_system(
    mut commands: Commands,
    time_warp: Option<Res<TimeWarp>>,
    sim_time: Option<Res<SimTime>>,
    mut causal: Option<ResMut<CausalEventGraph>>,
    timeline: Option<Res<TimelineBranchTree>>,
    neighborhood: Option<Res<crate::simulation::scenarios::StellarNeighborhoodState>>,
    stars: Query<(&SimPosition, &Luminosity), With<CentralStar>>,
    mut worlds: Query<(
        Entity,
        &CelestialBody,
        &SimPosition,
        &PlanetaryClimate,
        &mut BiosphereState,
        Option<&VolatileInventory>,
        Option<&VolcanicState>,
        Option<&mut CarbonSilicateCycleState>,
        Option<&mut CivilizationState>,
        Option<&mut BiosphereEvolutionState>,
    )>,
) {
    if time_warp
        .as_ref()
        .is_some_and(|tw| tw.is_paused && !tw.step_once)
    {
        return;
    }
    let (dt_yr, epoch_yr) = sim_time
        .as_ref()
        .map_or((0.0, 0.0), |st| (st.current_dt_yr, st.elapsed_years));
    if !dt_yr.is_finite() || dt_yr <= 0.0 {
        return;
    }
    let dt_myr = (dt_yr / 1_000_000.0) as f32;
    let (star_pos, star_lum) = stars
        .iter()
        .next()
        .map_or((DVec3::ZERO, 1.0), |(p, l)| (p.0, l.0.max(1e-4)));

    for (ent, body, pos, climate, mut bio, opt_vol, opt_volc, opt_cycle, opt_civ, opt_evo) in
        &mut worlds
    {
        if matches!(body.body_type, BodyType::GasGiant | BodyType::IceGiant)
            || body.body_type.is_star_or_remnant()
        {
            continue;
        }
        let Some(mut evo) = opt_evo else {
            if bio.habitability_score >= 0.25 || bio.biomass_coverage_frac > 0.005 {
                let mut seeded = BiosphereEvolutionState::seed_from_biosphere(&bio);
                seeded.last_observed_impacts = opt_vol.map_or(0, |v| v.cometary_impact_count);
                if let Ok(mut ec) = commands.get_entity(ent) {
                    ec.try_insert(seeded);
                }
            }
            continue;
        };

        let dist_au = (pos.0 - star_pos).length().max(0.05);
        let stellar_flux_earth = (star_lum / (dist_au * dist_au)) as f32;
        let current_impacts = opt_vol.map_or(0, |v| v.cometary_impact_count);
        let impact_delta = current_impacts.saturating_sub(evo.last_observed_impacts);
        evo.last_observed_impacts = current_impacts;
        let impact_shock = ((impact_delta as f32) * 0.45).min(1.0);

        let env = BiosphereEnvironmentInput {
            surface_temp_k: climate.surface_temperature_k,
            ocean_coverage_frac: opt_vol.map_or(0.0, |v| v.ocean_coverage_frac),
            volcanic_activity: opt_volc.map_or(0.4, |v| {
                ((v.active_plumes as f32) * 0.22 + (v.eruption_flux_kg_s / 1.0e8) as f32)
                    .clamp(0.0, 2.0)
            }),
            impact_shock,
            stellar_flux_earth,
            industrial_pollution_ppm: opt_civ
                .as_deref()
                .map_or(0.0, |c| c.industrial_pollution_ppm),
            habitability_score: bio.habitability_score,
        };

        let ozone_dep = neighborhood
            .as_deref()
            .map_or(0.0, |n| n.ozone_depletion_frac);
        if let Some(note) = step_biosphere_evolution_with_uv(&mut evo, &env, ozone_dep, dt_myr)
            && let Some(ref mut cg) = causal
        {
            let branch = timeline
                .as_deref()
                .map_or("Main", |t| t.active_branch.as_str());
            record_biosphere_timeline_event(cg, epoch_yr, branch, &body.name, &evo, &note, None);
        }

        // Feed evolving biosphere back into BiosphereState, CarbonSilicateCycleState, and CivilizationState.
        if evo.dominant_era != BiosphereEra::Abiotic {
            let cov_relax = (1.0 - (-0.08 * dt_myr.max(0.01) * 100.0).exp()).clamp(0.01, 0.25);
            let target_cov = (evo.net_primary_productivity * 0.55).clamp(0.01, 0.95);
            bio.biomass_coverage_frac += (target_cov - bio.biomass_coverage_frac) * cov_relax;
            // Convert biogenic O2 partial pressure (bar) into atmospheric mole fraction (0..=0.45)
            let total_p_bar = opt_vol.map_or(1.0, |v| v.atmospheric_pressure_bar).max(0.2);
            bio.oxygen_fraction = (evo.biogenic_o2_bar / total_p_bar).clamp(0.0, 0.45);
        }
        if let Some(mut cycle) = opt_cycle {
            // Biological carbon pump: high photosynthetic productivity draws down excess CO2.
            if evo.net_primary_productivity > 0.30 && cycle.co2_bar > 0.0004 {
                let drawdown =
                    (evo.net_primary_productivity * 0.002 * dt_myr).min(cycle.co2_bar * 0.05);
                cycle.co2_bar = (cycle.co2_bar - drawdown).max(0.0002);
            }
        }
        if let Some(mut civ) = opt_civ {
            // Ecosystem health feeds back into civilization stability.
            if evo.ecosystem_health < 0.25 && evo.dominant_era != BiosphereEra::Abiotic {
                civ.stability = (civ.stability - 0.004 * dt_myr.min(5.0)).clamp(0.0, 1.0);
            } else if evo.ecosystem_health > 0.75 {
                civ.stability = (civ.stability + 0.002 * dt_myr.min(5.0)).clamp(0.0, 1.0);
            }
        }
    }
}
