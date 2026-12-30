//! Quick Command Palette (`Cmd/Ctrl+K`) and Scenario Transition Fade overlay (Road to 1.0 — Stage 1C).
//!
//! Lets players fuzzy-search and trigger any major tool, panel, overlay, or scenario from the
//! keyboard or mouse without hunting through drawers, and displays a smooth transition fade
//! whenever a new scenario is loaded.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;

use crate::game::ui::types::UiButtonAction;
use crate::game::ui::widgets::hud_font_source;
use crate::simulation::scenarios::LoadScenarioEvent;

/// Maximum number of visible filtered rows inside the Command Palette modal.
pub const MAX_PALETTE_ROWS: usize = 10;

/// One searchable entry in the Quick Command Palette.
#[derive(Debug, Clone, Copy)]
pub struct CommandPaletteEntry {
    pub label: &'static str,
    pub category: &'static str,
    pub action: UiButtonAction,
}

/// Curated searchable command catalog covering tools, panels, overlays, and scenarios.
pub const COMMAND_PALETTE_ENTRIES: &[CommandPaletteEntry] = &[
    // Tools
    CommandPaletteEntry {
        label: "Undo Last Sandbox Edit [Cmd/Ctrl+Z]",
        category: "Tools",
        action: UiButtonAction::SandboxUndo,
    },
    CommandPaletteEntry {
        label: "Redo Sandbox Edit [Cmd/Ctrl+Shift+Z]",
        category: "Tools",
        action: UiButtonAction::SandboxRedo,
    },
    CommandPaletteEntry {
        label: "Capture Clean Photo PNG (Photo Mode)",
        category: "Visuals",
        action: UiButtonAction::PhotoModeCaptureCleanPng,
    },
    CommandPaletteEntry {
        label: "Replay First-Launch Quick Start Guide",
        category: "System",
        action: UiButtonAction::ReplayOnboarding,
    },
    CommandPaletteEntry {
        label: "Surface Painter Studio",
        category: "Tools",
        action: UiButtonAction::ApplySurfacePaintBrush,
    },
    CommandPaletteEntry {
        label: "Live Property Sliders",
        category: "Tools",
        action: UiButtonAction::ToggleLiveSlidersPanel,
    },
    CommandPaletteEntry {
        label: "Heating / Cooling Laser",
        category: "Tools",
        action: UiButtonAction::ToggleSurfaceLaser,
    },
    CommandPaletteEntry {
        label: "Detonate / Fragment Body",
        category: "Tools",
        action: UiButtonAction::FragmentSelectedBody,
    },
    CommandPaletteEntry {
        label: "Orbit Shaper Handles (Periapsis / Apoapsis)",
        category: "Tools",
        action: UiButtonAction::ToggleOrbitShaperHandles,
    },
    CommandPaletteEntry {
        label: "Planet Builder [P]",
        category: "Tools",
        action: UiButtonAction::TogglePlanetBuilder,
    },
    CommandPaletteEntry {
        label: "Real-World Object Catalog & 1:1 Scale",
        category: "Tools",
        action: UiButtonAction::ToggleCatalogPanel,
    },
    CommandPaletteEntry {
        label: "Slingshot Launch Mode [K]",
        category: "Tools",
        action: UiButtonAction::ToggleSlingshotMode,
    },
    // Science
    CommandPaletteEntry {
        label: "Observatory & Science Agenda [Shift-B]",
        category: "Science",
        action: UiButtonAction::ToggleObservatoryPanel,
    },
    CommandPaletteEntry {
        label: "Telemetry Graphs [F10]",
        category: "Science",
        action: UiButtonAction::ToggleTelemetryPanel,
    },
    CommandPaletteEntry {
        label: "H-R Diagram [Shift-R]",
        category: "Science",
        action: UiButtonAction::ToggleHrDiagram,
    },
    CommandPaletteEntry {
        label: "Timeline & Branching [Shift-Y]",
        category: "Science",
        action: UiButtonAction::ToggleTimelinePanel,
    },
    CommandPaletteEntry {
        label: "Experiment Editor & Monte Carlo [Shift-G]",
        category: "Science",
        action: UiButtonAction::ToggleExperimentEditorPanel,
    },
    CommandPaletteEntry {
        label: "Solar System Almanac (JPL J2000 Ephemeris)",
        category: "Science",
        action: UiButtonAction::CycleSolarAlmanacDate,
    },
    CommandPaletteEntry {
        label: "Geological Epoch Scrubber [F11]",
        category: "Science",
        action: UiButtonAction::ToggleEpochScrubberPanel,
    },
    // Visuals
    CommandPaletteEntry {
        label: "Toggle Gravity Well Fabric Overlay",
        category: "Visuals",
        action: UiButtonAction::ToggleGravityWellOverlay,
    },
    CommandPaletteEntry {
        label: "Cycle Velocity & Force Vectors Overlay",
        category: "Visuals",
        action: UiButtonAction::TogglePhysicsVectorsOverlay,
    },
    CommandPaletteEntry {
        label: "Toggle Constellation Skybox Overlay",
        category: "Visuals",
        action: UiButtonAction::ToggleConstellationsOverlay,
    },
    CommandPaletteEntry {
        label: "Stellar Neighborhood & Nearby Supernovae",
        category: "Visuals",
        action: UiButtonAction::ToggleNeighborhoodPanel,
    },
    CommandPaletteEntry {
        label: "Toggle Cinema / Clean View Mode [`]",
        category: "Visuals",
        action: UiButtonAction::ToggleFullScreenHud,
    },
    CommandPaletteEntry {
        label: "Cycle Orbit Lines [Y]",
        category: "Visuals",
        action: UiButtonAction::ToggleOrbitMode,
    },
    // Campaign & Scenarios
    CommandPaletteEntry {
        label: "Open Scenario Presets Browser",
        category: "Scenarios",
        action: UiButtonAction::ToggleScenariosPanel,
    },
    CommandPaletteEntry {
        label: "Campaign Chapters [Shift-M]",
        category: "Campaign",
        action: UiButtonAction::ToggleCampaignPanel,
    },
    CommandPaletteEntry {
        label: "Galactic Star Map [Shift-J]",
        category: "Campaign",
        action: UiButtonAction::ToggleGalaxyMapPanel,
    },
    CommandPaletteEntry {
        label: "Scenario: Solar Nebula (MMSN)",
        category: "Scenarios",
        action: UiButtonAction::LoadScenarioSolar,
    },
    CommandPaletteEntry {
        label: "Scenario: TRAPPIST-1 Seven Resonant Earths",
        category: "Scenarios",
        action: UiButtonAction::LoadScenarioTrappist,
    },
    CommandPaletteEntry {
        label: "Scenario: Sagittarius A* Supermassive Black Hole",
        category: "Scenarios",
        action: UiButtonAction::LoadScenarioSagittariusAStar,
    },
    CommandPaletteEntry {
        label: "Scenario: Milkomeda Galactic Collision",
        category: "Scenarios",
        action: UiButtonAction::LoadScenarioGalacticCollision,
    },
    CommandPaletteEntry {
        label: "Scenario: Tidal Disruption Event (TDE)",
        category: "Scenarios",
        action: UiButtonAction::LoadScenarioTidalDisruption,
    },
    CommandPaletteEntry {
        label: "Scenario: Dying Sun Exodus",
        category: "Scenarios",
        action: UiButtonAction::LoadScenarioDyingSunExodus,
    },
    CommandPaletteEntry {
        label: "Scenario: Neutron Star–Black Hole Merger",
        category: "Scenarios",
        action: UiButtonAction::LoadScenarioNeutronStarBlackHoleMerger,
    },
    CommandPaletteEntry {
        label: "Scenario: Big Bang, Inflation & Little Red Dots",
        category: "Scenarios",
        action: UiButtonAction::LoadScenarioBigBangCosmology,
    },
    CommandPaletteEntry {
        label: "Scenario: First Galaxies (z = 6 -> 1 Protogalaxy Mergers)",
        category: "Scenarios",
        action: UiButtonAction::LoadScenarioFirstGalaxies,
    },
    CommandPaletteEntry {
        label: "Scenario: Globular Cluster Core Collapse",
        category: "Scenarios",
        action: UiButtonAction::LoadScenarioGlobularClusterCoreCollapse,
    },
    CommandPaletteEntry {
        label: "Scenario: Degenerate & Black Hole Era (10^14 -> 10^100 yr)",
        category: "Scenarios",
        action: UiButtonAction::LoadScenarioDegenerateBlackHoleEra,
    },
    // System
    CommandPaletteEntry {
        label: "Settings & Display Units",
        category: "System",
        action: UiButtonAction::ToggleSettingsPanel,
    },
    CommandPaletteEntry {
        label: "Return to Main Menu / Title Screen",
        category: "System",
        action: UiButtonAction::OpenTitleScreen,
    },
    CommandPaletteEntry {
        label: "Saves & Slots Manager",
        category: "System",
        action: UiButtonAction::ToggleSavesPanel,
    },
    CommandPaletteEntry {
        label: "Quick Save [F12]",
        category: "System",
        action: UiButtonAction::QuickSave,
    },
    CommandPaletteEntry {
        label: "Toggle Pause / Resume [Space]",
        category: "System",
        action: UiButtonAction::TimePause,
    },
    CommandPaletteEntry {
        label: "Toggle Reverse Time Direction",
        category: "System",
        action: UiButtonAction::TimeToggleDirection,
    },
    CommandPaletteEntry {
        label: "Reset Floating Window Layout",
        category: "System",
        action: UiButtonAction::ResetWindowLayout,
    },
];

