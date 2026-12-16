//! Active Science Agenda: Telescope Time Budget, Follow-Up Campaigns & Hypothesis Overturns.
//!
//! Turns passive Observatory detections into an active investigation loop: players choose
//! discovered candidates, spend recharging telescope hours on targeted follow-up observations,
//! drive down measurement uncertainty, and occasionally overturn initial marginal-SNR
//! interpretations when deeper data contradicts them.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::instruments::{DiscoveredCandidate, ObserverPlatform};

/// Follow-up instrument mode allocated from the Observatory's limited telescope-time budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FollowUpInstrument {
    #[default]
    DeepTransit,
    HighResRv,
    TransmissionSpec,
}

impl FollowUpInstrument {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DeepTransit => "Deep Transit Stack",
            Self::HighResRv => "High-Res RV Campaign",
            Self::TransmissionSpec => "Transmission Spectroscopy",
        }
    }

    #[must_use]
    pub const fn hour_cost(self) -> f32 {
        match self {
            Self::DeepTransit => 18.0,
            Self::HighResRv => 24.0,
            Self::TransmissionSpec => 30.0,
        }
    }

    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::DeepTransit => Self::HighResRv,
            Self::HighResRv => Self::TransmissionSpec,
            Self::TransmissionSpec => Self::DeepTransit,
        }
    }
}

/// Scientific classification hypothesis for a discovered exoplanet candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CandidateHypothesis {
    #[default]
    UnconfirmedSignal,
    CandidateSuperEarth,
    CandidateOceanWorld,
    AmbiguousBiosignature,
    ConfirmedRockyWorld,
    ConfirmedOceanBiosphere,
    ConfirmedGasGiant,
    OverturnedFalsePositive,
}

impl CandidateHypothesis {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::UnconfirmedSignal => "Unconfirmed Signal",
            Self::CandidateSuperEarth => "Candidate Super-Earth",
            Self::CandidateOceanWorld => "Candidate Ocean World",
            Self::AmbiguousBiosignature => "Ambiguous Biosignature",
            Self::ConfirmedRockyWorld => "Confirmed Rocky World",
            Self::ConfirmedOceanBiosphere => "Confirmed Ocean Biosphere",
            Self::ConfirmedGasGiant => "Confirmed Gas/Ice Giant",
            Self::OverturnedFalsePositive => "Overturned (Abiotic / False Positive)",
        }
    }
}

/// Physical ground-truth summary of a target body used only when resolving a follow-up campaign.
#[derive(Debug, Clone, Copy, Default)]
pub struct TargetPhysicalTruth {
    pub is_gas_or_ice_giant: bool,
    pub has_liquid_ocean: bool,
    pub has_living_biosphere: bool,
    pub has_strong_volcanism: bool,
}

/// One candidate tracked on the Observatory's active science agenda.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgendaEntry {
    pub target_name: String,
    pub initial_hypothesis: CandidateHypothesis,
    pub current_hypothesis: CandidateHypothesis,
    pub uncertainty_pct: f32,
    pub follow_ups_completed: u32,
    pub was_overturned: bool,
    pub resolution_note: String,
}

/// In-progress follow-up observation consuming allocated telescope hours.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveFollowUp {
    pub target_name: String,
    pub instrument: FollowUpInstrument,
    pub hours_invested: f32,
    pub hours_required: f32,
}

/// Outcome returned when a follow-up observation completes.
#[derive(Debug, Clone, PartialEq)]
pub struct FollowUpResolution {
    pub target_name: String,
    pub new_hypothesis: CandidateHypothesis,
    pub was_overturned: bool,
    pub science_reward: f64,
    pub summary: String,
}

/// Observatory science agenda state tracking telescope hours, candidates, and follow-up campaigns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScienceAgendaState {
    pub available_hours: f32,
    pub max_hours: f32,
    pub selected_index: usize,
    pub selected_instrument: FollowUpInstrument,
    pub entries: Vec<AgendaEntry>,
    pub active_followup: Option<ActiveFollowUp>,
    pub total_confirmations: u32,
    pub total_overturns: u32,
}

impl Default for ScienceAgendaState {
    fn default() -> Self {
        Self {
            available_hours: 48.0,
            max_hours: 120.0,
            selected_index: 0,
            selected_instrument: FollowUpInstrument::DeepTransit,
            entries: Vec::new(),
            active_followup: None,
            total_confirmations: 0,
            total_overturns: 0,
        }
    }
}

impl ScienceAgendaState {
    /// Cycles the selected candidate in the science agenda.
    pub fn select_next_candidate(&mut self) {
        if !self.entries.is_empty() {
            self.selected_index = (self.selected_index + 1) % self.entries.len();
        }
    }

