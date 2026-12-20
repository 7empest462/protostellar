//! Sandbox Undo / Redo Stack (`Cmd/Ctrl+Z`, `Cmd/Ctrl+Shift+Z`).
//!
//! Provides a lightweight 25-entry ring buffer capturing compact pre-action snapshots
//! before destructive sandbox operations (Surface Painter strokes, Detonate, Heating Laser,
//! Orbit Shaper drags, Live Slider drags, Catalog/Builder spawns).
//!
//! Surface Painter strokes are grouped per mouse-drag stroke and restored in-place on
//! [`PlanetarySurfaceGrid`] without respawning entities; full-system sandbox edits restore
//! cleanly through the existing [`ImportSystemSeedJsonEvent`] pipeline.

use std::collections::VecDeque;

use bevy::prelude::*;

use crate::game::ui::NotificationToast;
use crate::game::ui::command_palette::CommandPaletteState;
use crate::game::ui::title_screen::TitleScreenState;
use crate::simulation::components::CelestialBody;
use crate::simulation::geology::PlanetarySurfaceGrid;
use crate::simulation::resources::{DiskParameters, SimTime, SimulationConfig, TimeWarp};
use crate::simulation::scenarios::ActiveScenarioState;
use crate::simulation::serialization::{
    BodySerializeQuery, ImportSystemSeedJsonEvent, Phase5SerializeQueries, build_campaign_save,
    build_progression_save, build_system_save_data, collect_bodies_save, collect_entity_name_map,
    collect_probes_save, collect_standalone_alfven_save, encode_system_seed_json,
};

/// Maximum number of undo entries retained in the ring buffer.
pub const MAX_UNDO_ENTRIES: usize = 25;

/// Snapshot payload stored for one reversible sandbox action.
#[derive(Debug, Clone)]
pub enum SandboxUndoPayload {
    /// Instant in-place swap of a single world's [`PlanetarySurfaceGrid`].
    SurfaceGrid {
        body_name: String,
        before: Box<PlanetarySurfaceGrid>,
        after: Box<PlanetarySurfaceGrid>,
    },
    /// Full-system JSON snapshot captured before a destructive sandbox action.
    /// `after_json` is lazily captured on Undo so Redo restores the exact post-action state.
    SystemSnapshot {
        before_json: String,
        after_json: Option<String>,
    },
}

/// One labeled entry in the sandbox undo/redo history.
#[derive(Debug, Clone)]
pub struct SandboxUndoEntry {
    pub label: String,
    pub payload: SandboxUndoPayload,
}

/// In-progress Surface Painter mouse-drag stroke awaiting commit on release.
#[derive(Debug, Clone)]
pub struct ActivePaintStroke {
    pub body_name: String,
    pub label: String,
    pub before: Box<PlanetarySurfaceGrid>,
}

/// Event requesting a pre-action system snapshot checkpoint for the undo stack.
#[derive(Message, Debug, Clone)]
pub struct RecordSandboxUndoCheckpointEvent {
    pub label: String,
}

/// Event triggering one sandbox Undo (`Cmd/Ctrl+Z`).
#[derive(Message, Debug, Clone, Copy, Default)]
pub struct SandboxUndoEvent;

/// Event triggering one sandbox Redo (`Cmd/Ctrl+Shift+Z` / `Ctrl+Y`).
#[derive(Message, Debug, Clone, Copy, Default)]
pub struct SandboxRedoEvent;

/// Ring-buffered Undo / Redo history for destructive sandbox operations.
#[derive(Resource, Debug, Default, Clone)]
pub struct SandboxUndoHistory {
    undo_stack: VecDeque<SandboxUndoEntry>,
    redo_stack: Vec<SandboxUndoEntry>,
    /// Optional deferred checkpoint label queued by systems that only have `&mut SandboxUndoHistory`.
    pub pending_checkpoint_label: Option<String>,
    /// Active Surface Painter drag stroke (grouped per stroke, not per pixel).
    pub active_paint_stroke: Option<ActivePaintStroke>,
    /// Deferred in-place [`PlanetarySurfaceGrid`] restore applied by a disjoint follow-up system.
    pub pending_surface_grid_restore: Option<(String, Box<PlanetarySurfaceGrid>)>,
}

