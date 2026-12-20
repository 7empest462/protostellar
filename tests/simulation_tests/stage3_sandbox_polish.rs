//! Stage 3 (Road to 1.0) tests: Sandbox Undo/Redo Stack, Cinema / Photo Mode Bar,
//! and 5-Step Action-Driven First-Launch Onboarding.

use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use protostellar::game::ui::campaign_panel::CampaignPanelState;
use protostellar::game::ui::onboarding::{
    FirstLaunchOnboardingState, OnboardingCardRoot, OnboardingCardText,
    handle_onboarding_button_action, spawn_onboarding_card, update_first_launch_onboarding_system,
};
use protostellar::game::ui::photo_mode::{
    DEFAULT_CAMERA_FOV_DEG, MAX_PHOTO_FOV_DEG, MIN_PHOTO_FOV_DEG, PhotoBloomPreset,
    PhotoModeBarRoot, PhotoModeState, handle_photo_mode_button_action, spawn_photo_mode_bar,
    sync_photo_mode_camera_and_bar_system,
};
use protostellar::game::ui::settings_panel::UserDisplaySettings;
use protostellar::game::ui::sliders::LiveSlidersPanelState;
use protostellar::game::ui::surface_painter_panel::SurfacePainterPanelState;
use protostellar::game::ui::title_screen::TitleScreenState;
use protostellar::game::ui::{HudVisibilityState, NotificationToast, UiButtonAction};
use protostellar::rendering::camera::PanOrbitCamera;
use protostellar::simulation::components::{BodyType, CelestialBody};
use protostellar::simulation::geology::{PlanetarySurfaceGrid, SurfacePaintBrush};
use protostellar::simulation::physics::OrbitShaperState;
use protostellar::simulation::resources::{
    DiskParameters, PlayerInteractionState, SimTime, SimulationConfig, TimeWarp,
};
use protostellar::simulation::serialization::ImportSystemSeedJsonEvent;
use protostellar::simulation::terraforming::SurfaceLaserState;
use protostellar::simulation::undo_history::{
    MAX_UNDO_ENTRIES, SandboxRedoEvent, SandboxUndoEvent, SandboxUndoHistory, SandboxUndoPayload,
    SandboxUndoPlugin,
};

#[test]
fn test_stage3_sandbox_undo_redo_ring_buffer_and_surface_paint_restore() {
    // 1. Ring buffer caps cleanly at MAX_UNDO_ENTRIES (25) and clears redo on new push.
    let mut ring = SandboxUndoHistory::default();
    for i in 0..(MAX_UNDO_ENTRIES + 5) {
        ring.push_entry(
            format!("Edit #{i}"),
            SandboxUndoPayload::SystemSnapshot {
                before_json: format!("{{\"edit\":{i}}}"),
                after_json: None,
            },
        );
    }
    assert_eq!(ring.undo_count(), MAX_UNDO_ENTRIES);
    assert_eq!(ring.peek_undo_label(), Some("Edit #29"));

    // 2. Live Bevy ECS test: Surface Painter stroke -> Undo -> Redo restores cells in-place.
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, SandboxUndoPlugin))
        .init_resource::<SimTime>()
        .init_resource::<TimeWarp>()
        .init_resource::<DiskParameters>()
        .init_resource::<SimulationConfig>()
        .init_resource::<NotificationToast>()
        .add_message::<ImportSystemSeedJsonEvent>();

    let before_grid = PlanetarySurfaceGrid::seed_from_world(42, 288.0, 0.45);
    let mut after_grid = before_grid.clone();
    after_grid.paint_brush(8, 16, SurfacePaintBrush::AddWater, 2);
    assert_ne!(before_grid.cells, after_grid.cells);

    let earth = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Earth".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            after_grid.clone(),
        ))
        .id();

    {
        let mut hist = app.world_mut().resource_mut::<SandboxUndoHistory>();
        hist.begin_paint_stroke("Earth", "Paint Scorch Magma on Earth", &before_grid);
        hist.commit_paint_stroke(&after_grid);
        assert_eq!(hist.undo_count(), 1);
        assert_eq!(hist.redo_count(), 0);
    }

    // Trigger Undo
    app.world_mut().write_message(SandboxUndoEvent);
    app.update();

    let restored_after_undo = app.world().get::<PlanetarySurfaceGrid>(earth).unwrap();
    assert_eq!(restored_after_undo.cells, before_grid.cells);
    assert!(restored_after_undo.paint_revision > after_grid.paint_revision);
    assert_eq!(app.world().resource::<SandboxUndoHistory>().undo_count(), 0);
    assert_eq!(app.world().resource::<SandboxUndoHistory>().redo_count(), 1);
    assert!(
        app.world()
            .resource::<NotificationToast>()
            .message
            .contains("Undone: Paint Scorch Magma on Earth")
    );

    // Trigger Redo
    app.world_mut().write_message(SandboxRedoEvent);
    app.update();

    let restored_after_redo = app.world().get::<PlanetarySurfaceGrid>(earth).unwrap();
    assert_eq!(restored_after_redo.cells, after_grid.cells);
    assert_eq!(app.world().resource::<SandboxUndoHistory>().undo_count(), 1);
    assert_eq!(app.world().resource::<SandboxUndoHistory>().redo_count(), 0);
}

