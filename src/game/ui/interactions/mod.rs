//! Interactive button click and hover dispatch systems.

pub mod builder;
pub mod campaign;
pub mod editor;
pub mod hazards;
pub mod probe_controls;
pub mod scenarios;
mod science_drawers;
pub mod selection;
pub mod system_tools;
pub mod time_and_panels;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::rendering::camera::PanOrbitCamera;
use crate::simulation::components::*;
use crate::simulation::resources::*;

use super::types::*;
use builder::handle_builder_action;
use campaign::handle_campaign_action;
use editor::handle_body_editor_action;
use hazards::handle_hazard_action;
use scenarios::handle_scenario_action;
use selection::handle_selection_action;
use system_tools::dispatch_system_and_tool_actions;

/// Primary UI resource state bundle for the HUD button interaction system.
#[derive(SystemParam)]
pub struct UiCoreState<'w> {
    pub time_warp: ResMut<'w, TimeWarp>,
    pub player_state: ResMut<'w, PlayerInteractionState>,
    pub toast: ResMut<'w, NotificationToast>,
    pub quick_bar_state: ResMut<'w, QuickBarState>,
    pub builder_state: ResMut<'w, PlanetBuilderState>,
    pub hud_visibility: ResMut<'w, HudVisibilityState>,
    pub telemetry_panel_state: ResMut<'w, TelemetryPanelState>,
    pub trophies_panel_state: ResMut<'w, crate::game::ui::types::TrophiesPanelState>,
    pub telemetry_history: ResMut<'w, crate::simulation::telemetry::SimulationTelemetryHistory>,
}

/// Optional tool and research resources bundled for clean system signatures.
#[derive(SystemParam)]
pub struct UiOptionalState<'w> {
    pub slingshot: Option<ResMut<'w, SlingshotState>>,
    pub predictor: Option<ResMut<'w, crate::simulation::predictor::TrajectoryPredictorState>>,
    pub scrubber: Option<ResMut<'w, crate::simulation::geology::types::TimelineScrubber>>,
    pub tech_tree: Option<ResMut<'w, crate::game::ui::types::TechTreePanelState>>,
    pub science: Option<ResMut<'w, crate::simulation::economy::ScienceData>>,
    pub techs: Option<ResMut<'w, crate::simulation::economy::UnlockedTechs>>,
    pub progression: Option<ResMut<'w, crate::simulation::economy::ProgressionState>>,
    pub hazards_panel: Option<ResMut<'w, crate::game::ui::hazards_panel::HazardsPanelState>>,
    pub hazard_mgr: Option<ResMut<'w, crate::simulation::events::CosmicEventManager>>,
    pub hr_diagram: Option<ResMut<'w, HrDiagramPanelState>>,
    pub lagrange_config: Option<ResMut<'w, LagrangeOverlayConfig>>,
    pub hz_config: Option<ResMut<'w, HabitableZoneConfig>>,
    pub saves_panel: Option<ResMut<'w, crate::game::ui::SavesPanelState>>,
    pub audio_state: Option<ResMut<'w, crate::game::audio::CosmicAudioState>>,
    pub audio_handles: Option<Res<'w, crate::game::audio::CosmicAudioHandles>>,
    pub observatory: Option<ResMut<'w, crate::simulation::observatory::ObservatoryState>>,
    pub timeline: Option<ResMut<'w, crate::simulation::timeline::TimelineBranchTree>>,
    pub experiment_editor:
        Option<ResMut<'w, crate::simulation::experiments::ExperimentEditorState>>,
    pub galaxy_map: Option<ResMut<'w, crate::simulation::campaign::GalaxyCampaignMap>>,
}

