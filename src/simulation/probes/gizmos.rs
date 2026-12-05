//! 3D navigation beacons, trajectory guidelines, rover surface traverse trails,
//! and Raman laser core-drill gizmos for deployed `SpaceProbe` vessels.

use bevy::prelude::*;

use crate::simulation::components::{CelestialBody, Radius, SimPosition};
use crate::simulation::resources::{PlayerInteractionState, SimulationConfig};

use super::{FlightComputer, ProbeStatus, ProbeType, SpaceProbe, navigation};

type GizmoTargetQueryData<'a> = (
    &'a SimPosition,
    Option<&'a Radius>,
    &'a CelestialBody,
    Option<&'a crate::simulation::components::celestial::SpinState>,
    Option<&'a Transform>,
);

/// Renders persistent glowing beacons, trajectory guidelines, rover surface trails, and targeting reticles.
pub fn draw_probe_navigation_gizmos(
    mut gizmos: Gizmos,
    probes: Query<(Entity, &SimPosition, &SpaceProbe, &FlightComputer)>,
    targets: Query<GizmoTargetQueryData, Without<SpaceProbe>>,
    player_state: Option<Res<PlayerInteractionState>>,
    camera_query: Query<
        (
            &Transform,
            Option<&crate::rendering::camera::PanOrbitCamera>,
        ),
        With<Camera>,
    >,
    sim_time: Option<Res<crate::simulation::resources::SimTime>>,
    config: Option<Res<SimulationConfig>>,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
) {
    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let (cam_pos, is_surface_cam) =
        camera_query
            .iter()
            .next()
            .map_or((None, false), |(t, opt_cam)| {
                (
                    Some(t.translation),
                    opt_cam.is_some_and(|c| c.surface_horizon_mode),
                )
            });
    let visual_time = sim_time.as_deref().map_or(0.0, |st| st.visual_time_secs);
    let elapsed_years = sim_time.as_deref().map_or(0.0, |st| st.elapsed_years);

    for (probe_ent, pos, probe, computer) in probes.iter() {
        let probe_vec = origin.to_render(pos.0);
        let cam_dist = cam_pos.map_or(20.0, |cp| cp.distance(probe_vec));
        let is_selected = player_state
            .as_ref()
            .is_some_and(|ps| ps.selected_entity == Some(probe_ent));
        let hide_orbital_beacon = is_surface_cam && probe.status == ProbeStatus::Landed;

        // Vibrant neon palette: Cyan for Orbiters, Amber-Gold for Rovers, Emerald-Gold for Arks, Teal for Terraformers
        let (main_color, glow_color) = match probe.probe_type {
            ProbeType::Orbiter => (
                Color::srgb(0.2, 0.9, 1.0),
                Color::srgba(0.2, 0.9, 1.0, 0.45),
            ),
            ProbeType::Rover => (
                Color::srgb(1.0, 0.75, 0.2),
                Color::srgba(1.0, 0.75, 0.2, 0.45),
            ),
            ProbeType::ColonyArk => (
                Color::srgb(0.25, 1.0, 0.55),
                Color::srgba(0.25, 1.0, 0.55, 0.55),
            ),
            ProbeType::TerraformerShip => (
                Color::srgb(0.35, 0.95, 0.85),
                Color::srgba(0.35, 0.95, 0.85, 0.50),
            ),
            ProbeType::InterstellarArk => (
                Color::srgb(1.0, 0.88, 0.35),
                Color::srgba(1.0, 0.88, 0.35, 0.65),
            ),
        };

        let pulse = (visual_time * 4.0).sin() * 0.15 + 1.0;
        let min_beacon = if cam_dist < 0.05 { 1e-6 } else { 0.012 };
        let beacon_r = (cam_dist * 0.022 * pulse).clamp(min_beacon, 2.5);

        let to_cam = cam_pos.map_or(Vec3::Y, |cp| (cp - probe_vec).normalize_or_zero());
        let billboard_rot = if to_cam.length_squared() > 1e-6 {
            Quat::from_rotation_arc(Vec3::Z, to_cam)
        } else {
            Quat::IDENTITY
        };

        if !hide_orbital_beacon {
            draw_probe_billboard_beacon(
                &mut gizmos,
                probe_vec,
                billboard_rot,
                beacon_r,
                cam_dist,
                main_color,
                glow_color,
            );
        }

        if let Ok((target_pos, opt_rad, target_body, opt_spin, opt_transform)) =
            targets.get(computer.target_entity)
        {
            let target_vec = origin.to_render(target_pos.0);
            let line_color = match probe.status {
                ProbeStatus::Transit => main_color,
                ProbeStatus::InOrbit => Color::srgba(0.3, 1.0, 0.5, 0.6),
                ProbeStatus::Landed => Color::srgba(1.0, 0.8, 0.3, 0.6),
            };
            gizmos.line(probe_vec, target_vec, line_color);

            if probe.status == ProbeStatus::Landed && probe.probe_type == ProbeType::Rover {
                let rad = opt_rad.map_or(0.001, |r| r.0);
                let vis_rad = opt_transform
                    .map(|t| t.scale.x)
                    .filter(|&s| s > 1e-10)
                    .unwrap_or_else(|| {
                        config.as_ref().map_or(rad as f32, |c| {
                            c.calc_visual_radius_for_type(rad, target_body.body_type)
                        })
                    });
                draw_rover_surface_trail_gizmos(
                    &mut gizmos,
                    probe,
                    probe_vec,
                    target_vec,
                    vis_rad,
                    beacon_r,
                    elapsed_years,
                    visual_time,
                    opt_spin,
                );
            }
        }

        if is_selected && !hide_orbital_beacon {
            let select_r = beacon_r * 1.5;
            gizmos.circle(
                Isometry3d::new(probe_vec, billboard_rot),
                select_r,
                Color::srgb(1.0, 1.0, 1.0),
            );
            gizmos.circle(
                Isometry3d::new(probe_vec, billboard_rot),
                select_r * 1.15,
                Color::srgba(1.0, 1.0, 1.0, 0.4),
            );
        }
    }
}

