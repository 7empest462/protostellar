//! First-Contact & SETI Technosignature Detection (Milestone 25).
//!
//! Scans simulated systems through the Observatory's constrained sensitivity floor for:
//! - Narrowband radio beacons (1420 MHz H-I "Water Hole")
//! - Optical pulsed laser beacons
//! - Dyson-sphere mid-IR waste-heat excess (10–30 µm)
//! - Industrial atmospheric CFC / NO₂ spectral pollution
//! - Derelict orbital rings and megastructure artifacts

use std::fmt::Write as _;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::rendering::effects::megastructures::DysonSwarm;
use crate::simulation::biology::CivilizationState;
use crate::simulation::components::celestial::CelestialBody;
use crate::simulation::economy::SpaceElevator;
use crate::simulation::observatory::{ObservatoryState, ObserverPlatform};
use crate::simulation::resources::SimTime;
use crate::simulation::timeline::{CausalEventCategory, CausalEventGraph, TimelineBranchTree};

/// Classification of a detected artificial technosignature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TechnosignatureKind {
    NarrowbandRadioBeacon,
    OpticalLaserPulse,
    DysonMidIrExcess,
    IndustrialCfcNo2Spectrum,
    DerelictOrbitalRing,
}

impl TechnosignatureKind {
    /// Human-readable label for Observatory & Inspector displays.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::NarrowbandRadioBeacon => "Narrowband Radio Beacon (1420 MHz)",
            Self::OpticalLaserPulse => "Optical Laser Pulse",
            Self::DysonMidIrExcess => "Dyson Mid-IR Waste-Heat Excess (12 µm)",
            Self::IndustrialCfcNo2Spectrum => "Industrial CFC/NO₂ Atmospheric Band",
            Self::DerelictOrbitalRing => "Artificial Orbital Ring / Megastructure",
        }
    }
}

/// Single detected technosignature signal with Observatory-calibrated SNR.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TechnosignatureSignal {
    pub source_name: String,
    pub kind: TechnosignatureKind,
    pub snr: f64,
    pub verified: bool,
    pub detail: String,
}

/// Resource storing active SETI scan detections and First-Contact state.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
pub struct SetiScanState {
    pub active_signals: Vec<TechnosignatureSignal>,
    pub scans_completed: u32,
    pub first_contact_achieved: bool,
    pub strongest_snr: f64,
}

impl SetiScanState {
    /// Formats a compact SETI & Technosignature readout for the Observatory / Inspector.
    #[must_use]
    pub fn format_seti_summary(&self) -> String {
        if self.active_signals.is_empty() {
            return "SETI / TECHNOSIGNATURES: Quiet sky — no artificial beacons or Dyson IR excess above SNR 5.0."
                .to_string();
        }
        let status = if self.first_contact_achieved {
            "FIRST CONTACT VERIFIED"
        } else {
            "CANDIDATE SIGNALS"
        };
        let mut out = format!(
            "SETI / TECHNOSIGNATURES [{status}] | Signals: {} | Peak SNR: {:.1}σ\n",
            self.active_signals.len(),
            self.strongest_snr
        );
        for sig in self.active_signals.iter().take(4) {
            let tag = if sig.verified { "✓" } else { "?" };
            let _ = writeln!(
                out,
                "  {tag} {} — {} (SNR {:.1}σ) | {}",
                sig.source_name,
                sig.kind.label(),
                sig.snr,
                sig.detail
            );
        }
        out.trim_end().to_string()
    }
}

/// Platform sensitivity multiplier for SETI radio/IR/spectroscopic detection.
#[must_use]
pub const fn platform_seti_gain(platform: ObserverPlatform) -> f64 {
    match platform {
        ObserverPlatform::EarthGround => 0.65,
        ObserverPlatform::SpaceTelescope => 1.35,
        ObserverPlatform::SpaceInterferometer => 2.20,
        ObserverPlatform::InSystemOrbit => 4.50,
    }
}