/// Campaign state and mission event writer bundle.
#[derive(SystemParam)]
pub struct UiCampaignParams<'w> {
    pub panel: Option<ResMut<'w, crate::game::ui::types::CampaignPanelState>>,
    pub state: Option<ResMut<'w, crate::simulation::campaign::CampaignState>>,
    pub start_events:
        Option<MessageWriter<'w, crate::simulation::campaign::StartCampaignMissionEvent>>,
    pub tutorial: Option<ResMut<'w, crate::game::ui::GuidedTutorialState>>,
    pub body_filters: Option<ResMut<'w, crate::game::ui::BodyFilterAndOrbitGroupState>>,
    pub camera_bookmarks:
        Option<ResMut<'w, crate::rendering::camera_bookmarks::CameraBookmarksState>>,
    pub benchmark: Option<ResMut<'w, crate::game::diagnostics::LivePerformanceBenchmark>>,
    pub capture_settings: Option<ResMut<'w, crate::rendering::capture::PublicationCaptureSettings>>,
    pub capture_events:
        Option<MessageWriter<'w, crate::rendering::capture::TriggerPublicationCaptureEvent>>,
    pub crash_viewer: Option<ResMut<'w, crate::game::ui::crash_viewer::CrashViewerPanelState>>,
    pub probe_planner: Option<ResMut<'w, crate::simulation::probes::ProbeMissionPlannerState>>,
    pub export_mission_events:
        Option<MessageWriter<'w, crate::simulation::probes::ExportProbeMissionReportEvent>>,
    pub display_settings: Option<ResMut<'w, crate::game::ui::settings_panel::UserDisplaySettings>>,
    pub neighborhood_panel:
        Option<ResMut<'w, crate::game::ui::neighborhood_panel::NeighborhoodPanelState>>,
    pub neighborhood: Option<ResMut<'w, crate::simulation::scenarios::StellarNeighborhoodState>>,
    pub gravity_well: Option<ResMut<'w, crate::rendering::effects::GravityWellOverlayConfig>>,
    pub physics_vectors: Option<ResMut<'w, crate::rendering::effects::PhysicsVectorOverlayConfig>>,
    pub surface_laser: Option<ResMut<'w, crate::simulation::terraforming::SurfaceLaserState>>,
    pub orbit_shaper: Option<ResMut<'w, crate::simulation::physics::OrbitShaperState>>,
    pub fragment_events: Option<MessageWriter<'w, crate::simulation::accretion::FragmentBodyEvent>>,
    pub surface_brush: Option<ResMut<'w, crate::simulation::geology::SurfaceBrushState>>,
    pub surface_brush_events:
        Option<MessageWriter<'w, crate::simulation::geology::ApplySurfaceBrushEvent>>,
    pub catalog_panel: Option<ResMut<'w, crate::game::ui::catalog_panel::CatalogPanelState>>,
    pub spawn_catalog_events:
        Option<MessageWriter<'w, crate::simulation::scenarios::SpawnCatalogObjectEvent>>,
    pub live_sliders_panel: Option<ResMut<'w, crate::game::ui::sliders::LiveSlidersPanelState>>,
    pub surface_painter_panel:
        Option<ResMut<'w, crate::game::ui::surface_painter_panel::SurfacePainterPanelState>>,
    pub solar_almanac: Option<ResMut<'w, crate::simulation::scenarios::SolarAlmanacState>>,
    pub ephemeris_events:
        Option<MessageWriter<'w, crate::simulation::scenarios::ApplyEphemerisPresetEvent>>,
    pub constellations: Option<ResMut<'w, crate::rendering::effects::ConstellationOverlayConfig>>,
    pub failure_settings: Option<ResMut<'w, crate::simulation::probes::SpacecraftFailureSettings>>,
    pub validation_events:
        Option<MessageWriter<'w, crate::simulation::validation::RunScientificValidationEvent>>,
    pub title_screen: Option<ResMut<'w, crate::game::ui::title_screen::TitleScreenState>>,
    pub command_palette: Option<ResMut<'w, crate::game::ui::command_palette::CommandPaletteState>>,
    pub audio_mixer: Option<ResMut<'w, crate::game::ui::user_settings_io::AudioMixerSettings>>,
    pub undo_history: Option<ResMut<'w, crate::simulation::undo_history::SandboxUndoHistory>>,
    pub undo_events: Option<MessageWriter<'w, crate::simulation::undo_history::SandboxUndoEvent>>,
    pub redo_events: Option<MessageWriter<'w, crate::simulation::undo_history::SandboxRedoEvent>>,
    pub photo_mode: Option<ResMut<'w, crate::game::ui::photo_mode::PhotoModeState>>,
    pub onboarding: Option<ResMut<'w, crate::game::ui::onboarding::FirstLaunchOnboardingState>>,
    pub window_drag: Option<ResMut<'w, crate::game::ui::window_frame::WindowDragState>>,
}

/// Simulation resources bundle for UI action handlers.
#[derive(SystemParam)]
#[allow(
    clippy::type_complexity,
    reason = "Bundles simulation state, event writers, and disjoint civilization/crisis queries"
)]
pub struct UiSimulationContext<'w, 's> {
    pub disk_params: Res<'w, DiskParameters>,
    pub config: ResMut<'w, SimulationConfig>,
    pub sim_time: Res<'w, SimTime>,
    pub lhb_state: ResMut<'w, crate::game::phases::LateHeavyBombardmentState>,
    pub theia_state: Option<ResMut<'w, crate::simulation::accretion::TheiaImpactState>>,
    pub swarm: Option<ResMut<'w, crate::rendering::particle_swarm::ParticleSwarmData>>,
    pub supernova_events: Option<MessageWriter<'w, crate::simulation::components::SupernovaEvent>>,
    pub event_log: Option<ResMut<'w, CosmicEventLog>>,
    pub crisis_countermeasure_events:
        Option<MessageWriter<'w, crate::simulation::events::CrisisCountermeasureEvent>>,
    pub expansion_policy:
        Option<ResMut<'w, crate::simulation::biology::CivilizationExpansionPolicy>>,
    pub shkadov_query: Query<
        'w,
        's,
        (
            Option<&'static mut crate::rendering::effects::megastructures::DysonSwarm>,
            Option<&'static mut crate::simulation::economy::ShkadovThruster>,
        ),
    >,
    pub civ_query: Query<
        'w,
        's,
        (
            &'static mut crate::simulation::biology::CivilizationState,
            Option<&'static mut BiosphereState>,
        ),
    >,
    pub impactors_query:
        Query<'w, 's, (Entity, &'static crate::simulation::events::CrisisImpactor)>,
    pub probes_query: Query<
        'w,
        's,
        (
            &'static mut crate::simulation::probes::SpaceProbe,
            &'static mut crate::simulation::probes::FlightComputer,
        ),
    >,
}

/// UI widget queries for button hover, click styling, and tooltip updates.
#[derive(SystemParam)]
#[allow(
    clippy::type_complexity,
    reason = "Complex Bevy ECS query for interactive HUD button components"
)]
pub struct UiButtonWidgets<'w, 's> {
    pub buttons: Query<
        'w,
        's,
        (
            Entity,
            &'static UiButtonAction,
            &'static mut BackgroundColor,
            &'static mut BorderColor,
            Option<&'static QuickBarButtonBaseColor>,
            Option<&'static bevy::picking::hover::Hovered>,
            Has<bevy::ui::Pressed>,
        ),
        With<HudButton>,
    >,
    pub tooltip_query: Query<'w, 's, &'static mut Text, With<HudActionTooltipText>>,
}

