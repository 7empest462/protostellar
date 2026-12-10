//! Astrobiology Discoveries, Biosignature Ambiguity & Follow-Up Mission Resolution (Milestone 24).
//!
//! Separates genuine biological disequilibrium ($\text{O}_2 + \text{CH}_4$, $\text{N}_2\text{O}$)
//! from abiotic false positives (M-dwarf UV water photolysis $\text{O}_2$, hydrothermal
//! serpentinization $\text{CH}_4$). Remote spectroscopy starts ambiguous and is resolved through
//! progressive follow-up missions (`Orbiter` → `AtmosphericProbe` → `SurfaceRover`).

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::game::ui::NotificationToast;
use crate::simulation::components::celestial::CelestialBody;
use crate::simulation::components::planetary::BiosphereState;
use crate::simulation::probes::{FlightComputer, ProbeStatus, SpaceProbe};
use crate::simulation::thermodynamics::CarbonSilicateCycleState;

/// Progressive scientific investigation tier for resolving biosignature ambiguity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum FollowUpMissionTier {
    #[default]
    RemoteSpectroscopy,
    Orbiter,
    AtmosphericProbe,
    SurfaceRover,
}

impl FollowUpMissionTier {
    /// Human-readable mission tier label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::RemoteSpectroscopy => "Remote Spectroscopy",
            Self::Orbiter => "Orbital Mapper",
            Self::AtmosphericProbe => "Atmospheric Probe",
            Self::SurfaceRover => "Surface Rover",
        }
    }

    /// Advances to the next higher-resolution follow-up mission tier.
    #[must_use]
    pub const fn next_tier(self) -> Self {
        match self {
            Self::RemoteSpectroscopy => Self::Orbiter,
            Self::Orbiter => Self::AtmosphericProbe,
            Self::AtmosphericProbe | Self::SurfaceRover => Self::SurfaceRover,
        }
    }
}

/// Identified or suspected abiotic false-positive mechanism mimicking a biosignature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BiosignatureFalsePositive {
    #[default]
    None,
    /// Intense stellar UV/XUV photolysis of H₂O leaving behind abiotic O₂ (common around M-dwarfs).
    AbioticO2Photolysis,
    /// Abiotic hydrothermal serpentinization releasing CH₄ without biology.
    SerpentinizationCh4,
}

impl BiosignatureFalsePositive {
    /// Short HUD description for the inspector readout.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None Detected",
            Self::AbioticO2Photolysis => "Abiotic O₂ Photolysis Risk",
            Self::SerpentinizationCh4 => "Serpentinization CH₄ Risk",
        }
    }
}

/// Current scientific verdict for life detection on a world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BiosignatureVerdict {
    #[default]
    NoSignal,
    AmbiguousCandidate,
    LikelyFalsePositive,
    DebunkedFalsePositive,
    ConfirmedBiosphere,
}

impl BiosignatureVerdict {
    /// Short badge for HUD telemetry.
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::NoSignal => "NO SIGNAL",
            Self::AmbiguousCandidate => "AMBIGUOUS CANDIDATE",
            Self::LikelyFalsePositive => "LIKELY FALSE POSITIVE",
            Self::DebunkedFalsePositive => "DEBUNKED (ABIOTIC)",
            Self::ConfirmedBiosphere => "CONFIRMED LIFE",
        }
    }
}

/// Component storing the live astrobiological investigation state of a planet or moon.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BiosignatureAssessment {
    pub mission_tier: FollowUpMissionTier,
    pub false_positive_flag: BiosignatureFalsePositive,
    pub verdict: BiosignatureVerdict,
    /// Calibrated scientific confidence in a living biosphere (`0.0..=100.0`).
    pub life_confidence_pct: f32,
    /// Simultaneous $\text{O}_2 + \text{CH}_4$ thermodynamic disequilibrium index (`0.0..=1.0`).
    pub o2_ch4_disequilibrium_score: f32,
    pub n2o_detected: bool,
    pub summary_note: String,
}

