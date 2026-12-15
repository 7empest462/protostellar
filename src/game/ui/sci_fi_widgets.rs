//! Reusable native `bevy_ui` sci-fi widgets built on Bevy's embedded Taffy CSS Grid & Flexbox engine.
//!
//! Provides consistent, tactile primitives across Protostellar's HUD drawers:
//! - [`css_grid_node`] for razor-sharp equal-column `Display::Grid` layouts
//! - [`spawn_sci_fi_slider_row`] for continuous drag sliders with a physical thumb knob
//! - [`spawn_sci_fi_toggle_row`] for tactile pill toggle switches
//! - [`spawn_segmented_tab_bar`] for aligned multi-tab selector strips
//! - [`spawn_horizontal_bar_chart_row`] for native proportional bar charts & sparklines

use bevy::prelude::*;

use crate::game::ui::types::{HudButton, UiButtonAction};

/// Builds a `Display::Grid` container with `columns` equal-width flex tracks (`1fr`) via Taffy.
#[must_use]
pub fn css_grid_node(columns: u16, col_gap_px: f32, row_gap_px: f32) -> Node {
    Node {
        display: Display::Grid,
        width: Val::Percent(100.0),
        grid_template_columns: RepeatedGridTrack::flex(columns.max(1), 1.0),
        column_gap: Val::Px(col_gap_px),
        row_gap: Val::Px(row_gap_px),
        align_items: AlignItems::Stretch,
        ..default()
    }
}

/// Spawns a tactile sci-fi slider row with label, live value readout, rounded fill track,
/// and a physical draggable thumb knob.
pub fn spawn_sci_fi_slider_row<TTrack, TFill, TThumb, TValue>(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    track_marker: TTrack,
    fill_marker: TFill,
    thumb_marker: TThumb,
    value_marker: TValue,
) where
    TTrack: Component,
    TFill: Component,
    TThumb: Component,
    TValue: Component,
{
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            width: Val::Percent(100.0),
            row_gap: Val::Px(2.0),
            ..default()
        })
        .with_children(|row| {
            row.spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                width: Val::Percent(100.0),
                ..default()
            })
            .with_children(|top| {
                top.spawn((
                    Text::new(label),
                    TextFont {
                        font_size: FontSize::Px(10.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.76, 0.88, 0.98)),
                ));
                top.spawn((
                    Text::new("—"),
                    TextFont {
                        font_size: FontSize::Px(10.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.55, 0.96, 0.82)),
                    value_marker,
                ));
            });

            row.spawn((
                track_marker,
                bevy::ui::FocusPolicy::Block,
                bevy::picking::hover::Hovered::default(),
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(14.0),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(7.0)),
                    align_items: AlignItems::Center,
                    margin: UiRect::vertical(Val::Px(3.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.06, 0.10, 0.18, 0.95)),
                BorderColor::all(Color::srgba(0.32, 0.62, 0.88, 0.65)),
            ))
            .with_children(|track| {
                track.spawn((
                    fill_marker,
                    Node {
                        width: Val::Percent(50.0),
                        height: Val::Percent(100.0),
                        border_radius: BorderRadius::all(Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.24, 0.78, 1.0, 0.85)),
                ));
                track.spawn((
                    thumb_marker,
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(50.0),
                        top: Val::Px(-3.0),
                        margin: UiRect::left(Val::Px(-8.0)),
                        width: Val::Px(16.0),
                        height: Val::Px(18.0),
                        border: UiRect::all(Val::Px(1.5)),
                        border_radius: BorderRadius::all(Val::Px(5.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.88, 0.97, 1.0)),
                    BorderColor::all(Color::srgb(0.20, 0.78, 1.0)),
                ));
            });
        });
}

