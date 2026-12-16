//! Manual flight deck command handlers for selected `SpaceProbe` and Ark Colony vessels.

use bevy::math::DVec3;
use bevy::prelude::*;

use crate::game::ui::collect_sorted_system_worlds;
use crate::game::ui::types::{NotificationToast, SelectedWorldQuery, UiButtonAction};
use crate::simulation::probes::{FlightComputer, ProbeStatus, SpaceProbe};
use crate::simulation::resources::PlayerInteractionState;
use crate::utils::constants::G_ASTRO;

/// Handles direct spacecraft flight deck commands when a `SpaceProbe` is selected.
pub fn handle_probe_flight_action(
    action: &UiButtonAction,
    player_state: &PlayerInteractionState,
    selected_query: &mut SelectedWorldQuery,
    probes_query: &mut Query<(&mut SpaceProbe, &mut FlightComputer)>,
    toast: &mut NotificationToast,
) -> bool {
    if !matches!(
        action,
        UiButtonAction::ProbeEscapeBurn
            | UiButtonAction::ProbeCycleTarget
            | UiButtonAction::ProbeBoostSpeed
            | UiButtonAction::ProbeHoldPosition
    ) {
        return false;
    }

    let Some(probe_ent) = player_state.selected_entity else {
        return true;
    };
    let Ok((mut probe, mut computer)) = probes_query.get_mut(probe_ent) else {
        return true;
    };

    match action {
        UiButtonAction::ProbeEscapeBurn => {
            probe.deep_space_escape = true;
            probe.station_hold = false;
            probe.status = ProbeStatus::Transit;
            probe.landed_unspun_pos = None;
            probe.manual_speed_boost = (probe.manual_speed_boost + 6.0).clamp(6.0, 40.0);
            probe.latest_assay = String::from(
                "Interstellar escape burn active — outbound toward deep space (>200 AU)",
            );
            computer.target_name = String::from("Interstellar Space (>200 AU)");

            let mut ship_name = String::from("Spacecraft");
            if let Ok((_, _, _, mut pos, mut vel, _, body, ..)) = selected_query.get_mut(probe_ent)
            {
                ship_name.clone_from(&body.name);
                let r = pos.0.length();
                let out_dir = if r > 1e-8 { pos.0 / r } else { DVec3::X };
                pos.0 += out_dir * 0.01;
                vel.0 = out_dir * (12.0 + probe.manual_speed_boost);
            }
            toast.message = format!(
                "🚀 ESCAPE BURN ENGAGED // \"{ship_name}\" breaking orbit on outbound interstellar trajectory!"
            );
            toast.timer = 4.5;
        }
        UiButtonAction::ProbeCycleTarget => {
            let worlds = collect_sorted_system_worlds(
                selected_query
                    .iter()
                    .filter(|(e, ..)| *e != probe_ent)
                    .map(|(e, m, r, p, _, _, b, s, ..)| (e, b, p, m, r, s)),
                false,
            );
            let candidates: Vec<_> = worlds
                .into_iter()
                .filter(|w| !w.is_central_star && !w.body_type.is_star_or_remnant())
                .collect();
            let next_idx = candidates
                .iter()
                .position(|w| w.entity == computer.target_entity)
                .and_then(|idx| (idx + 1).checked_rem(candidates.len()))
                .unwrap_or(0);
            let Some(dest) = candidates.get(next_idx) else {
                toast.message = "⚠️ No planetary destinations available to target.".to_string();
                toast.timer = 3.0;
                return true;
            };
            let dest_pos = selected_query
                .get(dest.entity)
                .map_or(DVec3::ZERO, |item| item.3.0);

            let mut ship_name = String::from("Spacecraft");
            if let Ok((_, _, _, mut pos, mut vel, _, body, ..)) = selected_query.get_mut(probe_ent)
            {
                ship_name.clone_from(&body.name);
                let to_dest = dest_pos - pos.0;
                let dist = to_dest.length();
                let dir = if dist > 1e-8 {
                    to_dest / dist
                } else {
                    DVec3::X
                };
                pos.0 += dir * 0.005;
                vel.0 = dir * (6.0 + probe.manual_speed_boost).max(5.0);
                computer.launch_pos = pos.0;
                computer.distance_to_target = dist;
            }
            computer.target_entity = dest.entity;
            computer.target_name.clone_from(&dest.name);
            probe.deep_space_escape = false;
            probe.station_hold = false;
            probe.status = ProbeStatus::Transit;
            probe.landed_unspun_pos = None;
            probe.latest_assay = format!("Course locked onto \"{}\"; main drive firing", dest.name);
            toast.message = format!(
                "🎯 COURSE LOCKED // \"{ship_name}\" transiting to {} ({:.1} AU)!",
                dest.name, dest.distance_au
            );
            toast.timer = 4.0;
        }
        UiButtonAction::ProbeBoostSpeed => {
            probe.manual_speed_boost = (probe.manual_speed_boost + 8.0).clamp(0.0, 40.0);
            if probe.station_hold || probe.status != ProbeStatus::Transit {
                probe.station_hold = false;
                probe.deep_space_escape = true;
            }
            if probe.status != ProbeStatus::Transit {
                probe.status = ProbeStatus::Transit;
                probe.landed_unspun_pos = None;
            }
            let ship_name = selected_query
                .get(probe_ent)
                .map_or("Spacecraft", |item| item.6.name.as_str())
                .to_string();
            probe.latest_assay = format!(
                "Overdrive thruster burn active (+{:.0} AU/yr cruise boost)",
                probe.manual_speed_boost
            );
            toast.message = format!(
                "⚡ FULL BURN // \"{ship_name}\" thruster boost +{:.0} AU/yr!",
                probe.manual_speed_boost
            );
            toast.timer = 3.5;
        }
        UiButtonAction::ProbeHoldPosition => {
            apply_probe_hold_position(probe_ent, &mut probe, &mut computer, selected_query, toast);
        }
        _ => {}
    }
    true
}

