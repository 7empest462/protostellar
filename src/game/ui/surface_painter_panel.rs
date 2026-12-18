//! Interactive Planetary Surface Painter Studio Drawer.
//!
//! Renders a live `32 × 16` equirectangular biome map of the selected rocky planet or moon
//! using Bevy's Taffy `Display::Grid` engine. Players can click-and-drag directly across the
//! map to sculpt continents, flood oceans, carve basins, scorch magma craters, or freeze ice
//! sheets—with real-time synchronization back to the 3D planet's climate, oceans, and shaders.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::game::ui::sci_fi_widgets::css_grid_node;
use crate::game::ui::settings_panel::format_display_temperature;
use crate::game::ui::types::{HudButton, UiButtonAction, create_compact_button};
use crate::game::ui::window_frame::{
    DraggableWindowRoot, draggable_title_bar_bundle, logical_rect_contains, spawn_drag_grip_dots,
    spawn_window_dock_reset_button,
};
use crate::rendering::materials::PlanetMaterial;
use crate::rendering::origin::RenderOrigin;
use crate::simulation::components::{
    BodyType, CelestialBody, PlanetaryClimate, Radius, SimPosition, Temperature, VolatileInventory,
};
use crate::simulation::geology::{
    ApplySurfaceBrushEvent, PlanetarySurfaceGrid, SURFACE_GRID_LAT, SURFACE_GRID_LON,
    SurfaceBrushState, SurfaceCell, SurfacePaintBrush,
};
use crate::simulation::resources::{PlayerInteractionState, SimulationConfig};

/// Open/closed state and active map/3D-globe painting flags for the Surface Painter Studio drawer.
#[derive(Resource, Debug, Clone, Default)]
pub struct SurfacePainterPanelState {
    pub is_open: bool,
    pub is_painting_map: bool,
    /// When `true`, dragging directly over the 3D planet in the viewport paints onto its surface.
    pub globe_paint_mode: bool,
}

/// One-click whole-planet sculpting presets inside the Surface Painter Studio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceSculptPreset {
    OceanWorld,
    DryDesert,
    Snowball,
    MagmaWorld,
    ReseedTerrain,
}

