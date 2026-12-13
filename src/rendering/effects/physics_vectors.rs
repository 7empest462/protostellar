//! Live 3D Physics Vector Overlays: Velocity, Gravitational Acceleration & Spin Axis (Phase 1).
//!
//! Draws toggleable 3D vector arrows on celestial bodies:
//! - Cyan: instantaneous velocity $\vec{v}$
//! - Orange-Red: net gravitational acceleration $\vec{a} = \sum \vec{g}_i$
//! - Gold: rotational spin axis / obliquity pole from `SpinState`

use bevy::math::DVec3;
use bevy::prelude::*;

use crate::rendering::origin::RenderOrigin;
use crate::simulation::components::{
    CelestialBody, Mass, Radius, SimPosition, SimVelocity, SpinState,
};
use crate::simulation::resources::{PlayerInteractionState, SimulationConfig};
use crate::utils::constants::G_ASTRO;

/// Toggleable configuration for live 3D velocity, acceleration, and spin-pole vectors.
#[derive(Resource, Debug, Clone)]
pub struct PhysicsVectorOverlayConfig {
    pub enabled: bool,
    pub show_velocity: bool,
    pub show_acceleration: bool,
    pub show_spin_axis: bool,
    pub selected_only: bool,
}

impl Default for PhysicsVectorOverlayConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            show_velocity: true,
            show_acceleration: true,
            show_spin_axis: true,
            selected_only: false,
        }
    }
}

/// Computes the instantaneous softened Newtonian gravitational acceleration $\vec{a}$ ($\text{AU}/\text{yr}^2$)
/// acting on a body at `pos_au` (excluding `self_entity`).
#[must_use]
pub fn compute_net_gravitational_acceleration(
    self_entity: Entity,
    pos_au: DVec3,
    bodies: &[(Entity, DVec3, f64)],
    softening_au: f64,
) -> DVec3 {
    let eps_sq = softening_au.max(1e-6).powi(2);
    let mut acc = DVec3::ZERO;
    for &(other_ent, other_pos, other_mass) in bodies {
        if other_ent == self_entity || other_mass <= 0.0 || !other_mass.is_finite() {
            continue;
        }
        let r_vec = other_pos - pos_au;
        let dist_sq = r_vec.length_squared() + eps_sq;
        let inv_dist3 = 1.0 / (dist_sq * dist_sq.sqrt());
        acc += r_vec * (G_ASTRO * other_mass * inv_dist3);
    }
    acc
}

/// Logarithmically scales a physical vector magnitude into a readable visual arrow length (AU).
#[must_use]
pub fn scale_vector_arrow_length(magnitude: f64, visual_radius: f32, ref_scale: f64) -> f32 {
    if !magnitude.is_finite() || magnitude <= 1e-12 {
        return 0.0;
    }
    let norm = (1.0 + magnitude / ref_scale.max(1e-6)).ln() as f32;
    let base = visual_radius.max(0.015);
    (base * (1.8 + norm * 1.45)).clamp(base * 1.4, base * 12.0 + 1.8)
}

/// Renders 3D velocity, gravitational acceleration, and spin-axis arrows when enabled.
#[allow(
    clippy::too_many_arguments,
    reason = "Reads physics vector overlay config, render origin, simulation config, and body kinematics"
)]
pub fn draw_physics_vectors_system(
    mut gizmos: Gizmos,
    cfg: Option<Res<PhysicsVectorOverlayConfig>>,
    origin: Option<Res<RenderOrigin>>,
    sim_cfg: Res<SimulationConfig>,
    player_state: Option<Res<PlayerInteractionState>>,
    bodies_q: Query<(
        Entity,
        &CelestialBody,
        &SimPosition,
        &SimVelocity,
        &Mass,
        &Radius,
        Option<&SpinState>,
    )>,
) {
    let Some(cfg) = cfg else {
        return;
    };
    if !cfg.enabled {
        return;
    }
    let render_origin = origin.as_deref().copied().unwrap_or_default();
    let selected = player_state.as_deref().and_then(|p| p.selected_entity);

    let grav_sources: Vec<(Entity, DVec3, f64)> = bodies_q
        .iter()
        .filter(|(_, _, _, _, m, _, _)| m.0 > 1e-10)
        .map(|(e, _, p, _, m, _, _)| (e, p.0, m.0))
        .collect();

    for (ent, body, pos, vel, _, rad, opt_spin) in &bodies_q {
        if cfg.selected_only && Some(ent) != selected {
            continue;
        }
        let origin_pt = render_origin.to_render(pos.0);
        let vis_r = sim_cfg.calc_visual_radius_for_type(rad.0, body.body_type);

        // 1. Velocity vector (Cyan)
        if cfg.show_velocity {
            let speed = vel.0.length();
            let len = scale_vector_arrow_length(speed, vis_r, 2.0);
            if len > 1e-4 {
                let dir = (vel.0 / speed).as_vec3();
                gizmos.arrow(
                    origin_pt,
                    origin_pt + dir * len,
                    Color::srgba(0.20, 0.92, 1.0, 0.90),
                );
            }
        }

        // 2. Net gravitational acceleration vector (Orange-Red)
        if cfg.show_acceleration {
            let acc = compute_net_gravitational_acceleration(ent, pos.0, &grav_sources, 1e-4);
            let acc_mag = acc.length();
            let len = scale_vector_arrow_length(acc_mag, vis_r, 8.0);
            if len > 1e-4 {
                let dir = (acc / acc_mag).as_vec3();
                gizmos.arrow(
                    origin_pt,
                    origin_pt + dir * len,
                    Color::srgba(1.0, 0.45, 0.18, 0.90),
                );
            }
        }

        // 3. Rotational spin-pole / obliquity vector (Gold)
        if cfg.show_spin_axis
            && let Some(spin) = opt_spin
        {
            let tilt = (spin.axial_tilt_degrees as f32).to_radians();
            let pole_dir = Vec3::new(tilt.sin(), tilt.cos(), 0.0).normalize_or_zero();
            let pole_len = vis_r.max(0.015) * 2.4;
            gizmos.arrow(
                origin_pt - pole_dir * (pole_len * 0.45),
                origin_pt + pole_dir * pole_len,
                Color::srgba(1.0, 0.86, 0.30, 0.88),
            );
        }
    }
}
