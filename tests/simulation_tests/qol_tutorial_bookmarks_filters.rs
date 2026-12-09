//! Integration tests for Milestone 26: Guided Science Missions, Body Search/Filters & Camera Bookmarks.

use bevy::math::DVec3;
use bevy::prelude::*;

use protostellar::game::ui::{
    BodyFilterAndOrbitGroupState, BodyFilterGroup, GuidedScienceMission, GuidedTutorialState,
    HudVisibilityState, is_orbit_visible_for_group, matches_body_filter_and_search,
    update_guided_tutorial_system,
};
use protostellar::rendering::camera_bookmarks::{
    CameraBookmark, CameraBookmarksState, KeymapProfile,
};
use protostellar::simulation::components::BodyType;
use protostellar::simulation::observatory::{
    ObservatoryState, ObservatoryViewMode, ObserverPlatform,
};

#[test]
fn camera_bookmarks_focus_history_and_keymap_profiles_work() {
    let mut state = CameraBookmarksState::default();
    assert_eq!(state.keymap_profile, KeymapProfile::Default);
    state.keymap_profile = state.keymap_profile.cycle();
    assert_eq!(state.keymap_profile, KeymapProfile::KerbalOrbit);
    state.keymap_profile = state.keymap_profile.cycle();
    assert_eq!(state.keymap_profile, KeymapProfile::Minimal);

    let mut world = World::new();
    let e1 = world.spawn_empty().id();
    let e2 = world.spawn_empty().id();
    let e3 = world.spawn_empty().id();

    let bm = CameraBookmark {
        label: "Earth Close-Up".into(),
        focus_au: DVec3::new(1.0, 0.0, 0.0),
        radius: 0.02,
        yaw: 0.75,
        pitch: 0.35,
        target_entity: Some(e2),
    };
    assert!(state.save_slot(3, bm.clone()));
    assert!(!state.save_slot(0, bm.clone()));
    assert!(!state.save_slot(10, bm.clone()));
    assert_eq!(state.get_slot(3), Some(&bm));

    // Focus history navigation back & forward
    state.record_focus(e1);
    state.record_focus(e2);
    state.record_focus(e3);
    assert_eq!(state.navigate_back(), Some(e2));
    assert_eq!(state.navigate_back(), Some(e1));
    assert_eq!(state.navigate_back(), None);
    assert_eq!(state.navigate_forward(), Some(e2));
    assert_eq!(state.navigate_forward(), Some(e3));
    assert_eq!(state.navigate_forward(), None);
}

#[test]
fn body_search_filters_and_orbit_group_visibility_work() {
    assert!(matches_body_filter_and_search(
        "TRAPPIST-1e",
        BodyType::TerrestrialPlanet,
        true,
        false,
        BodyFilterGroup::Habitable,
        "trappist"
    ));
    assert!(!matches_body_filter_and_search(
        "TRAPPIST-1e",
        BodyType::TerrestrialPlanet,
        true,
        false,
        BodyFilterGroup::Moons,
        ""
    ));
    assert!(matches_body_filter_and_search(
        "Europa",
        BodyType::Moon,
        false,
        false,
        BodyFilterGroup::Moons,
        "eur"
    ));
    assert!(matches_body_filter_and_search(
        "Voyager-1",
        BodyType::Asteroid,
        false,
        true,
        BodyFilterGroup::Probes,
        "voy"
    ));

    let vis = BodyFilterAndOrbitGroupState {
        show_planet_orbits: true,
        show_moon_orbits: false,
        show_belt_orbits: false,
        show_probe_orbits: true,
        ..Default::default()
    };
    assert!(is_orbit_visible_for_group(
        BodyType::TerrestrialPlanet,
        false,
        &vis
    ));
    assert!(!is_orbit_visible_for_group(BodyType::Moon, false, &vis));
    assert!(!is_orbit_visible_for_group(BodyType::Comet, false, &vis));
    assert!(is_orbit_visible_for_group(BodyType::Asteroid, true, &vis));
}

#[test]
fn guided_science_mission_auto_advances_and_completes() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<HudVisibilityState>()
        .insert_resource(GuidedTutorialState {
            is_open: true,
            dismissed: false,
            active_mission: GuidedScienceMission::DetectExoplanetRv,
            step_index: 0,
            completed_mask: 0,
        })
        .insert_resource(ObservatoryState {
            is_open: true,
            view_mode: ObservatoryViewMode::RadialVelocity,
            platform: ObserverPlatform::SpaceTelescope,
            ..Default::default()
        })
        .add_systems(Update, update_guided_tutorial_system);

    // 3 ticks satisfy steps 0, 1, and 2 automatically
    for _ in 0..3 {
        app.update();
    }

    let tut = app.world().resource::<GuidedTutorialState>();
    assert!(tut.is_completed(GuidedScienceMission::DetectExoplanetRv));
    assert!(tut.format_banner_text().contains("COMPLETED!"));
}