impl SurfaceSculptPreset {
    pub const ALL: [(Self, &'static str, Color); 5] = [
        (Self::OceanWorld, "🌊 Ocean", Color::srgb(0.35, 0.85, 1.0)),
        (Self::DryDesert, "🏜️ Dry", Color::srgb(0.95, 0.72, 0.38)),
        (Self::Snowball, "❄️ Freeze", Color::srgb(0.75, 0.94, 1.0)),
        (Self::MagmaWorld, "🌋 Melt", Color::srgb(1.0, 0.48, 0.25)),
        (
            Self::ReseedTerrain,
            "🎲 Reseed",
            Color::srgb(0.72, 0.88, 0.72),
        ),
    ];
}

#[derive(Component)]
pub struct SurfacePainterPanelRoot;

#[derive(Component)]
pub struct SurfacePainterHeaderText;

#[derive(Component)]
pub struct SurfacePainterStatsText;

#[derive(Component)]
pub struct SurfacePainterMapCanvas;

#[derive(Component, Clone, Copy)]
pub struct SurfacePainterMapCell(pub usize);

#[derive(Component, Clone, Copy)]
pub struct SurfaceBrushModeButton(pub SurfacePaintBrush);

#[derive(Component, Clone, Copy)]
pub struct SurfaceBrushSizeButton(pub usize);

#[derive(Component, Clone, Copy)]
pub struct SurfaceSculptPresetButton(pub SurfaceSculptPreset);

#[derive(Component, Clone, Copy)]
pub struct SurfaceGlobePaintToggleButton;

/// Intersects a 3D ray with a sphere `(center, radius)` and returns the outward unit surface normal
/// at the nearest hit point in front of the ray origin.
#[must_use]
pub fn ray_sphere_hit_normal(
    ray_origin: Vec3,
    ray_dir: Vec3,
    sphere_center: Vec3,
    sphere_radius: f32,
) -> Option<Vec3> {
    if sphere_radius <= 1e-7 {
        return None;
    }
    let oc = ray_origin - sphere_center;
    let b = oc.dot(ray_dir);
    let c = oc.length_squared() - sphere_radius * sphere_radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    if t <= 0.0 {
        return None;
    }
    let hit = ray_origin + ray_dir * t;
    Some((hit - sphere_center).normalize_or_zero())
}

/// Transforms a world-space outward unit sphere normal into rotating crust-space `p_surf`
/// (matching `get_spun_p_surf` in `planet.wesl`) and returns `(lat_idx, lon_idx)`.
#[must_use]
pub fn world_normal_to_surface_grid_cell(
    surface_dir: Vec3,
    spin_axis_xyz: Vec3,
    spin_angle: f32,
) -> (usize, usize) {
    let s_axis = if spin_axis_xyz.length_squared() > 0.01 {
        spin_axis_xyz.normalize()
    } else {
        Vec3::Y
    };
    let s_ref = if s_axis.z.abs() > 0.95 {
        Vec3::Y
    } else {
        Vec3::Z
    };
    let s_tangent_x = s_axis.cross(s_ref).normalize_or_zero();
    let s_tangent_z = s_tangent_x.cross(s_axis);
    let p_tilted = Vec3::new(
        surface_dir.dot(s_tangent_x),
        surface_dir.dot(s_axis),
        surface_dir.dot(s_tangent_z),
    );
    let (s, c) = spin_angle.sin_cos();
    let p_surf = Vec3::new(
        p_tilted.x * c - p_tilted.z * s,
        p_tilted.y,
        p_tilted.x * s + p_tilted.z * c,
    )
    .normalize_or_zero();
    let u = (p_surf.z.atan2(p_surf.x) / std::f32::consts::TAU + 0.5).rem_euclid(1.0);
    let v = (p_surf.y.clamp(-1.0, 1.0).acos() / std::f32::consts::PI).clamp(0.0, 1.0);
    let lon = ((u * SURFACE_GRID_LON as f32).floor() as usize).min(SURFACE_GRID_LON - 1);
    let lat = ((v * SURFACE_GRID_LAT as f32).floor() as usize).min(SURFACE_GRID_LAT - 1);
    (lat, lon)
}

/// Maps a single [`SurfaceCell`] into a physical biome color for the live `32 × 16` map.
/// When `has_atmosphere_or_ocean` is `false`, barren airless worlds render grey-brown regolith
/// instead of emerald habitable lowlands.
#[must_use]
pub fn surface_cell_biome_color_for_world(
    cell: &SurfaceCell,
    has_atmosphere_or_ocean: bool,
) -> Color {
    if cell.magma_heat > 0.12 || cell.temperature_k >= 1050.0 {
        let hot = ((cell.temperature_k - 900.0) / 1400.0).clamp(0.0, 1.0);
        return Color::srgb(1.0, 0.28 + hot * 0.62, 0.05 + hot * 0.45);
    }
    if cell.ice_thickness_km > 0.05 {
        let thick = (cell.ice_thickness_km / 2.5).clamp(0.0, 1.0);
        return Color::srgb(
            0.76 + thick * 0.22,
            0.88 + thick * 0.11,
            0.96 + thick * 0.04,
        );
    }
    if cell.water_depth_km > 0.05 {
        let depth = (cell.water_depth_km / 4.5).clamp(0.0, 1.0);
        return Color::srgb(
            0.04 + (1.0 - depth) * 0.10,
            0.22 + (1.0 - depth) * 0.36,
            0.50 + (1.0 - depth) * 0.34,
        );
    }
    let elev = ((cell.elevation_km + 2.0) / 10.0).clamp(0.0, 1.0);
    if !has_atmosphere_or_ocean {
        // Airless rocky regolith (Moon, Mercury, asteroids): dark mare basins to pale highlands
        let g = 0.28 + elev * 0.34;
        return Color::srgb(g + 0.02, g, g - 0.02);
    }
    if elev > 0.72 {
        let peak = ((elev - 0.72) / 0.28).clamp(0.0, 1.0);
        return Color::srgb(0.55 + peak * 0.32, 0.54 + peak * 0.32, 0.56 + peak * 0.34);
    }
    if (265.0..=320.0).contains(&cell.temperature_k) {
        return Color::srgb(0.20 + elev * 0.26, 0.46 + elev * 0.10, 0.22 + elev * 0.12);
    }
    Color::srgb(0.46 + elev * 0.24, 0.34 + elev * 0.16, 0.22 + elev * 0.12)
}

/// Maps a single [`SurfaceCell`] into a vibrant physical biome color (assuming habitable atmosphere).
#[must_use]
pub fn surface_cell_biome_color(cell: &SurfaceCell) -> Color {
    surface_cell_biome_color_for_world(cell, true)
}

/// Converts a logical cursor position inside the `32 × 16` map canvas into `(lat_idx, lon_idx)`.
#[must_use]
pub fn cursor_to_surface_grid_cell(
    cursor_logical: Vec2,
    canvas_center_physical: Vec2,
    canvas_size_physical: Vec2,
    inverse_scale_factor: f32,
) -> Option<(usize, usize)> {
    let size = canvas_size_physical * inverse_scale_factor;
    if size.x <= 4.0 || size.y <= 4.0 {
        return None;
    }
    let top_left = canvas_center_physical * inverse_scale_factor - size * 0.5;
    let rel = cursor_logical - top_left;
    if rel.x < 0.0 || rel.y < 0.0 || rel.x > size.x || rel.y > size.y {
        return None;
    }
    let lon = ((rel.x / size.x) * SURFACE_GRID_LON as f32).floor() as usize;
    let lat = ((rel.y / size.y) * SURFACE_GRID_LAT as f32).floor() as usize;
    Some((lat.min(SURFACE_GRID_LAT - 1), lon.min(SURFACE_GRID_LON - 1)))
}

/// Spawns the hidden draggable Planetary Surface Painter Studio drawer.
pub fn spawn_surface_painter_panel(parent: &mut ChildSpawnerCommands) {
    let root_node = Node {
        position_type: PositionType::Absolute,
        top: Val::Px(74.0),
        left: Val::Percent(50.0),
        margin: UiRect::left(Val::Px(-240.0)),
        width: Val::Px(480.0),
        flex_direction: FlexDirection::Column,
        padding: UiRect::all(Val::Px(10.0)),
        border: UiRect::all(Val::Px(1.5)),
        border_radius: BorderRadius::all(Val::Px(6.0)),
        display: Display::None,
        row_gap: Val::Px(6.0),
        ..default()
    };
    parent
        .spawn((
            SurfacePainterPanelRoot,
            DraggableWindowRoot::from_node(&root_node),
            bevy::ui::FocusPolicy::Block,
            root_node,
            BackgroundColor(Color::srgba(0.02, 0.05, 0.10, 0.96)),
            BorderColor::all(Color::srgba(0.35, 0.88, 0.82, 0.85)),
            ZIndex(68),
            Name::new("SurfacePainterPanel"),
        ))
        .with_children(|panel| {
            spawn_painter_header(panel);
            panel.spawn((
                Text::new("Drag directly across the 32×16 planetary map to paint terrain, oceans, ice, or magma."),
                TextFont {
                    font_size: FontSize::Px(10.0),
                    ..default()
                },
                TextColor(Color::srgb(0.80, 0.93, 0.98)),
                SurfacePainterStatsText,
                Pickable::IGNORE,
            ));
            spawn_painter_map_grid(panel);
            spawn_painter_brush_controls(panel);
            spawn_painter_preset_row(panel);
        });
}

fn spawn_painter_header(panel: &mut ChildSpawnerCommands) {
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
                spawn_drag_grip_dots(left, Color::srgb(0.45, 0.95, 0.86));
                left.spawn((
                    Text::new("🎨 PLANETARY SURFACE PAINTER"),
                    TextFont {
                        font_size: FontSize::Px(11.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.45, 0.96, 0.88)),
                    SurfacePainterHeaderText,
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
                    UiButtonAction::ToggleSurfacePainterPanel,
                    "✕",
                    Color::srgba(0.22, 0.08, 0.12, 0.90),
                    Color::srgb(1.0, 0.50, 0.58),
                );
            });
        });
}

