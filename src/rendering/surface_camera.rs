//! Phase 9B: First-Person Rover & Planetary Surface Horizon Camera Mode.
//!
//! Anchors the 3D camera directly to a landed `SpaceProbe` rover (or any selected
//! planet/moon surface) in its local rotating planetographic tangent frame
//! `(East, Zenith-Up, North/Heading)`, allowing the player to look up at the
//! Rayleigh/Mie scattered alien sky, planetary rings, moons, and parent stars,
//! drive across the spherical surface with `WASD`, and observe 3D procedural
//! alien flora, civilization biodomes, and geological formations on the horizon.

use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::input::mouse::{MouseMotion, MouseScrollUnit, MouseWheel};
use bevy::math::{DQuat, DVec3};
use bevy::pbr::{AtmosphereSettings, ContactShadows};
use bevy::prelude::*;
use bevy_light::atmosphere::Atmosphere;

use crate::game::ui::NotificationToast;
use crate::rendering::camera::PanOrbitCamera;
use crate::rendering::materials::PlanetMaterial;
use crate::rendering::origin::RenderOrigin;
use crate::rendering::surface_terrain::{
    cleanup_surface_horizon_effects, sync_surface_horizon_atmosphere_and_shadows,
};
use crate::simulation::components::celestial::SpinState;
use crate::simulation::components::{
    BiosphereState, BodyType, CelestialBody, Composition, Mass, Radius, SimPosition, Temperature,
};
use crate::simulation::probes::navigation::compute_planet_spin_frame;
use crate::simulation::probes::{FlightComputer, ProbeStatus, ProbeType, SpaceProbe};
use crate::simulation::resources::{PlayerInteractionState, SimTime, SimulationConfig};
use crate::utils::constants::AU_TO_KM;

pub use crate::rendering::surface_terrain::{
    compute_surface_horizon_camera_pose, compute_surface_tangent_basis,
};

/// Toggles First-Person Surface / Rover Horizon Camera mode on the selected entity
/// (or automatically locks onto a landed Rover / planet if a star is selected).
pub fn toggle_surface_horizon_mode(
    cam: &mut PanOrbitCamera,
    selected_entity: Option<Entity>,
    toast: &mut NotificationToast,
) {
    cam.surface_horizon_mode = !cam.surface_horizon_mode;
    if cam.surface_horizon_mode {
        if let Some(target) = selected_entity.or(cam.target_entity) {
            cam.target_entity = Some(target);
        }
        cam.surface_elevation = 0.12;
        if cam.surface_altitude_scale <= 0.001 {
            cam.surface_altitude_scale = 0.022;
        }
        cam.entry_transition_progress = 0.0;
        cam.surface_entry_start_offset = Vec3::ZERO;
        toast.message =
            "🎥 SURFACE HORIZON CAM ACTIVE [Shift-V] // WASD: Drive | R-Drag: Look 360° | Scroll: Altitude | Esc/F: Orbital View"
                .to_string();
        toast.timer = 5.0;
    } else {
        cam.entry_transition_progress = 1.0;
        toast.message = "🛰️ Returned to 3D Orbital Camera View".to_string();
        toast.timer = 3.0;
    }
}

/// Converts planetographic `(lat_rad, lon_rad)` to a unit vector in the planet's unspun frame.
pub fn lat_lon_to_unspun_normal(lat_rad: f32, lon_rad: f32) -> Vec3 {
    let (sin_lat, cos_lat) = lat_rad.sin_cos();
    let (sin_lon, cos_lon) = lon_rad.sin_cos();
    Vec3::new(cos_lat * cos_lon, sin_lat, cos_lat * sin_lon).normalize_or_zero()
}

