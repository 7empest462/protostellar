//! Incandescent atmospheric reentry bow-shock plasma cones and ionization trails
//! for `Rover` and `ColonyArk` spacecraft descending through planetary atmospheres.

use std::f32::consts::TAU;

use bevy::prelude::*;

use crate::rendering::origin::RenderOrigin;
use crate::simulation::components::{
    CelestialBody, Radius, SimPosition, SimVelocity, VolatileInventory,
};
use crate::simulation::probes::{FlightComputer, ProbeStatus, ProbeType, SpaceProbe};
use crate::simulation::resources::{
    DiagnosticOverlayMode, PlayerInteractionState, SimulationConfig,
};

/// Minimum atmospheric surface pressure (bar) required to generate visible reentry plasma.
pub const REENTRY_MIN_PRESSURE_BAR: f64 = 0.01;

/// Computes normalized reentry bow-shock plasma intensity in `[0.0, 1.0]` for a spacecraft
/// entering or descending through a world with surface pressure `pressure_bar`.
///
/// Returns `0.0` on airless bodies (`pressure_bar <= 0.01`), for orbital probes, or once
/// a rover has touched down (`landing_altitude_frac <= 0.005`).
#[must_use]
pub fn compute_reentry_plasma_intensity(
    probe: &SpaceProbe,
    pressure_bar: f64,
    distance_to_target_au: f64,
    target_vis_rad: f64,
) -> f32 {
    if !pressure_bar.is_finite() || pressure_bar <= REENTRY_MIN_PRESSURE_BAR {
        return 0.0;
    }

    let pressure_scale =
        ((pressure_bar / REENTRY_MIN_PRESSURE_BAR).ln() / 5.0).clamp(0.25, 1.0) as f32;

    match probe.probe_type {
        ProbeType::Rover => {
            let alt = probe.landing_altitude_frac;
            if alt <= 0.005 {
                return 0.0;
            }
            // Peak aerodynamic heating in mid-entry (alt ~ 0.06..0.22), tapering cleanly near touchdown
            let low_fade = ((alt - 0.005) / 0.045).clamp(0.0, 1.0);
            let high_fade = (1.0 - ((alt - 0.22) / 0.12).clamp(0.0, 0.5)).clamp(0.5, 1.0);
            (low_fade * high_fade * pressure_scale).clamp(0.0, 1.0)
        }
        ProbeType::ColonyArk | ProbeType::InterstellarArk => {
            if probe.landing_altitude_frac > 0.005 {
                let low_fade = ((probe.landing_altitude_frac - 0.005) / 0.045).clamp(0.0, 1.0);
                return (low_fade * pressure_scale).clamp(0.0, 1.0);
            }
            // Aerobraking glow during close atmospheric capture approach
            if probe.status == ProbeStatus::Transit
                && target_vis_rad > 1e-8
                && distance_to_target_au < target_vis_rad * 3.5
            {
                let proximity =
                    (1.0 - (distance_to_target_au / (target_vis_rad * 3.5))).clamp(0.0, 1.0) as f32;
                return (proximity * pressure_scale * 0.90).clamp(0.0, 1.0);
            }
            0.0
        }
        ProbeType::Orbiter | ProbeType::TerraformerShip => 0.0,
    }
}