fn spawn_painter_map_grid(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            SurfacePainterMapCanvas,
            bevy::ui::FocusPolicy::Block,
            Node {
                display: Display::Grid,
                width: Val::Px(456.0),
                height: Val::Px(228.0),
                grid_template_columns: RepeatedGridTrack::flex(SURFACE_GRID_LON as u16, 1.0),
                grid_template_rows: RepeatedGridTrack::flex(SURFACE_GRID_LAT as u16, 1.0),
                border: UiRect::all(Val::Px(1.5)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.05, 0.09, 0.98)),
            BorderColor::all(Color::srgba(0.32, 0.78, 0.92, 0.72)),
        ))
        .with_children(|grid| {
            for idx in 0..(SURFACE_GRID_LAT * SURFACE_GRID_LON) {
                grid.spawn((
                    SurfacePainterMapCell(idx),
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.10, 0.14, 0.22)),
                    Pickable::IGNORE,
                ));
            }
        });
}

fn spawn_painter_brush_controls(panel: &mut ChildSpawnerCommands) {
    let brushes = [
        (
            SurfacePaintBrush::AddWater,
            "🌊 Water",
            Color::srgb(0.35, 0.85, 1.0),
        ),
        (
            SurfacePaintBrush::RaiseLand,
            "⛰️ Land",
            Color::srgb(0.50, 0.92, 0.58),
        ),
        (
            SurfacePaintBrush::LowerBasin,
            "🕳️ Basin",
            Color::srgb(0.76, 0.68, 0.52),
        ),
        (
            SurfacePaintBrush::HeatMagma,
            "🌋 Magma",
            Color::srgb(1.0, 0.48, 0.24),
        ),
        (
            SurfacePaintBrush::FreezeIce,
            "❄️ Ice",
            Color::srgb(0.78, 0.94, 1.0),
        ),
        (
            SurfacePaintBrush::Erase,
            "🧽 Erase",
            Color::srgb(0.88, 0.72, 1.0),
        ),
    ];
    panel
        .spawn(css_grid_node(6, 3.0, 3.0))
        .with_children(|row| {
            for (brush, label, color) in brushes {
                row.spawn((
                    HudButton,
                    SurfaceBrushModeButton(brush),
                    bevy::ui::FocusPolicy::Block,
                    Node {
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(4.0)),
                        border: UiRect::all(Val::Px(1.2)),
                        border_radius: BorderRadius::all(Val::Px(4.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.10, 0.18, 0.92)),
                    BorderColor::all(color.with_alpha(0.65)),
                ))
                .with_children(|btn| {
                    btn.spawn((
                        Text::new(label),
                        TextFont {
                            font_size: FontSize::Px(9.5),
                            ..default()
                        },
                        TextColor(color),
                        Pickable::IGNORE,
                    ));
                });
            }
        });

    let sizes = [
        (0_usize, "Fine 1×1"),
        (1_usize, "Med 3×3"),
        (2_usize, "Broad 5×5"),
        (4_usize, "Mega 9×9"),
    ];
    panel
        .spawn(css_grid_node(5, 4.0, 3.0))
        .with_children(|row| {
            for (rad, label) in sizes {
                row.spawn((
                    HudButton,
                    SurfaceBrushSizeButton(rad),
                    bevy::ui::FocusPolicy::Block,
                    Node {
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(3.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(3.5)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.06, 0.10, 0.18, 0.90)),
                    BorderColor::all(Color::srgba(0.42, 0.72, 0.95, 0.55)),
                ))
                .with_children(|btn| {
                    btn.spawn((
                        Text::new(label),
                        TextFont {
                            font_size: FontSize::Px(9.2),
                            ..default()
                        },
                        TextColor(Color::srgb(0.82, 0.92, 1.0)),
                        Pickable::IGNORE,
                    ));
                });
            }
            row.spawn((
                HudButton,
                SurfaceGlobePaintToggleButton,
                bevy::ui::FocusPolicy::Block,
                Node {
                    padding: UiRect::axes(Val::Px(4.0), Val::Px(3.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(3.5)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.06, 0.14, 0.20, 0.92)),
                BorderColor::all(Color::srgba(0.35, 0.90, 0.75, 0.65)),
            ))
            .with_children(|btn| {
                btn.spawn((
                    Text::new("🌍 3D Paint"),
                    TextFont {
                        font_size: FontSize::Px(9.2),
                        ..default()
                    },
                    TextColor(Color::srgb(0.55, 0.98, 0.82)),
                    Pickable::IGNORE,
                ));
            });
        });
}

fn spawn_painter_preset_row(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn(css_grid_node(5, 4.0, 3.0))
        .with_children(|row| {
            for (preset, label, color) in SurfaceSculptPreset::ALL {
                row.spawn((
                    HudButton,
                    SurfaceSculptPresetButton(preset),
                    bevy::ui::FocusPolicy::Block,
                    Node {
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(3.5)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(3.5)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.06, 0.09, 0.16, 0.92)),
                    BorderColor::all(color.with_alpha(0.55)),
                ))
                .with_children(|btn| {
                    btn.spawn((
                        Text::new(label),
                        TextFont {
                            font_size: FontSize::Px(9.2),
                            ..default()
                        },
                        TextColor(color),
                        Pickable::IGNORE,
                    ));
                });
            }
        });
}

