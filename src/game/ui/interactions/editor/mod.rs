//! Live celestial body inspector and parameter manipulation action dispatcher.

pub mod orbital_params;
pub mod stellar;
pub mod terraforming_actions;

pub use orbital_params::*;
pub use stellar::*;
pub use terraforming_actions::*;

use bevy::prelude::*;

use crate::game::ui::types::*;
use crate::rendering::camera::PanOrbitCamera;
use crate::simulation::resources::*;

#[allow(
    clippy::too_many_arguments,
    reason = "Comprehensive body editor dispatcher requires all relevant ECS world handles and simulation resources"
)]
pub fn handle_body_editor_action(
    action: &UiButtonAction,
    player_state: &mut PlayerInteractionState,
    selected_query: &mut SelectedWorldQuery,
    civ_query: &mut Query<(
        &mut crate::simulation::biology::CivilizationState,
        Option<&mut crate::simulation::components::BiosphereState>,
    )>,
    sat_diff_query: &mut Query<
        (
            Option<&crate::simulation::components::SatelliteOf>,
            Option<&mut crate::simulation::components::InternalDifferentiation>,
        ),
        Without<PanOrbitCamera>,
    >,
    camera_query: &mut Query<&mut PanOrbitCamera>,
    star_mass: f64,
    commands: &mut Commands,
    toast: &mut NotificationToast,
    lhb_state: &mut ResMut<crate::game::phases::LateHeavyBombardmentState>,
    theia_state: Option<&mut crate::simulation::accretion::TheiaImpactState>,
    supernova_events: Option<&mut MessageWriter<crate::simulation::components::SupernovaEvent>>,
    progression: (
        Option<&crate::simulation::economy::ProgressionState>,
        Option<&crate::simulation::economy::UnlockedTechs>,
        Option<&mut crate::simulation::economy::ScienceData>,
    ),
    sim_time_years: f64,
) -> bool {
    if handle_mass_change_with_effects(
        action,
        selected_query,
        Some(sat_diff_query),
        Some(commands),
        player_state,
        toast,
    ) {
        return true;
    }
    if handle_orbital_adjustment_relative(
        action,
        selected_query,
        Some(&*sat_diff_query),
        player_state,
        star_mass,
        toast,
    ) {
        return true;
    }
    if handle_velocity_burn_and_fix_relative(
        action,
        selected_query,
        Some(sat_diff_query),
        player_state,
        star_mass,
        toast,
    ) {
        return true;
    }
    if handle_view_and_target(
        action,
        player_state,
        camera_query,
        selected_query,
        commands,
        toast,
    ) {
        return true;
    }
    if handle_hydrosphere_action(action, selected_query, player_state, commands, toast) {
        return true;
    }

    let selected_sat_parent = player_state
        .selected_entity
        .and_then(|ent| sat_diff_query.get(ent).ok())
        .and_then(|(opt_sat, _)| opt_sat.map(|s| s.parent));

    dispatch_stellar_and_biosphere_actions(
        action,
        player_state,
        selected_query,
        civ_query,
        selected_sat_parent,
        star_mass,
        commands,
        toast,
        lhb_state,
        theia_state,
        supernova_events,
        progression,
        sim_time_years,
    )
}

#[allow(
    clippy::too_many_arguments,
    reason = "Dispatches stellar, bombardment, and biosphere actions delegated from handle_body_editor_action"
)]
fn dispatch_stellar_and_biosphere_actions(
    action: &UiButtonAction,
    player_state: &PlayerInteractionState,
    selected_query: &mut SelectedWorldQuery,
    civ_query: &mut Query<(
        &mut crate::simulation::biology::CivilizationState,
        Option<&mut crate::simulation::components::BiosphereState>,
    )>,
    selected_sat_parent: Option<Entity>,
    star_mass: f64,
    commands: &mut Commands,
    toast: &mut NotificationToast,
    lhb_state: &mut ResMut<crate::game::phases::LateHeavyBombardmentState>,
    theia_state: Option<&mut crate::simulation::accretion::TheiaImpactState>,
    supernova_events: Option<&mut MessageWriter<crate::simulation::components::SupernovaEvent>>,
    progression: (
        Option<&crate::simulation::economy::ProgressionState>,
        Option<&crate::simulation::economy::UnlockedTechs>,
        Option<&mut crate::simulation::economy::ScienceData>,
    ),
    sim_time_years: f64,
) -> bool {
    match action {
        UiButtonAction::InjectEmbryo => {
            if let Some(state) = theia_state {
                state.manual_trigger_requested = true;
            }
            toast.message =
                "🌑 THEIA MOON COLLISION TRIGGERED // Intercept trajectory locked for Moon formation!"
                    .to_string();
            toast.timer = 8.0;
            true
        }
        UiButtonAction::IgniteStar => {
            handle_ignite_star(selected_query, player_state.selected_entity, toast);
            true
        }
        UiButtonAction::TriggerCoronalMassEjection => {
            handle_trigger_cme(
                selected_query,
                player_state.selected_entity,
                commands,
                toast,
            );
            true
        }
        UiButtonAction::TriggerLhb => {
            lhb_state.is_active = true;
            lhb_state.manual_trigger_requested = true;
            toast.message =
                "☄️ LATE HEAVY BOMBARDMENT TRIGGERED // Cometary ocean-seeding shower inbound!"
                    .to_string();
            toast.timer = 8.0;
            true
        }
        UiButtonAction::AgeStar => {
            handle_age_star_with_effects(
                selected_query,
                player_state.selected_entity,
                Some(commands),
                supernova_events,
                toast,
            );
            true
        }
        UiButtonAction::TidalLock => {
            handle_tidal_lock_with_satellite(
                selected_query,
                selected_sat_parent,
                player_state,
                star_mass,
                commands,
                toast,
            );
            true
        }
        UiButtonAction::AccelerateInspiral => {
            handle_accelerate_inspiral_with_satellite(
                selected_query,
                selected_sat_parent,
                player_state,
                toast,
            );
            true
        }
        UiButtonAction::StripAtmosphere => {
            handle_strip_atmosphere(selected_query, player_state, commands, toast);
            true
        }
        UiButtonAction::BombardComet
        | UiButtonAction::BombardChondrite
        | UiButtonAction::BombardSalvo
        | UiButtonAction::BombardCore => {
            handle_bombardment_trigger(
                action,
                selected_query,
                player_state,
                commands,
                progression.0,
                progression.1,
                progression.2,
                sim_time_years,
                toast,
            );
            true
        }
        _ => handle_shatter_and_life(
            action,
            selected_query,
            civ_query,
            player_state,
            commands,
            progression.0,
            progression.1,
            progression.2,
            sim_time_years,
            toast,
        ),
    }
}