#[test]
fn test_stage3_photo_mode_fov_bloom_and_clean_capture_hiding() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<PhotoModeState>()
        .init_resource::<HudVisibilityState>()
        .init_resource::<TimeWarp>()
        .init_resource::<TitleScreenState>()
        .init_resource::<NotificationToast>()
        .add_systems(Startup, |mut commands: Commands| {
            spawn_photo_mode_bar(&mut commands);
        })
        .add_systems(Update, sync_photo_mode_camera_and_bar_system);

    app.world_mut().resource_mut::<TitleScreenState>().visible = false;
    let cam = app
        .world_mut()
        .spawn((
            PanOrbitCamera::default(),
            Projection::Perspective(PerspectiveProjection {
                fov: DEFAULT_CAMERA_FOV_DEG.to_radians(),
                ..default()
            }),
            Bloom::default(),
        ))
        .id();

    app.update();

    // Outside Cinema Mode: Photo Bar is hidden
    let bar_display = app
        .world_mut()
        .query_filtered::<&Node, With<PhotoModeBarRoot>>()
        .single(app.world())
        .unwrap()
        .display;
    assert_eq!(bar_display, Display::None);

    // Enter Cinema Mode and adjust FOV + Bloom
    app.world_mut()
        .resource_mut::<HudVisibilityState>()
        .is_full_screen_clean = true;
    {
        let mut toast = NotificationToast::default();
        let mut photo = app.world_mut().resource_mut::<PhotoModeState>();
        assert!(handle_photo_mode_button_action(
            UiButtonAction::PhotoModeFovDown,
            Some(&mut photo),
            &mut toast,
        ));
        assert!((photo.fov_deg - 40.0).abs() < 1e-4);

        // Clamp checks
        photo.step_fov(-200.0);
        assert!((photo.fov_deg - MIN_PHOTO_FOV_DEG).abs() < 1e-4);
        photo.step_fov(200.0);
        assert!((photo.fov_deg - MAX_PHOTO_FOV_DEG).abs() < 1e-4);

        // Bloom cycling: Auto -> Off -> Subtle -> Cinematic
        photo.bloom_preset = PhotoBloomPreset::Auto.cycle().cycle().cycle();
        assert_eq!(photo.bloom_preset, PhotoBloomPreset::Cinematic);
    }

    app.update();

    // Bar visible and camera FOV + Bloom synced
    let bar_display = app
        .world_mut()
        .query_filtered::<&Node, With<PhotoModeBarRoot>>()
        .single(app.world())
        .unwrap()
        .display;
    assert_eq!(bar_display, Display::Flex);

    let proj = app.world().get::<Projection>(cam).unwrap();
    let Projection::Perspective(p) = proj else {
        panic!("expected perspective projection");
    };
    assert!((p.fov.to_degrees() - MAX_PHOTO_FOV_DEG).abs() < 1e-3);
    assert!((app.world().get::<Bloom>(cam).unwrap().intensity - 0.24).abs() < 1e-4);

    // Exit Cinema Mode: FOV resets to 45° and Photo Bar hides
    app.world_mut()
        .resource_mut::<HudVisibilityState>()
        .is_full_screen_clean = false;
    app.update();

    let Projection::Perspective(p_after) = app.world().get::<Projection>(cam).unwrap() else {
        panic!("expected perspective projection");
    };
    assert!((p_after.fov.to_degrees() - DEFAULT_CAMERA_FOV_DEG).abs() < 1e-3);
}