/// Applies a whole-planet sculpt preset directly onto a [`PlanetarySurfaceGrid`].
pub fn apply_surface_sculpt_preset(
    grid: &mut PlanetarySurfaceGrid,
    seed: u64,
    preset: SurfaceSculptPreset,
) {
    let next_rev = grid.paint_revision.wrapping_add(1).max(1);
    if preset == SurfaceSculptPreset::ReseedTerrain {
        *grid = PlanetarySurfaceGrid::seed_from_world(seed, 288.0, 0.55);
    }
    for cell in &mut grid.cells {
        cell.paint_mask = 1.0;
        match preset {
            SurfaceSculptPreset::OceanWorld => {
                cell.elevation_km = (cell.elevation_km - 1.4).max(-6.0);
                cell.water_depth_km = (cell.water_depth_km + 2.8).min(8.0);
                cell.ice_thickness_km = 0.0;
                cell.magma_heat = 0.0;
                cell.temperature_k = cell.temperature_k.clamp(278.0, 315.0);
            }
            SurfaceSculptPreset::DryDesert => {
                cell.water_depth_km = 0.0;
                cell.ice_thickness_km = 0.0;
                cell.magma_heat = 0.0;
                cell.elevation_km = (cell.elevation_km + 0.8).clamp(-1.0, 12.0);
                cell.temperature_k = cell.temperature_k.clamp(310.0, 385.0);
            }
            SurfaceSculptPreset::Snowball => {
                cell.magma_heat = 0.0;
                cell.water_depth_km = 0.0;
                cell.ice_thickness_km = (cell.ice_thickness_km + 2.2).min(5.0);
                cell.temperature_k = 190.0;
            }
            SurfaceSculptPreset::MagmaWorld => {
                cell.water_depth_km = 0.0;
                cell.ice_thickness_km = 0.0;
                cell.magma_heat = 1.0;
                cell.temperature_k = 1650.0;
            }
            SurfaceSculptPreset::ReseedTerrain => {}
        }
    }
    grid.paint_revision = next_rev;
}

