//! Top controls card, view mode badges, and simulation metrics UI builders.

use bevy::prelude::*;

use crate::game::ui::types::*;
use crate::game::ui::widgets::*;

pub(crate) fn spawn_top_controls_card(right_row: &mut ChildSpawnerCommands) {
    right_row
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            ..default()
        })
        .with_children(|col| {
            col.spawn((
                HudButton,
                UiButtonAction::ToggleTopControlsPanel,
                HudPanelElement::TopControlsPill,
                Node {
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(2.5)),
                    margin: UiRect::all(Val::Px(1.5)),
                    display: Display::Flex,
                    border: UiRect::all(Val::Px(1.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.04, 0.08, 0.85)),
                BorderColor::all(Color::srgba(0.25, 0.5, 0.8, 0.6)),
            ))
            .with_children(|pill| {
                pill.spawn((
                    Text::new("🎮 Controls ▼"),
                    TextFont {
                        font_size: FontSize::Px(10.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.5, 0.85, 1.0)),
                    Pickable::IGNORE,
                ));
            });

            col.spawn((
                HudPanelElement::TopControlsPanel,
                Node {
                    display: Display::None,
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(6.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.04, 0.08, 0.88)),
                BorderColor::all(Color::srgba(0.2, 0.4, 0.7, 0.5)),
            ))
            .with_children(|card| {
                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    width: Val::Percent(100.0),
                    margin: UiRect::bottom(Val::Px(4.0)),
                    ..default()
                })
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new("CONTROLS & VIEWS"),
                        TextFont {
                            font_size: FontSize::Px(10.5),
                            ..default()
                        },
                        TextColor(Color::srgb(0.4, 0.75, 1.0)),
                    ));
                    hdr.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(3.0),
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|actions| {
                        create_compact_button(
                            actions,
                            UiButtonAction::ToggleCommandPalette,
                            "🔍 [K]",
                            Color::srgba(0.06, 0.16, 0.28, 0.90),
                            Color::srgb(0.55, 0.92, 1.0),
                        );
                        create_compact_button(
                            actions,
                            UiButtonAction::ToggleTopControlsPanel,
                            "🗕",
                            Color::srgba(0.14, 0.08, 0.16, 0.85),
                            Color::srgb(0.9, 0.4, 0.6),
                        );
                    });
                });

                spawn_controls_tab_bar(card);
                spawn_controls_tab_page(card, ControlsDrawerTab::Tools, TOOLS_TAB_BUTTONS, false);
                spawn_controls_tab_page(
                    card,
                    ControlsDrawerTab::Science,
                    SCIENCE_TAB_BUTTONS,
                    false,
                );
                spawn_controls_tab_page(
                    card,
                    ControlsDrawerTab::Visuals,
                    VISUALS_TAB_BUTTONS,
                    true,
                );
                spawn_controls_tab_page(
                    card,
                    ControlsDrawerTab::Campaign,
                    CAMPAIGN_TAB_BUTTONS,
                    false,
                );
                spawn_controls_tab_page(card, ControlsDrawerTab::System, SYSTEM_TAB_BUTTONS, false);

                // Dedicated named save slot and clipboard system seed exchange row
                spawn_save_slot_row(card);
            });
        });
}