    /// Returns the currently selected agenda entry, if any.
    #[must_use]
    pub fn selected_entry(&self) -> Option<&AgendaEntry> {
        self.entries.get(self.selected_index)
    }

    /// Formats a compact Science Agenda & Telescope Time block for the Observatory Discover tab.
    #[must_use]
    pub fn format_readout(&self) -> String {
        let mut out = String::with_capacity(280);
        let _ = writeln!(
            out,
            "Telescope Budget: {:.1}/{:.0} hr | Mode: {} ({:.0}h) | Confirmed: {} | Overturned: {}",
            self.available_hours,
            self.max_hours,
            self.selected_instrument.label(),
            self.selected_instrument.hour_cost(),
            self.total_confirmations,
            self.total_overturns,
        );
        if let Some(ref active) = self.active_followup {
            let pct = (active.hours_invested / active.hours_required.max(1.0) * 100.0).min(100.0);
            let _ = writeln!(
                out,
                "Active Follow-Up: {} via {} ({:.0}%)",
                active.target_name,
                active.instrument.label(),
                pct,
            );
        }
        if self.entries.is_empty() {
            out.push_str("Agenda: Awaiting candidate detections (enable Blind/Observatory scan)");
            return out;
        }
        for (idx, entry) in self.entries.iter().take(4).enumerate() {
            let marker = if idx == self.selected_index {
                "▶"
            } else {
                "•"
            };
            let tag = if entry.was_overturned {
                " [OVERTURNED]"
            } else {
                ""
            };
            let _ = writeln!(
                out,
                "{marker} {}: {} (±{:.0}%){tag}",
                entry.target_name,
                entry.current_hypothesis.label(),
                entry.uncertainty_pct,
            );
        }
        out
    }
}

/// Deterministic initial hypothesis assigned to a newly detected candidate based on its SNR.
#[must_use]
pub fn classify_initial_hypothesis(
    candidate: &DiscoveredCandidate,
    seed: u64,
) -> (CandidateHypothesis, f32) {
    let mut h = seed ^ 0x9E37_79B9_7F4A_7C15;
    for b in candidate.name.bytes() {
        h = h.wrapping_mul(0x1000_0000_01b3) ^ u64::from(b);
    }
    let marginal = candidate.best_snr < 9.5;
    let uncertainty = (82.0 - (candidate.best_snr as f32).clamp(4.0, 25.0) * 2.4).clamp(22.0, 78.0);
    let hyp = if marginal {
        match h % 3 {
            0 => CandidateHypothesis::AmbiguousBiosignature,
            1 => CandidateHypothesis::CandidateSuperEarth,
            _ => CandidateHypothesis::UnconfirmedSignal,
        }
    } else if candidate.est_radius_earth.is_some_and(|r| r >= 4.0) {
        CandidateHypothesis::ConfirmedGasGiant
    } else if candidate.est_radius_earth.is_some_and(|r| r >= 1.2) {
        CandidateHypothesis::CandidateOceanWorld
    } else {
        CandidateHypothesis::CandidateSuperEarth
    };
    (hyp, uncertainty)
}

/// Ensures every discovered candidate has a corresponding entry in the science agenda.
pub fn sync_agenda_from_candidates(
    agenda: &mut ScienceAgendaState,
    candidates: &[DiscoveredCandidate],
    noise_seed: u64,
) {
    for cand in candidates {
        if agenda.entries.iter().any(|e| e.target_name == cand.name) {
            continue;
        }
        let (init_hyp, uncertainty) = classify_initial_hypothesis(cand, noise_seed);
        agenda.entries.push(AgendaEntry {
            target_name: cand.name.clone(),
            initial_hypothesis: init_hyp,
            current_hypothesis: init_hyp,
            uncertainty_pct: uncertainty,
            follow_ups_completed: 0,
            was_overturned: false,
            resolution_note: "Initial detection — allocate follow-up to reduce uncertainty"
                .to_string(),
        });
    }
    if agenda.selected_index >= agenda.entries.len() && !agenda.entries.is_empty() {
        agenda.selected_index = 0;
    }
}

/// Starts a follow-up observation on the currently selected candidate if enough telescope time exists.
pub fn start_followup_observation(agenda: &mut ScienceAgendaState) -> Result<String, &'static str> {
    if agenda.active_followup.is_some() {
        return Err("A follow-up observation is already in progress");
    }
    let Some(entry) = agenda.entries.get(agenda.selected_index) else {
        return Err("No candidate selected in the science agenda");
    };
    if entry.follow_ups_completed > 0 && entry.uncertainty_pct <= 5.0 {
        return Err("Candidate already fully resolved — select another target");
    }
    let cost = agenda.selected_instrument.hour_cost();
    if agenda.available_hours + 1e-3 < cost {
        return Err("Insufficient telescope hours — wait for budget recharge");
    }
    agenda.available_hours = (agenda.available_hours - cost).max(0.0);
    let target_name = entry.target_name.clone();
    let instrument = agenda.selected_instrument;
    agenda.active_followup = Some(ActiveFollowUp {
        target_name: target_name.clone(),
        instrument,
        hours_invested: 0.0,
        hours_required: cost,
    });
    Ok(format!(
        "🔭 Allocated {cost:.0}h {} on {target_name}",
        instrument.label()
    ))
}

