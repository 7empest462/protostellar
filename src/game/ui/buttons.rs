//! Helper functions for spawning styled sci-fi telemetry buttons and toolbar widgets.

use bevy::prelude::*;

use super::types::{HudButton, UiButtonAction};
use super::widgets::hud_font_source;

/// Stores the resting colors of a Quick Bar button so it can be dynamically highlighted without recreating the UI.
#[derive(Component, Debug, Clone, Copy)]
pub struct QuickBarButtonBaseColor {
    pub bg: Color,
    pub border: Color,
}

/// Helper function to create sci-fi telemetry button style (left accent bar + asymmetric bevel)
pub fn create_button(
    parent: &mut ChildSpawnerCommands,
    action: UiButtonAction,
    label: &str,
    bg_color: Color,
    border_color: Color,
) {
    parent
        .spawn((
            HudButton,
            action,
            Node {
                padding: UiRect::new(Val::Px(9.0), Val::Px(8.0), Val::Px(4.5), Val::Px(4.5)),
                margin: UiRect::all(Val::Px(2.0)),
                border: UiRect::new(Val::Px(2.5), Val::Px(0.5), Val::Px(0.5), Val::Px(0.5)),
                border_radius: BorderRadius {
                    top_left: Val::Px(1.5).into(),
                    top_right: Val::Px(7.0).into(),
                    bottom_right: Val::Px(1.5).into(),
                    bottom_left: Val::Px(7.0).into(),
                },
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                flex_shrink: 0.0,
                ..default()
            },
            BorderColor::all(border_color.with_alpha(0.85)),
            BackgroundColor(bg_color.with_alpha(0.82)),
        ))
        .with_children(|btn| {
            btn.spawn((
                Text::new(label),
                TextFont {
                    font: hud_font_source(),
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::srgb(0.92, 0.97, 1.0)),
                Pickable::IGNORE,
            ));
        });
}

/// Helper function to create compact sci-fi selectable button with base color memory for dense toolbars
pub fn create_compact_selectable_button(
    parent: &mut ChildSpawnerCommands,
    action: UiButtonAction,
    label: &str,
    bg_color: Color,
    border_color: Color,
    base_bg: Color,
    base_border: Color,
) {
    parent
        .spawn((
            HudButton,
            action,
            QuickBarButtonBaseColor {
                bg: base_bg,
                border: base_border,
            },
            Node {
                padding: UiRect::new(Val::Px(8.0), Val::Px(7.0), Val::Px(4.0), Val::Px(4.0)),
                margin: UiRect::all(Val::Px(1.5)),
                border: UiRect::new(Val::Px(2.5), Val::Px(0.5), Val::Px(0.5), Val::Px(0.5)),
                border_radius: BorderRadius {
                    top_left: Val::Px(1.5).into(),
                    top_right: Val::Px(6.0).into(),
                    bottom_right: Val::Px(1.5).into(),
                    bottom_left: Val::Px(6.0).into(),
                },
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                flex_shrink: 0.0,
                ..default()
            },
            BorderColor::all(border_color.with_alpha(0.88)),
            BackgroundColor(bg_color.with_alpha(0.80)),
        ))
        .with_children(|btn| {
            btn.spawn((
                Text::new(label),
                TextFont {
                    font: hud_font_source(),
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.92, 0.97, 1.0)),
                Pickable::IGNORE,
            ));
        });
}

/// Helper function to create compact sci-fi button for dense toolbars
pub fn create_compact_button(
    parent: &mut ChildSpawnerCommands,
    action: UiButtonAction,
    label: &str,
    bg_color: Color,
    border_color: Color,
) {
    parent
        .spawn((
            HudButton,
            action,
            Node {
                padding: UiRect::new(Val::Px(8.0), Val::Px(7.0), Val::Px(4.0), Val::Px(4.0)),
                margin: UiRect::all(Val::Px(1.5)),
                border: UiRect::new(Val::Px(2.5), Val::Px(0.5), Val::Px(0.5), Val::Px(0.5)),
                border_radius: BorderRadius {
                    top_left: Val::Px(1.5).into(),
                    top_right: Val::Px(6.0).into(),
                    bottom_right: Val::Px(1.5).into(),
                    bottom_left: Val::Px(6.0).into(),
                },
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                flex_shrink: 0.0,
                ..default()
            },
            BorderColor::all(border_color.with_alpha(0.85)),
            BackgroundColor(bg_color.with_alpha(0.78)),
        ))
        .with_children(|btn| {
            btn.spawn((
                Text::new(label),
                TextFont {
                    font: hud_font_source(),
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.92, 0.97, 1.0)),
                Pickable::IGNORE,
            ));
        });
}

/// Keeps the bottom clock bar's `▶ FWD` / `◀ REV` toggle button label and colors in sync with `TimeWarp::is_reversed`.
pub fn sync_time_direction_button_ui(
    time_warp: Res<crate::simulation::resources::TimeWarp>,
    mut btn_query: Query<
        (&mut BackgroundColor, &mut BorderColor),
        With<super::types::TimeDirectionButton>,
    >,
    mut text_query: Query<&mut Text, With<super::types::TimeDirectionButtonText>>,
) {
    if !time_warp.is_changed() {
        return;
    }
    let (label, bg, border) = if time_warp.is_reversed {
        (
            "◀ REV",
            Color::srgba(0.28, 0.12, 0.24, 0.94),
            Color::srgba(1.0, 0.55, 0.85, 0.95),
        )
    } else {
        (
            "▶ FWD",
            Color::srgba(0.06, 0.22, 0.20, 0.92),
            Color::srgba(0.35, 0.95, 0.78, 0.90),
        )
    };
    for (mut b_bg, mut b_border) in &mut btn_query {
        b_bg.0 = bg;
        *b_border = BorderColor::all(border);
    }
    for mut text in &mut text_query {
        super::update::set_text_if_changed(&mut text, label.to_string());
    }
}
