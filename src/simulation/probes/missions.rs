//! Probe Mission Plans, Instrument Budgets, Time-Series Observations & Mission Report Export.
//!
//! Turns probe arrivals into structured scientific missions with selectable survey targets,
//! mounted instruments, power/fuel budgets, objective tracking, and persistent time-series
//! observations with timestamps, instrument settings, uncertainty, provenance, reading
//! comparison, and JSON/CSV mission report export.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::game::ui::NotificationToast;
use crate::simulation::components::{
    BiosphereState, Composition, PlanetaryClimate, VolatileInventory,
};
use crate::simulation::economy::ScienceData;

use super::{FlightComputer, ProbeStatus, ProbeType, SpaceProbe};

/// Maximum number of time-series observations retained per probe.
pub const MAX_PROBE_OBSERVATIONS: usize = 200;

/// Scientific instrument mountable on a spacecraft payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProbeInstrument {
    Spectrometer,
    Magnetometer,
    RadarAltimeter,
    ThermalRadiometer,
    CoreDrillLab,
}

impl ProbeInstrument {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Spectrometer => "IR/UV Spectrometer",
            Self::Magnetometer => "Fluxgate Magnetometer",
            Self::RadarAltimeter => "Subsurface Radar",
            Self::ThermalRadiometer => "Thermal Radiometer",
            Self::CoreDrillLab => "Regolith Core Lab",
        }
    }

    pub const fn short_code(self) -> &'static str {
        match self {
            Self::Spectrometer => "SPEC",
            Self::Magnetometer => "MAG",
            Self::RadarAltimeter => "RADAR",
            Self::ThermalRadiometer => "THERM",
            Self::CoreDrillLab => "DRILL",
        }
    }

    /// Electrical power draw (Watts) during an active observation cycle.
    pub const fn power_draw_watts(self) -> f32 {
        match self {
            Self::Spectrometer => 26.0,
            Self::Magnetometer => 12.0,
            Self::RadarAltimeter => 34.0,
            Self::ThermalRadiometer => 16.0,
            Self::CoreDrillLab => 42.0,
        }
    }

    /// Stationkeeping / attitude / drill positioning delta-v cost (m/s) per observation.
    pub const fn fuel_cost_ms(self) -> f64 {
        match self {
            Self::Spectrometer => 2.5,
            Self::Magnetometer => 1.0,
            Self::RadarAltimeter => 4.0,
            Self::ThermalRadiometer => 1.5,
            Self::CoreDrillLab => 3.5,
        }
    }

    /// Nominal relative 1-sigma calibration uncertainty (fractional).
    pub const fn base_uncertainty_frac(self) -> f64 {
        match self {
            Self::Spectrometer => 0.035,
            Self::Magnetometer => 0.025,
            Self::RadarAltimeter => 0.030,
            Self::ThermalRadiometer => 0.015,
            Self::CoreDrillLab => 0.012,
        }
    }
}

/// High-level survey focus selected for a probe mission plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ProbeSurveyTarget {
    #[default]
    FullMultiBandSurvey,
    AtmosphereAndClimate,
    SurfaceAndInterior,
    BiosignaturesAndHabitats,
    MagnetosphereAndSpaceWeather,
}

impl ProbeSurveyTarget {
    pub const fn label(self) -> &'static str {
        match self {
            Self::FullMultiBandSurvey => "Full Multi-Band Survey",
            Self::AtmosphereAndClimate => "Atmosphere & Climate",
            Self::SurfaceAndInterior => "Surface & Interior",
            Self::BiosignaturesAndHabitats => "Biosignatures & Habitats",
            Self::MagnetosphereAndSpaceWeather => "Magnetosphere & Weather",
        }
    }

    pub const fn cycle(self) -> Self {
        match self {
            Self::FullMultiBandSurvey => Self::AtmosphereAndClimate,
            Self::AtmosphereAndClimate => Self::SurfaceAndInterior,
            Self::SurfaceAndInterior => Self::BiosignaturesAndHabitats,
            Self::BiosignaturesAndHabitats => Self::MagnetosphereAndSpaceWeather,
            Self::MagnetosphereAndSpaceWeather => Self::FullMultiBandSurvey,
        }
    }
}

