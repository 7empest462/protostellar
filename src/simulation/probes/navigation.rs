use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;

use super::arrival::handle_probe_arrival;
use super::{FlightComputer, ProbeGuidanceMode, ProbeStatus, SpaceProbe};
use crate::game::ui::NotificationToast;
use crate::simulation::components::celestial::SpinState;
use crate::simulation::components::{
    BiosphereState, CelestialBody, Composition, Mass, PlanetaryClimate, Radius, SimPosition,
    SimVelocity, VolatileInventory,
};
use crate::simulation::resources::{SimTime, SimulationConfig};
use crate::utils::constants::{EARTH_MASS_SOLAR, G_ASTRO};

pub type NavigationTargetData<'a> = (
    Entity,
    &'a SimPosition,
    &'a SimVelocity,
    Option<&'a Mass>,
    Option<&'a Radius>,
    &'a CelestialBody,
    Option<&'a SpinState>,
    Option<&'a Composition>,
    Option<&'a PlanetaryClimate>,
    Option<&'a mut BiosphereState>,
    Option<&'a Transform>,
    Option<&'a VolatileInventory>,
    Option<&'a crate::simulation::biology::PlanetaryExpansionDirective>,
);

#[allow(
    clippy::too_many_arguments,
    reason = "Probe navigation coordinates kinematics, ballistic gravity, colony ark founding, and HUD toasts"
)]
pub fn probe_navigation_system(
    mut commands: Commands,
    mut probes: Query<(
        &mut SimVelocity,
        &mut SimPosition,
        &mut SpaceProbe,
        &mut FlightComputer,
        Option<&mut Radius>,
    )>,
    mut targets: Query<NavigationTargetData, Without<SpaceProbe>>,
    camera_query: Query<&crate::rendering::camera::PanOrbitCamera>,
    sim_time: Res<SimTime>,
    time_warp: Res<crate::simulation::resources::TimeWarp>,
    time: Option<Res<Time>>,
    config: Option<Res<SimulationConfig>>,
    opt_techs: Option<Res<crate::simulation::economy::UnlockedTechs>>,
    opt_expansion_policy: Option<Res<crate::simulation::biology::CivilizationExpansionPolicy>>,
    mut lineage: Option<ResMut<crate::simulation::interstellar::InterstellarLineage>>,
    mut toast: Option<ResMut<NotificationToast>>,
) {
    let is_paused = time_warp.is_paused && !time_warp.step_once;
    let dt = if is_paused {
        0.0
    } else {
        sim_time.current_dt_yr.max(0.0)
    };
    let real_dt_secs = if is_paused {
        0.0
    } else {
        time.as_deref().map_or(1.0 / 60.0, Time::delta_secs)
    };
    let surface_cam_active = camera_query.iter().any(|c| c.surface_horizon_mode);
    let rover_dt = if surface_cam_active { 0.0 } else { dt };
    let primary_star = resolve_primary_star_kinematics(&targets);
    let has_ballistic_in_transit = dt > 0.0
        && probes.iter().any(|(_, _, p, _, _)| {
            p.status == ProbeStatus::Transit
                && p.guidance_mode == ProbeGuidanceMode::BallisticTransfer
                && !p.deep_space_escape
                && !p.station_hold
        });
    let gravity_sources = if has_ballistic_in_transit {
        super::transfer::collect_ballistic_gravity_sources(&targets, primary_star)
    } else {
        Vec::new()
    };

    for (mut probe_vel, mut probe_pos, mut probe, mut computer, mut opt_rad) in probes.iter_mut() {
        if step_manual_override_probe(
            &mut probe_pos.0,
            &mut probe_vel.0,
            &mut probe,
            &mut computer,
            primary_star,
            dt,
            sim_time.elapsed_years,
            opt_techs.as_deref(),
        ) {
            continue;
        }

        retarget_probe_by_name_if_needed(&mut computer, &targets);

        if let Ok(target_item) = targets.get_mut(computer.target_entity) {
            step_targeted_probe(
                &mut commands,
                &mut probe_pos,
                &mut probe_vel,
                &mut probe,
                &mut computer,
                opt_rad.as_deref_mut(),
                target_item,
                primary_star,
                &gravity_sources,
                (dt, rover_dt, real_dt_secs, sim_time.elapsed_years),
                config.as_deref(),
                opt_techs.as_deref(),
                opt_expansion_policy.as_deref(),
                &mut lineage,
                &mut toast,
            );
        } else {
            step_signal_lost_probe(&mut probe_pos.0, probe_vel.0, &mut probe, &mut computer, dt);
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Steps a single probe targeting a live celestial body across transit, arrival, and orientation"
)]
fn step_targeted_probe(
    commands: &mut Commands,
    probe_pos: &mut SimPosition,
    probe_vel: &mut SimVelocity,
    probe: &mut SpaceProbe,
    computer: &mut FlightComputer,
    opt_rad: Option<&mut Radius>,
    (
        target_ent,
        target_pos,
        target_vel,
        opt_mass,
        target_radius,
        target_body,
        opt_spin,
        opt_comp,
        opt_climate,
        mut opt_bio,
        opt_transform,
        opt_vol,
        opt_directive,
    ): bevy::ecs::query::QueryItem<'_, '_, NavigationTargetData<'_>>,
    primary_star: (DVec3, DVec3, f64),
    gravity_sources: &[super::transfer::BallisticGravitySource],
    (dt, rover_dt, real_dt_secs, elapsed_years): (f64, f64, f32, f64),
    config: Option<&SimulationConfig>,
    opt_techs: Option<&crate::simulation::economy::UnlockedTechs>,
    opt_expansion_policy: Option<&crate::simulation::biology::CivilizationExpansionPolicy>,
    lineage: &mut Option<ResMut<crate::simulation::interstellar::InterstellarLineage>>,
    toast: &mut Option<ResMut<NotificationToast>>,
) {
    let distance = (target_pos.0 - probe_pos.0).length();
    let radius = target_radius.map_or(0.001, |r| r.0);
    let target_mass_solar = opt_mass.map_or(EARTH_MASS_SOLAR, |m| m.0);
    let vis_rad =
        resolve_target_visual_radius(opt_transform, radius, target_body.body_type, config);

    computer.distance_to_target = distance;
    computer.relative_speed = (probe_vel.0 - target_vel.0).length();

    let threshold = (vis_rad * 2.8).clamp(1e-6, 0.25);
    let arrived = step_probe_transit_phase(
        &mut probe_pos.0,
        &mut probe_vel.0,
        probe,
        computer,
        target_pos.0,
        target_vel.0,
        target_mass_solar,
        vis_rad,
        distance,
        threshold,
        primary_star,
        gravity_sources,
        dt,
        opt_techs,
    );

    if arrived {
        handle_probe_arrival(
            commands,
            target_ent,
            probe,
            computer,
            probe_pos,
            probe_vel,
            opt_rad,
            target_body.body_type,
            target_pos.0,
            target_vel.0,
            target_mass_solar,
            radius,
            vis_rad,
            rover_dt,
            real_dt_secs,
            elapsed_years,
            opt_spin,
            opt_comp,
            opt_climate,
            opt_vol,
            opt_directive,
            opt_expansion_policy,
            &mut opt_bio,
            lineage,
            toast,
        );
    }
    update_probe_orientation(
        probe,
        probe_pos.0,
        probe_vel.0,
        target_pos.0,
        target_vel.0,
        opt_spin,
        elapsed_years,
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Dispatches manual deep-space escape or heliocentric stationkeeping overrides"
)]
fn step_manual_override_probe(
    probe_pos: &mut DVec3,
    probe_vel: &mut DVec3,
    probe: &mut SpaceProbe,
    computer: &mut FlightComputer,
    primary_star: (DVec3, DVec3, f64),
    dt: f64,
    elapsed_years: f64,
    opt_techs: Option<&crate::simulation::economy::UnlockedTechs>,
) -> bool {
    if !probe.deep_space_escape && !probe.station_hold {
        return false;
    }
    if probe.deep_space_escape {
        step_deep_space_escape_probe(
            probe_pos,
            probe_vel,
            probe,
            computer,
            dt,
            elapsed_years,
            opt_techs,
        );
    } else {
        step_station_hold_probe(
            probe_pos,
            probe_vel,
            probe,
            computer,
            primary_star,
            dt,
            elapsed_years,
        );
    }
    true
}

#[allow(
    clippy::too_many_arguments,
    reason = "Routes probe transit step between ballistic N-body transfer and fast kinematic guidance"
)]
fn step_probe_transit_phase(
    probe_pos: &mut DVec3,
    probe_vel: &mut DVec3,
    probe: &mut SpaceProbe,
    computer: &mut FlightComputer,
    target_pos: DVec3,
    target_vel: DVec3,
    target_mass_solar: f64,
    vis_rad: f64,
    distance: f64,
    threshold: f64,
    primary_star: (DVec3, DVec3, f64),
    gravity_sources: &[super::transfer::BallisticGravitySource],
    dt: f64,
    opt_techs: Option<&crate::simulation::economy::UnlockedTechs>,
) -> bool {
    if distance <= threshold || probe.status != ProbeStatus::Transit {
        return true;
    }
    if dt <= 0.0 {
        return false;
    }
    if probe.guidance_mode == ProbeGuidanceMode::BallisticTransfer {
        super::transfer::step_ballistic_probe_nbody(
            probe_pos,
            probe_vel,
            probe,
            computer,
            target_pos,
            target_vel,
            target_mass_solar,
            vis_rad,
            primary_star,
            gravity_sources,
            dt,
        )
    } else {
        steer_probe_transit(
            probe_pos,
            probe_vel,
            target_pos,
            target_vel,
            distance,
            threshold,
            dt,
            probe.manual_speed_boost,
            opt_techs,
        )
    }
}