impl SandboxUndoHistory {
    /// Pushes a completed undo entry onto the ring buffer, evicting the oldest entry
    /// past [`MAX_UNDO_ENTRIES`] and clearing the redo stack.
    pub fn push_entry(&mut self, label: impl Into<String>, payload: SandboxUndoPayload) {
        if self.undo_stack.len() >= MAX_UNDO_ENTRIES {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(SandboxUndoEntry {
            label: label.into(),
            payload,
        });
        self.redo_stack.clear();
    }

    /// Queues a system-snapshot checkpoint to be captured on the next update tick.
    pub fn request_system_checkpoint(&mut self, label: impl Into<String>) {
        if self.pending_checkpoint_label.is_none() {
            self.pending_checkpoint_label = Some(label.into());
        }
    }

    /// Records the pre-stroke [`PlanetarySurfaceGrid`] when a Surface Painter drag begins.
    pub fn begin_paint_stroke(
        &mut self,
        body_name: impl Into<String>,
        label: impl Into<String>,
        before: &PlanetarySurfaceGrid,
    ) {
        if self.active_paint_stroke.is_none() {
            self.active_paint_stroke = Some(ActivePaintStroke {
                body_name: body_name.into(),
                label: label.into(),
                before: Box::new(before.clone()),
            });
        }
    }

    /// Commits an active Surface Painter drag stroke as a single undo entry.
    pub fn commit_paint_stroke(&mut self, after: &PlanetarySurfaceGrid) {
        if let Some(stroke) = self.active_paint_stroke.take() {
            self.push_entry(
                stroke.label,
                SandboxUndoPayload::SurfaceGrid {
                    body_name: stroke.body_name,
                    before: stroke.before,
                    after: Box::new(after.clone()),
                },
            );
        }
    }

    /// Records an instant single-step surface grid change (e.g., Sculpt Preset or Reset).
    pub fn push_surface_grid_edit(
        &mut self,
        body_name: impl Into<String>,
        label: impl Into<String>,
        before: &PlanetarySurfaceGrid,
        after: &PlanetarySurfaceGrid,
    ) {
        self.push_entry(
            label,
            SandboxUndoPayload::SurfaceGrid {
                body_name: body_name.into(),
                before: Box::new(before.clone()),
                after: Box::new(after.clone()),
            },
        );
    }

    /// Number of entries currently available to undo.
    #[must_use]
    pub fn undo_count(&self) -> usize {
        self.undo_stack.len()
    }

    /// Number of entries currently available to redo.
    #[must_use]
    pub fn redo_count(&self) -> usize {
        self.redo_stack.len()
    }

    /// Returns `true` if at least one undo entry is available.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Returns `true` if at least one redo entry is available.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Label of the next action that would be undone, if any.
    #[must_use]
    pub fn peek_undo_label(&self) -> Option<&str> {
        self.undo_stack.back().map(|e| e.label.as_str())
    }

    /// Label of the next action that would be redone, if any.
    #[must_use]
    pub fn peek_redo_label(&self) -> Option<&str> {
        self.redo_stack.last().map(|e| e.label.as_str())
    }

    /// Pops the top undo entry, invokes `on_undo` to capture post-state if needed,
    /// and pushes the entry onto the redo stack.
    pub fn pop_undo(&mut self) -> Option<SandboxUndoEntry> {
        self.undo_stack.pop_back()
    }

    /// Pushes an undone entry onto the redo stack.
    pub fn push_redo(&mut self, entry: SandboxUndoEntry) {
        if self.redo_stack.len() >= MAX_UNDO_ENTRIES {
            self.redo_stack.remove(0);
        }
        self.redo_stack.push(entry);
    }

    /// Pops the top redo entry.
    pub fn pop_redo(&mut self) -> Option<SandboxUndoEntry> {
        self.redo_stack.pop()
    }

    /// Pushes a redone entry back onto the undo stack without clearing redo.
    pub fn push_undo_restored(&mut self, entry: SandboxUndoEntry) {
        if self.undo_stack.len() >= MAX_UNDO_ENTRIES {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(entry);
    }

    /// Clears all undo/redo entries (e.g. on scenario switch).
    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.pending_checkpoint_label = None;
        self.active_paint_stroke = None;
        self.pending_surface_grid_restore = None;
    }
}

/// Captures the live simulation into a compact JSON string suitable for undo/redo restore.
#[allow(
    clippy::too_many_arguments,
    reason = "Reads core simulation resources and serialization queries to build a compact snapshot"
)]
fn capture_live_system_json(
    sim_time: &SimTime,
    time_warp: &TimeWarp,
    disk_params: &DiskParameters,
    config: &SimulationConfig,
    theia_state: Option<&crate::simulation::accretion::TheiaImpactState>,
    lhb_state: Option<&crate::game::phases::LateHeavyBombardmentState>,
    scenario_state: Option<&ActiveScenarioState>,
    bodies_query: &BodySerializeQuery,
    phase5_queries: &Phase5SerializeQueries,
) -> Option<String> {
    let entity_to_name = collect_entity_name_map(bodies_query);
    let (bodies, biosphere_evolution) =
        collect_bodies_save(bodies_query, &entity_to_name, &phase5_queries.bodies_extra);
    let probes = collect_probes_save(&phase5_queries.probes);
    let alfven_waves =
        collect_standalone_alfven_save(&entity_to_name, &phase5_queries.alfven_waves);
    let mut save_data = build_system_save_data(
        sim_time,
        time_warp,
        disk_params,
        config,
        theia_state,
        lhb_state,
        scenario_state,
        bodies,
        probes,
        alfven_waves,
    );
    save_data.biosphere_evolution = biosphere_evolution;
    save_data.progression = build_progression_save(phase5_queries);
    save_data.campaign_state = build_campaign_save(phase5_queries);
    save_data.interstellar_lineage = phase5_queries.progression.5.as_deref().cloned();
    if let Some(scen) = scenario_state {
        save_data.run_metadata.scenario_id = scen.current_preset.save_slot_slug().to_string();
    }
    encode_system_seed_json(&save_data).ok()
}

