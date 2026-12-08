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

/// Interstellar ship architecture profile for expedition planning (Milestone 23).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ExpeditionProfile {
    /// Slow multi-generational habitat (~0.05 c): high initial population, cultural-drift risk.
    #[default]
    GenerationShip,
    /// Suspended-animation ark (~0.12 c): moderate speed, cryo-failure attrition vs. distance.
    HibernationArk,
    /// Beamed-energy relativistic sail (~0.45 c): strong Lorentz time dilation, dust-shielding & laser demand.
    RelativisticSail,
}

impl ExpeditionProfile {
    /// Human-readable ship class label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::GenerationShip => "Generation Ship (0.05c)",
            Self::HibernationArk => "Hibernation Ark (0.12c)",
            Self::RelativisticSail => "Relativistic Sail (0.45c)",
        }
    }

    /// Cycles to the next ship profile.
    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::GenerationShip => Self::HibernationArk,
            Self::HibernationArk => Self::RelativisticSail,
            Self::RelativisticSail => Self::GenerationShip,
        }
    }

    /// Cruise velocity as a fraction of the speed of light ($\beta = v / c$).
    #[must_use]
    pub const fn cruise_beta(self) -> f64 {
        match self {
            Self::GenerationShip => 0.05,
            Self::HibernationArk => 0.12,
            Self::RelativisticSail => 0.45,
        }
    }

    /// Relativistic Lorentz factor $\gamma = 1 / \sqrt{1 - \beta^2}$.
    #[must_use]
    pub fn lorentz_gamma(self) -> f64 {
        let beta = self.cruise_beta();
        1.0 / (1.0 - beta * beta).sqrt()
    }
}

/// Engineering and relativistic transit preview for a planned interstellar expedition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExpeditionPlan {
    pub profile: ExpeditionProfile,
    pub distance_ly: f64,
    pub cruise_beta: f64,
    pub lorentz_gamma: f64,
    pub coordinate_travel_years: f64,
    pub ship_proper_years: f64,
    pub laser_energy_tw_required: f64,
    pub survival_probability: f64,
    pub expected_crew_survival_frac: f64,
    pub primary_risk_note: String,
}

/// Computes relativistic transit times, energy requirements, and survival probability for an expedition.
#[must_use]
pub fn compute_expedition_plan(
    profile: ExpeditionProfile,
    distance_ly: f64,
    has_dyson_beam: bool,
    shielding_level: f64,
) -> ExpeditionPlan {
    let dist = distance_ly.max(0.1);
    let beta = profile.cruise_beta();
    let gamma = profile.lorentz_gamma();
    let coord_years = dist / beta;
    let ship_years = coord_years / gamma;
    let shield = shielding_level.clamp(0.0, 1.0);

    let (laser_tw, base_surv, crew_surv, risk_note) = match profile {
        ExpeditionProfile::GenerationShip => {
            let drift_penalty = (coord_years / 1_600.0).clamp(0.0, 0.45);
            let surv = (0.94 - drift_penalty + 0.08 * shield).clamp(0.25, 0.98);
            let crew = (0.92 - drift_penalty * 0.4).clamp(0.40, 0.98);
            (
                20.0,
                surv,
                crew,
                "Cultural drift & closed-ecology stability over centuries".to_string(),
            )
        }
        ExpeditionProfile::HibernationArk => {
            let cryo_loss = (ship_years / 750.0).clamp(0.0, 0.50);
            let surv = (0.92 - cryo_loss * 0.7 + 0.10 * shield).clamp(0.20, 0.97);
            let crew = (0.96 - cryo_loss * 0.85).clamp(0.25, 0.98);
            (
                65.0,
                surv,
                crew,
                "Cryo-stasis attrition scales with transit duration".to_string(),
            )
        }
        ExpeditionProfile::RelativisticSail => {
            let dust_hazard = (dist / 220.0).clamp(0.0, 0.55) * (1.0 - 0.65 * shield);
            let beam_bonus = if has_dyson_beam { 0.14 } else { -0.18 };
            let surv = (0.86 - dust_hazard + beam_bonus).clamp(0.12, 0.98);
            let crew = (0.94 - dust_hazard * 0.5).clamp(0.35, 0.99);
            let note = if has_dyson_beam {
                "Dyson laser array active; relativistic ISM dust shielding nominal"
            } else {
                "No Dyson beam: high acceleration risk & ISM dust erosion"
            };
            (480.0, surv, crew, note.to_string())
        }
    };

    ExpeditionPlan {
        profile,
        distance_ly: dist,
        cruise_beta: beta,
        lorentz_gamma: gamma,
        coordinate_travel_years: coord_years,
        ship_proper_years: ship_years,
        laser_energy_tw_required: laser_tw,
        survival_probability: base_surv,
        expected_crew_survival_frac: crew_surv,
        primary_risk_note: risk_note,
    }
}

/// Recoverable ruins, dormant orbital beacons, and tech artifacts left in an abandoned/collapsed system.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColonyArchaeologySite {
    pub site_name: String,
    pub lore_summary: String,
    pub science_bonus: f64,
    pub recovered: bool,
}