/// Steps keyboard driving (`WASD`) and mouse look/altitude controls while in Surface Horizon Mode.
pub fn step_surface_horizon_controls(
    keyboard_input: &ButtonInput<KeyCode>,
    delta_yaw: f32,
    delta_pitch: f32,
    scroll: f32,
    camera: &mut PanOrbitCamera,
) -> (f32, f32) {
    camera.surface_azimuth += delta_yaw * 1.35;
    camera.surface_elevation = (camera.surface_elevation - delta_pitch * 1.25).clamp(-0.52, 1.48);

    if scroll.abs() > 0.0 {
        let zoom_factor = (-scroll * 0.08).exp();
        camera.surface_altitude_scale =
            (camera.surface_altitude_scale * zoom_factor).clamp(0.004, 0.22);
    }

    let no_shift = !keyboard_input.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let axis_step =
        |pos_k: KeyCode, arr_pos: KeyCode, neg_k: KeyCode, arr_neg: KeyCode, step: f32| {
            let pos =
                (no_shift && keyboard_input.pressed(pos_k)) || keyboard_input.pressed(arr_pos);
            let neg =
                (no_shift && keyboard_input.pressed(neg_k)) || keyboard_input.pressed(arr_neg);
            (if pos { step } else { 0.0 }) - (if neg { step } else { 0.0 })
        };
    let forward_drive = axis_step(
        KeyCode::KeyW,
        KeyCode::ArrowUp,
        KeyCode::KeyS,
        KeyCode::ArrowDown,
        0.012,
    );
    let turn_drive = axis_step(
        KeyCode::KeyD,
        KeyCode::ArrowRight,
        KeyCode::KeyA,
        KeyCode::ArrowLeft,
        0.025,
    );
    camera.surface_azimuth += turn_drive;

    // Update virtual explorer lat/lon when standing directly on a planet/moon
    if forward_drive.abs() > 0.0 {
        let look_heading = camera.surface_azimuth;
        camera.surface_lat_lon.x =
            (camera.surface_lat_lon.x + forward_drive * look_heading.cos()).clamp(-1.35, 1.35);
        let cos_lat = camera.surface_lat_lon.x.cos().max(0.25);
        camera.surface_lat_lon.y -= (forward_drive * look_heading.sin()) / cos_lat;
    }

    (forward_drive, turn_drive)
}

/// Applies manual rover geodesic driving when mounted on a landed `SpaceProbe`.
pub fn apply_manual_rover_drive(
    probe: &mut SpaceProbe,
    forward_drive: f32,
    turn_drive: f32,
    physical_rad_au: f64,
) {
    if probe.status != ProbeStatus::Landed
        || (forward_drive.abs() < 1e-6 && turn_drive.abs() < 1e-6)
    {
        return;
    }
    let unspun = probe
        .landed_unspun_pos
        .unwrap_or(DVec3::Y)
        .normalize_or_zero();
    let ref_axis = if unspun.y.abs() < 0.9 {
        DVec3::Y
    } else {
        DVec3::X
    };
    let mut heading = probe
        .rover_heading_unspun
        .unwrap_or_else(|| unspun.cross(ref_axis).normalize_or_zero());

    if turn_drive.abs() > 1e-6 {
        heading = (DQuat::from_axis_angle(unspun, f64::from(-turn_drive)) * heading)
            .reject_from(unspun)
            .normalize_or_zero();
        probe.rover_heading_unspun = Some(heading);
    }

    if forward_drive.abs() > 1e-6 {
        let axis = unspun.cross(heading).normalize_or_zero();
        if axis.length_squared() > 0.5 {
            let step_rot = DQuat::from_axis_angle(axis, f64::from(forward_drive));
            let new_unspun = (step_rot * unspun).normalize_or_zero();
            let new_heading = (step_rot * heading)
                .reject_from(new_unspun)
                .normalize_or_zero();
            probe.landed_unspun_pos = Some(new_unspun);
            probe.rover_heading_unspun = Some(new_heading);

            let planet_rad_km = (physical_rad_au * AU_TO_KM).max(150.0);
            probe.distance_driven_km += f64::from(forward_drive.abs()) * planet_rad_km;

            if probe
                .traverse_trail_unspun
                .last()
                .is_none_or(|last| last.angle_between(new_unspun) >= 0.035)
            {
                if probe.traverse_trail_unspun.len() >= 24 {
                    probe.traverse_trail_unspun.remove(0);
                }
                probe.traverse_trail_unspun.push(new_unspun);
            }
        }
    }
}

type SurfaceWorldQueryItem<'a> = (
    Entity,
    &'a SimPosition,
    &'a Radius,
    &'a Mass,
    &'a Temperature,
    &'a Composition,
    &'a CelestialBody,
    Option<&'a SpinState>,
    Option<&'a BiosphereState>,
    Option<&'a Transform>,
    Option<&'a MeshMaterial3d<PlanetMaterial>>,
);