fn format_painter_header_and_stats<'a>(
    selected: Option<(&'a CelestialBody, Option<&'a PlanetarySurfaceGrid>)>,
    active_brush: SurfacePaintBrush,
) -> (String, String, Option<&'a PlanetarySurfaceGrid>) {
    match selected {
        Some((body, opt_grid))
            if !matches!(body.body_type, BodyType::GasGiant | BodyType::IceGiant)
                && !body.body_type.is_star_or_remnant() =>
        {
            let title = format!("🎨 SURFACE PAINTER — {}", body.name);
            let stats = if let Some(g) = opt_grid {
                let ocean = g.ocean_coverage_frac() * 100.0;
                let ice = g.ice_coverage_frac() * 100.0;
                let land = (100.0 - ocean - ice).max(0.0);
                let temp = format_display_temperature(f64::from(g.mean_temperature_k()));
                format!(
                    "Ocean: {ocean:.0}% | Ice: {ice:.0}% | Land: {land:.0}% | Mean Temp: {temp} | Drag map to paint {}",
                    active_brush.label()
                )
            } else {
                format!("Initializing 32×16 surface grid for {}...", body.name)
            };
            (title, stats, opt_grid)
        }
        Some((body, _)) => (
            format!("🎨 SURFACE PAINTER — {} (Non-Solid)", body.name),
            "Select a rocky planet or moon (Mercury, Venus, Earth, Mars, Moon) to paint its surface."
                .to_string(),
            None,
        ),
        None => (
            "🎨 PLANETARY SURFACE PAINTER".to_string(),
            "Select a rocky planet or moon to paint continents, oceans, ice, or magma.".to_string(),
            None,
        ),
    }
}