impl BiosignatureAssessment {
    /// Formats a concise Astrobiology & Biosignature Investigation block for the Target Inspector.
    #[must_use]
    pub fn format_telemetry(&self) -> String {
        let n2o = if self.n2o_detected { "YES" } else { "NO" };
        format!(
            "\n━━━ ⟪ ASTROBIOLOGY & BIOSIGNATURES ⟫ ━━━\n\
             ▸ Verdict: {} | Life Confidence: {:.0}% | Tier: {}\n\
             ▸ O₂+CH₄ Disequilibrium: {:.0}% | N₂O: {n2o} | Flag: {}\n\
             ▸ Note: {}",
            self.verdict.badge(),
            self.life_confidence_pct,
            self.mission_tier.label(),
            self.o2_ch4_disequilibrium_score * 100.0,
            self.false_positive_flag.label(),
            self.summary_note
        )
    }
}

/// Event requesting a follow-up astrobiology mission (`Orbiter` → `AtmosphericProbe` → `SurfaceRover`)
/// on a target world to resolve biosignature ambiguity.
#[derive(Event, Message, Debug, Clone)]
pub struct AdvanceAstrobiologyMissionEvent {
    pub world_entity: Entity,
}

/// Evaluates biosignature evidence, false-positive ambiguity, and confidence score at `mission_tier`.
#[must_use]
pub fn evaluate_biosignature_assessment(
    bio: Option<&BiosphereState>,
    cycle: Option<&CarbonSilicateCycleState>,
    mission_tier: FollowUpMissionTier,
) -> BiosignatureAssessment {
    let has_true_life = bio.is_some_and(|b| b.biomass_coverage_frac > 0.04);
    let bio_o2 = bio.map_or(0.0, |b| b.oxygen_fraction);
    let abiotic_o2 = cycle.map_or(0.0, |c| c.abiotic_o2_bar);
    let abiotic_ch4 = cycle.map_or(0.0, |c| c.abiotic_ch4_ppm);

    if has_true_life {
        let diseq = (0.45 + bio_o2 * 2.2 + (abiotic_ch4 / 10.0).min(0.25)).clamp(0.35, 1.0);
        let n2o = bio_o2 >= 0.08 && mission_tier >= FollowUpMissionTier::Orbiter;
        let (conf, verdict, note) = match mission_tier {
            FollowUpMissionTier::RemoteSpectroscopy => (
                (46.0 + diseq * 16.0).clamp(42.0, 62.0),
                BiosignatureVerdict::AmbiguousCandidate,
                "O₂+CH₄ spectral bands detected; send Orbiter/Probe to rule out photolysis",
            ),
            FollowUpMissionTier::Orbiter => (
                (70.0 + diseq * 10.0).clamp(68.0, 82.0),
                BiosignatureVerdict::AmbiguousCandidate,
                "Seasonal gas flux & red-edge reflectance observed; Atmospheric Probe recommended",
            ),
            FollowUpMissionTier::AtmosphericProbe => (
                (85.0 + diseq * 8.0).clamp(84.0, 93.0),
                BiosignatureVerdict::ConfirmedBiosphere,
                "In-situ mass spec confirms biogenic ¹²C/¹³C fractionation and N₂O disequilibrium",
            ),
            FollowUpMissionTier::SurfaceRover => (
                98.0,
                BiosignatureVerdict::ConfirmedBiosphere,
                "Surface rover microscopy & chiral biochemistry definitively confirm active life",
            ),
        };
        return BiosignatureAssessment {
            mission_tier,
            false_positive_flag: if abiotic_o2 >= 0.05
                && mission_tier == FollowUpMissionTier::RemoteSpectroscopy
            {
                BiosignatureFalsePositive::AbioticO2Photolysis
            } else {
                BiosignatureFalsePositive::None
            },
            verdict,
            life_confidence_pct: conf,
            o2_ch4_disequilibrium_score: diseq,
            n2o_detected: n2o,
            summary_note: note.to_string(),
        };
    }

    // Abiotic O2 photolysis false positive (e.g. M-dwarf UV dissociation of H2O)
    if abiotic_o2 >= 0.05 {
        let (conf, verdict, note) = match mission_tier {
            FollowUpMissionTier::RemoteSpectroscopy => (
                44.0,
                BiosignatureVerdict::AmbiguousCandidate,
                "Strong O₂ band detected remotely, but high stellar XUV suggests abiotic photolysis",
            ),
            FollowUpMissionTier::Orbiter => (
                26.0,
                BiosignatureVerdict::LikelyFalsePositive,
                "Orbiter detects elevated CO + O₂-O₂ collisional dimers consistent with H₂O photolysis",
            ),
            FollowUpMissionTier::AtmosphericProbe => (
                12.0,
                BiosignatureVerdict::LikelyFalsePositive,
                "Atmospheric probe finds heavy D/H enrichment and zero biogenic N₂O or chirality",
            ),
            FollowUpMissionTier::SurfaceRover => (
                3.0,
                BiosignatureVerdict::DebunkedFalsePositive,
                "Surface rover confirms sterile oxidized regolith — abiotic M-dwarf UV false positive",
            ),
        };
        return BiosignatureAssessment {
            mission_tier,
            false_positive_flag: BiosignatureFalsePositive::AbioticO2Photolysis,
            verdict,
            life_confidence_pct: conf,
            o2_ch4_disequilibrium_score: 0.18,
            n2o_detected: false,
            summary_note: note.to_string(),
        };
    }

    // Abiotic hydrothermal serpentinization CH4 false positive
    if abiotic_ch4 >= 4.0 {
        let (conf, verdict, note) = match mission_tier {
            FollowUpMissionTier::RemoteSpectroscopy => (
                34.0,
                BiosignatureVerdict::AmbiguousCandidate,
                "Trace CH₄ plume detected; could be biological methanogenesis or serpentinization",
            ),
            FollowUpMissionTier::Orbiter => (
                22.0,
                BiosignatureVerdict::LikelyFalsePositive,
                "CH₄ plumes correlate with tectonic fracture zones rather than seasonal cycles",
            ),
            FollowUpMissionTier::AtmosphericProbe => (
                10.0,
                BiosignatureVerdict::LikelyFalsePositive,
                "Isotopic δ¹³C ratio matches abiotic rock-water serpentinization",
            ),
            FollowUpMissionTier::SurfaceRover => (
                4.0,
                BiosignatureVerdict::DebunkedFalsePositive,
                "Surface rover confirms sterile hydrothermal vents — abiotic serpentinization CH₄",
            ),
        };
        return BiosignatureAssessment {
            mission_tier,
            false_positive_flag: BiosignatureFalsePositive::SerpentinizationCh4,
            verdict,
            life_confidence_pct: conf,
            o2_ch4_disequilibrium_score: 0.12,
            n2o_detected: false,
            summary_note: note.to_string(),
        };
    }

    BiosignatureAssessment {
        mission_tier,
        false_positive_flag: BiosignatureFalsePositive::None,
        verdict: BiosignatureVerdict::NoSignal,
        life_confidence_pct: 0.0,
        o2_ch4_disequilibrium_score: 0.0,
        n2o_detected: false,
        summary_note: "No atmospheric biosignatures or disequilibrium gases detected.".to_string(),
    }
}

