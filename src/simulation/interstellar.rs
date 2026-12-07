//! Interstellar Ark Multi-System Jump & Persistent Civilization Lineage (Milestone 17).
//!
//! Enables K1.5+ / Dyson-capable civilizations (including *Dying Sun: Billion-Year Exodus*)
//! to launch an **Interstellar Generation / Laser-Sail Ark** (`ProbeType::InterstellarArk`)
//! toward another star system (`AlphaCentauriTriple`, `Trappist1System`, `Kepler16Circumbinary`,
//! or `SolarNebulaMmsn`). Once the Ark accelerates past the departure system's heliopause,
//! Protostellar transitions seamlessly to the destination star system while preserving
//! `UnlockedTechs`, `ScienceData`, and `InterstellarLineage`, spawning an inbound decelerating
//! Interstellar Ark that captures into orbit and founds the first interstellar colony.

use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::game::ui::NotificationToast;
use crate::rendering::effects::megastructures::DysonSwarm;
use crate::simulation::biology::CivilizationState;
use crate::simulation::components::celestial::{
    BodyType, CelestialBody, CentralStar, Composition, Mass, Radius, SimPosition, SimVelocity,
    Temperature,
};
use crate::simulation::economy::{ScienceData, TechnologyId, UnlockedTechs};
use crate::simulation::probes::{
    FlightComputer, ProbeGuidanceMode, ProbeStatus, ProbeType, SpaceProbe,
};
use crate::simulation::resources::SimTime;
use crate::simulation::scenarios::{ActiveScenarioState, LoadScenarioEvent, ScenarioPreset};

/// Heliocentric escape radius (AU) at which an outbound Interstellar Ark initiates
/// its multi-system jump into the destination star system.
pub const INTERSTELLAR_JUMP_ESCAPE_RADIUS_AU: f64 = 18.0;

/// Historical log entry for a completed interstellar star-system jump.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InterstellarHopRecord {
    pub from_system: ScenarioPreset,
    pub to_system: ScenarioPreset,
    pub departure_year: f64,
    pub lineage_generation: u32,
}

/// Snapshot of carried civilization assets while transitioning between star systems.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingInterstellarArrival {
    pub origin_system: ScenarioPreset,
    pub destination: ScenarioPreset,
    pub departure_year: f64,
    pub carried_science_points: f64,
    pub carried_lifetime_points: f64,
    pub carried_techs: Vec<TechnologyId>,
    pub lineage_name: String,
}

/// Persistent multi-system civilization lineage preserved across interstellar jumps and saves.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InterstellarLineage {
    pub lineage_name: String,
    pub visited_systems: Vec<ScenarioPreset>,
    pub hop_history: Vec<InterstellarHopRecord>,
    pub colonies_founded_interstellar: u32,
    #[serde(default)]
    pub pending_arrival: Option<PendingInterstellarArrival>,
    #[serde(default)]
    pub active_outbound_destination: Option<ScenarioPreset>,
}

impl Default for InterstellarLineage {
    fn default() -> Self {
        Self {
            lineage_name: String::from("Sol-Origin Diaspora"),
            visited_systems: Vec::new(),
            hop_history: Vec::new(),
            colonies_founded_interstellar: 0,
            pending_arrival: None,
            active_outbound_destination: None,
        }
    }
}

/// Event requesting an Interstellar Generation / Laser-Sail Ark launch toward another star system.
#[derive(Message, Debug, Clone)]
pub struct LaunchInterstellarArkEvent {
    pub origin_world: Entity,
    pub destination: ScenarioPreset,
    pub lineage_name: Option<String>,
}

/// Returns `true` if `dest` is a valid colonized star-system jump destination.
#[must_use]
pub const fn is_valid_interstellar_destination(dest: ScenarioPreset) -> bool {
    matches!(
        dest,
        ScenarioPreset::AlphaCentauriTriple
            | ScenarioPreset::Trappist1System
            | ScenarioPreset::Kepler16Circumbinary
            | ScenarioPreset::SolarNebulaMmsn
    )
}

