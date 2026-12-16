//! Bevy ECS systems for Milestone 19: Snapshot Capture, Rewind/Branch Forking & Causal Tracking.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::game::ui::NotificationToast;
use crate::simulation::accretion::events::{
    AccretionMergeEvent, MoonFormationEvent, RocheDisruptionEvent,
};
use crate::simulation::atmosphere_escape::AtmosphericStrippedEvent;
use crate::simulation::biology::{CivilizationMilestoneEvent, ColonyFoundedEvent};
use crate::simulation::components::{CelestialBody, SupernovaEvent};
use crate::simulation::events::{CosmicEventResolvedEvent, CosmicEventStartedEvent};
use crate::simulation::relativity::GravitationalWaveMergerEvent;
use crate::simulation::resources::{DiskParameters, SimTime, SimulationConfig, TimeWarp};
use crate::simulation::scenarios::{ActiveScenarioState, LoadScenarioEvent};
use crate::simulation::serialization::{
    BodySerializeQuery, ImportSystemSeedJsonEvent, Phase5SerializeQueries, build_campaign_save,
    build_progression_save, build_system_save_data, collect_bodies_save, collect_entity_name_map,
    collect_probes_save, collect_standalone_alfven_save, encode_system_seed_json,
};

use super::types::*;

/// Captures live system snapshots into [`TimelineBranchTree`] upon [`CaptureTimelineSnapshotEvent`]
/// or periodic auto-snapshot intervals.
#[allow(
    clippy::too_many_arguments,
    reason = "Snapshot capture reads simulation resources and serialization queries"
)]
pub fn handle_capture_timeline_snapshot_system(
    mut events: MessageReader<CaptureTimelineSnapshotEvent>,
    mut tree: ResMut<TimelineBranchTree>,
    mut causal: ResMut<CausalEventGraph>,
    sim_time: Res<SimTime>,
    time_warp: Res<TimeWarp>,
    disk_params: Res<DiskParameters>,
    config: Res<SimulationConfig>,
    theia_state: Option<Res<crate::simulation::accretion::TheiaImpactState>>,
    lhb_state: Option<Res<crate::game::phases::LateHeavyBombardmentState>>,
    scenario_state: Option<Res<ActiveScenarioState>>,
    mut toast: Option<ResMut<NotificationToast>>,
    bodies_query: BodySerializeQuery,
    phase5_queries: Phase5SerializeQueries,
) {
    let mut requested_label: Option<String> = None;
    let mut manual_trigger = false;
    for ev in events.read() {
        manual_trigger = true;
        requested_label.clone_from(&ev.label);
    }

    let auto_due = tree.auto_snapshot_interval_yr > 0.0
        && !time_warp.is_paused
        && (sim_time.elapsed_years - tree.last_auto_snapshot_yr).abs()
            >= tree.auto_snapshot_interval_yr;

    if !manual_trigger && !auto_due {
        return;
    }

    let entity_to_name = collect_entity_name_map(&bodies_query);
    let (bodies, biosphere_evolution) =
        collect_bodies_save(&bodies_query, &entity_to_name, &phase5_queries.bodies_extra);
    let probes = collect_probes_save(&phase5_queries.probes);
    let alfven_waves =
        collect_standalone_alfven_save(&entity_to_name, &phase5_queries.alfven_waves);
    let mut save_data = build_system_save_data(
        &sim_time,
        &time_warp,
        &disk_params,
        &config,
        theia_state.as_deref(),
        lhb_state.as_deref(),
        scenario_state.as_deref(),
        bodies,
        probes,
        alfven_waves,
    );
    save_data.biosphere_evolution = biosphere_evolution;
    save_data.progression = build_progression_save(&phase5_queries);
    save_data.campaign_state = build_campaign_save(&phase5_queries);
    save_data.interstellar_lineage = phase5_queries.progression.5.as_deref().cloned();
    if let Some(scen) = scenario_state.as_deref() {
        save_data.run_metadata.scenario_id = scen.current_preset.save_slot_slug().to_string();
    }

    let label = requested_label.unwrap_or_else(|| {
        if manual_trigger {
            format!("Snapshot @ {:.1} yr", sim_time.elapsed_years)
        } else {
            format!("Auto @ {:.1} yr", sim_time.elapsed_years)
        }
    });
    let body_count = save_data.bodies.len();
    let node_id = tree.push_snapshot(label.clone(), save_data);
    tree.last_auto_snapshot_yr = sim_time.elapsed_years;

    if manual_trigger {
        causal.record_event(
            sim_time.elapsed_years,
            &tree.active_branch,
            CausalEventCategory::TimelineBranch,
            format!("Captured Snapshot #{node_id}"),
            format!("{label} ({body_count} bodies)"),
            String::new(),
            None,
        );
        if let Some(ref mut t) = toast {
            t.message = format!(
                "📸 Timeline Snapshot #{node_id} saved [{} @ {:.1} yr | {body_count} bodies]",
                tree.active_branch, sim_time.elapsed_years
            );
            t.timer = 3.5;
        }
    }
}