fn retarget_probe_by_name_if_needed(
    computer: &mut FlightComputer,
    targets: &Query<NavigationTargetData, Without<SpaceProbe>>,
) {
    if targets.get(computer.target_entity).is_err()
        && !computer.target_name.is_empty()
        && let Some((retarget_ent, ..)) = targets
            .iter()
            .find(|(_, _, _, _, _, b, ..)| b.name == computer.target_name)
    {
        computer.target_entity = retarget_ent;
    }
}

fn resolve_primary_star_kinematics(
    targets: &Query<NavigationTargetData, Without<SpaceProbe>>,
) -> (DVec3, DVec3, f64) {
    let mut best = (DVec3::ZERO, DVec3::ZERO, 1.0_f64);
    let mut best_mass = 0.0_f64;
    for (_, pos, vel, opt_m, _, body, ..) in targets.iter() {
        let m = opt_m.map_or(0.0, |mass| mass.0);
        if body.body_type.is_star_or_remnant() && m >= best_mass {
            best_mass = m;
            best = (pos.0, vel.0, m.max(0.08));
        }
    }
    best
}

fn resolve_target_visual_radius(
    opt_transform: Option<&Transform>,
    radius: f64,
    body_type: crate::simulation::components::BodyType,
    config: Option<&SimulationConfig>,
) -> f64 {
    opt_transform
        .map(|t| f64::from(t.scale.x))
        .filter(|&s| s.is_finite() && s > 1e-10 && !((s - 1.0).abs() < 1e-6 && radius < 0.25))
        .unwrap_or_else(|| {
            config.map_or(radius, |c| {
                f64::from(c.calc_visual_radius_for_type(radius, body_type))
            })
        })
}