#[test]
fn test_stage3_first_launch_onboarding_reactive_steps_and_replay() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<FirstLaunchOnboardingState>()
        .init_resource::<UserDisplaySettings>()
        .init_resource::<HudVisibilityState>()
        .init_resource::<TitleScreenState>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<TimeWarp>()
        .init_resource::<SurfacePainterPanelState>()
        .init_resource::<LiveSlidersPanelState>()
        .init_resource::<SurfaceLaserState>()
        .init_resource::<OrbitShaperState>()
        .init_resource::<CampaignPanelState>()
        .init_resource::<NotificationToast>()
        .add_systems(Startup, |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(spawn_onboarding_card);
        })
        .add_systems(Update, update_first_launch_onboarding_system);

    app.world_mut().resource_mut::<TitleScreenState>().visible = false;
    let cam = app.world_mut().spawn(PanOrbitCamera::default()).id();
    let planet = app.world_mut().spawn_empty().id();

    // Tick 1: captures baseline camera & time warp, shows card at 0/5
    app.update();
    assert_eq!(
        app.world()
            .resource::<FirstLaunchOnboardingState>()
            .completed_count(),
        0
    );
    let card_display = app
        .world_mut()
        .query_filtered::<&Node, With<OnboardingCardRoot>>()
        .single(app.world())
        .unwrap()
        .display;
    assert_eq!(card_display, Display::Flex);

    // Perform all 5 actions
    app.world_mut().get_mut::<PanOrbitCamera>(cam).unwrap().yaw += 0.5;
    app.world_mut()
        .resource_mut::<PlayerInteractionState>()
        .selected_entity = Some(planet);
    app.world_mut().resource_mut::<TimeWarp>().multiplier = 100.0;
    app.world_mut()
        .resource_mut::<SurfacePainterPanelState>()
        .is_open = true;
    app.world_mut()
        .resource_mut::<HudVisibilityState>()
        .scenarios_minimized = false;

    app.update();

    assert!(
        app.world()
            .resource::<FirstLaunchOnboardingState>()
            .is_all_complete()
    );
    assert!(
        app.world()
            .resource::<UserDisplaySettings>()
            .onboarding_completed
    );
    let card_display_done = app
        .world_mut()
        .query_filtered::<&Node, With<OnboardingCardRoot>>()
        .single(app.world())
        .unwrap()
        .display;
    assert_eq!(card_display_done, Display::None);

    // Replay from Settings resets all 5 steps and re-opens the card
    let mut toast = NotificationToast::default();
    let mut ob = app.world().resource::<FirstLaunchOnboardingState>().clone();
    let mut ds = app.world().resource::<UserDisplaySettings>().clone();
    assert!(handle_onboarding_button_action(
        UiButtonAction::ReplayOnboarding,
        Some(&mut ob),
        Some(&mut ds),
        &mut toast,
    ));
    assert_eq!(ob.completed_count(), 0);
    assert!(!ds.onboarding_completed);

    // Ensure checklist text marker exists
    let _ = app
        .world_mut()
        .query_filtered::<&Text, With<OnboardingCardText>>()
        .single(app.world())
        .unwrap();
}

