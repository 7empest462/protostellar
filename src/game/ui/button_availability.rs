//! Smart Disabled Button States & Prerequisite Tooltip Hints (Zero "Silent Clicks").
//!
//! Evaluates live simulation preconditions once per frame (`selected_entity`, body type,
//! launched probes, undo/redo depth) and visually dims unavailable HUD buttons while
//! surfacing an actionable `🔒 <prerequisite>` hint in the bottom tooltip bar on hover.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use crate::simulation::components::{BodyType, CelestialBody};
use crate::simulation::probes::SpaceProbe;
use crate::simulation::resources::PlayerInteractionState;
use crate::simulation::undo_history::SandboxUndoHistory;

use super::types::{HudActionTooltipText, HudButton, QuickBarButtonBaseColor, UiButtonAction};

/// Snapshot of live simulation preconditions used to evaluate HUD button availability.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ButtonAvailabilityContext {
    pub has_selected_body: bool,
    pub selected_is_solid_world: bool,
    pub selected_is_planet_or_moon: bool,
    pub selected_is_star_or_remnant: bool,
    pub has_any_probe: bool,
    pub can_undo: bool,
    pub can_redo: bool,
}

impl ButtonAvailabilityContext {
    /// Builds an availability context from the selected body's type, probe count, and undo history.
    #[must_use]
    pub fn from_state(
        selected_type: Option<BodyType>,
        has_any_probe: bool,
        can_undo: bool,
        can_redo: bool,
    ) -> Self {
        let has_selected_body = selected_type.is_some();
        let selected_is_star_or_remnant = selected_type.is_some_and(|bt| bt.is_star_or_remnant());
        let selected_is_planet_or_moon = has_selected_body && !selected_is_star_or_remnant;
        let selected_is_solid_world = selected_type.is_some_and(|bt| {
            !bt.is_star_or_remnant() && !matches!(bt, BodyType::GasGiant | BodyType::IceGiant)
        });
        Self {
            has_selected_body,
            selected_is_solid_world,
            selected_is_planet_or_moon,
            selected_is_star_or_remnant,
            has_any_probe,
            can_undo,
            can_redo,
        }
    }
}

/// Returns `Some(prerequisite_hint)` when `action` cannot currently execute in `ctx`,
/// or `None` when the button is fully available.
#[must_use]
pub const fn disabled_reason_for_action(
    action: UiButtonAction,
    ctx: &ButtonAvailabilityContext,
) -> Option<&'static str> {
    match action {
        UiButtonAction::ApplySurfacePaintBrush
        | UiButtonAction::ToggleSurfacePainterPanel
        | UiButtonAction::CycleSurfacePaintBrush => {
            if ctx.selected_is_solid_world {
                None
            } else {
                Some("Select a rocky planet or moon first to use the Surface Painter.")
            }
        }
        UiButtonAction::ToggleSurfaceLaser => {
            if ctx.selected_is_planet_or_moon {
                None
            } else {
                Some("Select a planet or moon first to fire the Surface Laser.")
            }
        }
        UiButtonAction::FragmentSelectedBody => {
            if ctx.selected_is_planet_or_moon {
                None
            } else {
                Some("Select a planet or moon first to detonate it.")
            }
        }
        UiButtonAction::ToggleOrbitShaperHandles => {
            if ctx.has_selected_body && !ctx.selected_is_star_or_remnant {
                None
            } else {
                Some("Select an orbiting planet or moon to shape its orbit handles.")
            }
        }
        UiButtonAction::ToggleLiveSlidersPanel => {
            if ctx.has_selected_body {
                None
            } else {
                Some("Select any star, planet, or moon first to open Live Property Sliders.")
            }
        }
        UiButtonAction::ExportProbeMissionReport => {
            if ctx.has_any_probe {
                None
            } else {
                Some("Launch a Space Probe from the Inspector first to export a Mission Report.")
            }
        }
        UiButtonAction::SandboxUndo => {
            if ctx.can_undo {
                None
            } else {
                Some("Nothing to undo yet — make a sandbox edit first.")
            }
        }
        UiButtonAction::SandboxRedo => {
            if ctx.can_redo {
                None
            } else {
                Some("Nothing to redo — undo an edit first.")
            }
        }
        _ => None,
    }
}

/// Marker component attached to HUD buttons that are currently dimmed due to an unmet prerequisite.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiButtonDisabledReason(pub &'static str);

/// Synchronizes dimmed visuals and hover prerequisite tooltips on all conditional HUD buttons.
#[allow(
    clippy::type_complexity,
    reason = "Queries HUD button styling, hover state, and tooltip text in a single pass"
)]
pub fn sync_button_availability_visuals_system(
    player_state: Option<Res<PlayerInteractionState>>,
    undo_history: Option<Res<SandboxUndoHistory>>,
    bodies_query: Query<&CelestialBody>,
    probes_query: Query<(), With<SpaceProbe>>,
    mut buttons_query: Query<
        (
            &UiButtonAction,
            &mut BackgroundColor,
            &mut BorderColor,
            Option<&QuickBarButtonBaseColor>,
            Option<&Hovered>,
        ),
        With<HudButton>,
    >,
    mut tooltip_query: Query<&mut Text, With<HudActionTooltipText>>,
) {
    let selected_type = player_state
        .as_deref()
        .and_then(|p| p.selected_entity)
        .and_then(|ent| bodies_query.get(ent).ok())
        .map(|b| b.body_type);
    let has_any_probe = !probes_query.is_empty();
    let can_undo = undo_history
        .as_deref()
        .is_some_and(SandboxUndoHistory::can_undo);
    let can_redo = undo_history
        .as_deref()
        .is_some_and(SandboxUndoHistory::can_redo);
    let ctx =
        ButtonAvailabilityContext::from_state(selected_type, has_any_probe, can_undo, can_redo);

    for (action, mut bg, mut border, opt_base, opt_hovered) in &mut buttons_query {
        let Some(reason) = disabled_reason_for_action(*action, &ctx) else {
            continue;
        };
        let is_hovered = opt_hovered.is_some_and(Hovered::get);

        // Dim background & border subtly so unavailable actions read clearly at a glance.
        let (dim_bg, dim_border) = if let Some(base) = opt_base {
            (
                BackgroundColor(base.bg.with_alpha(0.32)),
                BorderColor::all(base.border.with_alpha(if is_hovered { 0.55 } else { 0.28 })),
            )
        } else {
            (
                BackgroundColor(Color::srgba(0.05, 0.08, 0.14, 0.32)),
                BorderColor::all(Color::srgba(
                    0.35,
                    0.45,
                    0.60,
                    if is_hovered { 0.55 } else { 0.28 },
                )),
            )
        };
        bg.set_if_neq(dim_bg);
        border.set_if_neq(dim_border);

        if is_hovered && let Ok(mut tip) = tooltip_query.single_mut() {
            let locked_tip = format!("🔒 {reason}");
            if tip.0 != locked_tip {
                tip.0 = locked_tip;
            }
        }
    }
}
