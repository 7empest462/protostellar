//! Active Tool Mode Banner & One-Click / `[Esc]` Exit (Intuitive UX #2).
//!
//! Displays a compact, glowing top-center status pill whenever an interactive stateful
//! sandbox tool is armed (Surface Heating/Cooling Laser, 3D Globe Paint, Slingshot
//! Launcher, Planet Builder Click-to-Place, or 3D Orbit Shaper Handles), preventing
//! accidental clicks while navigating and offering a one-click `✕ Done` button or `[Esc]`
//! shortcut to disarm the tool cleanly.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::simulation::components::{CelestialBody, Temperature};
use crate::simulation::physics::OrbitShaperState;
use crate::simulation::resources::{PlayerInteractionState, PlayerTool, SlingshotState};
use crate::simulation::terraforming::{SurfaceLaserState, format_laser_progress_readout};

use super::builder_state::PlanetBuilderState;
use super::buttons::create_compact_button;
use super::command_palette::CommandPaletteState;
use super::surface_painter_panel::SurfacePainterPanelState;
use super::title_screen::TitleScreenState;
use super::types::{HudVisibilityState, NotificationToast, UiButtonAction};
use super::update::{set_display_if_changed, set_text_if_changed};

/// Visual descriptor for the currently armed interactive sandbox tool.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActiveToolDescriptor {
    pub banner_text: &'static str,
    pub tool_name: &'static str,
    pub border_color: Color,
}

/// Resolves the highest-priority active interactive sandbox tool, if any.
#[must_use]
pub fn resolve_active_tool_banner(
    laser: Option<&SurfaceLaserState>,
    painter: Option<&SurfacePainterPanelState>,
    player_state: Option<&PlayerInteractionState>,
    slingshot: Option<&SlingshotState>,
    builder: Option<&PlanetBuilderState>,
    orbit_shaper: Option<&OrbitShaperState>,
) -> Option<ActiveToolDescriptor> {
    if let Some(l) = laser
        && l.active
    {
        return Some(if l.cooling_mode {
            ActiveToolDescriptor {
                banner_text: "❄️ COOLING LASER ACTIVE — Cooling selected world  |  [Esc] Exit",
                tool_name: "Cooling Laser",
                border_color: Color::srgba(0.38, 0.88, 1.0, 0.92),
            }
        } else {
            ActiveToolDescriptor {
                banner_text: "🔥 HEATING LASER ACTIVE — Heating selected world  |  [Esc] Exit",
                tool_name: "Heating Laser",
                border_color: Color::srgba(1.0, 0.52, 0.22, 0.92),
            }
        });
    }

    if painter.is_some_and(|p| p.is_open && p.globe_paint_mode) {
        return Some(ActiveToolDescriptor {
            banner_text: "🌍 3D GLOBE PAINT ACTIVE — Drag on planet surface to sculpt  |  [Esc] Exit",
            tool_name: "3D Globe Paint",
            border_color: Color::srgba(0.35, 0.94, 0.72, 0.92),
        });
    }

    if slingshot.is_some_and(|s| s.is_active)
        || player_state.is_some_and(|p| p.active_tool == PlayerTool::Slingshot)
    {
        return Some(ActiveToolDescriptor {
            banner_text: "🎯 SLINGSHOT LAUNCHER — Click & drag in 3D space to aim  |  [Esc] Exit",
            tool_name: "Slingshot Launcher",
            border_color: Color::srgba(1.0, 0.78, 0.28, 0.92),
        });
    }

    if builder.is_some_and(|b| b.is_open && b.slingshot_launch_mode) {
        return Some(ActiveToolDescriptor {
            banner_text: "🎯 BUILDER LAUNCH — Click & drag anywhere in 3D to aim & fire custom body  |  [Esc] Exit",
            tool_name: "Builder Launch",
            border_color: Color::srgba(1.0, 0.72, 0.28, 0.94),
        });
    }

    if builder.is_some_and(|b| b.is_open && b.click_to_spawn_mode) {
        return Some(ActiveToolDescriptor {
            banner_text: "📍 BUILDER PLACEMENT — Click anywhere in 3D space to spawn body  |  [Esc] Exit",
            tool_name: "Builder Placement",
            border_color: Color::srgba(0.42, 0.85, 1.0, 0.92),
        });
    }

    if orbit_shaper.is_some_and(|o| o.show_handles) {
        return Some(ActiveToolDescriptor {
            banner_text: "🛸 ORBIT HANDLES ACTIVE — Drag Periapsis / Apoapsis nodes  |  [Esc] Exit",
            tool_name: "Orbit Handles",
            border_color: Color::srgba(0.84, 0.52, 1.0, 0.92),
        });
    }

    None
}