/// Serialization and clipboard message writers for system state persistence.
#[derive(SystemParam)]
pub struct UiSerializationWriters<'w> {
    pub scenario_events: MessageWriter<'w, crate::simulation::scenarios::LoadScenarioEvent>,
    pub save_events: Option<MessageWriter<'w, crate::simulation::serialization::SaveSystemEvent>>,
    pub load_events: Option<MessageWriter<'w, crate::simulation::serialization::LoadSystemEvent>>,
    pub copy_seed_events:
        Option<MessageWriter<'w, crate::simulation::serialization::CopySystemSeedClipboardEvent>>,
    pub paste_seed_events:
        Option<MessageWriter<'w, crate::simulation::serialization::PasteSystemSeedClipboardEvent>>,
    pub slot_state: Option<ResMut<'w, crate::game::ui::widgets::SaveSlotUiState>>,
    pub scenario_state: Option<Res<'w, crate::simulation::scenarios::ActiveScenarioState>>,
    pub capture_timeline_events:
        Option<MessageWriter<'w, crate::simulation::timeline::CaptureTimelineSnapshotEvent>>,
    pub rewind_timeline_events:
        Option<MessageWriter<'w, crate::simulation::timeline::RewindToTimelineSnapshotEvent>>,
    pub export_observatory_events:
        Option<MessageWriter<'w, crate::simulation::observatory::ExportObservatoryDataEvent>>,
    pub launch_experiment_events:
        Option<MessageWriter<'w, crate::simulation::experiments::LaunchExperimentRunEvent>>,
    pub run_batch_events:
        Option<MessageWriter<'w, crate::simulation::experiments::RunExperimentBatchEvent>>,
    pub save_package_events:
        Option<MessageWriter<'w, crate::simulation::experiments::SaveExperimentPackageEvent>>,
    pub export_batch_events:
        Option<MessageWriter<'w, crate::simulation::experiments::ExportExperimentBatchEvent>>,
    pub launch_galaxy_expedition_events:
        Option<MessageWriter<'w, crate::simulation::campaign::LaunchGalaxyExpeditionEvent>>,
    pub advance_astrobio_events:
        Option<MessageWriter<'w, crate::simulation::biology::AdvanceAstrobiologyMissionEvent>>,
}

fn handle_hover_interaction(
    hovered: bool,
    action: &UiButtonAction,
    border_color: &mut Mut<'_, BorderColor>,
    opt_base: Option<&QuickBarButtonBaseColor>,
    tooltip_query: &mut Query<&mut Text, With<HudActionTooltipText>>,
) {
    let target_border = if hovered {
        BorderColor::all(Color::srgb(0.4, 0.9, 1.0))
    } else if let Some(base) = opt_base {
        BorderColor::all(base.border.with_alpha(0.88))
    } else {
        BorderColor::all(Color::srgba(0.3, 0.5, 0.8, 0.6))
    };
    border_color.set_if_neq(target_border);
    if hovered && let Ok(mut tip) = tooltip_query.single_mut() {
        let desc = action.tooltip_description();
        if tip.as_ref().0 != desc {
            tip.0 = desc.to_string();
        }
    }
}