/// Handles `Cmd/Ctrl+Z` (Undo) and `Cmd/Ctrl+Shift+Z` / `Ctrl+Y` (Redo) keyboard shortcuts.
pub fn keyboard_sandbox_undo_redo_system(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    title_screen: Option<Res<TitleScreenState>>,
    palette: Option<Res<CommandPaletteState>>,
    focus: Option<Res<bevy::input_focus::InputFocus>>,
    text_inputs: Query<(), With<bevy::text::EditableText>>,
    mut undo_writer: MessageWriter<SandboxUndoEvent>,
    mut redo_writer: MessageWriter<SandboxRedoEvent>,
) {
    let Some(keys) = keys else {
        return;
    };
    if title_screen.is_some_and(|t| t.visible)
        || palette.is_some_and(|p| p.is_open)
        || crate::game::ui::is_text_input_focused(focus.as_deref(), &text_inputs)
    {
        return;
    }

    let mod_held = keys.any_pressed([
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
    ]);
    if !mod_held {
        return;
    }
    let shift_held = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);

    if keys.just_pressed(KeyCode::KeyZ) {
        if shift_held {
            redo_writer.write(SandboxRedoEvent);
        } else {
            undo_writer.write(SandboxUndoEvent);
        }
    } else if keys.just_pressed(KeyCode::KeyY) {
        redo_writer.write(SandboxRedoEvent);
    }
}

/// Captures system checkpoints requested via [`RecordSandboxUndoCheckpointEvent`] or
/// `SandboxUndoHistory::pending_checkpoint_label`.
#[allow(
    clippy::too_many_arguments,
    reason = "Snapshot capture reads simulation resources and serialization queries"
)]
pub fn capture_sandbox_undo_checkpoint_system(
    mut events: MessageReader<RecordSandboxUndoCheckpointEvent>,
    mut history: ResMut<SandboxUndoHistory>,
    sim_time: Res<SimTime>,
    time_warp: Res<TimeWarp>,
    disk_params: Res<DiskParameters>,
    config: Res<SimulationConfig>,
    theia_state: Option<Res<crate::simulation::accretion::TheiaImpactState>>,
    lhb_state: Option<Res<crate::game::phases::LateHeavyBombardmentState>>,
    scenario_state: Option<Res<ActiveScenarioState>>,
    bodies_query: BodySerializeQuery,
    phase5_queries: Phase5SerializeQueries,
) {
    let mut label = history.pending_checkpoint_label.take();
    for ev in events.read() {
        label = Some(ev.label.clone());
    }
    let Some(label) = label else {
        return;
    };

    if let Some(json) = capture_live_system_json(
        &sim_time,
        &time_warp,
        &disk_params,
        &config,
        theia_state.as_deref(),
        lhb_state.as_deref(),
        scenario_state.as_deref(),
        &bodies_query,
        &phase5_queries,
    ) {
        history.push_entry(
            label,
            SandboxUndoPayload::SystemSnapshot {
                before_json: json,
                after_json: None,
            },
        );
    }
}

