//! Player interaction tools: gravitational impulse, tractor, mass injection, and live spawning.

pub mod body_tools;
pub mod hotkeys;
pub mod selection;

use bevy::math::DVec3;
use bevy::prelude::*;

pub use body_tools::*;
pub use hotkeys::*;
pub use selection::*;

use crate::rendering::camera::PanOrbitCamera;
use crate::simulation::components::{CentralStar, Mass, SimPosition, SimVelocity};
use crate::simulation::resources::*;

/// Event writers and focus detection for player tools.
#[derive(bevy::ecs::system::SystemParam)]
pub struct PlayerToolsEvents<'w> {
    pub scenario_events: MessageWriter<'w, crate::simulation::scenarios::LoadScenarioEvent>,
    pub save_events: Option<MessageWriter<'w, crate::simulation::serialization::SaveSystemEvent>>,
    pub load_events: Option<MessageWriter<'w, crate::simulation::serialization::LoadSystemEvent>>,
    pub glitch_events: Option<
        MessageWriter<'w, crate::simulation::neutron_stars::TriggerManualGlitchOrStarquakeEvent>,
    >,
    pub oort_events: Option<MessageWriter<'w, crate::simulation::oort::TriggerOortCloudSwarmEvent>>,
    pub supernova_events: Option<MessageWriter<'w, crate::simulation::components::SupernovaEvent>>,
    pub focus: Option<Res<'w, bevy::input_focus::InputFocus>>,
}

/// Optional floating drawer and overlay resources for `handle_player_tools`.
#[derive(bevy::ecs::system::SystemParam)]
pub struct PlayerToolPanels<'w> {
    pub scrubber: Option<ResMut<'w, crate::simulation::geology::types::TimelineScrubber>>,
    pub tech_tree: Option<ResMut<'w, crate::game::ui::types::TechTreePanelState>>,
    pub campaign: Option<ResMut<'w, crate::game::ui::types::CampaignPanelState>>,
    pub hazards: Option<ResMut<'w, crate::game::ui::hazards_panel::HazardsPanelState>>,
    pub hazard_mgr: Option<ResMut<'w, crate::simulation::events::CosmicEventManager>>,
    pub hr_diagram: Option<ResMut<'w, crate::game::ui::types::HrDiagramPanelState>>,
    pub lagrange: Option<ResMut<'w, crate::simulation::resources::LagrangeOverlayConfig>>,
    pub hz: Option<ResMut<'w, crate::simulation::resources::HabitableZoneConfig>>,
    pub trophies: Option<ResMut<'w, crate::game::ui::types::TrophiesPanelState>>,
    pub visibility: Option<ResMut<'w, crate::game::ui::types::HudVisibilityState>>,
    pub saves: Option<ResMut<'w, crate::game::ui::SavesPanelState>>,
    pub observatory: Option<ResMut<'w, crate::simulation::observatory::ObservatoryState>>,
    pub timeline: Option<ResMut<'w, crate::simulation::timeline::TimelineBranchTree>>,
    pub experiment_editor:
        Option<ResMut<'w, crate::simulation::experiments::ExperimentEditorState>>,
    pub galaxy_map: Option<ResMut<'w, crate::simulation::campaign::GalaxyCampaignMap>>,
}

/// Optional overlay & active-tool resources used to block hotkeys behind modals and disarm tools on `[Esc]`.
#[derive(bevy::ecs::system::SystemParam)]
pub struct ActiveOverlayAndToolParams<'w> {
    pub command_palette: Option<Res<'w, crate::game::ui::command_palette::CommandPaletteState>>,
    pub title_screen: Option<Res<'w, crate::game::ui::title_screen::TitleScreenState>>,
    pub surface_laser: Option<ResMut<'w, crate::simulation::terraforming::SurfaceLaserState>>,
    pub surface_painter_panel:
        Option<ResMut<'w, crate::game::ui::surface_painter_panel::SurfacePainterPanelState>>,
    pub slingshot: Option<ResMut<'w, crate::simulation::resources::SlingshotState>>,
    pub orbit_shaper: Option<ResMut<'w, crate::simulation::physics::OrbitShaperState>>,
    pub crash_viewer: Option<ResMut<'w, crate::game::ui::crash_viewer::CrashViewerPanelState>>,
    pub undo_history: Option<ResMut<'w, crate::simulation::undo_history::SandboxUndoHistory>>,
}