#[test]
fn test_audit_colorblind_overlay_flag_and_photo_mode_capture_hides_restore_pill() {
    use protostellar::game::ui::settings_panel::{
        is_colorblind_safe_overlays_enabled, set_colorblind_safe_overlays,
    };
    use protostellar::game::ui::user_settings_io::handle_display_and_mixer_settings;

    // 1. Toggling Colorblind Palette updates both UserDisplaySettings and the global overlay flag.
    set_colorblind_safe_overlays(false);
    let mut ds = UserDisplaySettings::default();
    let mut toast = NotificationToast::default();
    assert!(!is_colorblind_safe_overlays_enabled());
    assert!(handle_display_and_mixer_settings(
        UiButtonAction::ToggleColorblindPalette,
        Some(&mut ds),
        None,
        None,
        None,
        &mut toast,
    ));
    assert!(ds.colorblind_safe_overlays);
    assert!(is_colorblind_safe_overlays_enabled());
    set_colorblind_safe_overlays(false);

    // 2. Requesting a clean PNG capture hides PhotoModeBarRoot & CinemaRestorePill during capture_hide_frames.
    let mut photo = PhotoModeState::default();
    assert_eq!(photo.capture_hide_frames, 0);
    photo.request_clean_png_capture();
    assert!(photo.capture_hide_frames >= 2);
    assert!(photo.pending_png_capture);
}

#[test]
fn test_ux_item1_smart_disabled_buttons_and_prerequisite_tooltips() {
    use bevy::picking::hover::Hovered;
    use protostellar::game::ui::button_availability::{
        ButtonAvailabilityContext, disabled_reason_for_action,
        sync_button_availability_visuals_system,
    };
    use protostellar::game::ui::{HudActionTooltipText, HudButton, QuickBarButtonBaseColor};

    // 1. Pure prerequisite matrix checks
    let star_ctx =
        ButtonAvailabilityContext::from_state(Some(BodyType::YellowDwarf), false, false, false);
    assert!(
        disabled_reason_for_action(UiButtonAction::ToggleSurfacePainterPanel, &star_ctx).is_some()
    );
    assert!(disabled_reason_for_action(UiButtonAction::FragmentSelectedBody, &star_ctx).is_some());
    assert!(
        disabled_reason_for_action(UiButtonAction::ExportProbeMissionReport, &star_ctx).is_some()
    );
    assert!(
        disabled_reason_for_action(UiButtonAction::ToggleLiveSlidersPanel, &star_ctx).is_none()
    );

    let giant_ctx =
        ButtonAvailabilityContext::from_state(Some(BodyType::GasGiant), true, true, false);
    assert!(
        disabled_reason_for_action(UiButtonAction::ToggleSurfacePainterPanel, &giant_ctx).is_some()
    );
    assert!(disabled_reason_for_action(UiButtonAction::FragmentSelectedBody, &giant_ctx).is_none());
    assert!(
        disabled_reason_for_action(UiButtonAction::ExportProbeMissionReport, &giant_ctx).is_none()
    );
    assert!(disabled_reason_for_action(UiButtonAction::SandboxUndo, &giant_ctx).is_none());
    assert!(disabled_reason_for_action(UiButtonAction::SandboxRedo, &giant_ctx).is_some());

    let rocky_ctx =
        ButtonAvailabilityContext::from_state(Some(BodyType::TerrestrialPlanet), true, true, true);
    assert!(
        disabled_reason_for_action(UiButtonAction::ToggleSurfacePainterPanel, &rocky_ctx).is_none()
    );
    assert!(
        disabled_reason_for_action(UiButtonAction::ToggleOrbitShaperHandles, &rocky_ctx).is_none()
    );

    // 2. Live ECS test: dimmed styling + 🔒 prerequisite tooltip when hovering a disabled button
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<PlayerInteractionState>()
        .add_systems(Update, sync_button_availability_visuals_system);

    let btn = app
        .world_mut()
        .spawn((
            HudButton,
            UiButtonAction::ExportProbeMissionReport,
            BackgroundColor(Color::srgba(0.1, 0.2, 0.3, 0.92)),
            BorderColor::all(Color::srgba(0.4, 0.8, 1.0, 0.90)),
            QuickBarButtonBaseColor {
                bg: Color::srgba(0.1, 0.2, 0.3, 0.92),
                border: Color::srgba(0.4, 0.8, 1.0, 0.90),
            },
            Hovered(true),
        ))
        .id();
    let tip = app
        .world_mut()
        .spawn((Text::new(""), HudActionTooltipText))
        .id();

    app.update();

    let bg = app
        .world()
        .get::<BackgroundColor>(btn)
        .unwrap()
        .0
        .to_srgba();
    assert!(
        bg.alpha < 0.4,
        "Disabled button background must dim below 0.4 alpha, got {}",
        bg.alpha
    );
    let tip_text = &app.world().get::<Text>(tip).unwrap().0;
    assert!(
        tip_text.starts_with("🔒") && tip_text.contains("Probe"),
        "Hovered disabled button must display 🔒 prerequisite tooltip, got: {tip_text}"
    );
}