/// Rewinds the live simulation to a chosen [`SnapshotNode`] and optionally forks a new branch.
pub fn handle_rewind_timeline_snapshot_system(
    mut events: MessageReader<RewindToTimelineSnapshotEvent>,
    mut tree: ResMut<TimelineBranchTree>,
    mut causal: ResMut<CausalEventGraph>,
    mut import_writer: MessageWriter<ImportSystemSeedJsonEvent>,
    mut toast: Option<ResMut<NotificationToast>>,
) {
    let Some(req) = events.read().last().cloned() else {
        return;
    };

    let Some(node) = tree.get_node(req.node_id).cloned() else {
        if let Some(ref mut t) = toast {
            t.message = format!("⚠️ Timeline Snapshot #{} not found", req.node_id);
            t.timer = 3.0;
        }
        return;
    };

    // Pause cleanly at the rewound snapshot and cap extreme warp multipliers so rewinding
    // never blasts forward at 1M speed past the target moment.
    let mut restore_save = node.save_data.clone();
    restore_save.time_warp.is_paused = true;
    restore_save.time_warp.is_reversed = false;
    restore_save.time_warp.multiplier = restore_save.time_warp.multiplier.min(1.0);

    let payload = match encode_system_seed_json(&restore_save) {
        Ok(json) => json,
        Err(e) => {
            warn!("Failed to encode timeline snapshot #{}: {e}", node.id);
            return;
        }
    };

    tree.active_node_id = Some(node.id);
    tree.selected_node_id = Some(node.id);
    tree.last_auto_snapshot_yr = node.epoch_yr;
    if req.fork_new_branch {
        let forked_branch = tree.allocate_fork_branch_name();
        tree.active_branch.clone_from(&forked_branch);
        tree.compare_node_a = Some(node.id);
        causal.record_event(
            node.epoch_yr,
            &forked_branch,
            CausalEventCategory::TimelineBranch,
            format!("Forked {forked_branch} from Snapshot #{}", node.id),
            format!(
                "Diverged at {:.1} yr from {}",
                node.epoch_yr, node.branch_name
            ),
            String::new(),
            None,
        );
        if let Some(ref mut t) = toast {
            t.message = format!(
                "🌿 Forked '{}' from Snapshot #{} ({:.1} yr — Paused; press Space to run)",
                forked_branch, node.id, node.epoch_yr
            );
            t.timer = 4.5;
        }
    } else {
        tree.active_branch.clone_from(&node.branch_name);
        if let Some(ref mut t) = toast {
            t.message = format!(
                "⏪ Rewound to Snapshot #{} [{} @ {:.1} yr — Paused; press Space to resume]",
                node.id, node.branch_name, node.epoch_yr
            );
            t.timer = 4.0;
        }
    }

    import_writer.write(ImportSystemSeedJsonEvent { payload });
}

