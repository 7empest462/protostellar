//! Interactive Persistent Star-Hopping Campaign Map & Interstellar Expedition Drawer (`[Shift-J]`).
//!
//! Displays a 2D local-sector star map, persistent star-system nodes (with saved-state & archaeology
//! badges), ship-class selector, relativistic Lorentz $\gamma$ & travel-time preview, survival
//! probability, and cumulative ship-loss / expedition history.

use std::fmt::Write as _;

use bevy::prelude::*;

use crate::rendering::effects::megastructures::DysonSwarm;
use crate::simulation::campaign::GalaxyCampaignMap;
use crate::simulation::components::celestial::CentralStar;

use super::buttons::create_compact_button;
use super::types::{HudVisibilityState, UiButtonAction};
use super::update::{set_display_if_changed, set_text_if_changed};

/// Marker component for the floating Star-Hopping Campaign Map drawer root node.
#[derive(Component, Debug, Clone, Copy)]
pub struct GalaxyMapPanel;

/// Marker for the star-sector map & node directory text.
#[derive(Component, Debug, Clone, Copy)]
pub struct GalaxyMapNodesText;

/// Marker for the relativistic expedition engineering preview text.
#[derive(Component, Debug, Clone, Copy)]
pub struct GalaxyMapPlanText;

/// Marker for the expedition log & ship-loss ledger text.
#[derive(Component, Debug, Clone, Copy)]
pub struct GalaxyMapLogText;

/// Formats the star-system directory and persistent status badges.
#[must_use]
pub fn format_galaxy_map_nodes_text(map: &GalaxyCampaignMap) -> String {
    let mut out = format!(
        "STAR-HOPPING CAMPAIGN MAP | LAUNCHED: {} | LOST: {} | RUINS FOUND: {}\n",
        map.cumulative_ships_launched, map.cumulative_ships_lost, map.total_archaeology_discoveries
    );
    for node in &map.nodes {
        let marker = if node.id == map.active_system_id {
            "▶"
        } else if node.id == map.selected_target_id {
            "🎯"
        } else {
            " "
        };
        let dist = if node.id == map.active_system_id {
            0.0
        } else {
            map.distance_between_ly(&map.active_system_id, &node.id)
        };
        let snap_tag = if node.saved_snapshot_json.is_some() {
            "💾"
        } else {
            " "
        };
        let arch_tag = match &node.archaeology {
            Some(a) if !a.recovered => "🏛️?",
            Some(_) => "🏛️✓",
            None => "   ",
        };
        let _ = writeln!(
            out,
            "{marker} {:<18} [{:<10}] {:>5.1} ly | {} | {}C {snap_tag} {arch_tag}",
            node.name,
            node.status.badge(),
            dist,
            node.spectral_class,
            node.colonies
        );
    }
    out.trim_end().to_string()
}

/// Formats the relativistic expedition engineering & Lorentz time-dilation preview.
#[must_use]
pub fn format_galaxy_map_plan_text(map: &GalaxyCampaignMap, has_dyson_beam: bool) -> String {
    let Some(plan) = map.plan_selected_expedition(has_dyson_beam) else {
        return "EXPEDITION PLANNER: Select a different destination star system.".to_string();
    };
    let from_name = map
        .get_node(&map.active_system_id)
        .map_or("Active", |n| n.name.as_str());
    let to_name = map
        .get_node(&map.selected_target_id)
        .map_or("Target", |n| n.name.as_str());
    let beam_str = if has_dyson_beam {
        "DYSON BEAM ONLINE"
    } else {
        "NO DYSON BEAM"
    };
    format!(
        "EXPEDITION PLAN: {from_name} → {to_name} ({:.1} ly)\n\
         Ship Class: {} | Shielding: {:.0}% | {beam_str}\n\
         Transit: {:.1} yr (Ship Frame) / {:.1} yr (Coord Frame) | Lorentz γ = {:.4}\n\
         Laser Energy Req: {:.0} TW | Survival Prob: {:.0}% | Crew Survival: {:.0}%\n\
         Risk Factor: {}",
        plan.distance_ly,
        plan.profile.label(),
        map.shielding_level * 100.0,
        plan.ship_proper_years,
        plan.coordinate_travel_years,
        plan.lorentz_gamma,
        plan.laser_energy_tw_required,
        plan.survival_probability * 100.0,
        plan.expected_crew_survival_frac * 100.0,
        plan.primary_risk_note
    )
}

/// Formats the recent expedition & archaeology discovery log.
#[must_use]
pub fn format_galaxy_map_log_text(map: &GalaxyCampaignMap) -> String {
    let mut out = String::from("EXPEDITION LOG & COLONY ARCHAEOLOGY:\n");
    if map.expedition_log.is_empty() {
        out.push_str(
            "  No interstellar jumps logged yet — select a target & ship class, then Launch Star-Hop.",
        );
        return out;
    }
    for entry in map.expedition_log.iter().rev().take(4) {
        let _ = writeln!(out, "• {entry}");
    }
    out.trim_end().to_string()
}