/// Evaluates all technosignatures present on a single body given the active Observatory platform.
#[must_use]
pub fn evaluate_body_technosignatures(
    name: &str,
    opt_civ: Option<&CivilizationState>,
    opt_dyson: Option<&DysonSwarm>,
    has_elevator: bool,
    platform: ObserverPlatform,
) -> Vec<TechnosignatureSignal> {
    let gain = platform_seti_gain(platform);
    let mut out = Vec::new();

    if let Some(dyson) = opt_dyson
        && dyson.completion_fraction >= 0.05
    {
        let snr = f64::from(dyson.completion_fraction) * 28.0 * gain;
        if snr >= 5.0 {
            out.push(TechnosignatureSignal {
                source_name: name.to_string(),
                kind: TechnosignatureKind::DysonMidIrExcess,
                snr,
                verified: snr >= 8.0,
                detail: format!(
                    "Thermal mid-IR excess matches {:.0}% Dyson swarm enclosure",
                    dyson.completion_fraction * 100.0
                ),
            });
        }
    }

    if let Some(civ) = opt_civ {
        if civ.kardashev_level >= 0.72 {
            let snr = f64::from((civ.kardashev_level - 0.65).max(0.05)) * 22.0 * gain;
            if snr >= 5.0 {
                let kind = if civ.kardashev_level >= 1.15 {
                    TechnosignatureKind::OpticalLaserPulse
                } else {
                    TechnosignatureKind::NarrowbandRadioBeacon
                };
                out.push(TechnosignatureSignal {
                    source_name: name.to_string(),
                    kind,
                    snr,
                    verified: snr >= 7.5,
                    detail: format!("Coherent K{:.2} narrowband modulation", civ.kardashev_level),
                });
            }
        }
        if civ.industrial_pollution_ppm >= 150.0 {
            let snr = f64::from(civ.industrial_pollution_ppm / 120.0) * 4.5 * gain;
            if snr >= 5.0 {
                out.push(TechnosignatureSignal {
                    source_name: name.to_string(),
                    kind: TechnosignatureKind::IndustrialCfcNo2Spectrum,
                    snr,
                    verified: snr >= 8.0,
                    detail: format!(
                        "{:.0} ppm industrial CFC/NO₂ absorption band",
                        civ.industrial_pollution_ppm
                    ),
                });
            }
        }
    }

    // Detect derelict orbital rings / space elevators even if the civilization is now extinct.
    let has_orbital_ring = opt_civ.is_some_and(|c| c.force_orbital_ring) || has_elevator;
    if has_orbital_ring {
        let snr = 6.5 * gain;
        if snr >= 5.0 {
            out.push(TechnosignatureSignal {
                source_name: name.to_string(),
                kind: TechnosignatureKind::DerelictOrbitalRing,
                snr,
                verified: snr >= 8.0,
                detail: "Non-Keplerian transit ingress asymmetry from orbital megastructure"
                    .to_string(),
            });
        }
    }

    out
}

/// ECS system scanning the active system for SETI technosignatures using the Observatory platform.
pub fn update_seti_technosignature_scan_system(
    mut seti: ResMut<SetiScanState>,
    obs: Option<Res<ObservatoryState>>,
    sim_time: Option<Res<SimTime>>,
    time_warp: Option<Res<crate::simulation::resources::TimeWarp>>,
    mut causal: Option<ResMut<CausalEventGraph>>,
    timeline: Option<Res<TimelineBranchTree>>,
    bodies: Query<(
        &CelestialBody,
        Option<&CivilizationState>,
        Option<&DysonSwarm>,
        Option<&SpaceElevator>,
    )>,
) {
    if time_warp
        .as_ref()
        .is_some_and(|tw| tw.is_paused && !tw.step_once)
    {
        return;
    }
    let platform = obs
        .as_deref()
        .map_or(ObserverPlatform::SpaceTelescope, |o| o.platform);

    let mut signals = Vec::new();
    for (body, opt_civ, opt_dyson, opt_elev) in &bodies {
        signals.extend(evaluate_body_technosignatures(
            &body.name,
            opt_civ,
            opt_dyson,
            opt_elev.is_some(),
            platform,
        ));
    }

    signals.sort_by(|a, b| {
        b.snr
            .partial_cmp(&a.snr)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let strongest = signals.first().map_or(0.0, |s| s.snr);
    let first_verified = signals.iter().find(|s| s.verified);
    let newly_verified = !seti.first_contact_achieved && first_verified.is_some();

    if newly_verified {
        seti.first_contact_achieved = true;
        if let (Some(cg), Some(sig)) = (causal.as_deref_mut(), first_verified) {
            let epoch_yr = sim_time.as_deref().map_or(0.0, |st| st.elapsed_years);
            let branch = timeline
                .as_deref()
                .map_or("Main", |t| t.active_branch.as_str());
            cg.record_event(
                epoch_yr,
                branch,
                CausalEventCategory::Civilization,
                format!("First Contact / SETI: {}", sig.source_name),
                format!("{} (SNR {:.1}σ)", sig.kind.label(), sig.snr),
                sig.source_name.clone(),
                None,
            );
        }
    }

    seti.active_signals = signals;
    seti.strongest_snr = strongest;
    seti.scans_completed = seti.scans_completed.saturating_add(1);
}