/// Specific measurable objective within a [`ProbeMissionPlan`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MissionObjective {
    pub id: String,
    pub description: String,
    pub required_instrument: ProbeInstrument,
    pub target_samples: u32,
    pub completed_samples: u32,
    pub science_reward: f64,
    pub completed: bool,
}

/// Mission plan defining a probe's instruments, budgets, and scientific objectives.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeMissionPlan {
    pub mission_name: String,
    pub survey_target: ProbeSurveyTarget,
    pub mounted_instruments: Vec<ProbeInstrument>,
    pub power_generation_watts: f32,
    pub battery_wh: f32,
    pub battery_capacity_wh: f32,
    pub fuel_dv_remaining_ms: f64,
    pub fuel_dv_capacity_ms: f64,
    pub objectives: Vec<MissionObjective>,
    pub total_science_earned: f64,
    #[serde(default)]
    pub pending_science_reward: f64,
    pub mission_complete: bool,
    pub active_instrument_cursor: usize,
}

impl Default for ProbeMissionPlan {
    fn default() -> Self {
        Self::for_survey_target(
            ProbeType::Orbiter,
            "Target",
            ProbeSurveyTarget::FullMultiBandSurvey,
        )
    }
}

impl ProbeMissionPlan {
    /// Constructs a tailored mission plan for a probe class, target world, and survey focus.
    pub fn for_survey_target(
        probe_type: ProbeType,
        target_name: &str,
        survey_target: ProbeSurveyTarget,
    ) -> Self {
        let is_rover = probe_type == ProbeType::Rover;
        let mounted_instruments = match survey_target {
            ProbeSurveyTarget::AtmosphereAndClimate => {
                vec![
                    ProbeInstrument::Spectrometer,
                    ProbeInstrument::ThermalRadiometer,
                ]
            }
            ProbeSurveyTarget::SurfaceAndInterior => {
                if is_rover {
                    vec![
                        ProbeInstrument::CoreDrillLab,
                        ProbeInstrument::RadarAltimeter,
                        ProbeInstrument::ThermalRadiometer,
                    ]
                } else {
                    vec![
                        ProbeInstrument::RadarAltimeter,
                        ProbeInstrument::ThermalRadiometer,
                    ]
                }
            }
            ProbeSurveyTarget::BiosignaturesAndHabitats => {
                if is_rover {
                    vec![
                        ProbeInstrument::CoreDrillLab,
                        ProbeInstrument::Spectrometer,
                        ProbeInstrument::ThermalRadiometer,
                    ]
                } else {
                    vec![
                        ProbeInstrument::Spectrometer,
                        ProbeInstrument::ThermalRadiometer,
                    ]
                }
            }
            ProbeSurveyTarget::MagnetosphereAndSpaceWeather => {
                vec![ProbeInstrument::Magnetometer, ProbeInstrument::Spectrometer]
            }
            ProbeSurveyTarget::FullMultiBandSurvey => {
                if is_rover {
                    vec![
                        ProbeInstrument::CoreDrillLab,
                        ProbeInstrument::Spectrometer,
                        ProbeInstrument::ThermalRadiometer,
                        ProbeInstrument::Magnetometer,
                    ]
                } else {
                    vec![
                        ProbeInstrument::Spectrometer,
                        ProbeInstrument::ThermalRadiometer,
                        ProbeInstrument::RadarAltimeter,
                        ProbeInstrument::Magnetometer,
                    ]
                }
            }
        };

        let objectives: Vec<MissionObjective> = mounted_instruments
            .iter()
            .enumerate()
            .map(|(idx, &inst)| MissionObjective {
                id: format!("obj_{}_{}", idx + 1, inst.short_code().to_lowercase()),
                description: format!("{} survey of {target_name}", inst.label()),
                required_instrument: inst,
                target_samples: 2,
                completed_samples: 0,
                science_reward: if inst == ProbeInstrument::CoreDrillLab {
                    95.0
                } else {
                    60.0
                },
                completed: false,
            })
            .collect();

        let (battery_cap, fuel_cap, power_gen) = if is_rover {
            (220.0_f32, 140.0_f64, 85.0_f32)
        } else {
            (320.0_f32, 260.0_f64, 120.0_f32)
        };

        Self {
            mission_name: format!("{} — {}", target_name, survey_target.label()),
            survey_target,
            mounted_instruments,
            power_generation_watts: power_gen,
            battery_wh: battery_cap,
            battery_capacity_wh: battery_cap,
            fuel_dv_remaining_ms: fuel_cap,
            fuel_dv_capacity_ms: fuel_cap,
            objectives,
            total_science_earned: 0.0,
            pending_science_reward: 0.0,
            mission_complete: false,
            active_instrument_cursor: 0,
        }
    }

