//! Game Plugin bundling phase state machine, player tools, time controls, and HUD overlay.

pub mod audio;
pub mod diagnostics;
pub mod interaction;
pub mod phases;
pub mod slingshot;
pub mod time_control;
pub mod ui;

use bevy::prelude::*;

use crate::game::audio::*;

use crate::game::interaction::*;
use crate::game::phases::*;
use crate::game::slingshot::*;
use crate::game::time_control::*;
use crate::game::ui::*;

pub struct GamePlugin;

fn init_game_resources(app: &mut App) {
    app.init_state::<SystemPhase>()
        .init_resource::<PhaseManager>()
        .init_resource::<phases::GlobalTrophies>()
        .init_resource::<LateHeavyBombardmentState>()
        .init_resource::<crate::simulation::accretion::TheiaImpactState>()
        .init_resource::<QuickBarState>()
        .init_resource::<PlanetBuilderState>()
        .init_resource::<TelemetryPanelState>()
        .init_resource::<crate::game::ui::types::TrophiesPanelState>()
        .init_resource::<crate::game::ui::types::TechTreePanelState>()
        .init_resource::<crate::game::ui::types::CampaignPanelState>()
        .init_resource::<crate::game::ui::hazards_panel::HazardsPanelState>()
        .init_resource::<crate::game::ui::types::HrDiagramPanelState>()
        .init_resource::<crate::game::ui::SavesPanelState>()
        .init_resource::<HudVisibilityState>()
        .init_resource::<CosmicEventLog>()
        .init_resource::<CosmicAudioState>()
        .init_resource::<CosmicAudioHandles>()
        .init_resource::<GwChirpSynthState>()
        .init_resource::<crate::rendering::camera_bookmarks::CameraBookmarksState>()
        .init_resource::<crate::game::ui::BodyFilterAndOrbitGroupState>()
        .init_resource::<crate::game::ui::GuidedTutorialState>()
        .init_resource::<crate::game::diagnostics::LivePerformanceBenchmark>()
        .init_resource::<crate::rendering::capture::PublicationCaptureSettings>()
        .init_resource::<crate::game::ui::crash_viewer::CrashViewerPanelState>()
        .init_resource::<crate::game::ui::settings_panel::UserDisplaySettings>()
        .init_resource::<crate::game::ui::user_settings_io::AudioMixerSettings>()
        .init_resource::<crate::game::ui::neighborhood_panel::NeighborhoodPanelState>()
        .init_resource::<crate::game::ui::catalog_panel::CatalogPanelState>()
        .init_resource::<crate::game::ui::sliders::LiveSlidersPanelState>()
        .init_resource::<crate::game::ui::surface_painter_panel::SurfacePainterPanelState>()
        .init_resource::<crate::game::ui::window_frame::WindowDragState>()
        .init_resource::<crate::game::ui::title_screen::TitleScreenState>()
        .init_resource::<crate::game::ui::command_palette::CommandPaletteState>()
        .init_resource::<crate::game::ui::command_palette::ScenarioTransitionFade>()
        .init_resource::<crate::game::ui::photo_mode::PhotoModeState>()
        .init_resource::<crate::rendering::camera_spline::CameraSplineState>()
        .init_resource::<crate::game::ui::onboarding::FirstLaunchOnboardingState>()
        .init_resource::<crate::game::ui::cosmology_diagnostics::CosmologyDiagnosticMode>()
        .add_message::<crate::rendering::capture::TriggerPublicationCaptureEvent>()
        .add_message::<crate::rendering::capture::ToggleSequenceRecordingEvent>();
}

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        init_game_resources(app);
        app.add_plugins((SciFiUiThemePlugin, ModernHudWidgetsPlugin))
            .add_systems(
                Startup,
                (
                    setup_hud,
                    crate::game::ui::title_screen::spawn_title_screen_overlay,
                    crate::game::ui::command_palette::spawn_command_palette_and_transition_overlay,
                    setup_cosmic_audio_assets,
                    crate::game::ui::crash_viewer::apply_safe_mode_launch_options_system,
                    crate::game::ui::user_settings_io::load_persisted_user_settings_on_startup_system
                        .after(crate::game::ui::crash_viewer::apply_safe_mode_launch_options_system),
                ),
            )
            .add_systems(
                Update,
                (
                    monitor_phase_transitions,
                    handle_time_control_input,
                    handle_player_tools.before(crate::rendering::camera::update_pan_orbit_camera),
                    handle_planet_builder_click_spawn
                        .before(crate::simulation::undo_history::capture_sandbox_undo_checkpoint_system),
                    handle_slingshot_input,
                    ui::interstellar_controls::handle_megastructure_and_interstellar_buttons
                        .before(handle_ui_button_interactions),
                    crate::game::ui::command_palette::update_command_palette_system
                        .before(handle_ui_button_interactions),
                    crate::game::ui::title_screen::update_title_screen_system
                        .before(crate::rendering::camera::update_pan_orbit_camera),
                    crate::game::ui::command_palette::update_scenario_transition_fade_system,
                    handle_ui_button_interactions
                        .before(crate::rendering::camera::update_pan_orbit_camera)
                        .before(crate::simulation::undo_history::capture_sandbox_undo_checkpoint_system),
                    update_quick_body_selector_bar.after(handle_ui_button_interactions),
                    update_quick_bar_highlights.after(update_quick_body_selector_bar),
                ),
            )
            .add_systems(
                Update,
                (
                    update_planet_builder_ui.after(update_hud_visibility),
                    update_telemetry_graph_ui.after(update_hud_visibility),
                    ui::trophies_panel::update_trophies_panel,
                    ui::tech_tree_panel::update_tech_tree_panel,
                    update_campaign_ui,
                    update_hazards_ui,
                    update_crisis_alert_banner_ui,
                    update_epoch_scrubber_ui,
                    update_hr_diagram_ui,
                    update_observatory_panel_ui,
                    update_timeline_panel_ui,
                    update_experiment_editor_panel_ui,
                    update_saves_panel,
                    handle_roche_disruption_toasts,
                    handle_cosmic_event_toasts,
                    ui::event_feed::detect_biosphere_emergence_events,
                    ui::event_feed::log_crisis_and_civilization_events,
                    ui::event_feed::update_cosmic_event_feed_ui
                        .after(handle_cosmic_event_toasts)
                        .after(ui::event_feed::detect_biosphere_emergence_events)
                        .after(ui::event_feed::log_crisis_and_civilization_events),
                    update_cosmic_audio_system,
                    update_live_gw_chirp_audio_system.after(update_cosmic_audio_system),
                )
                    .after(handle_ui_button_interactions),
            )
            .add_systems(
                Update,
                (
                    sync_time_direction_button_ui.after(handle_ui_button_interactions),
                    update_galaxy_map_panel_ui.after(handle_ui_button_interactions),
                    update_guided_tutorial_system.after(handle_ui_button_interactions),
                    crate::game::diagnostics::update_live_performance_benchmark_system,
                    crate::rendering::capture::update_publication_scale_bar_hud_system,
                    crate::rendering::capture::handle_publication_capture_events_system
                        .after(handle_ui_button_interactions),
                    crate::game::ui::crash_viewer::update_crash_viewer_panel_ui
                        .after(handle_ui_button_interactions),
                    crate::game::ui::settings_panel::update_settings_panel_ui
                        .after(handle_ui_button_interactions),
                    crate::game::ui::user_settings_io::sync_and_persist_user_settings_system
                        .after(handle_ui_button_interactions),
                    crate::game::ui::neighborhood_panel::update_neighborhood_panel_ui
                        .after(handle_ui_button_interactions),
                    crate::game::ui::crash_viewer::record_crash_telemetry_tick_system,
                    crate::rendering::camera_bookmarks::track_camera_focus_history_system,
                    crate::rendering::camera_bookmarks::handle_camera_bookmark_and_history_hotkeys
                        .before(crate::rendering::camera::update_pan_orbit_camera),
                    handle_inspector_scroll,
                    reset_inspector_scroll_on_target_change,
                    update_hud_visibility,
                    update_scenario_contextual_ui,
                    update_hud,
                    ui::hover_card::update_hover_card_ui
                        .after(crate::rendering::camera::update_pan_orbit_camera),
                    ui::cutaway_hud::update_cutaway_hud_ui,
                )
                    .after(handle_ui_button_interactions),
            )
            .add_systems(
                Update,
                (
                    crate::game::ui::catalog_panel::update_catalog_panel_ui,
                    crate::game::ui::sliders::handle_live_slider_drag_system,
                    crate::game::ui::sliders::update_live_sliders_panel_ui
                        .after(crate::game::ui::sliders::handle_live_slider_drag_system),
                    crate::game::ui::surface_painter_panel::handle_surface_painter_interaction_system,
                    crate::game::ui::surface_painter_panel::handle_3d_globe_painting_system
                        .after(crate::game::ui::surface_painter_panel::handle_surface_painter_interaction_system),
                    crate::game::ui::surface_painter_panel::update_surface_painter_panel_ui
                        .after(crate::game::ui::surface_painter_panel::handle_3d_globe_painting_system),
                    crate::game::ui::window_frame::handle_draggable_windows_system,
                    crate::simulation::physics::handle_orbit_shaper_3d_drag_system,
                    crate::game::ui::almanac_panel::handle_almanac_panel_interactions_system,
                    crate::game::ui::cosmology_panel::handle_cosmology_panel_interactions_system,
                    crate::game::ui::cosmology_panel::update_cosmology_panel_ui
                        .after(crate::game::ui::cosmology_panel::handle_cosmology_panel_interactions_system),
                    crate::game::ui::almanac_panel::update_almanac_panel_ui
                        .after(crate::game::ui::almanac_panel::handle_almanac_panel_interactions_system),
                    crate::game::ui::photo_mode::sync_photo_mode_camera_and_bar_system
                        .after(crate::rendering::camera_spline::update_camera_spline_playback_system)
                        .before(crate::rendering::camera::update_pan_orbit_camera),
                    crate::rendering::camera_spline::update_camera_spline_playback_system
                        .after(handle_ui_button_interactions)
                        .before(crate::rendering::camera::update_pan_orbit_camera),
                    crate::game::ui::onboarding::update_first_launch_onboarding_system,
                    crate::game::ui::active_tool_banner::update_active_tool_banner_system,
                    crate::game::ui::offscreen_target_indicator::update_offscreen_target_indicator_system,
                    crate::game::ui::inspector_status_pills::update_inspector_status_pills_system,
                    crate::game::ui::button_availability::sync_button_availability_visuals_system,
                )
                    .after(handle_ui_button_interactions),
            )
            .add_systems(
                Update,
                (
                    crate::game::ui::cosmology_panel::append_special_scenario_hud_telemetry
                        .after(crate::game::ui::update::update_hud),
                    crate::game::ui::cosmology_diagnostics::handle_cosmology_diagnostics_interactions_system
                        .after(handle_ui_button_interactions),
                    crate::game::ui::cosmology_diagnostics::update_cosmology_diagnostics_plot_system
                        .after(crate::game::ui::cosmology_panel::handle_cosmology_panel_interactions_system)
                        .after(crate::game::ui::cosmology_diagnostics::handle_cosmology_diagnostics_interactions_system),
                ),
            );
    }
}