fn step_station_hold_probe(
    probe_pos: &mut DVec3,
    probe_vel: &mut DVec3,
    probe: &mut SpaceProbe,
    computer: &mut FlightComputer,
    (star_pos, star_vel, star_mass): (DVec3, DVec3, f64),
    dt: f64,
    elapsed_years: f64,
) {
    probe.status = ProbeStatus::InOrbit;
    let rel = *probe_pos - star_pos;
    let hold_r = rel.length().max(0.05);
    let v_circ = (G_ASTRO * star_mass / hold_r).sqrt();
    let mut rad_dir = rel / hold_r;
    if !rad_dir.is_finite() || rad_dir.length_squared() < 0.5 {
        rad_dir = DVec3::X;
    }
    let mut tangent = DVec3::new(-rad_dir.z, 0.0, rad_dir.x).normalize_or(DVec3::Z);
    if dt > 0.0 {
        let next_rel = (rel + tangent * (v_circ * dt)).normalize_or(rad_dir) * hold_r;
        rad_dir = (next_rel / hold_r).normalize_or(DVec3::X);
        tangent = DVec3::new(-rad_dir.z, 0.0, rad_dir.x).normalize_or(DVec3::Z);
        *probe_pos = star_pos + next_rel;
    }
    *probe_vel = star_vel + tangent * v_circ;
    computer.distance_to_target = 0.0;
    computer.relative_speed = 0.0;
    update_probe_orientation(
        probe,
        *probe_pos,
        *probe_vel,
        star_pos,
        star_vel,
        None,
        elapsed_years,
    );
}

