//! Interaction dispatch for Scientific Mission Mode drawers (Observatory & Timeline).

use super::super::types::UiButtonAction;
use super::{
    UiCampaignParams, UiCoreState, UiOptionalState, UiSerializationWriters,
    enforce_modal_exclusion_for_action,
};

/// Handles button clicks for the Observatory (`Shift-B`) and Timeline Branches (`Shift-Y`) drawers.
pub(super) fn handle_science_drawer_button_action(
    action: &UiButtonAction,
    core: &mut UiCoreState,
    optional: &mut UiOptionalState,
    ser: &mut UiSerializationWriters,
    campaign: &mut UiCampaignParams,
) -> bool {
    match action {
        UiButtonAction::ToggleObservatoryPanel => {
            if let Some(ref mut obs) = optional.observatory {
                obs.is_open = !obs.is_open;
                core.toast.message = if obs.is_open {
                    "🔭 Exoplanet Transit & Spectroscopy Observatory Opened [Shift-B]".to_string()
                } else {
                    "🔭 Observatory Closed [Shift-B]".to_string()
                };
                core.toast.timer = 2.5;
            }
            enforce_modal_exclusion_for_action(action, core, optional, campaign);
            true
        }
        UiButtonAction::ObservatorySetViewMode(mode) => {
            if let Some(ref mut obs) = optional.observatory {
                obs.view_mode = *mode;
                core.toast.message = format!("🔭 Observatory Mode: {}", mode.label());
                core.toast.timer = 2.0;
            }
            true
        }
        UiButtonAction::ObservatoryCyclePlatform => {
            if let Some(ref mut obs) = optional.observatory {
                obs.platform = obs.platform.cycle();
                core.toast.message = format!(
                    "🛰️ Observatory Platform: {} (σ_F={:.0} ppm, σ_RV={:.2} m/s, σ_as={:.1} µas)",
                    obs.platform.label(),
                    obs.platform.photometry_sigma_ppm(),
                    obs.platform.rv_sigma_ms(),
                    obs.platform.astrometry_sigma_uas()
                );
                core.toast.timer = 3.5;
            }
            true
        }
        UiButtonAction::ObservatoryToggleNoise => {
            if let Some(ref mut obs) = optional.observatory {
                obs.noise_enabled = !obs.noise_enabled;
                core.toast.message = if obs.noise_enabled {
                    "📡 Instrument Photon/RV Noise: ENABLED".to_string()
                } else {
                    "📡 Instrument Noise: OFF (Idealized Telemetry)".to_string()
                };
                core.toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::ObservatoryToggleBlindDiscovery => {
            if let Some(ref mut obs) = optional.observatory {
                obs.blind_discovery_mode = !obs.blind_discovery_mode;
                core.toast.message = if obs.blind_discovery_mode {
                    "🔎 Blind Discovery Mode: ON (SNR-Gated Exoplanet Catalog)".to_string()
                } else {
                    "🔎 Blind Discovery Mode: OFF".to_string()
                };
                core.toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::ObservatoryExportData => {
            if let Some(ref mut w) = ser.export_observatory_events {
                w.write(crate::simulation::observatory::ExportObservatoryDataEvent::default());
            }
            true
        }
        UiButtonAction::ToggleTimelinePanel => {
            if let Some(ref mut tl) = optional.timeline {
                tl.is_open = !tl.is_open;
                core.toast.message = if tl.is_open {
                    "🌳 Timeline Branches, Rewind & Causal History Opened [Shift-Y]".to_string()
                } else {
                    "🌳 Timeline Drawer Closed [Shift-Y]".to_string()
                };
                core.toast.timer = 2.5;
            }
            enforce_modal_exclusion_for_action(action, core, optional, campaign);
            true
        }
        UiButtonAction::TimelineCaptureSnapshot => {
            if let Some(ref mut w) = ser.capture_timeline_events {
                w.write(crate::simulation::timeline::CaptureTimelineSnapshotEvent::default());
            }
            true
        }
        UiButtonAction::TimelineRewindPrevious | UiButtonAction::TimelineForkBranch => {
            let fork_new_branch = *action == UiButtonAction::TimelineForkBranch;
            let target_id = optional
                .timeline
                .as_deref()
                .and_then(|tl| tl.previous_snapshot_id().or(tl.active_node_id));
            if let (Some(id), Some(w)) = (target_id, ser.rewind_timeline_events.as_mut()) {
                w.write(crate::simulation::timeline::RewindToTimelineSnapshotEvent {
                    node_id: id,
                    fork_new_branch,
                });
            } else {
                core.toast.message =
                    "⚠️ Capture a Timeline Snapshot first before rewinding or forking!".to_string();
                core.toast.timer = 3.0;
            }
            true
        }
        UiButtonAction::TimelineCompareRootLatest => {
            if let Some(ref mut tl) = optional.timeline {
                let pair = tl
                    .nodes
                    .first()
                    .zip(tl.nodes.last())
                    .map(|(a, b)| (a.id, a.branch_name.clone(), b.id, b.branch_name.clone()));
                if let Some((a_id, a_branch, b_id, b_branch)) = pair {
                    tl.compare_node_a = Some(a_id);
                    tl.compare_node_b = Some(b_id);
                    core.toast.message = format!(
                        "⚖️ Comparing Snapshot #{a_id} [{a_branch}] vs #{b_id} [{b_branch}]"
                    );
                } else {
                    core.toast.message = "⚠️ Need at least 2 snapshots to compare!".to_string();
                }
                core.toast.timer = 3.0;
            }
            true
        }
        UiButtonAction::TimelineToggleAutoSnapshot => {
            if let Some(ref mut tl) = optional.timeline {
                if tl.auto_snapshot_interval_yr > 0.0 {
                    tl.auto_snapshot_interval_yr = 0.0;
                    core.toast.message = "⏱ Auto-Snapshots: OFF (Manual Only)".to_string();
                } else {
                    tl.auto_snapshot_interval_yr = 100.0;
                    core.toast.message = "⏱ Auto-Snapshots: ON (Every 100 yr)".to_string();
                }
                core.toast.timer = 2.5;
            }
            true
        }
        _ => handle_experiment_button_action(action, core, optional, ser, campaign),
    }
}

fn handle_experiment_button_action(
    action: &UiButtonAction,
    core: &mut UiCoreState,
    optional: &mut UiOptionalState,
    ser: &mut UiSerializationWriters,
    campaign: &mut UiCampaignParams,
) -> bool {
    match action {
        UiButtonAction::ToggleExperimentEditorPanel => {
            if let Some(ref mut exp) = optional.experiment_editor {
                exp.is_open = !exp.is_open;
                core.toast.message = if exp.is_open {
                    "🧪 Scenario & Experiment Lab Opened [Shift-G]".to_string()
                } else {
                    "🧪 Experiment Lab Closed [Shift-G]".to_string()
                };
                core.toast.timer = 2.5;
            }
            enforce_modal_exclusion_for_action(action, core, optional, campaign);
            true
        }
        UiButtonAction::ExperimentCycleTemplate => {
            if let Some(ref mut exp) = optional.experiment_editor {
                let next = exp.definition.template.cycle();
                exp.definition =
                    crate::simulation::experiments::ExperimentDefinition::from_template(next);
                exp.last_batch_runs.clear();
                exp.last_batch_stats = None;
                core.toast.message = format!("📋 Experiment Template: {}", next.label());
                core.toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::ExperimentCycleSweepAxis => {
            if let Some(ref mut exp) = optional.experiment_editor {
                exp.definition.sweep_axis = exp.definition.sweep_axis.cycle();
                core.toast.message = format!(
                    "📐 Parameter Sweep Axis: {}",
                    exp.definition.sweep_axis.label()
                );
                core.toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::ExperimentBumpSeed => {
            if let Some(ref mut exp) = optional.experiment_editor {
                exp.definition.base_seed = exp.definition.base_seed.wrapping_add(1);
                core.toast.message = format!("🎲 Experiment Seed: {}", exp.definition.base_seed);
                core.toast.timer = 2.0;
            }
            true
        }
        UiButtonAction::ExperimentCycleRuns => {
            if let Some(ref mut exp) = optional.experiment_editor {
                exp.definition.ensemble_runs = match exp.definition.ensemble_runs {
                    0..=6 => 12,
                    7..=12 => 25,
                    13..=25 => 50,
                    _ => 6,
                };
                core.toast.message = format!(
                    "🔁 Monte Carlo Ensemble Size: {} runs",
                    exp.definition.ensemble_runs
                );
                core.toast.timer = 2.0;
            }
            true
        }
        UiButtonAction::ExperimentAddComets => {
            if let Some(ref mut exp) = optional.experiment_editor {
                exp.definition.constants.comet_swarm_count =
                    (exp.definition.constants.comet_swarm_count + 5) % 30;
                core.toast.message = format!(
                    "☄️ Experiment Comet Swarm: {} comets",
                    exp.definition.constants.comet_swarm_count
                );
                core.toast.timer = 2.0;
            }
            true
        }
        UiButtonAction::ExperimentLaunchSingleRun => {
            if let Some(ref mut w) = ser.launch_experiment_events {
                w.write(crate::simulation::experiments::LaunchExperimentRunEvent::default());
            }
            true
        }
        UiButtonAction::ExperimentRunBatch => {
            if let Some(ref mut w) = ser.run_batch_events {
                w.write(crate::simulation::experiments::RunExperimentBatchEvent);
            }
            true
        }
        UiButtonAction::ExperimentSavePackage => {
            if let Some(ref mut w) = ser.save_package_events {
                w.write(crate::simulation::experiments::SaveExperimentPackageEvent::default());
            }
            true
        }
        UiButtonAction::ExperimentExportBatch => {
            if let Some(ref mut w) = ser.export_batch_events {
                w.write(crate::simulation::experiments::ExportExperimentBatchEvent::default());
            }
            true
        }
        _ => false,
    }
}