fn spawn_save_slot_row(card: &mut ChildSpawnerCommands) {
    card.spawn((
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: Val::Px(3.0),
            margin: UiRect::top(Val::Px(4.0)),
            padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)),
            border: UiRect::top(Val::Px(1.0)),
            ..default()
        },
        BorderColor::all(Color::srgba(0.2, 0.4, 0.7, 0.4)),
        Name::new("SaveSlotRow"),
    ))
    .with_children(|slot_row| {
        slot_row.spawn((
            Text::new("Slot:"),
            TextFont {
                font: hud_font_source(),
                font_size: FontSize::Px(9.5),
                ..default()
            },
            TextColor(Color::srgb(0.6, 0.8, 1.0)),
        ));
        spawn_hud_text_input(
            slot_row,
            HudTextInputKind::SaveSlotName,
            "quicksave",
            64.0,
            9.5,
        );
        create_compact_button(
            slot_row,
            UiButtonAction::SaveNamedSlot,
            "💾",
            Color::srgba(0.08, 0.16, 0.28, 0.90),
            Color::srgb(0.3, 0.75, 1.0),
        );
        create_compact_button(
            slot_row,
            UiButtonAction::LoadNamedSlot,
            "📂",
            Color::srgba(0.08, 0.16, 0.28, 0.90),
            Color::srgb(0.4, 0.85, 0.7),
        );
        create_compact_button(
            slot_row,
            UiButtonAction::ToggleSavesPanel,
            "🗂",
            Color::srgba(0.06, 0.18, 0.30, 0.90),
            Color::srgb(0.45, 0.90, 1.0),
        );
        create_compact_button(
            slot_row,
            UiButtonAction::CopySystemSeedClipboard,
            "📋 Seed",
            Color::srgba(0.14, 0.10, 0.24, 0.90),
            Color::srgb(0.75, 0.55, 1.0),
        );
        create_compact_button(
            slot_row,
            UiButtonAction::PasteSystemSeedClipboard,
            "📥 Seed",
            Color::srgba(0.14, 0.10, 0.24, 0.90),
            Color::srgb(0.85, 0.65, 1.0),
        );
    });
}