/// Returns `true` if a world/system is technologically capable of launching an Interstellar Ark
/// (Kardashev `>= 1.50` or a star equipped with a Dyson Swarm).
#[must_use]
pub fn can_launch_interstellar_ark(
    opt_civ: Option<&CivilizationState>,
    has_dyson_swarm: bool,
) -> bool {
    has_dyson_swarm || opt_civ.is_some_and(|c| c.kardashev_level >= 1.50)
}

/// Selects the highest-priority colonizable destination world in a newly entered star system.
fn select_destination_colony_target(
    worlds: &Query<(Entity, &CelestialBody, &SimPosition, Option<&Radius>), Without<SpaceProbe>>,
) -> Option<(Entity, String, DVec3)> {
    let mut best: Option<(i32, Entity, String, DVec3)> = None;
    for (ent, body, pos, _) in worlds.iter() {
        if body.body_type.is_star_or_remnant() {
            continue;
        }
        let lower = body.name.to_lowercase();
        let score = if lower.contains("proxima") && lower.contains('b') {
            100
        } else if lower.contains("trappist-1e") || lower.contains("earth") {
            95
        } else if lower.contains("exomoon") || lower.contains("europa") || lower.contains("titan") {
            80
        } else if matches!(
            body.body_type,
            BodyType::TerrestrialPlanet | BodyType::SuperEarth
        ) {
            70
        } else if body.body_type == BodyType::Moon {
            50
        } else {
            10
        };
        if best.as_ref().is_none_or(|(s, ..)| score > *s) {
            best = Some((score, ent, body.name.clone(), pos.0));
        }
    }
    best.map(|(_, ent, name, pos)| (ent, name, pos))
}

/// Handles `LaunchInterstellarArkEvent`, spawning an accelerating outbound `InterstellarArk`.
#[allow(
    clippy::too_many_arguments,
    reason = "Interstellar Ark launch verifies capability, spawns the laser-sail vessel, and updates lineage"
)]
pub fn handle_launch_interstellar_ark_events(
    mut commands: Commands,
    mut events: MessageReader<LaunchInterstellarArkEvent>,
    mut lineage: ResMut<InterstellarLineage>,
    active_scenario: Option<Res<ActiveScenarioState>>,
    sim_time: Res<SimTime>,
    mut probe_counter: Option<ResMut<crate::simulation::probes::ProbeCounter>>,
    opt_prog: Option<Res<crate::simulation::economy::ProgressionState>>,
    mut toast: Option<ResMut<NotificationToast>>,
    dyson_stars: Query<&DysonSwarm, With<CentralStar>>,
    worlds: Query<(&CelestialBody, &SimPosition, Option<&CivilizationState>)>,
) {
    let has_dyson = dyson_stars.iter().any(|d| d.completion_fraction > 0.05);
    let is_sandbox = opt_prog
        .as_deref()
        .is_some_and(|p| p.mode == crate::simulation::economy::GameMode::Sandbox);

    for ev in events.read() {
        if !is_valid_interstellar_destination(ev.destination) {
            continue;
        }
        if active_scenario
            .as_deref()
            .is_some_and(|s| s.current_preset == ev.destination)
        {
            if let Some(ref mut t) = toast {
                t.message = format!(
                    "🚀 Already in {} — choose a different star system!",
                    ev.destination.short_label()
                );
                t.timer = 3.5;
            }
            continue;
        }
        let Ok((origin_body, origin_pos, opt_civ)) = worlds.get(ev.origin_world) else {
            continue;
        };
        if !is_sandbox && !can_launch_interstellar_ark(opt_civ, has_dyson) {
            if let Some(ref mut t) = toast {
                t.message =
                    "🚀 Interstellar Ark requires K1.5+ civilization or Dyson Swarm".to_string();
                t.timer = 3.5;
            }
            continue;
        }

        if let Some(ref name) = ev.lineage_name
            && !name.trim().is_empty()
        {
            lineage.lineage_name.clone_from(name);
        }
        lineage.active_outbound_destination = Some(ev.destination);

        let outward = if origin_pos.0.length_squared() > 1e-8 {
            origin_pos.0.normalize()
        } else {
            DVec3::X
        };
        let launch_pos = origin_pos.0 + outward * 0.05;
        let launch_vel = outward * 6.5;

        let next_id = if let Some(ref mut ctr) = probe_counter {
            ctr.0 += 1;
            ctr.0
        } else {
            9000 + lineage.hop_history.len()
        };
        let mut probe = SpaceProbe::new(ProbeType::InterstellarArk, next_id);
        probe.deep_space_escape = true;
        probe.manual_speed_boost = 4.5;
        probe.guidance_mode = ProbeGuidanceMode::FastKinematic;
        probe.latest_assay = format!(
            "Laser-sail acceleration active toward {} (departed {} at {:.1} yr)",
            ev.destination.display_name(),
            origin_body.name,
            sim_time.elapsed_years
        );

        commands.spawn((
            probe,
            FlightComputer {
                target_entity: ev.origin_world,
                target_name: ev.destination.display_name().to_string(),
                launch_pos,
                distance_to_target: INTERSTELLAR_JUMP_ESCAPE_RADIUS_AU,
                relative_speed: launch_vel.length(),
            },
            CelestialBody {
                name: format!("🚀 Interstellar Ark ({})", lineage.lineage_name),
                body_type: BodyType::Asteroid,
            },
            SimPosition(launch_pos),
            SimVelocity(launch_vel),
            Mass(1e-18),
            Radius(1e-6),
            Temperature(290.0),
            Composition::rocky(),
        ));

        if let Some(ref mut t) = toast {
            t.message = format!(
                "🌟 Interstellar Ark launched from {} toward {}!",
                origin_body.name,
                ev.destination.display_name()
            );
            t.timer = 4.5;
        }
    }
}

