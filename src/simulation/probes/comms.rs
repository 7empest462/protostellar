//! Probe Communications, Blackout Windows, Onboard Buffers & Orbiter Data Relays.
//!
//! Models deep-space radio propagation (one-way light-time delay, inverse-square signal
//! attenuation, solar conjunction plasma blackouts, planetary occultations), onboard
//! observation buffering with overflow loss during prolonged blackouts, and automatic
//! store-and-forward relaying through active orbiters around the same world.

use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::simulation::biology::CivilizationState;
use crate::simulation::components::{CelestialBody, CentralStar, Radius, SimPosition};
use crate::simulation::resources::{SimTime, TimeWarp};

use super::missions::ScientificObservation;
use super::{FlightComputer, ProbeStatus, ProbeType, SpaceProbe};

/// One-way light travel time for 1 AU in minutes (~499.0 seconds).
pub const LIGHT_MINUTES_PER_AU: f64 = 8.316_746;

/// Default onboard solid-state recorder capacity (observations held before overflow loss).
pub const DEFAULT_COMM_BUFFER_CAPACITY: usize = 24;

/// Current deep-space communication link state for a probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CommLinkStatus {
    #[default]
    DirectToHome,
    RelayedViaOrbiter {
        relay_probe_id: usize,
    },
    BlackoutSolarConjunction,
    BlackoutPlanetaryOccultation,
    SignalLostRange,
}

impl CommLinkStatus {
    pub const fn is_connected(self) -> bool {
        matches!(self, Self::DirectToHome | Self::RelayedViaOrbiter { .. })
    }

    pub fn label(self) -> String {
        match self {
            Self::DirectToHome => "DIRECT LINK".to_string(),
            Self::RelayedViaOrbiter { relay_probe_id } => {
                format!("RELAYED via Orbiter #{relay_probe_id}")
            }
            Self::BlackoutSolarConjunction => "BLACKOUT (Solar Conjunction)".to_string(),
            Self::BlackoutPlanetaryOccultation => "BLACKOUT (Planetary Occultation)".to_string(),
            Self::SignalLostRange => "SIGNAL LOST (Out of Range)".to_string(),
        }
    }
}

/// Onboard communications transceiver, link telemetry, and store-and-forward observation buffer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeCommsState {
    pub link_status: CommLinkStatus,
    pub signal_strength_pct: f32,
    pub data_rate_kbps: f64,
    pub light_time_minutes: f64,
    pub antenna_gain_db: f32,
    pub buffer_capacity: usize,
    #[serde(default)]
    pub buffered_observations: Vec<ScientificObservation>,
    pub pending_downlink_science: f64,
    pub observations_transmitted: u32,
    pub observations_relayed: u32,
    pub observations_lost_overflow: u32,
    pub blackout_events_experienced: u32,
}

impl Default for ProbeCommsState {
    fn default() -> Self {
        Self::for_probe_type(ProbeType::Orbiter)
    }
}

impl ProbeCommsState {
    /// Creates an initial comms state sized for the spacecraft class.
    /// Orbiters carry larger high-gain dishes (`32 dB`) and can serve as relays for surface rovers (`18 dB`).
    pub fn for_probe_type(probe_type: ProbeType) -> Self {
        let (gain_db, cap) = match probe_type {
            ProbeType::Rover => (18.0_f32, 16),
            ProbeType::Orbiter => (32.0_f32, DEFAULT_COMM_BUFFER_CAPACITY),
            ProbeType::TerraformerShip | ProbeType::ColonyArk | ProbeType::InterstellarArk => {
                (38.0_f32, 48)
            }
        };
        Self {
            link_status: CommLinkStatus::DirectToHome,
            signal_strength_pct: 100.0,
            data_rate_kbps: 128.0,
            light_time_minutes: 0.0,
            antenna_gain_db: gain_db,
            buffer_capacity: cap,
            buffered_observations: Vec::new(),
            pending_downlink_science: 0.0,
            observations_transmitted: 0,
            observations_relayed: 0,
            observations_lost_overflow: 0,
            blackout_events_experienced: 0,
        }
    }

