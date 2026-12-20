//! Shared draggable & dockable floating window frame helper for Protostellar HUD drawers.
//!
//! Any floating panel root with [`DraggableWindowRoot`] and a header row tagged with
//! [`DraggableWindowTitleBar`] can be grabbed and repositioned anywhere in the viewport
//! (HiDPI-safe via `ComputedNode::inverse_scale_factor()`), automatically rises to the
//! top `ZIndex` on grab, and can be reset to its docked anchor via [`WindowDockResetButton`].

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::game::ui::types::HudButton;

/// Marks a floating drawer root node as draggable and stores its default docked anchor.
#[derive(Component, Debug, Clone, Copy)]
pub struct DraggableWindowRoot {
    pub default_left: Val,
    pub default_top: Val,
    pub default_right: Val,
    pub default_margin: UiRect,
}

impl DraggableWindowRoot {
    /// Captures the current `left`, `top`, `right`, and `margin` of a root `Node` as its dock anchor.
    #[must_use]
    pub const fn from_node(node: &Node) -> Self {
        Self {
            default_left: node.left,
            default_top: node.top,
            default_right: node.right,
            default_margin: node.margin,
        }
    }
}

/// Marks a drawer's title bar row as a pointer drag handle for its ancestor [`DraggableWindowRoot`].
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct DraggableWindowTitleBar;

/// Optional title-bar button that resets its ancestor [`DraggableWindowRoot`] to its docked anchor.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct WindowDockResetButton;

/// Global drag state & dynamic z-order counter for all draggable HUD drawers.
#[derive(Resource, Debug, Clone)]
pub struct WindowDragState {
    pub active_window: Option<Entity>,
    pub grab_offset_logical: Vec2,
    pub top_z: i32,
    pub reset_all_requested: bool,
}

impl Default for WindowDragState {
    fn default() -> Self {
        Self {
            active_window: None,
            grab_offset_logical: Vec2::ZERO,
            top_z: 72,
            reset_all_requested: false,
        }
    }
}

/// Restores a draggable drawer `Node` to its initial docked anchor.
pub fn reset_window_to_default(root: &DraggableWindowRoot, node: &mut Node) {
    node.left = root.default_left;
    node.top = root.default_top;
    node.right = root.default_right;
    node.margin = root.default_margin;
}

impl WindowDragState {
    /// Allocates the next front-most `ZIndex` so focused/dragged windows rise above siblings.
    pub fn next_front_z(&mut self) -> ZIndex {
        self.top_z = self.top_z.saturating_add(1).min(400);
        ZIndex(self.top_z)
    }
}

/// Computes the clamped logical `(left, top)` coordinates for a dragged window so its title bar
/// never leaves the visible viewport.
#[must_use]
pub fn clamp_window_drag_position(
    cursor_logical: Vec2,
    grab_offset_logical: Vec2,
    window_size_logical: Vec2,
    viewport_size_logical: Vec2,
) -> Vec2 {
    let raw = cursor_logical - grab_offset_logical;
    let max_x =
        (viewport_size_logical.x - window_size_logical.x.min(viewport_size_logical.x - 16.0) - 8.0)
            .max(8.0);
    let max_y = (viewport_size_logical.y - 44.0).max(44.0);
    Vec2::new(raw.x.clamp(8.0, max_x), raw.y.clamp(40.0, max_y))
}