/// Monitors outbound `InterstellarArk` craft and triggers the multi-system jump once they
/// clear the departure system's heliopause (`INTERSTELLAR_JUMP_ESCAPE_RADIUS_AU`).
#[allow(
    clippy::too_many_arguments,
    reason = "Jump monitor snapshots ScienceData and UnlockedTechs and emits LoadScenarioEvent"
)]
pub fn monitor_outbound_interstellar_ark_jump(
    mut lineage: ResMut<InterstellarLineage>,
    active_scenario: Res<ActiveScenarioState>,
    sim_time: Res<SimTime>,
    time_warp: Option<Res<crate::simulation::resources::TimeWarp>>,
    opt_science: Option<Res<ScienceData>>,
    opt_techs: Option<Res<UnlockedTechs>>,
    mut load_events: MessageWriter<LoadScenarioEvent>,
    stars: Query<&SimPosition, With<CentralStar>>,
    arks: Query<(&SpaceProbe, &SimPosition, Option<&FlightComputer>)>,
) {
    if time_warp
        .as_deref()
        .is_some_and(|tw| tw.is_paused && !tw.step_once)
    {
        return;
    }
    let Some(destination) = lineage.active_outbound_destination else {
        return;
    };
    let star_pos = stars.iter().next().map_or(DVec3::ZERO, |p| p.0);

    let escaped = arks.iter().any(|(probe, pos, opt_fc)| {
        let launch_r = opt_fc.map_or(0.0, |fc| (fc.launch_pos - star_pos).length());
        let escape_threshold = INTERSTELLAR_JUMP_ESCAPE_RADIUS_AU.max(launch_r + 2.0);
        probe.probe_type == ProbeType::InterstellarArk
            && probe.deep_space_escape
            && (pos.0 - star_pos).length() >= escape_threshold
    });
    if !escaped {
        return;
    }

    let origin_system = active_scenario.current_preset;
    if !lineage.visited_systems.contains(&origin_system) {
        lineage.visited_systems.push(origin_system);
    }
    if !lineage.visited_systems.contains(&destination) {
        lineage.visited_systems.push(destination);
    }
    let next_gen = (lineage.hop_history.len() as u32) + 1;
    lineage.hop_history.push(InterstellarHopRecord {
        from_system: origin_system,
        to_system: destination,
        departure_year: sim_time.elapsed_years,
        lineage_generation: next_gen,
    });

    let (carried_science_points, carried_lifetime_points) = opt_science
        .as_deref()
        .map_or((0.0, 0.0), |s| (s.points, s.lifetime_points));
    let carried_techs = opt_techs
        .as_deref()
        .map_or_else(Vec::new, |t| t.unlocked.iter().copied().collect());

    lineage.pending_arrival = Some(PendingInterstellarArrival {
        origin_system,
        destination,
        departure_year: sim_time.elapsed_years,
        carried_science_points,
        carried_lifetime_points,
        carried_techs,
        lineage_name: lineage.lineage_name.clone(),
    });
    lineage.active_outbound_destination = None;

    load_events.write(LoadScenarioEvent(destination));
}

