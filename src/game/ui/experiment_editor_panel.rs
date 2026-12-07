//! Visual Scenario & Experiment Editor + Monte Carlo Batch Dashboard (`[Shift-G]`).

use std::fmt::Write as _;

use bevy::prelude::*;

use crate::simulation::experiments::ExperimentEditorState;

use super::buttons::create_compact_button;
use super::types::{HudVisibilityState, UiButtonAction};
use super::update::{set_display_if_changed, set_text_if_changed};

/// Marker for the floating Scenario & Experiment Editor drawer root node.
#[derive(Component, Debug, Clone, Copy)]
pub struct ExperimentEditorPanel;

/// Marker for the experiment configuration & body roster text box.
#[derive(Component, Debug, Clone, Copy)]
pub struct ExperimentConfigText;

/// Marker for the Monte Carlo batch distribution statistics readout.
#[derive(Component, Debug, Clone, Copy)]
pub struct ExperimentStatsText;

/// Marker for the side-by-side Run A vs Run B comparison readout.
#[derive(Component, Debug, Clone, Copy)]
pub struct ExperimentCompareText;

/// Formats the active experiment configuration, seed, constants, and body roster.
#[must_use]
pub fn format_experiment_config_text(state: &ExperimentEditorState) -> String {
    let d = &state.definition;
    let mut out = format!(
        "EXPERIMENT: {} [{}]\n\
         Seed: {} | Runs: {} | Horizon: {:.0} yr | Sweep: {} ({:.2}..{:.2})\n\
         Constants: G={:.2}× | L={:.2}× | Comet Swarm: {} | Bodies: {}\n",
        d.name,
        d.template.label(),
        d.base_seed,
        d.ensemble_runs,
        d.duration_years,
        d.sweep_axis.label(),
        d.sweep_min,
        d.sweep_max,
        d.constants.gravity_scale,
        d.constants.stellar_luminosity_scale,
        d.constants.comet_swarm_count,
        d.bodies.len()
    );
    for b in d.bodies.iter().take(5) {
        let _ = writeln!(
            out,
            "  • {} [{:?}] a={:.2} AU, e={:.2}, i={:.1}°",
            b.name, b.body_type, b.semi_major_axis_au, b.eccentricity, b.inclination_deg
        );
    }
    out.trim_end().to_string()
}

/// Formats the Monte Carlo / parameter-grid statistical distribution dashboard.
#[must_use]
pub fn format_experiment_stats_text(state: &ExperimentEditorState) -> String {
    let Some(ref s) = state.last_batch_stats else {
        return "MONTE CARLO STATISTICAL DASHBOARD:\n  Click [📊 Run Batch] to execute headless ensemble runs and compute survival distributions."
            .to_string();
    };
    format!(
        "MONTE CARLO DISTRIBUTION ({} Runs):\n\
         Surviving Planets — Mean: {:.2} | Median: {:.1} | p10: {:.1} | p90: {:.1}\n\
         Full-Survival Rate: {:.0}% | Mean Habitable Worlds: {:.2} | Mean e: {:.4}\n\
         Total Mergers: {} | Total Ejections: {}",
        s.total_runs,
        s.mean_surviving_planets,
        s.median_surviving_planets,
        s.p10_surviving_planets,
        s.p90_surviving_planets,
        s.full_survival_rate * 100.0,
        s.mean_habitable_worlds,
        s.mean_eccentricity,
        s.total_mergers,
        s.total_ejections
    )
}

/// Formats the side-by-side Run A vs Run B outcome comparison.
#[must_use]
pub fn format_experiment_compare_text(state: &ExperimentEditorState) -> String {
    let (Some(ia), Some(ib)) = (state.compare_run_a, state.compare_run_b) else {
        return "SIDE-BY-SIDE RUN COMPARISON:\n  Run a batch (N >= 2) to compare Run #0 vs final run."
            .to_string();
    };
    let (Some(a), Some(b)) = (state.last_batch_runs.get(ia), state.last_batch_runs.get(ib)) else {
        return "SIDE-BY-SIDE RUN COMPARISON:\n  Awaiting batch results.".to_string();
    };
    format!(
        "SIDE-BY-SIDE COMPARISON: Run #{} (seed {}) vs Run #{} (seed {})\n\
         Surviving Planets: {} vs {} | Habitable: {} vs {} | Mergers: {} vs {} | Ejections: {} vs {}\n\
         Mean e: {:.4} vs {:.4} | Inner Rocky: {:.0}% vs {:.0}% | Outer Volatiles: {:.0}% vs {:.0}%",
        a.run_index,
        a.seed,
        b.run_index,
        b.seed,
        a.surviving_planets,
        b.surviving_planets,
        a.habitable_worlds,
        b.habitable_worlds,
        a.mergers_count,
        b.mergers_count,
        a.ejected_planets,
        b.ejected_planets,
        a.mean_eccentricity,
        b.mean_eccentricity,
        a.inner_rocky_fraction * 100.0,
        b.inner_rocky_fraction * 100.0,
        a.outer_volatile_fraction * 100.0,
        b.outer_volatile_fraction * 100.0
    )
}