    /// Stores a newly recorded observation in the onboard buffer awaiting downlink.
    ///
    /// If the buffer is full (e.g. during an extended blackout), the oldest untransmitted
    /// observation is overwritten and `observations_lost_overflow` is incremented.
    pub fn enqueue_observation(&mut self, obs: ScientificObservation, science_reward: f64) {
        let cap = self.buffer_capacity.max(1);
        if self.buffered_observations.len() >= cap {
            self.buffered_observations.remove(0);
            self.observations_lost_overflow = self.observations_lost_overflow.saturating_add(1);
        }
        self.buffered_observations.push(obs);
        if science_reward > 0.0 {
            self.pending_downlink_science += science_reward;
        }
    }

    /// Transmits up to `max_packets` buffered observations if the link is currently connected,
    /// returning `(packets_sent, science_unlocked)`.
    pub fn drain_downlink_buffer(&mut self, max_packets: usize) -> (u32, f64) {
        if !self.link_status.is_connected() || max_packets == 0 {
            return (0, 0.0);
        }
        let to_send = self.buffered_observations.len().min(max_packets);
        if to_send == 0 {
            let sci = self.pending_downlink_science;
            self.pending_downlink_science = 0.0;
            return (0, sci);
        }

        self.buffered_observations.drain(0..to_send);
        let sent_u32 = to_send as u32;
        self.observations_transmitted = self.observations_transmitted.saturating_add(sent_u32);
        if matches!(self.link_status, CommLinkStatus::RelayedViaOrbiter { .. }) {
            self.observations_relayed = self.observations_relayed.saturating_add(sent_u32);
        }

        // Release proportional science (or all pending science once the buffer empties).
        let sci = if self.buffered_observations.is_empty() {
            let all = self.pending_downlink_science;
            self.pending_downlink_science = 0.0;
            all
        } else {
            let frac = (to_send as f64) / ((to_send + self.buffered_observations.len()) as f64);
            let chunk = self.pending_downlink_science * frac;
            self.pending_downlink_science = (self.pending_downlink_science - chunk).max(0.0);
            chunk
        };

        (sent_u32, sci)
    }
}

/// Returns `true` if the line segment from `a` to `b` passes within `occluder_radius`
/// of `occluder_center` (strictly between the endpoints, ignoring tiny grazing at `a`).
pub fn segment_occluded_by_sphere(
    a: DVec3,
    b: DVec3,
    occluder_center: DVec3,
    occluder_radius: f64,
) -> bool {
    let ab = b - a;
    let ab_len_sq = ab.length_squared();
    if ab_len_sq <= 1e-18 || occluder_radius <= 0.0 {
        return false;
    }
    let t = ((occluder_center - a).dot(ab) / ab_len_sq).clamp(0.0, 1.0);
    // Only count occultation if the sphere lies strictly ahead of `a` (not behind the receiver).
    if t <= 1e-4 || t >= 0.9999 {
        return false;
    }
    let closest = a + ab * t;
    closest.distance_squared(occluder_center) < occluder_radius * occluder_radius
}

/// Snapshot of a candidate orbital relay spacecraft.
#[derive(Debug, Clone, Copy)]
pub struct RelayOrbiterCandidate {
    pub probe_id: usize,
    pub target_entity: Entity,
    pub pos_au: DVec3,
    pub antenna_gain_db: f32,
}