fn enforce_modal_exclusion_for_action(
    action: &UiButtonAction,
    core: &mut UiCoreState,
    optional: &mut UiOptionalState,
    campaign: &mut UiCampaignParams,
) {
    let mut states = crate::game::ui::ModalPanelStates {
        builder: Some(&mut core.builder_state),
        telemetry: Some(&mut core.telemetry_panel_state),
        trophies: Some(&mut core.trophies_panel_state),
        tech_tree: optional.tech_tree.as_deref_mut(),
        campaign: campaign.panel.as_deref_mut(),
        hazards: optional.hazards_panel.as_deref_mut(),
        scrubber: optional.scrubber.as_deref_mut(),
        hr_diagram: optional.hr_diagram.as_deref_mut(),
        visibility: Some(&mut core.hud_visibility),
        saves: optional.saves_panel.as_deref_mut(),
        observatory: optional.observatory.as_deref_mut(),
        timeline: optional.timeline.as_deref_mut(),
        experiment_editor: optional.experiment_editor.as_deref_mut(),
        galaxy_map: optional.galaxy_map.as_deref_mut(),
        crash_viewer: campaign.crash_viewer.as_deref_mut(),
    };
    states.enforce_mutual_exclusion_for_action(action);
}

#[allow(
    clippy::too_many_arguments,
    reason = "Dispatches pressed button action across subsystem handlers"
)]
fn dispatch_pressed_button_action(
    action: &UiButtonAction,
    core: &mut UiCoreState,
    ser: &mut UiSerializationWriters,
    optional: &mut UiOptionalState,
    campaign: &mut UiCampaignParams,
    camera_query: &mut Query<&mut PanOrbitCamera>,
    selected_query: &mut SelectedWorldQuery,
    sim: &mut UiSimulationContext,
    commands: &mut Commands,
    quasi_star_query: &mut Query<&mut BlackHoleStarState>,
    sat_diff_query: &mut Query<
        (Option<&SatelliteOf>, Option<&mut InternalDifferentiation>),
        Without<PanOrbitCamera>,
    >,
) {
    let star_mass = sim.disk_params.central_star_mass;
    if dispatch_system_and_tool_actions(
        action,
        ser.save_events.as_mut(),
        ser.load_events.as_mut(),
        ser.copy_seed_events.as_mut(),
        ser.paste_seed_events.as_mut(),
        ser.slot_state.as_deref_mut(),
        optional.saves_panel.as_deref_mut(),
        ser.scenario_state.as_deref(),
        &mut core.quick_bar_state,
        &mut core.time_warp,
        &mut core.hud_visibility,
        &mut core.telemetry_panel_state,
        &mut core.trophies_panel_state,
        optional.tech_tree.as_deref_mut(),
        optional.science.as_deref_mut(),
        optional.techs.as_deref_mut(),
        optional.progression.as_deref_mut(),
        &mut core.telemetry_history,
        optional.scrubber.as_deref_mut(),
        &mut core.player_state,
        optional.slingshot.as_deref_mut(),
        optional.predictor.as_deref_mut(),
        optional.hr_diagram.as_deref_mut(),
        optional.lagrange_config.as_deref_mut(),
        optional.hz_config.as_deref_mut(),
        optional.audio_state.as_deref_mut(),
        &mut core.toast,
    ) {
        enforce_modal_exclusion_for_action(action, core, optional, campaign);
        return;
    }
    if handle_campaign_action(
        action,
        campaign.panel.as_deref_mut(),
        campaign.state.as_deref_mut(),
        campaign.start_events.as_mut(),
        optional.science.as_deref_mut(),
        &mut core.toast,
    ) {
        enforce_modal_exclusion_for_action(action, core, optional, campaign);
        return;
    }
    if handle_hazard_action(
        action,
        optional.hazards_panel.as_deref_mut(),
        optional.hazard_mgr.as_deref_mut(),
        sim.crisis_countermeasure_events.as_mut(),
        &sim.impactors_query,
        selected_query,
        &mut core.player_state,
        camera_query,
        &mut core.toast,
    ) {
        enforce_modal_exclusion_for_action(action, core, optional, campaign);
        return;
    }
    if probe_controls::handle_probe_flight_action(
        action,
        &core.player_state,
        selected_query,
        &mut sim.probes_query,
        &mut core.toast,
    ) {
        return;
    }
    if handle_selection_action(
        action,
        &mut core.player_state,
        camera_query,
        selected_query,
        sat_diff_query,
        &sim.config,
        &mut core.toast,
        &mut core.quick_bar_state,
    ) {
        return;
    }
    if handle_spawn_oort_swarm_action(action, selected_query, star_mass, commands, core) {
        return;
    }
    if handle_builder_action(
        action,
        &mut core.builder_state,
        &mut core.toast,
        star_mass,
        &mut core.player_state,
        camera_query,
        selected_query,
        commands,
    ) {
        enforce_modal_exclusion_for_action(action, core, optional, campaign);
        return;
    }
    if handle_scenario_action(
        action,
        &mut ser.scenario_events,
        &mut core.toast,
        quasi_star_query,
        commands,
        &mut core.player_state,
        camera_query,
    ) {
        core.hud_visibility.scenarios_is_open = false;
        core.hud_visibility.scenarios_minimized = true;
        return;
    }
    dispatch_world_editor_fallback(
        action,
        core,
        optional,
        camera_query,
        selected_query,
        sim,
        commands,
        sat_diff_query,
        star_mass,
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Delegates expansion directives and body-editor actions"
)]
fn dispatch_world_editor_fallback(
    action: &UiButtonAction,
    core: &mut UiCoreState,
    optional: &mut UiOptionalState,
    camera_query: &mut Query<&mut PanOrbitCamera>,
    selected_query: &mut SelectedWorldQuery,
    sim: &mut UiSimulationContext,
    commands: &mut Commands,
    sat_diff_query: &mut Query<
        (Option<&SatelliteOf>, Option<&mut InternalDifferentiation>),
        Without<PanOrbitCamera>,
    >,
    star_mass: f64,
) {
    if handle_shkadov_steering_action(
        action,
        &core.player_state,
        selected_query,
        &mut sim.shkadov_query,
        commands,
        &mut core.toast,
    ) {
        return;
    }
    if handle_expansion_directive_action(
        action,
        &core.player_state,
        selected_query,
        sim.expansion_policy.as_deref_mut(),
        commands,
        &mut core.toast,
    ) {
        return;
    }
    handle_body_editor_action(
        action,
        &mut core.player_state,
        selected_query,
        &mut sim.civ_query,
        sat_diff_query,
        camera_query,
        star_mass,
        commands,
        &mut core.toast,
        &mut sim.lhb_state,
        sim.theia_state.as_deref_mut(),
        sim.supernova_events.as_mut(),
        (
            optional.progression.as_deref(),
            optional.techs.as_deref(),
            optional.science.as_deref_mut(),
        ),
        sim.sim_time.elapsed_years,
    );
}