/// Renders incandescent orange-white bow-shock plasma cones and trailing ionization wakes
/// for atmospheric reentry craft, visible from both orbital and Surface Horizon (`Shift-V`) views.
#[allow(
    clippy::type_complexity,
    reason = "Atmospheric reentry renderer reads probes and target planetary atmosphere inventories"
)]
pub fn draw_atmospheric_reentry_trails(
    mut gizmos: Gizmos,
    (time, sim_time): (
        Res<Time>,
        Option<Res<crate::simulation::resources::SimTime>>,
    ),
    config: Res<SimulationConfig>,
    player_state: Res<PlayerInteractionState>,
    opt_origin: Option<Res<RenderOrigin>>,
    probes_query: Query<(&SpaceProbe, &FlightComputer, &SimPosition, &SimVelocity)>,
    targets_query: Query<
        (
            &SimPosition,
            Option<&SimVelocity>,
            &Radius,
            &CelestialBody,
            Option<&Transform>,
            Option<&VolatileInventory>,
        ),
        Without<SpaceProbe>,
    >,
) {
    if player_state.overlay_mode == DiagnosticOverlayMode::Hidden {
        return;
    }

    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let elapsed = sim_time
        .as_deref()
        .map_or_else(|| time.elapsed_secs(), |st| st.visual_time_secs);

    for (probe, computer, probe_pos, probe_vel) in probes_query.iter() {
        let Ok((target_pos, opt_target_vel, target_rad, target_body, opt_tf, Some(vol))) =
            targets_query.get(computer.target_entity)
        else {
            continue;
        };

        let vis_rad = opt_tf
            .map(|tf| f64::from(tf.scale.x))
            .filter(|&r| r > 1e-8)
            .unwrap_or_else(|| {
                f64::from(config.calc_visual_radius_for_type(target_rad.0, target_body.body_type))
            });

        let intensity = compute_reentry_plasma_intensity(
            probe,
            f64::from(vol.atmospheric_pressure_bar),
            computer.distance_to_target,
            vis_rad,
        );
        if intensity <= 0.01 {
            continue;
        }

        let probe_world = origin.to_render(probe_pos.0);
        let planet_world = origin.to_render(target_pos.0);
        let radial_out = (probe_world - planet_world).normalize_or_zero();
        let rel_vel = probe_vel.0 - opt_target_vel.map_or(bevy::math::DVec3::ZERO, |v| v.0);
        let vel_dir = rel_vel.as_vec3().normalize_or_zero();
        // Descent axis points forward along entry vector (inward toward surface if retro-braking)
        let entry_dir = if probe.landing_altitude_frac > 0.005 {
            (-radial_out).normalize_or_zero()
        } else if vel_dir.length_squared() > 0.25 {
            vel_dir
        } else {
            (-radial_out).normalize_or_zero()
        };
        if entry_dir.length_squared() < 0.25 {
            continue;
        }

        let wake_dir = -entry_dir;
        let ref_axis = if wake_dir.y.abs() < 0.9 {
            Vec3::Y
        } else {
            Vec3::X
        };
        let right = wake_dir.cross(ref_axis).normalize_or_zero();
        let up = right.cross(wake_dir).normalize_or_zero();

        let scale = (vis_rad as f32 * 0.045).max(1.5e-4);
        let cone_len = scale * (2.6 + intensity * 2.2);
        let cone_rad = scale * (0.48 + intensity * 0.35);
        let nose = probe_world + entry_dir * (scale * 0.22);

        // 1. White-hot stagnation bow-shock cap
        let bow_color = Color::srgba(1.0, 0.94, 0.78, 0.95 * intensity);
        let mid_color = Color::srgba(1.0, 0.48, 0.10, 0.82 * intensity);
        let tail_color = Color::srgba(0.92, 0.22, 0.45, 0.55 * intensity);

        let struts = 8usize;
        for i in 0..struts {
            let phase = (i as f32) * TAU / (struts as f32) + elapsed * 3.0;
            let flutter = 1.0 + 0.14 * (elapsed * 19.0 + (i as f32) * 1.7).sin();
            let ring_offset = (right * phase.cos() + up * phase.sin()) * (cone_rad * flutter);
            let mid_pt = probe_world + wake_dir * (cone_len * 0.42) + ring_offset * 0.65;
            let tail_pt = probe_world + wake_dir * cone_len + ring_offset * 1.15;

            gizmos.line(nose, mid_pt, bow_color);
            gizmos.line(mid_pt, tail_pt, mid_color);
        }

        // 2. Trailing luminous ionization wake core
        let wake_end = probe_world + wake_dir * (cone_len * 2.4);
        gizmos.line(nose, probe_world + wake_dir * cone_len, bow_color);
        gizmos.line(
            probe_world + wake_dir * (cone_len * 0.6),
            wake_end,
            tail_color,
        );
    }
}
