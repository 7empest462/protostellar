//! Heads-Up Display (HUD), Dynamic Telemetry Overlay, and Interactive On-Screen Control Buttons.

pub mod active_tool_banner;
pub mod almanac_panel;
pub mod body_filters;
pub mod builder_panel;
pub mod builder_spawner;
pub mod builder_state;
pub mod button_availability;
pub mod buttons;
pub mod campaign_panel;
pub mod catalog_panel;
pub mod command_palette;
pub mod cosmology_diagnostics;
pub mod cosmology_panel;
pub mod crash_viewer;
pub mod crisis_banner;
pub mod cutaway_hud;
pub mod epoch_scrubber;
pub mod event_feed;
pub mod experiment_editor_panel;
pub mod galaxy_map_panel;
pub mod hazards_panel;
pub mod hover_card;
pub mod hr_diagram_panel;
pub mod inspector_panel;
pub mod inspector_status_pills;
pub mod inspector_telemetry;
pub mod interactions;
pub mod interstellar_controls;
pub mod modal_manager;
pub mod navigation_panel;
pub mod neighborhood_panel;
pub mod observatory_charts;
pub mod observatory_panel;
pub mod offscreen_target_indicator;
pub mod onboarding;
pub mod photo_mode;
pub mod presets_panel;
pub mod saves_panel;
pub mod sci_fi_theme;
pub mod sci_fi_widgets;
pub mod scroll;
pub mod selector;
pub mod settings_panel;
pub mod setup;
pub mod sliders;
pub mod surface_painter_panel;
pub mod tech_tree_panel;
pub mod telemetry_format;
pub mod telemetry_panel;
pub mod timeline_panel;
pub mod title_screen;
pub mod tooltips;
pub mod trophies_panel;
pub mod tutorial;
pub mod types;
pub mod update;
pub mod user_settings_io;
pub mod visibility;
pub mod widget_sync;
pub mod widgets;
pub mod window_frame;
pub mod world_list;

pub use widget_sync::{HoverReticleBracket, SurfaceCompassNeedle};
pub use widgets::{
    ActivatedHudButtons, BundledHudFont, HudSlider, HudSliderFill, HudSliderKind, HudSliderReadout,
    HudSliderThumb, HudTextInput, HudTextInputKind, HudTextInputWrapper, ModernHudWidgetsPlugin,
    PendingSliderChanges, SaveSlotUiState, hud_font_source, hud_font_source_with_bundled,
    is_text_input_focused,
};

pub use body_filters::{
    BodyFilterAndOrbitGroupState, BodyFilterGroup, is_orbit_visible_for_group,
    matches_body_filter_and_search,
};
pub use builder_panel::spawn_planet_builder_panel;
pub use buttons::sync_time_direction_button_ui;
pub use campaign_panel::{spawn_campaign_panels, update_campaign_ui};
pub use crisis_banner::{
    CrisisBannerContainer, spawn_crisis_alert_banner, update_crisis_alert_banner_ui,
};
pub use cutaway_hud::{spawn_cutaway_hud, update_cutaway_hud_ui};
pub use epoch_scrubber::{
    handle_epoch_scrubber_action, spawn_epoch_scrubber_panel, update_epoch_scrubber_ui,
};
pub use event_feed::{
    EventFeedListContainer, detect_biosphere_emergence_events, format_event_timestamp_yr,
    log_crisis_and_civilization_events, spawn_event_feed_panel, update_cosmic_event_feed_ui,
};
pub use experiment_editor_panel::{
    ExperimentEditorPanel, spawn_experiment_editor_panel, update_experiment_editor_panel_ui,
};
pub use galaxy_map_panel::{GalaxyMapPanel, spawn_galaxy_map_panel, update_galaxy_map_panel_ui};
pub use hazards_panel::{
    HazardsPanelElement, HazardsPanelState, spawn_hazards_panel, update_hazards_ui,
};
pub use hover_card::{spawn_hover_card, update_hover_card_ui};
pub use hr_diagram_panel::{
    handle_hr_diagram_action, spawn_hr_diagram_panel, update_hr_diagram_ui,
};
pub use inspector_panel::{format_composition_water_ice, spawn_bottom_left_inspector_panel};
pub use interactions::handle_ui_button_interactions;
pub use modal_manager::{ActiveModalKind, ModalPanelStates, close_conflicting_modals};
pub use navigation_panel::spawn_bottom_right_controls_panel;
pub use observatory_panel::{
    ObservatoryPanel, handle_observatory_hotkey, spawn_observatory_panel,
    update_observatory_panel_ui,
};
pub use presets_panel::{spawn_scenario_presets_panel, spawn_scenario_presets_pill};
pub use saves_panel::{SavesPanelElement, SavesPanelState, spawn_saves_panel, update_saves_panel};
pub use sci_fi_theme::{SciFiPanelMaterial, SciFiUiThemePlugin};
pub use scroll::{handle_inspector_scroll, reset_inspector_scroll_on_target_change};
pub use selector::{
    body_to_button_colors, body_to_button_label, body_to_button_label_and_colors,
    spawn_custom_builder_world, spawn_custom_builder_world_relative, update_planet_builder_ui,
    update_quick_bar_highlights, update_quick_body_selector_bar,
};
pub use setup::setup_hud;
pub use telemetry_panel::{
    handle_telemetry_action, spawn_telemetry_panel, update_telemetry_graph_ui,
};
pub use timeline_panel::{TimelinePanel, spawn_timeline_panel, update_timeline_panel_ui};
pub use tutorial::{
    GuidedScienceMission, GuidedTutorialBanner, GuidedTutorialState, spawn_guided_tutorial_banner,
    update_guided_tutorial_system,
};
pub use types::{
    BeltZone, BuilderPreset, CosmicEventEntry, CosmicEventLog, EpochQuickButton,
    EpochScrubberBodyTitleText, EpochScrubberMetricsText, EpochScrubberPanel,
    EpochScrubberStatusText, HudActionTooltipText, HudBodiesQuery, HudBottomTimerText, HudButton,
    HudDynamicText, HudHeaderStatsText, HudInspectorText, HudPanelElement, HudTextQueries,
    HudTimeWarpText, HudToastContainer, HudToastText, HudVisibilityState, InspectorExoticHeader,
    InspectorSection, NotificationToast, PlanetBuilderInfoText, PlanetBuilderPanel,
    PlanetBuilderState, QuickBarButtonBaseColor, QuickBarScrollViewport, QuickBarState,
    QuickBodySelectorBar, ScrollableInspector, SystemWorld, TelemetryExportStatusText,
    TelemetryGraphBodyTitleText, TelemetryGraphPanel, TelemetryGraphReadoutText,
    TelemetryGraphSparklineText, TelemetryMetricButton, TelemetryPanelState, UiButtonAction,
    collect_sorted_system_worlds, create_button, create_compact_button,
    create_compact_selectable_button, is_canonical_major_planet, is_embryo_body, is_major_body,
};
pub use update::{handle_cosmic_event_toasts, handle_roche_disruption_toasts, update_hud};
pub use visibility::{update_hud_visibility, update_scenario_contextual_ui};
