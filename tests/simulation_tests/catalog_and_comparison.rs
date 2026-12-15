//! Integration tests for Phase 4: Real-World Object Catalog & 1:1 Size Comparison View.

use bevy::prelude::*;
use protostellar::game::ui::catalog_panel::CatalogPanelState;
use protostellar::simulation::components::{
    BodyType, CelestialBody, CentralStar, Mass, Radius, SatelliteOf, SimAcceleration, SimPosition,
    SimVelocity,
};
use protostellar::simulation::resources::PlayerInteractionState;
use protostellar::simulation::scenarios::{
    CatalogSpawnMode, REAL_WORLD_CATALOG, SpawnCatalogObjectEvent, compute_scale_comparison,
    find_catalog_object, handle_spawn_catalog_object_events_system,
};

#[test]
fn real_world_catalog_physical_constants_and_scale_ratios_are_accurate() {
    assert!(REAL_WORLD_CATALOG.len() >= 25);
    for spec in REAL_WORLD_CATALOG {
        assert!(spec.mass_earth > 0.0 && spec.mass_earth.is_finite());
        assert!(spec.radius_km > 0.0 && spec.radius_km.is_finite());
        let comp_sum = spec.metal_frac + spec.silicate_frac + spec.ice_frac + spec.gas_frac;
        assert!(
            (comp_sum - 1.0).abs() < 0.02,
            "{} composition sum must be ~1.0 (got {comp_sum})",
            spec.name
        );
    }

    let earth = find_catalog_object("earth").expect("earth");
    assert!((earth.surface_gravity_g() - 1.0).abs() < 0.03);
    assert!((earth.escape_velocity_km_s() - 11.186).abs() < 0.15);

    let rows = compute_scale_comparison(&["earth", "jupiter", "sun"]);
    assert_eq!(rows.len(), 3);
    assert!((rows[0].radius_earth - 1.0).abs() < 1e-4);
    assert!((rows[1].radius_earth - 10.97).abs() < 0.15);
    assert!((rows[2].radius_earth - 109.3).abs() < 0.5);
    assert!((rows[2].radius_ratio_to_max - 1.0).abs() < 1e-6);

    let panel = CatalogPanelState::default();
    let txt = panel.format_panel_text();
    assert!(txt.contains("1:1 SCALE COMPARISON CHART"));
    assert!(txt.contains("Jupiter"));
}

#[test]
fn spawn_catalog_object_creates_physics_active_body_in_circular_orbit() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_message::<SpawnCatalogObjectEvent>()
        .add_systems(Update, handle_spawn_catalog_object_events_system);

    app.world_mut().spawn((
        CentralStar,
        SimPosition(bevy::math::DVec3::ZERO),
        SimVelocity(bevy::math::DVec3::ZERO),
        Mass(1.0),
    ));

    app.world_mut().write_message(SpawnCatalogObjectEvent {
        object_id: "kepler_186f".to_string(),
        orbit_au: Some(1.25),
        spawn_mode: CatalogSpawnMode::OrbitStar,
    });
    app.world_mut().write_message(SpawnCatalogObjectEvent {
        object_id: "kepler_186f".to_string(),
        orbit_au: Some(1.25),
        spawn_mode: CatalogSpawnMode::OrbitStar,
    });
    app.update();

    let mut q = app
        .world_mut()
        .query::<(&CelestialBody, &SimPosition, &SimVelocity, &SimAcceleration)>();
    let spawned: Vec<_> = q
        .iter(app.world())
        .filter(|(b, ..)| b.name == "Kepler-186f")
        .collect();
    assert_eq!(spawned.len(), 2, "Both Kepler-186f spawns must exist");
    assert!((spawned[0].1.0.length() - 1.25).abs() < 1e-6);
    assert!(spawned[0].2.0.length() > 1.0);
    assert!(
        (spawned[0].1.0 - spawned[1].1.0).length() > 0.5,
        "Repeated spawns of the same catalog world must not overlap"
    );

    // Moon placement mode attaches SatelliteOf around the selected planet
    let host_earth = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Host Earth".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            SimPosition(bevy::math::DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(bevy::math::DVec3::new(0.0, 0.0, std::f64::consts::TAU)),
            Mass(3.0e-6),
            Radius(4.26e-5),
        ))
        .id();
    app.insert_resource(PlayerInteractionState {
        selected_entity: Some(host_earth),
        ..Default::default()
    });
    app.world_mut().write_message(SpawnCatalogObjectEvent {
        object_id: "europa".to_string(),
        orbit_au: None,
        spawn_mode: CatalogSpawnMode::OrbitSelectedAsMoon,
    });
    app.world_mut().write_message(SpawnCatalogObjectEvent {
        object_id: "ceres".to_string(),
        orbit_au: None,
        spawn_mode: CatalogSpawnMode::CollideWithSelected,
    });
    app.update();

    let mut sat_q = app.world_mut().query::<(&CelestialBody, &SatelliteOf)>();
    let europa_sat = sat_q
        .iter(app.world())
        .find(|(b, _)| b.name == "Europa")
        .expect("Europa spawned in Moon mode must have SatelliteOf");
    assert_eq!(europa_sat.1.parent, host_earth);

    let mut imp_q = app
        .world_mut()
        .query::<(&CelestialBody, &SimPosition, &SimVelocity)>();
    let ceres = imp_q
        .iter(app.world())
        .find(|(b, ..)| b.name == "Ceres")
        .expect("Ceres spawned in Collide mode must exist");
    let to_earth = bevy::math::DVec3::new(1.0, 0.0, 0.0) - ceres.1.0;
    let rel_v = ceres.2.0 - bevy::math::DVec3::new(0.0, 0.0, std::f64::consts::TAU);
    assert!(
        rel_v.dot(to_earth) > 0.0,
        "Collide mode must launch impactor directly toward the selected target"
    );
}