/// Filters `COMMAND_PALETTE_ENTRIES` by case-insensitive substring match on label or category.
pub fn filter_command_palette_entries(query: &str) -> Vec<&'static CommandPaletteEntry> {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return COMMAND_PALETTE_ENTRIES.iter().collect();
    }
    COMMAND_PALETTE_ENTRIES
        .iter()
        .filter(|entry| {
            entry.label.to_ascii_lowercase().contains(&needle)
                || entry.category.to_ascii_lowercase().contains(&needle)
        })
        .collect()
}

/// Runtime state for the Quick Command Palette (`Cmd/Ctrl+K`).
#[derive(Resource, Debug, Clone, Default)]
pub struct CommandPaletteState {
    pub is_open: bool,
    pub query: String,
    pub selected_index: usize,
    /// Queued action selected from the palette to be dispatched by `handle_ui_button_interactions`.
    pub pending_action: Option<UiButtonAction>,
}

impl CommandPaletteState {
    pub fn toggle(&mut self) {
        self.is_open = !self.is_open;
        if self.is_open {
            self.query.clear();
            self.selected_index = 0;
        }
    }

    pub fn close(&mut self) {
        self.is_open = false;
        self.query.clear();
        self.selected_index = 0;
    }
}

/// Smooth full-screen transition fade played briefly when loading a new scenario.
#[derive(Resource, Debug, Clone, Default)]
pub struct ScenarioTransitionFade {
    pub alpha: f32,
    pub label: String,
}