fn spawn_controls_tab_bar(card: &mut ChildSpawnerCommands) {
    card.spawn(Node {
        display: Display::Grid,
        grid_template_columns: RepeatedGridTrack::flex(5, 1.0),
        column_gap: Val::Px(3.0),
        width: Val::Px(326.0),
        margin: UiRect::bottom(Val::Px(5.0)),
        ..default()
    })
    .with_children(|bar| {
        for tab in ControlsDrawerTab::ALL {
            let base_bg = Color::srgba(0.05, 0.10, 0.18, 0.90);
            let base_border = Color::srgba(0.24, 0.50, 0.78, 0.60);
            bar.spawn((
                HudButton,
                UiButtonAction::SelectControlsTab(tab),
                QuickBarButtonBaseColor {
                    bg: base_bg,
                    border: base_border,
                },
                Node {
                    padding: UiRect::axes(Val::Px(3.0), Val::Px(4.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(base_bg),
                BorderColor::all(base_border),
            ))
            .with_children(|btn| {
                btn.spawn((
                    Text::new(tab.label()),
                    TextFont {
                        font: hud_font_source(),
                        font_size: FontSize::Px(9.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.75, 0.92, 1.0)),
                    Pickable::IGNORE,
                ));
            });
        }
    });
}

fn spawn_controls_tab_page(
    card: &mut ChildSpawnerCommands,
    tab: ControlsDrawerTab,
    buttons: &[(UiButtonAction, &str, Color, Color)],
    include_view_badges: bool,
) {
    card.spawn((
        ControlsDrawerTabPage(tab),
        Node {
            display: if tab == ControlsDrawerTab::Tools {
                Display::Grid
            } else {
                Display::None
            },
            grid_template_columns: RepeatedGridTrack::flex(2, 1.0),
            column_gap: Val::Px(4.0),
            row_gap: Val::Px(3.0),
            width: Val::Px(326.0),
            align_items: AlignItems::Stretch,
            ..default()
        },
    ))
    .with_children(|col| {
        for &(action, label, bg, fg) in buttons {
            create_compact_button(col, action, label, bg, fg);
        }
        if include_view_badges {
            spawn_view_mode_badges(col);
        }
    });
}

const TOOLS_TAB_BUTTONS: &[(UiButtonAction, &str, Color, Color)] = &[
    (
        UiButtonAction::ApplySurfacePaintBrush,
        "🎨 Paint",
        Color::srgba(0.08, 0.20, 0.12, 0.90),
        Color::srgb(0.50, 0.96, 0.65),
    ),
    (
        UiButtonAction::CycleSurfacePaintBrush,
        "🖌️ Brush",
        Color::srgba(0.06, 0.16, 0.20, 0.90),
        Color::srgb(0.45, 0.92, 0.96),
    ),
    (
        UiButtonAction::ToggleLiveSlidersPanel,
        "🎛️ Sliders",
        Color::srgba(0.08, 0.18, 0.22, 0.92),
        Color::srgb(0.45, 0.96, 0.85),
    ),
    (
        UiButtonAction::ToggleSurfaceLaser,
        "🔦 Laser",
        Color::srgba(0.24, 0.08, 0.04, 0.90),
        Color::srgb(1.0, 0.50, 0.25),
    ),
    (
        UiButtonAction::FragmentSelectedBody,
        "💥 Detonate",
        Color::srgba(0.26, 0.06, 0.08, 0.90),
        Color::srgb(1.0, 0.38, 0.38),
    ),
    (
        UiButtonAction::ToggleOrbitShaperHandles,
        "🛸 Orbit Handles",
        Color::srgba(0.12, 0.08, 0.22, 0.90),
        Color::srgb(0.88, 0.55, 1.0),
    ),
    (
        UiButtonAction::ToggleSlingshotMode,
        "🎯 Slingshot [K]",
        Color::srgba(0.20, 0.10, 0.04, 0.90),
        Color::srgb(1.0, 0.75, 0.30),
    ),
    (
        UiButtonAction::TogglePlanetBuilder,
        "🪐 Builder [P]",
        Color::srgba(0.08, 0.18, 0.30, 0.90),
        Color::srgb(0.40, 0.85, 1.0),
    ),
    (
        UiButtonAction::ToggleCatalogPanel,
        "📚 Catalog & 1:1",
        Color::srgba(0.06, 0.16, 0.24, 0.92),
        Color::srgb(0.50, 0.92, 1.0),
    ),
];

const SCIENCE_TAB_BUTTONS: &[(UiButtonAction, &str, Color, Color)] = &[
    (
        UiButtonAction::ToggleObservatoryPanel,
        "🔭 Observatory [Shift-B]",
        Color::srgba(0.04, 0.16, 0.24, 0.90),
        Color::srgb(0.40, 0.90, 1.0),
    ),
    (
        UiButtonAction::ToggleTelemetryPanel,
        "📈 Telemetry [F10]",
        Color::srgba(0.05, 0.18, 0.15, 0.90),
        Color::srgb(0.35, 0.95, 0.70),
    ),
    (
        UiButtonAction::ToggleHrDiagram,
        "🌟 H-R Diagram [Shift-R]",
        Color::srgba(0.20, 0.12, 0.04, 0.90),
        Color::srgb(1.0, 0.80, 0.35),
    ),
    (
        UiButtonAction::ToggleTimelinePanel,
        "🌳 Timeline [Shift-Y]",
        Color::srgba(0.05, 0.20, 0.17, 0.90),
        Color::srgb(0.40, 0.92, 0.78),
    ),
    (
        UiButtonAction::ToggleExperimentEditorPanel,
        "🧪 Experiments [Shift-G]",
        Color::srgba(0.14, 0.08, 0.24, 0.90),
        Color::srgb(0.80, 0.58, 1.0),
    ),
    (
        UiButtonAction::ToggleEpochScrubberPanel,
        "⏳ Epochs [F11]",
        Color::srgba(0.18, 0.14, 0.05, 0.90),
        Color::srgb(1.0, 0.85, 0.40),
    ),
    (
        UiButtonAction::CycleSolarAlmanacDate,
        "📅 Almanac",
        Color::srgba(0.14, 0.14, 0.06, 0.92),
        Color::srgb(1.0, 0.88, 0.45),
    ),
    (
        UiButtonAction::CycleProbeMissionPreset,
        "🛰️ Mission Plan",
        Color::srgba(0.06, 0.16, 0.26, 0.90),
        Color::srgb(0.45, 0.92, 1.0),
    ),
    (
        UiButtonAction::ExportProbeMissionReport,
        "📋 Mission Report",
        Color::srgba(0.06, 0.20, 0.16, 0.90),
        Color::srgb(0.48, 0.96, 0.78),
    ),
];

const VISUALS_TAB_BUTTONS: &[(UiButtonAction, &str, Color, Color)] = &[
    (
        UiButtonAction::ToggleGravityWellOverlay,
        "🕸️ Gravity Well",
        Color::srgba(0.08, 0.12, 0.24, 0.90),
        Color::srgb(0.45, 0.80, 1.0),
    ),
    (
        UiButtonAction::TogglePhysicsVectorsOverlay,
        "➡️ Vectors",
        Color::srgba(0.16, 0.10, 0.06, 0.90),
        Color::srgb(1.0, 0.72, 0.35),
    ),
    (
        UiButtonAction::ToggleConstellationsOverlay,
        "✨ Constellations",
        Color::srgba(0.08, 0.10, 0.22, 0.92),
        Color::srgb(0.65, 0.82, 1.0),
    ),
    (
        UiButtonAction::ToggleNeighborhoodPanel,
        "🌠 Neighborhood",
        Color::srgba(0.14, 0.08, 0.22, 0.90),
        Color::srgb(0.85, 0.70, 1.0),
    ),
];

const CAMPAIGN_TAB_BUTTONS: &[(UiButtonAction, &str, Color, Color)] = &[
    (
        UiButtonAction::ToggleScenariosPanel,
        "🌌 Scenarios",
        Color::srgba(0.12, 0.06, 0.20, 0.90),
        Color::srgb(0.75, 0.45, 1.0),
    ),
    (
        UiButtonAction::ToggleCampaignPanel,
        "🎯 Campaign [Shift-M]",
        Color::srgba(0.20, 0.08, 0.28, 0.90),
        Color::srgb(0.95, 0.50, 1.0),
    ),
    (
        UiButtonAction::ToggleGalaxyMapPanel,
        "🌌 Star Map [Shift-J]",
        Color::srgba(0.06, 0.14, 0.28, 0.90),
        Color::srgb(0.55, 0.85, 1.0),
    ),
    (
        UiButtonAction::ToggleTechTreePanel,
        "🔬 Tech [Shift-T]",
        Color::srgba(0.06, 0.16, 0.28, 0.90),
        Color::srgb(0.35, 0.85, 1.0),
    ),
    (
        UiButtonAction::ToggleHazardsPanel,
        "⚡ Hazards [Shift-H]",
        Color::srgba(0.24, 0.10, 0.04, 0.90),
        Color::srgb(1.0, 0.60, 0.25),
    ),
    (
        UiButtonAction::ToggleTrophiesPanel,
        "🏆 Trophies",
        Color::srgba(0.20, 0.15, 0.05, 0.90),
        Color::srgb(0.95, 0.75, 0.25),
    ),
    (
        UiButtonAction::ToggleTutorialBanner,
        "🎓 Guided Missions",
        Color::srgba(0.05, 0.20, 0.18, 0.90),
        Color::srgb(0.42, 0.94, 0.82),
    ),
    (
        UiButtonAction::TriggerLhb,
        "☄️ LHB [G]",
        Color::srgba(0.24, 0.12, 0.04, 0.90),
        Color::srgb(1.0, 0.65, 0.20),
    ),
    (
        UiButtonAction::TriggerCoronalMassEjection,
        "⚡ Flare",
        Color::srgba(0.28, 0.14, 0.02, 0.90),
        Color::srgb(1.0, 0.70, 0.15),
    ),
    (
        UiButtonAction::SpawnInfallPop3Star,
        "🌟 Pop-III [T]",
        Color::srgba(0.08, 0.16, 0.28, 0.90),
        Color::srgb(0.40, 0.85, 1.0),
    ),
    (
        UiButtonAction::TriggerBlowoutCocoon,
        "💥 Blowout [B]",
        Color::srgba(0.26, 0.08, 0.22, 0.90),
        Color::srgb(1.0, 0.45, 0.95),
    ),
    (
        UiButtonAction::ToggleSuperEddington,
        "⚡ Accrete [X]",
        Color::srgba(0.24, 0.06, 0.08, 0.90),
        Color::srgb(1.0, 0.40, 0.50),
    ),
    (
        UiButtonAction::AccelerateInspiral,
        "⚡ Inspiral",
        Color::srgba(0.18, 0.08, 0.24, 0.90),
        Color::srgb(0.85, 0.50, 1.0),
    ),
    (
        UiButtonAction::TriggerGmcSupernovaShock,
        "💥 Supernova",
        Color::srgba(0.28, 0.08, 0.08, 0.90),
        Color::srgb(1.0, 0.45, 0.30),
    ),
];

const SYSTEM_TAB_BUTTONS: &[(UiButtonAction, &str, Color, Color)] = &[
    (
        UiButtonAction::ToggleSettingsPanel,
        "⚙️ Settings",
        Color::srgba(0.08, 0.16, 0.24, 0.92),
        Color::srgb(0.60, 0.92, 1.0),
    ),
    (
        UiButtonAction::OpenTitleScreen,
        "🏠 Main Menu",
        Color::srgba(0.10, 0.12, 0.24, 0.92),
        Color::srgb(0.75, 0.88, 1.0),
    ),
    (
        UiButtonAction::ToggleSavesPanel,
        "🗂 Saves",
        Color::srgba(0.06, 0.18, 0.30, 0.90),
        Color::srgb(0.45, 0.90, 1.0),
    ),
    (
        UiButtonAction::QuickSave,
        "💾 Save [F12]",
        Color::srgba(0.08, 0.14, 0.22, 0.90),
        Color::srgb(0.50, 0.85, 1.0),
    ),
    (
        UiButtonAction::QuickLoad,
        "📂 Load [S-F12]",
        Color::srgba(0.12, 0.12, 0.20, 0.90),
        Color::srgb(0.70, 0.80, 1.0),
    ),
    (
        UiButtonAction::CycleBodyFilterGroup,
        "🔍 Filter Bodies",
        Color::srgba(0.10, 0.14, 0.24, 0.90),
        Color::srgb(0.68, 0.84, 1.0),
    ),
    (
        UiButtonAction::CycleKeymapProfile,
        "⌨️ Keymap Preset",
        Color::srgba(0.14, 0.12, 0.22, 0.90),
        Color::srgb(0.80, 0.72, 1.0),
    ),
    (
        UiButtonAction::ToggleAutoQualityGovernor,
        "⚡ Auto-Qual",
        Color::srgba(0.08, 0.18, 0.12, 0.90),
        Color::srgb(0.48, 0.95, 0.62),
    ),
    (
        UiButtonAction::CapturePublicationFrame,
        "📸 Capture Plate",
        Color::srgba(0.10, 0.16, 0.26, 0.90),
        Color::srgb(0.55, 0.90, 1.0),
    ),
    (
        UiButtonAction::TogglePublicationScaleBar,
        "📏 Scale Bar",
        Color::srgba(0.10, 0.14, 0.22, 0.90),
        Color::srgb(0.68, 0.88, 1.0),
    ),
    (
        UiButtonAction::ToggleCrashViewerPanel,
        "🩺 Crash Reports",
        Color::srgba(0.22, 0.10, 0.08, 0.90),
        Color::srgb(1.0, 0.68, 0.55),
    ),
];

fn spawn_view_mode_badges(col: &mut ChildSpawnerCommands) {
    spawn_core_view_badges(col);
    spawn_astrodynamic_view_badges(col);
}

fn spawn_core_view_badges(col: &mut ChildSpawnerCommands) {
    // Orbits badge
    col.spawn((
        HudButton,
        UiButtonAction::ToggleOrbitMode,
        HudPanelElement::OrbitModeBadge,
        Node {
            padding: UiRect::axes(Val::Px(5.0), Val::Px(2.5)),
            margin: UiRect::all(Val::Px(1.5)),
            border: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.05, 0.12, 0.88)),
        BorderColor::all(Color::srgba(0.3, 0.7, 1.0, 0.65)),
    ))
    .with_children(|badge| {
        badge.spawn((
            Text::new("궤 Orbits: Selected [Y]"),
            TextFont {
                font_size: FontSize::Px(10.5),
                ..default()
            },
            TextColor(Color::srgb(0.45, 0.90, 1.0)),
            HudDynamicText::OrbitModeBadge,
            Pickable::IGNORE,
        ));
    });

    // Overlay badge
    col.spawn((
        HudButton,
        UiButtonAction::CycleOverlayMode,
        HudPanelElement::OverlayModeBadge,
        Node {
            padding: UiRect::axes(Val::Px(5.0), Val::Px(2.5)),
            margin: UiRect::all(Val::Px(1.5)),
            border: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.05, 0.12, 0.88)),
        BorderColor::all(Color::srgba(0.3, 0.7, 1.0, 0.65)),
    ))
    .with_children(|badge| {
        badge.spawn((
            Text::new("OVERLAY: Realistic [V]"),
            TextFont {
                font_size: FontSize::Px(10.5),
                ..default()
            },
            TextColor(Color::srgb(0.45, 0.90, 1.0)),
            HudDynamicText::OverlayModeBadge,
            Pickable::IGNORE,
        ));
    });

    // Particle Swarm Density badge
    col.spawn((
        HudButton,
        UiButtonAction::CycleParticleDensity,
        HudPanelElement::ParticleDensityBadge,
        Node {
            padding: UiRect::axes(Val::Px(5.0), Val::Px(2.5)),
            margin: UiRect::all(Val::Px(1.5)),
            border: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.04, 0.12, 0.18, 0.88)),
        BorderColor::all(Color::srgba(0.35, 0.85, 0.95, 0.65)),
    ))
    .with_children(|badge| {
        badge.spawn((
            Text::new("✨ Swarm: 500k [Ultra]"),
            TextFont {
                font_size: FontSize::Px(10.5),
                ..default()
            },
            TextColor(Color::srgb(0.55, 0.95, 1.0)),
            HudDynamicText::ParticleDensityBadge,
            Pickable::IGNORE,
        ));
    });

    // Cinema Mode badge
    col.spawn((
        HudButton,
        UiButtonAction::ToggleFullScreenHud,
        Node {
            padding: UiRect::axes(Val::Px(5.0), Val::Px(2.5)),
            margin: UiRect::all(Val::Px(1.5)),
            border: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.05, 0.12, 0.88)),
        BorderColor::all(Color::srgba(0.3, 0.7, 1.0, 0.65)),
    ))
    .with_children(|badge| {
        badge.spawn((
            Text::new("🎬 Cinema [`]"),
            TextFont {
                font_size: FontSize::Px(10.5),
                ..default()
            },
            TextColor(Color::srgb(0.5, 0.85, 1.0)),
            HudDynamicText::FullScreenBadge,
            Pickable::IGNORE,
        ));
    });
    super::super::photo_mode::spawn_telescope_optics_badge(col);

    // Trajectory Predictor / Forecast badge
    col.spawn((
        HudButton,
        UiButtonAction::ToggleTrajectoryPredictor,
        HudPanelElement::TrajectoryPredictorBadge,
        Node {
            padding: UiRect::axes(Val::Px(5.0), Val::Px(2.5)),
            margin: UiRect::all(Val::Px(1.5)),
            border: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.05, 0.12, 0.88)),
        BorderColor::all(Color::srgba(0.3, 0.7, 1.0, 0.65)),
    ))
    .with_children(|badge| {
        badge.spawn((
            Text::new("🎯 Forecast: ON [N]"),
            TextFont {
                font_size: FontSize::Px(10.5),
                ..default()
            },
            TextColor(Color::srgb(0.45, 0.90, 1.0)),
            HudDynamicText::TrajectoryPredictorBadge,
            Pickable::IGNORE,
        ));
    });
}