    /// Recharges battery from solar/RTG output scaled by heliocentric distance (AU).
    pub fn recharge_power(&mut self, heliocentric_au: f64, dt_hours: f32) {
        let r = heliocentric_au.max(0.15) as f32;
        let solar_watts = (self.power_generation_watts / (r * r)).clamp(0.0, 260.0);
        let rtg_floor_watts = 45.0_f32;
        let net_watts = solar_watts.max(rtg_floor_watts);
        let charge_wh = net_watts * dt_hours.clamp(0.0, 24.0) * 0.35;
        self.battery_wh = (self.battery_wh + charge_wh).min(self.battery_capacity_wh);
    }

    /// Selects the next operational mounted instrument, prioritizing incomplete objectives.
    pub fn select_next_operational_instrument(
        &mut self,
        is_operational: impl Fn(ProbeInstrument) -> bool,
    ) -> Option<ProbeInstrument> {
        if self.mounted_instruments.is_empty() {
            return None;
        }
        if let Some(obj) = self
            .objectives
            .iter()
            .find(|o| !o.completed && is_operational(o.required_instrument))
        {
            return Some(obj.required_instrument);
        }
        let len = self.mounted_instruments.len();
        for _ in 0..len {
            let idx = self.active_instrument_cursor % len;
            self.active_instrument_cursor = self.active_instrument_cursor.wrapping_add(1);
            if let Some(&inst) = self.mounted_instruments.get(idx)
                && is_operational(inst)
            {
                return Some(inst);
            }
        }
        None
    }

    /// Selects the next mounted instrument, prioritizing incomplete objectives.
    pub fn select_next_instrument(&mut self) -> Option<ProbeInstrument> {
        self.select_next_operational_instrument(|_| true)
    }

    /// Returns `(completed_count, total_count)` of mission objectives.
    pub fn objective_progress(&self) -> (usize, usize) {
        let done = self.objectives.iter().filter(|o| o.completed).count();
        (done, self.objectives.len())
    }
}

/// Single timestamped scientific observation with instrument settings, uncertainty, and provenance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScientificObservation {
    pub sequence_id: u32,
    pub timestamp_epoch_yr: f64,
    pub probe_id: usize,
    pub probe_type: ProbeType,
    pub target_name: String,
    pub instrument: ProbeInstrument,
    pub instrument_mode: String,
    pub altitude_km: f64,
    pub latitude_deg: Option<f64>,
    pub longitude_deg: Option<f64>,
    pub metric_name: String,
    pub measured_value: f64,
    pub unit: String,
    pub uncertainty_sigma: f64,
    pub snr: f64,
    pub summary: String,
    pub provenance: String,
}

/// Statistical comparison between two stored observations of the same metric.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObservationComparison {
    pub metric_name: String,
    pub unit: String,
    pub first_epoch_yr: f64,
    pub latest_epoch_yr: f64,
    pub first_value: f64,
    pub latest_value: f64,
    pub delta_value: f64,
    pub significance_sigma: f64,
}

/// Compares two scientific observations, computing delta and combined-sigma significance.
pub fn compare_observations(
    first: &ScientificObservation,
    latest: &ScientificObservation,
) -> ObservationComparison {
    let delta = latest.measured_value - first.measured_value;
    let combined_sigma =
        (first.uncertainty_sigma.powi(2) + latest.uncertainty_sigma.powi(2)).sqrt();
    let significance = if combined_sigma > 1e-9 {
        delta.abs() / combined_sigma
    } else {
        0.0
    };
    ObservationComparison {
        metric_name: latest.metric_name.clone(),
        unit: latest.unit.clone(),
        first_epoch_yr: first.timestamp_epoch_yr,
        latest_epoch_yr: latest.timestamp_epoch_yr,
        first_value: first.measured_value,
        latest_value: latest.measured_value,
        delta_value: delta,
        significance_sigma: significance,
    }
}