#[derive(Component)]
pub struct CommandPaletteRoot;

#[derive(Component)]
pub struct CommandPaletteQueryText;

#[derive(Component, Clone, Copy)]
pub struct CommandPaletteRow(pub usize);

#[derive(Component, Clone, Copy)]
pub struct CommandPaletteRowText(pub usize);

#[derive(Component)]
pub struct ScenarioTransitionRoot;

#[derive(Component)]
pub struct ScenarioTransitionLabel;

/// Spawns the Quick Command Palette modal and Scenario Transition Fade overlay.
pub fn spawn_command_palette_and_transition_overlay(mut commands: Commands) {
    let font = hud_font_source();
    commands
        .spawn((
            CommandPaletteRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                top: Val::Px(0.0),
                bottom: Val::Px(0.0),
                display: Display::None,
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::FlexStart,
                align_items: AlignItems::Center,
                padding: UiRect::top(Val::Px(96.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.01, 0.02, 0.05, 0.55)),
            ZIndex(215),
            Name::new("CommandPaletteRoot"),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(500.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(14.0)),
                    row_gap: Val::Px(5.0),
                    border: UiRect::all(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.04, 0.09, 0.96)),
                BorderColor::all(Color::srgba(0.32, 0.78, 1.0, 0.85)),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new("🔍 QUICK COMMAND PALETTE  [↑/↓ Select · Enter Run · Esc Close]"),
                    TextFont {
                        font: font.clone(),
                        font_size: FontSize::Px(10.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.45, 0.86, 1.0)),
                ));
                card.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        margin: UiRect::bottom(Val::Px(4.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.04, 0.08, 0.16, 0.95)),
                    BorderColor::all(Color::srgba(0.35, 0.82, 1.0, 0.70)),
                ))
                .with_children(|input_box| {
                    input_box.spawn((
                        CommandPaletteQueryText,
                        Text::new("> Type to search tools, panels, or scenarios..."),
                        TextFont {
                            font: font.clone(),
                            font_size: FontSize::Px(12.5),
                            ..default()
                        },
                        TextColor(Color::srgb(0.88, 0.96, 1.0)),
                    ));
                });

                for idx in 0..MAX_PALETTE_ROWS {
                    card.spawn((
                        bevy::ui_widgets::Button,
                        bevy::picking::hover::Hovered::default(),
                        CommandPaletteRow(idx),
                        Node {
                            width: Val::Percent(100.0),
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            display: Display::Flex,
                            justify_content: JustifyContent::FlexStart,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.04, 0.08, 0.14, 0.88)),
                        BorderColor::all(Color::srgba(0.20, 0.42, 0.68, 0.45)),
                    ))
                    .with_children(|row| {
                        row.spawn((
                            CommandPaletteRowText(idx),
                            Text::new(""),
                            TextFont {
                                font: font.clone(),
                                font_size: FontSize::Px(11.5),
                                ..default()
                            },
                            TextColor(Color::srgb(0.82, 0.93, 1.0)),
                            Pickable::IGNORE,
                        ));
                    });
                }
            });
        });

    commands
        .spawn((
            ScenarioTransitionRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                top: Val::Px(0.0),
                bottom: Val::Px(0.0),
                display: Display::None,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.01, 0.02, 0.05, 0.0)),
            ZIndex(210),
            Pickable::IGNORE,
            Name::new("ScenarioTransitionRoot"),
        ))
        .with_children(|overlay| {
            overlay.spawn((
                ScenarioTransitionLabel,
                Text::new(""),
                TextFont {
                    font,
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(Color::srgb(0.65, 0.92, 1.0)),
                Pickable::IGNORE,
            ));
        });
}