/// Handles click-and-drag painting on the `32 × 16` map canvas as well as brush mode,
/// brush size, and whole-planet preset buttons inside the Surface Painter Studio.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Handles map canvas drag painting, brush mode/size buttons, and whole-planet presets"
)]
pub fn handle_surface_painter_interaction_system(
    mut panel: ResMut<SurfacePainterPanelState>,
    mut brush_state: ResMut<SurfaceBrushState>,
    mut undo_history: Option<ResMut<crate::simulation::undo_history::SandboxUndoHistory>>,
    mouse: Res<ButtonInput<MouseButton>>,
    player_state: Res<PlayerInteractionState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    canvas_q: Query<(&ComputedNode, &UiGlobalTransform), With<SurfacePainterMapCanvas>>,
    mode_btns: Query<(&SurfaceBrushModeButton, &ComputedNode, &UiGlobalTransform)>,
    size_btns: Query<(&SurfaceBrushSizeButton, &ComputedNode, &UiGlobalTransform)>,
    globe_btn: Query<(&ComputedNode, &UiGlobalTransform), With<SurfaceGlobePaintToggleButton>>,
    preset_btns: Query<(
        &SurfaceSculptPresetButton,
        &ComputedNode,
        &UiGlobalTransform,
    )>,
    mut brush_events: MessageWriter<ApplySurfaceBrushEvent>,
    mut worlds: Query<(
        &CelestialBody,
        Option<&mut PlanetarySurfaceGrid>,
        Option<&mut PlanetaryClimate>,
        Option<&mut VolatileInventory>,
        Option<&mut Temperature>,
    )>,
) {
    if !panel.is_open || !mouse.pressed(MouseButton::Left) {
        panel.is_painting_map = false;
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };

    if mouse.just_pressed(MouseButton::Left) {
        for (btn, comp, gtf) in &mode_btns {
            if logical_rect_contains(cursor, comp, gtf) {
                brush_state.active_brush = btn.0;
                return;
            }
        }
        for (btn, comp, gtf) in &size_btns {
            if logical_rect_contains(cursor, comp, gtf) {
                brush_state.brush_radius_cells = btn.0;
                return;
            }
        }
        for (comp, gtf) in &globe_btn {
            if logical_rect_contains(cursor, comp, gtf) {
                panel.globe_paint_mode = !panel.globe_paint_mode;
                return;
            }
        }
        for (btn, comp, gtf) in &preset_btns {
            if logical_rect_contains(cursor, comp, gtf) {
                if let Some(target) = player_state.selected_entity
                    && let Ok((body, Some(mut grid), mut opt_clim, mut opt_vol, mut opt_temp)) =
                        worlds.get_mut(target)
                    && !matches!(body.body_type, BodyType::GasGiant | BodyType::IceGiant)
                    && !body.body_type.is_star_or_remnant()
                {
                    let before = grid.clone();
                    let seed = target
                        .to_bits()
                        .wrapping_add(brush_state.stroke_counter as u64 * 131);
                    brush_state.stroke_counter = brush_state.stroke_counter.wrapping_add(1);
                    apply_surface_sculpt_preset(&mut grid, seed, btn.0);
                    if let Some(ref mut undo) = undo_history {
                        undo.push_surface_grid_edit(
                            body.name.clone(),
                            format!("Sculpt {:?} on {}", btn.0, body.name),
                            &before,
                            &grid,
                        );
                    }
                    let ocean = grid.ocean_coverage_frac();
                    let ice = grid.ice_coverage_frac();
                    let mean_t = grid.mean_temperature_k();
                    if let Some(ref mut vol) = opt_vol {
                        vol.ocean_coverage_frac = ocean;
                    }
                    if let Some(ref mut clim) = opt_clim {
                        clim.surface_temperature_k = mean_t;
                        clim.polar_ice_cap_latitude_deg = (90.0 * (1.0 - ice)).clamp(0.0, 90.0);
                    }
                    if let Some(ref mut temp) = opt_temp {
                        temp.0 = f64::from(mean_t);
                    }
                }
                return;
            }
        }
    }

    let Some(target) = player_state.selected_entity else {
        return;
    };
    let Ok((canvas_comp, canvas_gtf)) = canvas_q.single() else {
        return;
    };
    if let Some((lat_idx, lon_idx)) = cursor_to_surface_grid_cell(
        cursor,
        canvas_gtf.translation,
        canvas_comp.size(),
        canvas_comp.inverse_scale_factor(),
    ) {
        panel.is_painting_map = true;
        brush_events.write(ApplySurfaceBrushEvent {
            target,
            lat_idx,
            lon_idx,
            brush: brush_state.active_brush,
            radius_cells: brush_state.brush_radius_cells,
        });
    }
}

