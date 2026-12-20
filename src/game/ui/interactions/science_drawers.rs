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
        UiButtonAction::ObservatoryNextAgendaTarget
        | UiButtonAction::ObservatoryCycleFollowUpMode
        | UiButtonAction::ObservatoryStartFollowUp => {
            handle_observatory_agenda_action(action, core, optional)
        }
        _ => handle_timeline_button_action(action, core, optional, ser, campaign),
    }
}

fn handle_observatory_agenda_action(
    action: &UiButtonAction,
    core: &mut UiCoreState,
    optional: &mut UiOptionalState,
) -> bool {
    let Some(ref mut obs) = optional.observatory else {
        return true;
    };
    match action {
        UiButtonAction::ObservatoryNextAgendaTarget => {
            obs.agenda.select_next_candidate();
            core.toast.message = obs.agenda.selected_entry().map_or_else(
                || "🎯 Science Agenda: No candidates detected yet".to_string(),
                |e| {
                    format!(
                        "🎯 Agenda Target: {} ({}, ±{:.0}%)",
                        e.target_name,
                        e.current_hypothesis.label(),
                        e.uncertainty_pct
                    )
                },
            );
        }
        UiButtonAction::ObservatoryCycleFollowUpMode => {
            obs.agenda.selected_instrument = obs.agenda.selected_instrument.cycle();
            core.toast.message = format!(
                "🔬 Follow-Up Mode: {} ({:.0} hr)",
                obs.agenda.selected_instrument.label(),
                obs.agenda.selected_instrument.hour_cost()
            );
        }
        UiButtonAction::ObservatoryStartFollowUp => {
            obs.view_mode = crate::simulation::observatory::ObservatoryViewMode::Discoveries;
            match crate::simulation::observatory::start_followup_observation(&mut obs.agenda) {
                Ok(msg) => core.toast.message = msg,
                Err(err) => core.toast.message = format!("⚠️ {err}"),
            }
        }
        _ => {}
    }
    core.toast.timer = 3.0;
    true
}