#[test]
fn test_ux_item2_active_tool_banner_priority_and_esc_exit() {
    use protostellar::game::ui::active_tool_banner::{
        ActiveToolBannerRoot, ActiveToolBannerText, spawn_active_tool_banner,
        update_active_tool_banner_system,
    };
    use protostellar::game::ui::builder_state::PlanetBuilderState;
    use protostellar::simulation::resources::SlingshotState;

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<HudVisibilityState>()
        .init_resource::<TitleScreenState>()
        .init_resource::<NotificationToast>()
        .init_resource::<SurfaceLaserState>()
        .init_resource::<SurfacePainterPanelState>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<SlingshotState>()
        .init_resource::<PlanetBuilderState>()
        .init_resource::<OrbitShaperState>()
        .add_systems(Startup, |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(spawn_active_tool_banner);
        })
        .add_systems(Update, update_active_tool_banner_system);

    app.world_mut().resource_mut::<TitleScreenState>().visible = false;
    app.update();

    // No tool active -> hidden
    let hidden = app
        .world_mut()
        .query_filtered::<&Node, With<ActiveToolBannerRoot>>()
        .single(app.world())
        .unwrap()
        .display;
    assert_eq!(hidden, Display::None);

    // Arm Heating Laser -> banner visible with Heating Laser text
    app.world_mut().resource_mut::<SurfaceLaserState>().active = true;
    app.update();

    let visible = app
        .world_mut()
        .query_filtered::<&Node, With<ActiveToolBannerRoot>>()
        .single(app.world())
        .unwrap()
        .display;
    assert_eq!(visible, Display::Flex);
    let txt = app
        .world_mut()
        .query_filtered::<&Text, With<ActiveToolBannerText>>()
        .single(app.world())
        .unwrap()
        .0
        .clone();
    assert!(txt.contains("HEATING LASER"));

    // Press Escape -> disarms Heating Laser and hides banner
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    assert!(!app.world().resource::<SurfaceLaserState>().active);
    let after_esc = app
        .world_mut()
        .query_filtered::<&Node, With<ActiveToolBannerRoot>>()
        .single(app.world())
        .unwrap()
        .display;
    assert_eq!(after_esc, Display::None);
}

