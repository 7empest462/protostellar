//! Interactive Orbit Shaping & Periapsis/Apoapsis Handles (Phase 2).
//!
//! Lets the player reshape a selected body's Keplerian orbit ($a$, $e$, $i$) directly while
//! recomputing exact 3D Cartesian state vectors $(\vec{r}, \vec{v})$ and rendering interactive
//! periapsis ($q$) and apoapsis ($Q$) markers on the ellipse.

use bevy::math::DVec3;
use bevy::prelude::*;

use crate::game::ui::NotificationToast;
use crate::rendering::origin::RenderOrigin;
use crate::simulation::components::{CelestialBody, CentralStar, Mass, SimPosition, SimVelocity};
use crate::simulation::oort::keplerian_elements_to_cartesian;
use crate::simulation::resources::PlayerInteractionState;
use crate::utils::math::state_vectors_to_orbital_elements;

/// Toggle state for interactive 3D periapsis/apoapsis orbit-shaping handles.
#[derive(Resource, Debug, Clone, Default)]
pub struct OrbitShaperState {
    pub show_handles: bool,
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

    gizmos.sphere(
        Isometry3d::from_translation(q_pt),
        handle_r,
        Color::srgba(0.30, 1.0, 0.55, 0.92),
    );
    gizmos.sphere(
        Isometry3d::from_translation(a_pt),
        handle_r,
        Color::srgba(1.0, 0.35, 0.85, 0.92),
    );
    gizmos.line(q_pt, a_pt, Color::srgba(0.75, 0.85, 1.0, 0.30));
}
