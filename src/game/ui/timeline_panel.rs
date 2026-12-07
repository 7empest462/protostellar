//! Interactive Timeline Branching, Rewind & Causal History Drawer (`[Shift-Y]`).
//!
//! Displays saved snapshots across timeline branches, side-by-side comparison deltas,
//! and the "What Caused This?" causal event chain for the currently selected body.

use std::fmt::Write as _;

use bevy::prelude::*;

use crate::simulation::components::CelestialBody;
use crate::simulation::resources::PlayerInteractionState;
use crate::simulation::timeline::{CausalEventGraph, TimelineBranchTree};

use super::buttons::create_compact_button;
use super::types::{HudVisibilityState, UiButtonAction};
use super::update::{set_display_if_changed, set_text_if_changed};

/// Marker component for the floating Timeline & Causal History drawer root node.
#[derive(Component, Debug, Clone, Copy)]
pub struct TimelinePanel;

/// Marker for the snapshot & branch tree text readout.
#[derive(Component, Debug, Clone, Copy)]
pub struct TimelineBranchesText;

/// Marker for the side-by-side A vs B comparison readout.
#[derive(Component, Debug, Clone, Copy)]
pub struct TimelineComparisonText;

/// Marker for the "What Caused This?" causal history readout.
#[derive(Component, Debug, Clone, Copy)]
pub struct TimelineCausalText;

/// Formats the snapshot & branch list readout.
#[must_use]
pub fn format_timeline_branches_text(tree: &TimelineBranchTree) -> String {
    let auto_status = if tree.auto_snapshot_interval_yr > 0.0 {
        format!("AUTO {:.0} yr", tree.auto_snapshot_interval_yr)
    } else {
        "MANUAL".to_string()
    };
    let mut out = format!(
        "ACTIVE BRANCH: {} | SNAPSHOTS: {} | MODE: {}\n",
        tree.active_branch,
        tree.nodes.len(),
        auto_status
    );
    if tree.nodes.is_empty() {
        out.push_str("  No snapshots yet — click [+ Snapshot] to save a rewind point.");
        return out;
    }
    let start = tree.nodes.len().saturating_sub(8);
    for node in tree.nodes.iter().skip(start) {
        let active = if tree.active_node_id == Some(node.id) {
            "▶"
        } else {
            " "
        };
        let cmp = match (
            tree.compare_node_a == Some(node.id),
            tree.compare_node_b == Some(node.id),
        ) {
            (true, true) => "[A=B]",
            (true, false) => "[A]",
            (false, true) => "[B]",
            (false, false) => "   ",
        };
        let parent_tag = node
            .parent_id
            .map_or_else(|| "root".to_string(), |p| format!("←#{p}"));
        let _ = writeln!(
            out,
            "{active} #{:<2} {cmp} [{} {parent_tag}] @ {:.1} yr | {}P {}M {}H {}Civ",
            node.id,
            node.branch_name,
            node.epoch_yr,
            node.summary.planet_count,
            node.summary.moon_count,
            node.summary.habitable_worlds,
            node.summary.total_civilizations
        );
    }
    out.trim_end().to_string()
}

/// Formats the side-by-side comparison delta between Compare A and Compare B snapshots.
#[must_use]
pub fn format_timeline_comparison_text(tree: &TimelineBranchTree) -> String {
    let Some((a, b, d)) = tree.compare_selected() else {
        return "TIMELINE COMPARISON (A vs B):\n  Capture at least 2 snapshots (or fork a branch) to compare outcomes."
            .to_string();
    };
    format!(
        "TIMELINE COMPARISON: #{} [{}] vs #{} [{}]\n\
         ΔEpoch: {:+.1} yr | ΔBodies: {:+} | ΔPlanets: {:+} | ΔMoons: {:+}\n\
         ΔHabitable: {:+} | ΔCivs: {:+} | ΔMax K: {:+.2} | ΔMean e: {:+.4}",
        a.id,
        a.branch_name,
        b.id,
        b.branch_name,
        d.epoch_delta_yr,
        d.body_delta,
        d.planet_delta,
        d.moon_delta,
        d.habitable_delta,
        d.civ_delta,
        d.max_kardashev_delta,
        d.mean_eccentricity_delta
    )
}

/// Formats the "What Caused This?" causal event chain for the selected body or whole system.
#[must_use]
pub fn format_timeline_causal_text(
    causal: &CausalEventGraph,
    selected_name: Option<&str>,
) -> String {
    let (header, events) = if let Some(name) = selected_name {
        (
            format!("WHAT CAUSED THIS? — Selected: {name}"),
            causal.trace_causes_for_body(name, 7),
        )
    } else {
        (
            "WHAT CAUSED THIS? — System-Wide Causal Timeline".to_string(),
            causal.recent_events(7),
        )
    };
    let mut out = format!("{header}\n");
    if events.is_empty() {
        out.push_str("  No causal events recorded yet (impacts, moons, crises, supernovae, civs).");
        return out;
    }
    for ev in events {
        let cause_str = if ev.cause_ids.is_empty() {
            String::new()
        } else {
            let joined: Vec<String> = ev.cause_ids.iter().map(|c| format!("#{c}")).collect();
            format!(" ← caused by {}", joined.join(", "))
        };
        let _ = writeln!(
            out,
            "• #{:<2} [{:.1} yr | {} | {}] {}{}",
            ev.id,
            ev.epoch_yr,
            ev.branch_name,
            ev.category.badge(),
            ev.title,
            cause_str
        );
    }
    out.trim_end().to_string()
}