#[allow(
    clippy::type_complexity,
    reason = "Handles interactive Shkadov Stellar Engine mode, throttle, and heading steering on stars"
)]
fn handle_shkadov_steering_action(
    action: &UiButtonAction,
    player_state: &PlayerInteractionState,
    selected_query: &SelectedWorldQuery,
    shkadov_query: &mut Query<(
        Option<&mut crate::rendering::effects::megastructures::DysonSwarm>,
        Option<&mut crate::simulation::economy::ShkadovThruster>,
    )>,
    commands: &mut Commands,
    toast: &mut NotificationToast,
) -> bool {
    use crate::rendering::effects::megastructures::DysonSwarm;
    use crate::simulation::economy::{ShkadovThrustMode, ShkadovThruster};
    if !matches!(
        action,
        UiButtonAction::ShkadovCycleMode
            | UiButtonAction::ShkadovThrottleStep
            | UiButtonAction::ShkadovSteerHeading
    ) {
        return false;
    }
    let Some(target) = player_state.selected_entity else {
        toast.message = "⚠️ Select a star first to control its Shkadov Stellar Engine!".to_string();
        toast.timer = 3.5;
        return true;
    };
    let is_star = selected_query
        .get(target)
        .is_ok_and(|q| q.7.is_some() || q.6.body_type.is_star_or_remnant());
    if !is_star {
        toast.message = "⚠️ Shkadov Stellar Engines can only be mounted on stars!".to_string();
        toast.timer = 3.5;
        return true;
    }

    let mut next_thruster = shkadov_query
        .get(target)
        .ok()
        .and_then(|(_, opt_t)| opt_t.copied())
        .unwrap_or(ShkadovThruster {
            mode: ShkadovThrustMode::Hold,
            throttle: 0.5,
            ..Default::default()
        });
    let has_swarm = shkadov_query
        .get(target)
        .is_ok_and(|(opt_s, _)| opt_s.is_some_and(|s| s.completion_fraction >= 0.35));

    match action {
        UiButtonAction::ShkadovCycleMode => {
            next_thruster.mode = next_thruster.mode.next();
            if next_thruster.mode != ShkadovThrustMode::Hold && next_thruster.throttle <= 0.01 {
                next_thruster.throttle = 0.5;
            }
        }
        UiButtonAction::ShkadovThrottleStep => {
            let next_t = if next_thruster.throttle >= 0.95 {
                0.0
            } else {
                (next_thruster.throttle + 0.25).min(1.0)
            };
            next_thruster.throttle = next_t;
            if next_t > 0.0 && next_thruster.mode == ShkadovThrustMode::Hold {
                next_thruster.mode = ShkadovThrustMode::Prograde;
            }
        }
        UiButtonAction::ShkadovSteerHeading => {
            next_thruster.yaw_deg = (next_thruster.yaw_deg + 45.0).rem_euclid(360.0);
            next_thruster.mode = ShkadovThrustMode::CustomHeading;
            if next_thruster.throttle <= 0.01 {
                next_thruster.throttle = 0.5;
            }
        }
        _ => {}
    }

    if let Ok(mut cmd) = commands.get_entity(target) {
        if !has_swarm {
            cmd.try_insert(DysonSwarm {
                completion_fraction: 0.65,
                mirror_count: 65_000,
            });
        }
        cmd.try_insert(next_thruster);
    }
    toast.message = format!(
        "🌟 Shkadov Thruster: {} | Throttle {:.0}% | Heading {:.0}°",
        next_thruster.mode.label(),
        next_thruster.throttle * 100.0,
        next_thruster.yaw_deg,
    );
    toast.timer = 5.0;
    true
}

