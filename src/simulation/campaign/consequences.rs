//! Connected Campaign Chronicle, branching chapter outcomes, and carry-over modifiers.
//!
//! Links the 5 campaign missions into a sequential storyline where earlier outcomes shape
//! later starting conditions (stellar luminosity, volatiles, minerals, civilization stability,
//! unlocked tech, and surviving refugee lineages).

use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::types::CampaignMissionId;
use crate::simulation::economy::{TechnologyId, UnlockedTechs};

/// Ordered 8-chapter storyline sequence.
pub const CAMPAIGN_CHAPTER_ORDER: [CampaignMissionId; 8] = [
    CampaignMissionId::TheStellarForge,
    CampaignMissionId::GenesisWorld,
    CampaignMissionId::TheGrandTour,
    CampaignMissionId::Exodus,
    CampaignMissionId::SolarTwilight,
    CampaignMissionId::HabitableCosmos,
    CampaignMissionId::SynestiaForge,
    CampaignMissionId::BinaryNovaArchitect,
];

/// Branching outcome recorded when a campaign chapter is completed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Reflect, Serialize, Deserialize)]
pub enum ChapterBranchOutcome {
    /// Ch. 1: Ignited star well above the fusion threshold (> 0.11 M☉) — brighter host star.
    HighMassIgnition,
    /// Ch. 1: Conservative ignition near 0.08–0.11 M☉ — longer-lived star & preserved volatiles.
    ConservativeIgnition,
    /// Ch. 2: High ocean cover (>= 45%) — resilient oceanic biosphere & magnetospheric tech.
    OceanicSanctuary,
    /// Ch. 2: Compact oceans (20–45%) — mineral-rich industrial cradle & comet redirection.
    IndustrialCradle,
    /// Ch. 3: Rapid multi-flyby grand tour (<= 150 yr) — deep-space ion navigation bonus.
    DeepSpaceNavigation,
    /// Ch. 3: Thorough extended survey (> 150 yr) — archival gravitational lens & science bonus.
    PlanetarySurveyArchive,
    /// Ch. 4: 3+ arks escaped before core collapse — thriving veteran lineage in Ch. 5.
    PreservedLineage,
    /// Ch. 4: Minimal 2 arks escaped — hardened remnant survivors with defense doctrine.
    RemnantSurvivors,
    /// Ch. 5: Completed outer-system relocation through Red Giant ascent.
    OuterSystemAscendancy,
    /// Ch. 6: Tuned flat ΛCDM universe and nucleated early Little Red Dot SMBHs.
    PrecisionCosmology,
    /// Ch. 7: Triggered Moon-forming giant impact & stabilized a lunar satellite.
    LunarStabilization,
    /// Ch. 8: Sustained Roche-lobe overflow and ignited a Classical Nova or Type Ia detonation.
    StandardCandleMastery,
}

impl ChapterBranchOutcome {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::HighMassIgnition => "High-Mass Ignition",
            Self::ConservativeIgnition => "Conservative Ignition",
            Self::OceanicSanctuary => "Oceanic Sanctuary",
            Self::IndustrialCradle => "Industrial Cradle",
            Self::DeepSpaceNavigation => "Deep-Space Navigation",
            Self::PlanetarySurveyArchive => "Planetary Survey Archive",
            Self::PreservedLineage => "Preserved Lineage",
            Self::RemnantSurvivors => "Remnant Survivors",
            Self::OuterSystemAscendancy => "Outer-System Ascendancy",
            Self::PrecisionCosmology => "Precision Cosmology",
            Self::LunarStabilization => "Lunar Stabilization",
            Self::StandardCandleMastery => "Standard Candle Mastery",
        }
    }

    #[must_use]
    pub const fn consequence_summary(self) -> &'static str {
        match self {
            Self::HighMassIgnition => "+12% Star Luminosity | Unlocks Orbital Mirrors",
            Self::ConservativeIgnition => "+20% Starting Volatiles | Unlocks Atmo Injection",
            Self::OceanicSanctuary | Self::LunarStabilization => {
                "+15% Biosphere Resilience | Unlocks Mag Shielding"
            }
            Self::IndustrialCradle => "+35% Starting Minerals | Unlocks Comet Redirection",
            Self::DeepSpaceNavigation => "+25% Probe/Ark Δv | Unlocks Ion Drive",
            Self::PlanetarySurveyArchive => "+350 Bonus Science | Unlocks Grav Lens Array",
            Self::PreservedLineage => "+12% Civ Stability & +0.15 K | Unlocks Antimatter Drive",
            Self::RemnantSurvivors => "+15% Defense Readiness | Unlocks Planetary Defense Grid",
            Self::OuterSystemAscendancy => "Outer System Secured | Unlocks Kardashev Ascension",
            Self::PrecisionCosmology => "+400 Bonus Science | Unlocks Grav Lens Array",
            Self::StandardCandleMastery => "+500 Bonus Science | Unlocks Antimatter Drive",
        }
    }

    #[must_use]
    pub const fn unlocked_tech(self) -> TechnologyId {
        match self {
            Self::HighMassIgnition => TechnologyId::OrbitalMirrorArray,
            Self::ConservativeIgnition => TechnologyId::AtmosphericInjection,
            Self::OceanicSanctuary | Self::LunarStabilization => {
                TechnologyId::MagnetosphericShielding
            }
            Self::IndustrialCradle => TechnologyId::CometRedirection,
            Self::DeepSpaceNavigation => TechnologyId::IonDrive,
            Self::PlanetarySurveyArchive | Self::PrecisionCosmology => {
                TechnologyId::GravitationalLensArray
            }
            Self::PreservedLineage | Self::StandardCandleMastery => TechnologyId::AntimatterDrive,
            Self::RemnantSurvivors => TechnologyId::PlanetaryDefenseGrid,
            Self::OuterSystemAscendancy => TechnologyId::KardashevAscension,
        }
    }
}