/// Bundled optional event readers for causal history tracking.
#[derive(SystemParam)]
pub struct CausalEventReaders<'w, 's> {
    pub merge: Option<MessageReader<'w, 's, AccretionMergeEvent>>,
    pub moon: Option<MessageReader<'w, 's, MoonFormationEvent>>,
    pub roche: Option<MessageReader<'w, 's, RocheDisruptionEvent>>,
    pub stripped: Option<MessageReader<'w, 's, AtmosphericStrippedEvent>>,
    pub supernova: Option<MessageReader<'w, 's, SupernovaEvent>>,
    pub gw_merger: Option<MessageReader<'w, 's, GravitationalWaveMergerEvent>>,
    pub civ_milestone: Option<MessageReader<'w, 's, CivilizationMilestoneEvent>>,
    pub colony: Option<MessageReader<'w, 's, ColonyFoundedEvent>>,
    pub crisis_start: Option<MessageReader<'w, 's, CosmicEventStartedEvent>>,
    pub crisis_end: Option<MessageReader<'w, 's, CosmicEventResolvedEvent>>,
}

/// Records major astrophysical, geological, crisis, and civilization events into [`CausalEventGraph`].
pub fn record_causal_history_events_system(
    mut readers: CausalEventReaders,
    mut causal: ResMut<CausalEventGraph>,
    tree: Res<TimelineBranchTree>,
    sim_time: Res<SimTime>,
    bodies: Query<&CelestialBody>,
) {
    let ts = sim_time.elapsed_years;
    let branch = tree.active_branch.as_str();

    if let Some(ref mut r) = readers.merge {
        for ev in r.read() {
            let p_name = bodies
                .get(ev.primary_entity)
                .map_or_else(|_| "Primary".to_string(), |b| b.name.clone());
            let s_name = bodies.get(ev.secondary_entity).ok().map(|b| b.name.clone());
            causal.record_event(
                ts,
                branch,
                CausalEventCategory::Impact,
                format!("Giant Impact / Merger on {p_name}"),
                format!(
                    "Merged mass {:.4} M☉ (ΔE={:.2e})",
                    ev.merged_mass, ev.energy_released
                ),
                p_name,
                s_name,
            );
        }
    }
    if let Some(ref mut r) = readers.moon {
        for ev in r.read() {
            let parent = bodies
                .get(ev.parent_entity)
                .map_or_else(|_| "Parent World".to_string(), |b| b.name.clone());
            let moon = bodies.get(ev.moon_entity).ok().map(|b| b.name.clone());
            causal.record_event(
                ts,
                branch,
                CausalEventCategory::MoonFormation,
                format!("Moon coalesced around {parent}"),
                format!(
                    "Orbit {:.4} AU, period {:.2} yr",
                    ev.orbital_radius_au, ev.orbital_period_years
                ),
                parent,
                moon,
            );
        }
    }
    if let Some(ref mut r) = readers.roche {
        for ev in r.read() {
            let primary = bodies
                .get(ev.primary_entity)
                .map_or_else(|_| "Host".to_string(), |b| b.name.clone());
            let disrupted = bodies.get(ev.disrupted_entity).ok().map(|b| b.name.clone());
            causal.record_event(
                ts,
                branch,
                CausalEventCategory::RocheDisruption,
                format!("Roche tidal disruption around {primary}"),
                format!("Formed {:.3} M⊕ ring", ev.ring_mass_earth),
                primary,
                disrupted,
            );
        }
    }
    if let Some(ref mut r) = readers.stripped {
        for ev in r.read() {
            causal.record_event(
                ev.time_yr.max(ts),
                branch,
                CausalEventCategory::AtmosphereStripped,
                format!("Atmosphere stripped on {}", ev.name),
                format!("Remaining core {:.3} M⊕", ev.remaining_mass_earth),
                ev.name.clone(),
                None,
            );
        }
    }
    if let Some(ref mut r) = readers.supernova {
        for ev in r.read() {
            causal.record_event(
                ts,
                branch,
                CausalEventCategory::StellarEvolution,
                format!("Supernova detonation: {}", ev.star_name),
                format!(
                    "Remnant {:.2} M☉ ({:?}), shock {:.0} km/s",
                    ev.remnant_mass_solar, ev.remnant_type, ev.shockwave_velocity_km_s
                ),
                ev.star_name.clone(),
                None,
            );
        }
    }
    if let Some(ref mut r) = readers.gw_merger {
        for ev in r.read() {
            let name = bodies
                .get(ev.merged_entity)
                .map_or_else(|_| "Compact Binary".to_string(), |b| b.name.clone());
            causal.record_event(
                ts,
                branch,
                CausalEventCategory::RelativisticMerger,
                format!("Relativistic GW Merger ({:?})", ev.merger_kind),
                format!(
                    "Remnant {:.2} M☉, peak {:.0} Hz, ΔE_GW={:.3} M☉c²",
                    ev.remnant_mass_solar, ev.peak_gw_frequency_hz, ev.radiated_gw_mass_solar
                ),
                name,
                None,
            );
        }
    }
    record_civilization_and_crisis_causes(&mut readers, &mut causal, ts, branch, &bodies);
}