/// Refines a [`BiosignatureAssessment`] with evolving gas & reflectance signatures from
/// [`super::BiosphereEvolutionState`] so missions can detect transitions (GOE, red-edge,
/// post-extinction bottlenecks) or face early anoxic-CH₄ ambiguity.
pub fn apply_biosphere_evolution_to_assessment(
    assessment: &mut BiosignatureAssessment,
    evo: &super::BiosphereEvolutionState,
) {
    use super::BiosphereEra;
    match evo.dominant_era {
        BiosphereEra::Abiotic => {}
        BiosphereEra::ChemotrophicMicrobes => {
            if assessment.mission_tier == FollowUpMissionTier::RemoteSpectroscopy {
                assessment.false_positive_flag = BiosignatureFalsePositive::SerpentinizationCh4;
                assessment.verdict = BiosignatureVerdict::AmbiguousCandidate;
                assessment.life_confidence_pct = assessment.life_confidence_pct.clamp(38.0, 54.0);
                assessment.summary_note = format!(
                    "Anoxic CH₄ ({:.0} ppm) with negligible O₂ — ambiguous vs serpentinization; follow-up needed",
                    evo.biogenic_ch4_ppm
                );
            }
        }
        BiosphereEra::PhotosyntheticOceans => {
            let o2_boost = (evo.biogenic_o2_bar * 1.4).clamp(0.0, 0.35);
            assessment.o2_ch4_disequilibrium_score =
                (assessment.o2_ch4_disequilibrium_score + o2_boost).clamp(0.0, 1.0);
        }
        BiosphereEra::ComplexMulticellular => {
            let re_boost = (evo.red_edge_strength * 0.25).clamp(0.0, 0.25);
            assessment.o2_ch4_disequilibrium_score =
                (assessment.o2_ch4_disequilibrium_score + re_boost).clamp(0.0, 1.0);
            if assessment.mission_tier >= FollowUpMissionTier::Orbiter {
                assessment.n2o_detected = true;
            }
        }
        BiosphereEra::PostExtinctionRecovery => {
            if assessment.mission_tier <= FollowUpMissionTier::Orbiter {
                assessment.life_confidence_pct = (assessment.life_confidence_pct * 0.82).max(25.0);
                assessment.summary_note = format!(
                    "Post-extinction recovery bottleneck (Extinctions: {}); transient CH₄ rebound ({:.0} ppm)",
                    evo.extinction_events_count, evo.biogenic_ch4_ppm
                );
            }
        }
    }
}