/// Executes pending [`SandboxUndoEvent`] and [`SandboxRedoEvent`] requests.
#[allow(
    clippy::too_many_arguments,
    reason = "Undo/redo restore accesses serialization snapshot capture and toast UI"
)]
pub fn execute_sandbox_undo_redo_system(
    mut undo_events: MessageReader<SandboxUndoEvent>,
    mut redo_events: MessageReader<SandboxRedoEvent>,
    mut history: ResMut<SandboxUndoHistory>,
    mut import_writer: MessageWriter<ImportSystemSeedJsonEvent>,
    mut toast: Option<ResMut<NotificationToast>>,
    sim_time: Res<SimTime>,
    time_warp: Res<TimeWarp>,
    disk_params: Res<DiskParameters>,
    config: Res<SimulationConfig>,
    theia_state: Option<Res<crate::simulation::accretion::TheiaImpactState>>,
    lhb_state: Option<Res<crate::game::phases::LateHeavyBombardmentState>>,
    scenario_state: Option<Res<ActiveScenarioState>>,
    bodies_query: BodySerializeQuery,
    phase5_queries: Phase5SerializeQueries,
) {
    let do_undo = undo_events.read().count() > 0;
    let do_redo = !do_undo && redo_events.read().count() > 0;
    if !do_undo && !do_redo {
        return;
    }

    if do_undo {
        let Some(mut entry) = history.pop_undo() else {
            if let Some(ref mut t) = toast {
                t.message = "↩ Nothing to undo".to_string();
                t.timer = 2.0;
            }
            return;
        };
        let label = entry.label.clone();
        match &mut entry.payload {
            SandboxUndoPayload::SurfaceGrid {
                body_name, before, ..
            } => {
                history.pending_surface_grid_restore = Some((body_name.clone(), before.clone()));
            }
            SandboxUndoPayload::SystemSnapshot {
                before_json,
                after_json,
            } => {
                if after_json.is_none() {
                    *after_json = capture_live_system_json(
                        &sim_time,
                        &time_warp,
                        &disk_params,
                        &config,
                        theia_state.as_deref(),
                        lhb_state.as_deref(),
                        scenario_state.as_deref(),
                        &bodies_query,
                        &phase5_queries,
                    );
                }
                import_writer.write(ImportSystemSeedJsonEvent {
                    payload: before_json.clone(),
                });
            }
        }
        history.push_redo(entry);
        if let Some(ref mut t) = toast {
            t.message = format!("↩ Undone: {label} ({} left)", history.undo_count());
            t.timer = 2.8;
        }
    } else if do_redo {
        let Some(entry) = history.pop_redo() else {
            if let Some(ref mut t) = toast {
                t.message = "↪ Nothing to redo".to_string();
                t.timer = 2.0;
            }
            return;
        };
        let label = entry.label.clone();
        match &entry.payload {
            SandboxUndoPayload::SurfaceGrid {
                body_name, after, ..
            } => {
                history.pending_surface_grid_restore = Some((body_name.clone(), after.clone()));
            }
            SandboxUndoPayload::SystemSnapshot { after_json, .. } => {
                if let Some(json) = after_json {
                    import_writer.write(ImportSystemSeedJsonEvent {
                        payload: json.clone(),
                    });
                }
            }
        }
        history.push_undo_restored(entry);
        if let Some(ref mut t) = toast {
            t.message = format!("↪ Redone: {label} ({} left)", history.redo_count());
            t.timer = 2.8;
        }
    }
}

/// Applies queued in-place [`PlanetarySurfaceGrid`] restores without conflicting with
/// read-only serialization queries.
pub fn apply_pending_surface_grid_restore_system(
    mut history: ResMut<SandboxUndoHistory>,
    mut surface_grids: Query<(&CelestialBody, &mut PlanetarySurfaceGrid)>,
) {
    let Some((body_name, snapshot)) = history.pending_surface_grid_restore.take() else {
        return;
    };
    for (body, mut grid) in surface_grids.iter_mut() {
        if body.name == body_name {
            let next_rev = grid
                .paint_revision
                .max(snapshot.paint_revision)
                .wrapping_add(1);
            *grid = *snapshot;
            grid.paint_revision = next_rev;
            break;
        }
    }
}

/// Plugin registering the Sandbox Undo / Redo resource, messages, and systems.
pub struct SandboxUndoPlugin;

impl Plugin for SandboxUndoPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SandboxUndoHistory>()
            .add_message::<RecordSandboxUndoCheckpointEvent>()
            .add_message::<SandboxUndoEvent>()
            .add_message::<SandboxRedoEvent>()
            .add_systems(
                Update,
                (
                    keyboard_sandbox_undo_redo_system,
                    capture_sandbox_undo_checkpoint_system,
                    execute_sandbox_undo_redo_system,
                    apply_pending_surface_grid_restore_system,
                )
                    .chain(),
            );
    }
}
