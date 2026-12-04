//! 3D procedural gizmo visuals for Milestone 16 Orbital Megastructure Upgrades:
//! - **Space Elevator**: Equatorial carbon-nanotube tether rising to the GEO counterweight hub
//!   with ascending/descending climber glints (visible from both orbital and Surface Horizon views).
//! - **Ringworld Segments**: Sunlit golden-emerald habitat arcs with inner shadow-square bands.
//! - **Dyson Power Beaming**: Collimated amber-cyan microwave/laser beam warming a target world.

use std::f32::consts::TAU;

use bevy::prelude::*;

use crate::rendering::origin::RenderOrigin;
use crate::simulation::components::celestial::{
    CelestialBody, CentralStar, Radius, SimPosition, SpinState,
};
use crate::simulation::economy::{DysonPowerBeam, RingworldSegments, SpaceElevator};
use crate::simulation::probes::navigation::compute_planet_spin_frame;
use crate::simulation::resources::{
    DiagnosticOverlayMode, PlayerInteractionState, SimTime, SimulationConfig,
};

/// Draws Space Elevators, Ringworld Segments, and active Dyson Power Beams.
#[allow(
    clippy::type_complexity,
    reason = "Megastructure upgrade renderer reads elevators, stars with ringworlds/beams, and target world transforms"
)]
pub fn draw_megastructure_upgrades_gizmos(
    mut gizmos: Gizmos,
    time: Res<Time>,
    sim_time: Option<Res<SimTime>>,
    config: Res<SimulationConfig>,
    player_state: Res<PlayerInteractionState>,
    opt_origin: Option<Res<RenderOrigin>>,
    elevators_query: Query<(
        &SimPosition,
        &Radius,
        &CelestialBody,
        Option<&SpinState>,
        Option<&Transform>,
        &SpaceElevator,
    )>,
    stars_query: Query<
        (
            &SimPosition,
            Option<&RingworldSegments>,
            Option<&DysonPowerBeam>,
        ),
        With<CentralStar>,
    >,
    targets_query: Query<(&SimPosition, &Radius, &CelestialBody, Option<&Transform>)>,
) {
    if player_state.overlay_mode == DiagnosticOverlayMode::Hidden {
        return;
    }

    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let elapsed = time.elapsed_secs();
    let elapsed_years = sim_time.as_deref().map_or(0.0, |st| st.elapsed_years);

    // 1. Space Elevators (equatorial tether + GEO counterweight hub + climber pulse)
    for (pos, rad, body, opt_spin, opt_tf, elev) in elevators_query.iter() {
        if elev.completion_fraction <= 0.01 {
            continue;
        }
        let planet_pos = origin.to_render(pos.0);
        let vis_rad = opt_tf
            .map(|tf| tf.scale.x)
            .filter(|&r| r > 1e-7)
            .unwrap_or_else(|| config.calc_visual_radius_for_type(rad.0, body.body_type))
            .max(1e-6);

        let (spin_dir, spin_angle) = compute_planet_spin_frame(opt_spin, elapsed_years);
        let spin_rot = Quat::from_axis_angle(spin_dir.as_vec3(), spin_angle as f32);
        let eq_local = Vec3::new(
            elev.anchor_longitude_rad.cos(),
            0.0,
            elev.anchor_longitude_rad.sin(),
        );
        let tether_dir = (spin_rot * eq_local).normalize_or_zero();
        if tether_dir.length_squared() < 0.5 {
            continue;
        }

        let geo_mult = 1.0
            + (elev.geostationary_ratio - 1.0).clamp(1.2, 6.0) * 0.55 * elev.completion_fraction;
        let anchor_pt = planet_pos + tether_dir * vis_rad;
        let hub_pt = planet_pos + tether_dir * (vis_rad * geo_mult);

        // Carbon-nanotube tether ribbon
        gizmos.line(anchor_pt, hub_pt, Color::srgba(0.55, 0.92, 1.0, 0.92));

        // Ascending & descending climber car glints
        let climb_t = (elapsed * 0.22).fract();
        let climber_pt = anchor_pt.lerp(hub_pt, climb_t);
        let climber_tip = anchor_pt.lerp(hub_pt, (climb_t + 0.04).min(1.0));
        gizmos.line(climber_pt, climber_tip, Color::srgba(1.0, 0.92, 0.55, 0.98));

        // Geostationary counterweight station ring
        let hub_rad = (vis_rad * 0.14).max(1e-5);
        if let Ok(hub_dir) = Dir3::new(tether_dir) {
            let iso = Isometry3d::new(hub_pt, Quat::from_rotation_arc(Vec3::Z, hub_dir.as_vec3()));
            gizmos.circle(iso, hub_rad, Color::srgba(1.0, 0.84, 0.35, 0.95));
        }
    }

    // 2. Ringworld Segments & Dyson Power Beaming
    for (star_pos, opt_rw, opt_beam) in stars_query.iter() {
        let star_world = origin.to_render(star_pos.0);

        if let Some(rw) = opt_rw
            && rw.segment_count > 0
        {
            draw_ringworld_arcs(&mut gizmos, star_world, rw, elapsed);
        }

        if let Some(beam) = opt_beam
            && beam.is_active
            && let Some(target_ent) = beam.target_entity
            && let Ok((t_pos, t_rad, t_body, opt_tf)) = targets_query.get(target_ent)
        {
            let target_world = origin.to_render(t_pos.0);
            let target_vis_r = opt_tf
                .map(|tf| tf.scale.x)
                .filter(|&r| r > 1e-7)
                .unwrap_or_else(|| config.calc_visual_radius_for_type(t_rad.0, t_body.body_type))
                .max(1e-6);
            draw_dyson_power_beam(&mut gizmos, star_world, target_world, target_vis_r, elapsed);
        }
    }
}

