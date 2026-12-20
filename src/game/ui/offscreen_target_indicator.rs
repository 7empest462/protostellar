//! Off-Screen Target Direction Arrow & One-Click Fly-To (Intuitive UX #5).
//!
//! When a body or spacecraft is selected (`PlayerInteractionState::selected_entity`) but
//! currently lies outside the 3D camera frustum (or behind the camera), pins a compact,
//! clickable directional indicator pill along the viewport border pointing toward it
//! (e.g., `▶ Earth · 1.42 AU [F]`). Clicking the pill triggers `UiButtonAction::FocusLock`
//! for an immediate smooth camera fly-to.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::rendering::origin::RenderOrigin;
use crate::simulation::components::{CelestialBody, SimPosition};
use crate::simulation::resources::PlayerInteractionState;
use crate::utils::constants::AU_TO_KM;

use super::command_palette::CommandPaletteState;
use super::title_screen::TitleScreenState;
use super::types::{HudButton, HudVisibilityState, UiButtonAction};
use super::update::{set_display_if_changed, set_text_if_changed};

/// Marker component for the edge-pinned Off-Screen Target Indicator button.
#[derive(Component, Debug, Clone, Copy)]
pub struct OffscreenTargetIndicatorRoot;

/// Marker component for the Off-Screen Target Indicator text label.
#[derive(Component, Debug, Clone, Copy)]
pub struct OffscreenTargetIndicatorText;

/// Computed viewport-border placement and directional glyph for an off-screen target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OffscreenIndicatorPlacement {
    pub x_px: f32,
    pub y_px: f32,
    pub arrow: &'static str,
}

/// Maps a 2D screen-space direction `(dx, dy)` (with `+y` downward) to an 8-way arrow glyph.
#[must_use]
pub fn direction_to_arrow_glyph(dir: Vec2) -> &'static str {
    let angle = dir.y.atan2(dir.x); // 0 = right, +PI/2 = down, -PI/2 = up
    let octant =
        ((angle + std::f32::consts::PI) / std::f32::consts::FRAC_PI_4 + 0.5).floor() as i32;
    match octant.rem_euclid(8) {
        0 => "◀",
        1 => "◤",
        2 => "▲",
        3 => "◥",
        4 => "▶",
        5 => "◢",
        6 => "▼",
        _ => "◣",
    }
}

/// Formats camera-to-target distance in AU or km for the off-screen indicator pill.
#[must_use]
pub fn format_offscreen_distance_au(dist_au: f64) -> String {
    if !dist_au.is_finite() || dist_au < 0.0 {
        return "0 AU".to_string();
    }
    if dist_au < 0.005 {
        let km = dist_au * AU_TO_KM;
        if km >= 1_000.0 {
            format!("{:.0}k km", km / 1_000.0)
        } else {
            format!("{km:.0} km")
        }
    } else if dist_au < 100.0 {
        format!("{dist_au:.2} AU")
    } else if dist_au < 10_000.0 {
        format!("{dist_au:.0} AU")
    } else {
        format!("{:.1}k AU", dist_au / 1_000.0)
    }
}

/// Computes the screen-edge pill position when a target lies outside the viewport or behind
/// the camera. Returns `None` when the target is already visible on screen.
#[must_use]
pub fn compute_offscreen_indicator_placement(
    viewport_size: Vec2,
    projected_pos: Option<Vec2>,
    is_in_front: bool,
    edge_margin_x: f32,
    edge_margin_y: f32,
) -> Option<OffscreenIndicatorPlacement> {
    if viewport_size.x <= 2.0 * edge_margin_x || viewport_size.y <= 2.0 * edge_margin_y {
        return None;
    }

    let screen = projected_pos?;
    let on_screen = is_in_front
        && screen.x >= 0.0
        && screen.x <= viewport_size.x
        && screen.y >= 0.0
        && screen.y <= viewport_size.y;
    if on_screen {
        return None;
    }

    let center = viewport_size * 0.5;
    let mut dir = screen - center;
    if !is_in_front {
        dir = -dir;
    }
    if dir.length_squared() < 1e-4 {
        dir = Vec2::new(0.0, 1.0);
    }
    let dir_norm = dir.normalize();

    let half_w = (viewport_size.x * 0.5 - edge_margin_x).max(16.0);
    let half_h = (viewport_size.y * 0.5 - edge_margin_y).max(16.0);
    let tx = if dir_norm.x.abs() > 1e-4 {
        half_w / dir_norm.x.abs()
    } else {
        f32::INFINITY
    };
    let ty = if dir_norm.y.abs() > 1e-4 {
        half_h / dir_norm.y.abs()
    } else {
        f32::INFINITY
    };
    let t = tx.min(ty);
    let edge_pos = center + dir_norm * t;

    Some(OffscreenIndicatorPlacement {
        x_px: edge_pos
            .x
            .clamp(edge_margin_x, viewport_size.x - edge_margin_x),
        y_px: edge_pos
            .y
            .clamp(edge_margin_y, viewport_size.y - edge_margin_y),
        arrow: direction_to_arrow_glyph(dir_norm),
    })
}

