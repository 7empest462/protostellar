//! Draggable Solar Almanac Drawer for real-date JPL J2000 Solar System ephemeris alignment.
//!
//! Lets the player step any calendar date (`-10 yr`, `-1 yr`, `-1 mo`, `📍 Today`, `+1 mo`,
//! `+1 yr`, `+10 yr`), pick from 6 historical epochs, or load the Modern Solar System in one click.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::game::ui::sci_fi_widgets::css_grid_node;
use crate::game::ui::types::{HudButton, UiButtonAction, create_compact_button};
use crate::game::ui::window_frame::{
    DraggableWindowRoot, draggable_title_bar_bundle, logical_rect_contains, spawn_drag_grip_dots,
    spawn_window_dock_reset_button,
};
use crate::simulation::scenarios::{
    ApplyCustomEphemerisDateEvent, ApplyEphemerisPresetEvent, HistoricalEphemerisPreset,
    LoadScenarioEvent, ScenarioPreset, SolarAlmanacState,
};

#[derive(Component)]
pub struct AlmanacPanelRoot;

#[derive(Component)]
pub struct AlmanacDateReadoutText;

#[derive(Component, Clone, Copy)]
pub struct AlmanacPresetButton(pub HistoricalEphemerisPreset);

#[derive(Component, Clone, Copy)]
pub enum AlmanacStepAction {
    StepMonths(i32),
    SetToday,
    LoadModernSolar,
}

/// Spawns the hidden draggable Solar Almanac drawer.
pub fn spawn_almanac_panel(parent: &mut ChildSpawnerCommands) {
    let root_node = Node {
        position_type: PositionType::Absolute,
        top: Val::Px(84.0),
        left: Val::Percent(50.0),
        margin: UiRect::left(Val::Px(-220.0)),
        width: Val::Px(440.0),
        flex_direction: FlexDirection::Column,
        padding: UiRect::all(Val::Px(10.0)),
        border: UiRect::all(Val::Px(1.5)),
        border_radius: BorderRadius::all(Val::Px(6.0)),
        display: Display::None,
        row_gap: Val::Px(7.0),
        ..default()
    };
    parent
        .spawn((
            AlmanacPanelRoot,
            DraggableWindowRoot::from_node(&root_node),
            bevy::ui::FocusPolicy::Block,
            root_node,
            BackgroundColor(Color::srgba(0.02, 0.05, 0.10, 0.96)),
            BorderColor::all(Color::srgba(0.45, 0.85, 1.0, 0.84)),
            ZIndex(69),
            Name::new("AlmanacPanel"),
        ))
        .with_children(|panel| {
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
                        spawn_drag_grip_dots(left, Color::srgb(0.55, 0.90, 1.0));
                        left.spawn((
                            Text::new("📅 SOLAR ALMANAC (JPL J2000 EPHEMERIS)"),
                            TextFont {
                                font_size: FontSize::Px(11.2),
                                ..default()
                            },
                            TextColor(Color::srgb(0.55, 0.92, 1.0)),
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
                            UiButtonAction::CycleSolarAlmanacDate,
                            "✕",
                            Color::srgba(0.22, 0.08, 0.12, 0.90),
                            Color::srgb(1.0, 0.50, 0.58),
                        );
                    });
                });

            panel.spawn((
                Text::new("Active Date: 2000-01-01 | JD 2451545.0"),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.86, 0.95, 1.0)),
                AlmanacDateReadoutText,
                Pickable::IGNORE,
            ));

            spawn_almanac_date_steppers(panel);
            spawn_almanac_preset_grid(panel);
        });
}

fn spawn_almanac_date_steppers(panel: &mut ChildSpawnerCommands) {
    let steps = [
        (AlmanacStepAction::StepMonths(-120), "-10 yr"),
        (AlmanacStepAction::StepMonths(-12), "-1 yr"),
        (AlmanacStepAction::StepMonths(-1), "-1 mo"),
        (AlmanacStepAction::SetToday, "📍 Today"),
        (AlmanacStepAction::StepMonths(1), "+1 mo"),
        (AlmanacStepAction::StepMonths(12), "+1 yr"),
        (AlmanacStepAction::StepMonths(120), "+10 yr"),
        (AlmanacStepAction::LoadModernSolar, "🪐 Load Sol"),
    ];
    panel
        .spawn(css_grid_node(4, 4.0, 4.0))
        .with_children(|grid| {
            for (act, label) in steps {
                grid.spawn((
                    HudButton,
                    act,
                    bevy::ui::FocusPolicy::Block,
                    Node {
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(4.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(3.5)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.06, 0.13, 0.22, 0.92)),
                    BorderColor::all(Color::srgba(0.42, 0.80, 1.0, 0.65)),
                ))
                .with_children(|btn| {
                    btn.spawn((
                        Text::new(label),
                        TextFont {
                            font_size: FontSize::Px(9.5),
                            ..default()
                        },
                        TextColor(Color::srgb(0.75, 0.94, 1.0)),
                        Pickable::IGNORE,
                    ));
                });
            }
        });
}