fn record_civilization_and_crisis_causes(
    readers: &mut CausalEventReaders,
    causal: &mut CausalEventGraph,
    ts: f64,
    branch: &str,
    bodies: &Query<&CelestialBody>,
) {
    if let Some(ref mut r) = readers.civ_milestone {
        for ev in r.read() {
            let title = if ev.collapsed {
                format!("Civilization collapsed on {}", ev.world_name)
            } else {
                format!("{} reached K{:.2}", ev.world_name, ev.kardashev_level)
            };
            causal.record_event(
                ts,
                branch,
                CausalEventCategory::Civilization,
                title,
                format!("Era: {}", ev.era.short_badge()),
                ev.world_name.clone(),
                None,
            );
        }
    }
    if let Some(ref mut r) = readers.colony {
        for ev in r.read() {
            causal.record_event(
                ts,
                branch,
                CausalEventCategory::ColonyFounded,
                format!("{} colonized {}", ev.origin_name, ev.colony_name),
                "Off-world settlement established".to_string(),
                ev.colony_name.clone(),
                Some(ev.origin_name.clone()),
            );
        }
    }
    if let Some(ref mut r) = readers.crisis_start {
        for ev in r.read() {
            let target = ev
                .target_entity
                .and_then(|e| bodies.get(e).ok())
                .map_or_else(|| "System".to_string(), |b| b.name.clone());
            causal.record_event(
                ts,
                branch,
                CausalEventCategory::Crisis,
                format!("Crisis started: {:?}", ev.event_type),
                ev.description.clone(),
                target,
                None,
            );
        }
    }
    if let Some(ref mut r) = readers.crisis_end {
        for ev in r.read() {
            let target = ev
                .target_entity
                .and_then(|e| bodies.get(e).ok())
                .map_or_else(|| "System".to_string(), |b| b.name.clone());
            causal.record_event(
                ts,
                branch,
                CausalEventCategory::Crisis,
                format!("Crisis resolved ({:?}): {:?}", ev.outcome, ev.event_type),
                format!("Science reward: +{:.0}", ev.science_reward),
                target,
                None,
            );
        }
    }
}

/// Clears timeline branches and causal history when the user explicitly switches scenarios or loads a save file.
pub fn reset_timeline_on_scenario_load_system(
    mut load_events: MessageReader<LoadScenarioEvent>,
    mut load_save_events: Option<MessageReader<crate::simulation::serialization::LoadSystemEvent>>,
    mut tree: ResMut<TimelineBranchTree>,
    mut causal: ResMut<CausalEventGraph>,
) {
    let loaded_save = load_save_events
        .as_mut()
        .is_some_and(|reader| reader.read().next().is_some());
    if load_events.read().next().is_some() || loaded_save {
        tree.reset_for_new_scenario();
        causal.clear();
    }
}