fn spawn_astrodynamic_view_badges(col: &mut ChildSpawnerCommands) {
    // Lagrange Points badge
    col.spawn((
        HudButton,
        UiButtonAction::ToggleLagrangePoints,
        HudPanelElement::LagrangePointsBadge,
        Node {
            padding: UiRect::axes(Val::Px(5.0), Val::Px(2.5)),
            margin: UiRect::all(Val::Px(1.5)),
            border: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.05, 0.12, 0.88)),
        BorderColor::all(Color::srgba(0.3, 0.7, 1.0, 0.65)),
    ))
    .with_children(|badge| {
        badge.spawn((
            Text::new("🪐 Lagrange: OFF [Shift-L]"),
            TextFont {
                font_size: FontSize::Px(10.5),
                ..default()
            },
            TextColor(Color::srgb(0.45, 0.90, 1.0)),
            HudDynamicText::LagrangePointsBadge,
            Pickable::IGNORE,
        ));
    });

    // Habitable Zone badge
    col.spawn((
        HudButton,
        UiButtonAction::ToggleHabitableZone,
        HudPanelElement::HabitableZoneBadge,
        Node {
            padding: UiRect::axes(Val::Px(5.0), Val::Px(2.5)),
            margin: UiRect::all(Val::Px(1.5)),
            border: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.05, 0.12, 0.88)),
        BorderColor::all(Color::srgba(0.3, 0.7, 1.0, 0.65)),
    ))
    .with_children(|badge| {
        badge.spawn((
            Text::new("🌱 Hab Zone: ON"),
            TextFont {
                font_size: FontSize::Px(10.5),
                ..default()
            },
            TextColor(Color::srgb(0.35, 0.95, 0.60)),
            HudDynamicText::HabitableZoneBadge,
            Pickable::IGNORE,
        ));
    });

    for (action, panel_el, dyn_text, initial_label, color) in [
        (
            UiButtonAction::ToggleAtmospheres,
            HudPanelElement::AtmospheresBadge,
            HudDynamicText::AtmospheresBadge,
            "🌫️ Atmo: ON [Shift-A]",
            Color::srgb(0.55, 0.88, 1.0),
        ),
        (
            UiButtonAction::ToggleClouds,
            HudPanelElement::CloudsBadge,
            HudDynamicText::CloudsBadge,
            "☁️ Clouds: ON [Shift-W]",
            Color::srgb(0.85, 0.92, 1.0),
        ),
    ] {
        col.spawn((
            HudButton,
            action,
            panel_el,
            Node {
                padding: UiRect::axes(Val::Px(5.0), Val::Px(2.5)),
                margin: UiRect::all(Val::Px(1.5)),
                border: UiRect::all(Val::Px(1.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.05, 0.12, 0.88)),
            BorderColor::all(Color::srgba(0.3, 0.7, 1.0, 0.65)),
        ))
        .with_children(|badge| {
            badge.spawn((
                Text::new(initial_label),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(color),
                dyn_text,
                Pickable::IGNORE,
            ));
        });
    }
}

