//! Campaign mode, scenario objectives, and mission progress evaluation.

pub mod consequences;
pub mod galaxy_map;
pub mod missions;
pub mod systems;
pub mod types;

use bevy::prelude::*;

pub use consequences::*;
pub use galaxy_map::*;
pub use missions::*;
pub use systems::*;
pub use types::*;

pub struct CampaignPlugin;

impl Plugin for CampaignPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CampaignState>()
            .init_resource::<GalaxyCampaignMap>()
            .add_message::<StartCampaignMissionEvent>()
            .add_message::<CampaignMissionCompletedEvent>()
            .add_message::<CampaignMissionFailedEvent>()
            .add_message::<LaunchGalaxyExpeditionEvent>()
            .add_systems(
                Update,
                (
                    handle_start_campaign_mission
                        .after(crate::simulation::physics::step_physics_simulation),
                    apply_pending_campaign_modifiers_system.after(handle_start_campaign_mission),
                    handle_launch_galaxy_expedition_system
                        .before(
                            crate::simulation::serialization::handle_clipboard_seed_import_events,
                        )
                        .before(crate::simulation::scenarios::handle_load_scenario_events),
                    apply_pending_archaeology_science_system
                        .after(handle_launch_galaxy_expedition_system)
                        .after(crate::simulation::scenarios::handle_load_scenario_events)
                        .after(
                            crate::simulation::serialization::handle_clipboard_seed_import_events,
                        ),
                    evaluate_campaign_objectives
                        .after(crate::simulation::physics::step_physics_simulation)
                        .after(crate::simulation::thermodynamics::update_thermodynamics)
                        .after(crate::simulation::accretion::process_roche_lobe_overflow)
                        .after(crate::simulation::accretion::process_classical_novae),
                ),
            );
    }
}