/// Disarms the highest-priority active interactive tool and returns its display name.
pub fn disarm_active_sandbox_tool(
    mut laser: Option<&mut SurfaceLaserState>,
    mut painter: Option<&mut SurfacePainterPanelState>,
    mut player_state: Option<&mut PlayerInteractionState>,
    mut slingshot: Option<&mut SlingshotState>,
    mut builder: Option<&mut PlanetBuilderState>,
    mut orbit_shaper: Option<&mut OrbitShaperState>,
) -> Option<&'static str> {
    if let Some(ref mut l) = laser
        && l.active
    {
        let name = if l.cooling_mode {
            "Cooling Laser"
        } else {
            "Heating Laser"
        };
        l.active = false;
        l.cooling_mode = false;
        l.hit_cell = None;
        return Some(name);
    }

    if let Some(ref mut p) = painter
        && p.is_open
        && p.globe_paint_mode
    {
        p.globe_paint_mode = false;
        return Some("3D Globe Paint");
    }

    let slingshot_armed = slingshot.as_deref().is_some_and(|s| s.is_active)
        || player_state
            .as_deref()
            .is_some_and(|p| p.active_tool == PlayerTool::Slingshot);
    if slingshot_armed {
        if let Some(ref mut s) = slingshot {
            s.is_active = false;
            s.drag_origin = None;
            s.drag_current = None;
        }
        if let Some(ref mut ps) = player_state
            && ps.active_tool == PlayerTool::Slingshot
        {
            ps.active_tool = PlayerTool::Inspect;
        }
        return Some("Slingshot Launcher");
    }

    if let Some(ref mut b) = builder
        && b.is_open
        && (b.click_to_spawn_mode || b.slingshot_launch_mode)
    {
        let label = if b.slingshot_launch_mode {
            "Builder Launch"
        } else {
            "Builder Placement"
        };
        b.click_to_spawn_mode = false;
        b.slingshot_launch_mode = false;
        b.clear_launch_drag();
        return Some(label);
    }

    if let Some(ref mut o) = orbit_shaper
        && o.show_handles
    {
        o.show_handles = false;
        o.active_drag = None;
        return Some("Orbit Handles");
    }

    None
}

/// Marker component for the top-center Active Tool Banner container.
#[derive(Component, Debug, Clone, Copy)]
pub struct ActiveToolBannerRoot;

/// Marker component for the Active Tool Banner status text.
#[derive(Component, Debug, Clone, Copy)]
pub struct ActiveToolBannerText;

/// Spawns the compact floating Active Tool Banner at top-center below the Quick Selector Bar.
pub fn spawn_active_tool_banner(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            ActiveToolBannerRoot,
            bevy::ui::FocusPolicy::Block,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(54.0),
                left: Val::Percent(50.0),
                margin: UiRect::left(Val::Px(-310.0)),
                width: Val::Px(620.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                column_gap: Val::Px(8.0),
                border: UiRect::all(Val::Px(1.5)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.06, 0.12, 0.92)),
            BorderColor::all(Color::srgba(0.42, 0.85, 1.0, 0.90)),
            ZIndex(60),
            Name::new("ActiveToolBanner"),
        ))
        .with_children(|row| {
            row.spawn((
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.92, 0.96, 1.0)),
                ActiveToolBannerText,
                Pickable::IGNORE,
            ));
            create_compact_button(
                row,
                UiButtonAction::ExitActiveTool,
                "✕ Done",
                Color::srgba(0.24, 0.08, 0.12, 0.92),
                Color::srgb(1.0, 0.54, 0.60),
            );
        });
}