fn spawn_almanac_preset_grid(panel: &mut ChildSpawnerCommands) {
    let presets = [
        HistoricalEphemerisPreset::J2000Epoch,
        HistoricalEphemerisPreset::Voyager2Launch,
        HistoricalEphemerisPreset::Voyager2NeptuneFlyby,
        HistoricalEphemerisPreset::GreatConjunction2020,
        HistoricalEphemerisPreset::TotalSolarEclipse2024,
        HistoricalEphemerisPreset::ApophisFlyby2029,
    ];
    panel
        .spawn(css_grid_node(2, 4.0, 4.0))
        .with_children(|grid| {
            for preset in presets {
                grid.spawn((
                    HudButton,
                    AlmanacPresetButton(preset),
                    bevy::ui::FocusPolicy::Block,
                    Node {
                        padding: UiRect::axes(Val::Px(5.0), Val::Px(4.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(3.5)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.08, 0.12, 0.22, 0.92)),
                    BorderColor::all(Color::srgba(0.60, 0.78, 1.0, 0.55)),
                ))
                .with_children(|btn| {
                    btn.spawn((
                        Text::new(preset.label()),
                        TextFont {
                            font_size: FontSize::Px(9.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.92, 0.94, 1.0)),
                        Pickable::IGNORE,
                    ));
                });
            }
        });
}

/// Handles clicks on date steppers, Today, Load Solar System, and historical preset buttons.
#[allow(
    clippy::too_many_arguments,
    reason = "Dispatches custom dates, historical presets, and scenario loads from the Almanac drawer"
)]
pub fn handle_almanac_panel_interactions_system(
    mut almanac: ResMut<SolarAlmanacState>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    step_btns: Query<(&AlmanacStepAction, &ComputedNode, &UiGlobalTransform)>,
    preset_btns: Query<(&AlmanacPresetButton, &ComputedNode, &UiGlobalTransform)>,
    mut preset_events: MessageWriter<ApplyEphemerisPresetEvent>,
    mut custom_events: MessageWriter<ApplyCustomEphemerisDateEvent>,
    mut scenario_events: MessageWriter<LoadScenarioEvent>,
) {
    if !almanac.is_open || !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };

    for (act, comp, gtf) in &step_btns {
        if logical_rect_contains(cursor, comp, gtf) {
            match *act {
                AlmanacStepAction::StepMonths(delta) => {
                    almanac.step_months(delta);
                    custom_events.write(ApplyCustomEphemerisDateEvent {
                        year: almanac.year,
                        month: almanac.month,
                        day: almanac.day,
                    });
                }
                AlmanacStepAction::SetToday => {
                    almanac.set_today();
                    custom_events.write(ApplyCustomEphemerisDateEvent {
                        year: almanac.year,
                        month: almanac.month,
                        day: almanac.day,
                    });
                }
                AlmanacStepAction::LoadModernSolar => {
                    scenario_events.write(LoadScenarioEvent(ScenarioPreset::SolarNebulaMmsn));
                }
            }
            return;
        }
    }

    for (btn, comp, gtf) in &preset_btns {
        if logical_rect_contains(cursor, comp, gtf) {
            preset_events.write(ApplyEphemerisPresetEvent(btn.0));
            return;
        }
    }
}

/// Syncs Solar Almanac drawer visibility and active calendar date + Julian Date readout.
pub fn update_almanac_panel_ui(
    almanac: Res<SolarAlmanacState>,
    mut root_q: Query<&mut Node, With<AlmanacPanelRoot>>,
    mut text_q: Query<&mut Text, With<AlmanacDateReadoutText>>,
) {
    if !almanac.is_changed() {
        return;
    }
    let target = if almanac.is_open {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut root_q {
        if node.display != target {
            node.display = target;
        }
    }
    if !almanac.is_open {
        return;
    }
    let readout = format!(
        "Date: {:04}-{:02}-{:02} UTC | JD {:.1} | Click any step or preset to align planets & moons",
        almanac.year,
        almanac.month,
        almanac.day,
        almanac.julian_date(),
    );
    for mut t in &mut text_q {
        if t.0 != readout {
            t.0.clone_from(&readout);
        }
    }
}