/// Resolves the exact `(spin_dir, spin_angle, spin_axis_vec4)` of a host world, reading directly
/// from its active `PlanetMaterial` uniform when available so the surface camera is 100% phase-locked
/// with `planet.wesl` and `atmosphere.wesl`, or falling back to `compute_planet_spin_frame` in headless tests.
pub fn resolve_host_planet_spin_state(
    opt_spin: Option<&SpinState>,
    elapsed_years: f64,
    opt_mat_handle: Option<&MeshMaterial3d<PlanetMaterial>>,
    opt_materials: Option<&Assets<PlanetMaterial>>,
) -> (DVec3, f64, Vec4) {
    let (fallback_dir, fallback_angle) = compute_planet_spin_frame(opt_spin, elapsed_years);
    if let Some(mat) = opt_mat_handle
        .zip(opt_materials)
        .and_then(|(h, mats)| mats.get(&h.0))
    {
        let u = &mat.extension.uniforms;
        let axis_v3 = u.spin_axis.xyz();
        let spin_dir = if axis_v3.length_squared() > 0.01 {
            axis_v3.normalize().as_dvec3()
        } else {
            fallback_dir
        };
        return (spin_dir, f64::from(u.spin_angle), u.spin_axis);
    }
    let axis_v4 = Vec4::new(
        fallback_dir.x as f32,
        fallback_dir.y as f32,
        fallback_dir.z as f32,
        0.0,
    );
    (fallback_dir, fallback_angle, axis_v4)
}

/// Maps `(unspun_norm, heading_unspun)` to world-space `(world_up, world_heading)`:
/// - When mounted on a landed Rover (`is_rover == true`), rotates in the rover's `spin_dir` frame.
/// - When standing directly on a planet/moon (`is_rover == false`), maps from `p_surf` body coordinates
///   via `p_surf_to_world_normal`, matching `planet.wesl::get_spun_p_surf` 1:1 and keeping local north
///   aligned with the planet's true 3D rotational pole (`spin_dir`) without precession wobble.
#[inline]
pub fn resolve_surface_world_up_and_heading(
    unspun_norm: Vec3,
    heading_unspun: Vec3,
    spin_dir: DVec3,
    spin_angle: f64,
    spin_axis_v4: Vec4,
    is_rover: bool,
) -> (Vec3, Vec3) {
    if is_rover {
        let spin_rot = Quat::from_axis_angle(spin_dir.as_vec3(), spin_angle as f32);
        (
            (spin_rot * unspun_norm).normalize_or_zero(),
            (spin_rot * heading_unspun).normalize_or_zero(),
        )
    } else {
        let ang = spin_angle as f32;
        (
            crate::rendering::effects::impact_debris::p_surf_to_world_normal(
                unspun_norm,
                spin_axis_v4,
                ang,
            ),
            crate::rendering::effects::impact_debris::p_surf_to_world_normal(
                heading_unspun,
                spin_axis_v4,
                ang,
            ),
        )
    }
}

fn extract_probe_surface_vectors(probe: &SpaceProbe) -> (Vec3, Vec3) {
    let unspun = probe
        .landed_unspun_pos
        .unwrap_or(DVec3::Y)
        .as_vec3()
        .normalize_or_zero();
    let h = probe
        .rover_heading_unspun
        .unwrap_or(DVec3::Z)
        .as_vec3()
        .normalize_or_zero();
    (unspun, h)
}

fn resolve_surface_vantage_point(
    target_ent: Option<Entity>,
    surface_lat_lon: Vec2,
    worlds_query: &Query<SurfaceWorldQueryItem, (Without<SpaceProbe>, Without<PanOrbitCamera>)>,
    probes_query: &Query<
        (Entity, &mut SpaceProbe, &FlightComputer, &mut SimPosition),
        Without<PanOrbitCamera>,
    >,
) -> Option<(Entity, Option<Entity>, Vec3, Vec3)> {
    if let Some(ent) = target_ent {
        if let Ok((probe_ent, probe, comp, _)) = probes_query.get(ent) {
            let (unspun, h) = extract_probe_surface_vectors(probe);
            return Some((comp.target_entity, Some(probe_ent), unspun, h));
        }

        if let Ok((.., body, _, _, _, _)) = worlds_query.get(ent)
            && !body.body_type.is_star_or_remnant()
        {
            for (probe_ent, probe, comp, _) in probes_query.iter() {
                if comp.target_entity == ent
                    && probe.status == ProbeStatus::Landed
                    && probe.probe_type == ProbeType::Rover
                {
                    let (unspun, h) = extract_probe_surface_vectors(probe);
                    return Some((ent, Some(probe_ent), unspun, h));
                }
            }
            let u = lat_lon_to_unspun_normal(surface_lat_lon.x, surface_lat_lon.y);
            return Some((ent, None, u, Vec3::Y));
        }
    }

    // Fallback when a star or nothing is selected: prefer any landed Rover first, then any Rover
    for require_landed in [true, false] {
        for (probe_ent, probe, comp, _) in probes_query.iter() {
            if probe.probe_type == ProbeType::Rover
                && (!require_landed || probe.status == ProbeStatus::Landed)
                && worlds_query
                    .get(comp.target_entity)
                    .is_ok_and(|(.., b, _, _, _, _)| !b.body_type.is_star_or_remnant())
            {
                let (unspun, h) = extract_probe_surface_vectors(probe);
                return Some((comp.target_entity, Some(probe_ent), unspun, h));
            }
        }
    }

    // Otherwise fall back to the first non-star world in the system
    for (world_ent, .., body, _, _, _, _) in worlds_query.iter() {
        if !body.body_type.is_star_or_remnant() {
            let u = lat_lon_to_unspun_normal(surface_lat_lon.x, surface_lat_lon.y);
            return Some((world_ent, None, u, Vec3::Y));
        }
    }

    None
}