/// ECS system updating [`BiosignatureAssessment`] on planets/moons and advancing mission tiers
/// upon follow-up mission events or active probe orbits.
#[allow(
    clippy::type_complexity,
    reason = "Queries worlds with optional biosphere, carbon cycle, evolution, and assessment plus orbiting/landed probes"
)]
pub fn update_astrobiology_assessments_system(
    mut commands: Commands,
    mut mission_events: MessageReader<AdvanceAstrobiologyMissionEvent>,
    probes: Query<(&SpaceProbe, &FlightComputer)>,
    mut worlds: Query<(
        Entity,
        &CelestialBody,
        Option<&BiosphereState>,
        Option<&CarbonSilicateCycleState>,
        Option<&super::BiosphereEvolutionState>,
        Option<&mut BiosignatureAssessment>,
    )>,
    mut toast: Option<ResMut<NotificationToast>>,
) {
    let mut target_tiers: rustc_hash::FxHashMap<Entity, FollowUpMissionTier> =
        rustc_hash::FxHashMap::default();
    for ev in mission_events.read() {
        let cur = worlds
            .get(ev.world_entity)
            .ok()
            .and_then(|(_, _, _, _, _, a)| a.map(|x| x.mission_tier))
            .unwrap_or(FollowUpMissionTier::RemoteSpectroscopy);
        let next = cur.next_tier();
        if next != cur {
            target_tiers.insert(ev.world_entity, next);
        }
    }

    // Orbiting probes automatically upgrade to Orbiter; landed probes upgrade all the way to SurfaceRover.
    for (probe, fc) in &probes {
        let probe_tier = match probe.status {
            ProbeStatus::InOrbit => Some(FollowUpMissionTier::Orbiter),
            ProbeStatus::Landed => Some(FollowUpMissionTier::SurfaceRover),
            ProbeStatus::Transit => None,
        };
        if let Some(desired) = probe_tier
            && let Ok((_, _, _, _, _, Some(existing))) = worlds.get(fc.target_entity)
            && existing.mission_tier < desired
        {
            target_tiers
                .entry(fc.target_entity)
                .and_modify(|t| {
                    if desired > *t {
                        *t = desired;
                    }
                })
                .or_insert(desired);
        }
    }

    for (ent, body, opt_bio, opt_cycle, opt_evo, opt_assess) in &mut worlds {
        if opt_bio.is_none() && opt_cycle.is_none() {
            continue;
        }
        let current_tier = opt_assess
            .as_deref()
            .map_or(FollowUpMissionTier::RemoteSpectroscopy, |a| a.mission_tier);
        let upgraded = target_tiers.get(&ent).copied();
        let next_tier = upgraded.unwrap_or(current_tier);

        let mut next_eval = evaluate_biosignature_assessment(opt_bio, opt_cycle, next_tier);
        if let Some(evo) = opt_evo {
            apply_biosphere_evolution_to_assessment(&mut next_eval, evo);
        }
        if upgraded.is_some_and(|t| t > current_tier)
            && let Some(ref mut t) = toast
        {
            t.message = format!(
                "🔬 {} Follow-Up ({}): {} (Life Confidence {:.0}%)",
                body.name,
                next_eval.mission_tier.label(),
                next_eval.verdict.badge(),
                next_eval.life_confidence_pct
            );
            t.timer = 4.5;
        }

        if let Some(mut existing) = opt_assess {
            if *existing != next_eval {
                *existing = next_eval;
            }
        } else {
            commands.entity(ent).insert(next_eval);
        }
    }
}
