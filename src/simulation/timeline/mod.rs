//! Timeline Branching, Rewind, Comparison & Causal History ("What Caused This?").
//!
//! Built directly on top of [`crate::simulation::serialization::SystemSaveData`] so
//! snapshots, rewinds, and alternate-history forks stay 100% consistent with save/load.

pub mod systems;
pub mod types;

pub use systems::*;
pub use types::*;

use bevy::prelude::*;

pub struct TimelinePlugin;

impl Plugin for TimelinePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TimelineBranchTree>()
            .init_resource::<CausalEventGraph>()
            .add_message::<CaptureTimelineSnapshotEvent>()
            .add_message::<RewindToTimelineSnapshotEvent>()
            .add_systems(
                Update,
                (
                    reset_timeline_on_scenario_load_system,
                    handle_capture_timeline_snapshot_system,
                    handle_rewind_timeline_snapshot_system.before(
                        crate::simulation::serialization::handle_clipboard_seed_import_events,
                    ),
                    record_causal_history_events_system,
                ),
            );
    }
}