fn read_surface_mouse_and_scroll_deltas(
    mouse_buttons: &ButtonInput<MouseButton>,
    mouse_motion_events: &mut MessageReader<MouseMotion>,
    mouse_wheel_events: &mut MessageReader<MouseWheel>,
    orbit_sensitivity: f32,
    cursor_over_ui: bool,
) -> (f32, f32, f32) {
    let mut delta_yaw = 0.0f32;
    let mut delta_pitch = 0.0f32;
    if !cursor_over_ui
        && (mouse_buttons.pressed(MouseButton::Right) || mouse_buttons.pressed(MouseButton::Left))
    {
        for ev in mouse_motion_events.read() {
            delta_yaw += ev.delta.x * orbit_sensitivity;
            delta_pitch += ev.delta.y * orbit_sensitivity;
        }
    } else {
        mouse_motion_events.clear();
    }

    let mut scroll = 0.0f32;
    for ev in mouse_wheel_events.read() {
        if cursor_over_ui {
            continue;
        }
        scroll += match ev.unit {
            MouseScrollUnit::Line => ev.y,
            MouseScrollUnit::Pixel => ev.y / 24.0,
        };
    }
    (delta_yaw, delta_pitch, scroll)
}

#[inline]
fn sync_orbital_near_plane(projection: &mut Projection, orbital_radius: f32) {
    if let Projection::Perspective(ref mut p) = *projection {
        let desired_near = (orbital_radius.max(1e-9) * 0.015).clamp(1e-10, 0.001);
        if (p.near - desired_near).abs() > desired_near * 0.05 {
            p.near = desired_near;
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Reads surface look, scroll, keyboard drive, and UI hover isolation"
)]
fn process_surface_camera_inputs(
    camera: &mut PanOrbitCamera,
    mouse_buttons: &ButtonInput<MouseButton>,
    keyboard_input: &ButtonInput<KeyCode>,
    mouse_motion_events: &mut MessageReader<MouseMotion>,
    mouse_wheel_events: &mut MessageReader<MouseWheel>,
    text_focused: bool,
    cursor_over_ui: bool,
    player_target: Option<Entity>,
    toast: &mut NotificationToast,
) -> (f32, f32) {
    let is_shift =
        keyboard_input.pressed(KeyCode::ShiftLeft) || keyboard_input.pressed(KeyCode::ShiftRight);
    if !text_focused && is_shift && keyboard_input.just_pressed(KeyCode::KeyV) {
        toggle_surface_horizon_mode(camera, player_target, toast);
    }

    if !camera.surface_horizon_mode {
        return (0.0, 0.0);
    }

    let (delta_yaw, delta_pitch, scroll) = read_surface_mouse_and_scroll_deltas(
        mouse_buttons,
        mouse_motion_events,
        mouse_wheel_events,
        camera.orbit_sensitivity,
        cursor_over_ui,
    );

    if text_focused {
        (0.0, 0.0)
    } else {
        step_surface_horizon_controls(keyboard_input, delta_yaw, delta_pitch, scroll, camera)
    }
}

type ActiveSurfaceWorld<'a> = (
    Entity,
    Option<Entity>,
    Vec3,
    Vec3,
    &'a SimPosition,
    &'a Radius,
    &'a Temperature,
    &'a Composition,
    &'a CelestialBody,
    Option<&'a SpinState>,
    Option<&'a BiosphereState>,
    Option<&'a Transform>,
    Option<&'a MeshMaterial3d<PlanetMaterial>>,
);

