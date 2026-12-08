//! Data structures for Milestone 21: Scenario & Experiment Editor, Deterministic Seeds,
//! Parameter Grids, and Monte Carlo Batch Summaries.

use std::f64::consts::TAU;

use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::simulation::components::{
    BodyType, ClimateRegime, Composition, PlanetaryClimate, SpinState,
};
use crate::simulation::serialization::{
    CURRENT_SAVE_SCHEMA_VERSION, CelestialBodySave, DeterministicRunMetadata, SystemSaveData,
    TimeWarpSave,
};
use crate::utils::constants::{
    EARTH_MASS_SOLAR, EARTH_RADIUS_AU, G_ASTRO, JUPITER_MASS_SOLAR, SOLAR_RADIUS_AU,
};

/// Built-in scientific experiment templates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExperimentTemplate {
    #[default]
    OrbitalStabilityTest,
    HabitableZoneSweep,
    GiantImpactLab,
    CircumbinarySurvival,
}

impl ExperimentTemplate {
    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::OrbitalStabilityTest => Self::HabitableZoneSweep,
            Self::HabitableZoneSweep => Self::GiantImpactLab,
            Self::GiantImpactLab => Self::CircumbinarySurvival,
            Self::CircumbinarySurvival => Self::OrbitalStabilityTest,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OrbitalStabilityTest => "Orbital Stability Test",
            Self::HabitableZoneSweep => "Habitable-Zone Sweep",
            Self::GiantImpactLab => "Giant-Impact Lab",
            Self::CircumbinarySurvival => "Circumbinary Survival",
        }
    }

    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::OrbitalStabilityTest => "orbital_stability",
            Self::HabitableZoneSweep => "habitable_zone_sweep",
            Self::GiantImpactLab => "giant_impact_lab",
            Self::CircumbinarySurvival => "circumbinary_survival",
        }
    }
}

/// Optional parameter axis swept across a deterministic grid in batch runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParameterSweepAxis {
    #[default]
    RandomSeedsOnly,
    InitialEccentricity,
    SemiMajorAxisScale,
    PlanetMassScale,
    StarLuminosityScale,
}

impl ParameterSweepAxis {
    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::RandomSeedsOnly => Self::InitialEccentricity,
            Self::InitialEccentricity => Self::SemiMajorAxisScale,
            Self::SemiMajorAxisScale => Self::PlanetMassScale,
            Self::PlanetMassScale => Self::StarLuminosityScale,
            Self::StarLuminosityScale => Self::RandomSeedsOnly,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::RandomSeedsOnly => "Monte Carlo Seeds",
            Self::InitialEccentricity => "Eccentricity Grid",
            Self::SemiMajorAxisScale => "Semi-Major Axis Grid",
            Self::PlanetMassScale => "Planet Mass Grid",
            Self::StarLuminosityScale => "Luminosity Grid",
        }
    }
}

/// Compact serializable specification for a body inside an [`ExperimentDefinition`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExperimentBodySpec {
    pub name: String,
    pub body_type: BodyType,
    pub mass_solar: f64,
    pub radius_au: f64,
    pub semi_major_axis_au: f64,
    pub eccentricity: f64,
    pub inclination_deg: f64,
    pub mean_anomaly_deg: f64,
    pub is_central_star: bool,
    pub volatile_fraction: f64,
}

/// Physical constant overrides for reproducible scientific experiments.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ExperimentConstants {
    pub gravity_scale: f64,
    pub stellar_luminosity_scale: f64,
    pub comet_swarm_count: u32,
}

impl Default for ExperimentConstants {
    fn default() -> Self {
        Self {
            gravity_scale: 1.0,
            stellar_luminosity_scale: 1.0,
            comet_swarm_count: 0,
        }
    }
}

/// Complete shareable scenario/experiment package (`.protostellar.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExperimentDefinition {
    pub schema_version: u32,
    pub name: String,
    pub template: ExperimentTemplate,
    pub base_seed: u64,
    pub duration_years: f64,
    pub dt_yr: f64,
    pub ensemble_runs: u32,
    pub constants: ExperimentConstants,
    pub bodies: Vec<ExperimentBodySpec>,
    pub sweep_axis: ParameterSweepAxis,
    pub sweep_min: f64,
    pub sweep_max: f64,
}

impl Default for ExperimentDefinition {
    fn default() -> Self {
        Self::from_template(ExperimentTemplate::OrbitalStabilityTest)
    }
}

