use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;

use super::transfer::synthesize_probe_assay;
use super::{FlightComputer, ProbeGuidanceMode, ProbeStatus, ProbeType, SpaceProbe};
use crate::game::ui::NotificationToast;
use crate::simulation::components::celestial::SpinState;
use crate::simulation::components::{
    BiosphereState, CelestialBody, Composition, Mass, PlanetaryClimate, Radius, SimPosition,
    SimVelocity, VolatileInventory,
};
use crate::simulation::resources::{SimTime, SimulationConfig};
use crate::utils::constants::{AU_TO_KM, EARTH_MASS_SOLAR, G_ASTRO};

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

        if let Ok((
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
        )) = targets.get_mut(computer.target_entity)
        {
            let distance = (target_pos.0 - probe_pos.0).length();
            let radius = target_radius.map_or(0.001, |r| r.0);
            let target_mass_solar = opt_mass.map_or(EARTH_MASS_SOLAR, |m| m.0);
            let vis_rad = resolve_target_visual_radius(
                opt_transform,
                radius,
                target_body.body_type,
                config.as_deref(),
            );

            computer.distance_to_target = distance;
            computer.relative_speed = (probe_vel.0 - target_vel.0).length();

            let threshold = (vis_rad * 2.8).clamp(1e-6, 0.25);
            let arrived = step_probe_transit_phase(
                &mut probe_pos.0,
                &mut probe_vel.0,
                &mut probe,
                &mut computer,
                target_pos.0,
                target_vel.0,
                target_mass_solar,
                vis_rad,
                distance,
                threshold,
                primary_star,
                &gravity_sources,
                dt,
                opt_techs.as_deref(),
            );

            if arrived {
                handle_probe_arrival(
                    &mut commands,
                    target_ent,
                    &mut probe,
                    &computer,
                    &mut probe_pos,
                    &mut probe_vel,
                    opt_rad.as_deref_mut(),
                    target_body.body_type,
                    target_pos.0,
                    target_vel.0,
                    target_mass_solar,
                    radius,
                    vis_rad,
                    rover_dt,
                    real_dt_secs,
                    sim_time.elapsed_years,
                    opt_spin,
                    opt_comp,
                    opt_climate,
                    opt_vol,
                    opt_directive,
                    opt_expansion_policy.as_deref(),
                    &mut opt_bio,
                    &mut toast,
                );
            }
            update_probe_orientation(
                &mut probe,
                probe_pos.0,
                probe_vel.0,
                target_pos.0,
                target_vel.0,
                opt_spin,
                sim_time.elapsed_years,
            );
        } else {
            step_signal_lost_probe(&mut probe_pos.0, probe_vel.0, &mut probe, &mut computer, dt);
        }
    }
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