#[test]
fn test_event_history_coalescing_500_capacity_and_category_filtering() {
    use protostellar::game::ui::event_feed::{
        CosmicEventCategory, CosmicEventFilter, CosmicEventLog,
    };

    let mut log = CosmicEventLog::default();
    assert_eq!(CosmicEventLog::MAX_ENTRIES, 500);

    // 1. Major milestone followed by 25 noisy CME shockwaves -> coalesces into 1 CME row (×25)!
    log.push(
        10.0,
        "🔥",
        "STAR IGNITED! Protostar reached main sequence".to_string(),
        None,
    );
    for i in 0..25 {
        log.push(
            11.0 + f64::from(i),
            "⚡",
            format!("CME SHOCKWAVE! Class X1.{i} flare strikes Mars"),
            None,
        );
    }
    log.push(
        50.0,
        "🌱",
        "LIFE EMERGED! Biosphere detected on Earth!".to_string(),
        None,
    );

    assert_eq!(
        log.entries.len(),
        3,
        "25 repeated CME shockwaves must coalesce into 1 row, leaving 3 total entries"
    );
    assert_eq!(log.entries[0].category, CosmicEventCategory::Major);
    assert_eq!(log.entries[1].category, CosmicEventCategory::Weather);
    assert_eq!(log.entries[1].repeat_count, 25);
    assert_eq!(log.entries[2].category, CosmicEventCategory::Life);

    // 2. Category filter cycling hides Weather under MajorOnly
    assert_eq!(log.active_filter, CosmicEventFilter::All);
    log.cycle_filter();
    assert_eq!(log.active_filter, CosmicEventFilter::MajorOnly);
    let major_count = log
        .entries
        .iter()
        .filter(|e| log.active_filter.matches(e.category))
        .count();
    assert_eq!(major_count, 2);
}

#[test]
fn test_ux_item3_inspector_status_pills_classification_and_ui_sync() {
    use protostellar::game::ui::inspector_status_pills::{
        InspectorStatusPillText, InspectorStatusPillsRow, WorldStatusPillInput,
        compute_world_status_pills, spawn_inspector_status_pills_row,
        update_inspector_status_pills_system,
    };
    use protostellar::simulation::components::{
        BiosphereState, PlanetaryClimate, VolatileInventory,
    };

    // 1. Pure classification checks
    let earth_pills = compute_world_status_pills(&WorldStatusPillInput {
        body_type: BodyType::TerrestrialPlanet,
        temp_k: 288.0,
        ocean_frac: 0.70,
        biomass_frac: 0.65,
        kardashev_level: 0.75,
        ..default()
    });
    assert_eq!(earth_pills.len(), 3);
    assert!(earth_pills.iter().any(|p| p.label.contains("Spacefaring")));
    assert!(earth_pills.iter().any(|p| p.label.contains("Biosphere")));
    assert!(earth_pills.iter().any(|p| p.label.contains("Liquid Ocean")));

    let bh_pills = compute_world_status_pills(&WorldStatusPillInput {
        body_type: BodyType::BlackHole,
        ..default()
    });
    assert_eq!(bh_pills.len(), 1);
    assert!(bh_pills[0].label.contains("Event Horizon"));

    // 2. Live ECS UI sync test
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<PlayerInteractionState>()
        .init_resource::<HudVisibilityState>()
        .add_systems(Startup, |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(spawn_inspector_status_pills_row);
        })
        .add_systems(Update, update_inspector_status_pills_system);

    let world = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Kepler-186f".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            PlanetaryClimate {
                surface_temperature_k: 288.0,
                ..default()
            },
            VolatileInventory {
                ocean_coverage_frac: 0.60,
                ..default()
            },
            BiosphereState {
                biomass_coverage_frac: 0.40,
                ..default()
            },
        ))
        .id();
    app.world_mut()
        .resource_mut::<HudVisibilityState>()
        .inspector_minimized = false;
    app.world_mut()
        .resource_mut::<PlayerInteractionState>()
        .selected_entity = Some(world);

    app.update();

    let row_disp = app
        .world_mut()
        .query_filtered::<&Node, With<InspectorStatusPillsRow>>()
        .single(app.world())
        .unwrap()
        .display;
    assert_eq!(row_disp, Display::Flex);

    let labels: Vec<String> = app
        .world_mut()
        .query::<(&InspectorStatusPillText, &Text)>()
        .iter(app.world())
        .map(|(_, t)| t.0.clone())
        .collect();
    assert!(labels.iter().any(|s| s.contains("Thriving Biosphere")));
    assert!(labels.iter().any(|s| s.contains("Liquid Ocean")));
}