fn handle_timeline_button_action(
    action: &UiButtonAction,
    core: &mut UiCoreState,
    optional: &mut UiOptionalState,
    ser: &mut UiSerializationWriters,
    campaign: &mut UiCampaignParams,
) -> bool {
    match action {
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
        UiButtonAction::TimelineCycleBranch => {
            if let Some(ref mut tl) = optional.timeline {
                if let Some((branch, id)) = tl.cycle_branch(1) {
                    core.toast.message = format!(
                        "🌿 Selected Branch '{branch}' (Snapshot #{id}) — click [⏪ Jump] to load it"
                    );
                } else {
                    core.toast.message =
                        "⚠️ Capture a snapshot first to browse branches.".to_string();
                }
                core.toast.timer = 3.0;
            }
            true
        }
        UiButtonAction::TimelineSelectSnapshot(delta) => {
            if let Some(ref mut tl) = optional.timeline {
                if let Some(id) = tl.cycle_selected_snapshot(isize::from(*delta))
                    && let Some(node) = tl.get_node(id)
                {
                    core.toast.message = format!(
                        "🎯 Highlighted Snapshot #{} [{} @ {:.1} yr]",
                        node.id, node.branch_name, node.epoch_yr
                    );
                } else {
                    core.toast.message = "⚠️ No snapshots captured yet.".to_string();
                }
                core.toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::TimelineRewindPrevious | UiButtonAction::TimelineForkBranch => {
            let fork_new_branch = *action == UiButtonAction::TimelineForkBranch;
            let target_id = optional.timeline.as_deref().and_then(|tl| {
                let sel = tl.effective_selected_id();
                if !fork_new_branch && sel == tl.active_node_id {
                    tl.previous_snapshot_id().or(sel)
                } else {
                    sel.or_else(|| tl.previous_snapshot_id())
                }
            });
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
        UiButtonAction::TimelineSaveSelectedToDisk
        | UiButtonAction::TimelineCycleCompareA(_)
        | UiButtonAction::TimelineCycleCompareB(_)
        | UiButtonAction::TimelineCompareRootLatest
        | UiButtonAction::TimelineToggleAutoSnapshot => {
            handle_timeline_compare_and_save_action(action, core, optional)
        }
        _ => handle_experiment_button_action(action, core, optional, ser, campaign),
    }
}

fn handle_timeline_compare_and_save_action(
    action: &UiButtonAction,
    core: &mut UiCoreState,
    optional: &mut UiOptionalState,
) -> bool {
    match action {
        UiButtonAction::TimelineSaveSelectedToDisk => {
            if let Some(ref tl) = optional.timeline {
                if let Some(id) = tl.effective_selected_id() {
                    match tl.save_snapshot_to_disk(id, std::path::Path::new("saves")) {
                        Ok(path) => {
                            core.toast.message =
                                format!("💾 Saved Snapshot #{id} → {}", path.display());
                        }
                        Err(e) => {
                            core.toast.message = format!("❌ Snapshot Save Failed: {e}");
                        }
                    }
                } else {
                    core.toast.message = "⚠️ No snapshot selected to save!".to_string();
                }
                core.toast.timer = 3.5;
            }
            true
        }
        UiButtonAction::TimelineCycleCompareA(delta) => {
            if let Some(ref mut tl) = optional.timeline {
                if let Some(id) = tl.cycle_compare_slot(false, isize::from(*delta)) {
                    core.toast.message = format!("⚖️ Compare Slot [A] = Snapshot #{id}");
                } else {
                    core.toast.message = "⚠️ Capture snapshots first to compare.".to_string();
                }
                core.toast.timer = 2.0;
            }
            true
        }
        UiButtonAction::TimelineCycleCompareB(delta) => {
            if let Some(ref mut tl) = optional.timeline {
                if let Some(id) = tl.cycle_compare_slot(true, isize::from(*delta)) {
                    core.toast.message = format!("⚖️ Compare Slot [B] = Snapshot #{id}");
                } else {
                    core.toast.message = "⚠️ Capture snapshots first to compare.".to_string();
                }
                core.toast.timer = 2.0;
            }
            true
        }
        UiButtonAction::TimelineCompareRootLatest => {
            if let Some(ref mut tl) = optional.timeline {
                if tl.nodes.len() < 2 {
                    core.toast.message =
                        "⚠️ Capture at least 2 snapshots before comparing!".to_string();
                } else if let (Some(a), Some(b)) = (tl.nodes.first(), tl.nodes.last()) {
                    let (a_id, a_branch, b_id, b_branch) =
                        (a.id, a.branch_name.clone(), b.id, b.branch_name.clone());
                    tl.compare_node_a = Some(a_id);
                    tl.compare_node_b = Some(b_id);
                    core.toast.message = format!(
                        "⚖️ Comparing [A] #{a_id} ({a_branch}) vs [B] #{b_id} ({b_branch}) — see purple panel"
                    );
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
        _ => false,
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
            if let Some(ref mut exp) = optional.experiment_editor {
                exp.is_open = false;
            }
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
        _ => handle_galaxy_map_button_action(action, core, optional, ser, campaign),
    }
}

fn handle_galaxy_map_button_action(
    action: &UiButtonAction,
    core: &mut UiCoreState,
    optional: &mut UiOptionalState,
    ser: &mut UiSerializationWriters,
    campaign: &mut UiCampaignParams,
) -> bool {
    match action {
        UiButtonAction::ToggleGalaxyMapPanel => {
            if let Some(ref mut gm) = optional.galaxy_map {
                gm.is_open = !gm.is_open;
                core.toast.message = if gm.is_open {
                    "🌌 Star-Hopping Campaign Map Opened [Shift-J]".to_string()
                } else {
                    "🌌 Star-Hopping Campaign Map Closed [Shift-J]".to_string()
                };
                core.toast.timer = 2.5;
            }
            enforce_modal_exclusion_for_action(action, core, optional, campaign);
            true
        }
        UiButtonAction::GalaxyMapCycleTarget(delta) => {
            if let Some(ref mut gm) = optional.galaxy_map
                && let Some(node) = gm.cycle_target(isize::from(*delta))
            {
                core.toast.message =
                    format!("🎯 Destination: {} [{}]", node.name, node.status.badge());
                core.toast.timer = 2.0;
            }
            true
        }
        UiButtonAction::GalaxyMapCycleProfile => {
            if let Some(ref mut gm) = optional.galaxy_map {
                gm.selected_profile = gm.selected_profile.cycle();
                core.toast.message = format!("🛸 Ship Class: {}", gm.selected_profile.label());
                core.toast.timer = 2.0;
            }
            true
        }
        UiButtonAction::GalaxyMapBumpShielding => {
            if let Some(ref mut gm) = optional.galaxy_map {
                gm.shielding_level = if gm.shielding_level < 0.50 {
                    0.65
                } else if gm.shielding_level < 0.80 {
                    0.95
                } else {
                    0.35
                };
                core.toast.message = format!(
                    "🛡️ Expedition Shielding: {:.0}%",
                    gm.shielding_level * 100.0
                );
                core.toast.timer = 2.0;
            }
            true
        }
        UiButtonAction::GalaxyMapLaunchExpedition => {
            if let Some(ref mut w) = ser.launch_galaxy_expedition_events {
                w.write(crate::simulation::campaign::LaunchGalaxyExpeditionEvent::default());
            }
            true
        }
        UiButtonAction::AdvanceAstrobiologyMission => {
            if let (Some(ent), Some(w)) = (
                core.player_state.selected_entity,
                ser.advance_astrobio_events.as_mut(),
            ) {
                w.write(
                    crate::simulation::biology::AdvanceAstrobiologyMissionEvent {
                        world_entity: ent,
                    },
                );
            }
            true
        }
        _ => handle_qol_and_tutorial_button_action(action, core, optional, campaign),
    }
}

fn handle_qol_and_tutorial_button_action(
    action: &UiButtonAction,
    core: &mut UiCoreState,
    optional: &mut UiOptionalState,
    campaign: &mut UiCampaignParams,
) -> bool {
    match action {
        UiButtonAction::ToggleTutorialBanner => {
            if let Some(ref mut tut) = campaign.tutorial {
                if tut.is_open && !tut.dismissed {
                    tut.is_open = false;
                    tut.dismissed = true;
                    core.toast.message = "🎓 Guided Science Missions Dismissed".to_string();
                } else {
                    tut.is_open = true;
                    tut.dismissed = false;
                    core.toast.message =
                        format!("🎓 Guided Mission: {}", tut.active_mission.title());
                }
                core.toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::TutorialNextMission => {
            if let Some(ref mut tut) = campaign.tutorial {
                tut.active_mission = tut.active_mission.cycle();
                tut.step_index = 0;
                tut.is_open = true;
                tut.dismissed = false;
                core.toast.message = format!("🎓 Next Mission: {}", tut.active_mission.title());
                core.toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::CycleBodyFilterGroup => {
            if let Some(ref mut bf) = campaign.body_filters {
                bf.active_filter = bf.active_filter.cycle();
                core.toast.message = format!("🔍 Body Filter: {}", bf.active_filter.label());
                core.toast.timer = 2.0;
            }
            true
        }
        UiButtonAction::CycleKeymapProfile => {
            if let Some(ref mut bm) = campaign.camera_bookmarks {
                bm.keymap_profile = bm.keymap_profile.cycle();
                core.toast.message = format!(
                    "⌨️ Keymap Profile: {} (Ctrl+1..9 save / Alt+1..9 recall / Alt+←→ history)",
                    bm.keymap_profile.label()
                );
                core.toast.timer = 3.5;
            }
            true
        }
        UiButtonAction::ToggleAutoQualityGovernor => {
            if let Some(ref mut bench) = campaign.benchmark {
                bench.auto_quality_enabled = !bench.auto_quality_enabled;
                core.toast.message = if bench.auto_quality_enabled {
                    format!(
                        "⚡ Auto-Quality Governor ON (Target: {} | Tier: {})",
                        bench.frame_budget_target.label(),
                        bench.active_quality_tier.label()
                    )
                } else {
                    "⚡ Auto-Quality Governor OFF (Manual Quality)".to_string()
                };
                core.toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::CapturePublicationFrame => {
            if let Some(ref mut w) = campaign.capture_events {
                w.write(crate::rendering::capture::TriggerPublicationCaptureEvent::default());
            }
            true
        }
        UiButtonAction::TogglePublicationScaleBar => {
            if let Some(ref mut cap) = campaign.capture_settings {
                let next_visible = !cap.show_scale_bar;
                cap.show_scale_bar = next_visible;
                cap.show_epoch_timestamp = next_visible;
                cap.show_seed_badge = next_visible;
                core.toast.message = if next_visible {
                    format!("📏 Scale Bar Visible ({})", cap.scale_unit.label())
                } else {
                    "📏 Scale Bar Overlay Hidden".to_string()
                };
                core.toast.timer = 2.0;
            }
            true
        }
        UiButtonAction::ResetWindowLayout => {
            if let Some(ref mut wd) = campaign.window_drag {
                wd.reset_all_requested = true;
            }
            core.toast.message = "↺ Reset all floating windows to default positions".to_string();
            core.toast.timer = 2.0;
            true
        }
        UiButtonAction::ExitActiveTool => {
            if let Some(exited) = crate::game::ui::active_tool_banner::disarm_active_sandbox_tool(
                campaign.surface_laser.as_deref_mut(),
                campaign.surface_painter_panel.as_deref_mut(),
                Some(&mut core.player_state),
                optional.slingshot.as_deref_mut(),
                Some(&mut core.builder_state),
                campaign.orbit_shaper.as_deref_mut(),
            ) {
                core.toast.message = format!("✓ Exited {exited}");
                core.toast.timer = 2.0;
            }
            true
        }
        _ => handle_crash_viewer_button_action(action, core, optional, campaign),
    }
}

fn handle_neighborhood_button_action(
    action: &UiButtonAction,
    core: &mut UiCoreState,
    campaign: &mut UiCampaignParams,
) -> bool {
    match action {
        UiButtonAction::ToggleNeighborhoodPanel => {
            if let Some(ref mut p) = campaign.neighborhood_panel {
                p.is_open = !p.is_open;
            }
        }
        UiButtonAction::TriggerNeighborSupernova => {
            if let Some(ref mut n) = campaign.neighborhood {
                core.toast.message =
                    match crate::game::ui::neighborhood_panel::force_nearest_progenitor_supernova(n)
                    {
                        Some(name) => format!("🌠 {name} is collapsing — unpause to watch!"),
                        None => "🌠 No massive progenitors remain in the neighborhood".to_string(),
                    };
                core.toast.timer = 3.0;
            }
        }
        UiButtonAction::ToggleGravityWellOverlay => {
            if let Some(ref mut gw) = campaign.gravity_well {
                gw.enabled = !gw.enabled;
                core.toast.message = if gw.enabled {
                    "🕸️ Spacetime Gravity-Well Grid: ON".to_string()
                } else {
                    "🕸️ Spacetime Gravity-Well Grid: OFF".to_string()
                };
                core.toast.timer = 2.5;
            }
        }
        UiButtonAction::TogglePhysicsVectorsOverlay => {
            if let Some(ref mut pv) = campaign.physics_vectors {
                if !pv.enabled {
                    pv.enabled = true;
                    pv.selected_only = false;
                    core.toast.message =
                        "➡️ 3D Physics Vectors: ALL BODIES (Vel Cyan | Grav Orange | Spin Gold)"
                            .to_string();
                } else if !pv.selected_only {
                    pv.selected_only = true;
                    core.toast.message = "➡️ 3D Physics Vectors: SELECTED BODY ONLY".to_string();
                } else {
                    pv.enabled = false;
                    pv.selected_only = false;
                    core.toast.message = "➡️ 3D Physics Vectors: OFF".to_string();
                }
                core.toast.timer = 2.8;
            }
        }
        UiButtonAction::ToggleSurfaceLaser => {
            if let Some(ref mut laser) = campaign.surface_laser {
                if !laser.active {
                    if let Some(ref mut undo) = campaign.undo_history {
                        undo.request_system_checkpoint("Surface Heating Laser");
                    }
                    laser.active = true;
                    laser.cooling_mode = false;
                    core.toast.message =
                        "🔦 Surface Laser: 🔥 HEATING BEAM ACTIVE on selected world".to_string();
                } else if !laser.cooling_mode {
                    laser.cooling_mode = true;
                    core.toast.message =
                        "🔦 Surface Laser: ❄️ COOLING BEAM ACTIVE on selected world".to_string();
                } else {
                    laser.active = false;
                    laser.cooling_mode = false;
                    core.toast.message = "🔦 Surface Laser: OFF".to_string();
                }
                core.toast.timer = 2.8;
            }
        }
        UiButtonAction::FragmentSelectedBody => {
            if let Some(target) = core.player_state.selected_entity {
                if let Some(ref mut undo) = campaign.undo_history {
                    undo.request_system_checkpoint("Detonate Body");
                }
                if let Some(ref mut w) = campaign.fragment_events {
                    w.write(crate::simulation::accretion::FragmentBodyEvent {
                        target,
                        fragment_count: 10,
                        ejection_speed_factor: 0.85,
                    });
                }
            } else {
                core.toast.message = "💥 Select a planet or moon to detonate".to_string();
                core.toast.timer = 2.5;
            }
        }
        UiButtonAction::SandboxUndo => {
            if let Some(ref mut w) = campaign.undo_events {
                w.write(crate::simulation::undo_history::SandboxUndoEvent);
            }
        }
        UiButtonAction::SandboxRedo => {
            if let Some(ref mut w) = campaign.redo_events {
                w.write(crate::simulation::undo_history::SandboxRedoEvent);
            }
        }
        UiButtonAction::ToggleOrbitShaperHandles => {
            if let Some(ref mut shaper) = campaign.orbit_shaper {
                shaper.show_handles = !shaper.show_handles;
                core.toast.message = if shaper.show_handles {
                    "🛸 Orbit Handles: ON (Green = Periapsis q | Magenta = Apoapsis Q)".to_string()
                } else {
                    "🛸 Orbit Handles: OFF".to_string()
                };
                core.toast.timer = 2.8;
            }
        }
        UiButtonAction::CycleSurfacePaintBrush => {
            if let Some(ref mut brush) = campaign.surface_brush {
                brush.active_brush = brush.active_brush.cycle();
                core.toast.message = format!("🖌️ Surface Brush: {}", brush.active_brush.label());
                core.toast.timer = 2.4;
            }
        }
        UiButtonAction::ApplySurfacePaintBrush | UiButtonAction::ToggleSurfacePainterPanel => {
            if let Some(ref mut painter) = campaign.surface_painter_panel {
                painter.is_open = !painter.is_open;
                core.toast.message = if painter.is_open {
                    "🎨 Surface Painter Studio OPEN — click & drag on the 32×16 planet map to sculpt!"
                        .to_string()
                } else {
                    "🎨 Surface Painter Studio closed".to_string()
                };
                core.toast.timer = 2.8;
            }
        }
        _ => return false,
    }
    true
}

fn handle_catalog_button_action(
    action: &UiButtonAction,
    core: &mut UiCoreState,
    campaign: &mut UiCampaignParams,
) -> bool {
    match action {
        UiButtonAction::ToggleCatalogPanel => {
            if let Some(ref mut p) = campaign.catalog_panel {
                p.is_open = !p.is_open;
            }
        }
        UiButtonAction::CatalogCycleCategory => {
            if let Some(ref mut p) = campaign.catalog_panel {
                p.cycle_category();
            }
        }
        UiButtonAction::CatalogNextObject => {
            if let Some(ref mut p) = campaign.catalog_panel {
                p.next_object();
            }
        }
        UiButtonAction::CatalogCycleSpawnMode => {
            if let Some(ref mut p) = campaign.catalog_panel {
                p.spawn_mode = p.spawn_mode.cycle();
                core.toast.message = format!("🎯 Catalog Spawn Mode: {}", p.spawn_mode.label());
                core.toast.timer = 2.4;
            }
        }
        UiButtonAction::CatalogSpawnSelected => {
            if let (Some(p), Some(w)) = (
                campaign.catalog_panel.as_deref(),
                campaign.spawn_catalog_events.as_mut(),
            ) && let Some(spec) = p.selected_object()
            {
                if let Some(ref mut undo) = campaign.undo_history {
                    undo.request_system_checkpoint(format!("Spawn {}", spec.name));
                }
                w.write(crate::simulation::scenarios::SpawnCatalogObjectEvent {
                    object_id: spec.id.to_string(),
                    orbit_au: None,
                    spawn_mode: p.spawn_mode,
                });
            }
        }
        UiButtonAction::CatalogPinComparison => {
            if let Some(ref mut p) = campaign.catalog_panel
                && let Some(name) = p.pin_selected_to_comparison()
            {
                core.toast.message = format!("📏 Pinned {name} to 1:1 Scale Chart");
                core.toast.timer = 2.2;
            }
        }
        UiButtonAction::CatalogClearComparison => {
            if let Some(ref mut p) = campaign.catalog_panel {
                p.comparison_ids.clear();
            }
        }
        UiButtonAction::ToggleLiveSlidersPanel => {
            if let Some(ref mut p) = campaign.live_sliders_panel {
                p.is_open = !p.is_open;
            }
        }
        UiButtonAction::CycleSolarAlmanacDate => {
            if let Some(ref mut almanac) = campaign.solar_almanac {
                almanac.is_open = !almanac.is_open;
            }
        }
        UiButtonAction::ToggleConstellationsOverlay => {
            if let Some(ref mut c) = campaign.constellations {
                c.enabled = !c.enabled;
                core.toast.message = if c.enabled {
                    "✨ Constellation Lines & 63 Bright Stars: ON (12 Constellations)".to_string()
                } else {
                    "✨ Constellation Lines: OFF".to_string()
                };
                core.toast.timer = 2.8;
            }
        }
        _ => return false,
    }
    true
}

fn handle_crash_viewer_button_action(
    action: &UiButtonAction,
    core: &mut UiCoreState,
    optional: &mut UiOptionalState,
    campaign: &mut UiCampaignParams,
) -> bool {
    if handle_neighborhood_button_action(action, core, campaign)
        || handle_catalog_button_action(action, core, campaign)
    {
        return true;
    }
    match action {
        UiButtonAction::ToggleCrashViewerPanel => {
            if let Some(ref mut cv) = campaign.crash_viewer {
                cv.is_open = !cv.is_open;
                if cv.is_open {
                    let dir = crate::utils::app_paths::crash_reports_dir();
                    cv.refresh_from_dir(&dir);
                }
                core.toast.message = if cv.is_open {
                    format!(
                        "🩺 Crash-Report Viewer Opened ({} bundle(s))",
                        cv.reports.len()
                    )
                } else {
                    "🩺 Crash-Report Viewer Closed".to_string()
                };
                core.toast.timer = 2.5;
            }
            enforce_modal_exclusion_for_action(action, core, optional, campaign);
            true
        }
        UiButtonAction::CrashViewerRefresh => {
            if let Some(ref mut cv) = campaign.crash_viewer {
                let dir = crate::utils::app_paths::crash_reports_dir();
                cv.refresh_from_dir(&dir);
                core.toast.message =
                    format!("🔄 Scanned crash_reports/: {} report(s)", cv.reports.len());
                core.toast.timer = 2.0;
            }
            true
        }
        UiButtonAction::CrashViewerCycle(delta) => {
            if let Some(ref mut cv) = campaign.crash_viewer {
                cv.cycle_selected(isize::from(*delta));
                core.toast.message = format!(
                    "🩺 Viewing Crash Report {}/{}",
                    cv.selected_index.saturating_add(1).min(cv.reports.len()),
                    cv.reports.len()
                );
                core.toast.timer = 1.8;
            }
            true
        }
        UiButtonAction::ToggleSafeMode => {
            if let Some(ref mut cv) = campaign.crash_viewer {
                cv.safe_mode_active = !cv.safe_mode_active;
                crate::utils::crash_report::set_crash_safe_mode_flag(cv.safe_mode_active);
                if cv.safe_mode_active {
                    core.time_warp.is_paused = true;
                    core.toast.message =
                        "🛡️ Safe Mode Enabled (Paused — relaunch with --safe-mode for CPU fallback)"
                            .to_string();
                } else {
                    core.toast.message = "🛡️ Safe Mode Disabled (Standard Mode)".to_string();
                }
                core.toast.timer = 3.0;
            }
            true
        }
        UiButtonAction::CycleProbeMissionPreset => {
            if let Some(ref mut planner) = campaign.probe_planner {
                planner.default_survey_target = planner.default_survey_target.cycle();
                core.toast.message = format!(
                    "🛰️ Probe Mission Plan Preset: {}",
                    planner.default_survey_target.label()
                );
                core.toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::ExportProbeMissionReport => {
            if let Some(ref mut w) = campaign.export_mission_events {
                w.write(crate::simulation::probes::ExportProbeMissionReportEvent {
                    probe_entity: core
                        .player_state
                        .selected_entity
                        .unwrap_or(bevy::prelude::Entity::PLACEHOLDER),
                    output_dir_override: None,
                });
            }
            true
        }
        UiButtonAction::ToggleSettingsPanel => {
            if let Some(ref mut ds) = campaign.display_settings {
                ds.is_open = !ds.is_open;
                core.toast.message = if ds.is_open {
                    "⚙️ Settings & Display Units Opened".to_string()
                } else {
                    "⚙️ Settings Closed".to_string()
                };
                core.toast.timer = 2.0;
            }
            true
        }
        UiButtonAction::CycleTemperatureUnit => {
            if let Some(ref mut ds) = campaign.display_settings {
                ds.temperature_unit = ds.temperature_unit.cycle();
                crate::game::ui::settings_panel::set_active_temperature_unit(ds.temperature_unit);
                core.toast.message =
                    format!("🌡️ Temperature Unit: {}", ds.temperature_unit.label());
                core.toast.timer = 2.2;
            }
            true
        }
        UiButtonAction::CycleDistanceUnit => {
            if let Some(ref mut cap) = campaign.capture_settings {
                cap.scale_unit = cap.scale_unit.cycle();
                cap.show_scale_bar = true;
                cap.show_epoch_timestamp = true;
                cap.show_seed_badge = true;
                core.toast.message = format!("📏 Scale Bar Units: {}", cap.scale_unit.label());
                core.toast.timer = 2.2;
            }
            true
        }
        UiButtonAction::CycleSpacecraftFailureMode => {
            if let Some(ref mut cfg) = campaign.failure_settings {
                cfg.mode = cfg.mode.cycle();
                core.toast.message = format!("🛠️ Probe Wear Mode: {}", cfg.mode.label());
                core.toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::RunScientificValidationSuite => {
            if let Some(ref mut w) = campaign.validation_events {
                w.write(crate::simulation::validation::RunScientificValidationEvent::default());
            }
            true
        }
        _ => false,
    }
}