/// Spawns a tactile sci-fi toggle switch row (label on left, pill switch button on right).
pub fn spawn_sci_fi_toggle_row(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    action: UiButtonAction,
    accent: Color,
) {
    parent
        .spawn((
            HudButton,
            action,
            bevy::ui::FocusPolicy::Block,
            Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(7.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.10, 0.18, 0.90)),
            BorderColor::all(accent.with_alpha(0.55)),
        ))
        .with_children(|row| {
            row.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(10.0),
                    ..default()
                },
                TextColor(accent),
                Pickable::IGNORE,
            ));
            // Compact tactile pill indicator
            row.spawn((
                Node {
                    width: Val::Px(26.0),
                    height: Val::Px(12.0),
                    padding: UiRect::all(Val::Px(1.5)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    justify_content: JustifyContent::FlexEnd,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(accent.with_alpha(0.22)),
                BorderColor::all(accent.with_alpha(0.75)),
                Pickable::IGNORE,
            ))
            .with_children(|pill| {
                pill.spawn((
                    Node {
                        width: Val::Px(8.0),
                        height: Val::Px(8.0),
                        border_radius: BorderRadius::all(Val::Px(4.0)),
                        ..default()
                    },
                    BackgroundColor(accent),
                    Pickable::IGNORE,
                ));
            });
        });
}

/// Spawns a CSS-Grid segmented tab bar with equal-width cells and consistent sci-fi styling.
pub fn spawn_segmented_tab_bar<M: Component>(
    parent: &mut ChildSpawnerCommands,
    tabs: &[(UiButtonAction, &str, Color, Option<M>)],
) {
    let cols = (tabs.len() as u16).max(1);
    parent
        .spawn(css_grid_node(cols, 3.0, 3.0))
        .with_children(|grid| {
            for (action, label, accent, _) in tabs {
                grid.spawn((
                    HudButton,
                    *action,
                    bevy::ui::FocusPolicy::Block,
                    Node {
                        padding: UiRect::axes(Val::Px(5.0), Val::Px(3.5)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(3.5)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.10, 0.18, 0.90)),
                    BorderColor::all(accent.with_alpha(0.65)),
                ))
                .with_children(|btn| {
                    btn.spawn((
                        Text::new(*label),
                        TextFont {
                            font_size: FontSize::Px(9.5),
                            ..default()
                        },
                        TextColor(*accent),
                        Pickable::IGNORE,
                    ));
                });
            }
        });
}

/// Spawns one native horizontal bar-chart / sparkline row with left name, proportional glowing bar,
/// and right numeric readout.
pub fn spawn_horizontal_bar_chart_row<TRow, TLabel, TFill, TValue>(
    parent: &mut ChildSpawnerCommands,
    row_marker: TRow,
    label_marker: TLabel,
    fill_marker: TFill,
    value_marker: TValue,
    bar_color: Color,
) where
    TRow: Component,
    TLabel: Component,
    TFill: Component,
    TValue: Component,
{
    parent
        .spawn((
            row_marker,
            Node {
                display: Display::Grid,
                width: Val::Percent(100.0),
                grid_template_columns: vec![
                    GridTrack::px(92.0),
                    GridTrack::flex(1.0),
                    GridTrack::px(122.0),
                ],
                column_gap: Val::Px(6.0),
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|row| {
            row.spawn((
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(9.5),
                    ..default()
                },
                TextColor(Color::srgb(0.86, 0.94, 1.0)),
                label_marker,
                Pickable::IGNORE,
            ));
            row.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(11.0),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(4.0)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.08, 0.15, 0.95)),
                BorderColor::all(Color::srgba(0.28, 0.55, 0.80, 0.55)),
                Pickable::IGNORE,
            ))
            .with_children(|track| {
                track.spawn((
                    fill_marker,
                    Node {
                        width: Val::Percent(0.0),
                        height: Val::Percent(100.0),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                    BackgroundColor(bar_color),
                    Pickable::IGNORE,
                ));
            });
            row.spawn((
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(9.2),
                    ..default()
                },
                TextColor(Color::srgb(0.58, 0.94, 0.86)),
                value_marker,
                Pickable::IGNORE,
            ));
        });
}