fn handle_expansion_directive_action(
    action: &UiButtonAction,
    player_state: &PlayerInteractionState,
    selected_query: &SelectedWorldQuery,
    opt_policy: Option<&mut crate::simulation::biology::CivilizationExpansionPolicy>,
    commands: &mut Commands,
    toast: &mut NotificationToast,
) -> bool {
    use crate::simulation::biology::{
        CivilizationExpansionPolicy, PlanetaryExpansionDirective, WorldExpansionDirective,
    };
    match action {
        UiButtonAction::CycleExpansionPolicy => {
            if let Some(p) = opt_policy {
                p.mode = p.mode.next();
                toast.message = format!(
                    "⚙️ Expansion Policy: {} (Strategy: {} | Archetype: {})",
                    p.mode.label(),
                    p.strategy.label(),
                    p.archetype.label()
                );
                toast.timer = 4.5;
            }
            true
        }
        UiButtonAction::CycleColonyArchetype => {
            if let Some(p) = opt_policy {
                p.archetype = p.archetype.next();
                toast.message = format!(
                    "🏛️ Colony Archetype: {} (Policy: {})",
                    p.archetype.label(),
                    p.mode.label()
                );
                toast.timer = 4.5;
            }
            true
        }
        UiButtonAction::CycleColonizationStrategy => {
            if let Some(p) = opt_policy {
                p.strategy = p.strategy.next();
                toast.message = format!(
                    "🏗️ Colonization Strategy: {} (Archetype: {})",
                    p.strategy.label(),
                    p.archetype.label()
                );
                toast.timer = 4.5;
            }
            true
        }
        UiButtonAction::DirectiveTerraformThenColonize => {
            let Some(target) = player_state.selected_entity else {
                toast.message = "⚠️ Select a solid planet or moon first!".to_string();
                toast.timer = 3.0;
                return true;
            };
            let p = opt_policy
                .as_deref()
                .copied()
                .unwrap_or_else(CivilizationExpansionPolicy::default);
            let target_name = selected_query
                .get(target)
                .map_or_else(|_| "Target".to_string(), |q| q.6.name.clone());
            if let Ok(mut cmd) = commands.get_entity(target) {
                cmd.try_insert(PlanetaryExpansionDirective {
                    directive: WorldExpansionDirective::TerraformThenColonize,
                    archetype: p.archetype,
                    strategy: p.strategy,
                    terraforming_progress: 0.0,
                    ark_dispatched: false,
                    terraformer_dispatched: true,
                });
            }
            commands.spawn(crate::simulation::probes::LaunchProbeRequest::terraformer(
                target,
            ));
            toast.message = format!(
                "🌱 Directive set on {target_name}: Terraform -> Colonize ({})! Terraformer Vanguard launched!",
                p.archetype.label()
            );
            toast.timer = 6.0;
            true
        }
        UiButtonAction::LaunchColonyArk => {
            let Some(target) = player_state.selected_entity else {
                toast.message = "⚠️ Select a destination planet or moon first!".to_string();
                toast.timer = 3.0;
                return true;
            };
            let p = opt_policy
                .as_deref()
                .copied()
                .unwrap_or_else(CivilizationExpansionPolicy::default);
            let target_name = selected_query
                .get(target)
                .map_or_else(|_| "Target".to_string(), |q| q.6.name.clone());
            if let Ok(mut cmd) = commands.get_entity(target) {
                cmd.try_insert(PlanetaryExpansionDirective {
                    directive: WorldExpansionDirective::PriorityColony,
                    archetype: p.archetype,
                    strategy: p.strategy,
                    terraforming_progress: 0.0,
                    ark_dispatched: true,
                    terraformer_dispatched: false,
                });
            }
            commands.spawn(crate::simulation::probes::LaunchProbeRequest::colony_ark(
                target,
            ));
            toast.message = format!(
                "🚀 Colony Ark launched to {target_name} ({} | {})!",
                p.archetype.label(),
                p.strategy.label()
            );
            toast.timer = 6.0;
            true
        }
        UiButtonAction::DirectiveProtectWorld => {
            let Some(target) = player_state.selected_entity else {
                toast.message = "⚠️ Select a world to protect first!".to_string();
                toast.timer = 3.0;
                return true;
            };
            let target_name = selected_query
                .get(target)
                .map_or_else(|_| "Target".to_string(), |q| q.6.name.clone());
            if let Ok(mut cmd) = commands.get_entity(target) {
                cmd.try_insert(PlanetaryExpansionDirective {
                    directive: WorldExpansionDirective::ProtectedReserve,
                    ..Default::default()
                });
            }
            toast.message = format!(
                "🛡️ {target_name} designated as Protected Reserve (no autonomous terraforming/colonization)."
            );
            toast.timer = 5.0;
            true
        }
        _ => false,
    }
}