/// Allows direct 3D globe painting by raycasting the cursor onto the selected rotating planet
/// whenever the Surface Painter Studio is open and either `🌍 3D Paint` is active or `Shift` is held.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Raycasts 3D camera onto selected solid planet sphere and converts hit normal to crust-space grid cell"
)]
pub fn handle_3d_globe_painting_system(
    panel: Res<SurfacePainterPanelState>,
    brush_state: Res<SurfaceBrushState>,
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Option<Res<ButtonInput<KeyCode>>>,
    player_state: Res<PlayerInteractionState>,
    sim_cfg: Res<SimulationConfig>,
    origin: Option<Res<RenderOrigin>>,
    materials: Option<Res<Assets<PlanetMaterial>>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    panel_rect_q: Query<(&ComputedNode, &UiGlobalTransform), With<SurfacePainterPanelRoot>>,
    camera_q: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    targets: Query<(
        &CelestialBody,
        &SimPosition,
        &Radius,
        Option<&MeshMaterial3d<PlanetMaterial>>,
    )>,
    mut brush_events: MessageWriter<ApplySurfaceBrushEvent>,
) {
    if !panel.is_open || panel.is_painting_map || !mouse.pressed(MouseButton::Left) {
        return;
    }
    let shift_held = keyboard
        .as_deref()
        .is_some_and(|kb| kb.pressed(KeyCode::ShiftLeft) || kb.pressed(KeyCode::ShiftRight));
    if !panel.globe_paint_mode && !shift_held {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    // Don't paint through the Surface Painter drawer itself.
    if panel_rect_q
        .iter()
        .any(|(comp, gtf)| logical_rect_contains(cursor, comp, gtf))
    {
        return;
    }
    let Some(target) = player_state.selected_entity else {
        return;
    };
    let (Ok((camera, cam_gtf)), Ok((body, pos, rad, opt_mat))) =
        (camera_q.single(), targets.get(target))
    else {
        return;
    };
    if matches!(body.body_type, BodyType::GasGiant | BodyType::IceGiant)
        || body.body_type.is_star_or_remnant()
    {
        return;
    }
    let Ok(ray) = camera.viewport_to_world(cam_gtf, cursor) else {
        return;
    };
    let render_origin = origin.as_deref().copied().unwrap_or_default();
    let center = render_origin.to_render(pos.0);
    let vis_r = sim_cfg.calc_visual_radius_for_type(rad.0, body.body_type);
    let Some(hit_norm) = ray_sphere_hit_normal(ray.origin, *ray.direction, center, vis_r) else {
        return;
    };
    let (spin_axis, spin_angle) = opt_mat
        .and_then(|mh| materials.as_deref().and_then(|ms| ms.get(&mh.0)))
        .map_or((Vec3::Y, 0.0_f32), |m| {
            (
                m.extension.uniforms.spin_axis.truncate(),
                m.extension.uniforms.spin_angle,
            )
        });
    let (lat_idx, lon_idx) = world_normal_to_surface_grid_cell(hit_norm, spin_axis, spin_angle);
    brush_events.write(ApplySurfaceBrushEvent {
        target,
        lat_idx,
        lon_idx,
        brush: brush_state.active_brush,
        radius_cells: brush_state.brush_radius_cells,
    });
}

fn style_toggle_button(
    bg: &mut BackgroundColor,
    border: &mut BorderColor,
    active: bool,
    active_bg: Color,
    idle_bg: Color,
    active_border: Color,
    idle_border: Color,
) {
    bg.0 = if active { active_bg } else { idle_bg };
    *border = BorderColor::all(if active { active_border } else { idle_border });
}

type PainterModeBtnQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static SurfaceBrushModeButton,
        &'static mut BackgroundColor,
        &'static mut BorderColor,
    ),
    (
        Without<SurfacePainterMapCell>,
        Without<SurfaceBrushSizeButton>,
        Without<SurfaceGlobePaintToggleButton>,
    ),
>;

type PainterSizeBtnQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static SurfaceBrushSizeButton,
        &'static mut BackgroundColor,
        &'static mut BorderColor,
    ),
    (
        Without<SurfacePainterMapCell>,
        Without<SurfaceBrushModeButton>,
        Without<SurfaceGlobePaintToggleButton>,
    ),
>;

type PainterGlobeBtnQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut BackgroundColor, &'static mut BorderColor),
    (
        With<SurfaceGlobePaintToggleButton>,
        Without<SurfacePainterMapCell>,
        Without<SurfaceBrushModeButton>,
        Without<SurfaceBrushSizeButton>,
    ),
>;