fn step_signal_lost_probe(
    probe_pos: &mut DVec3,
    probe_vel: DVec3,
    probe: &mut SpaceProbe,
    computer: &mut FlightComputer,
    dt: f64,
) {
    if probe.status != ProbeStatus::Transit || !probe.latest_assay.starts_with("Target signal lost")
    {
        probe.status = ProbeStatus::Transit;
        computer.distance_to_target = 0.0;
        probe.latest_assay = format!(
            "Target signal lost (\"{}\" merged or disrupted); continuing deep-space trajectory",
            computer.target_name
        );
    }
    if dt > 0.0 {
        *probe_pos += probe_vel * dt;
    }
}

fn step_deep_space_escape_probe(
    probe_pos: &mut DVec3,
    probe_vel: &mut DVec3,
    probe: &mut SpaceProbe,
    computer: &mut FlightComputer,
    dt: f64,
    elapsed_years: f64,
    opt_techs: Option<&crate::simulation::economy::UnlockedTechs>,
) {
    probe.status = ProbeStatus::Transit;
    let r_len = probe_pos.length();
    let out_dir = if r_len > 1e-8 {
        *probe_pos / r_len
    } else {
        DVec3::X
    };
    let mut escape_speed = 12.0 + probe.manual_speed_boost.clamp(0.0, 40.0);
    if let Some(techs) = opt_techs {
        if techs.has(crate::simulation::economy::TechnologyId::AntimatterDrive) {
            escape_speed *= 3.0;
        } else if techs.has(crate::simulation::economy::TechnologyId::IonDrive) {
            escape_speed *= 1.75;
        }
    }
    let final_speed = escape_speed.max(probe_vel.dot(out_dir));
    *probe_vel = out_dir * final_speed;
    if dt > 0.0 {
        *probe_pos += *probe_vel * dt;
    }
    computer.distance_to_target = (200.0 - probe_pos.length()).max(0.0);
    computer.relative_speed = final_speed;
    update_probe_orientation(
        probe,
        *probe_pos,
        *probe_vel,
        *probe_pos + out_dir * 10.0,
        DVec3::ZERO,
        None,
        elapsed_years,
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Probe transit guidance integrates relative velocity, manual boost, and tech multipliers"
)]
fn steer_probe_transit(
    probe_pos: &mut DVec3,
    probe_vel: &mut DVec3,
    target_pos: DVec3,
    target_vel: DVec3,
    distance: f64,
    threshold: f64,
    dt: f64,
    manual_speed_boost: f64,
    opt_techs: Option<&crate::simulation::economy::UnlockedTechs>,
) -> bool {
    let drifted_probe_pos = *probe_pos + target_vel * dt;
    let rel_to_target = target_pos - drifted_probe_pos;
    let rel_distance = rel_to_target.length();
    let effective_dist = distance.min(rel_distance);

    let mut cruise_speed =
        (effective_dist * 6.0).clamp(0.8, 5.0) + manual_speed_boost.clamp(0.0, 40.0);

    // Apply propulsion speed bonuses if researched in Tech Tree
    if let Some(techs) = opt_techs {
        if techs.has(crate::simulation::economy::TechnologyId::AntimatterDrive) {
            cruise_speed = (cruise_speed * 4.5).clamp(1.8, 22.5);
        } else if techs.has(crate::simulation::economy::TechnologyId::IonDrive) {
            cruise_speed = (cruise_speed * 2.0).clamp(1.2, 10.0);
        }
    }

    let dir = if rel_to_target.length_squared() > 1e-12 {
        rel_to_target / rel_distance
    } else {
        DVec3::X
    };

    let brake_zone = threshold * 3.5;
    let speed_multiplier = if rel_distance < brake_zone {
        ((rel_distance - threshold) / (brake_zone - threshold).max(1e-6)).clamp(0.45, 1.0)
    } else {
        1.0
    };

    let desired_speed = cruise_speed * speed_multiplier;
    let desired_vel = target_vel + dir * desired_speed;

    // If a single frame step at desired closing speed reaches the target, capture directly
    if rel_distance <= threshold || desired_speed * dt >= rel_distance - threshold * 0.5 {
        *probe_vel = desired_vel;
        *probe_pos = target_pos - dir * (threshold * 0.5);
        return true;
    }

    let steer_rate = if rel_distance < threshold * 6.0 {
        240.0
    } else {
        40.0
    };
    let mut steer_factor = 1.0 - (-dt * steer_rate).exp();
    if rel_distance < threshold * 6.0 {
        steer_factor = steer_factor.clamp(0.45, 1.0);
    }
    *probe_vel = probe_vel.lerp(desired_vel, steer_factor);

    let old_pos = *probe_pos;
    *probe_pos += *probe_vel * dt;

    let new_to_target = target_pos - *probe_pos;
    if new_to_target.length() <= threshold {
        return true;
    }

    let rel_vel = *probe_vel - target_vel;
    let rel_ray = rel_vel * dt;
    let rel_ray_len = rel_ray.length();
    if rel_ray_len > 1e-10 {
        let rel_ray_dir = rel_ray / rel_ray_len;
        let old_target_pos = target_pos - target_vel * dt;
        let old_rel_pos = old_pos - old_target_pos;

        let t = -old_rel_pos.dot(rel_ray_dir);
        if t > 0.0 && t < rel_ray_len {
            let closest_rel = old_rel_pos + rel_ray_dir * t;
            if closest_rel.length() <= threshold {
                *probe_pos = target_pos + closest_rel;
                return true;
            }
        }
    }

    false
}

