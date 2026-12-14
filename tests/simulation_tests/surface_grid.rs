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
