//! Optional Spacecraft Degradation, Environmental Hazards & Failure Mode System.
//!
//! Models cumulative radiation dose (heliocentric + gas-giant radiation belts), thermal
//! cycling stress, surface dust accumulation on rovers, component aging, and deterministic
//! micrometeoroid strikes. Includes a [`SpacecraftFailureMode::Relaxed`] option for players
//! who prefer pure exploration without hardware degradation.

use std::fmt::Write as _;

use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::simulation::components::{
    BodyType, CelestialBody, CentralStar, PlanetaryClimate, SimPosition, VolatileInventory,
};
use crate::simulation::resources::{SimTime, TimeWarp};

use super::missions::ProbeInstrument;
use super::{FlightComputer, ProbeStatus, ProbeType, SpaceProbe};

/// Global toggle controlling whether spacecraft suffer environmental wear and faults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SpacecraftFailureMode {
    /// Zero hardware wear or faults — ideal for pure exploration.
    Relaxed,
    /// Balanced physical wear from radiation, thermal stress, dust, aging, and micrometeoroids.
    #[default]
    Realistic,
    /// Accelerated (2.2×) hazards and component wear for high-stakes mission management.
    Harsh,
}

impl SpacecraftFailureMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Relaxed => "Relaxed (No Wear)",
            Self::Realistic => "Realistic Wear",
            Self::Harsh => "Harsh Hazards (2.2×)",
        }
    }

    pub const fn hazard_multiplier(self) -> f64 {
        match self {
            Self::Relaxed => 0.0,
            Self::Realistic => 1.0,
            Self::Harsh => 2.2,
        }
    }

    pub const fn cycle(self) -> Self {
        match self {
            Self::Relaxed => Self::Realistic,
            Self::Realistic => Self::Harsh,
            Self::Harsh => Self::Relaxed,
        }
    }
}

/// Global resource storing the active spacecraft failure/degradation difficulty mode.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
pub struct SpacecraftFailureSettings {
    pub mode: SpacecraftFailureMode,
}

/// Per-probe hardware health, environmental stress accumulators, and active fault log.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpacecraftHealthState {
    pub bus_integrity_pct: f32,
    pub power_system_pct: f32,
    pub antenna_health_pct: f32,
    pub instrument_health: Vec<(ProbeInstrument, f32)>,
    pub cumulative_radiation_krad: f64,
    pub thermal_stress_level: f32,
    pub dust_accumulation_pct: f32,
    pub micrometeoroid_hits: u32,
    pub age_years: f64,
    pub in_safe_mode: bool,
    #[serde(default)]
    pub active_faults: Vec<String>,
}

impl Default for SpacecraftHealthState {
    fn default() -> Self {
        Self::new_nominal(&[
            ProbeInstrument::Spectrometer,
            ProbeInstrument::ThermalRadiometer,
            ProbeInstrument::RadarAltimeter,
            ProbeInstrument::Magnetometer,
        ])
    }
}

impl SpacecraftHealthState {
    /// Creates a brand-new 100% nominal spacecraft health state for the mounted instruments.
    pub fn new_nominal(mounted_instruments: &[ProbeInstrument]) -> Self {
        Self {
            bus_integrity_pct: 100.0,
            power_system_pct: 100.0,
            antenna_health_pct: 100.0,
            instrument_health: mounted_instruments.iter().map(|&i| (i, 100.0)).collect(),
            cumulative_radiation_krad: 0.0,
            thermal_stress_level: 0.0,
            dust_accumulation_pct: 0.0,
            micrometeoroid_hits: 0,
            age_years: 0.0,
            in_safe_mode: false,
            active_faults: Vec::new(),
        }
    }

    /// Synchronizes tracked instrument health slots with the probe's current mission payload.
    pub fn sync_instruments(&mut self, mounted: &[ProbeInstrument]) {
        for &inst in mounted {
            if !self.instrument_health.iter().any(|(i, _)| *i == inst) {
                self.instrument_health.push((inst, 100.0));
            }
        }
    }

    /// Returns the health percentage (`0.0..=100.0`) for `instrument` (defaults to `100.0`).
    pub fn instrument_health_pct(&self, instrument: ProbeInstrument) -> f32 {
        self.instrument_health
            .iter()
            .find(|(i, _)| *i == instrument)
            .map_or(100.0, |(_, h)| *h)
    }