fn resolve_surface_host_and_world<'a>(
    candidate_target: Option<Entity>,
    surface_lat_lon: Vec2,
    worlds_query: &'a Query<SurfaceWorldQueryItem, (Without<SpaceProbe>, Without<PanOrbitCamera>)>,
    probes_query: &Query<
        (Entity, &mut SpaceProbe, &FlightComputer, &mut SimPosition),
        Without<PanOrbitCamera>,
    >,
) -> Option<ActiveSurfaceWorld<'a>> {
    let (host_ent, opt_rover_ent, unspun_norm, heading_unspun) = resolve_surface_vantage_point(
        candidate_target,
        surface_lat_lon,
        worlds_query,
        probes_query,
    )?;
    let (_, pos, radius, _mass, temp, comp, body, opt_spin, opt_bio, opt_t, opt_mat) =
        worlds_query.get(host_ent).ok()?;
    Some((
        host_ent,
        opt_rover_ent,
        unspun_norm,
        heading_unspun,
        pos,
        radius,
        temp,
        comp,
        body,
        opt_spin,
        opt_bio,
        opt_t,
        opt_mat,
    ))
}

#[allow(
    clippy::too_many_arguments,
    reason = "Coordinates surface horizon pose, rover driving, and prepass/atmosphere cleanup"
)]
fn apply_surface_horizon_view(
    mut commands: Commands,
    cam_entity: Entity,
    flags: (bool, bool, bool),
    camera: &mut PanOrbitCamera,
    transform: &mut Transform,
    projection: &mut Projection,
    world: ActiveSurfaceWorld<'_>,
    (forward_drive, turn_drive): (f32, f32),
    config: &SimulationConfig,
    sim_time: Option<&SimTime>,
    dt: f32,
    probes_query: &mut Query<
        (Entity, &mut SpaceProbe, &FlightComputer, &mut SimPosition),
        Without<PanOrbitCamera>,
    >,
    all_atmospheres: &Query<Entity, With<Atmosphere>>,
    planet_materials: Option<&Assets<PlanetMaterial>>,
    opt_origin: Option<&RenderOrigin>,
) {
    let (
        _host,
        rover,
        unspun_norm,
        heading_unspun,
        pos,
        rad,
        _temp,
        _comp,
        body,
        spin,
        _bio,
        t,
        mat,
    ) = world;
    let origin = opt_origin.copied().unwrap_or_default();
    let (eff_r, vis_r, planet_pos, up, heading) = resolve_and_drive_surface_geometry(
        rover,
        spin,
        t,
        mat,
        planet_materials,
        rad.0,
        body.body_type,
        pos.0,
        config,
        sim_time,
        probes_query,
        camera,
        opt_origin,
        forward_drive,
        turn_drive,
        unspun_norm,
        heading_unspun,
    );
    compute_and_apply_surface_pose(
        camera, transform, projection, planet_pos, eff_r, vis_r, up, heading, dt, origin,
    );
    sync_surface_horizon_atmosphere_and_shadows(
        &mut commands,
        cam_entity,
        flags.1,
        flags.0,
        flags.2,
        all_atmospheres,
    );
}

type SurfaceCameraQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut PanOrbitCamera,
        &'static mut Transform,
        &'static mut Projection,
        Has<AtmosphereSettings>,
        Has<ContactShadows>,
        Has<DepthPrepass>,
    ),
    Without<SpaceProbe>,
>;

#[derive(bevy::ecs::system::SystemParam)]
pub struct SurfaceUiBlockParams<'w, 's> {
    focus: Option<Res<'w, bevy::input_focus::InputFocus>>,
    editable_query: Query<'w, 's, (), With<bevy::text::EditableText>>,
    windows_q: Query<'w, 's, &'static Window, With<bevy::window::PrimaryWindow>>,
    ui_interaction_q: crate::rendering::camera_picking::UiInteractionStateQuery<'w, 's>,
    ui_nodes_q: crate::rendering::camera_picking::UiPickingNodesQuery<'w, 's>,
}

