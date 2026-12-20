//! Live-backdrop Title Screen & Main Menu overlay (Road to 1.0 — Stage 1A).
//!
//! Displays a clean sci-fi main menu over the live orbiting 3D solar system on launch,
//! hiding HUD chrome until the player starts a sandbox, continues a save, or opens Campaign/Scenarios.

use bevy::app::AppExit;
use bevy::prelude::*;

use crate::game::ui::settings_panel::UserDisplaySettings;
use crate::game::ui::types::{CampaignPanelState, HudVisibilityState, NotificationToast};
use crate::game::ui::widgets::hud_font_source;
use crate::rendering::camera::PanOrbitCamera;
use crate::simulation::serialization::{LoadSystemEvent, list_save_slot_entries};

/// Runtime state controlling the live-backdrop Title Screen / Main Menu overlay.
#[derive(Resource, Debug, Clone)]
pub struct TitleScreenState {
    /// Whether the Title Screen overlay is currently displayed over the 3D scene.
    pub visible: bool,
    /// User preference for showing the Title Screen on startup.
    pub show_on_launch: bool,
    /// Most recently modified save slot discovered on disk, if any.
    pub latest_save_slot: Option<String>,
    /// Whether we have scanned `saves/` for the Continue button since last opening.
    pub saves_scanned: bool,
}

impl Default for TitleScreenState {
    fn default() -> Self {
        Self {
            visible: false,
            show_on_launch: true,
            latest_save_slot: None,
            saves_scanned: false,
        }
    }
}

impl TitleScreenState {
    /// Creates a Title Screen state configured for interactive desktop launch.
    pub fn for_desktop_launch(skip_menu: bool) -> Self {
        Self {
            visible: !skip_menu,
            show_on_launch: true,
            latest_save_slot: None,
            saves_scanned: false,
        }
    }

    /// Reopens the Title Screen overlay and refreshes the Continue save slot.
    pub fn open(&mut self) {
        self.visible = true;
        self.saves_scanned = false;
    }

    /// Dismisses the Title Screen overlay and enters the live HUD.
    pub fn dismiss(&mut self) {
        self.visible = false;
    }
}

/// Marker component for the root full-screen Title Screen overlay node.
#[derive(Component)]
pub struct TitleScreenRoot;

/// Marker component for the Continue button label so it reflects the latest save slot.
#[derive(Component)]
pub struct TitleScreenContinueLabel;

/// Interactive actions available on the Title Screen menu.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleScreenAction {
    ContinueLastSave,
    NewSandbox,
    OpenCampaign,
    OpenScenarios,
    OpenSettings,
    QuitApp,
}

/// Spawns the centered sci-fi Title Screen overlay above the live 3D viewport.
pub fn spawn_title_screen_overlay(mut commands: Commands) {
    let font = hud_font_source();
    commands
        .spawn((
            TitleScreenRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                top: Val::Px(0.0),
                bottom: Val::Px(0.0),
                display: Display::None,
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.01, 0.02, 0.05, 0.42)),
            ZIndex(220),
            Name::new("TitleScreenRoot"),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(420.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(Val::Px(32.0), Val::Px(28.0)),
                    row_gap: Val::Px(10.0),
                    border: UiRect::all(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.04, 0.09, 0.90)),
                BorderColor::all(Color::srgba(0.30, 0.72, 1.0, 0.72)),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new("PROTOSTELLAR"),
                    TextFont {
                        font: font.clone(),
                        font_size: FontSize::Px(32.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.55, 0.92, 1.0)),
                ));
                card.spawn((
                    Text::new("SOLAR SYSTEM FORMATION & ASTROPHYSICS SIMULATOR"),
                    TextFont {
                        font: font.clone(),
                        font_size: FontSize::Px(10.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.68, 0.80, 0.94)),
                ));
                card.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Px(1.0),
                        margin: UiRect::vertical(Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.28, 0.62, 0.95, 0.38)),
                ));

                spawn_title_button(
                    card,
                    &font,
                    TitleScreenAction::ContinueLastSave,
                    "▶  CONTINUE",
                    Color::srgba(0.06, 0.22, 0.28, 0.94),
                    Color::srgb(0.45, 0.96, 0.88),
                    true,
                );
                spawn_title_button(
                    card,
                    &font,
                    TitleScreenAction::NewSandbox,
                    "🌌  NEW SANDBOX",
                    Color::srgba(0.06, 0.16, 0.30, 0.94),
                    Color::srgb(0.55, 0.90, 1.0),
                    false,
                );
                spawn_title_button(
                    card,
                    &font,
                    TitleScreenAction::OpenCampaign,
                    "🎯  CAMPAIGN",
                    Color::srgba(0.16, 0.08, 0.28, 0.94),
                    Color::srgb(0.90, 0.62, 1.0),
                    false,
                );
                spawn_title_button(
                    card,
                    &font,
                    TitleScreenAction::OpenScenarios,
                    "🔭  SCENARIOS",
                    Color::srgba(0.12, 0.14, 0.24, 0.94),
                    Color::srgb(0.74, 0.86, 1.0),
                    false,
                );
                spawn_title_button(
                    card,
                    &font,
                    TitleScreenAction::OpenSettings,
                    "⚙  SETTINGS",
                    Color::srgba(0.08, 0.14, 0.20, 0.92),
                    Color::srgb(0.75, 0.90, 0.98),
                    false,
                );
                spawn_title_button(
                    card,
                    &font,
                    TitleScreenAction::QuitApp,
                    "✕  QUIT",
                    Color::srgba(0.22, 0.06, 0.09, 0.92),
                    Color::srgb(1.0, 0.56, 0.62),
                    false,
                );

                card.spawn((
                    Text::new(format!(
                        "v{}  ·  N-BODY · CLIMATE · BIOSPHERES · CIVILIZATIONS",
                        env!("CARGO_PKG_VERSION")
                    )),
                    TextFont {
                        font: font.clone(),
                        font_size: FontSize::Px(9.0),
                        ..default()
                    },
                    TextColor(Color::srgba(0.52, 0.66, 0.80, 0.85)),
                    Node {
                        margin: UiRect::top(Val::Px(8.0)),
                        ..default()
                    },
                ));
            });
        });
}