/// Bundled mutable sandbox tool states observed and disarmed by the Active Tool Banner.
#[derive(SystemParam)]
pub struct ActiveToolStates<'w> {
    pub laser: Option<ResMut<'w, SurfaceLaserState>>,
    pub painter: Option<ResMut<'w, SurfacePainterPanelState>>,
    pub player_state: Option<ResMut<'w, PlayerInteractionState>>,
    pub slingshot: Option<ResMut<'w, SlingshotState>>,
    pub builder: Option<ResMut<'w, PlanetBuilderState>>,
    pub orbit_shaper: Option<ResMut<'w, OrbitShaperState>>,
}

/// Syncs the Active Tool Banner visibility, text, accent border, and `[Esc]` disarm shortcut.
#[allow(
    clippy::too_many_arguments,
    reason = "Reads HUD visibility, keyboard input, and tool states to sync the top-center banner"
)]
pub fn update_active_tool_banner_system(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    hud_visibility: Res<HudVisibilityState>,
    title_screen: Option<Res<TitleScreenState>>,
    palette: Option<Res<CommandPaletteState>>,
    mut toast: Option<ResMut<NotificationToast>>,
    mut tools: ActiveToolStates,
    targets: Query<(&CelestialBody, &Temperature)>,
    mut root_q: Query<(&mut Node, &mut BorderColor), With<ActiveToolBannerRoot>>,
    mut text_q: Query<&mut Text, With<ActiveToolBannerText>>,
) {
    let blocked_by_overlay = title_screen.is_some_and(|t| t.visible)
        || palette.is_some_and(|p| p.is_open)
        || hud_visibility.is_full_screen_clean;

    if !blocked_by_overlay
        && keys
            .as_deref()
            .is_some_and(|k| k.just_pressed(KeyCode::Escape))
        && let Some(exited) = disarm_active_sandbox_tool(
            tools.laser.as_deref_mut(),
            tools.painter.as_deref_mut(),
            tools.player_state.as_deref_mut(),
            tools.slingshot.as_deref_mut(),
            tools.builder.as_deref_mut(),
            tools.orbit_shaper.as_deref_mut(),
        )
        && let Some(ref mut t) = toast
    {
        t.message = format!("✓ Exited {exited}");
        t.timer = 2.0;
    }

    let active = if blocked_by_overlay {
        None
    } else {
        resolve_active_tool_banner(
            tools.laser.as_deref(),
            tools.painter.as_deref(),
            tools.player_state.as_deref(),
            tools.slingshot.as_deref(),
            tools.builder.as_deref(),
            tools.orbit_shaper.as_deref(),
        )
    };

    for (mut node, mut border) in &mut root_q {
        if let Some(desc) = active {
            set_display_if_changed(&mut node, Display::Flex);
            border.set_if_neq(BorderColor::all(desc.border_color));
        } else {
            set_display_if_changed(&mut node, Display::None);
        }
    }
    if let Some(desc) = active {
        let banner_label = if let Some(laser) = tools.laser.as_deref()
            && laser.active
            && let Some(sel) = tools
                .player_state
                .as_deref()
                .and_then(|p| p.selected_entity)
            && let Ok((body, temp)) = targets.get(sel)
            && !body.body_type.is_star_or_remnant()
        {
            let prefix = if laser.cooling_mode {
                "❄️ COOLING"
            } else {
                "🔥 HEATING"
            };
            let live = format_laser_progress_readout(temp.0, laser.power_tw, laser.cooling_mode);
            format!("{prefix} — {}: {live}  |  [Esc]", body.name)
        } else {
            desc.banner_text.to_string()
        };
        for mut txt in &mut text_q {
            set_text_if_changed(&mut txt, banner_label.clone());
        }
    }
}
