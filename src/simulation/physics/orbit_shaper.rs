//! Interactive Orbit Shaping & Periapsis/Apoapsis Handles (Phase 2).
//!
//! Lets the player reshape a selected body's Keplerian orbit ($a$, $e$, $i$) directly while
//! recomputing exact 3D Cartesian state vectors $(\vec{r}, \vec{v})$ and rendering interactive
//! periapsis ($q$) and apoapsis ($Q$) markers on the ellipse.

use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::game::ui::NotificationToast;
use crate::game::ui::surface_painter_panel::ray_sphere_hit_normal;
use crate::rendering::origin::RenderOrigin;
use crate::simulation::components::{CelestialBody, CentralStar, Mass, SimPosition, SimVelocity};
use crate::simulation::oort::keplerian_elements_to_cartesian;
use crate::simulation::resources::PlayerInteractionState;
use crate::utils::math::state_vectors_to_orbital_elements;

/// Which apsis handle the player is currently grabbing in 3D space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrbitHandleKind {
    Periapsis,
    Apoapsis,
}

/// Toggle state for interactive 3D periapsis/apoapsis orbit-shaping handles.
#[derive(Resource, Debug, Clone, Default)]
pub struct OrbitShaperState {
    pub show_handles: bool,
    pub active_drag: Option<(Entity, OrbitHandleKind)>,
}

/// Computes `(new_a, new_e)` when dragging either the periapsis ($q$) or apoapsis ($Q$) handle
/// to `dragged_dist_au` from the host star.
#[must_use]
pub fn compute_orbit_reshape_from_apsis_drag(
    cur_periapsis_au: f64,
    cur_apoapsis_au: f64,
    handle: OrbitHandleKind,
    dragged_dist_au: f64,
) -> (f64, f64) {
    let q_cur = cur_periapsis_au.max(0.02);
    let cap_q_cur = cur_apoapsis_au.max(q_cur);
    let (new_q, new_cap_q) = match handle {
        OrbitHandleKind::Periapsis => {
            let q = dragged_dist_au.clamp(0.02, cap_q_cur.max(0.03));
            (q, cap_q_cur.max(q))
        }
        OrbitHandleKind::Apoapsis => {
            let cap_q = dragged_dist_au.clamp(q_cur, 250.0);
            (q_cur, cap_q)
        }
    };
    let new_a = f64::midpoint(new_q, new_cap_q).clamp(0.02, 250.0);
    let new_e = ((new_cap_q - new_q) / (new_cap_q + new_q).max(1e-9)).clamp(0.0, 0.92);
    (new_a, new_e)
}

/// Request event to reshape a target body's instantaneous Keplerian orbit.
#[derive(Message, Debug, Clone, Copy)]
pub struct OrbitShapeNudgeEvent {
    pub target: Entity,
    /// Multiplicative factor applied to semi-major axis $a$ (`1.0` = unchanged).
    pub scale_a: f64,
    /// Additive change to eccentricity $e$ (`0.0` = unchanged, clamped to `0.0..=0.92`).
    pub delta_e: f64,
    /// Additive change to orbital inclination in degrees (`0.0` = unchanged).
    pub delta_inc_deg: f64,
}

/// Recomputes relative Cartesian $(\vec{r}', \vec{v}')$ for an orbiting body after modifying its
/// Keplerian $(a, e, i)$ while preserving its current true anomaly $\nu$, $\Omega$, and $\omega$.
#[must_use]
pub fn reshape_body_orbit_state(
    rel_pos: DVec3,
    rel_vel: DVec3,
    host_mass_solar: f64,
    scale_a: f64,
    delta_e: f64,
    delta_inc_deg: f64,
) -> Option<(DVec3, DVec3)> {
    if host_mass_solar <= 1e-12 || rel_pos.length_squared() < 1e-14 {
        return None;
    }
    let elems = state_vectors_to_orbital_elements(rel_pos, rel_vel, host_mass_solar, 0.0)?;
    if !elems.semi_major_axis.is_finite() || elems.semi_major_axis <= 0.0 {
        return None;
    }
    let new_a = (elems.semi_major_axis * scale_a.clamp(0.15, 5.0)).clamp(0.02, 500.0);
    let new_e = (elems.eccentricity + delta_e).clamp(0.0, 0.92);
    let new_i =
        (elems.inclination + delta_inc_deg.to_radians()).clamp(0.0, std::f64::consts::PI - 0.02);

    Some(keplerian_elements_to_cartesian(
        new_a,
        new_e,
        new_i,
        elems.longitude_ascending_node,
        elems.argument_of_periapsis,
        elems.true_anomaly,
        host_mass_solar,
    ))
}