fn flush_pending_body_delete(
    pending_delete: &mut Option<Entity>,
    commands: &mut Commands,
    player_state: &mut PlayerInteractionState,
    camera_query: &mut Query<(&Transform, &mut PanOrbitCamera)>,
) {
    if let Some(ent) = pending_delete.take() {
        if let Ok(mut cmd) = commands.get_entity(ent) {
            cmd.try_despawn();
        }
        if player_state.selected_entity == Some(ent) {
            player_state.selected_entity = None;
        }
        for (_, mut cam) in camera_query.iter_mut() {
            if cam.target_entity == Some(ent) {
                cam.target_entity = None;
            }
        }
    }
}

fn try_handle_escape_tool_or_extra_modals(
    keyboard: &ButtonInput<KeyCode>,
    player_state: &mut PlayerInteractionState,
    builder_state: &mut crate::game::ui::PlanetBuilderState,
    panels: &mut PlayerToolPanels,
    overlay_tools: &mut ActiveOverlayAndToolParams,
    toast: &mut crate::game::ui::NotificationToast,
) -> bool {
    if !keyboard.just_pressed(KeyCode::Escape) {
        return false;
    }
    if let Some(exited) = crate::game::ui::active_tool_banner::disarm_active_sandbox_tool(
        overlay_tools.surface_laser.as_deref_mut(),
        overlay_tools.surface_painter_panel.as_deref_mut(),
        Some(player_state),
        overlay_tools.slingshot.as_deref_mut(),
        Some(builder_state),
        overlay_tools.orbit_shaper.as_deref_mut(),
    ) {
        toast.message = format!("✓ Exited {exited}");
        toast.timer = 2.0;
        return true;
    }
    if close_extra_modals(panels, overlay_tools.crash_viewer.as_deref_mut()) {
        toast.message = "✕ Closed Drawer / Modal Window [Esc]".to_string();
        toast.timer = 2.5;
        return true;
    }
    false
}

#[allow(
    clippy::too_many_arguments,
    reason = "Dispatches selected-body edits, delete deferral, Theia, and scenario hotkeys"
)]
fn dispatch_selected_body_and_system_hotkeys(
    commands: &mut Commands,
    keyboard: &ButtonInput<KeyCode>,
    star_mass: f64,
    star_pos: DVec3,
    star_vel: DVec3,
    is_star_selected: bool,
    config: &mut SimulationConfig,
    player_state: &mut PlayerInteractionState,
    lhb_state: &mut crate::game::phases::LateHeavyBombardmentState,
    theia_state: Option<&mut crate::simulation::accretion::TheiaImpactState>,
    events: &mut PlayerToolsEvents,
    undo_history: Option<&mut crate::simulation::undo_history::SandboxUndoHistory>,
    camera_query: &mut Query<(&Transform, &mut PanOrbitCamera)>,
    scenario_state: Option<&crate::simulation::scenarios::ActiveScenarioState>,
    selected_query: &mut SelectedBodyQuery,
    pending_delete: &mut Option<Entity>,
    toast: &mut crate::game::ui::NotificationToast,
) {
    handle_unselected_star_ignition_hotkey(
        commands,
        keyboard,
        selected_query,
        is_star_selected,
        toast,
    );

    if !is_star_selected
        && let Some(sel) = player_state.selected_entity
        && (keyboard.just_pressed(KeyCode::Delete) || keyboard.just_pressed(KeyCode::Backspace))
        && let Some(undo) = undo_history
    {
        undo.request_system_checkpoint("Delete Body");
        *pending_delete = Some(sel);
        return;
    }

    let prev_selected = player_state.selected_entity;
    handle_selected_body_tools_with_events(
        commands,
        keyboard,
        star_mass,
        star_pos,
        star_vel,
        player_state,
        selected_query,
        toast,
        events.supernova_events.as_mut(),
    );
    if !is_star_selected
        && let Some(deleted_ent) = prev_selected
        && player_state.selected_entity.is_none()
        && (keyboard.just_pressed(KeyCode::Delete) || keyboard.just_pressed(KeyCode::Backspace))
    {
        for (_, mut cam) in camera_query.iter_mut() {
            if cam.target_entity == Some(deleted_ent) {
                cam.target_entity = None;
            }
        }
    }

    handle_theia_hotkey(keyboard, theia_state, toast);

    handle_scenario_and_system_hotkeys(
        keyboard,
        config,
        lhb_state,
        &mut events.scenario_events,
        events.save_events.as_mut(),
        events.load_events.as_mut(),
        events.glitch_events.as_mut(),
        events.oort_events.as_mut(),
        toast,
        scenario_state,
    );
}