/// Computes first-vs-latest reading comparisons for every distinct metric observed by a probe.
pub fn summarize_observation_comparisons(
    observations: &[ScientificObservation],
) -> Vec<ObservationComparison> {
    let mut metrics: Vec<&str> = Vec::new();
    for obs in observations {
        if !metrics.contains(&obs.metric_name.as_str()) {
            metrics.push(obs.metric_name.as_str());
        }
    }

    let mut out = Vec::new();
    for metric in metrics {
        let mut iter = observations.iter().filter(|o| o.metric_name == metric);
        if let Some(first) = iter.next()
            && let Some(last) = iter.next_back()
        {
            out.push(compare_observations(first, last));
        }
    }
    out
}

/// Complete exportable probe mission report with plan, comparisons, and full observation log.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeMissionReport {
    pub probe_id: usize,
    pub probe_type: ProbeType,
    pub status: ProbeStatus,
    pub target_name: String,
    pub mission_plan: ProbeMissionPlan,
    pub observation_count: usize,
    pub comparisons: Vec<ObservationComparison>,
    pub observations: Vec<ScientificObservation>,
}

/// Global planner resource storing the default survey focus for newly launched probes.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProbeMissionPlannerState {
    pub default_survey_target: ProbeSurveyTarget,
    pub last_exported_report_path: Option<String>,
}

/// Event requesting a complete JSON + CSV mission report export for a specific probe entity.
#[derive(Message, Debug, Clone)]
pub struct ExportProbeMissionReportEvent {
    pub probe_entity: Entity,
    pub output_dir_override: Option<PathBuf>,
}

/// Context passed into [`record_probe_mission_observation`] describing the observed world.
pub struct ObservationTargetContext<'a> {
    pub target_name: &'a str,
    pub elapsed_years: f64,
    pub altitude_km: f64,
    pub heliocentric_au: f64,
    pub opt_comp: Option<&'a Composition>,
    pub opt_climate: Option<&'a PlanetaryClimate>,
    pub opt_vol: Option<&'a VolatileInventory>,
    pub opt_bio: Option<&'a BiosphereState>,
}