/// Spawns the pre-allocated, zero-churn Off-Screen Target Indicator button.
pub fn spawn_offscreen_target_indicator(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            HudButton,
            OffscreenTargetIndicatorRoot,
            UiButtonAction::FocusLock,
            bevy::ui::FocusPolicy::Block,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                border: UiRect::all(Val::Px(1.5)),
                border_radius: BorderRadius::all(Val::Px(14.0)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.11, 0.20, 0.92)),
            BorderColor::all(Color::srgba(0.38, 0.88, 1.0, 0.92)),
            ZIndex(58),
            Name::new("OffscreenTargetIndicator"),
        ))
        .with_children(|pill| {
            pill.spawn((
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.86, 0.96, 1.0)),
                OffscreenTargetIndicatorText,
                Pickable::IGNORE,
            ));
        });
}

/// Updates the Off-Screen Target Indicator position, arrow glyph, and distance label.
#[allow(
    clippy::too_many_arguments,
    reason = "Projects selected target into viewport space while respecting HUD and overlay visibility"
)]
pub fn update_offscreen_target_indicator_system(
    hud_visibility: Res<HudVisibilityState>,
    title_screen: Option<Res<TitleScreenState>>,
    palette: Option<Res<CommandPaletteState>>,
    player_state: Option<Res<PlayerInteractionState>>,
    origin: Option<Res<RenderOrigin>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    camera_q: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    targets_q: Query<(&CelestialBody, &SimPosition)>,
    mut root_q: Query<&mut Node, With<OffscreenTargetIndicatorRoot>>,
    mut text_q: Query<&mut Text, With<OffscreenTargetIndicatorText>>,
) {
    let blocked = hud_visibility.is_full_screen_clean
        || title_screen.is_some_and(|t| t.visible)
        || palette.is_some_and(|p| p.is_open);

    let placement_and_label = if blocked {
        None
    } else if let Some(sel) = player_state.as_deref().and_then(|p| p.selected_entity)
        && let Ok((body, sim_pos)) = targets_q.get(sel)
        && let Ok((camera, cam_global)) = camera_q.single()
        && let Ok(window) = windows.single()
    {
        let origin_center = origin.as_deref().map_or(bevy::math::DVec3::ZERO, |o| o.0);
        let render_pos = (sim_pos.0 - origin_center).as_vec3();
        let cam_to_target = render_pos - cam_global.translation();
        let is_in_front = cam_global.forward().as_vec3().dot(cam_to_target) > 0.0;

        let viewport = Vec2::new(window.width(), window.height());
        let (projected, projected_in_front) =
            if let Ok(screen) = camera.world_to_viewport(cam_global, render_pos) {
                (Some(screen), is_in_front)
            } else {
                // When the target lies behind the near plane, world_to_viewport returns Err;
                // project directly from camera-local (+X right, -Y down) so the edge arrow
                // points along the shortest turn toward the target without double-flipping.
                let local = cam_global.affine().inverse().transform_point3(render_pos);
                let fallback_dir = Vec2::new(local.x, -local.y);
                let dir = if fallback_dir.length_squared() > 1e-6 {
                    fallback_dir.normalize()
                } else {
                    Vec2::new(0.0, 1.0)
                };
                (
                    Some(viewport * 0.5 + dir * (viewport.x.max(viewport.y) + 500.0)),
                    true,
                )
            };
        let placement = compute_offscreen_indicator_placement(
            viewport,
            projected,
            projected_in_front,
            96.0,
            78.0,
        );
        placement.map(|p| {
            let dist_au = f64::from(cam_to_target.length());
            let dist_str = format_offscreen_distance_au(dist_au);
            let label = format!("{} {} · {dist_str} [F]", p.arrow, body.name);
            (p, label)
        })
    } else {
        None
    };

    for mut node in &mut root_q {
        if let Some((placement, _)) = placement_and_label.as_ref() {
            set_display_if_changed(&mut node, Display::Flex);
            let left = Val::Px((placement.x_px - 76.0).max(8.0));
            let top = Val::Px((placement.y_px - 14.0).max(58.0));
            if node.left != left {
                node.left = left;
            }
            if node.top != top {
                node.top = top;
            }
        } else {
            set_display_if_changed(&mut node, Display::None);
        }
    }

    if let Some((_, label)) = placement_and_label {
        for mut txt in &mut text_q {
            set_text_if_changed(&mut txt, label.clone());
        }
    }
}