/// Restores carried `UnlockedTechs` & `ScienceData` after arriving in the destination star system,
/// and spawns an inbound decelerating `InterstellarArk` targeting the prime habitable world.
#[allow(
    clippy::too_many_arguments,
    reason = "Arrival handler restores persistent tech/science lineage and spawns inbound Interstellar Ark"
)]
pub fn process_pending_interstellar_arrival(
    mut commands: Commands,
    mut lineage: ResMut<InterstellarLineage>,
    active_scenario: Res<ActiveScenarioState>,
    mut opt_science: Option<ResMut<ScienceData>>,
    mut opt_techs: Option<ResMut<UnlockedTechs>>,
    mut toast: Option<ResMut<NotificationToast>>,
    worlds: Query<(Entity, &CelestialBody, &SimPosition, Option<&Radius>), Without<SpaceProbe>>,
) {
    let Some(ref pending) = lineage.pending_arrival else {
        return;
    };
    if active_scenario.current_preset != pending.destination {
        return;
    }
    let Some((target_ent, target_name, target_pos)) = select_destination_colony_target(&worlds)
    else {
        return;
    };
    let Some(arrival) = lineage.pending_arrival.take() else {
        return;
    };

    if let Some(ref mut sci) = opt_science {
        sci.points = sci.points.max(arrival.carried_science_points);
        sci.lifetime_points = sci.lifetime_points.max(arrival.carried_lifetime_points);
    }
    if let Some(ref mut techs) = opt_techs {
        for tech in &arrival.carried_techs {
            techs.unlocked.insert(*tech);
        }
    }

    // Spawn inbound decelerating Interstellar Ark 0.12 AU from the target world
    let approach_offset = DVec3::new(0.10, 0.02, 0.06);
    let spawn_pos = target_pos + approach_offset;
    let inbound_vel = -approach_offset.normalize() * 1.8;

    let mut ark = SpaceProbe::new(ProbeType::InterstellarArk, 9500 + lineage.hop_history.len());
    ark.status = ProbeStatus::Transit;
    ark.guidance_mode = ProbeGuidanceMode::FastKinematic;
    ark.latest_assay = format!(
        "Inbound deceleration burn from {} ({} lineage) — targeting {}",
        arrival.origin_system.display_name(),
        arrival.lineage_name,
        target_name
    );

    commands.spawn((
        ark,
        FlightComputer {
            target_entity: target_ent,
            target_name: target_name.clone(),
            launch_pos: spawn_pos,
            distance_to_target: approach_offset.length(),
            relative_speed: inbound_vel.length(),
        },
        CelestialBody {
            name: format!("🚀 Interstellar Ark ({})", arrival.lineage_name),
            body_type: BodyType::Asteroid,
        },
        SimPosition(spawn_pos),
        SimVelocity(inbound_vel),
        Mass(1e-18),
        Radius(1e-6),
        Temperature(290.0),
        Composition::rocky(),
    ));

    if let Some(ref mut t) = toast {
        t.message = format!(
            "🌌 Interstellar Ark arrived in {}! Decelerating toward {} to found interstellar colony.",
            arrival.destination.display_name(),
            target_name
        );
        t.timer = 5.5;
    }
}