/// Recorded completion details for a single chapter in the connected campaign.
#[derive(Debug, Clone, PartialEq, Reflect, Serialize, Deserialize)]
pub struct ChapterRecord {
    pub branch: ChapterBranchOutcome,
    pub completion_years: f64,
    pub surviving_worlds_or_arks: u32,
}

/// Aggregated starting-condition modifiers derived from completed prior chapters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CampaignModifiers {
    pub star_luminosity_mult: f64,
    pub volatile_bonus_mult: f32,
    pub mineral_stockpile_mult: f64,
    pub biosphere_resilience_bonus: f32,
    pub civ_stability_bonus: f32,
    pub civ_kardashev_bonus: f32,
    pub civ_defense_bonus: f32,
    pub probe_dv_mult: f64,
    pub starting_science_bonus: f64,
}

impl Default for CampaignModifiers {
    fn default() -> Self {
        Self {
            star_luminosity_mult: 1.0,
            volatile_bonus_mult: 1.0,
            mineral_stockpile_mult: 1.0,
            biosphere_resilience_bonus: 0.0,
            civ_stability_bonus: 0.0,
            civ_kardashev_bonus: 0.0,
            civ_defense_bonus: 0.0,
            probe_dv_mult: 1.0,
            starting_science_bonus: 0.0,
        }
    }
}

/// Persistent storyline chronicle carried across campaign chapters.
#[derive(Debug, Clone, Reflect, Serialize, Deserialize)]
pub struct CampaignChronicle {
    /// When `true`, completed chapter consequences modify downstream chapters.
    pub connected_mode: bool,
    pub records: BTreeMap<CampaignMissionId, ChapterRecord>,
}

impl Default for CampaignChronicle {
    fn default() -> Self {
        Self {
            connected_mode: true,
            records: BTreeMap::new(),
        }
    }
}

impl CampaignChronicle {
    /// Returns the 1-based chapter index (`1..=8`) for a mission.
    #[must_use]
    pub const fn chapter_number(mission: CampaignMissionId) -> u8 {
        match mission {
            CampaignMissionId::TheStellarForge => 1,
            CampaignMissionId::GenesisWorld => 2,
            CampaignMissionId::TheGrandTour => 3,
            CampaignMissionId::Exodus => 4,
            CampaignMissionId::SolarTwilight => 5,
            CampaignMissionId::HabitableCosmos => 6,
            CampaignMissionId::SynestiaForge => 7,
            CampaignMissionId::BinaryNovaArchitect => 8,
        }
    }

    /// Returns the next chapter in sequence, if any.
    #[must_use]
    pub const fn next_chapter(mission: CampaignMissionId) -> Option<CampaignMissionId> {
        match mission {
            CampaignMissionId::TheStellarForge => Some(CampaignMissionId::GenesisWorld),
            CampaignMissionId::GenesisWorld => Some(CampaignMissionId::TheGrandTour),
            CampaignMissionId::TheGrandTour => Some(CampaignMissionId::Exodus),
            CampaignMissionId::Exodus => Some(CampaignMissionId::SolarTwilight),
            CampaignMissionId::SolarTwilight => Some(CampaignMissionId::HabitableCosmos),
            CampaignMissionId::HabitableCosmos => Some(CampaignMissionId::SynestiaForge),
            CampaignMissionId::SynestiaForge => Some(CampaignMissionId::BinaryNovaArchitect),
            CampaignMissionId::BinaryNovaArchitect => None,
        }
    }

    /// Records a chapter outcome and returns its branch.
    pub fn record_outcome(
        &mut self,
        mission: CampaignMissionId,
        branch: ChapterBranchOutcome,
        completion_years: f64,
        surviving_worlds_or_arks: u32,
    ) {
        self.records.insert(
            mission,
            ChapterRecord {
                branch,
                completion_years,
                surviving_worlds_or_arks,
            },
        );
    }