    /// Returns `true` if `instrument` is still operational (`>= 15%` health).
    pub fn is_instrument_operational(&self, instrument: ProbeInstrument) -> bool {
        self.instrument_health_pct(instrument) >= 15.0
    }

    /// Returns the uncertainty inflation factor caused by instrument degradation (`1.0` at 100%).
    pub fn uncertainty_multiplier(&self, instrument: ProbeInstrument) -> f64 {
        let h = f64::from(self.instrument_health_pct(instrument).clamp(15.0, 100.0));
        (100.0 / h).clamp(1.0, 6.5)
    }

    /// Returns effective antenna gain (dB) after accounting for dish/transponder wear.
    pub fn effective_antenna_gain_db(&self, nominal_gain_db: f32) -> f32 {
        let frac = (self.antenna_health_pct / 100.0).clamp(0.0, 1.0);
        nominal_gain_db * (0.35 + 0.65 * frac)
    }

    /// Returns effective power generation fraction (`0.15..=1.0`) after dust & power degradation.
    pub fn effective_power_efficiency(&self) -> f32 {
        let p = (self.power_system_pct / 100.0).clamp(0.0, 1.0);
        let dust_penalty = 1.0 - (self.dust_accumulation_pct / 100.0).clamp(0.0, 0.75);
        (p * dust_penalty).clamp(0.15, 1.0)
    }

    fn record_fault(&mut self, msg: String) {
        if self.active_faults.last().is_some_and(|last| last == &msg) {
            return;
        }
        if self.active_faults.len() >= 4 {
            self.active_faults.remove(0);
        }
        self.active_faults.push(msg);
    }
}

/// Local environmental conditions experienced by a probe during a simulation step.
#[derive(Debug, Clone, Copy)]
pub struct SpacecraftEnvironmentContext {
    pub heliocentric_au: f64,
    pub target_temp_k: f32,
    pub target_pressure_bar: f32,
    pub in_giant_radiation_belt: bool,
    pub probe_id: usize,
    pub step_bucket: u64,
}

/// Steps hardware degradation for one probe over `dt_yr` under `mode`.
pub fn step_spacecraft_degradation(
    health: &mut SpacecraftHealthState,
    probe_type: ProbeType,
    status: ProbeStatus,
    mounted_instruments: &[ProbeInstrument],
    env: &SpacecraftEnvironmentContext,
    dt_yr: f64,
    mode: SpacecraftFailureMode,
) {
    step_spacecraft_degradation_with_roll(
        health,
        probe_type,
        status,
        mounted_instruments,
        env,
        dt_yr,
        mode,
        true,
    );
}