fn apply_probe_hold_position(
    probe_ent: Entity,
    probe: &mut SpaceProbe,
    computer: &mut FlightComputer,
    selected_query: &mut SelectedWorldQuery,
    toast: &mut NotificationToast,
) {
    let probe_pos_now = selected_query
        .get(probe_ent)
        .map_or(DVec3::ZERO, |item| item.3.0);

    let mut star_kin = (DVec3::ZERO, DVec3::ZERO, 1.0_f64);
    let mut best_star_mass = 0.0_f64;
    let mut nearest_world: Option<(Entity, String, f64)> = None;

    for (ent, mass, _rad, pos, vel, _comp, body, opt_star, ..) in selected_query.iter() {
        if ent == probe_ent {
            continue;
        }
        if opt_star.is_some() || body.body_type.is_star_or_remnant() {
            if mass.0 >= best_star_mass {
                best_star_mass = mass.0;
                star_kin = (pos.0, vel.0, mass.0.max(0.08));
            }
            continue;
        }
        if mass.0 <= 0.0 {
            continue;
        }
        let d = (pos.0 - probe_pos_now).length();
        if d <= 0.35 && nearest_world.as_ref().is_none_or(|(_, _, best)| d < *best) {
            nearest_world = Some((ent, body.name.clone(), d));
        }
    }

    probe.deep_space_escape = false;
    probe.manual_speed_boost = 0.0;
    probe.status = ProbeStatus::InOrbit;
    probe.landed_unspun_pos = None;
    if probe.orbit_axis.is_none() {
        probe.orbit_axis = Some(DVec3::Y);
    }

    let mut ship_name = String::from("Spacecraft");
    if let Some((near_ent, near_name, _)) = nearest_world {
        probe.station_hold = false;
        computer.target_entity = near_ent;
        computer.target_name.clone_from(&near_name);
        if let Ok(item) = selected_query.get(probe_ent) {
            ship_name.clone_from(&item.6.name);
        }
        probe.latest_assay = format!("Holding local parking orbit around {near_name}");
        toast.message =
            format!("🛑 STATIONKEEPING // \"{ship_name}\" holding orbit at {near_name}.");
    } else {
        probe.station_hold = true;
        let (star_pos, star_vel, star_mass) = star_kin;
        let mut hold_r = probe_pos_now.length();
        if let Ok((_, _, _, pos, mut vel, _, body, ..)) = selected_query.get_mut(probe_ent) {
            ship_name.clone_from(&body.name);
            let rel = pos.0 - star_pos;
            hold_r = rel.length().max(0.05);
            let v_circ = (G_ASTRO * star_mass / hold_r).sqrt();
            let tangent = DVec3::new(-rel.z, 0.0, rel.x).normalize_or(DVec3::Z);
            vel.0 = star_vel + tangent * v_circ;
        }
        computer.target_entity = Entity::PLACEHOLDER;
        computer.target_name = format!("Heliocentric Orbit ({hold_r:.1} AU)");
        computer.distance_to_target = 0.0;
        computer.relative_speed = 0.0;
        probe.latest_assay =
            format!("Holding circular heliocentric station orbit at {hold_r:.1} AU");
        toast.message = format!(
            "🛑 STATIONKEEPING // \"{ship_name}\" holding heliocentric orbit at {hold_r:.1} AU."
        );
    }
    toast.timer = 3.5;
}