/// Syncs Surface Painter Studio visibility, live `32 × 16` cell colors, active brush highlights,
/// and planetary biome telemetry readout.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Syncs painter root visibility, 512 grid cell colors, active button borders, and stats text"
)]
pub fn update_surface_painter_panel_ui(
    panel: Res<SurfacePainterPanelState>,
    brush_state: Res<SurfaceBrushState>,
    player_state: Res<PlayerInteractionState>,
    mut root_q: Query<&mut Node, With<SurfacePainterPanelRoot>>,
    mut hdr_q: Query<
        &mut Text,
        (
            With<SurfacePainterHeaderText>,
            Without<SurfacePainterStatsText>,
        ),
    >,
    mut stats_q: Query<
        &mut Text,
        (
            With<SurfacePainterStatsText>,
            Without<SurfacePainterHeaderText>,
        ),
    >,
    mut cell_q: Query<
        (&SurfacePainterMapCell, &mut BackgroundColor),
        (
            Without<SurfaceBrushModeButton>,
            Without<SurfaceBrushSizeButton>,
            Without<SurfaceGlobePaintToggleButton>,
        ),
    >,
    mut mode_btn_q: PainterModeBtnQuery<'_, '_>,
    mut size_btn_q: PainterSizeBtnQuery<'_, '_>,
    mut globe_btn_q: PainterGlobeBtnQuery<'_, '_>,
    worlds: Query<(
        &CelestialBody,
        Option<&PlanetarySurfaceGrid>,
        Option<&VolatileInventory>,
    )>,
) {
    let target_disp = if panel.is_open {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut root_q {
        if node.display != target_disp {
            node.display = target_disp;
        }
    }
    if !panel.is_open {
        return;
    }

    for (btn, mut bg, mut border) in &mut mode_btn_q {
        style_toggle_button(
            &mut bg,
            &mut border,
            btn.0 == brush_state.active_brush,
            Color::srgba(0.14, 0.30, 0.46, 0.98),
            Color::srgba(0.05, 0.10, 0.18, 0.92),
            Color::srgb(1.0, 0.85, 0.35),
            Color::srgba(0.35, 0.72, 0.92, 0.50),
        );
    }
    for (btn, mut bg, mut border) in &mut size_btn_q {
        style_toggle_button(
            &mut bg,
            &mut border,
            btn.0 == brush_state.brush_radius_cells,
            Color::srgba(0.14, 0.28, 0.44, 0.98),
            Color::srgba(0.06, 0.10, 0.18, 0.90),
            Color::srgb(1.0, 0.85, 0.35),
            Color::srgba(0.42, 0.72, 0.95, 0.45),
        );
    }
    for (mut bg, mut border) in &mut globe_btn_q {
        style_toggle_button(
            &mut bg,
            &mut border,
            panel.globe_paint_mode,
            Color::srgba(0.10, 0.34, 0.24, 0.98),
            Color::srgba(0.06, 0.12, 0.18, 0.90),
            Color::srgb(0.45, 1.0, 0.72),
            Color::srgba(0.35, 0.78, 0.70, 0.50),
        );
    }

    let selected_full = player_state
        .selected_entity
        .and_then(|e| worlds.get(e).ok());
    let has_atmo_or_ocean = selected_full.is_some_and(|(_, opt_g, opt_v)| {
        opt_v.is_some_and(|v| v.atmospheric_pressure_bar >= 0.05 || v.ocean_coverage_frac >= 0.01)
            || opt_g.is_some_and(|g| g.ocean_coverage_frac() >= 0.01)
    });
    let selected = selected_full.map(|(b, g, _)| (b, g));
    let (title, stats, opt_grid) =
        format_painter_header_and_stats(selected, brush_state.active_brush);

    for mut t in &mut hdr_q {
        if t.0 != title {
            t.0.clone_from(&title);
        }
    }
    for mut t in &mut stats_q {
        if t.0 != stats {
            t.0.clone_from(&stats);
        }
    }
    if let Some(grid) = opt_grid {
        for (cell_idx, mut bg) in &mut cell_q {
            if let Some(cell) = grid.cells.get(cell_idx.0) {
                bg.0 = surface_cell_biome_color_for_world(cell, has_atmo_or_ocean);
            }
        }
    } else {
        for (_, mut bg) in &mut cell_q {
            bg.0 = Color::srgb(0.05, 0.08, 0.14);
        }
    }
}