pub(crate) fn spawn_simulation_metrics_column(right_row: &mut ChildSpawnerCommands) {
    right_row
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            ..default()
        })
        .with_children(|col| {
            col.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::FlexEnd,
                column_gap: Val::Px(4.0),
                ..default()
            })
            .with_children(|top_pills| {
                super::docks::spawn_command_search_pill(top_pills);
                spawn_cinema_mode_pill(top_pills);
                spawn_audio_mute_badge(top_pills);
                spawn_top_right_pill(top_pills);
            });
            spawn_simulation_metrics_card(col);
        });
}

fn spawn_cinema_mode_pill(col: &mut ChildSpawnerCommands) {
    col.spawn((
        HudButton,
        UiButtonAction::ToggleFullScreenHud,
        Node {
            padding: UiRect::axes(Val::Px(6.0), Val::Px(2.5)),
            margin: UiRect::all(Val::Px(1.5)),
            display: Display::Flex,
            border: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.04, 0.08, 0.85)),
        BorderColor::all(Color::srgba(0.28, 0.55, 0.85, 0.6)),
    ))
    .with_children(|pill| {
        pill.spawn((
            Text::new("🎬 Cinema [`]"),
            TextFont {
                font_size: FontSize::Px(10.5),
                ..default()
            },
            TextColor(Color::srgb(0.5, 0.85, 1.0)),
            HudDynamicText::FullScreenBadge,
            Pickable::IGNORE,
        ));
    });
}