/// Steps hardware degradation with explicit control over whether the micrometeoroid roll runs
/// (prevents firing the same `step_bucket` hash on 30 consecutive frames).
#[allow(
    clippy::too_many_arguments,
    reason = "Degradation model evaluates radiation, thermal, dust, aging, and strike roll"
)]
pub fn step_spacecraft_degradation_with_roll(
    health: &mut SpacecraftHealthState,
    probe_type: ProbeType,
    status: ProbeStatus,
    mounted_instruments: &[ProbeInstrument],
    env: &SpacecraftEnvironmentContext,
    dt_yr: f64,
    mode: SpacecraftFailureMode,
    roll_micrometeoroid: bool,
) {
    if mode == SpacecraftFailureMode::Relaxed || !dt_yr.is_finite() || dt_yr <= 0.0 {
        return;
    }
    health.sync_instruments(mounted_instruments);

    let mult = mode.hazard_multiplier();
    let dt_eff = dt_yr.min(2.0);
    health.age_years += dt_eff;

    // 1. Radiation dose (solar 1/r^2 flux + intense gas/ice giant radiation belts).
    let r_au = env.heliocentric_au.max(0.12);
    let solar_rad_rate = 1.6 / (r_au * r_au);
    let belt_bonus = if env.in_giant_radiation_belt && status == ProbeStatus::InOrbit {
        6.5
    } else {
        0.0
    };
    let rad_krad = (solar_rad_rate + belt_bonus) * dt_eff * mult;
    health.cumulative_radiation_krad += rad_krad;

    let rad_wear = (rad_krad * 0.22) as f32;
    health.bus_integrity_pct = (health.bus_integrity_pct - rad_wear * 0.45).max(0.0);
    health.antenna_health_pct = (health.antenna_health_pct - rad_wear * 0.35).max(0.0);

    // 2. Thermal stress from extreme heat (> 420 K) or deep cryogenic cold (< 90 K).
    let heat_excess = ((env.target_temp_k - 420.0) / 300.0).clamp(0.0, 2.0);
    let cold_excess = ((90.0 - env.target_temp_k) / 80.0).clamp(0.0, 1.5);
    let stress = (heat_excess + cold_excess).clamp(0.0, 2.0);
    health.thermal_stress_level = (stress * 0.5).clamp(0.0, 1.0);
    if stress > 0.05 {
        let thermal_wear = stress * (dt_eff * mult) as f32 * 1.4;
        health.bus_integrity_pct = (health.bus_integrity_pct - thermal_wear).max(0.0);
    }

    // 3. Surface dust accumulation on landed rovers with a dusty atmosphere.
    if probe_type == ProbeType::Rover
        && status == ProbeStatus::Landed
        && env.target_pressure_bar > 0.002
    {
        let dust_rate = f64::from(env.target_pressure_bar.clamp(0.005, 5.0).sqrt() * 2.4);
        let dust_delta = (dust_rate * dt_eff * mult) as f32;
        health.dust_accumulation_pct = (health.dust_accumulation_pct + dust_delta).min(85.0);
        if health.dust_accumulation_pct >= 45.0 {
            health.record_fault(format!(
                "Dust coating arrays ({:.0}%)",
                health.dust_accumulation_pct
            ));
        }
    }

    // 4. General aging (RTG half-life & electronics drift ~0.6%/yr).
    let aging_wear = (0.65 * dt_eff * mult) as f32;
    health.power_system_pct = (health.power_system_pct - aging_wear).max(10.0);
    let mut offline_codes: Vec<&'static str> = Vec::new();
    for (inst, h) in &mut health.instrument_health {
        let inst_wear = aging_wear * 0.75 + rad_wear * 0.40 + stress * (dt_eff * mult) as f32 * 0.6;
        *h = (*h - inst_wear).max(0.0);
        if *h < 15.0 {
            offline_codes.push(inst.short_code());
        }
    }
    for code in offline_codes {
        health.record_fault(format!("{code} OFFLINE (Degraded)"));
    }

    // 5. Deterministic micrometeoroid strike check (rolled once per bucket to prevent 30-frame bursts).
    if roll_micrometeoroid {
        let hit_hash = mix_u64(
            (env.probe_id as u64)
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(env.step_bucket.wrapping_mul(0xBF58_476D_1CE4_E5B9)),
        );
        let roll = (hit_hash as f64) / (u64::MAX as f64);
        let strike_prob = (0.045 * dt_eff * mult).clamp(0.0, 0.25);
        if roll < strike_prob {
            health.micrometeoroid_hits = health.micrometeoroid_hits.saturating_add(1);
            let dmg = (6.0 + ((hit_hash >> 12) % 9) as f32) * (mult.min(1.8) as f32);
            if !health.instrument_health.is_empty() && (hit_hash & 1) == 1 {
                let idx = ((hit_hash >> 4) as usize) % health.instrument_health.len();
                if let Some((inst, h)) = health.instrument_health.get_mut(idx) {
                    *h = (*h - dmg).max(0.0);
                    let code = inst.short_code();
                    health.record_fault(format!("Micrometeoroid hit {code} (-{dmg:.0}%)"));
                }
            } else {
                health.bus_integrity_pct = (health.bus_integrity_pct - dmg).max(0.0);
                health.record_fault(format!("Micrometeoroid hull hit (-{dmg:.0}%)"));
            }
        }
    }

    // 6. Safe-mode trigger if bus integrity is critical or all mounted instruments are offline.
    let any_inst_alive = mounted_instruments.is_empty()
        || mounted_instruments
            .iter()
            .any(|&i| health.is_instrument_operational(i));
    health.in_safe_mode = health.bus_integrity_pct < 25.0 || !any_inst_alive;
    if health.in_safe_mode {
        health.record_fault("SAFE MODE: Critical hardware degradation".to_string());
    }
}

