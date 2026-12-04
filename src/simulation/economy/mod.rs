//! Science economy, telemetry harvesting, and technology tree progression.

pub mod harvest;
pub mod megastructures;
pub mod progression;
pub mod shkadov;
pub mod types;

use bevy::prelude::*;

pub use harvest::*;
pub use megastructures::*;
pub use progression::*;
pub use shkadov::*;
pub use types::*;

pub struct EconomyPlugin;

impl Plugin for EconomyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ScienceData>()
            .init_resource::<UnlockedTechs>()
            .init_resource::<ProgressionState>()
            .add_systems(
                Update,
                (
                    shkadov::step_shkadov_thrusters_system
                        .after(crate::simulation::physics::step_physics_simulation),
                    megastructures::update_orbital_megastructures_system
                        .after(crate::simulation::thermodynamics::update_thermodynamics),
                    harvest::harvest_telemetry_system
                        .after(crate::simulation::probes::navigation::probe_navigation_system),
                    harvest::sync_milestone_discoveries_system,
                ),
            );
    }
}
