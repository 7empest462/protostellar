//! Arrival, orbital insertion, Colony Ark settlement, Terraformer stationkeeping,
//! and surface rover powered-descent / geodesic traversal handlers.

use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;

use crate::game::ui::NotificationToast;
use crate::simulation::components::celestial::SpinState;
use crate::simulation::components::{
    BiosphereState, Composition, PlanetaryClimate, Radius, SimPosition, SimVelocity,
    VolatileInventory,
};
use crate::utils::constants::{AU_TO_KM, G_ASTRO};

use super::missions::{ObservationTargetContext, record_probe_mission_observation};
use super::navigation::compute_planet_spin_frame;
use super::{FlightComputer, ProbeStatus, ProbeType, SpaceProbe};

#[allow(
    clippy::too_many_arguments,
    reason = "Arrival dispatcher routes to orbiter, colony ark, terraformer, or rover navigation helpers"
)]
pub(super) fn handle_probe_arrival(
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
    lineage: &mut Option<ResMut<crate::simulation::interstellar::InterstellarLineage>>,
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
        ProbeType::Orbiter
        | ProbeType::TerraformerShip
        | ProbeType::ColonyArk
        | ProbeType::InterstellarArk => {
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
                opt_vol,
                opt_bio,
                toast,
            );
            if just_arrived {
                finalize_special_orbital_vessel_arrival(
                    commands,
                    target_entity,
                    probe,
                    computer,
                    is_giant_world,
                    elapsed_years,
                    opt_climate,
                    opt_vol,
                    opt_directive,
                    opt_policy,
                    opt_bio.as_deref(),
                    lineage,
                    toast,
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
            opt_vol,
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
    reason = "Applies Colony Ark settlement and Terraformer Vanguard stationkeeping on orbital arrival"
)]
fn finalize_special_orbital_vessel_arrival(
    commands: &mut Commands,
    target_entity: Entity,
    probe: &mut SpaceProbe,
    computer: &FlightComputer,
    is_giant_world: bool,
    elapsed_years: f64,
    opt_climate: Option<&PlanetaryClimate>,
    opt_vol: Option<&VolatileInventory>,
    opt_directive: Option<&crate::simulation::biology::PlanetaryExpansionDirective>,
    opt_policy: Option<&crate::simulation::biology::CivilizationExpansionPolicy>,
    opt_bio: Option<&BiosphereState>,
    lineage: &mut Option<ResMut<crate::simulation::interstellar::InterstellarLineage>>,
    toast: &mut Option<ResMut<NotificationToast>>,
) {
    if probe.probe_type == ProbeType::TerraformerShip {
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
    } else if matches!(
        probe.probe_type,
        ProbeType::ColonyArk | ProbeType::InterstellarArk
    ) && !is_giant_world
    {
        let surface_temp = opt_climate.map_or(280.0_f64, |c| f64::from(c.surface_temperature_k));
        let has_water = opt_vol.is_some_and(|v| v.ocean_coverage_frac > 0.05);
        crate::simulation::biology::establish_colony_from_ark(
            commands,
            target_entity,
            &computer.target_name,
            elapsed_years,
            surface_temp,
            has_water,
            opt_bio,
            opt_directive,
            opt_policy,
            toast,
        );
        if probe.probe_type == ProbeType::InterstellarArk
            && let Some(lin) = lineage.as_deref_mut()
        {
            lin.colonies_founded_interstellar = lin.colonies_founded_interstellar.saturating_add(1);
        }
        probe.latest_assay = format!(
            "Colony Ark #{} settled {} — orbital station & surface colony hub online",
            probe.id, computer.target_name
        );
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
    opt_vol: Option<&VolatileInventory>,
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
        let alt_km = ((target_orbit_distance - physical_rad_au).max(0.0) * AU_TO_KM).max(200.0);
        let obs_ctx = ObservationTargetContext {
            target_name: &computer.target_name,
            elapsed_years,
            altitude_km: alt_km,
            heliocentric_au: target_pos.length().max(0.15),
            opt_comp,
            opt_climate,
            opt_vol,
            opt_bio: opt_bio.as_deref(),
        };
        let _ = record_probe_mission_observation(probe, &obs_ctx);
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
        let alt_km = ((target_orbit_distance - physical_rad_au).max(0.0) * AU_TO_KM).max(200.0);
        let obs_ctx = ObservationTargetContext {
            target_name: &computer.target_name,
            elapsed_years,
            altitude_km: alt_km,
            heliocentric_au: target_pos.length().max(0.15),
            opt_comp,
            opt_climate,
            opt_vol,
            opt_bio: opt_bio.as_deref(),
        };
        let _ = record_probe_mission_observation(probe, &obs_ctx);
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
    opt_vol: Option<&VolatileInventory>,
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
        let obs_ctx = ObservationTargetContext {
            target_name: &computer.target_name,
            elapsed_years,
            altitude_km: 0.0,
            heliocentric_au: target_pos.length().max(0.15),
            opt_comp,
            opt_climate,
            opt_vol,
            opt_bio: opt_bio.as_deref(),
        };
        let _ = record_probe_mission_observation(probe, &obs_ctx);
    } else if probe.landing_altitude_frac > 0.0 {
        // Smooth retro-thruster powered descent (~4 seconds real-time, or instant at high warp)
        let descent_step = (real_dt_secs * 0.0625).max((dt * 400.0) as f32);
        probe.landing_altitude_frac = (probe.landing_altitude_frac - descent_step).max(0.0);
    } else {
        advance_rover_geodesic_step(
            probe,
            &computer.target_name,
            target_pos.length().max(0.15),
            physical_rad_au,
            dt,
            elapsed_years,
            opt_comp,
            opt_climate,
            opt_vol,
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

#[allow(
    clippy::too_many_arguments,
    reason = "Advances rover geodesic traverse and records in-situ mission observations"
)]
fn advance_rover_geodesic_step(
    probe: &mut SpaceProbe,
    target_name: &str,
    heliocentric_au: f64,
    physical_rad_au: f64,
    dt: f64,
    elapsed_years: f64,
    opt_comp: Option<&Composition>,
    opt_climate: Option<&PlanetaryClimate>,
    opt_vol: Option<&VolatileInventory>,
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
            let obs_ctx = ObservationTargetContext {
                target_name,
                elapsed_years,
                altitude_km: 0.0,
                heliocentric_au,
                opt_comp,
                opt_climate,
                opt_vol,
                opt_bio: opt_bio.as_deref(),
            };
            let _ = record_probe_mission_observation(probe, &obs_ctx);
        }
    }
}
