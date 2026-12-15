//! Integration tests for Phase 3: 2D Planetary Surface Grid (Local Heat, Scars & Surface Painting).

use protostellar::simulation::geology::{
    PlanetarySurfaceGrid, SURFACE_GRID_CELLS, SURFACE_GRID_LAT, SURFACE_GRID_LON, SurfacePaintBrush,
};

#[test]
fn surface_grid_impact_scar_diffuses_heat_and_cools_over_time() {
    let mut grid = PlanetarySurfaceGrid::seed_from_world(42, 288.0, 0.55);
    assert_eq!(grid.cells.len(), SURFACE_GRID_CELLS);

    let center_lat = SURFACE_GRID_LAT / 2;
    let center_lon = SURFACE_GRID_LON / 2;
    let idx = center_lat * SURFACE_GRID_LON + center_lon;
    let nbr_idx = center_lat * SURFACE_GRID_LON + (center_lon + 2);

    let pre_center_t = grid.cells[idx].temperature_k;
    let pre_nbr_t = grid.cells[nbr_idx].temperature_k;

    grid.apply_impact_scar(center_lat, center_lon, 1.2);
    let peak_t = grid.cells[idx].temperature_k;
    assert!(
        peak_t > pre_center_t + 800.0,
        "Impact must spike local temperature"
    );
    assert!(
        grid.max_magma_heat() > 0.80,
        "Impact must create glowing magma scar"
    );

    // Step diffusion + cooling: heat spreads into neighbors while peak magma cools.
    for _ in 0..8 {
        grid.step_surface_grid(1.0, 30.0, 23.4, 0.4);
    }
    assert!(
        grid.cells[idx].temperature_k < peak_t,
        "Impact scar must cool over time"
    );
    assert!(
        grid.cells[nbr_idx].temperature_k > pre_nbr_t,
        "Thermal diffusion must warm neighboring cells"
    );
    assert!(grid.format_telemetry().contains("2D SURFACE GRID"));
}

#[test]
fn surface_grid_brush_painting_and_latitudinal_freezing_work() {
    let mut dry = PlanetarySurfaceGrid::seed_from_world(99, 288.0, 0.0);
    assert_eq!(dry.ocean_coverage_frac(), 0.0);

    dry.paint_brush(8, 12, SurfacePaintBrush::AddWater, 3);
    assert!(
        dry.ocean_coverage_frac() > 0.03,
        "Painting AddWater must raise liquid ocean coverage"
    );

    // Cold insolation freezes poles faster than equator
    let mut cold = PlanetarySurfaceGrid::seed_from_world(7, 275.0, 0.70);
    for _ in 0..10 {
        cold.step_surface_grid(0.55, 10.0, 15.0, 0.5);
    }
    let pole_t = cold.cells[0].temperature_k;
    let eq_t = cold.cells[(SURFACE_GRID_LAT / 2) * SURFACE_GRID_LON].temperature_k;
    assert!(
        pole_t < eq_t - 10.0,
        "Poles ({pole_t:.1} K) must be colder than equator ({eq_t:.1} K)"
    );
    assert!(cold.ice_coverage_frac() > 0.10);
}

#[test]
fn simulation_plugin_registers_surface_brush_and_lazy_paints_solid_world() {
    use bevy::prelude::*;
    use protostellar::simulation::SimulationPlugin;
    use protostellar::simulation::components::{
        BodyType, CelestialBody, PlanetaryClimate, Temperature, VolatileInventory,
    };
    use protostellar::simulation::geology::{
        ApplySurfaceBrushEvent, PlanetarySurfaceGrid, SurfaceBrushState,
        handle_surface_brush_events_system,
    };

    let mut sim_app = App::new();
    sim_app.add_plugins((MinimalPlugins, SimulationPlugin));
    assert!(
        sim_app.world().contains_resource::<SurfaceBrushState>(),
        "SimulationPlugin must register SurfaceBrushState"
    );

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_message::<ApplySurfaceBrushEvent>()
        .add_systems(Update, handle_surface_brush_events_system);

    let mars = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Mars".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            PlanetaryClimate {
                surface_temperature_k: 215.0,
                ..default()
            },
            VolatileInventory {
                ocean_coverage_frac: 0.0,
                delivered_water_m_earth: 0.0,
                ..default()
            },
            Temperature(215.0),
        ))
        .id();

    app.world_mut().write_message(ApplySurfaceBrushEvent {
        target: mars,
        lat_idx: 8,
        lon_idx: 12,
        brush: SurfacePaintBrush::AddWater,
        radius_cells: 2,
    });
    app.update();

    assert!(
        app.world().get::<PlanetarySurfaceGrid>(mars).is_some(),
        "Painting a solid planet must lazily attach PlanetarySurfaceGrid"
    );
    let vol = app.world().get::<VolatileInventory>(mars).unwrap();
    assert!(
        vol.ocean_coverage_frac > 0.0 && vol.delivered_water_m_earth > 0.0,
        "AddWater brush must update VolatileInventory immediately"
    );
}