/// Synchronizes the 3D camera transform, near clipping plane, and manual rover driving
/// when First-Person Surface / Rover Horizon Mode (`Shift + V`) is active.
#[allow(
    clippy::too_many_arguments,
    reason = "Coordinates input events, camera projection, world state, and landed rover driving"
)]
pub fn update_surface_horizon_camera(
    mut commands: Commands,
    planet_materials: Option<Res<Assets<PlanetMaterial>>>,
    opt_origin: Option<Res<RenderOrigin>>,
    (mouse_buttons, keyboard_input, mut mouse_motion_events, mut mouse_wheel_events): (
        Res<ButtonInput<MouseButton>>,
        Res<ButtonInput<KeyCode>>,
        MessageReader<MouseMotion>,
        MessageReader<MouseWheel>,
    ),
    player_state: Res<PlayerInteractionState>,
    config: Res<SimulationConfig>,
    sim_time: Option<Res<SimTime>>,
    time: Option<Res<Time>>,
    mut toast: ResMut<NotificationToast>,
    mut camera_query: SurfaceCameraQuery,
    worlds_query: Query<SurfaceWorldQueryItem, (Without<SpaceProbe>, Without<PanOrbitCamera>)>,
    all_atmospheres: Query<Entity, With<Atmosphere>>,
    mut probes_query: Query<
        (Entity, &mut SpaceProbe, &FlightComputer, &mut SimPosition),
        Without<PanOrbitCamera>,
    >,
    ui_block: SurfaceUiBlockParams<'_, '_>,
) {
    let Ok((
        cam_entity,
        mut camera,
        mut transform,
        mut projection,
        has_atm,
        has_shadows,
        has_depth_prepass,
    )) = camera_query.single_mut()
    else {
        return;
    };

    let text_focused = crate::game::ui::widgets::is_text_input_focused(
        ui_block.focus.as_deref(),
        &ui_block.editable_query,
    );
    let cursor_over_ui = ui_block
        .windows_q
        .single()
        .ok()
        .and_then(|win| win.cursor_position().map(|cp| (win, cp)))
        .is_some_and(|(win, cp)| {
            crate::rendering::camera_picking::is_cursor_over_active_ui(
                win,
                cp,
                &ui_block.ui_interaction_q,
                &ui_block.ui_nodes_q,
                None,
            )
        });
    let (forward_drive, turn_drive) = process_surface_camera_inputs(
        &mut camera,
        &mouse_buttons,
        &keyboard_input,
        &mut mouse_motion_events,
        &mut mouse_wheel_events,
        text_focused,
        cursor_over_ui,
        player_state.selected_entity,
        &mut toast,
    );

    if !camera.surface_horizon_mode {
        cleanup_surface_horizon_effects(
            &mut commands,
            cam_entity,
            has_atm,
            has_shadows,
            has_depth_prepass,
            &all_atmospheres,
        );
        sync_orbital_near_plane(&mut projection, camera.radius);
        return;
    }

    let candidate_target = player_state.selected_entity.or(camera.target_entity);
    if let Some(target_ent) = candidate_target
        && worlds_query.get(target_ent).is_err()
        && probes_query.get(target_ent).is_err()
    {
        camera.surface_horizon_mode = false;
        camera.target_entity = None;
        cleanup_surface_horizon_effects(
            &mut commands,
            cam_entity,
            has_atm,
            has_shadows,
            has_depth_prepass,
            &all_atmospheres,
        );
        sync_orbital_near_plane(&mut projection, camera.radius);
        return;
    }
    let Some(world) = resolve_surface_host_and_world(
        candidate_target,
        camera.surface_lat_lon,
        &worlds_query,
        &probes_query,
    ) else {
        camera.surface_horizon_mode = false;
        cleanup_surface_horizon_effects(
            &mut commands,
            cam_entity,
            has_atm,
            has_shadows,
            has_depth_prepass,
            &all_atmospheres,
        );
        toast.message =
            "⚠️ Cannot land on a star or compact remnant! Select a planet, moon, or rover."
                .to_string();
        toast.timer = 3.5;
        return;
    };

    camera.target_entity = world.1.or(Some(world.0));
    let dt = time.as_ref().map_or(0.016, |t| t.delta_secs());

    apply_surface_horizon_view(
        commands,
        cam_entity,
        (has_atm, has_shadows, has_depth_prepass),
        &mut camera,
        &mut transform,
        &mut projection,
        world,
        (forward_drive, turn_drive),
        &config,
        sim_time.as_deref(),
        dt,
        &mut probes_query,
        &all_atmospheres,
        planet_materials.as_deref(),
        opt_origin.as_deref(),
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Calculates planet spin frame, visual radius, rover driving, and surface normals"
)]
fn resolve_and_drive_surface_geometry(
    opt_rover_ent: Option<Entity>,
    opt_spin: Option<&SpinState>,
    opt_t: Option<&Transform>,
    opt_mat_handle: Option<&MeshMaterial3d<PlanetMaterial>>,
    opt_materials: Option<&Assets<PlanetMaterial>>,
    radius_au: f64,
    body_type: BodyType,
    pos_au: DVec3,
    config: &SimulationConfig,
    opt_sim_time: Option<&SimTime>,
    probes_query: &mut Query<
        (Entity, &mut SpaceProbe, &FlightComputer, &mut SimPosition),
        Without<PanOrbitCamera>,
    >,
    camera: &mut PanOrbitCamera,
    opt_origin: Option<&RenderOrigin>,
    forward_drive: f32,
    turn_drive: f32,
    mut unspun_norm: Vec3,
    mut heading_unspun: Vec3,
) -> (f32, f32, Vec3, Vec3, Vec3) {
    let origin = opt_origin.copied().unwrap_or_default();
    let elapsed_years = opt_sim_time.map_or(0.0, |st| st.elapsed_years);
    let (spin_dir, spin_angle, spin_axis_v4) =
        resolve_host_planet_spin_state(opt_spin, elapsed_years, opt_mat_handle, opt_materials);
    let spin_rot_d = DQuat::from_axis_angle(spin_dir, spin_angle);
    let vis_rad = crate::rendering::bodies::transforms::resolve_surface_mode_visual_radius(
        opt_t,
        radius_au,
        body_type,
        pos_au.length() as f32,
        config,
    );

    if let Some(rover_ent) = opt_rover_ent {
        sync_rover_surface_motion(
            rover_ent,
            probes_query,
            camera,
            forward_drive,
            turn_drive,
            radius_au,
            vis_rad,
            spin_rot_d,
            pos_au,
            &mut unspun_norm,
            &mut heading_unspun,
        );
    }

    let raw_pos = origin.to_render(pos_au);
    let planet_pos = if opt_origin.is_none()
        && camera.target_focus.length_squared() > 1e-6
        && camera.target_focus.distance(raw_pos) < 0.05
    {
        camera.target_focus
    } else if opt_origin.is_none()
        && let Some(tf) = opt_t
        && tf.translation.length_squared() > 1e-6
        && tf.translation.distance(raw_pos) < 0.05
    {
        tf.translation
    } else {
        raw_pos
    };
    let (world_up, world_heading) = resolve_surface_world_up_and_heading(
        unspun_norm,
        heading_unspun,
        spin_dir,
        spin_angle,
        spin_axis_v4,
        opt_rover_ent.is_some(),
    );
    (vis_rad, vis_rad, planet_pos, world_up, world_heading)
}