    /// Computes cumulative modifiers from all completed chapters strictly *before* `target_mission`.
    #[must_use]
    pub fn modifiers_for_chapter(&self, target_mission: CampaignMissionId) -> CampaignModifiers {
        let mut mods = CampaignModifiers::default();
        if !self.connected_mode {
            return mods;
        }
        let target_ch = Self::chapter_number(target_mission);
        for (&mission, rec) in &self.records {
            if Self::chapter_number(mission) >= target_ch {
                continue;
            }
            match rec.branch {
                ChapterBranchOutcome::HighMassIgnition => mods.star_luminosity_mult *= 1.12,
                ChapterBranchOutcome::ConservativeIgnition => mods.volatile_bonus_mult *= 1.20,
                ChapterBranchOutcome::OceanicSanctuary => {
                    mods.biosphere_resilience_bonus += 0.15;
                    mods.civ_stability_bonus += 0.08;
                }
                ChapterBranchOutcome::IndustrialCradle => mods.mineral_stockpile_mult *= 1.35,
                ChapterBranchOutcome::DeepSpaceNavigation => mods.probe_dv_mult *= 1.25,
                ChapterBranchOutcome::PlanetarySurveyArchive => {
                    mods.starting_science_bonus += 350.0;
                }
                ChapterBranchOutcome::PreservedLineage => {
                    mods.civ_stability_bonus += 0.12;
                    mods.civ_kardashev_bonus += 0.15;
                }
                ChapterBranchOutcome::RemnantSurvivors => {
                    mods.civ_defense_bonus += 0.15;
                    mods.mineral_stockpile_mult *= 0.85;
                }
                ChapterBranchOutcome::OuterSystemAscendancy => {}
                ChapterBranchOutcome::PrecisionCosmology => {
                    mods.starting_science_bonus += 400.0;
                }
                ChapterBranchOutcome::LunarStabilization => {
                    mods.biosphere_resilience_bonus += 0.15;
                }
                ChapterBranchOutcome::StandardCandleMastery => {
                    mods.starting_science_bonus += 500.0;
                }
            }
        }
        mods
    }

    /// Unlocks all carried-over technologies earned from completed chapters.
    pub fn apply_tech_unlocks(&self, techs: &mut UnlockedTechs) {
        if !self.connected_mode {
            return;
        }
        for rec in self.records.values() {
            techs.unlocked.insert(rec.branch.unlocked_tech());
        }
    }

    /// Concise summary of active chronicle branches for the Campaign UI modal.
    #[must_use]
    pub fn format_summary(&self) -> String {
        if !self.connected_mode {
            return "Mode: Standalone Replay (chapter consequences disabled)".to_string();
        }
        if self.records.is_empty() {
            return "Connected Storyline: Complete Ch. 1 (The Stellar Forge) to shape downstream worlds & tech.".to_string();
        }
        let parts: Vec<String> = CAMPAIGN_CHAPTER_ORDER
            .iter()
            .filter_map(|m| {
                self.records
                    .get(m)
                    .map(|r| format!("Ch.{}: {}", Self::chapter_number(*m), r.branch.label()))
            })
            .collect();
        format!(
            "Connected Chronicle ({}/{}): {}",
            parts.len(),
            CAMPAIGN_CHAPTER_ORDER.len(),
            parts.join(" → ")
        )
    }
}

/// Evaluates which branch outcome a completed mission achieved from live mission telemetry.
#[must_use]
pub fn classify_chapter_outcome(
    mission: CampaignMissionId,
    elapsed_years: f64,
    primary_metric: f64,
    evacuated_count: usize,
) -> ChapterBranchOutcome {
    match mission {
        CampaignMissionId::TheStellarForge => {
            if primary_metric >= 0.11 {
                ChapterBranchOutcome::HighMassIgnition
            } else {
                ChapterBranchOutcome::ConservativeIgnition
            }
        }
        CampaignMissionId::GenesisWorld => {
            if primary_metric >= 0.45 {
                ChapterBranchOutcome::OceanicSanctuary
            } else {
                ChapterBranchOutcome::IndustrialCradle
            }
        }
        CampaignMissionId::TheGrandTour => {
            if elapsed_years <= 150.0 {
                ChapterBranchOutcome::DeepSpaceNavigation
            } else {
                ChapterBranchOutcome::PlanetarySurveyArchive
            }
        }
        CampaignMissionId::Exodus => {
            if evacuated_count >= 3 {
                ChapterBranchOutcome::PreservedLineage
            } else {
                ChapterBranchOutcome::RemnantSurvivors
            }
        }
        CampaignMissionId::SolarTwilight => ChapterBranchOutcome::OuterSystemAscendancy,
        CampaignMissionId::HabitableCosmos => ChapterBranchOutcome::PrecisionCosmology,
        CampaignMissionId::SynestiaForge => ChapterBranchOutcome::LunarStabilization,
        CampaignMissionId::BinaryNovaArchitect => ChapterBranchOutcome::StandardCandleMastery,
    }
}