fn handle_spawn_oort_swarm_action(
    action: &UiButtonAction,
    selected_query: &SelectedWorldQuery,
    star_mass: f64,
    commands: &mut Commands,
    core: &mut UiCoreState,
) -> bool {
    if *action != UiButtonAction::SpawnOortCloudSwarm {
        return false;
    }
    let mut s_pos = bevy::math::DVec3::ZERO;
    for (_, _, _, p, _, _, b, s, ..) in selected_query.iter() {
        if s.is_some() || b.body_type.is_star_or_remnant() {
            s_pos = p.0;
            break;
        }
    }
    let oort_config = crate::simulation::oort::OortCloudConfig::default();
    let mut rng = fastrand::Rng::new();
    crate::simulation::oort::spawn_oort_cloud_swarm(
        commands,
        &oort_config,
        if star_mass > 0.0 { star_mass } else { 1.0 },
        s_pos,
        48,
        &mut rng,
    );
    core.quick_bar_state.show_minor_bodies = true;
    core.quick_bar_state
        .expanded_belts
        .insert(crate::simulation::disk::belts::BeltZone::OortCloud);
    core.toast.message =
        "☄️ OORT CLOUD SWARM // Procedurally spawned 48 cometary bodies into Hills & Outer Oort reservoirs (200 - 25,000 AU)!"
            .to_string();
    core.toast.timer = 6.0;
    true
}

fn handle_cycle_particle_density(toast: &mut NotificationToast, sim: &mut UiSimulationContext) {
    sim.config.particle_density = sim.config.particle_density.cycle();
    sim.config.target_particle_count = sim.config.particle_density.particle_count() as usize;
    if let Some(ref mut swarm) = sim.swarm {
        crate::rendering::particle_swarm::reseed_particle_swarm(
            swarm,
            &sim.disk_params,
            &sim.config,
        );
        sim.config.active_particles = if sim.disk_params.disk_mass > 0.0 {
            swarm.count as u32
        } else {
            0
        };
    }
    toast.message = format!(
        "✨ Particle Swarm Density: {}",
        sim.config.particle_density.label()
    );
    toast.timer = 3.0;
}

fn play_ui_click_cue(
    commands: &mut Commands,
    audio_state: Option<&crate::game::audio::CosmicAudioState>,
    audio_handles: Option<&crate::game::audio::CosmicAudioHandles>,
    sfx_gain: f32,
) {
    if let (Some(state), Some(handles)) = (audio_state, audio_handles)
        && state.enabled
        && let Some(ref cue) = handles.ui_click_cue
    {
        let vol = (state.master_volume * sfx_gain * 0.25).clamp(0.0, 1.0);
        if vol > 1e-4 {
            commands.spawn((
                AudioPlayer::new(cue.clone()),
                PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(vol)),
            ));
        }
    }
}

fn handle_overlay_shortcuts(
    action: UiButtonAction,
    campaign: &mut UiCampaignParams,
    toast: &mut NotificationToast,
    sim: &mut UiSimulationContext,
) -> bool {
    match action {
        UiButtonAction::ToggleCommandPalette => {
            if let Some(ref mut palette) = campaign.command_palette {
                palette.toggle();
            }
            true
        }
        UiButtonAction::OpenTitleScreen => {
            if let Some(ref mut ts) = campaign.title_screen {
                ts.open();
            }
            true
        }
        UiButtonAction::CycleParticleDensity => {
            handle_cycle_particle_density(toast, sim);
            true
        }
        UiButtonAction::ClearEventLog | UiButtonAction::CycleEventLogFilter => {
            crate::game::ui::event_feed::handle_event_log_button_action(
                action,
                sim.event_log.as_deref_mut(),
                toast,
            )
        }
        _ => false,
    }
}