#[allow(
    clippy::too_many_arguments,
    reason = "Computes camera eye pose, entry descent, and perspective near clip for surface mode"
)]
fn compute_and_apply_surface_pose(
    camera: &mut PanOrbitCamera,
    transform: &mut Transform,
    projection: &mut Projection,
    planet_pos: Vec3,
    effective_rad: f32,
    vis_rad: f32,
    world_up: Vec3,
    world_heading: Vec3,
    dt: f32,
    origin: RenderOrigin,
) {
    let (eye_pos, eye_rot) = compute_surface_horizon_camera_pose(
        planet_pos,
        effective_rad,
        world_up,
        world_heading,
        camera.surface_altitude_scale,
        camera.surface_azimuth,
        camera.surface_elevation,
    );
    apply_surface_entry_descent(camera, transform, eye_pos, eye_rot, planet_pos, dt, origin);
    if let Projection::Perspective(ref mut p) = *projection {
        p.near = (vis_rad * 0.0005).clamp(1e-11, 0.00001);
    }
}

/// Smoothly descends from orbital vantage down to the surface horizon pose over ~1.0 second.
fn apply_surface_entry_descent(
    camera: &mut PanOrbitCamera,
    transform: &mut Transform,
    eye_pos: Vec3,
    eye_rot: Quat,
    planet_pos: Vec3,
    dt: f32,
    origin: RenderOrigin,
) {
    if camera.entry_transition_progress < 1.0 && dt > 0.0 {
        if camera.surface_entry_start_offset == Vec3::ZERO {
            camera.surface_entry_start_offset = transform.translation - planet_pos;
            camera.surface_entry_start_rot = transform.rotation;
        }
        camera.entry_transition_progress = (camera.entry_transition_progress + dt * 1.0).min(1.0);
        let t = camera.entry_transition_progress;
        let smooth_t = t * t * (3.0 - 2.0 * t);
        let current_start_pos = planet_pos + camera.surface_entry_start_offset;
        transform.translation = current_start_pos.lerp(eye_pos, smooth_t);
        transform.rotation = camera.surface_entry_start_rot.slerp(eye_rot, smooth_t);
        if camera.entry_transition_progress >= 1.0 {
            transform.translation = eye_pos;
            transform.rotation = eye_rot;
        }
    } else {
        camera.entry_transition_progress = 1.0;
        transform.translation = eye_pos;
        transform.rotation = eye_rot;
    }

    camera.set_focus_au(origin.to_sim(eye_pos));
    camera.set_target_focus_au(origin.to_sim(planet_pos));
}