pub fn compute_planet_spin_frame(opt_spin: Option<&SpinState>, elapsed_years: f64) -> (DVec3, f64) {
    let spin_dir = if let Some(spin) = opt_spin {
        if spin.spin_vector.length_squared() > 1e-12
            && (spin.spin_vector.x.abs() > 1e-6
                || spin.spin_vector.z.abs() > 1e-6
                || spin.spin_vector.y < 0.0)
        {
            spin.spin_vector.normalize()
        } else {
            let tilt_rad = spin.axial_tilt_degrees.to_radians();
            DVec3::new(tilt_rad.sin(), tilt_rad.cos(), 0.0)
        }
    } else {
        DVec3::new(0.08_f64.sin(), 0.08_f64.cos(), 0.0)
    };

    let spin_angle = if let Some(spin) = opt_spin {
        // Avoid double-negating retrograde rotation if the 3D spin axis is already inverted (y < 0)
        let sign = if spin.rotation_period_hours < 0.0 && spin_dir.y >= 0.0 {
            -1.0
        } else {
            1.0
        };
        let rotations_per_year = sign * 8766.0 / spin.rotation_period_hours.abs().max(0.01);
        (elapsed_years * rotations_per_year * std::f64::consts::TAU) % std::f64::consts::TAU
    } else {
        (elapsed_years * 100.0 * std::f64::consts::TAU) % std::f64::consts::TAU
    };

    (spin_dir, spin_angle)
}

fn update_probe_orientation(
    probe: &mut SpaceProbe,
    probe_pos: DVec3,
    probe_vel: DVec3,
    target_pos: DVec3,
    target_vel: DVec3,
    opt_spin: Option<&SpinState>,
    elapsed_years: f64,
) {
    match probe.status {
        ProbeStatus::Transit => {
            if probe_vel.length_squared() > 1e-10 {
                let fwd = probe_vel.normalize();
                probe.orientation = DQuat::from_rotation_arc(DVec3::NEG_Z, fwd);
            }
        }
        ProbeStatus::Landed => {
            let up = (probe_pos - target_pos).normalize_or_zero();
            if let Some(heading_unspun) = probe.rover_heading_unspun {
                let (spin_dir, spin_angle) = compute_planet_spin_frame(opt_spin, elapsed_years);
                let world_heading = (DQuat::from_axis_angle(spin_dir, spin_angle) * heading_unspun)
                    .normalize_or_zero();
                let right = world_heading.cross(up).normalize_or_zero();
                if right.length_squared() > 0.5 {
                    let fwd = up.cross(right).normalize_or_zero();
                    let rot_mat = bevy::math::DMat3::from_cols(right, up, -fwd);
                    probe.orientation = DQuat::from_mat3(&rot_mat);
                    return;
                }
            }
            probe.orientation = DQuat::from_rotation_arc(DVec3::Y, up);
        }
        ProbeStatus::InOrbit => {
            let fwd = (probe_vel - target_vel).normalize_or_zero();
            let up = (probe_pos - target_pos).normalize_or_zero();
            let right = up.cross(fwd).normalize_or_zero();
            let actual_fwd = right.cross(up).normalize_or_zero();

            let rot_mat = bevy::math::DMat3::from_cols(-right, up, -actual_fwd);
            probe.orientation = DQuat::from_mat3(&rot_mat);
        }
    }
}
