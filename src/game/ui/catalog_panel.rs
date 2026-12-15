//! Real-World Object Catalog & Side-by-Side 1:1 Size Comparison ("Chart Mode") Drawer (Phase 4).

use std::fmt::Write as _;

use bevy::prelude::*;

use crate::game::ui::sci_fi_widgets::{css_grid_node, spawn_horizontal_bar_chart_row};
use crate::game::ui::types::{UiButtonAction, create_compact_button};
use crate::game::ui::window_frame::{
    DraggableWindowRoot, draggable_title_bar_bundle, spawn_drag_grip_dots,
    spawn_window_dock_reset_button,
};
use crate::simulation::scenarios::{
    CatalogCategory, CatalogSpawnMode, catalog_objects_in_category, compute_scale_comparison,
};

/// State for the floating Real-World Object Catalog & 1:1 Size Comparison drawer.
#[derive(Resource, Debug, Clone)]
pub struct CatalogPanelState {
    pub is_open: bool,
    pub category: CatalogCategory,
    pub selected_index: usize,
    pub spawn_mode: CatalogSpawnMode,
    pub comparison_ids: Vec<&'static str>,
}

impl Default for CatalogPanelState {
    fn default() -> Self {
        Self {
            is_open: false,
            category: CatalogCategory::Terrestrial,
            selected_index: 2, // Earth
            spawn_mode: CatalogSpawnMode::OrbitStar,
            comparison_ids: vec!["earth", "jupiter", "sun"],
        }
    }
}

impl CatalogPanelState {
    pub fn cycle_category(&mut self) {
        self.category = self.category.cycle();
        self.selected_index = 0;
    }

    pub fn next_object(&mut self) {
        let list = catalog_objects_in_category(self.category);
        if !list.is_empty() {
            self.selected_index = (self.selected_index + 1) % list.len();
        }
    }

    #[must_use]
    pub fn selected_object(
        &self,
    ) -> Option<&'static crate::simulation::scenarios::CatalogObjectSpec> {
        let list = catalog_objects_in_category(self.category);
        list.get(self.selected_index.min(list.len().saturating_sub(1)))
            .copied()
    }

    pub fn pin_selected_to_comparison(&mut self) -> Option<&'static str> {
        let spec = self.selected_object()?;
        if !self.comparison_ids.contains(&spec.id) {
            if self.comparison_ids.len() >= 5 {
                self.comparison_ids.remove(0);
            }
            self.comparison_ids.push(spec.id);
        }
        Some(spec.name)
    }

    /// Formats the selected object dossier + live 1:1 proportional diameter chart.
    #[must_use]
    pub fn format_panel_text(&self) -> String {
        let mut out = String::with_capacity(512);
        let list = catalog_objects_in_category(self.category);
        let _ = writeln!(
            out,
            "Category: {} ({}/{}) | Spawn Mode: {}",
            self.category.label(),
            (self.selected_index + 1).min(list.len()),
            list.len(),
            self.spawn_mode.label(),
        );
        if let Some(spec) = self.selected_object() {
            let _ = writeln!(
                out,
                "▶ {} — {}\n  Mass: {:.4} M⊕ | Radius: {:.0} km ({:.2} R⊕) | Temp: {:.0} K\n  Gravity: {:.2} g | Escape v: {:.1} km/s | Orbit: {:.2} AU",
                spec.name,
                spec.tagline,
                spec.mass_earth,
                spec.radius_km,
                spec.radius_km / 6371.0,
                spec.temp_k,
                spec.surface_gravity_g(),
                spec.escape_velocity_km_s(),
                spec.default_orbit_au,
            );
        }
        out.push_str("\n━━━ 1:1 SCALE COMPARISON CHART ━━━\n");
        let rows = compute_scale_comparison(&self.comparison_ids);
        if rows.is_empty() {
            out.push_str("(Pin 2–5 worlds to compare diameters at true 1:1 scale)");
        } else {
            for r in rows {
                let bars = ((r.radius_ratio_to_max * 22.0).round() as usize).clamp(1, 22);
                let bar: String = "█".repeat(bars);
                let _ = writeln!(
                    out,
                    "{:<12} |{:<22}| {:.0} km ({:.2} R⊕ | {:.2} g)",
                    r.name.chars().take(12).collect::<String>(),
                    bar,
                    r.radius_km,
                    r.radius_earth,
                    r.gravity_g,
                );
            }
        }
        out
    }
}