fn spawn_title_button(
    parent: &mut ChildSpawnerCommands,
    font: &FontSource,
    action: TitleScreenAction,
    label: &str,
    bg: Color,
    fg: Color,
    is_continue: bool,
) {
    parent
        .spawn((
            bevy::ui_widgets::Button,
            bevy::picking::hover::Hovered::default(),
            action,
            Node {
                width: Val::Percent(100.0),
                padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(bg),
            BorderColor::all(fg.with_alpha(0.65)),
        ))
        .with_children(|btn| {
            let mut text_cmd = btn.spawn((
                Text::new(label),
                TextFont {
                    font: font.clone(),
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(fg),
                Pickable::IGNORE,
            ));
            if is_continue {
                text_cmd.insert(TitleScreenContinueLabel);
            }
        });
}

/// Synchronizes Title Screen visibility, gentle backdrop camera orbit, and menu button clicks.
#[allow(
    clippy::too_many_arguments,
    reason = "Coordinates title screen visibility, camera backdrop orbit, save discovery, and menu navigation"
)]
pub fn update_title_screen_system(
    mut commands: Commands,
    mut title_screen: ResMut<TitleScreenState>,
    mut hud_visibility: ResMut<HudVisibilityState>,
    mut campaign_panel: Option<ResMut<CampaignPanelState>>,
    mut display_settings: Option<ResMut<UserDisplaySettings>>,
    mut toast: Option<ResMut<NotificationToast>>,
    mut load_events: Option<MessageWriter<LoadSystemEvent>>,
    mut exit_events: MessageWriter<AppExit>,
    time: Option<Res<Time>>,
    mut root_q: Query<&mut Node, With<TitleScreenRoot>>,
    mut continue_label_q: Query<(&mut Text, &mut TextColor), With<TitleScreenContinueLabel>>,
    mut camera_q: Query<&mut PanOrbitCamera>,
    mut buttons_q: Query<(
        Entity,
        &TitleScreenAction,
        Option<&bevy::picking::hover::Hovered>,
        Has<bevy::ui::Pressed>,
        &mut BorderColor,
    )>,
) {
    let target_display = if title_screen.visible {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut root_q {
        if node.display != target_display {
            node.display = target_display;
        }
    }

    if !title_screen.visible {
        return;
    }

    if !title_screen.saves_scanned {
        title_screen.saves_scanned = true;
        title_screen.latest_save_slot = list_save_slot_entries()
            .into_iter()
            .next()
            .map(|e| e.slot_name);
        for (mut text, mut color) in &mut continue_label_q {
            if let Some(ref slot) = title_screen.latest_save_slot {
                text.0 = format!("▶  CONTINUE  ({slot})");
                color.0 = Color::srgb(0.45, 0.96, 0.88);
            } else {
                text.0 = "▶  CONTINUE  (No Saves Yet)".to_string();
                color.0 = Color::srgba(0.55, 0.62, 0.70, 0.65);
            }
        }
    }

    let dt = time.as_deref().map_or(0.016, Time::delta_secs);
    if let Ok(mut cam) = camera_q.single_mut() {
        cam.yaw += 0.055 * dt;
    }

    for (ent, action, opt_hovered, pressed, mut border) in &mut buttons_q {
        let hovered = opt_hovered.is_some_and(bevy::picking::hover::Hovered::get);
        let target_border = if hovered || pressed {
            BorderColor::all(Color::srgb(0.75, 0.96, 1.0))
        } else {
            BorderColor::all(Color::srgba(0.35, 0.72, 0.96, 0.65))
        };
        if *border != target_border {
            *border = target_border;
        }
        if !pressed {
            continue;
        }
        if let Ok(mut cmd) = commands.get_entity(ent) {
            cmd.remove::<bevy::ui::Pressed>();
        }
        match action {
            TitleScreenAction::ContinueLastSave => {
                if let Some(slot) = title_screen.latest_save_slot.clone() {
                    let filename =
                        crate::simulation::serialization::resolve_save_path_for_read(&slot);
                    if let Some(ref mut writer) = load_events {
                        writer.write(LoadSystemEvent { filename });
                    }
                    title_screen.dismiss();
                } else if let Some(ref mut t) = toast {
                    t.message =
                        "📂 No saved solar systems yet — click NEW SANDBOX to begin!".to_string();
                    t.timer = 3.0;
                }
            }
            TitleScreenAction::NewSandbox => {
                title_screen.dismiss();
            }
            TitleScreenAction::OpenCampaign => {
                title_screen.dismiss();
                if let Some(ref mut cp) = campaign_panel {
                    cp.is_open = true;
                }
            }
            TitleScreenAction::OpenScenarios => {
                title_screen.dismiss();
                hud_visibility.scenarios_is_open = true;
            }
            TitleScreenAction::OpenSettings => {
                title_screen.dismiss();
                if let Some(ref mut ds) = display_settings {
                    ds.is_open = true;
                }
            }
            TitleScreenAction::QuitApp => {
                exit_events.write(AppExit::Success);
            }
        }
    }
}