/// Executes one instrument observation cycle against the live target world, updating budgets,
/// objectives, time-series observations, and `probe.latest_assay`.
pub fn record_probe_mission_observation(
    probe: &mut SpaceProbe,
    ctx: &ObservationTargetContext<'_>,
) -> Option<ScientificObservation> {
    if probe.health.in_safe_mode {
        probe.latest_assay =
            "SAFE MODE: Critical hardware degradation — science operations suspended".to_string();
        return None;
    }

    // Recharge between observation cycles scaled by power system / dust efficiency.
    let power_eff = probe.health.effective_power_efficiency();
    probe
        .mission_plan
        .recharge_power(ctx.heliocentric_au, 2.5 * power_eff);

    // Select an operational mounted instrument (skipping any degraded/offline instruments).
    let health_ref = &probe.health;
    let Some(instrument) = probe
        .mission_plan
        .select_next_operational_instrument(|inst| health_ref.is_instrument_operational(inst))
    else {
        probe.health.in_safe_mode = true;
        probe.latest_assay = "SAFE MODE: All mounted science instruments offline".to_string();
        return None;
    };
    let power_cost_wh = instrument.power_draw_watts() * 0.5;
    let fuel_cost_ms = instrument.fuel_cost_ms();

    if probe.mission_plan.battery_wh < power_cost_wh
        || probe.mission_plan.fuel_dv_remaining_ms < fuel_cost_ms
    {
        probe.latest_assay = format!(
            "Standby ({} paused): Bat {:.0}/{:.0} Wh | Fuel {:.1} m/s",
            instrument.short_code(),
            probe.mission_plan.battery_wh,
            probe.mission_plan.battery_capacity_wh,
            probe.mission_plan.fuel_dv_remaining_ms,
        );
        return None;
    }

    probe.mission_plan.battery_wh = (probe.mission_plan.battery_wh - power_cost_wh).max(0.0);
    probe.mission_plan.fuel_dv_remaining_ms =
        (probe.mission_plan.fuel_dv_remaining_ms - fuel_cost_ms).max(0.0);

    let (metric_name, measured_value, unit) = measure_instrument_observable(instrument, ctx);
    let range_factor = if probe.status == ProbeStatus::Landed {
        0.75
    } else {
        1.0 + (ctx.altitude_km / 25_000.0).clamp(0.0, 2.5)
    };
    let health_noise_mult = probe.health.uncertainty_multiplier(instrument);
    let uncertainty_sigma = (measured_value.abs().max(1.0)
        * instrument.base_uncertainty_frac()
        * range_factor
        * health_noise_mult)
        .max(1e-4);
    let snr = (measured_value.abs() / uncertainty_sigma).clamp(1.5, 250.0);

    let seq_id = (probe.observations.len() as u32).saturating_add(1);
    let mode = if probe.status == ProbeStatus::Landed {
        "In-Situ Surface".to_string()
    } else {
        format!("Orbital Nadir ({:.0} km)", ctx.altitude_km)
    };
    let (lat, lon) = probe
        .surface_lat_lon_deg()
        .map_or((None, None), |(la, lo)| (Some(la), Some(lo)));

    let summary = format!(
        "[{}] {}: {:.2} ± {:.2} {} (SNR {:.1}σ)",
        instrument.short_code(),
        metric_name,
        measured_value,
        uncertainty_sigma,
        unit,
        snr
    );
    let rich_assay = super::transfer::synthesize_probe_assay(
        probe.probe_type,
        probe.samples_collected.max(seq_id),
        ctx.opt_comp,
        ctx.opt_climate,
        ctx.opt_bio,
    );
    let provenance = format!(
        "Probe #{} [{:?}] | {} ({}) | T+{:.3} yr",
        probe.id,
        probe.probe_type,
        instrument.label(),
        mode,
        ctx.elapsed_years
    );

    let obs = ScientificObservation {
        sequence_id: seq_id,
        timestamp_epoch_yr: ctx.elapsed_years,
        probe_id: probe.id,
        probe_type: probe.probe_type,
        target_name: ctx.target_name.to_string(),
        instrument,
        instrument_mode: mode,
        altitude_km: ctx.altitude_km,
        latitude_deg: lat,
        longitude_deg: lon,
        metric_name,
        measured_value,
        unit,
        uncertainty_sigma,
        snr,
        summary: summary.clone(),
        provenance,
    };

    if probe.observations.len() >= MAX_PROBE_OBSERVATIONS {
        probe.observations.remove(0);
    }
    probe.observations.push(obs.clone());
    probe.latest_assay = format!("{summary} | {rich_assay}");

    advance_mission_objectives_and_buffer(probe, instrument, obs.clone());
    Some(obs)
}

fn advance_mission_objectives_and_buffer(
    probe: &mut SpaceProbe,
    instrument: ProbeInstrument,
    obs: ScientificObservation,
) {
    let mut unlocked_obj_science = 0.0;
    for obj in &mut probe.mission_plan.objectives {
        if !obj.completed && obj.required_instrument == instrument {
            obj.completed_samples = obj.completed_samples.saturating_add(1);
            if obj.completed_samples >= obj.target_samples {
                obj.completed = true;
                probe.mission_plan.total_science_earned += obj.science_reward;
                unlocked_obj_science += obj.science_reward;
            }
            break;
        }
    }
    if probe.comms.link_status.is_connected() {
        probe.mission_plan.pending_science_reward += unlocked_obj_science;
        probe.comms.enqueue_observation(obs, 0.0);
    } else {
        probe.comms.enqueue_observation(obs, unlocked_obj_science);
    }
    probe.mission_plan.mission_complete = !probe.mission_plan.objectives.is_empty()
        && probe.mission_plan.objectives.iter().all(|o| o.completed);
}