#[derive(Component)]
pub struct CatalogPanelRoot;

#[derive(Component)]
pub struct CatalogPanelText;

#[derive(Component, Clone, Copy)]
pub struct CatalogScaleBarRow(pub usize);

#[derive(Component, Clone, Copy)]
pub struct CatalogScaleBarLabel(pub usize);

#[derive(Component, Clone, Copy)]
pub struct CatalogScaleBarFill(pub usize);

#[derive(Component, Clone, Copy)]
pub struct CatalogScaleBarValue(pub usize);

/// Spawns the hidden Real-World Catalog & 1:1 Size Comparison drawer.
pub fn spawn_catalog_panel(parent: &mut ChildSpawnerCommands) {
    let root_node = Node {
        position_type: PositionType::Absolute,
        top: Val::Px(74.0),
        left: Val::Percent(50.0),
        margin: UiRect::left(Val::Px(-260.0)),
        width: Val::Px(520.0),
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
            CatalogPanelRoot,
            DraggableWindowRoot::from_node(&root_node),
            bevy::ui::FocusPolicy::Block,
            root_node,
            BackgroundColor(Color::srgba(0.02, 0.05, 0.10, 0.95)),
            BorderColor::all(Color::srgba(0.45, 0.85, 1.0, 0.82)),
            ZIndex(66),
            Name::new("CatalogPanel"),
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
                            Text::new("📚 REAL-WORLD CATALOG & 1:1 SCALE CHART"),
                            TextFont {
                                font_size: FontSize::Px(11.5),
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
                            UiButtonAction::ToggleCatalogPanel,
                            "✕",
                            Color::srgba(0.22, 0.08, 0.12, 0.90),
                            Color::srgb(1.0, 0.50, 0.58),
                        );
                    });
                });

            panel.spawn((
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(10.0),
                    ..default()
                },
                TextColor(Color::srgb(0.86, 0.93, 0.99)),
                CatalogPanelText,
            ));

            // Native bevy_ui 1:1 Scale Comparison Bar Chart (up to 5 pinned worlds)
            spawn_catalog_scale_chart(panel);
            spawn_catalog_actions(panel);
        });
}

fn spawn_catalog_scale_chart(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                width: Val::Percent(100.0),
                row_gap: Val::Px(4.0),
                padding: UiRect::all(Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.015, 0.035, 0.075, 0.90)),
            BorderColor::all(Color::srgba(0.28, 0.65, 0.90, 0.45)),
        ))
        .with_children(|chart| {
            let palette = [
                Color::srgb(0.32, 0.84, 1.0),
                Color::srgb(0.95, 0.72, 0.34),
                Color::srgb(0.50, 0.95, 0.68),
                Color::srgb(0.84, 0.62, 1.0),
                Color::srgb(1.0, 0.52, 0.58),
            ];
            for (idx, bar_color) in palette.into_iter().enumerate() {
                spawn_horizontal_bar_chart_row(
                    chart,
                    CatalogScaleBarRow(idx),
                    CatalogScaleBarLabel(idx),
                    CatalogScaleBarFill(idx),
                    CatalogScaleBarValue(idx),
                    bar_color,
                );
            }
        });
}