#[allow(
    clippy::too_many_arguments,
    reason = "Synchronizes rover probe physics, terrain elevation, and surface orientation"
)]
fn sync_rover_surface_motion(
    rover_ent: Entity,
    probes_query: &mut Query<
        (Entity, &mut SpaceProbe, &FlightComputer, &mut SimPosition),
        Without<PanOrbitCamera>,
    >,
    camera: &mut PanOrbitCamera,
    forward_drive: f32,
    turn_drive: f32,
    radius: f64,
    vis_rad: f32,
    spin_rot_d: DQuat,
    planet_pos: DVec3,
    unspun_norm: &mut Vec3,
    heading_unspun: &mut Vec3,
) {
    if let Ok((_, mut probe, _, mut probe_pos)) = probes_query.get_mut(rover_ent) {
        // Undo duplicate azimuth turn because apply_manual_rover_drive rotates rover_heading_unspun
        camera.surface_azimuth -= turn_drive;
        apply_manual_rover_drive(&mut probe, forward_drive, turn_drive, radius);
        let unspun_d = probe
            .landed_unspun_pos
            .unwrap_or(DVec3::Y)
            .normalize_or_zero();
        let h_d = probe
            .rover_heading_unspun
            .unwrap_or(DVec3::Z)
            .normalize_or_zero();
        *unspun_norm = unspun_d.as_vec3();
        *heading_unspun = h_d.as_vec3();
        let spun_d = spin_rot_d * unspun_d;
        probe_pos.0 = planet_pos + spun_d * f64::from(vis_rad * 1.008);
    }
}

/// Renders the holographic surface compass and heading clinometer ring when the camera
/// is in Surface Horizon Mode.
pub fn draw_surface_horizon_environment_gizmos(
    mut gizmos: Gizmos,
    camera_query: Query<&PanOrbitCamera>,
    worlds_query: Query<SurfaceWorldQueryItem, (Without<SpaceProbe>, Without<PanOrbitCamera>)>,
    probes_query: Query<
        (Entity, &mut SpaceProbe, &FlightComputer, &mut SimPosition),
        Without<PanOrbitCamera>,
    >,
    sim_time: Option<Res<SimTime>>,
    planet_materials: Option<Res<Assets<PlanetMaterial>>>,
    config: Res<SimulationConfig>,
    opt_origin: Option<Res<RenderOrigin>>,
) {
    let Ok(camera) = camera_query.single() else {
        return;
    };
    if !camera.surface_horizon_mode || camera.entry_transition_progress >= 1.0 {
        return;
    }
    let elapsed_years = sim_time.as_deref().map_or(0.0, |st| st.elapsed_years);

    let Some((host_ent, opt_rover, unspun_norm, heading_unspun)) = resolve_surface_vantage_point(
        camera.target_entity,
        camera.surface_lat_lon,
        &worlds_query,
        &probes_query,
    ) else {
        return;
    };

    let Ok((_, pos, radius, _mass, _temp, _comp, body, opt_spin, _opt_bio, opt_t, opt_mat)) =
        worlds_query.get(host_ent)
    else {
        return;
    };

    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let planet_pos = origin.to_render(pos.0);
    let vis_rad = crate::rendering::bodies::transforms::resolve_surface_mode_visual_radius(
        opt_t,
        radius.0,
        body.body_type,
        pos.0.length() as f32,
        &config,
    );
    let (spin_dir, spin_angle, spin_axis_v4) = resolve_host_planet_spin_state(
        opt_spin,
        elapsed_years,
        opt_mat,
        planet_materials.as_deref(),
    );
    let (world_up, world_heading) = resolve_surface_world_up_and_heading(
        unspun_norm,
        heading_unspun,
        spin_dir,
        spin_angle,
        spin_axis_v4,
        opt_rover.is_some(),
    );
    let (east, up, north) = compute_surface_tangent_basis(world_up, world_heading);

    // Draw Holographic Surface Compass & Horizon Clinometer Ring on the planet's surface
    let ground_center = planet_pos + up * (vis_rad * 1.002);
    let compass_r = vis_rad * 0.045;
    let ring_rot = Quat::from_rotation_arc(Vec3::Z, up);
    for (scale, alpha) in [(1.0, 0.55), (0.45, 0.35)] {
        gizmos.circle(
            Isometry3d::new(ground_center, ring_rot),
            compass_r * scale,
            Color::srgba(0.25, 0.88, 1.0, alpha),
        );
    }
    let look_dir = (north * camera.surface_azimuth.cos() + east * camera.surface_azimuth.sin())
        .normalize_or_zero();
    gizmos.line(
        ground_center + look_dir * (compass_r * 0.35),
        ground_center + look_dir * (compass_r * 1.25),
        Color::srgba(0.35, 1.0, 0.75, 0.85),
    );
}