fn measure_instrument_observable(
    instrument: ProbeInstrument,
    ctx: &ObservationTargetContext<'_>,
) -> (String, f64, String) {
    match instrument {
        ProbeInstrument::ThermalRadiometer => {
            let temp_k = ctx
                .opt_climate
                .map_or(240.0, |c| f64::from(c.surface_temperature_k));
            ("Surface Temperature".to_string(), temp_k, "K".to_string())
        }
        ProbeInstrument::Spectrometer => {
            if let Some(bio) = ctx.opt_bio
                && bio.biomass_coverage_frac > 0.005
            {
                let pct = f64::from(bio.biomass_coverage_frac) * 100.0;
                return (
                    "Biosignature Coverage".to_string(),
                    pct,
                    "% area".to_string(),
                );
            }
            let pressure_bar = ctx
                .opt_vol
                .map_or(0.01, |v| f64::from(v.atmospheric_pressure_bar.max(0.001)));
            (
                "Atmospheric Pressure".to_string(),
                pressure_bar,
                "bar".to_string(),
            )
        }
        ProbeInstrument::RadarAltimeter => {
            let ocean_pct = ctx
                .opt_vol
                .map_or(0.0, |v| f64::from(v.ocean_coverage_frac) * 100.0);
            if ocean_pct > 1.0 {
                (
                    "Hydrosphere Coverage".to_string(),
                    ocean_pct,
                    "% surface".to_string(),
                )
            } else {
                let ice_pct = ctx
                    .opt_comp
                    .map_or(15.0, |c| c.normalized().ice_frac * 100.0);
                (
                    "Subsurface Ice Fraction".to_string(),
                    ice_pct,
                    "% mass".to_string(),
                )
            }
        }
        ProbeInstrument::Magnetometer => {
            let metal_frac = ctx.opt_comp.map_or(0.25, |c| c.normalized().metal_frac);
            let field_ut = (metal_frac * 120.0).clamp(0.5, 650.0);
            ("Magnetic Field".to_string(), field_ut, "μT".to_string())
        }
        ProbeInstrument::CoreDrillLab => {
            let organic_ppm = ctx.opt_bio.map_or_else(
                || {
                    ctx.opt_comp.map_or(12.0, |c| {
                        let n = c.normalized();
                        n.organics_frac * 800.0 + n.silicate_frac * 20.0
                    })
                },
                |b| 45.0 + f64::from(b.biomass_coverage_frac) * 950.0,
            );
            (
                "Regolith Organic Carbon".to_string(),
                organic_ppm,
                "ppm".to_string(),
            )
        }
    }
}

/// Exports a probe's complete mission plan, comparisons, and observation time series as JSON + CSV.
pub fn export_probe_mission_report(
    dir: &Path,
    probe: &SpaceProbe,
    target_name: &str,
) -> std::io::Result<(PathBuf, PathBuf)> {
    fs::create_dir_all(dir)?;
    let report = ProbeMissionReport {
        probe_id: probe.id,
        probe_type: probe.probe_type,
        status: probe.status,
        target_name: target_name.to_string(),
        mission_plan: probe.mission_plan.clone(),
        observation_count: probe.observations.len(),
        comparisons: summarize_observation_comparisons(&probe.observations),
        observations: probe.observations.clone(),
    };

    let json_path = dir.join(format!("probe_{:03}_mission_report.json", probe.id));
    let csv_path = dir.join(format!("probe_{:03}_observations.csv", probe.id));

    let json = serde_json::to_string_pretty(&report).map_err(std::io::Error::other)?;
    fs::write(&json_path, json)?;

    let mut csv = String::from(
        "seq_id,epoch_yr,probe_id,target,instrument,mode,altitude_km,metric,value,sigma,unit,snr,provenance\n",
    );
    for obs in &probe.observations {
        let _ = writeln!(
            csv,
            "{},{:.6},{},\"{}\",{},\"{}\",{:.2},\"{}\",{:.6},{:.6},\"{}\",{:.2},\"{}\"",
            obs.sequence_id,
            obs.timestamp_epoch_yr,
            obs.probe_id,
            obs.target_name.replace('"', "'"),
            obs.instrument.short_code(),
            obs.instrument_mode.replace('"', "'"),
            obs.altitude_km,
            obs.metric_name.replace('"', "'"),
            obs.measured_value,
            obs.uncertainty_sigma,
            obs.unit.replace('"', "'"),
            obs.snr,
            obs.provenance.replace('"', "'"),
        );
    }
    fs::write(&csv_path, csv)?;

    Ok((json_path, csv_path))
}