fn process_palette_keyboard_events(
    palette: &mut CommandPaletteState,
    key_events: &mut MessageReader<KeyboardInput>,
) -> Option<Vec<&'static CommandPaletteEntry>> {
    let mut matches = filter_command_palette_entries(&palette.query);
    for ev in key_events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        match ev.key_code {
            KeyCode::Escape => {
                palette.close();
                return None;
            }
            KeyCode::Backspace => {
                palette.query.pop();
                palette.selected_index = 0;
                matches = filter_command_palette_entries(&palette.query);
            }
            KeyCode::ArrowDown => {
                let count = matches.len().min(MAX_PALETTE_ROWS);
                if count > 0 {
                    palette.selected_index = (palette.selected_index + 1) % count;
                }
            }
            KeyCode::ArrowUp => {
                let count = matches.len().min(MAX_PALETTE_ROWS);
                if count > 0 {
                    palette.selected_index = (palette.selected_index + count - 1) % count;
                }
            }
            KeyCode::Enter => {
                if let Some(entry) = matches.get(palette.selected_index) {
                    palette.pending_action = Some(entry.action);
                    palette.close();
                    return None;
                }
            }
            _ => {
                if let Key::Character(ref s) = ev.logical_key
                    && palette.query.len() < 40
                {
                    for ch in s.chars() {
                        if ch.is_ascii_graphic() || ch == ' ' {
                            palette.query.push(ch);
                        }
                    }
                    palette.selected_index = 0;
                    matches = filter_command_palette_entries(&palette.query);
                }
            }
        }
    }
    Some(matches)
}