/// Spawns a native `2 × 3` dot grip handle so draggable title bars have a clear visual affordance
/// without relying on Unicode font glyphs.
pub fn spawn_drag_grip_dots(parent: &mut ChildSpawnerCommands, dot_color: Color) {
    parent
        .spawn((
            Node {
                display: Display::Grid,
                grid_template_columns: RepeatedGridTrack::px(2, 3.0),
                column_gap: Val::Px(2.5),
                row_gap: Val::Px(2.5),
                padding: UiRect::axes(Val::Px(3.0), Val::Px(2.0)),
                align_items: AlignItems::Center,
                justify_items: JustifyItems::Center,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|grid| {
            for _ in 0..6 {
                grid.spawn((
                    Node {
                        width: Val::Px(2.5),
                        height: Val::Px(2.5),
                        border_radius: BorderRadius::all(Val::Px(1.25)),
                        ..default()
                    },
                    BackgroundColor(dot_color),
                    Pickable::IGNORE,
                ));
            }
        });
}

/// Returns standard shaded title-bar bundle components for any [`DraggableWindowTitleBar`].
#[must_use]
pub fn draggable_title_bar_bundle() -> (DraggableWindowTitleBar, Node, BackgroundColor, BorderColor)
{
    (
        DraggableWindowTitleBar,
        Node {
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            width: Val::Percent(100.0),
            padding: UiRect::axes(Val::Px(6.0), Val::Px(4.0)),
            margin: UiRect::bottom(Val::Px(2.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(4.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.06, 0.14, 0.26, 0.88)),
        BorderColor::all(Color::srgba(0.32, 0.70, 0.96, 0.45)),
    )
}

/// Spawns a compact `⌖` dock-reset button inside a draggable window's title bar.
pub fn spawn_window_dock_reset_button(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            WindowDockResetButton,
            bevy::ui::FocusPolicy::Block,
            bevy::picking::hover::Hovered::default(),
            Node {
                padding: UiRect::axes(Val::Px(5.0), Val::Px(1.5)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.06, 0.14, 0.24, 0.90)),
            BorderColor::all(Color::srgba(0.35, 0.78, 1.0, 0.65)),
        ))
        .with_children(|btn| {
            btn.spawn((
                Text::new("⌖"),
                TextFont {
                    font_size: FontSize::Px(10.0),
                    ..default()
                },
                TextColor(Color::srgb(0.65, 0.92, 1.0)),
                Pickable::IGNORE,
            ));
        });
}

/// Returns `true` when logical `cursor` falls inside the UI node's HiDPI-adjusted bounds.
#[must_use]
pub fn logical_rect_contains(
    cursor: Vec2,
    computed: &ComputedNode,
    gtf: &UiGlobalTransform,
) -> bool {
    let inv = computed.inverse_scale_factor();
    let half = computed.size() * inv * 0.5;
    if half.x <= 0.5 || half.y <= 0.5 {
        return false;
    }
    let center = gtf.translation * inv;
    cursor.x >= center.x - half.x
        && cursor.x <= center.x + half.x
        && cursor.y >= center.y - half.y
        && cursor.y <= center.y + half.y
}

fn has_ancestor(start: Entity, target: Entity, parents: &Query<&ChildOf>) -> bool {
    let mut cur = start;
    for _ in 0..8 {
        if cur == target {
            return true;
        }
        if let Ok(parent) = parents.get(cur) {
            cur = parent.parent();
        } else {
            break;
        }
    }
    false
}

fn find_draggable_ancestor(
    start: Entity,
    parents: &Query<&ChildOf>,
    windows_q: &Query<
        (
            &DraggableWindowRoot,
            &mut Node,
            &ComputedNode,
            &UiGlobalTransform,
            Option<&mut ZIndex>,
        ),
        Without<DraggableWindowTitleBar>,
    >,
) -> Option<Entity> {
    let mut cur = start;
    for _ in 0..8 {
        if windows_q.contains(cur) {
            return Some(cur);
        }
        if let Ok(parent) = parents.get(cur) {
            cur = parent.parent();
        } else {
            break;
        }
    }
    None
}

/// Updates subtle hover and active-drag highlight colors on draggable drawer title bars.
#[allow(
    clippy::type_complexity,
    reason = "Queries title-bar geometry and optional background/border style components"
)]
fn update_title_bar_hover_styles(
    cursor: Option<Vec2>,
    active_window: Option<Entity>,
    parents: &Query<&ChildOf>,
    title_bars: &mut Query<
        (
            Entity,
            &ComputedNode,
            &UiGlobalTransform,
            Option<&mut BackgroundColor>,
            Option<&mut BorderColor>,
        ),
        With<DraggableWindowTitleBar>,
    >,
) {
    for (bar_ent, computed, gtf, opt_bg, opt_border) in title_bars {
        let hovered = cursor.is_some_and(|c| logical_rect_contains(c, computed, gtf));
        let active_bar = active_window.is_some_and(|w| has_ancestor(bar_ent, w, parents));
        if let Some(mut bg) = opt_bg {
            let next_bg = BackgroundColor(if active_bar {
                Color::srgba(0.14, 0.28, 0.46, 0.96)
            } else if hovered {
                Color::srgba(0.10, 0.22, 0.38, 0.94)
            } else {
                Color::srgba(0.06, 0.14, 0.26, 0.88)
            });
            bg.set_if_neq(next_bg);
        }
        if let Some(mut border) = opt_border {
            let next_border = BorderColor::all(if active_bar {
                Color::srgba(1.0, 0.82, 0.35, 0.85)
            } else if hovered {
                Color::srgba(0.48, 0.88, 1.0, 0.80)
            } else {
                Color::srgba(0.32, 0.70, 0.96, 0.45)
            });
            border.set_if_neq(next_border);
        }
    }
}