/// Evaluates a probe's radio link geometry, blackout state, relay availability, signal strength,
/// data rate (kbps), and one-way light-time delay (minutes).
#[allow(
    clippy::too_many_arguments,
    reason = "Radio link propagation requires probe, home, star, optional host, and relay geometry"
)]
pub fn evaluate_probe_comm_link(
    probe_id: usize,
    probe_pos: DVec3,
    antenna_gain_db: f32,
    home_pos: DVec3,
    star_pos: DVec3,
    star_radius_au: f64,
    host_info: Option<(Entity, DVec3, f64)>,
    relays: &[RelayOrbiterCandidate],
) -> (CommLinkStatus, f32, f64, f64) {
    let dist_au = (probe_pos - home_pos).length().max(1e-6);
    let light_time_min = dist_au * LIGHT_MINUTES_PER_AU;

    // 1. Check solar conjunction plasma corona blackout (~6 stellar radii or 0.025 AU).
    let solar_corona_au = (star_radius_au * 6.0).max(0.025);
    if segment_occluded_by_sphere(probe_pos, home_pos, star_pos, solar_corona_au) {
        return (
            CommLinkStatus::BlackoutSolarConjunction,
            0.0,
            0.0,
            light_time_min,
        );
    }

    // 2. Check planetary occultation by the host world.
    let planet_blocked = host_info.is_some_and(|(_, host_pos, host_rad)| {
        segment_occluded_by_sphere(probe_pos, home_pos, host_pos, host_rad * 0.96)
    });

    // 3. Compute direct signal strength from inverse-square path loss & antenna gain.
    let direct_strength = compute_signal_strength_pct(dist_au, antenna_gain_db);

    if !planet_blocked && direct_strength >= 5.0 {
        let rate_kbps = compute_data_rate_kbps(direct_strength, antenna_gain_db);
        return (
            CommLinkStatus::DirectToHome,
            direct_strength,
            rate_kbps,
            light_time_min,
        );
    }

    // 4. Attempt store-and-forward relay through an active orbiter around the same host world.
    if let Some((host_ent, host_pos, host_rad)) = host_info {
        let mut best_relay: Option<(usize, f32, f64)> = None;
        for r in relays {
            if r.probe_id == probe_id || r.target_entity != host_ent {
                continue;
            }
            // Relay must have line-of-sight to BOTH the probe and Home!
            let probe_to_relay_blocked =
                segment_occluded_by_sphere(probe_pos, r.pos_au, host_pos, host_rad * 0.94);
            let relay_to_home_blocked =
                segment_occluded_by_sphere(r.pos_au, home_pos, host_pos, host_rad * 0.96)
                    || segment_occluded_by_sphere(r.pos_au, home_pos, star_pos, solar_corona_au);
            if probe_to_relay_blocked || relay_to_home_blocked {
                continue;
            }
            let relay_dist = (r.pos_au - home_pos).length().max(1e-6);
            let relay_strength = compute_signal_strength_pct(relay_dist, r.antenna_gain_db);
            if relay_strength >= 5.0 {
                let rate = compute_data_rate_kbps(relay_strength, r.antenna_gain_db);
                if best_relay.is_none_or(|(_, best_s, _)| relay_strength > best_s) {
                    best_relay = Some((r.probe_id, relay_strength, rate));
                }
            }
        }
        if let Some((relay_id, strength, rate)) = best_relay {
            return (
                CommLinkStatus::RelayedViaOrbiter {
                    relay_probe_id: relay_id,
                },
                strength,
                rate,
                light_time_min,
            );
        }
    }

    if planet_blocked {
        (
            CommLinkStatus::BlackoutPlanetaryOccultation,
            0.0,
            0.0,
            light_time_min,
        )
    } else {
        (CommLinkStatus::SignalLostRange, 0.0, 0.0, light_time_min)
    }
}

fn compute_signal_strength_pct(dist_au: f64, antenna_gain_db: f32) -> f32 {
    // Reference 100% link at ~0.5 AU for 18 dB rover or ~5 AU for 32 dB high-gain orbiter.
    let gain_scale = 10.0_f64.powf(f64::from(antenna_gain_db - 18.0) / 14.0);
    let effective_range = 1.2 * gain_scale;
    let ratio = effective_range / (dist_au + 0.15);
    let pct = (100.0 * (ratio * ratio) / (1.0 + ratio * ratio)).clamp(0.0, 100.0);
    pct as f32
}

fn compute_data_rate_kbps(signal_strength_pct: f32, antenna_gain_db: f32) -> f64 {
    let base = if antenna_gain_db >= 30.0 { 256.0 } else { 48.0 };
    (base * f64::from(signal_strength_pct / 100.0)).max(0.5)
}