/// Spawns the floating Star-Hopping Campaign Map drawer (`[Shift-J]`).
pub fn spawn_galaxy_map_panel(root: &mut ChildSpawnerCommands) {
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(14.0),
            top: Val::Px(64.0),
            width: Val::Px(540.0),
            max_width: Val::Percent(48.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(7.0),
            padding: UiRect::all(Val::Px(11.0)),
            border: UiRect::all(Val::Px(1.5)),
            display: Display::None,
            ..default()
        },
        BackgroundColor(Color::srgba(0.03, 0.04, 0.11, 0.95)),
        BorderColor::all(Color::srgba(0.45, 0.72, 1.0, 0.90)),
        ZIndex(62),
        GalaxyMapPanel,
    ))
    .with_children(|panel| {
        panel
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                width: Val::Percent(100.0),
                ..default()
            })
            .with_children(|hdr| {
                hdr.spawn((
                    Text::new("🌌 STAR-HOPPING CAMPAIGN MAP & EXPEDITION PLANNER [Shift-J]"),
                    TextFont {
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.55, 0.85, 1.0)),
                    Pickable::IGNORE,
                ));
                create_compact_button(
                    hdr,
                    UiButtonAction::ToggleGalaxyMapPanel,
                    "✕",
                    Color::srgba(0.28, 0.08, 0.12, 0.9),
                    Color::srgb(0.95, 0.40, 0.45),
                );
            });

        panel
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(5.0),
                row_gap: Val::Px(4.0),
                ..default()
            })
            .with_children(|bar| {
                create_compact_button(
                    bar,
                    UiButtonAction::GalaxyMapCycleTarget(-1),
                    "◀ Target",
                    Color::srgba(0.08, 0.16, 0.28, 0.92),
                    Color::srgb(0.50, 0.82, 1.0),
                );
                create_compact_button(
                    bar,
                    UiButtonAction::GalaxyMapCycleTarget(1),
                    "Target ▶",
                    Color::srgba(0.08, 0.16, 0.28, 0.92),
                    Color::srgb(0.50, 0.82, 1.0),
                );
                create_compact_button(
                    bar,
                    UiButtonAction::GalaxyMapCycleProfile,
                    "🛸 Ship Class",
                    Color::srgba(0.14, 0.12, 0.28, 0.92),
                    Color::srgb(0.78, 0.62, 1.0),
                );
                create_compact_button(
                    bar,
                    UiButtonAction::GalaxyMapBumpShielding,
                    "🛡️ Shielding",
                    Color::srgba(0.08, 0.20, 0.22, 0.92),
                    Color::srgb(0.45, 0.92, 0.88),
                );
                create_compact_button(
                    bar,
                    UiButtonAction::GalaxyMapLaunchExpedition,
                    "🚀 Launch Star-Hop",
                    Color::srgba(0.06, 0.24, 0.16, 0.94),
                    Color::srgb(0.38, 1.0, 0.68),
                );
            });

        spawn_galaxy_info_box(
            panel,
            "STAR-HOPPING CAMPAIGN MAP",
            Color::srgb(0.84, 0.92, 1.0),
            Color::srgba(0.38, 0.65, 0.95, 0.55),
            GalaxyMapNodesText,
        );
        spawn_galaxy_info_box(
            panel,
            "EXPEDITION PLANNER",
            Color::srgb(0.86, 0.82, 1.0),
            Color::srgba(0.60, 0.45, 0.95, 0.55),
            GalaxyMapPlanText,
        );
        spawn_galaxy_info_box(
            panel,
            "EXPEDITION LOG & COLONY ARCHAEOLOGY",
            Color::srgb(0.98, 0.90, 0.68),
            Color::srgba(0.85, 0.68, 0.32, 0.50),
            GalaxyMapLogText,
        );
    });
}

fn spawn_galaxy_info_box<M: Component>(
    panel: &mut ChildSpawnerCommands,
    initial_text: &str,
    text_color: Color,
    border_color: Color,
    marker: M,
) {
    panel
        .spawn((
            Node {
                padding: UiRect::all(Val::Px(7.0)),
                border: UiRect::all(Val::Px(1.0)),
                width: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.035, 0.08, 0.86)),
            BorderColor::all(border_color),
        ))
        .with_children(|box_node| {
            box_node.spawn((
                Text::new(initial_text),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(text_color),
                marker,
                Pickable::IGNORE,
            ));
        });
}

/// Synchronizes the Star-Hopping Campaign Map drawer visibility and live telemetry readouts.
#[allow(
    clippy::type_complexity,
    reason = "Disjoint UI text queries for star nodes, expedition plan, and history log"
)]
pub fn update_galaxy_map_panel_ui(
    map: Option<Res<GalaxyCampaignMap>>,
    hud_visibility: Res<HudVisibilityState>,
    dyson_query: Query<&DysonSwarm, With<CentralStar>>,
    mut panel_query: Query<&mut Node, With<GalaxyMapPanel>>,
    mut nodes_text: Query<
        &mut Text,
        (
            With<GalaxyMapNodesText>,
            Without<GalaxyMapPlanText>,
            Without<GalaxyMapLogText>,
        ),
    >,
    mut plan_text: Query<
        &mut Text,
        (
            With<GalaxyMapPlanText>,
            Without<GalaxyMapNodesText>,
            Without<GalaxyMapLogText>,
        ),
    >,
    mut log_text: Query<
        &mut Text,
        (
            With<GalaxyMapLogText>,
            Without<GalaxyMapNodesText>,
            Without<GalaxyMapPlanText>,
        ),
    >,
) {
    let Some(map) = map else {
        return;
    };
    let visible = map.is_open && !hud_visibility.is_full_screen_clean;
    let target_display = if visible {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut panel_query {
        set_display_if_changed(&mut node, target_display);
    }
    if !visible {
        return;
    }

    let has_dyson = dyson_query.iter().any(|d| d.completion_fraction >= 0.20);
    if let Ok(mut text) = nodes_text.single_mut() {
        set_text_if_changed(&mut text, format_galaxy_map_nodes_text(&map));
    }
    if let Ok(mut text) = plan_text.single_mut() {
        set_text_if_changed(&mut text, format_galaxy_map_plan_text(&map, has_dyson));
    }
    if let Ok(mut text) = log_text.single_mut() {
        set_text_if_changed(&mut text, format_galaxy_map_log_text(&map));
    }
}