/// Recharges telescope time and advances any active follow-up campaign.
///
/// Returns `Some(FollowUpResolution)` when an observation finishes and updates the candidate's
/// uncertainty, classification, and potential hypothesis overturn.
pub fn advance_science_agenda(
    agenda: &mut ScienceAgendaState,
    platform: ObserverPlatform,
    dt_secs: f32,
    truth_lookup: impl Fn(&str) -> TargetPhysicalTruth,
) -> Option<FollowUpResolution> {
    if !dt_secs.is_finite() || dt_secs <= 0.0 {
        return None;
    }
    let recharge_per_sec = match platform {
        ObserverPlatform::EarthGround => 1.8,
        ObserverPlatform::SpaceTelescope => 3.2,
        ObserverPlatform::SpaceInterferometer => 4.8,
        ObserverPlatform::InSystemOrbit => 6.5,
    };
    agenda.available_hours =
        (agenda.available_hours + recharge_per_sec * dt_secs).min(agenda.max_hours);

    let active = agenda.active_followup.as_mut()?;
    active.hours_invested += (recharge_per_sec * 2.2) * dt_secs;
    if active.hours_invested < active.hours_required {
        return None;
    }

    let finished = agenda.active_followup.take()?;
    let truth = truth_lookup(&finished.target_name);
    let entry = agenda
        .entries
        .iter_mut()
        .find(|e| e.target_name == finished.target_name)?;

    let prev_follow_ups = entry.follow_ups_completed;
    let prev_hyp = entry.current_hypothesis;
    entry.follow_ups_completed = entry.follow_ups_completed.saturating_add(1);
    let reduction = match finished.instrument {
        FollowUpInstrument::DeepTransit => 0.42,
        FollowUpInstrument::HighResRv => 0.48,
        FollowUpInstrument::TransmissionSpec => 0.56,
    };
    entry.uncertainty_pct = (entry.uncertainty_pct * (1.0 - reduction)).max(4.0);

    let true_class = if truth.is_gas_or_ice_giant {
        CandidateHypothesis::ConfirmedGasGiant
    } else if truth.has_living_biosphere {
        CandidateHypothesis::ConfirmedOceanBiosphere
    } else if entry.initial_hypothesis == CandidateHypothesis::AmbiguousBiosignature
        && truth.has_strong_volcanism
    {
        CandidateHypothesis::OverturnedFalsePositive
    } else if truth.has_liquid_ocean {
        CandidateHypothesis::CandidateOceanWorld
    } else {
        CandidateHypothesis::ConfirmedRockyWorld
    };

    let overturned = (entry.initial_hypothesis == CandidateHypothesis::AmbiguousBiosignature
        && !truth.has_living_biosphere)
        || (entry.initial_hypothesis == CandidateHypothesis::CandidateSuperEarth
            && truth.is_gas_or_ice_giant);

    let new_hyp = if overturned && true_class != CandidateHypothesis::ConfirmedGasGiant {
        CandidateHypothesis::OverturnedFalsePositive
    } else {
        true_class
    };

    let first_resolution = prev_follow_ups == 0 || prev_hyp != new_hyp;
    entry.current_hypothesis = new_hyp;
    let summary = if overturned {
        entry.was_overturned = true;
        if first_resolution {
            agenda.total_overturns = agenda.total_overturns.saturating_add(1);
        }
        format!(
            "Hypothesis Overturned on {}: {} → {} (±{:.0}%)",
            entry.target_name,
            entry.initial_hypothesis.label(),
            new_hyp.label(),
            entry.uncertainty_pct,
        )
    } else {
        if first_resolution {
            agenda.total_confirmations = agenda.total_confirmations.saturating_add(1);
        }
        format!(
            "Follow-Up Confirmed on {}: {} (±{:.0}%)",
            entry.target_name,
            new_hyp.label(),
            entry.uncertainty_pct,
        )
    };
    entry.resolution_note.clone_from(&summary);

    let science_reward = if !first_resolution {
        15.0
    } else if overturned {
        95.0
    } else {
        65.0
    };
    Some(FollowUpResolution {
        target_name: finished.target_name,
        new_hypothesis: new_hyp,
        was_overturned: overturned,
        science_reward,
        summary,
    })
}