fn spawn_audio_mute_badge(col: &mut ChildSpawnerCommands) {
    col.spawn((
        HudButton,
        UiButtonAction::ToggleAudioMute,
        HudPanelElement::AudioMuteBadge,
        Node {
            padding: UiRect::axes(Val::Px(6.0), Val::Px(2.5)),
            margin: UiRect::all(Val::Px(1.5)),
            display: Display::Flex,
            border: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.04, 0.08, 0.85)),
        BorderColor::all(Color::srgba(0.28, 0.55, 0.85, 0.6)),
    ))
    .with_children(|pill| {
        pill.spawn((
            Text::new("🔇 Sound: OFF [M]"),
            TextFont {
                font_size: FontSize::Px(10.5),
                ..default()
            },
            TextColor(Color::srgb(0.68, 0.76, 0.90)),
            HudDynamicText::AudioMuteBadge,
            Pickable::IGNORE,
        ));
    });
}

fn spawn_top_right_pill(col: &mut ChildSpawnerCommands) {
    col.spawn((
        HudButton,
        UiButtonAction::ToggleTopRightPanel,
        HudPanelElement::TopRightPill,
        Node {
            padding: UiRect::axes(Val::Px(6.0), Val::Px(2.5)),
            margin: UiRect::all(Val::Px(1.5)),
            display: Display::Flex,
            border: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.04, 0.08, 0.85)),
        BorderColor::all(Color::srgba(0.25, 0.5, 0.8, 0.6)),
    ))
    .with_children(|pill| {
        pill.spawn((
            Text::new("📊 Metrics ▼"),
            TextFont {
                font_size: FontSize::Px(10.5),
                ..default()
            },
            TextColor(Color::srgb(0.5, 0.85, 1.0)),
            Pickable::IGNORE,
        ));
    });
}

fn spawn_simulation_metrics_card(right_col: &mut ChildSpawnerCommands) {
    right_col
        .spawn((
            HudPanelElement::TopRightPanel,
            Node {
                display: Display::None,
                width: Val::Px(280.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(8.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.04, 0.08, 0.88)),
            BorderColor::all(Color::srgba(0.2, 0.4, 0.7, 0.5)),
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    width: Val::Percent(100.0),
                    margin: UiRect::bottom(Val::Px(3.0)),
                    ..default()
                })
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new("SIMULATION METRICS"),
                        TextFont {
                            font_size: FontSize::Px(10.5),
                            ..default()
                        },
                        TextColor(Color::srgb(0.4, 0.75, 1.0)),
                    ));
                    create_compact_button(
                        hdr,
                        UiButtonAction::ToggleTopRightPanel,
                        "🗕",
                        Color::srgba(0.14, 0.08, 0.16, 0.85),
                        Color::srgb(0.9, 0.4, 0.6),
                    );
                });

            panel.spawn((
                Text::new("SPEED: 1.0x\nSteps: 0"),
                TextFont {
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(Color::srgb(0.4, 0.9, 1.0)),
                HudTimeWarpText,
            ));
        });
}