/// Handles grabbing, dragging, z-order raising, title-bar hover feedback, and dock-resetting
/// for all [`DraggableWindowRoot`] drawers across the HUD.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Coordinates title-bar drag hits, hover highlights, dock resets, z-order promotion, and viewport clamping"
)]
pub fn handle_draggable_windows_system(
    mut drag_state: ResMut<WindowDragState>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    parents: Query<&ChildOf>,
    hud_buttons: Query<(Entity, &ComputedNode, &UiGlobalTransform), With<HudButton>>,
    dock_buttons: Query<(Entity, &ComputedNode, &UiGlobalTransform), With<WindowDockResetButton>>,
    mut title_bars: Query<
        (
            Entity,
            &ComputedNode,
            &UiGlobalTransform,
            Option<&mut BackgroundColor>,
            Option<&mut BorderColor>,
        ),
        With<DraggableWindowTitleBar>,
    >,
    mut win_roots: Query<
        (
            &DraggableWindowRoot,
            &mut Node,
            &ComputedNode,
            &UiGlobalTransform,
            Option<&mut ZIndex>,
        ),
        Without<DraggableWindowTitleBar>,
    >,
) {
    if drag_state.reset_all_requested {
        drag_state.reset_all_requested = false;
        drag_state.active_window = None;
        for (root_anchor, mut node, _, _, _) in &mut win_roots {
            reset_window_to_default(root_anchor, &mut node);
        }
    }

    let Ok(window) = windows.single() else {
        return;
    };
    let viewport = Vec2::new(window.width(), window.height());
    let cursor = window.cursor_position();

    update_title_bar_hover_styles(cursor, drag_state.active_window, &parents, &mut title_bars);

    if !mouse.pressed(MouseButton::Left) {
        drag_state.active_window = None;
        return;
    }
    let Some(cursor) = cursor else {
        return;
    };

    if mouse.just_pressed(MouseButton::Left) {
        // 1. Check dock-reset buttons first so clicking ⌖ snaps the drawer back immediately.
        for (btn_ent, computed, gtf) in &dock_buttons {
            if logical_rect_contains(cursor, computed, gtf)
                && let Some(win_ent) = find_draggable_ancestor(btn_ent, &parents, &win_roots)
                && let Ok((cfg, mut node, _, _, _)) = win_roots.get_mut(win_ent)
            {
                node.left = cfg.default_left;
                node.top = cfg.default_top;
                node.right = cfg.default_right;
                node.margin = cfg.default_margin;
                drag_state.active_window = None;
                return;
            }
        }

        // 2. Pick the front-most visible title bar under the cursor (ignoring clicks on buttons inside it).
        let mut best: Option<(i32, Entity, Entity)> = None;
        for (bar_ent, computed, gtf, _, _) in &title_bars {
            if !logical_rect_contains(cursor, computed, gtf) {
                continue;
            }
            let over_bar_button = hud_buttons.iter().any(|(btn_ent, b_comp, b_gtf)| {
                has_ancestor(btn_ent, bar_ent, &parents)
                    && logical_rect_contains(cursor, b_comp, b_gtf)
            });
            if over_bar_button {
                continue;
            }
            if let Some(win_ent) = find_draggable_ancestor(bar_ent, &parents, &win_roots)
                && let Ok((_, node, _, _, opt_z)) = win_roots.get(win_ent)
                && node.display != Display::None
            {
                let z = opt_z.map_or(0, |z| z.0);
                if best.is_none_or(|(bz, _, _)| z >= bz) {
                    best = Some((z, win_ent, bar_ent));
                }
            }
        }

        if let Some((_, win_ent, _)) = best
            && let Ok((_, _, win_computed, win_gtf, opt_z)) = win_roots.get_mut(win_ent)
        {
            let inv = win_computed.inverse_scale_factor();
            let top_left = (win_gtf.translation - win_computed.size() * 0.5) * inv;
            drag_state.active_window = Some(win_ent);
            drag_state.grab_offset_logical = cursor - top_left;
            if let Some(mut z) = opt_z {
                *z = drag_state.next_front_z();
            }
        }
    }

    if let Some(win_ent) = drag_state.active_window
        && let Ok((_, mut node, win_computed, _, _)) = win_roots.get_mut(win_ent)
    {
        if node.display == Display::None {
            drag_state.active_window = None;
            return;
        }
        let inv = win_computed.inverse_scale_factor();
        let win_size = win_computed.size() * inv;
        let clamped =
            clamp_window_drag_position(cursor, drag_state.grab_offset_logical, win_size, viewport);
        node.left = Val::Px(clamped.x);
        node.top = Val::Px(clamped.y);
        node.right = Val::Auto;
        node.margin = UiRect::ZERO;
    }
}