/// Applies [`OrbitShapeNudgeEvent`] to reshape the selected body's Keplerian orbit live.
pub fn handle_orbit_shape_nudge_events_system(
    mut events: MessageReader<OrbitShapeNudgeEvent>,
    mut toast: Option<ResMut<NotificationToast>>,
    stars: Query<(&SimPosition, &SimVelocity, &Mass), With<CentralStar>>,
    mut bodies: Query<(&CelestialBody, &mut SimPosition, &mut SimVelocity), Without<CentralStar>>,
) {
    let Some((star_pos, star_vel, star_mass)) = stars.iter().next() else {
        return;
    };
    for ev in events.read() {
        let Ok((body, mut pos, mut vel)) = bodies.get_mut(ev.target) else {
            continue;
        };
        if let Some((new_rel_pos, new_rel_vel)) = reshape_body_orbit_state(
            pos.0 - star_pos.0,
            vel.0 - star_vel.0,
            star_mass.0,
            ev.scale_a,
            ev.delta_e,
            ev.delta_inc_deg,
        ) {
            pos.0 = star_pos.0 + new_rel_pos;
            vel.0 = star_vel.0 + new_rel_vel;
            if let Some(ref mut t) = toast
                && let Some(e) =
                    state_vectors_to_orbital_elements(new_rel_pos, new_rel_vel, star_mass.0, 0.0)
            {
                t.message = format!(
                    "🛸 Reshaped {} Orbit: a={:.2} AU | e={:.2} | i={:.1}°",
                    body.name,
                    e.semi_major_axis,
                    e.eccentricity,
                    e.inclination.to_degrees()
                );
                t.timer = 3.0;
            }
        }
    }
}

/// Handles 3D mouse grabbing and orbital-plane dragging of the green Periapsis ($q$) and
/// magenta Apoapsis ($Q$) spheres to reshape the selected body's Keplerian orbit directly in 3D.
#[allow(
    clippy::too_many_arguments,
    reason = "Raycasts 3D apsis handles and projects pointer drag onto the body's orbital plane"
)]
pub fn handle_orbit_shaper_3d_drag_system(
    mut shaper: ResMut<OrbitShaperState>,
    mut undo_history: Option<ResMut<crate::simulation::undo_history::SandboxUndoHistory>>,
    mouse: Res<ButtonInput<MouseButton>>,
    player_state: Option<Res<PlayerInteractionState>>,
    origin: Option<Res<RenderOrigin>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    camera_q: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    stars: Query<(&SimPosition, &SimVelocity, &Mass), With<CentralStar>>,
    mut bodies: Query<(&mut SimPosition, &mut SimVelocity), Without<CentralStar>>,
) {
    if !shaper.show_handles || !mouse.pressed(MouseButton::Left) {
        shaper.active_drag = None;
        return;
    }
    let (Ok(window), Ok((camera, cam_gtf)), Some((star_pos, star_vel, star_mass))) =
        (windows.single(), camera_q.single(), stars.iter().next())
    else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let Ok(ray) = camera.viewport_to_world(cam_gtf, cursor) else {
        return;
    };
    let render_origin = origin.as_deref().copied().unwrap_or_default();

    if mouse.just_pressed(MouseButton::Left) {
        let Some(target) = player_state.as_deref().and_then(|p| p.selected_entity) else {
            return;
        };
        let Ok((pos, vel)) = bodies.get(target) else {
            return;
        };
        let Some(elems) = state_vectors_to_orbital_elements(
            pos.0 - star_pos.0,
            vel.0 - star_vel.0,
            star_mass.0,
            0.0,
        ) else {
            return;
        };
        if elems.eccentricity >= 1.0 || !elems.apoapsis.is_finite() {
            return;
        }
        let q_pt = render_origin.to_render(star_pos.0 + elems.periapsis_dir * elems.periapsis);
        let a_pt = render_origin.to_render(star_pos.0 - elems.periapsis_dir * elems.apoapsis);
        let pick_r = (elems.semi_major_axis as f32 * 0.055).clamp(0.025, 0.75);
        if ray_sphere_hit_normal(ray.origin, *ray.direction, q_pt, pick_r).is_some() {
            shaper.active_drag = Some((target, OrbitHandleKind::Periapsis));
            if let Some(ref mut undo) = undo_history {
                undo.request_system_checkpoint("Shape Orbit (Periapsis)");
            }
        } else if ray_sphere_hit_normal(ray.origin, *ray.direction, a_pt, pick_r).is_some() {
            shaper.active_drag = Some((target, OrbitHandleKind::Apoapsis));
            if let Some(ref mut undo) = undo_history {
                undo.request_system_checkpoint("Shape Orbit (Apoapsis)");
            }
        }
    }

    let Some((target, handle_kind)) = shaper.active_drag else {
        return;
    };
    let Ok((mut pos, mut vel)) = bodies.get_mut(target) else {
        shaper.active_drag = None;
        return;
    };
    let rel_p = pos.0 - star_pos.0;
    let rel_v = vel.0 - star_vel.0;
    let Some(elems) = state_vectors_to_orbital_elements(rel_p, rel_v, star_mass.0, 0.0) else {
        return;
    };
    let plane_normal = rel_p.cross(rel_v).as_vec3().normalize_or_zero();
    let plane_n = if plane_normal.length_squared() > 0.1 {
        plane_normal
    } else {
        Vec3::Y
    };
    let star_render = render_origin.to_render(star_pos.0);
    let denom = (*ray.direction).dot(plane_n);
    if denom.abs() < 1e-4 {
        return;
    }
    let t_hit = (star_render - ray.origin).dot(plane_n) / denom;
    if t_hit <= 0.0 {
        return;
    }
    let hit_pt = ray.origin + (*ray.direction) * t_hit;
    let dragged_dist_au = f64::from((hit_pt - star_render).length()).clamp(0.02, 250.0);
    let (new_a, new_e) = compute_orbit_reshape_from_apsis_drag(
        elems.periapsis,
        elems.apoapsis,
        handle_kind,
        dragged_dist_au,
    );
    let scale_a = new_a / elems.semi_major_axis.max(0.02);
    let delta_e = new_e - elems.eccentricity;
    if let Some((np, nv)) =
        reshape_body_orbit_state(rel_p, rel_v, star_mass.0, scale_a, delta_e, 0.0)
    {
        pos.0 = star_pos.0 + np;
        vel.0 = star_vel.0 + nv;
    }
}