#[allow(
    clippy::too_many_arguments,
    reason = "Arrival dispatcher routes to orbiter or rover surface navigation helpers"
)]
fn handle_probe_arrival(
    commands: &mut Commands,
    target_entity: Entity,
    probe: &mut SpaceProbe,
    computer: &FlightComputer,
    probe_pos: &mut SimPosition,
    probe_vel: &mut SimVelocity,
    opt_rad: Option<&mut Radius>,
    target_body_type: crate::simulation::components::BodyType,
    target_pos: DVec3,
    target_vel: DVec3,
    target_mass_solar: f64,
    physical_rad_au: f64,
    vis_rad: f64,
    dt: f64,
    real_dt_secs: f32,
    elapsed_years: f64,
    opt_spin: Option<&SpinState>,
    opt_comp: Option<&Composition>,
    opt_climate: Option<&PlanetaryClimate>,
    opt_vol: Option<&VolatileInventory>,
    opt_directive: Option<&crate::simulation::biology::PlanetaryExpansionDirective>,
    opt_policy: Option<&crate::simulation::biology::CivilizationExpansionPolicy>,
    opt_bio: &mut Option<Mut<'_, BiosphereState>>,
    toast: &mut Option<ResMut<NotificationToast>>,
) {
    let is_giant_world = matches!(
        target_body_type,
        crate::simulation::components::BodyType::GasGiant
            | crate::simulation::components::BodyType::IceGiant
    ) || opt_comp.is_some_and(|c| c.normalized().gas_frac > 0.20);
    if is_giant_world && probe.probe_type == ProbeType::Rover {
        probe.probe_type = ProbeType::Orbiter;
    }

    let just_arrived = probe.status == ProbeStatus::Transit;
    let to_target = if just_arrived {
        target_pos - probe_pos.0
    } else {
        let old_target_pos = target_pos - target_vel * dt;
        old_target_pos - probe_pos.0
    };

    match probe.probe_type {
        ProbeType::Orbiter | ProbeType::TerraformerShip => {
            handle_orbiter_arrival(
                probe,
                computer,
                probe_pos,
                probe_vel,
                target_pos,
                target_vel,
                to_target,
                target_mass_solar,
                physical_rad_au,
                vis_rad,
                elapsed_years,
                just_arrived,
                opt_comp,
                opt_climate,
                opt_bio,
                toast,
            );
            if just_arrived && probe.probe_type == ProbeType::TerraformerShip {
                probe.latest_assay = format!(
                    "Terraformer Vanguard on station around {}: atmospheric processors & orbital mirrors active!",
                    computer.target_name
                );
                if let Some(t) = toast {
                    t.message = format!(
                        "🌱 Terraformer #{} entered orbit around {} — accelerating planetary terraforming (3×)!",
                        probe.id, computer.target_name
                    );
                    t.timer = 6.0;
                }
            }
        }
        ProbeType::ColonyArk => {
            handle_orbiter_arrival(
                probe,
                computer,
                probe_pos,
                probe_vel,
                target_pos,
                target_vel,
                to_target,
                target_mass_solar,
                physical_rad_au,
                vis_rad,
                elapsed_years,
                just_arrived,
                opt_comp,
                opt_climate,
                opt_bio,
                toast,
            );
            if just_arrived && !is_giant_world {
                let surface_temp =
                    opt_climate.map_or(280.0_f64, |c| f64::from(c.surface_temperature_k));
                let has_water = opt_vol.is_some_and(|v| v.ocean_coverage_frac > 0.05);
                crate::simulation::biology::establish_colony_from_ark(
                    commands,
                    target_entity,
                    &computer.target_name,
                    elapsed_years,
                    surface_temp,
                    has_water,
                    opt_bio.as_deref(),
                    opt_directive,
                    opt_policy,
                    toast,
                );
                probe.latest_assay = format!(
                    "Colony Ark #{} settled {} — orbital station & surface colony hub online",
                    probe.id, computer.target_name
                );
            }
        }
        ProbeType::Rover => handle_rover_arrival_and_traverse(
            probe,
            computer,
            probe_pos,
            probe_vel,
            target_pos,
            target_vel,
            to_target,
            physical_rad_au,
            vis_rad,
            dt,
            real_dt_secs,
            elapsed_years,
            just_arrived,
            opt_spin,
            opt_comp,
            opt_climate,
            opt_bio,
            toast,
        ),
    }

    if probe.status == ProbeStatus::Landed
        && let Some(r) = opt_rad
        && r.0 > 1e-10
    {
        r.0 = 1.0e-11;
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Orbital insertion and remote-sensing spectrometry helper"
)]
fn handle_orbiter_arrival(
    probe: &mut SpaceProbe,
    computer: &FlightComputer,
    probe_pos: &mut SimPosition,
    probe_vel: &mut SimVelocity,
    target_pos: DVec3,
    target_vel: DVec3,
    to_target: DVec3,
    target_mass_solar: f64,
    physical_rad_au: f64,
    vis_rad: f64,
    elapsed_years: f64,
    just_arrived: bool,
    opt_comp: Option<&Composition>,
    opt_climate: Option<&PlanetaryClimate>,
    opt_bio: &mut Option<Mut<'_, BiosphereState>>,
    toast: &mut Option<ResMut<NotificationToast>>,
) {
    probe.status = ProbeStatus::InOrbit;
    let min_orbit_au = (physical_rad_au.max(1e-6) * 1.45).max(1.5e-5);
    let target_orbit_distance = (vis_rad * 1.6).clamp(min_orbit_au, 0.20);
    let gm = (G_ASTRO * target_mass_solar.max(1e-12)).max(1e-14);
    let orbit_speed = (gm / target_orbit_distance).sqrt().clamp(0.02, 12.0);
    let ang_speed = (orbit_speed / target_orbit_distance).clamp(0.5, 250.0);

    if just_arrived {
        let arrival_dir = if to_target.length_squared() > 1e-10 {
            -to_target.normalize()
        } else {
            DVec3::X
        };
        let mut orbit_axis = arrival_dir
            .cross(probe_vel.0 - target_vel)
            .normalize_or_zero();
        if orbit_axis.length_squared() < 0.5 {
            orbit_axis = DVec3::Y;
        }

        probe.landed_unspun_pos = Some(arrival_dir);
        probe.orbit_axis = Some(orbit_axis);
        probe.arrival_time = Some(elapsed_years);
        probe.samples_collected = 1;
        if let Some(bio) = opt_bio {
            bio.surface_samples_collected = bio.surface_samples_collected.saturating_add(1);
        }
        probe.latest_assay = synthesize_probe_assay(
            ProbeType::Orbiter,
            probe.samples_collected,
            opt_comp,
            opt_climate,
            opt_bio.as_deref(),
        );
    }

    let axis = probe.orbit_axis.unwrap_or(DVec3::Y);
    let base_dir = probe.landed_unspun_pos.unwrap_or(DVec3::X);
    let t_since_arrival = elapsed_years - probe.arrival_time.unwrap_or(elapsed_years);

    let current_phase = ang_speed * t_since_arrival;
    let rot = DQuat::from_axis_angle(axis, current_phase);
    let offset = rot * (base_dir * target_orbit_distance);

    probe_pos.0 = target_pos + offset;
    let tangent = axis.cross(offset.normalize()).normalize_or_zero();
    probe_vel.0 = target_vel + tangent * orbit_speed;

    let completed_orbits = ((current_phase / std::f64::consts::TAU).floor() as u32).clamp(1, 500);
    if completed_orbits > probe.samples_collected {
        probe.samples_collected = completed_orbits;
        if let Some(bio) = opt_bio {
            bio.surface_samples_collected = bio.surface_samples_collected.saturating_add(1);
        }
        probe.latest_assay = synthesize_probe_assay(
            ProbeType::Orbiter,
            probe.samples_collected,
            opt_comp,
            opt_climate,
            opt_bio.as_deref(),
        );
    }

    if just_arrived {
        if let Some(t) = toast {
            t.message = format!(
                "🛰️ Orbiter #{} has safely entered orbit around {}!",
                probe.id, computer.target_name
            );
            t.timer = 5.0;
        }
        bevy::log::info!(
            "🛰️ Orbiter #{} reached orbit around {}",
            probe.id,
            computer.target_name
        );
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Rover touchdown, geodesic traversal, and regolith core-drilling helper"
)]
fn handle_rover_arrival_and_traverse(
    probe: &mut SpaceProbe,
    computer: &FlightComputer,
    probe_pos: &mut SimPosition,
    probe_vel: &mut SimVelocity,
    target_pos: DVec3,
    target_vel: DVec3,
    to_target: DVec3,
    physical_rad_au: f64,
    vis_rad: f64,
    dt: f64,
    real_dt_secs: f32,
    elapsed_years: f64,
    just_arrived: bool,
    opt_spin: Option<&SpinState>,
    opt_comp: Option<&Composition>,
    opt_climate: Option<&PlanetaryClimate>,
    opt_bio: &mut Option<Mut<'_, BiosphereState>>,
    toast: &mut Option<ResMut<NotificationToast>>,
) {
    probe.status = ProbeStatus::Landed;
    let (spin_dir, spin_angle) = compute_planet_spin_frame(opt_spin, elapsed_years);

    if just_arrived {
        let arrival_dir = if to_target.length_squared() > 1e-10 {
            -to_target.normalize()
        } else {
            DVec3::Y
        };
        let unspun =
            (DQuat::from_axis_angle(spin_dir, -spin_angle) * arrival_dir).normalize_or_zero();
        let ref_axis = if unspun.y.abs() < 0.9 {
            DVec3::Y
        } else {
            DVec3::X
        };
        let base_tangent = unspun.cross(ref_axis).normalize_or_zero();
        let azimuth_rot = DQuat::from_axis_angle(unspun, (probe.id as f64) * 1.15);
        let initial_heading = (azimuth_rot * base_tangent).normalize_or_zero();

        probe.landed_unspun_pos = Some(unspun);
        probe.rover_heading_unspun = Some(initial_heading);
        probe.arrival_time = Some(elapsed_years);
        probe.landing_altitude_frac = 0.25;
        probe.traverse_trail_unspun.clear();
        probe.traverse_trail_unspun.push(unspun);
        probe.samples_collected = 1;
        if let Some(bio) = opt_bio {
            bio.surface_samples_collected = bio.surface_samples_collected.saturating_add(1);
        }
        probe.latest_assay = synthesize_probe_assay(
            ProbeType::Rover,
            probe.samples_collected,
            opt_comp,
            opt_climate,
            opt_bio.as_deref(),
        );
    } else if probe.landing_altitude_frac > 0.0 {
        // Smooth retro-thruster powered descent (~4 seconds real-time, or instant at high warp)
        let descent_step = (real_dt_secs * 0.0625).max((dt * 400.0) as f32);
        probe.landing_altitude_frac = (probe.landing_altitude_frac - descent_step).max(0.0);
    } else {
        advance_rover_geodesic_step(
            probe,
            physical_rad_au,
            dt,
            elapsed_years,
            opt_comp,
            opt_climate,
            opt_bio,
        );
    }

    let unspun_pos = probe.landed_unspun_pos.unwrap_or(DVec3::Y);
    let rotated_dir = DQuat::from_axis_angle(spin_dir, spin_angle) * unspun_pos;

    let alt_factor = 1.0005 + f64::from(probe.landing_altitude_frac.max(0.0));
    probe_pos.0 = target_pos + rotated_dir * (vis_rad * alt_factor);
    probe_vel.0 = target_vel;

    if just_arrived {
        if let Some(t) = toast {
            t.message = format!(
                "🛬 Rover #{} touched down on {}! Click [🎥 Surface [Shift-V]] or press Shift+V for Rover Cam.",
                probe.id, computer.target_name
            );
            t.timer = 6.0;
        }
        bevy::log::info!(
            "🛬 Rover #{} touched down on {}",
            probe.id,
            computer.target_name
        );
    }
}