#[test]
fn surface_painter_studio_hidpi_mapping_presets_and_systems_work_cleanly() {
    use bevy::prelude::*;
    use protostellar::game::ui::surface_painter_panel::{
        SurfacePainterPanelState, SurfaceSculptPreset, apply_surface_sculpt_preset,
        cursor_to_surface_grid_cell, handle_surface_painter_interaction_system,
        update_surface_painter_panel_ui,
    };
    use protostellar::game::ui::window_frame::{WindowDragState, handle_draggable_windows_system};
    use protostellar::simulation::geology::{ApplySurfaceBrushEvent, SurfaceBrushState};
    use protostellar::simulation::resources::PlayerInteractionState;

    // 1. HiDPI 2.0x Retina map cell mapping:
    // Logical canvas [100..556] x [100..328] => center (328, 214), size (456, 228)
    // Physical at 2x => center (656, 428), size (912, 456), inv = 0.5
    let top_left = cursor_to_surface_grid_cell(
        Vec2::new(101.0, 101.0),
        Vec2::new(656.0, 428.0),
        Vec2::new(912.0, 456.0),
        0.5,
    );
    assert_eq!(top_left, Some((0, 0)));
    let center = cursor_to_surface_grid_cell(
        Vec2::new(328.0, 214.0),
        Vec2::new(656.0, 428.0),
        Vec2::new(912.0, 456.0),
        0.5,
    );
    assert_eq!(center, Some((8, 16)));
    let outside = cursor_to_surface_grid_cell(
        Vec2::new(50.0, 50.0),
        Vec2::new(656.0, 428.0),
        Vec2::new(912.0, 456.0),
        0.5,
    );
    assert_eq!(outside, None);

    // 2. Whole-planet sculpt presets & GPU RGBA8 texture packing
    let mut grid = PlanetarySurfaceGrid::seed_from_world(77, 288.0, 0.3);
    let untouched_rgba = protostellar::rendering::planet_paint_sync::pack_surface_grid_rgba8(&grid);
    assert_eq!(untouched_rgba.len(), 32 * 16 * 4);
    assert_eq!(untouched_rgba[3], 0, "Untouched cells must have alpha=0");

    grid.paint_brush(8, 16, SurfacePaintBrush::AddWater, 0);
    assert!(grid.paint_revision > 0);
    let painted_rgba = protostellar::rendering::planet_paint_sync::pack_surface_grid_rgba8(&grid);
    let center_px = (8 * 32 + 16) * 4;
    assert_eq!(
        painted_rgba[center_px + 3],
        255,
        "Painted cell must have full alpha=255"
    );
    assert!(
        painted_rgba[center_px + 2] > painted_rgba[center_px],
        "Painted water cell must be blue-dominant"
    );

    // Eraser brush restores paint_mask to 0.0
    grid.paint_brush(8, 16, SurfacePaintBrush::Erase, 0);
    assert_eq!(grid.cells[8 * 32 + 16].paint_mask, 0.0);

    // 3D ray-sphere hit normal & crust-space cell projection
    let hit = protostellar::game::ui::surface_painter_panel::ray_sphere_hit_normal(
        Vec3::new(0.0, 0.0, 5.0),
        Vec3::NEG_Z,
        Vec3::ZERO,
        1.0,
    );
    assert_eq!(hit, Some(Vec3::Z));
    let (north_lat, _) =
        protostellar::game::ui::surface_painter_panel::world_normal_to_surface_grid_cell(
            Vec3::Y,
            Vec3::Y,
            0.0,
        );
    assert_eq!(north_lat, 0);

    // Airless regolith coloring must not turn barren moons green
    let barren_cell = protostellar::simulation::geology::SurfaceCell {
        elevation_km: 1.0,
        temperature_k: 290.0,
        water_depth_km: 0.0,
        ice_thickness_km: 0.0,
        magma_heat: 0.0,
        paint_mask: 0.0,
    };
    let barren_srgb =
        protostellar::game::ui::surface_painter_panel::surface_cell_biome_color_for_world(
            &barren_cell,
            false,
        )
        .to_srgba();
    assert!(
        (barren_srgb.red - barren_srgb.green).abs() < 0.05,
        "Airless world must render neutral grey regolith, not green"
    );

    // Save/load JSON round-trip preserves painted PlanetarySurfaceGrid
    let save = protostellar::simulation::serialization::CelestialBodySave {
        surface_grid: Some(grid.clone()),
        ..Default::default()
    };
    let json = serde_json::to_string(&save).expect("serialize CelestialBodySave with surface_grid");
    let loaded: protostellar::simulation::serialization::CelestialBodySave =
        serde_json::from_str(&json).expect("deserialize CelestialBodySave with surface_grid");
    assert_eq!(
        loaded.surface_grid.as_ref().map(|g| g.paint_revision),
        Some(grid.paint_revision)
    );

    apply_surface_sculpt_preset(&mut grid, 77, SurfaceSculptPreset::OceanWorld);
    assert!(grid.ocean_coverage_frac() > 0.95);
    apply_surface_sculpt_preset(&mut grid, 77, SurfaceSculptPreset::Snowball);
    assert!(grid.ice_coverage_frac() > 0.95);
    apply_surface_sculpt_preset(&mut grid, 77, SurfaceSculptPreset::MagmaWorld);
    assert!(grid.mean_temperature_k() > 1400.0);

    // 3. Zero B0001 query conflicts across painter + draggable window systems
    let mut app = App::new();
    app.init_resource::<SurfacePainterPanelState>()
        .init_resource::<SurfaceBrushState>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<WindowDragState>()
        .init_resource::<ButtonInput<MouseButton>>()
        .add_message::<ApplySurfaceBrushEvent>()
        .add_systems(
            Update,
            (
                handle_surface_painter_interaction_system,
                update_surface_painter_panel_ui,
                handle_draggable_windows_system,
            ),
        );
    app.update();
}