/// Formats a concise Inspector telemetry block for a probe's mission plan, budgets, and observations.
pub fn format_probe_mission_telemetry(probe: &SpaceProbe) -> String {
    let plan = &probe.mission_plan;
    let (done, total) = plan.objective_progress();
    let inst_list: Vec<&str> = plan
        .mounted_instruments
        .iter()
        .map(|i| i.short_code())
        .collect();
    let status_tag = if plan.mission_complete {
        "COMPLETE"
    } else {
        "ACTIVE"
    };
    let mut out = format!(
        "── ⟪ MISSION PLAN ({status_tag}) ⟫ ──\n• Survey: {} | Objectives: {done}/{total}\n• Payload: [{}] | Sci Earned: +{:.0}\n• Power: {:.0}/{:.0} Wh | Fuel: {:.1}/{:.0} m/s\n• Stored Observations: {} records",
        plan.survey_target.label(),
        inst_list.join(", "),
        plan.total_science_earned,
        plan.battery_wh,
        plan.battery_capacity_wh,
        plan.fuel_dv_remaining_ms,
        plan.fuel_dv_capacity_ms,
        probe.observations.len(),
    );

    let comps = summarize_observation_comparisons(&probe.observations);
    if let Some(c) = comps.first() {
        let _ = write!(
            out,
            "\n• Trend ({}): {:.2} → {:.2} {} (Δ{:+.2}, {:.1}σ)",
            c.metric_name,
            c.first_value,
            c.latest_value,
            c.unit,
            c.delta_value,
            c.significance_sigma,
        );
    }
    out
}

/// ECS system draining completed probe mission objective science rewards into [`ScienceData`].
pub fn credit_probe_mission_science_system(
    mut probes: Query<&mut SpaceProbe>,
    mut science: Option<ResMut<ScienceData>>,
) {
    let Some(ref mut sci) = science else {
        return;
    };
    for mut probe in &mut probes {
        if probe.mission_plan.pending_science_reward > 0.0 {
            let reward = probe.mission_plan.pending_science_reward;
            sci.points += reward;
            sci.lifetime_points += reward;
            probe.mission_plan.pending_science_reward = 0.0;
        }
    }
}

/// ECS system exporting complete JSON + CSV probe mission reports on [`ExportProbeMissionReportEvent`].
pub fn handle_export_probe_mission_report_system(
    mut events: MessageReader<ExportProbeMissionReportEvent>,
    probes: Query<(&SpaceProbe, Option<&FlightComputer>)>,
    mut planner: Option<ResMut<ProbeMissionPlannerState>>,
    mut toast: Option<ResMut<NotificationToast>>,
) {
    for ev in events.read() {
        let resolved = probes
            .get(ev.probe_entity)
            .ok()
            .or_else(|| {
                // If a planet/moon is selected, prefer a probe targeting that world.
                probes.iter().find(|(_, opt_fc)| {
                    opt_fc.is_some_and(|fc| fc.target_entity == ev.probe_entity)
                })
            })
            .or_else(|| {
                // Otherwise fall back to the probe with the most recorded observations.
                probes
                    .iter()
                    .max_by_key(|(p, _)| (p.observations.len(), p.id))
            });
        let Some((probe, opt_fc)) = resolved else {
            if let Some(ref mut t) = toast {
                t.message =
                    "ℹ️ No Space Probes launched yet! Select a planet and click [Launch Probe] first."
                        .to_string();
                t.timer = 3.5;
            }
            continue;
        };
        let target_name = opt_fc.map_or("Deep Space", |fc| fc.target_name.as_str());
        let dir = ev
            .output_dir_override
            .clone()
            .unwrap_or_else(|| crate::utils::app_paths::exports_dir().join("missions"));

        match export_probe_mission_report(&dir, probe, target_name) {
            Ok((json_path, csv_path)) => {
                if let Some(ref mut p) = planner {
                    p.last_exported_report_path = Some(json_path.display().to_string());
                }
                if let Some(ref mut t) = toast {
                    t.message = format!(
                        "📋 Mission Report Exported ({} obs → {} + {})",
                        probe.observations.len(),
                        json_path.display(),
                        csv_path.display()
                    );
                    t.timer = 3.5;
                }
            }
            Err(err) => {
                if let Some(ref mut t) = toast {
                    t.message = format!("⚠️ Mission report export failed: {err}");
                    t.timer = 3.0;
                }
            }
        }
    }
}