fn advance_rover_geodesic_step(
    probe: &mut SpaceProbe,
    physical_rad_au: f64,
    dt: f64,
    elapsed_years: f64,
    opt_comp: Option<&Composition>,
    opt_climate: Option<&PlanetaryClimate>,
    opt_bio: &mut Option<Mut<'_, BiosphereState>>,
) {
    let unspun_pos = probe
        .landed_unspun_pos
        .unwrap_or(DVec3::Y)
        .normalize_or_zero();
    let ref_axis = if unspun_pos.y.abs() < 0.9 {
        DVec3::Y
    } else {
        DVec3::X
    };
    let mut heading = probe
        .rover_heading_unspun
        .unwrap_or_else(|| unspun_pos.cross(ref_axis).normalize_or_zero());

    // Gentle terrain-avoidance steering + bounded geodesic angular step per frame
    let d_theta = (dt * 1.8).clamp(0.0, 0.032);
    if d_theta <= 1e-8 {
        return;
    }

    let steer_yaw = (elapsed_years * 3.7 + probe.id as f64 * 1.3).sin() * d_theta * 0.45;
    heading = (DQuat::from_axis_angle(unspun_pos, steer_yaw) * heading)
        .reject_from(unspun_pos)
        .normalize_or_zero();

    let great_circle_axis = unspun_pos.cross(heading).normalize_or_zero();
    if great_circle_axis.length_squared() > 0.5 {
        let step_rot = DQuat::from_axis_angle(great_circle_axis, d_theta);
        let new_unspun = (step_rot * unspun_pos).normalize_or_zero();
        let new_heading = (step_rot * heading)
            .reject_from(new_unspun)
            .normalize_or_zero();

        probe.landed_unspun_pos = Some(new_unspun);
        probe.rover_heading_unspun = Some(new_heading);

        let planet_rad_km = (physical_rad_au * AU_TO_KM).max(150.0);
        probe.distance_driven_km += d_theta * planet_rad_km;

        let should_record_waypoint = probe
            .traverse_trail_unspun
            .last()
            .is_none_or(|last| last.angle_between(new_unspun) >= 0.045);

        if should_record_waypoint {
            if probe.traverse_trail_unspun.len() >= 24 {
                probe.traverse_trail_unspun.remove(0);
            }
            probe.traverse_trail_unspun.push(new_unspun);
            probe.samples_collected = probe.samples_collected.saturating_add(1);
            if let Some(bio) = opt_bio {
                bio.surface_samples_collected = bio.surface_samples_collected.saturating_add(1);
            }
            probe.latest_assay = synthesize_probe_assay(
                ProbeType::Rover,
                probe.samples_collected,
                opt_comp,
                opt_climate,
                opt_bio.as_deref(),
            );
        }
    }
}