fn spawn_catalog_actions(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn(css_grid_node(3, 5.0, 4.0))
        .with_children(|row| {
            create_compact_button(
                row,
                UiButtonAction::CatalogCycleCategory,
                "🗂️ Category",
                Color::srgba(0.08, 0.14, 0.24, 0.90),
                Color::srgb(0.55, 0.88, 1.0),
            );
            create_compact_button(
                row,
                UiButtonAction::CatalogNextObject,
                "⏭️ Next World",
                Color::srgba(0.10, 0.14, 0.22, 0.90),
                Color::srgb(0.72, 0.90, 1.0),
            );
            create_compact_button(
                row,
                UiButtonAction::CatalogSpawnSelected,
                "🚀 Spawn in Orbit",
                Color::srgba(0.06, 0.22, 0.14, 0.92),
                Color::srgb(0.42, 0.96, 0.65),
            );
            create_compact_button(
                row,
                UiButtonAction::CatalogCycleSpawnMode,
                "🎯 Spawn Mode",
                Color::srgba(0.18, 0.14, 0.06, 0.92),
                Color::srgb(1.0, 0.80, 0.42),
            );
            create_compact_button(
                row,
                UiButtonAction::CatalogPinComparison,
                "📏 Pin to 1:1 Chart",
                Color::srgba(0.16, 0.12, 0.26, 0.90),
                Color::srgb(0.84, 0.68, 1.0),
            );
            create_compact_button(
                row,
                UiButtonAction::CatalogClearComparison,
                "🧹 Clear Chart",
                Color::srgba(0.20, 0.10, 0.10, 0.90),
                Color::srgb(1.0, 0.60, 0.60),
            );
        });
}

/// Syncs drawer visibility, catalog dossier text, and live native 1:1 scale comparison bars.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Syncs catalog root, dossier text, and disjoint bar-chart rows/labels/fills/values"
)]
pub fn update_catalog_panel_ui(
    panel: Res<CatalogPanelState>,
    mut root_q: Query<
        &mut Node,
        (
            With<CatalogPanelRoot>,
            Without<CatalogScaleBarRow>,
            Without<CatalogScaleBarFill>,
        ),
    >,
    mut text_q: Query<
        &mut Text,
        (
            With<CatalogPanelText>,
            Without<CatalogScaleBarLabel>,
            Without<CatalogScaleBarValue>,
        ),
    >,
    mut bar_row_q: Query<
        (&mut Node, &CatalogScaleBarRow),
        (Without<CatalogPanelRoot>, Without<CatalogScaleBarFill>),
    >,
    mut bar_fill_q: Query<
        (&mut Node, &CatalogScaleBarFill),
        (Without<CatalogPanelRoot>, Without<CatalogScaleBarRow>),
    >,
    mut bar_label_q: Query<
        (&mut Text, &CatalogScaleBarLabel),
        (Without<CatalogPanelText>, Without<CatalogScaleBarValue>),
    >,
    mut bar_val_q: Query<
        (&mut Text, &CatalogScaleBarValue),
        (Without<CatalogPanelText>, Without<CatalogScaleBarLabel>),
    >,
) {
    if !panel.is_changed() {
        return;
    }
    let target = if panel.is_open {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in root_q.iter_mut() {
        if node.display != target {
            node.display = target;
        }
    }
    if !panel.is_open {
        return;
    }
    let body = panel.format_panel_text();
    for mut t in text_q.iter_mut() {
        if t.0 != body {
            t.0.clone_from(&body);
        }
    }
    let rows = compute_scale_comparison(&panel.comparison_ids);
    for (mut node, row_idx) in bar_row_q.iter_mut() {
        node.display = if row_idx.0 < rows.len() {
            Display::Grid
        } else {
            Display::None
        };
    }
    for (mut node, fill_idx) in bar_fill_q.iter_mut() {
        if let Some(r) = rows.get(fill_idx.0) {
            node.width = Val::Percent((r.radius_ratio_to_max * 100.0).clamp(3.0, 100.0) as f32);
        }
    }
    for (mut t, lbl_idx) in bar_label_q.iter_mut() {
        if let Some(r) = rows.get(lbl_idx.0)
            && t.0 != r.name
        {
            t.0.clone_from(&r.name);
        }
    }
    for (mut t, val_idx) in bar_val_q.iter_mut() {
        if let Some(r) = rows.get(val_idx.0) {
            let val = format!("{:.0} km ({:.2} R⊕)", r.radius_km, r.radius_earth);
            if t.0 != val {
                t.0 = val;
            }
        }
    }
}