fn primary_star_and_selection_flags(
    selected_query: &SelectedBodyQuery,
    selected_entity: Option<Entity>,
) -> (DVec3, DVec3, bool) {
    let (star_pos, star_vel) = selected_query
        .iter()
        .find(|(_, _, _, _, _, _, _, body, _, _, _, _, opt_star, _, _)| {
            opt_star.is_some() || body.body_type.is_star_or_remnant()
        })
        .map_or((DVec3::ZERO, DVec3::ZERO), |(_, _, _, _, p, v, ..)| {
            (p.0, v.0)
        });
    let is_star_selected = selected_entity.is_some_and(|e| {
        selected_query
            .get(e)
            .is_ok_and(|(_, _, _, _, _, _, _, b, _, _, _, _, s, _, _)| {
                s.is_some() || b.body_type.is_star_or_remnant()
            })
    });
    (star_pos, star_vel, is_star_selected)
}

/// Handles player tool activation and direct live editing of celestial bodies.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "bevy ECS query is complex"
)]
pub fn handle_player_tools(
    mut commands: Commands,
    keyboard: Res<ButtonInput<KeyCode>>,
    disk_params: Res<DiskParameters>,
    (mut config, mut player_state): (ResMut<SimulationConfig>, ResMut<PlayerInteractionState>),
    mut lhb_state: ResMut<crate::game::phases::LateHeavyBombardmentState>,
    mut theia_state: Option<ResMut<crate::simulation::accretion::TheiaImpactState>>,
    mut events: PlayerToolsEvents,
    mut builder_state: ResMut<crate::game::ui::PlanetBuilderState>,
    mut telemetry_state: ResMut<crate::game::ui::TelemetryPanelState>,
    (mut panels, mut overlay_tools): (PlayerToolPanels, ActiveOverlayAndToolParams),
    mut toast: ResMut<crate::game::ui::NotificationToast>,
    mut camera_query: Query<(&Transform, &mut PanOrbitCamera)>,
    mut opt_predictor: Option<ResMut<crate::simulation::predictor::TrajectoryPredictorState>>,
    scenario_state: Option<Res<crate::simulation::scenarios::ActiveScenarioState>>,
    (mut selected_query, mut pending_delete): (SelectedBodyQuery, Local<Option<Entity>>),
    (editable_query, opt_origin, probes_nav_query): (
        Query<(), With<bevy::text::EditableText>>,
        Option<Res<crate::rendering::origin::RenderOrigin>>,
        ProbeNavQuery,
    ),
) {
    flush_pending_body_delete(
        &mut pending_delete,
        &mut commands,
        &mut player_state,
        &mut camera_query,
    );
    if keyboard.get_just_pressed().len() == 0 {
        return;
    }
    if crate::game::ui::widgets::is_text_input_focused(events.focus.as_deref(), &editable_query) {
        return;
    }
    if overlay_tools
        .command_palette
        .as_deref()
        .is_some_and(|p| p.is_open)
        || overlay_tools
            .title_screen
            .as_deref()
            .is_some_and(|t| t.visible)
    {
        return;
    }
    if try_handle_escape_tool_or_extra_modals(
        &keyboard,
        &mut player_state,
        &mut builder_state,
        &mut panels,
        &mut overlay_tools,
        &mut toast,
    ) {
        return;
    }

    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let prev_tractor = player_state.tractor_position;

    let star_mass = disk_params.central_star_mass;
    let (star_pos, star_vel, is_star_selected) =
        primary_star_and_selection_flags(&selected_query, player_state.selected_entity);

    if handle_timeline_panel_hotkeys(
        &keyboard,
        &camera_query,
        &mut builder_state,
        &mut telemetry_state,
        &mut panels,
        &mut toast,
    ) {
        return;
    }

    handle_viewport_and_tool_hotkeys(
        &keyboard,
        &mut config,
        &mut player_state,
        &mut builder_state,
        &mut telemetry_state,
        panels.scrubber.as_deref_mut(),
        panels.tech_tree.as_deref_mut(),
        panels.campaign.as_deref_mut(),
        panels.hazards.as_deref_mut(),
        panels.hazard_mgr.as_deref_mut(),
        panels.hr_diagram.as_deref_mut(),
        panels.lagrange.as_deref_mut(),
        panels.hz.as_deref_mut(),
        &mut toast,
        &mut camera_query,
        opt_predictor.as_deref_mut(),
        is_star_selected,
        panels.trophies.as_deref_mut(),
        panels.visibility.as_deref_mut(),
        panels.saves.as_deref_mut(),
        panels.observatory.as_deref_mut(),
    );
    if prev_tractor.is_none()
        && let Some(tp) = player_state.tractor_position
    {
        player_state.tractor_position = Some(origin.to_sim(tp.as_vec3()));
    }

    handle_tab_selection(
        &keyboard,
        &config,
        &mut player_state,
        &mut toast,
        &mut camera_query,
        &selected_query,
        &probes_nav_query,
    );

    dispatch_selected_body_and_system_hotkeys(
        &mut commands,
        &keyboard,
        star_mass,
        star_pos,
        star_vel,
        is_star_selected,
        &mut config,
        &mut player_state,
        &mut lhb_state,
        theia_state.as_deref_mut(),
        &mut events,
        overlay_tools.undo_history.as_deref_mut(),
        &mut camera_query,
        scenario_state.as_deref(),
        &mut selected_query,
        &mut pending_delete,
        &mut toast,
    );
}