/// Formats a concise Inspector telemetry block for a probe's communications & data return link.
pub fn format_probe_comms_telemetry(probe: &SpaceProbe) -> String {
    let c = &probe.comms;
    let rate_str = if c.link_status.is_connected() {
        format!(
            "{:.0}% | {:.1} kbps | 1-Way Light: {:.1} min",
            c.signal_strength_pct, c.data_rate_kbps, c.light_time_minutes
        )
    } else {
        format!(
            "0% (Buffering) | 1-Way Light: {:.1} min",
            c.light_time_minutes
        )
    };
    format!(
        "── ⟪ COMMS & DATA LINK ⟫ ──\n• Link: {} [{}]\n• Buffer: {}/{} queued | Returned: {} (Relayed: {}) | Lost: {}",
        c.link_status.label(),
        rate_str,
        c.buffered_observations.len(),
        c.buffer_capacity,
        c.observations_transmitted,
        c.observations_relayed,
        c.observations_lost_overflow,
    )
}

/// ECS system updating all probes' radio links, blackout windows, orbiter relays, and buffered downlinks.
#[allow(
    clippy::type_complexity,
    reason = "Reads star, homeworld, target bodies, and updates probe comms states"
)]
pub fn update_probe_communications_and_downlink_system(
    time_warp: Option<Res<TimeWarp>>,
    sim_time: Option<Res<SimTime>>,
    stars: Query<(&SimPosition, &Radius), (With<CentralStar>, Without<SpaceProbe>)>,
    civ_worlds: Query<&SimPosition, (With<CivilizationState>, Without<SpaceProbe>)>,
    bodies: Query<(&SimPosition, &Radius), (With<CelestialBody>, Without<SpaceProbe>)>,
    mut probes: Query<(&mut SpaceProbe, &SimPosition, Option<&FlightComputer>)>,
) {
    if time_warp
        .as_ref()
        .is_some_and(|tw| tw.is_paused && !tw.step_once)
    {
        return;
    }

    let (star_pos, star_rad) = stars
        .iter()
        .next()
        .map_or((DVec3::ZERO, 0.00465), |(p, r)| (p.0, r.0.max(0.001)));
    let home_pos = civ_worlds
        .iter()
        .next()
        .map_or(star_pos + DVec3::X, |p| p.0);

    // Collect active orbiting relay candidates first.
    let relays: Vec<RelayOrbiterCandidate> = probes
        .iter()
        .filter_map(|(probe, pos, opt_fc)| {
            let fc = opt_fc?;
            if probe.status == ProbeStatus::InOrbit && probe.probe_type != ProbeType::Rover {
                Some(RelayOrbiterCandidate {
                    probe_id: probe.id,
                    target_entity: fc.target_entity,
                    pos_au: pos.0,
                    antenna_gain_db: probe
                        .health
                        .effective_antenna_gain_db(probe.comms.antenna_gain_db),
                })
            } else {
                None
            }
        })
        .collect();

    let dt_yr = sim_time
        .as_ref()
        .map_or(0.001, |st| st.current_dt_yr.max(0.0));

    for (mut probe, pos, opt_fc) in &mut probes {
        let host_info = opt_fc.and_then(|fc| {
            bodies
                .get(fc.target_entity)
                .ok()
                .map(|(p, r)| (fc.target_entity, p.0, r.0))
        });

        let prev_connected = probe.comms.link_status.is_connected();
        let eff_gain_db = probe
            .health
            .effective_antenna_gain_db(probe.comms.antenna_gain_db);
        let (status, strength, rate_kbps, light_min) = evaluate_probe_comm_link(
            probe.id,
            pos.0,
            eff_gain_db,
            home_pos,
            star_pos,
            star_rad,
            host_info,
            &relays,
        );

        probe.comms.link_status = status;
        probe.comms.signal_strength_pct = strength;
        probe.comms.data_rate_kbps = rate_kbps;
        probe.comms.light_time_minutes = light_min;

        if prev_connected && !status.is_connected() {
            probe.comms.blackout_events_experienced =
                probe.comms.blackout_events_experienced.saturating_add(1);
        }

        if status.is_connected() {
            // Downlink throughput scales with data rate and elapsed simulation time (at least 1 packet/tick when connected).
            let packets_budget = ((rate_kbps / 16.0) * (dt_yr * 500.0).clamp(1.0, 20.0))
                .ceil()
                .clamp(1.0, 24.0) as usize;
            let (_, unlocked_sci) = probe.comms.drain_downlink_buffer(packets_budget);
            if unlocked_sci > 0.0 {
                probe.mission_plan.pending_science_reward += unlocked_sci;
            }
        }
    }
}