fn draw_ringworld_arcs(
    gizmos: &mut Gizmos,
    star_world: Vec3,
    rw: &RingworldSegments,
    elapsed: f32,
) {
    let r = rw.orbital_radius_au as f32;
    let shadow_r = r * 0.72;
    let rot_phase = elapsed * 0.04;
    let seg_angle = TAU / 12.0;
    let steps_per_seg = 10usize;
    let strip_col = Color::srgba(0.35, 0.95, 0.65, 0.90);
    let rim_col = Color::srgba(1.0, 0.85, 0.38, 0.85);
    let shadow_col = Color::srgba(0.35, 0.42, 0.55, 0.65);

    for seg in 0..usize::from(rw.segment_count.min(12)) {
        let a0 = rot_phase + (seg as f32) * seg_angle;
        let a1 = a0 + seg_angle * 0.92;
        for step in 0..steps_per_seg {
            let t0 = (step as f32) / (steps_per_seg as f32);
            let t1 = ((step + 1) as f32) / (steps_per_seg as f32);
            let th0 = a0 + (a1 - a0) * t0;
            let th1 = a0 + (a1 - a0) * t1;

            let p0 = star_world + Vec3::new(r * th0.cos(), 0.0, r * th0.sin());
            let p1 = star_world + Vec3::new(r * th1.cos(), 0.0, r * th1.sin());
            gizmos.line(p0, p1, strip_col);

            let rim_h = (r * 0.015).max(0.004);
            gizmos.line(p0 + Vec3::Y * rim_h, p1 + Vec3::Y * rim_h, rim_col);
            gizmos.line(p0 - Vec3::Y * rim_h, p1 - Vec3::Y * rim_h, rim_col);

            // Inner shadow-square arc on alternating sub-steps
            if step % 2 == 0 {
                let s0 = star_world + Vec3::new(shadow_r * th0.cos(), 0.0, shadow_r * th0.sin());
                let s1 = star_world + Vec3::new(shadow_r * th1.cos(), 0.0, shadow_r * th1.sin());
                gizmos.line(s0, s1, shadow_col);
            }
        }
    }
}

fn draw_dyson_power_beam(
    gizmos: &mut Gizmos,
    star_world: Vec3,
    target_world: Vec3,
    target_vis_r: f32,
    elapsed: f32,
) {
    let dir = (target_world - star_world).normalize_or_zero();
    if dir.length_squared() < 0.5 {
        return;
    }
    let pulse = 0.78 + 0.22 * (elapsed * 7.5).sin();
    let core_col = Color::srgba(1.0, 0.92, 0.55, 0.95 * pulse);
    let sheath_col = Color::srgba(0.35, 0.88, 1.0, 0.65 * pulse);

    // Core collimated energy beam
    gizmos.line(star_world, target_world, core_col);

    // Flanking cyan laser sheath lines
    let ref_axis = if dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let right = dir.cross(ref_axis).normalize_or_zero();
    let up = right.cross(dir).normalize_or_zero();
    let beam_w = (target_vis_r * 0.25).max(2e-4);
    for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        let off = (right * dx + up * dy) * beam_w;
        gizmos.line(star_world + off * 0.35, target_world + off, sheath_col);
    }

    // Receiver thermal halo ring around the target world
    if let Ok(beam_dir) = Dir3::new(dir) {
        let iso = Isometry3d::new(
            target_world,
            Quat::from_rotation_arc(Vec3::Z, beam_dir.as_vec3()),
        );
        gizmos.circle(
            iso,
            target_vis_r * 1.35,
            Color::srgba(1.0, 0.72, 0.25, 0.85 * pulse),
        );
    }
}