fn close_extra_modals(
    panels: &mut PlayerToolPanels,
    crash_viewer: Option<&mut crate::game::ui::crash_viewer::CrashViewerPanelState>,
) -> bool {
    let mut closed = false;
    if let Some(ref mut tl) = panels.timeline
        && tl.is_open
    {
        tl.is_open = false;
        closed = true;
    }
    if let Some(ref mut exp) = panels.experiment_editor
        && exp.is_open
    {
        exp.is_open = false;
        closed = true;
    }
    if let Some(ref mut gm) = panels.galaxy_map
        && gm.is_open
    {
        gm.is_open = false;
        closed = true;
    }
    if let Some(cv) = crash_viewer
        && cv.is_open
    {
        cv.is_open = false;
        closed = true;
    }
    closed
}

/// Computes the 3D simulation-space spawn coordinate for a Builder Click-in-3D placement ray.
///
/// Intersects the cursor ray with the horizontal orbital plane passing through the camera's
/// current focus (`focus_au.y`), so zoomed-in clicks around inclined planets/moons land in the
/// target body's orbital plane rather than failing against a distant `star_pos.y` plane.
/// If the ray points away from or nearly parallel to that horizontal plane (e.g. edge-on or
/// above-horizon clicks), gracefully falls back to the camera-facing plane passing through
/// `focus_au` so every 3D viewport click places the body right where the user aimed.
#[must_use]
pub fn compute_builder_click_spawn_point(
    ray: Ray3d,
    camera_forward: Vec3,
    focus_au: DVec3,
    origin: crate::rendering::origin::RenderOrigin,
) -> Option<DVec3> {
    let focus_render = origin.to_render(focus_au);
    let focus_dist = (focus_render - ray.origin).length().max(1e-4);
    let max_plane_t = (focus_dist * 12.0).max(5.0);

    // 1. Primary: intersect horizontal orbital plane at the camera focus's Y height
    if ray.direction.y.abs() > 1e-4 {
        let t_plane = (focus_render.y - ray.origin.y) / ray.direction.y;
        if t_plane > 0.0 && t_plane <= max_plane_t {
            let hit = ray.origin + *ray.direction * t_plane;
            let hit_sim = origin.to_sim(hit);
            return Some(DVec3::new(hit_sim.x, focus_au.y, hit_sim.z));
        }
    }

    // 2. Fallback: intersect camera-facing plane passing through `focus_render`
    let denom = ray.direction.dot(camera_forward);
    if denom.abs() > 1e-5 {
        let t_cam = (focus_render - ray.origin).dot(camera_forward) / denom;
        if t_cam > 0.0 {
            let hit = ray.origin + *ray.direction * t_cam;
            return Some(origin.to_sim(hit));
        }
    }

    None
}

