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
use super::window_frame::{
    DraggableWindowRoot, draggable_title_bar_bundle, spawn_drag_grip_dots,
    spawn_window_dock_reset_button,
};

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
    let branches = tree.branch_names().join(", ");
    let selected_id = tree.effective_selected_id();
    let mut out = format!(
        "ACTIVE BRANCH: {} | ALL BRANCHES: [{}]\n\
         SNAPSHOTS: {}/32 (RAM — use [Save Snap] for disk) | MODE: {}\n",
        tree.active_branch,
        branches,
        tree.nodes.len(),
        auto_status
    );
    if tree.nodes.is_empty() {
        out.push_str("  No snapshots yet — click [+ Snapshot] to save a rewind point.");
        return out;
    }
    let start = tree.nodes.len().saturating_sub(7);
    for node in tree.nodes.iter().skip(start) {
        let active = if tree.active_node_id == Some(node.id) {
            "▶"
        } else {
            " "
        };
        let target = if selected_id == Some(node.id) {
            "🎯"
        } else {
            "  "
        };
        let cmp = match (
            tree.compare_node_a == Some(node.id),
            tree.compare_node_b == Some(node.id),
        ) {
            (true, true) => "[A=B]",
            (true, false) => "[A]  ",
            (false, true) => "[B]  ",
            (false, false) => "     ",
        };
        let parent_tag = node
            .parent_id
            .map_or_else(|| "root".to_string(), |p| format!("←#{p}"));
        let _ = writeln!(
            out,
            "{active}{target} #{:<2} {cmp} [{} {parent_tag}] @ {:.1} yr | {}P {}M {}H {}Civ",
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

/// Formats the side-by-side comparison table and body-level diff between Compare A and Compare B.
#[must_use]
pub fn format_timeline_comparison_text(tree: &TimelineBranchTree) -> String {
    let Some((a, b, d)) = tree.compare_selected() else {
        return "TIMELINE COMPARISON (A vs B):\n  Capture at least 2 snapshots (or fork a branch) to compare outcomes."
            .to_string();
    };
    if a.id == b.id {
        return format!(
            "TIMELINE COMPARISON: [A] #{} == [B] #{}\n  Use [◀ A / A ▶] and [◀ B / B ▶] (or capture another snapshot) to pick 2 different snapshots.",
            a.id, b.id
        );
    }
    let body_diff = format_body_level_diff(a, b);
    format!(
        "TIMELINE COMPARISON: [A] #{} ({})  vs  [B] #{} ({})\n\
         METRIC          |   SLOT A   |   SLOT B   |   CHANGE\n\
         Epoch (yr)      | {:>10.1} | {:>10.1} | {:>+9.1}\n\
         Total Bodies    | {:>10} | {:>10} | {:>+9}\n\
         Planets / Moons | {:>4}P / {:>2}M | {:>4}P / {:>2}M | {:>+3}P / {:>+2}M\n\
         Habitable / Civ | {:>4}H / {:>2}C | {:>4}H / {:>2}C | {:>+3}H / {:>+2}C\n\
         Bio Health / Div| {:>3}W {:>3.0}%/{:>3.0}% | {:>3}W {:>3.0}%/{:>3.0}% | {:+.0}%/{:+.0}%\n\
         Extinctions     | {:>10} | {:>10} | {:>+9}\n\
         Max Kardashev   | {:>10.2} | {:>10.2} | {:>+9.2}\n\
         Mean Eccentric. | {:>10.4} | {:>10.4} | {:>+9.4}\n\
         {body_diff}",
        a.id,
        a.branch_name,
        b.id,
        b.branch_name,
        a.epoch_yr,
        b.epoch_yr,
        d.epoch_delta_yr,
        a.summary.body_count,
        b.summary.body_count,
        d.body_delta,
        a.summary.planet_count,
        a.summary.moon_count,
        b.summary.planet_count,
        b.summary.moon_count,
        d.planet_delta,
        d.moon_delta,
        a.summary.habitable_worlds,
        a.summary.total_civilizations,
        b.summary.habitable_worlds,
        b.summary.total_civilizations,
        d.habitable_delta,
        d.civ_delta,
        a.summary.evolved_worlds,
        a.summary.mean_ecosystem_health * 100.0,
        a.summary.mean_biodiversity * 100.0,
        b.summary.evolved_worlds,
        b.summary.mean_ecosystem_health * 100.0,
        b.summary.mean_biodiversity * 100.0,
        d.mean_ecosystem_health_delta * 100.0,
        d.mean_biodiversity_delta * 100.0,
        a.summary.total_extinctions,
        b.summary.total_extinctions,
        d.total_extinctions_delta,
        a.summary.max_kardashev,
        b.summary.max_kardashev,
        d.max_kardashev_delta,
        a.summary.mean_eccentricity,
        b.summary.mean_eccentricity,
        d.mean_eccentricity_delta,
    )
}

fn format_body_level_diff(
    a: &crate::simulation::timeline::SnapshotNode,
    b: &crate::simulation::timeline::SnapshotNode,
) -> String {
    let lost: Vec<&str> = a
        .save_data
        .bodies
        .iter()
        .filter(|ba| !b.save_data.bodies.iter().any(|bb| bb.name == ba.name))
        .map(|ba| ba.name.as_str())
        .take(4)
        .collect();
    let gained: Vec<&str> = b
        .save_data
        .bodies
        .iter()
        .filter(|bb| !a.save_data.bodies.iter().any(|ba| ba.name == bb.name))
        .map(|bb| bb.name.as_str())
        .take(4)
        .collect();

    let mut biggest_temp: Option<(&str, f64, f64)> = None;
    let mut biosphere_changes = Vec::new();
    for ba in &a.save_data.bodies {
        if !ba.body_type.is_planet()
            && ba.body_type != crate::simulation::components::BodyType::Moon
        {
            continue;
        }
        if let Some(bb) = b
            .save_data
            .bodies
            .iter()
            .find(|bb| match (ba.save_id, bb.save_id) {
                (Some(a_id), Some(b_id)) => a_id == b_id,
                _ => ba.name == bb.name,
            })
        {
            let delta = (bb.temperature - ba.temperature).abs();
            if delta >= 1.0 && biggest_temp.is_none_or(|(_, ta, tb)| delta > (tb - ta).abs()) {
                biggest_temp = Some((ba.name.as_str(), ba.temperature, bb.temperature));
            }
            let evo_a = a.save_data.biosphere_evolution_for_body(ba);
            let evo_b = b.save_data.biosphere_evolution_for_body(bb);
            if let (Some(evo_a), Some(evo_b)) = (evo_a, evo_b) {
                let health_delta = evo_b.ecosystem_health - evo_a.ecosystem_health;
                let biodiversity_delta = evo_b.biodiversity_index - evo_a.biodiversity_index;
                if evo_a.dominant_era != evo_b.dominant_era
                    || evo_a.extinction_events_count != evo_b.extinction_events_count
                    || health_delta.abs() >= 0.05
                    || biodiversity_delta.abs() >= 0.05
                {
                    let mut change = format!(
                        "{} {}→{}",
                        ba.name,
                        evo_a.dominant_era.label(),
                        evo_b.dominant_era.label()
                    );
                    if health_delta.abs() >= 0.05 {
                        let _ = write!(
                            change,
                            ", health {:.0}%→{:.0}%",
                            evo_a.ecosystem_health * 100.0,
                            evo_b.ecosystem_health * 100.0
                        );
                    }
                    if biodiversity_delta.abs() >= 0.05 {
                        let _ = write!(
                            change,
                            ", biodiversity {:.0}%→{:.0}%",
                            evo_a.biodiversity_index * 100.0,
                            evo_b.biodiversity_index * 100.0
                        );
                    }
                    if evo_a.extinction_events_count != evo_b.extinction_events_count {
                        let _ = write!(
                            change,
                            ", extinctions {:+}",
                            i64::from(evo_b.extinction_events_count)
                                - i64::from(evo_a.extinction_events_count)
                        );
                    }
                    biosphere_changes.push(change);
                }
            } else if evo_a.is_some() != evo_b.is_some() {
                biosphere_changes.push(format!(
                    "{} biosphere evolution {}",
                    ba.name,
                    if evo_b.is_some() {
                        "began"
                    } else {
                        "state unavailable"
                    }
                ));
            }
        }
    }

    let mut parts = Vec::new();
    if !lost.is_empty() {
        parts.push(format!("Lost in B: {}", lost.join(", ")));
    }
    if !gained.is_empty() {
        parts.push(format!("New in B: {}", gained.join(", ")));
    }
    if let Some((name, ta, tb)) = biggest_temp {
        parts.push(format!(
            "Temp shift: {name} {:.0}K→{:.0}K ({:+.0}K)",
            ta,
            tb,
            tb - ta
        ));
    }
    if !biosphere_changes.is_empty() {
        parts.push(format!(
            "Biosphere changes: {}",
            biosphere_changes
                .iter()
                .take(3)
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join("; ")
        ));
        if biosphere_changes.len() > 3 {
            parts.push(format!("+{} more worlds", biosphere_changes.len() - 3));
        }
    }
    if parts.is_empty() {
        "BODY DIFF: No body losses, gains, major temperature shifts, or biosphere changes."
            .to_string()
    } else {
        format!("BODY DIFF: {}", parts.join(" | "))
    }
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
            let joined: Vec<String> = ev
                .cause_ids
                .iter()
                .map(|cause_id| {
                    causal
                        .events
                        .iter()
                        .find(|cause| cause.id == *cause_id)
                        .map_or_else(
                            || format!("#{cause_id}"),
                            |cause| format!("#{} {}", cause.id, cause.title),
                        )
                })
                .collect();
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
    let root_node = Node {
        position_type: PositionType::Absolute,
        right: Val::Px(14.0),
        top: Val::Px(64.0),
        width: Val::Px(510.0),
        max_width: Val::Percent(46.0),
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(7.0),
        padding: UiRect::all(Val::Px(11.0)),
        border: UiRect::all(Val::Px(1.5)),
        border_radius: BorderRadius::all(Val::Px(6.0)),
        display: Display::None,
        ..default()
    };
    root.spawn((
        DraggableWindowRoot::from_node(&root_node),
        bevy::ui::FocusPolicy::Block,
        root_node,
        BackgroundColor(Color::srgba(0.03, 0.05, 0.10, 0.94)),
        BorderColor::all(Color::srgba(0.35, 0.85, 0.72, 0.88)),
        ZIndex(62),
        TimelinePanel,
    ))
    .with_children(|panel| {
        // Header row
        panel
            .spawn(draggable_title_bar_bundle())
            .with_children(|hdr| {
                hdr.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(6.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|left| {
                    spawn_drag_grip_dots(left, Color::srgb(0.45, 0.95, 0.82));
                    left.spawn((
                        Text::new("🌳 TIMELINE BRANCHES, REWIND & CAUSAL HISTORY [Shift-Y]"),
                        TextFont {
                            font_size: FontSize::Px(12.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.45, 0.95, 0.82)),
                        Pickable::IGNORE,
                    ));
                });
                hdr.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|btns| {
                    spawn_window_dock_reset_button(btns);
                    create_compact_button(
                        btns,
                        UiButtonAction::ToggleTimelinePanel,
                        "✕",
                        Color::srgba(0.28, 0.08, 0.12, 0.9),
                        Color::srgb(0.95, 0.40, 0.45),
                    );
                });
            });

        // Action toolbars (Capture/Save, Branch & Snapshot Navigation, Compare A/B Pickers)
        spawn_timeline_toolbars(panel);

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

fn spawn_timeline_toolbars(panel: &mut ChildSpawnerCommands) {
    // Row 1: Capture & Storage
    spawn_timeline_toolbar_row(panel, |bar| {
        create_compact_button(
            bar,
            UiButtonAction::TimelineCaptureSnapshot,
            "📸 + Snapshot",
            Color::srgba(0.06, 0.22, 0.18, 0.92),
            Color::srgb(0.35, 0.95, 0.75),
        );
        create_compact_button(
            bar,
            UiButtonAction::TimelineToggleAutoSnapshot,
            "⏱ Auto (100 yr)",
            Color::srgba(0.10, 0.14, 0.20, 0.92),
            Color::srgb(0.65, 0.80, 0.95),
        );
        create_compact_button(
            bar,
            UiButtonAction::TimelineSaveSelectedToDisk,
            "💾 Save Snap",
            Color::srgba(0.08, 0.18, 0.14, 0.92),
            Color::srgb(0.45, 0.90, 0.65),
        );
    });

    // Row 2: Branch & Snapshot Navigation + Jump/Fork
    spawn_timeline_toolbar_row(panel, |bar| {
        create_compact_button(
            bar,
            UiButtonAction::TimelineCycleBranch,
            "🌿 Branch ▶",
            Color::srgba(0.08, 0.20, 0.28, 0.92),
            Color::srgb(0.42, 0.88, 1.0),
        );
        create_compact_button(
            bar,
            UiButtonAction::TimelineSelectSnapshot(-1),
            "◀ Snap",
            Color::srgba(0.12, 0.14, 0.22, 0.92),
            Color::srgb(0.70, 0.82, 0.98),
        );
        create_compact_button(
            bar,
            UiButtonAction::TimelineSelectSnapshot(1),
            "Snap ▶",
            Color::srgba(0.12, 0.14, 0.22, 0.92),
            Color::srgb(0.70, 0.82, 0.98),
        );
        create_compact_button(
            bar,
            UiButtonAction::TimelineRewindPrevious,
            "⏪ Jump/Rewind",
            Color::srgba(0.18, 0.14, 0.06, 0.92),
            Color::srgb(0.98, 0.78, 0.35),
        );
        create_compact_button(
            bar,
            UiButtonAction::TimelineForkBranch,
            "🌿 Fork Here",
            Color::srgba(0.08, 0.22, 0.26, 0.92),
            Color::srgb(0.42, 0.94, 0.92),
        );
    });

    // Row 3: Compare A / B Pickers
    spawn_timeline_toolbar_row(panel, |bar| {
        create_compact_button(
            bar,
            UiButtonAction::TimelineCycleCompareA(-1),
            "◀ A",
            Color::srgba(0.16, 0.10, 0.24, 0.92),
            Color::srgb(0.80, 0.58, 1.0),
        );
        create_compact_button(
            bar,
            UiButtonAction::TimelineCycleCompareA(1),
            "A ▶",
            Color::srgba(0.16, 0.10, 0.24, 0.92),
            Color::srgb(0.80, 0.58, 1.0),
        );
        create_compact_button(
            bar,
            UiButtonAction::TimelineCycleCompareB(-1),
            "◀ B",
            Color::srgba(0.18, 0.10, 0.26, 0.92),
            Color::srgb(0.90, 0.62, 1.0),
        );
        create_compact_button(
            bar,
            UiButtonAction::TimelineCycleCompareB(1),
            "B ▶",
            Color::srgba(0.18, 0.10, 0.26, 0.92),
            Color::srgb(0.90, 0.62, 1.0),
        );
        create_compact_button(
            bar,
            UiButtonAction::TimelineCompareRootLatest,
            "⚖️ Root↔Latest",
            Color::srgba(0.20, 0.12, 0.28, 0.92),
            Color::srgb(0.88, 0.68, 1.0),
        );
    });
}

fn spawn_timeline_toolbar_row(
    panel: &mut ChildSpawnerCommands,
    build: impl FnOnce(&mut ChildSpawnerCommands),
) {
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(4.0),
            row_gap: Val::Px(3.0),
            ..default()
        })
        .with_children(build);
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