/// Spawns the floating Timeline Branching, Rewind & Causal History drawer (`[Shift-Y]`).
pub fn spawn_timeline_panel(root: &mut ChildSpawnerCommands) {
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(14.0),
            top: Val::Px(64.0),
            width: Val::Px(510.0),
            max_width: Val::Percent(46.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(7.0),
            padding: UiRect::all(Val::Px(11.0)),
            border: UiRect::all(Val::Px(1.5)),
            display: Display::None,
            ..default()
        },
        BackgroundColor(Color::srgba(0.03, 0.05, 0.10, 0.94)),
        BorderColor::all(Color::srgba(0.35, 0.85, 0.72, 0.88)),
        ZIndex(62),
        TimelinePanel,
    ))
    .with_children(|panel| {
        // Header row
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
                    Text::new("🌳 TIMELINE BRANCHES, REWIND & CAUSAL HISTORY [Shift-Y]"),
                    TextFont {
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.45, 0.95, 0.82)),
                    Pickable::IGNORE,
                ));
                create_compact_button(
                    hdr,
                    UiButtonAction::ToggleTimelinePanel,
                    "✕",
                    Color::srgba(0.28, 0.08, 0.12, 0.9),
                    Color::srgb(0.95, 0.40, 0.45),
                );
            });

        // Action toolbar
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
                    UiButtonAction::TimelineCaptureSnapshot,
                    "📸 + Snapshot",
                    Color::srgba(0.06, 0.22, 0.18, 0.92),
                    Color::srgb(0.35, 0.95, 0.75),
                );
                create_compact_button(
                    bar,
                    UiButtonAction::TimelineRewindPrevious,
                    "⏪ Rewind Prev",
                    Color::srgba(0.18, 0.14, 0.06, 0.92),
                    Color::srgb(0.98, 0.78, 0.35),
                );
                create_compact_button(
                    bar,
                    UiButtonAction::TimelineForkBranch,
                    "🌿 Fork Alt Branch",
                    Color::srgba(0.08, 0.20, 0.28, 0.92),
                    Color::srgb(0.42, 0.88, 1.0),
                );
                create_compact_button(
                    bar,
                    UiButtonAction::TimelineCompareRootLatest,
                    "⚖️ Compare Root↔Latest",
                    Color::srgba(0.16, 0.10, 0.24, 0.92),
                    Color::srgb(0.80, 0.58, 1.0),
                );
                create_compact_button(
                    bar,
                    UiButtonAction::TimelineToggleAutoSnapshot,
                    "⏱ Auto (100 yr)",
                    Color::srgba(0.10, 0.14, 0.20, 0.92),
                    Color::srgb(0.65, 0.80, 0.95),
                );
            });

        // 1. Branches & Snapshots Box
        spawn_timeline_info_box(
            panel,
            "ACTIVE BRANCH: Main | SNAPSHOTS: 0",
            Color::srgb(0.82, 0.95, 0.92),
            Color::srgba(0.28, 0.72, 0.65, 0.50),
            TimelineBranchesText,
        );

        // 2. Side-by-Side Comparison Delta Box
        spawn_timeline_info_box(
            panel,
            "TIMELINE COMPARISON (A vs B):",
            Color::srgb(0.88, 0.82, 1.0),
            Color::srgba(0.55, 0.42, 0.88, 0.50),
            TimelineComparisonText,
        );

        // 3. "What Caused This?" Causal History Box
        spawn_timeline_info_box(
            panel,
            "WHAT CAUSED THIS? — System-Wide Causal Timeline",
            Color::srgb(0.98, 0.90, 0.68),
            Color::srgba(0.85, 0.68, 0.32, 0.50),
            TimelineCausalText,
        );
    });
}

fn spawn_timeline_info_box<M: Component>(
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
            BackgroundColor(Color::srgba(0.02, 0.035, 0.07, 0.85)),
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

/// Synchronizes the Timeline & Causal History drawer visibility and live readouts.
#[allow(
    clippy::type_complexity,
    reason = "Disjoint UI text queries for timeline branches, comparison delta, and causal graph"
)]
pub fn update_timeline_panel_ui(
    tree: Option<Res<TimelineBranchTree>>,
    causal: Option<Res<CausalEventGraph>>,
    hud_visibility: Res<HudVisibilityState>,
    player_state: Option<Res<PlayerInteractionState>>,
    bodies_query: Query<&CelestialBody>,
    mut panel_query: Query<&mut Node, With<TimelinePanel>>,
    mut branches_text: Query<
        &mut Text,
        (
            With<TimelineBranchesText>,
            Without<TimelineComparisonText>,
            Without<TimelineCausalText>,
        ),
    >,
    mut compare_text: Query<
        &mut Text,
        (
            With<TimelineComparisonText>,
            Without<TimelineBranchesText>,
            Without<TimelineCausalText>,
        ),
    >,
    mut causal_text: Query<
        &mut Text,
        (
            With<TimelineCausalText>,
            Without<TimelineBranchesText>,
            Without<TimelineComparisonText>,
        ),
    >,
) {
    let Some(tree) = tree else {
        return;
    };
    let visible = tree.is_open && !hud_visibility.is_full_screen_clean;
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

    if let Ok(mut text) = branches_text.single_mut() {
        set_text_if_changed(&mut text, format_timeline_branches_text(&tree));
    }
    if let Ok(mut text) = compare_text.single_mut() {
        set_text_if_changed(&mut text, format_timeline_comparison_text(&tree));
    }
    if let Some(causal) = causal
        && let Ok(mut text) = causal_text.single_mut()
    {
        let selected_name = player_state
            .as_deref()
            .and_then(|ps| ps.selected_entity)
            .and_then(|e| bodies_query.get(e).ok())
            .map(|b| b.name.as_str());
        set_text_if_changed(
            &mut text,
            format_timeline_causal_text(&causal, selected_name),
        );
    }
}