/// Deterministic splitmix64 PRNG helper in `[0.0, 1.0)`.
#[must_use]
pub fn deterministic_unit_f64(seed: u64, idx: u64) -> f64 {
    let mut x = seed
        .wrapping_add(idx.wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    let z = x ^ (x >> 31);
    ((z >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
}

impl ExperimentDefinition {
    /// Builds a physically grounded experiment definition for a built-in template.
    #[must_use]
    pub fn from_template(template: ExperimentTemplate) -> Self {
        match template {
            ExperimentTemplate::OrbitalStabilityTest => template_orbital_stability(),
            ExperimentTemplate::HabitableZoneSweep => template_habitable_zone_sweep(),
            ExperimentTemplate::GiantImpactLab => template_giant_impact_lab(),
            ExperimentTemplate::CircumbinarySurvival => template_circumbinary_survival(),
        }
    }

    /// Converts this experiment definition (with deterministic `seed` and optional `sweep_value`)
    /// into a live [`SystemSaveData`] ready to load directly into the 3D engine via `ImportSystemSeedJsonEvent`.
    #[must_use]
    pub fn to_system_save_data(&self, seed: u64, sweep_value: Option<f64>) -> SystemSaveData {
        let g_eff = G_ASTRO * self.constants.gravity_scale.clamp(0.1, 10.0);
        let central_mass = self
            .bodies
            .iter()
            .find(|b| b.is_central_star)
            .map_or(1.0, |b| b.mass_solar.max(0.05));
        let lum_scale = match (self.sweep_axis, sweep_value) {
            (ParameterSweepAxis::StarLuminosityScale, Some(v)) => v.clamp(0.1, 10.0),
            _ => self.constants.stellar_luminosity_scale.clamp(0.1, 10.0),
        };

        let mut bodies_save =
            Vec::with_capacity(self.bodies.len() + self.constants.comet_swarm_count as usize);
        for (idx, spec) in self.bodies.iter().enumerate() {
            bodies_save.push(self.build_body_save(
                idx,
                spec,
                seed,
                sweep_value,
                g_eff,
                central_mass,
                lum_scale,
            ));
        }

        append_comet_swarm_saves(
            &mut bodies_save,
            self.constants.comet_swarm_count,
            seed,
            g_eff,
            central_mass,
        );

        SystemSaveData {
            version: CURRENT_SAVE_SCHEMA_VERSION,
            timestamp_epoch_yr: 0.0,
            step_count: 0,
            time_warp: TimeWarpSave {
                multiplier: 1.0,
                is_paused: false,
                is_reversed: false,
            },
            bodies: bodies_save,
            run_metadata: DeterministicRunMetadata {
                seed,
                scenario_id: self.template.slug().to_string(),
                branch_name: "Experiment".to_string(),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Internal save-body synthesis helper"
    )]
    fn build_body_save(
        &self,
        idx: usize,
        spec: &ExperimentBodySpec,
        seed: u64,
        sweep_value: Option<f64>,
        g_eff: f64,
        central_mass: f64,
        lum_scale: f64,
    ) -> CelestialBodySave {
        let jitter_phase = (deterministic_unit_f64(seed, idx as u64 + 1) - 0.5) * 0.12;
        let is_non_star = !spec.body_type.is_star_or_remnant();
        let a_scale = match (self.sweep_axis, sweep_value) {
            (ParameterSweepAxis::SemiMajorAxisScale, Some(v)) if is_non_star => v,
            _ => 1.0,
        };
        let m_scale = match (self.sweep_axis, sweep_value) {
            (ParameterSweepAxis::PlanetMassScale, Some(v)) if is_non_star => v,
            _ => 1.0,
        };
        let ecc = match (self.sweep_axis, sweep_value) {
            (ParameterSweepAxis::InitialEccentricity, Some(v)) if is_non_star => v.clamp(0.0, 0.85),
            _ => spec.eccentricity.clamp(0.0, 0.85),
        };

        let mass = (spec.mass_solar * m_scale).max(1e-12);
        let a = (spec.semi_major_axis_au * a_scale).max(0.0);
        let (pos, vel) = if spec.is_central_star || a <= 1e-9 {
            (DVec3::ZERO, DVec3::ZERO)
        } else {
            let phase = spec.mean_anomaly_deg.to_radians() + jitter_phase;
            let inc = spec.inclination_deg.to_radians();
            let r_peri = a * (1.0 - ecc);
            let v_peri = (g_eff * (central_mass + mass) * (1.0 + ecc) / r_peri.max(1e-6)).sqrt();
            let x = r_peri * phase.cos();
            let z = r_peri * phase.sin();
            let vx = -v_peri * phase.sin();
            let vz = v_peri * phase.cos();
            (
                DVec3::new(x, z * inc.sin(), z * inc.cos()),
                DVec3::new(vx, vz * inc.sin(), vz * inc.cos()),
            )
        };

        let lum = if spec.body_type.is_star_or_remnant() {
            mass.powf(3.5).clamp(0.01, 1000.0) * lum_scale
        } else {
            0.0
        };
        let eq_temp = if spec.body_type.is_star_or_remnant() {
            5778.0 * mass.powf(0.5)
        } else {
            (278.5 * (central_mass.powf(3.5) * lum_scale).powf(0.25) / a.max(0.05).sqrt())
                .clamp(35.0, 2500.0)
        };
        let climate = if spec.body_type.is_planet() {
            let regime = if eq_temp < 255.0 {
                ClimateRegime::SnowballIceAge
            } else if eq_temp <= 330.0 {
                ClimateRegime::TemperateHabitable
            } else {
                ClimateRegime::RunawayVenusian
            };
            Some(PlanetaryClimate {
                surface_temperature_k: eq_temp as f32,
                equilibrium_temperature_k: eq_temp as f32,
                climate_regime: regime,
                ..default()
            })
        } else {
            None
        };

        CelestialBodySave {
            save_id: Some((idx + 1) as u64),
            name: spec.name.clone(),
            body_type: spec.body_type,
            position: pos,
            velocity: vel,
            mass,
            radius: spec.radius_au,
            temperature: eq_temp,
            luminosity: lum,
            composition: Composition::from_volatile_fraction(spec.volatile_fraction),
            spin: SpinState::default(),
            is_central_star: spec.is_central_star,
            climate,
            ..Default::default()
        }
    }
}

fn append_comet_swarm_saves(
    bodies_save: &mut Vec<CelestialBodySave>,
    comet_count: u32,
    seed: u64,
    g_eff: f64,
    central_mass: f64,
) {
    for c in 0..comet_count {
        let u1 = deterministic_unit_f64(seed, 10_000 + u64::from(c) * 3);
        let u2 = deterministic_unit_f64(seed, 10_001 + u64::from(c) * 3);
        let u3 = deterministic_unit_f64(seed, 10_002 + u64::from(c) * 3);
        let a_c = 2.5 + u1 * 6.0;
        let e_c = 0.25 + u2 * 0.45;
        let phi = u3 * TAU;
        let r_p = a_c * (1.0 - e_c);
        let v_p = (g_eff * central_mass * (1.0 + e_c) / r_p.max(0.1)).sqrt();
        bodies_save.push(CelestialBodySave {
            save_id: Some(10_000 + u64::from(c)),
            name: format!("Experiment Comet #{}", c + 1),
            body_type: BodyType::Comet,
            position: DVec3::new(r_p * phi.cos(), (u2 - 0.5) * 0.4, r_p * phi.sin()),
            velocity: DVec3::new(-v_p * phi.sin(), 0.0, v_p * phi.cos()),
            mass: EARTH_MASS_SOLAR * 1e-6,
            radius: EARTH_RADIUS_AU * 0.01,
            temperature: 90.0,
            composition: Composition::from_volatile_fraction(0.75),
            ..Default::default()
        });
    }
}

fn template_orbital_stability() -> ExperimentDefinition {
    ExperimentDefinition {
        schema_version: 1,
        name: "Compact 4-Planet Stability Test".into(),
        template: ExperimentTemplate::OrbitalStabilityTest,
        base_seed: 2_026_001,
        duration_years: 25.0,
        dt_yr: 0.005,
        ensemble_runs: 12,
        constants: ExperimentConstants::default(),
        bodies: vec![
            star_spec("Experiment Star (1.0 M☉)", 1.0, SOLAR_RADIUS_AU, true, 0.0),
            planet_spec(
                "Inner Rocky",
                BodyType::TerrestrialPlanet,
                EARTH_MASS_SOLAR * 1.2,
                EARTH_RADIUS_AU * 1.06,
                0.65,
                0.03,
                0.5,
                0.0,
                0.05,
            ),
            planet_spec(
                "Temperate World",
                BodyType::TerrestrialPlanet,
                EARTH_MASS_SOLAR,
                EARTH_RADIUS_AU,
                1.02,
                0.02,
                0.8,
                95.0,
                0.12,
            ),
            planet_spec(
                "Super-Earth",
                BodyType::SuperEarth,
                EARTH_MASS_SOLAR * 4.5,
                EARTH_RADIUS_AU * 1.65,
                1.58,
                0.04,
                1.2,
                210.0,
                0.18,
            ),
            planet_spec(
                "Outer Giant",
                BodyType::GasGiant,
                JUPITER_MASS_SOLAR,
                EARTH_RADIUS_AU * 11.2,
                3.20,
                0.05,
                1.5,
                315.0,
                0.85,
            ),
        ],
        sweep_axis: ParameterSweepAxis::InitialEccentricity,
        sweep_min: 0.01,
        sweep_max: 0.30,
    }
}

fn template_habitable_zone_sweep() -> ExperimentDefinition {
    ExperimentDefinition {
        schema_version: 1,
        name: "Habitable-Zone Insolation Sweep".into(),
        template: ExperimentTemplate::HabitableZoneSweep,
        base_seed: 2_026_002,
        duration_years: 15.0,
        dt_yr: 0.005,
        ensemble_runs: 12,
        constants: ExperimentConstants::default(),
        bodies: vec![
            star_spec("G2V Host Star", 1.0, SOLAR_RADIUS_AU, true, 0.0),
            planet_spec(
                "Probe World Alpha",
                BodyType::TerrestrialPlanet,
                EARTH_MASS_SOLAR,
                EARTH_RADIUS_AU,
                0.80,
                0.01,
                0.2,
                15.0,
                0.15,
            ),
            planet_spec(
                "Probe World Beta",
                BodyType::TerrestrialPlanet,
                EARTH_MASS_SOLAR,
                EARTH_RADIUS_AU,
                1.05,
                0.01,
                0.4,
                135.0,
                0.15,
            ),
            planet_spec(
                "Probe World Gamma",
                BodyType::TerrestrialPlanet,
                EARTH_MASS_SOLAR,
                EARTH_RADIUS_AU,
                1.38,
                0.02,
                0.6,
                255.0,
                0.20,
            ),
        ],
        sweep_axis: ParameterSweepAxis::SemiMajorAxisScale,
        sweep_min: 0.70,
        sweep_max: 1.50,
    }
}

fn template_giant_impact_lab() -> ExperimentDefinition {
    ExperimentDefinition {
        schema_version: 1,
        name: "Proto-Earth & Impactor Crossing Lab".into(),
        template: ExperimentTemplate::GiantImpactLab,
        base_seed: 2_026_003,
        duration_years: 12.0,
        dt_yr: 0.003,
        ensemble_runs: 12,
        constants: ExperimentConstants {
            comet_swarm_count: 6,
            ..Default::default()
        },
        bodies: vec![
            star_spec("Young Sun", 1.0, SOLAR_RADIUS_AU, true, 0.0),
            planet_spec(
                "Proto-Earth",
                BodyType::TerrestrialPlanet,
                EARTH_MASS_SOLAR * 0.9,
                EARTH_RADIUS_AU * 0.96,
                1.00,
                0.01,
                0.0,
                0.0,
                0.08,
            ),
            planet_spec(
                "Theia Impactor",
                BodyType::TerrestrialPlanet,
                EARTH_MASS_SOLAR * 0.14,
                EARTH_RADIUS_AU * 0.55,
                1.02,
                0.12,
                1.0,
                28.0,
                0.04,
            ),
            planet_spec(
                "Perturber Jupiter",
                BodyType::GasGiant,
                JUPITER_MASS_SOLAR,
                EARTH_RADIUS_AU * 11.2,
                4.80,
                0.05,
                0.8,
                190.0,
                0.88,
            ),
        ],
        sweep_axis: ParameterSweepAxis::RandomSeedsOnly,
        sweep_min: 0.0,
        sweep_max: 1.0,
    }
}

fn template_circumbinary_survival() -> ExperimentDefinition {
    ExperimentDefinition {
        schema_version: 1,
        name: "Close Binary Circumbinary Survival".into(),
        template: ExperimentTemplate::CircumbinarySurvival,
        base_seed: 2_026_004,
        duration_years: 20.0,
        dt_yr: 0.003,
        ensemble_runs: 12,
        constants: ExperimentConstants::default(),
        bodies: vec![
            star_spec("Binary Primary A", 0.75, SOLAR_RADIUS_AU * 0.82, true, 0.0),
            star_spec(
                "Binary Companion B",
                0.35,
                SOLAR_RADIUS_AU * 0.48,
                false,
                0.22,
            ),
            planet_spec(
                "Tatooine-b",
                BodyType::TerrestrialPlanet,
                EARTH_MASS_SOLAR * 1.4,
                EARTH_RADIUS_AU * 1.12,
                0.95,
                0.04,
                0.5,
                45.0,
                0.12,
            ),
            planet_spec(
                "Tatooine-c",
                BodyType::IceGiant,
                EARTH_MASS_SOLAR * 15.0,
                EARTH_RADIUS_AU * 4.0,
                1.85,
                0.06,
                1.2,
                200.0,
                0.70,
            ),
        ],
        sweep_axis: ParameterSweepAxis::SemiMajorAxisScale,
        sweep_min: 0.65,
        sweep_max: 1.35,
    }
}

fn star_spec(
    name: &str,
    mass_solar: f64,
    radius_au: f64,
    is_central_star: bool,
    semi_major_axis_au: f64,
) -> ExperimentBodySpec {
    ExperimentBodySpec {
        name: name.to_string(),
        body_type: BodyType::MainSequenceStar,
        mass_solar,
        radius_au,
        semi_major_axis_au,
        eccentricity: 0.02,
        inclination_deg: 0.0,
        mean_anomaly_deg: 0.0,
        is_central_star,
        volatile_fraction: 0.98,
    }
}

#[allow(clippy::too_many_arguments, reason = "Concise preset planet builder")]
fn planet_spec(
    name: &str,
    body_type: BodyType,
    mass_solar: f64,
    radius_au: f64,
    semi_major_axis_au: f64,
    eccentricity: f64,
    inclination_deg: f64,
    mean_anomaly_deg: f64,
    volatile_fraction: f64,
) -> ExperimentBodySpec {
    ExperimentBodySpec {
        name: name.to_string(),
        body_type,
        mass_solar,
        radius_au,
        semi_major_axis_au,
        eccentricity,
        inclination_deg,
        mean_anomaly_deg,
        is_central_star: false,
        volatile_fraction,
    }
}

/// Summary metrics produced by a single headless experiment run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExperimentRunSummary {
    pub run_index: u32,
    pub seed: u64,
    pub sweep_value: Option<f64>,
    pub initial_planets: usize,
    pub surviving_planets: usize,
    pub ejected_planets: usize,
    pub mergers_count: usize,
    pub habitable_worlds: usize,
    pub mean_eccentricity: f64,
    pub inner_rocky_fraction: f64,
    pub outer_volatile_fraction: f64,
    pub stability_duration_yr: f64,
}

/// Aggregated Monte Carlo / parameter-grid distribution statistics.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BatchDistributionStats {
    pub total_runs: usize,
    pub mean_surviving_planets: f64,
    pub median_surviving_planets: f64,
    pub p10_surviving_planets: f64,
    pub p90_surviving_planets: f64,
    pub mean_habitable_worlds: f64,
    pub full_survival_rate: f64,
    pub mean_eccentricity: f64,
    pub total_mergers: usize,
    pub total_ejections: usize,
}

/// Resource backing the visual Experiment Editor & Monte Carlo Comparison Dashboard (`[Shift-G]`).
#[derive(Resource, Debug, Clone, Default)]
pub struct ExperimentEditorState {
    pub is_open: bool,
    pub definition: ExperimentDefinition,
    pub last_batch_runs: Vec<ExperimentRunSummary>,
    pub last_batch_stats: Option<BatchDistributionStats>,
    pub compare_run_a: Option<usize>,
    pub compare_run_b: Option<usize>,
    pub last_package_path: Option<String>,
    pub last_export_path: Option<String>,
}

/// Extension helper to construct a normalized `Composition` from a volatile fraction.
trait CompositionFromVolatile {
    fn from_volatile_fraction(vol: f64) -> Self;
}

impl CompositionFromVolatile for Composition {
    fn from_volatile_fraction(vol: f64) -> Self {
        let v = vol.clamp(0.0, 0.99);
        if v >= 0.70 {
            Self {
                silicate_frac: (1.0 - v) * 0.5,
                ice_frac: (1.0 - v) * 0.5,
                metal_frac: 0.0,
                gas_frac: v,
                organics_frac: 0.0,
            }
            .normalized()
        } else {
            Self {
                silicate_frac: (1.0 - v) * 0.72,
                ice_frac: v,
                metal_frac: (1.0 - v) * 0.28,
                gas_frac: 0.0,
                organics_frac: 0.0,
            }
            .normalized()
        }
    }
}