/// System that handles direct 3D plane click-to-place spawning when builder click mode is active.
#[allow(
    clippy::too_many_arguments,
    reason = "Coordinates raycasting, undo checkpoint deferral, and body spawning"
)]
pub fn handle_planet_builder_click_spawn(
    mut commands: Commands,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    window_query: Query<&Window>,
    camera_query: Query<(&Camera, &GlobalTransform), With<PanOrbitCamera>>,
    mut pan_orbit_query: Query<&mut PanOrbitCamera>,
    mut builder_state: ResMut<crate::game::ui::PlanetBuilderState>,
    disk_params: Res<DiskParameters>,
    star_query: Query<(&SimPosition, &SimVelocity, &Mass), With<CentralStar>>,
    mut player_state: ResMut<PlayerInteractionState>,
    mut toast: ResMut<crate::game::ui::NotificationToast>,
    ui_interaction_query: crate::rendering::camera_picking::UiInteractionStateQuery,
    ui_nodes_query: crate::rendering::camera_picking::UiPickingNodesQuery,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
    mut undo_history: Option<ResMut<crate::simulation::undo_history::SandboxUndoHistory>>,
    mut pending_spawn: Local<Option<(DVec3, f64, DVec3, DVec3)>>,
) {
    if let Some((spawn_coords, eff_star_mass, star_pos, star_vel)) = pending_spawn.take() {
        crate::game::ui::spawn_custom_builder_world_relative(
            &mut commands,
            &builder_state,
            eff_star_mass,
            star_pos,
            star_vel,
            Some(spawn_coords),
            &mut player_state,
            &mut pan_orbit_query,
            &mut toast,
        );
        builder_state.click_to_spawn_mode = false;
        return;
    }

    if !builder_state.is_open || !builder_state.click_to_spawn_mode {
        return;
    }

    let Ok(window) = window_query.single() else {
        return;
    };
    let Some(cursor_pos) = window.cursor_position() else {
        return;
    };

    if crate::rendering::camera_picking::is_cursor_over_active_ui(
        window,
        cursor_pos,
        &ui_interaction_query,
        &ui_nodes_query,
        None,
    ) {
        return;
    }

    if mouse_buttons.just_pressed(MouseButton::Left) {
        let Ok((camera, camera_transform)) = camera_query.single() else {
            return;
        };

        let origin = opt_origin.as_deref().copied().unwrap_or_default();
        if let Ok(ray) = camera.viewport_to_world(camera_transform, cursor_pos) {
            let (star_pos, star_vel, eff_star_mass) = star_query.iter().next().map_or(
                (DVec3::ZERO, DVec3::ZERO, disk_params.central_star_mass),
                |(p, v, m)| (p.0, v.0, m.0),
            );
            let focus_au = pan_orbit_query
                .iter()
                .next()
                .map_or(star_pos, |cam| cam.focus_au);
            let cam_forward = camera_transform.forward().as_vec3();

            if let Some(spawn_coords) =
                compute_builder_click_spawn_point(ray, cam_forward, focus_au, origin)
            {
                if let Some(ref mut undo) = undo_history {
                    undo.request_system_checkpoint("Planet Builder Spawn");
                    // Defer spawn 1 frame so capture_sandbox_undo_checkpoint_system captures
                    // the exact pre-spawn state before deferred commands flush.
                    *pending_spawn = Some((spawn_coords, eff_star_mass, star_pos, star_vel));
                    return;
                }
                crate::game::ui::spawn_custom_builder_world_relative(
                    &mut commands,
                    &builder_state,
                    eff_star_mass,
                    star_pos,
                    star_vel,
                    Some(spawn_coords),
                    &mut player_state,
                    &mut pan_orbit_query,
                    &mut toast,
                );
                // Exit click-to-spawn mode after placement
                builder_state.click_to_spawn_mode = false;
            }
        }
    }
}