const fn mix_u64(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Formats a concise Inspector telemetry block for spacecraft hardware health & faults.
pub fn format_probe_health_telemetry(probe: &SpaceProbe, mode: SpacecraftFailureMode) -> String {
    let h = &probe.health;
    let status_tag = if h.in_safe_mode {
        "SAFE MODE"
    } else {
        mode.label()
    };
    let mut out = format!(
        "── ⟪ SPACECRAFT HEALTH ({status_tag}) ⟫ ──\n• Bus: {:.0}% | Power: {:.0}% | Antenna: {:.0}% | Age: {:.1} yr\n• Rad: {:.1} krad | Dust: {:.0}% | Hits: {}",
        h.bus_integrity_pct,
        h.power_system_pct,
        h.antenna_health_pct,
        h.age_years,
        h.cumulative_radiation_krad,
        h.dust_accumulation_pct,
        h.micrometeoroid_hits,
    );
    if !h.instrument_health.is_empty() {
        let parts: Vec<String> = h
            .instrument_health
            .iter()
            .map(|(inst, val)| {
                if *val < 15.0 {
                    format!("{} OFF", inst.short_code())
                } else {
                    format!("{} {:.0}%", inst.short_code(), val)
                }
            })
            .collect();
        let _ = write!(out, "\n• Instruments: {}", parts.join(", "));
    }
    if let Some(fault) = h.active_faults.last() {
        let _ = write!(out, "\n• Alert: {fault}");
    }
    out
}

/// ECS system stepping environmental degradation for all active probes when failure mode is enabled.
#[allow(
    clippy::type_complexity,
    reason = "Queries star, target body environments, and mutable SpaceProbe health state"
)]
pub fn update_spacecraft_degradation_system(
    time_warp: Option<Res<TimeWarp>>,
    sim_time: Option<Res<SimTime>>,
    settings: Option<Res<SpacecraftFailureSettings>>,
    stars: Query<&SimPosition, (With<CentralStar>, Without<SpaceProbe>)>,
    targets: Query<
        (
            &CelestialBody,
            Option<&PlanetaryClimate>,
            Option<&VolatileInventory>,
        ),
        Without<SpaceProbe>,
    >,
    mut probes: Query<(&mut SpaceProbe, &SimPosition, Option<&FlightComputer>)>,
) {
    let mode = settings
        .as_deref()
        .map_or(SpacecraftFailureMode::Relaxed, |s| s.mode);
    if mode == SpacecraftFailureMode::Relaxed {
        return;
    }
    if time_warp
        .as_ref()
        .is_some_and(|tw| tw.is_paused && !tw.step_once)
    {
        return;
    }
    let (dt_yr, step_count) = sim_time
        .as_ref()
        .map_or((0.0, 0), |st| (st.current_dt_yr, st.step_count));
    if !dt_yr.is_finite() || dt_yr <= 0.0 {
        return;
    }
    let star_pos = stars.iter().next().map_or(DVec3::ZERO, |p| p.0);

    for (mut probe, pos, opt_fc) in &mut probes {
        let p_status = probe.status;
        let (target_temp_k, target_pressure_bar, in_giant_belt) = if p_status
            == ProbeStatus::Transit
        {
            (220.0, 0.0, false)
        } else {
            opt_fc
                .and_then(|fc| targets.get(fc.target_entity).ok())
                .map_or((220.0, 0.0, false), |(body, opt_clim, opt_vol)| {
                    let temp = opt_clim.map_or(220.0, |c| c.surface_temperature_k);
                    let press = opt_vol.map_or(0.0, |v| v.atmospheric_pressure_bar);
                    let giant = matches!(body.body_type, BodyType::GasGiant | BodyType::IceGiant);
                    (temp, press, giant)
                })
        };

        let env = SpacecraftEnvironmentContext {
            heliocentric_au: (pos.0 - star_pos).length().max(0.1),
            target_temp_k,
            target_pressure_bar,
            in_giant_radiation_belt: in_giant_belt,
            probe_id: probe.id,
            step_bucket: step_count / 30,
        };
        let p_type = probe.probe_type;
        let mounted = probe.mission_plan.mounted_instruments.clone();
        step_spacecraft_degradation_with_roll(
            &mut probe.health,
            p_type,
            p_status,
            &mounted,
            &env,
            dt_yr,
            mode,
            step_count.is_multiple_of(30),
        );
    }
}