fn draw_probe_billboard_beacon(
    gizmos: &mut Gizmos,
    probe_vec: Vec3,
    billboard_rot: Quat,
    beacon_r: f32,
    cam_dist: f32,
    main_color: Color,
    glow_color: Color,
) {
    gizmos.circle(
        Isometry3d::new(probe_vec, billboard_rot),
        beacon_r,
        main_color,
    );
    gizmos.circle(
        Isometry3d::new(probe_vec, billboard_rot),
        beacon_r * 0.55,
        glow_color,
    );

    gizmos.circle(
        Isometry3d::new(
            probe_vec,
            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
        ),
        beacon_r * 0.85,
        glow_color,
    );
    gizmos.circle(
        Isometry3d::new(probe_vec, Quat::IDENTITY),
        beacon_r * 0.85,
        glow_color,
    );

    let right = billboard_rot * Vec3::X;
    let up = billboard_rot * Vec3::Y;
    let tick_len = beacon_r * 0.45;
    gizmos.line(
        probe_vec - right * (beacon_r + tick_len),
        probe_vec + right * (beacon_r + tick_len),
        main_color,
    );
    gizmos.line(
        probe_vec - up * (beacon_r + tick_len),
        probe_vec + up * (beacon_r + tick_len),
        main_color,
    );

    let min_beacon_h = if cam_dist < 0.05 { 0.0004 } else { 0.05 };
    let beacon_h = (cam_dist * 0.08).clamp(min_beacon_h, 8.0);
    gizmos.line(probe_vec, probe_vec + Vec3::Y * beacon_h, glow_color);
    gizmos.sphere(
        Isometry3d::from_translation(probe_vec + Vec3::Y * beacon_h),
        beacon_r * 0.25,
        main_color,
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Rover surface traverse trail and laser spectrometer gizmo helper"
)]
fn draw_rover_surface_trail_gizmos(
    gizmos: &mut Gizmos,
    probe: &SpaceProbe,
    probe_vec: Vec3,
    target_vec: Vec3,
    vis_rad: f32,
    beacon_r: f32,
    elapsed_years: f64,
    visual_time: f32,
    opt_spin: Option<&crate::simulation::components::celestial::SpinState>,
) {
    let (spin_dir, spin_angle) = navigation::compute_planet_spin_frame(opt_spin, elapsed_years);
    let spin_rot = Quat::from_axis_angle(spin_dir.as_vec3(), spin_angle as f32);
    let surface_r = vis_rad * 1.009;

    // 1. Render breadcrumb traverse trail rotating with the planetary crust
    for pair in probe.traverse_trail_unspun.windows(2) {
        if let (Some(u0), Some(u1)) = (pair.first(), pair.get(1)) {
            let p0 = target_vec + (spin_rot * u0.as_vec3()) * surface_r;
            let p1 = target_vec + (spin_rot * u1.as_vec3()) * surface_r;
            gizmos.line(p0, p1, Color::srgba(1.0, 0.82, 0.25, 0.88));
            gizmos.sphere(
                Isometry3d::from_translation(p0),
                (beacon_r * 0.10).max(vis_rad * 0.015),
                Color::srgba(0.3, 1.0, 0.75, 0.75),
            );
        }
    }
    if let Some(last_unspun) = probe.traverse_trail_unspun.last() {
        let p_last = target_vec + (spin_rot * last_unspun.as_vec3()) * surface_r;
        gizmos.line(p_last, probe_vec, Color::srgba(1.0, 0.90, 0.40, 0.95));
    }

    // 2. Render pulsing Raman laser core-drill beam into the planetary regolith
    if (visual_time * 6.0).sin() > -0.2 {
        let surf_norm = (probe_vec - target_vec).normalize_or_zero();
        let drill_target = target_vec + surf_norm * (vis_rad * 0.992);
        gizmos.line(
            probe_vec + surf_norm * (beacon_r * 0.15),
            drill_target,
            Color::srgba(0.2, 1.0, 0.85, 0.90),
        );
    }
}