#[test]
fn live_property_sliders_map_log_linear_and_sync_stellar_physics() {
    use protostellar::game::ui::sliders::{
        EditableBodyProperty, slider_norm_to_value, sync_star_properties_from_mass,
        value_to_slider_norm,
    };
    use protostellar::simulation::components::{Luminosity, Radius, Temperature};

    // 1. Logarithmic round-trip accuracy
    let (min_m, max_m, is_log) = EditableBodyProperty::MassEarthLog.range_and_log(false);
    assert!(is_log);
    for &t in &[0.0_f32, 0.25, 0.5, 0.75, 1.0] {
        let v = slider_norm_to_value(t, min_m, max_m, true);
        let t_back = value_to_slider_norm(v, min_m, max_m, true);
        assert!(
            (t - t_back).abs() < 1e-4,
            "Log slider round-trip failed for t={t}"
        );
    }

    // 2. Linear round-trip accuracy
    let v_lin = slider_norm_to_value(0.5, 0.0, 180.0, false);
    assert!((v_lin - 90.0).abs() < 1e-6);
    assert!((value_to_slider_norm(90.0, 0.0, 180.0, false) - 0.5).abs() < 1e-6);

    // 3. Dragging star mass updates luminosity, effective temp, and radius
    let mut rad = Radius(0.00465);
    let mut temp = Temperature(5778.0);
    let mut lum = Luminosity(1.0);
    sync_star_properties_from_mass(2.0, &mut rad, &mut temp, Some(&mut lum));
    assert!(
        lum.0 > 10.0,
        "2 M_sun star must brighten to ~11.3 L_sun (got {})",
        lum.0
    );
    assert!(
        temp.0 > 8000.0,
        "2 M_sun star must heat into A-type (got {})",
        temp.0
    );
    assert!(rad.0 > 0.006);
}

#[test]
fn live_sliders_and_catalog_ui_systems_have_no_query_conflicts() {
    use protostellar::game::ui::catalog_panel::{CatalogPanelState, update_catalog_panel_ui};
    use protostellar::game::ui::sliders::{
        LiveSlidersPanelState, compute_slider_track_t, handle_live_slider_drag_system,
        update_live_sliders_panel_ui,
    };
    use protostellar::game::ui::window_frame::{
        WindowDragState, clamp_window_drag_position, handle_draggable_windows_system,
    };
    use protostellar::simulation::resources::PlayerInteractionState;

    // Verify draggable window viewport clamping and z-index front promotion
    let clamped = clamp_window_drag_position(
        Vec2::new(50.0, 10.0),
        Vec2::new(100.0, 20.0),
        Vec2::new(420.0, 300.0),
        Vec2::new(1440.0, 900.0),
    );
    assert!(clamped.x >= 8.0 && clamped.y >= 40.0);
    let clamped_far = clamp_window_drag_position(
        Vec2::new(2000.0, 1500.0),
        Vec2::new(20.0, 10.0),
        Vec2::new(420.0, 300.0),
        Vec2::new(1440.0, 900.0),
    );
    assert!(clamped_far.x <= 1440.0 - 420.0);
    assert!(clamped_far.y <= 900.0 - 44.0);
    let mut z_state = WindowDragState::default();
    assert!(z_state.next_front_z().0 < z_state.next_front_z().0);

    // Verify HiDPI Retina (scale_factor = 2.0 => inverse_scale_factor = 0.5) mapping:
    // Logical track at x in [300, 700] (center 500, width 400) has physical center 1000, width 800.
    let t_left =
        compute_slider_track_t(300.0, Vec2::new(1000.0, 200.0), Vec2::new(800.0, 28.0), 0.5);
    let t_mid =
        compute_slider_track_t(500.0, Vec2::new(1000.0, 200.0), Vec2::new(800.0, 28.0), 0.5);
    let t_right =
        compute_slider_track_t(700.0, Vec2::new(1000.0, 200.0), Vec2::new(800.0, 28.0), 0.5);
    assert!((t_left.unwrap() - 0.0).abs() < 1e-5);
    assert!((t_mid.unwrap() - 0.5).abs() < 1e-5);
    assert!((t_right.unwrap() - 1.0).abs() < 1e-5);

    let mut app = App::new();
    app.init_resource::<LiveSlidersPanelState>()
        .init_resource::<CatalogPanelState>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<WindowDragState>()
        .init_resource::<ButtonInput<MouseButton>>()
        .add_systems(
            Update,
            (
                update_catalog_panel_ui,
                handle_live_slider_drag_system,
                update_live_sliders_panel_ui,
                handle_draggable_windows_system,
            ),
        );
    app.update();
}