/// Handles `Cmd/Ctrl+K` toggle, keyboard filtering/navigation, and click execution for the Command Palette.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Coordinates keyboard input, row clicks, and UI readout synchronization for the command palette"
)]
pub fn update_command_palette_system(
    mut commands: Commands,
    mut palette: ResMut<CommandPaletteState>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut key_events: MessageReader<KeyboardInput>,
    mut root_q: Query<&mut Node, (With<CommandPaletteRoot>, Without<CommandPaletteRow>)>,
    mut query_text_q: Query<
        &mut Text,
        (
            With<CommandPaletteQueryText>,
            Without<CommandPaletteRowText>,
        ),
    >,
    mut rows_q: Query<(
        Entity,
        &CommandPaletteRow,
        Option<&bevy::picking::hover::Hovered>,
        Has<bevy::ui::Pressed>,
        &mut Node,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut row_texts_q: Query<(&CommandPaletteRowText, &mut Text)>,
) {
    if let Some(kb) = keys.as_deref() {
        let modifier = kb.pressed(KeyCode::SuperLeft)
            || kb.pressed(KeyCode::SuperRight)
            || kb.pressed(KeyCode::ControlLeft)
            || kb.pressed(KeyCode::ControlRight);
        if modifier && kb.just_pressed(KeyCode::KeyK) {
            palette.toggle();
        }
    }

    if !palette.is_open {
        for mut node in &mut root_q {
            if node.display != Display::None {
                node.display = Display::None;
            }
        }
        key_events.clear();
        return;
    }

    for mut node in &mut root_q {
        if node.display != Display::Flex {
            node.display = Display::Flex;
        }
    }

    let Some(matches) = process_palette_keyboard_events(&mut palette, &mut key_events) else {
        return;
    };

    let visible_count = matches.len().min(MAX_PALETTE_ROWS);
    if visible_count > 0 && palette.selected_index >= visible_count {
        palette.selected_index = visible_count - 1;
    }

    for mut txt in &mut query_text_q {
        let next = if palette.query.is_empty() {
            "> Type to search tools, panels, or scenarios...".to_string()
        } else {
            format!("> {}_", palette.query)
        };
        if txt.0 != next {
            txt.0 = next;
        }
    }

    for (ent, row, opt_hovered, pressed, mut node, mut bg, mut border) in &mut rows_q {
        if let Some(entry) = matches.get(row.0) {
            if node.display != Display::Flex {
                node.display = Display::Flex;
            }
            if pressed {
                if let Ok(mut cmd) = commands.get_entity(ent) {
                    cmd.remove::<bevy::ui::Pressed>();
                }
                palette.pending_action = Some(entry.action);
                palette.close();
                return;
            }
            let hovered = opt_hovered.is_some_and(bevy::picking::hover::Hovered::get);
            let is_selected = row.0 == palette.selected_index || hovered;
            let (target_bg, target_border) = if is_selected {
                (
                    BackgroundColor(Color::srgba(0.08, 0.24, 0.40, 0.96)),
                    BorderColor::all(Color::srgb(0.40, 0.92, 1.0)),
                )
            } else {
                (
                    BackgroundColor(Color::srgba(0.04, 0.08, 0.14, 0.88)),
                    BorderColor::all(Color::srgba(0.20, 0.42, 0.68, 0.40)),
                )
            };
            if *bg != target_bg {
                *bg = target_bg;
            }
            if *border != target_border {
                *border = target_border;
            }
        } else if node.display != Display::None {
            node.display = Display::None;
        }
    }

    for (row_txt, mut text) in &mut row_texts_q {
        if let Some(entry) = matches.get(row_txt.0) {
            let formatted = format!("[{}]  {}", entry.category, entry.label);
            if text.0 != formatted {
                text.0 = formatted;
            }
        }
    }
}

/// Triggers and decays the subtle full-screen fade overlay when switching scenarios.
pub fn update_scenario_transition_fade_system(
    mut fade: ResMut<ScenarioTransitionFade>,
    mut load_events: MessageReader<LoadScenarioEvent>,
    time: Option<Res<Time>>,
    mut root_q: Query<(&mut Node, &mut BackgroundColor), With<ScenarioTransitionRoot>>,
    mut label_q: Query<(&mut Text, &mut TextColor), With<ScenarioTransitionLabel>>,
) {
    if let Some(last) = load_events.read().last() {
        fade.alpha = 0.72;
        fade.label = format!("LOADING // {}", last.0.display_name());
    }

    if fade.alpha > 0.0 {
        let dt = time.as_deref().map_or(0.016, Time::delta_secs);
        fade.alpha = (fade.alpha - dt * 2.1).max(0.0);
    }

    let visible = fade.alpha > 0.01;
    for (mut node, mut bg) in &mut root_q {
        let target_display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != target_display {
            node.display = target_display;
        }
        if visible {
            *bg = BackgroundColor(Color::srgba(0.01, 0.02, 0.05, fade.alpha));
        }
    }
    for (mut text, mut color) in &mut label_q {
        if visible {
            if text.0 != fade.label {
                text.0.clone_from(&fade.label);
            }
            color.0 = Color::srgba(0.65, 0.92, 1.0, (fade.alpha * 1.35).min(1.0));
        }
    }
}