#[test]
fn test_terraforming_physical_limits_temperature_sync_and_domed_outer_colonies() {
    use protostellar::simulation::biology::{
        ColonizationStrategy, PlanetaryExpansionDirective, WorldExpansionDirective,
        is_world_terraformable, progress_world_terraforming_directives_system,
    };
    use protostellar::simulation::components::{
        Mass, PlanetaryClimate, Temperature, VolatileInventory,
    };
    use protostellar::utils::constants::EARTH_MASS_SOLAR;

    // 1. Physical terraformability bounds
    assert!(is_world_terraformable(0.11 * EARTH_MASS_SOLAR, 210.0)); // Mars-like: terraformable
    assert!(is_world_terraformable(0.81 * EARTH_MASS_SOLAR, 310.0)); // Venus-like: terraformable
    assert!(!is_world_terraformable(0.06 * EARTH_MASS_SOLAR, 85.0)); // Outer frozen embryo (71 AU): NOT terraformable
    assert!(!is_world_terraformable(0.02 * EARTH_MASS_SOLAR, 260.0)); // Tiny airless moon: NOT terraformable

    // 2. Live ECS test: Terraformable Mars warms BOTH Temperature and PlanetaryClimate,
    //    while frozen 71 AU embryo automatically converts to DomedOutpost without faking 288 K.
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<SimTime>()
        .init_resource::<TimeWarp>()
        .add_message::<protostellar::simulation::biology::ColonyFoundedEvent>()
        .add_systems(Update, progress_world_terraforming_directives_system);

    app.world_mut().resource_mut::<SimTime>().current_dt_yr = 25.0;
    app.world_mut().resource_mut::<TimeWarp>().is_paused = false;

    let mars = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Mars".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(0.11 * EARTH_MASS_SOLAR),
            Temperature(210.0),
            PlanetaryClimate {
                surface_temperature_k: 210.0,
                equilibrium_temperature_k: 210.0,
                ..default()
            },
            VolatileInventory::default(),
            PlanetaryExpansionDirective {
                directive: WorldExpansionDirective::TerraformThenColonize,
                ..default()
            },
        ))
        .id();

    let frozen_embryo = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Titan Embryo".to_string(),
                body_type: BodyType::Protoplanet,
            },
            Mass(0.06 * EARTH_MASS_SOLAR),
            Temperature(85.0),
            PlanetaryClimate {
                surface_temperature_k: 85.0,
                equilibrium_temperature_k: 85.0,
                ..default()
            },
            VolatileInventory::default(),
            PlanetaryExpansionDirective {
                directive: WorldExpansionDirective::TerraformThenColonize,
                ..default()
            },
        ))
        .id();

    app.update();

    // Mars warmed in BOTH Temperature and PlanetaryClimate!
    let mars_temp = app.world().get::<Temperature>(mars).unwrap().0;
    let mars_clim = app
        .world()
        .get::<PlanetaryClimate>(mars)
        .unwrap()
        .surface_temperature_k;
    assert!(
        mars_temp > 235.0,
        "Terraformer must warm Mars Temperature.0, got {mars_temp:.1} K"
    );
    assert!(
        (mars_temp - f64::from(mars_clim)).abs() < 1e-3,
        "Temperature.0 ({mars_temp}) and PlanetaryClimate ({mars_clim}) must stay synchronized"
    );

    // Frozen 71 AU embryo stayed frozen (85 K) and routed to DomedOutpost!
    let embryo_temp = app.world().get::<Temperature>(frozen_embryo).unwrap().0;
    let embryo_dir = app
        .world()
        .get::<PlanetaryExpansionDirective>(frozen_embryo)
        .unwrap();
    assert!((embryo_temp - 85.0).abs() < 1e-3);
    assert_eq!(embryo_dir.strategy, ColonizationStrategy::DomedOutpost);
    assert_eq!(
        embryo_dir.directive,
        WorldExpansionDirective::PriorityColony
    );
}