fn handle_timeline_panel_hotkeys(
    keyboard: &ButtonInput<KeyCode>,
    camera_query: &Query<(&Transform, &mut PanOrbitCamera)>,
    builder_state: &mut crate::game::ui::PlanetBuilderState,
    telemetry_state: &mut crate::game::ui::TelemetryPanelState,
    panels: &mut PlayerToolPanels,
    toast: &mut crate::game::ui::NotificationToast,
) -> bool {
    let is_shift = keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
    if is_shift
        && keyboard.just_pressed(KeyCode::KeyY)
        && let Some(ref mut tl) = panels.timeline
    {
        tl.is_open = !tl.is_open;
        if tl.is_open {
            let mut states = crate::game::ui::ModalPanelStates {
                builder: Some(builder_state),
                telemetry: Some(telemetry_state),
                trophies: panels.trophies.as_deref_mut(),
                tech_tree: panels.tech_tree.as_deref_mut(),
                campaign: panels.campaign.as_deref_mut(),
                hazards: panels.hazards.as_deref_mut(),
                scrubber: panels.scrubber.as_deref_mut(),
                hr_diagram: panels.hr_diagram.as_deref_mut(),
                visibility: panels.visibility.as_deref_mut(),
                saves: panels.saves.as_deref_mut(),
                observatory: panels.observatory.as_deref_mut(),
                timeline: Some(tl),
                experiment_editor: panels.experiment_editor.as_deref_mut(),
                galaxy_map: panels.galaxy_map.as_deref_mut(),
                crash_viewer: None,
            };
            states.close_conflicting_modals(crate::game::ui::ActiveModalKind::TimelineBranches);
        }
        toast.message = if tl.is_open {
            "🌳 Timeline Branches, Rewind & Causal History Opened [Shift-Y]".to_string()
        } else {
            "🌳 Timeline Drawer Closed [Shift-Y]".to_string()
        };
        toast.timer = 2.5;
        return true;
    }

    if is_shift
        && keyboard.just_pressed(KeyCode::KeyG)
        && let Some(ref mut exp) = panels.experiment_editor
    {
        exp.is_open = !exp.is_open;
        if exp.is_open {
            let mut states = crate::game::ui::ModalPanelStates {
                builder: Some(builder_state),
                telemetry: Some(telemetry_state),
                trophies: panels.trophies.as_deref_mut(),
                tech_tree: panels.tech_tree.as_deref_mut(),
                campaign: panels.campaign.as_deref_mut(),
                hazards: panels.hazards.as_deref_mut(),
                scrubber: panels.scrubber.as_deref_mut(),
                hr_diagram: panels.hr_diagram.as_deref_mut(),
                visibility: panels.visibility.as_deref_mut(),
                saves: panels.saves.as_deref_mut(),
                observatory: panels.observatory.as_deref_mut(),
                timeline: panels.timeline.as_deref_mut(),
                experiment_editor: Some(exp),
                galaxy_map: panels.galaxy_map.as_deref_mut(),
                crash_viewer: None,
            };
            states.close_conflicting_modals(crate::game::ui::ActiveModalKind::ExperimentEditor);
        }
        toast.message = if exp.is_open {
            "🧪 Scenario & Experiment Lab Opened [Shift-G]".to_string()
        } else {
            "🧪 Experiment Lab Closed [Shift-G]".to_string()
        };
        toast.timer = 2.5;
        return true;
    }

    if is_shift
        && keyboard.just_pressed(KeyCode::KeyJ)
        && let Some(ref mut gm) = panels.galaxy_map
    {
        gm.is_open = !gm.is_open;
        if gm.is_open {
            let mut states = crate::game::ui::ModalPanelStates {
                builder: Some(builder_state),
                telemetry: Some(telemetry_state),
                trophies: panels.trophies.as_deref_mut(),
                tech_tree: panels.tech_tree.as_deref_mut(),
                campaign: panels.campaign.as_deref_mut(),
                hazards: panels.hazards.as_deref_mut(),
                scrubber: panels.scrubber.as_deref_mut(),
                hr_diagram: panels.hr_diagram.as_deref_mut(),
                visibility: panels.visibility.as_deref_mut(),
                saves: panels.saves.as_deref_mut(),
                observatory: panels.observatory.as_deref_mut(),
                timeline: panels.timeline.as_deref_mut(),
                experiment_editor: panels.experiment_editor.as_deref_mut(),
                galaxy_map: Some(gm),
                crash_viewer: None,
            };
            states.close_conflicting_modals(crate::game::ui::ActiveModalKind::CampaignMap);
        }
        toast.message = if gm.is_open {
            "🌌 Star-Hopping Campaign Map Opened [Shift-J]".to_string()
        } else {
            "🌌 Star-Hopping Campaign Map Closed [Shift-J]".to_string()
        };
        toast.timer = 2.5;
        return true;
    }

    if keyboard.just_pressed(KeyCode::Escape) {
        let surface_active = camera_query.iter().any(|(_, c)| c.surface_horizon_mode);
        let cinema_active = panels
            .visibility
            .as_deref()
            .is_some_and(|v| v.is_full_screen_clean);
        if !surface_active && !cinema_active {
            if let Some(ref mut tl) = panels.timeline
                && tl.is_open
            {
                tl.is_open = false;
                toast.message = "✕ Closed Drawer / Modal Window [Esc]".to_string();
                toast.timer = 2.5;
                return true;
            }
            if let Some(ref mut exp) = panels.experiment_editor
                && exp.is_open
            {
                exp.is_open = false;
                toast.message = "✕ Closed Drawer / Modal Window [Esc]".to_string();
                toast.timer = 2.5;
                return true;
            }
            if let Some(ref mut gm) = panels.galaxy_map
                && gm.is_open
            {
                gm.is_open = false;
                toast.message = "✕ Closed Drawer / Modal Window [Esc]".to_string();
                toast.timer = 2.5;
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_builder_click_spawn_works_for_inclined_planet_focus() {
        // Mars on an inclined orbit at y = -0.04 AU; render origin centered on Mars
        let mars_pos = DVec3::new(1.52, -0.04, 0.20);
        let origin = crate::rendering::origin::RenderOrigin(mars_pos);
        // Camera hovering slightly above Mars looking down-forward toward Mars
        let ray = Ray3d::new(
            Vec3::new(0.0, 0.002, 0.005),
            Dir3::new(Vec3::new(0.15, -0.35, -0.92).normalize()).unwrap(),
        );
        let cam_fwd = Vec3::new(0.0, -0.35, -0.94).normalize();

        let hit = compute_builder_click_spawn_point(ray, cam_fwd, mars_pos, origin)
            .expect("Click near an inclined planet must intersect the planet's orbital plane");
        assert!(
            (hit.y - mars_pos.y).abs() < 1e-6,
            "Spawned body must lie in Mars's orbital plane (y={}), got {}",
            mars_pos.y,
            hit.y
        );
        assert!(
            (hit - mars_pos).length() < 0.02,
            "Spawned body must appear near Mars where the user clicked, got dist {}",
            (hit - mars_pos).length()
        );
    }

    #[test]
    fn test_builder_click_spawn_falls_back_when_clicking_above_horizon() {
        let mars_pos = DVec3::new(1.52, 0.0, 0.0);
        let origin = crate::rendering::origin::RenderOrigin(mars_pos);
        // Camera slightly above Mars clicking slightly upward (above horizon -> horizontal plane t < 0)
        let ray = Ray3d::new(
            Vec3::new(0.0, 0.001, 0.005),
            Dir3::new(Vec3::new(0.20, 0.12, -0.97).normalize()).unwrap(),
        );
        let cam_fwd = Vec3::new(0.0, 0.0, -1.0);

        let hit = compute_builder_click_spawn_point(ray, cam_fwd, mars_pos, origin)
            .expect("Above-horizon click must fall back cleanly to camera-facing focus plane");
        assert!(
            (hit - mars_pos).length() < 0.02,
            "Fallback spawn must stay near the focused planet depth, got dist {}",
            (hit - mars_pos).length()
        );
    }
}