/// Draws glowing Periapsis ($q$, green) and Apoapsis ($Q$, magenta) handles on the selected orbit.
pub fn draw_orbit_shaper_handles_system(
    mut gizmos: Gizmos,
    shaper: Option<Res<OrbitShaperState>>,
    player_state: Option<Res<PlayerInteractionState>>,
    origin: Option<Res<RenderOrigin>>,
    stars: Query<(&SimPosition, &SimVelocity, &Mass), With<CentralStar>>,
    bodies: Query<(&SimPosition, &SimVelocity), Without<CentralStar>>,
) {
    if !shaper.as_deref().is_some_and(|s| s.show_handles) {
        return;
    }
    let Some(target) = player_state.as_deref().and_then(|p| p.selected_entity) else {
        return;
    };
    let (Some((star_pos, star_vel, star_mass)), Ok((pos, vel))) =
        (stars.iter().next(), bodies.get(target))
    else {
        return;
    };
    let Some(elems) =
        state_vectors_to_orbital_elements(pos.0 - star_pos.0, vel.0 - star_vel.0, star_mass.0, 0.0)
    else {
        return;
    };
    if elems.eccentricity >= 1.0 || !elems.apoapsis.is_finite() {
        return;
    }
    let render_origin = origin.as_deref().copied().unwrap_or_default();
    let q_pt = render_origin.to_render(star_pos.0 + elems.periapsis_dir * elems.periapsis);
    let a_pt = render_origin.to_render(star_pos.0 - elems.periapsis_dir * elems.apoapsis);
    let handle_r = (elems.semi_major_axis as f32 * 0.035).clamp(0.015, 0.45);

    let active_q = shaper
        .as_deref()
        .is_some_and(|s| s.active_drag == Some((target, OrbitHandleKind::Periapsis)));
    let active_a = shaper
        .as_deref()
        .is_some_and(|s| s.active_drag == Some((target, OrbitHandleKind::Apoapsis)));
    let cb_safe = crate::game::ui::settings_panel::is_colorblind_safe_overlays_enabled();
    let q_idle_color = if cb_safe {
        Color::srgba(0.34, 0.71, 0.91, 0.95) // Okabe-Ito sky blue
    } else {
        Color::srgba(0.30, 1.0, 0.55, 0.92)
    };
    let a_idle_color = if cb_safe {
        Color::srgba(0.90, 0.56, 0.00, 0.95) // Okabe-Ito orange
    } else {
        Color::srgba(1.0, 0.35, 0.85, 0.92)
    };
    gizmos.sphere(
        Isometry3d::from_translation(q_pt),
        handle_r * if active_q { 1.35 } else { 1.0 },
        if active_q {
            Color::srgba(1.0, 0.90, 0.30, 1.0)
        } else {
            q_idle_color
        },
    );
    gizmos.sphere(
        Isometry3d::from_translation(a_pt),
        handle_r * if active_a { 1.35 } else { 1.0 },
        if active_a {
            Color::srgba(1.0, 0.90, 0.30, 1.0)
        } else {
            a_idle_color
        },
    );
    gizmos.line(q_pt, a_pt, Color::srgba(0.75, 0.85, 1.0, 0.30));
}