/// Spawns the floating Scenario & Experiment Editor drawer (`[Shift-G]`).
pub fn spawn_experiment_editor_panel(root: &mut ChildSpawnerCommands) {
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(14.0),
            top: Val::Px(64.0),
            width: Val::Px(530.0),
            max_width: Val::Percent(48.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(7.0),
            padding: UiRect::all(Val::Px(11.0)),
            border: UiRect::all(Val::Px(1.5)),
            display: Display::None,
            ..default()
        },
        BackgroundColor(Color::srgba(0.03, 0.045, 0.095, 0.95)),
        BorderColor::all(Color::srgba(0.70, 0.50, 1.0, 0.88)),
        ZIndex(63),
        ExperimentEditorPanel,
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
                    Text::new("🧪 SCENARIO & EXPERIMENT LAB / MONTE CARLO [Shift-G]"),
                    TextFont {
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.82, 0.65, 1.0)),
                    Pickable::IGNORE,
                ));
                create_compact_button(
                    hdr,
                    UiButtonAction::ToggleExperimentEditorPanel,
                    "✕",
                    Color::srgba(0.28, 0.08, 0.12, 0.9),
                    Color::srgb(0.95, 0.40, 0.45),
                );
            });

        spawn_experiment_toolbar(panel);

        spawn_exp_box(
            panel,
            "EXPERIMENT CONFIGURATION",
            Color::srgb(0.85, 0.92, 1.0),
            Color::srgba(0.35, 0.65, 0.95, 0.50),
            ExperimentConfigText,
        );
        spawn_exp_box(
            panel,
            "MONTE CARLO STATISTICAL DASHBOARD",
            Color::srgb(0.70, 0.98, 0.84),
            Color::srgba(0.32, 0.80, 0.62, 0.50),
            ExperimentStatsText,
        );
        spawn_exp_box(
            panel,
            "SIDE-BY-SIDE RUN COMPARISON",
            Color::srgb(0.95, 0.88, 0.65),
            Color::srgba(0.80, 0.62, 0.30, 0.50),
            ExperimentCompareText,
        );
    });
}

fn spawn_experiment_toolbar(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(4.0),
            row_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|bar| {
            create_compact_button(
                bar,
                UiButtonAction::ExperimentCycleTemplate,
                "📋 Template",
                Color::srgba(0.14, 0.08, 0.24, 0.92),
                Color::srgb(0.80, 0.55, 1.0),
            );
            create_compact_button(
                bar,
                UiButtonAction::ExperimentCycleSweepAxis,
                "📐 Sweep Axis",
                Color::srgba(0.08, 0.16, 0.26, 0.92),
                Color::srgb(0.45, 0.85, 1.0),
            );
            create_compact_button(
                bar,
                UiButtonAction::ExperimentBumpSeed,
                "🎲 Seed +1",
                Color::srgba(0.14, 0.14, 0.18, 0.92),
                Color::srgb(0.82, 0.85, 0.92),
            );
            create_compact_button(
                bar,
                UiButtonAction::ExperimentCycleRuns,
                "🔁 Runs",
                Color::srgba(0.14, 0.14, 0.18, 0.92),
                Color::srgb(0.82, 0.85, 0.92),
            );
            create_compact_button(
                bar,
                UiButtonAction::ExperimentAddComets,
                "☄️ +5 Comets",
                Color::srgba(0.18, 0.12, 0.06, 0.92),
                Color::srgb(1.0, 0.72, 0.35),
            );
            create_compact_button(
                bar,
                UiButtonAction::ExperimentLaunchSingleRun,
                "▶ Launch 3D",
                Color::srgba(0.06, 0.24, 0.16, 0.92),
                Color::srgb(0.35, 0.98, 0.68),
            );
            create_compact_button(
                bar,
                UiButtonAction::ExperimentRunBatch,
                "📊 Run Batch",
                Color::srgba(0.06, 0.20, 0.28, 0.92),
                Color::srgb(0.40, 0.92, 1.0),
            );
            create_compact_button(
                bar,
                UiButtonAction::ExperimentSavePackage,
                "📦 Save Pkg",
                Color::srgba(0.18, 0.14, 0.06, 0.92),
                Color::srgb(0.95, 0.80, 0.38),
            );
            create_compact_button(
                bar,
                UiButtonAction::ExperimentExportBatch,
                "💾 Export CSV",
                Color::srgba(0.05, 0.22, 0.20, 0.92),
                Color::srgb(0.38, 0.95, 0.80),
            );
        });
}

fn spawn_exp_box<M: Component>(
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

/// Synchronizes the Experiment Editor drawer visibility and live readouts.
#[allow(
    clippy::type_complexity,
    reason = "Disjoint UI text queries for experiment config, batch stats, and comparison"
)]
pub fn update_experiment_editor_panel_ui(
    editor: Option<Res<ExperimentEditorState>>,
    hud_visibility: Res<HudVisibilityState>,
    mut panel_query: Query<&mut Node, With<ExperimentEditorPanel>>,
    mut config_text: Query<
        &mut Text,
        (
            With<ExperimentConfigText>,
            Without<ExperimentStatsText>,
            Without<ExperimentCompareText>,
        ),
    >,
    mut stats_text: Query<
        &mut Text,
        (
            With<ExperimentStatsText>,
            Without<ExperimentConfigText>,
            Without<ExperimentCompareText>,
        ),
    >,
    mut cmp_text: Query<
        &mut Text,
        (
            With<ExperimentCompareText>,
            Without<ExperimentConfigText>,
            Without<ExperimentStatsText>,
        ),
    >,
) {
    let Some(editor) = editor else {
        return;
    };
    let visible = editor.is_open && !hud_visibility.is_full_screen_clean;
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

    if let Ok(mut text) = config_text.single_mut() {
        set_text_if_changed(&mut text, format_experiment_config_text(&editor));
    }
    if let Ok(mut text) = stats_text.single_mut() {
        set_text_if_changed(&mut text, format_experiment_stats_text(&editor));
    }
    if let Ok(mut text) = cmp_text.single_mut() {
        set_text_if_changed(&mut text, format_experiment_compare_text(&editor));
    }
}