/// Updates hover/press button visuals and collects all HUD button actions triggered this frame.
fn collect_button_activations_and_update_visuals(
    widgets: &mut UiButtonWidgets,
    activated_buttons: &mut Option<ResMut<crate::game::ui::widgets::ActivatedHudButtons>>,
    mouse_buttons: Option<&ButtonInput<MouseButton>>,
    hud_visibility: &HudVisibilityState,
    commands: &mut Commands,
) -> Vec<(Entity, UiButtonAction)> {
    let mut actions_to_dispatch = Vec::new();

    for (ent, action, mut bg_color, mut border_color, opt_base, opt_hovered, pressed) in
        widgets.buttons.iter_mut()
    {
        let is_hovered = opt_hovered.is_some_and(bevy::picking::hover::Hovered::get);

        if pressed {
            bg_color.set_if_neq(BackgroundColor(Color::srgba(0.2, 0.5, 0.9, 0.95)));
            border_color.set_if_neq(BorderColor::all(Color::srgb(1.0, 1.0, 1.0)));
            if activated_buttons.is_none() {
                actions_to_dispatch.push((ent, *action));
            }
            continue;
        }

        let is_active_selectable = match action {
            UiButtonAction::SelectInspectorTab(tab) => *tab == hud_visibility.active_inspector_tab,
            UiButtonAction::SelectControlsTab(tab) => *tab == hud_visibility.active_controls_tab,
            _ => false,
        };
        if is_hovered || !is_active_selectable {
            handle_hover_interaction(
                is_hovered,
                action,
                &mut border_color,
                opt_base,
                &mut widgets.tooltip_query,
            );
        }

        if !is_hovered && !is_active_selectable {
            if let Some(base) = opt_base {
                bg_color.set_if_neq(BackgroundColor(base.bg));
                border_color.set_if_neq(BorderColor::all(base.border.with_alpha(0.88)));
            } else {
                border_color.set_if_neq(BorderColor::all(Color::srgba(0.3, 0.5, 0.8, 0.6)));
            }
        }
    }

    if let Some(activated) = activated_buttons.as_mut() {
        for ent in activated.0.drain(..) {
            if let Ok((_, action, ..)) = widgets.buttons.get(ent) {
                actions_to_dispatch.push((ent, *action));
            }
        }
        // Recover cleanly if a pointer release happened outside the button or after a fast click,
        // preventing a permanently stuck `Pressed` state from starving camera wheel zoom.
        if !mouse_buttons.is_some_and(|mb| mb.pressed(MouseButton::Left)) {
            for (ent, _, _, _, _, _, pressed) in widgets.buttons.iter() {
                if pressed {
                    commands.entity(ent).remove::<bevy::ui::Pressed>();
                }
            }
        }
    } else {
        for (ent, _) in &actions_to_dispatch {
            commands.entity(*ent).remove::<bevy::ui::Pressed>();
        }
    }

    actions_to_dispatch
}

/// Handles interactive clicks, tab navigation, and hover highlights on all on-screen HUD buttons.
pub fn handle_ui_button_interactions(
    mut widgets: UiButtonWidgets,
    mut activated_buttons: Option<ResMut<crate::game::ui::widgets::ActivatedHudButtons>>,
    mouse_buttons: Option<Res<ButtonInput<MouseButton>>>,
    mut core: UiCoreState,
    mut sim: UiSimulationContext,
    mut selected_query: SelectedWorldQuery,
    mut camera_query: Query<&mut PanOrbitCamera>,
    mut ser: UiSerializationWriters,
    mut commands: Commands,
    mut quasi_star_query: Query<&mut BlackHoleStarState>,
    mut sat_diff_query: Query<
        (Option<&SatelliteOf>, Option<&mut InternalDifferentiation>),
        Without<PanOrbitCamera>,
    >,
    mut optional: UiOptionalState,
    mut campaign: UiCampaignParams,
) {
    let mut actions_to_dispatch = collect_button_activations_and_update_visuals(
        &mut widgets,
        &mut activated_buttons,
        mouse_buttons.as_deref(),
        &core.hud_visibility,
        &mut commands,
    );

    if let Some(ref mut palette) = campaign.command_palette
        && let Some(action) = palette.pending_action.take()
    {
        actions_to_dispatch.push((Entity::PLACEHOLDER, action));
    }

    let dispatched_any = !actions_to_dispatch.is_empty();
    for (_ent, action) in actions_to_dispatch {
        if handle_overlay_shortcuts(action, &mut campaign, &mut core.toast, &mut sim)
            || crate::game::ui::user_settings_io::handle_display_and_mixer_settings(
                action,
                campaign.display_settings.as_deref_mut(),
                campaign.title_screen.as_deref_mut(),
                campaign.audio_mixer.as_deref_mut(),
                optional.audio_state.as_deref_mut(),
                &mut core.toast,
            )
            || crate::game::ui::photo_mode::handle_photo_mode_button_action(
                action,
                campaign.photo_mode.as_deref_mut(),
                &mut core.toast,
            )
            || crate::game::ui::onboarding::handle_onboarding_button_action(
                action,
                campaign.onboarding.as_deref_mut(),
                campaign.display_settings.as_deref_mut(),
                &mut core.toast,
            )
        {
            continue;
        }
        if science_drawers::handle_science_drawer_button_action(
            &action,
            &mut core,
            &mut optional,
            &mut ser,
            &mut campaign,
        ) {
            continue;
        }
        dispatch_pressed_button_action(
            &action,
            &mut core,
            &mut ser,
            &mut optional,
            &mut campaign,
            &mut camera_query,
            &mut selected_query,
            &mut sim,
            &mut commands,
            &mut quasi_star_query,
            &mut sat_diff_query,
        );
    }

    if dispatched_any {
        let sfx_gain = campaign
            .audio_mixer
            .as_deref()
            .map_or(1.0, |m| m.sfx_volume);
        play_ui_click_cue(
            &mut commands,
            optional.audio_state.as_deref(),
            optional.audio_handles.as_deref(),
            sfx_gain,
        );
    }
}
