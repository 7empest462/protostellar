//! Interactive Class-A Shkadov Stellar Engine thruster physics & Dyson beam steering.
//!
//! A Shkadov Thruster positions a colossal parabolic mirror hemisphere on one side of a
//! host star, reflecting stellar radiation asymmetrically to produce continuous photon
//! thrust $F = \eta L_\star / c$ that accelerates the star—and its entire gravitationally
//! bound planetary system—along `thrust_dir`.

use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::rendering::effects::megastructures::DysonSwarm;
use crate::simulation::components::{CentralStar, Luminosity, Mass, SimVelocity};
use crate::simulation::resources::{SimTime, TimeWarp};
use crate::utils::constants::{
    AU_PER_YR_TO_KM_PER_S, AU_TO_METERS, SOLAR_LUMINOSITY_WATTS, SOLAR_MASS_KG, YEAR_SECONDS,
};

const SPEED_OF_LIGHT_M_S: f64 = 299_792_458.0;

/// Steering mode for an active Shkadov Stellar Engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ShkadovThrustMode {
    /// Mirror parked in balanced configuration (zero net thrust).
    #[default]
    Hold,
    /// Accelerates along the star's current velocity vector (or `+X` if stationary).
    Prograde,
    /// Decelerates opposite the star's current velocity vector (or `-X` if stationary).
    Retrograde,
    /// Steers along an explicit player-set galactic heading (`yaw_deg`, `pitch_deg`).
    CustomHeading,
}

impl ShkadovThrustMode {
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Hold => Self::Prograde,
            Self::Prograde => Self::Retrograde,
            Self::Retrograde => Self::CustomHeading,
            Self::CustomHeading => Self::Hold,
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Hold => "HOLD (STANDBY)",
            Self::Prograde => "PROGRADE THRUST",
            Self::Retrograde => "RETROGRADE BRAKE",
            Self::CustomHeading => "CUSTOM HEADING",
        }
    }
}

fn default_overdrive_multiplier() -> f64 {
    2.0e5
}

/// Interactive Class-A Shkadov Stellar Engine component attached to a Dyson-equipped star.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShkadovThruster {
    #[serde(default)]
    pub mode: ShkadovThrustMode,
    /// Active throttle fraction in `0.0..=1.0`.
    #[serde(default)]
    pub throttle: f32,
    /// Custom galactic heading yaw in degrees (`0..360`).
    #[serde(default)]
    pub yaw_deg: f32,
    /// Custom galactic heading pitch in degrees (`-80..=80`).
    #[serde(default)]
    pub pitch_deg: f32,
    /// Gameplay-tunable stellar-engineering overdrive multiplier so Myr/century warps visibly
    /// steer the system while displaying exact physical Newtons & m/s² in the Inspector.
    #[serde(default = "default_overdrive_multiplier")]
    pub overdrive_multiplier: f64,
    /// Most recent physical radiation-pressure thrust in Newtons.
    #[serde(default)]
    pub last_physical_thrust_newtons: f64,
    /// Most recent physical stellar acceleration in m/s².
    #[serde(default)]
    pub last_physical_accel_m_s2: f64,
    /// Cumulative velocity change imparted to the host star (km/s).
    #[serde(default)]
    pub cumulative_delta_v_kms: f64,
}

impl Default for ShkadovThruster {
    fn default() -> Self {
        Self {
            mode: ShkadovThrustMode::Hold,
            throttle: 0.0,
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            overdrive_multiplier: default_overdrive_multiplier(),
            last_physical_thrust_newtons: 0.0,
            last_physical_accel_m_s2: 0.0,
            cumulative_delta_v_kms: 0.0,
        }
    }
}

impl ShkadovThruster {
    /// Resolves the unit thrust direction vector in simulation space (`DVec3::ZERO` when `Hold`).
    #[must_use]
    pub fn resolve_thrust_dir(&self, star_vel: DVec3) -> DVec3 {
        match self.mode {
            ShkadovThrustMode::Hold => DVec3::ZERO,
            ShkadovThrustMode::Prograde => {
                if star_vel.length_squared() > 1e-12 {
                    star_vel.normalize()
                } else {
                    DVec3::X
                }
            }
            ShkadovThrustMode::Retrograde => {
                if star_vel.length_squared() > 1e-12 {
                    -star_vel.normalize()
                } else {
                    DVec3::NEG_X
                }
            }
            ShkadovThrustMode::CustomHeading => {
                let yaw = f64::from(self.yaw_deg).to_radians();
                let pitch = f64::from(self.pitch_deg.clamp(-80.0, 80.0)).to_radians();
                DVec3::new(
                    pitch.cos() * yaw.cos(),
                    pitch.sin(),
                    pitch.cos() * yaw.sin(),
                )
                .normalize_or(DVec3::X)
            }
        }
    }

    /// Formats the Shkadov Stellar Engine telemetry block for the Star Target Inspector.
    #[must_use]
    pub fn format_telemetry(&self, swarm_completion: f32) -> String {
        format!(
            "\n━━━ ⟪ SHKADOV STELLAR ENGINE ⟫ ━━━\n\
             • Mode: {} | Throttle: {:.0}% | Heading: {:.0}°/{:+.0}°\n\
             • Dyson Mirror Coverage: {:.0}% | Overdrive: {:.1e}×\n\
             • Radiation Thrust: {:.2e} N | Phys Accel: {:.2e} m/s²\n\
             • Cumulative Star Δv: {:.2} km/s",
            self.mode.label(),
            self.throttle.clamp(0.0, 1.0) * 100.0,
            self.yaw_deg.rem_euclid(360.0),
            self.pitch_deg,
            swarm_completion.clamp(0.0, 1.0) * 100.0,
            self.overdrive_multiplier,
            self.last_physical_thrust_newtons,
            self.last_physical_accel_m_s2,
            self.cumulative_delta_v_kms,
        )
    }
}

/// Computes exact physical Shkadov radiation-pressure thrust `(force_newtons, accel_m_s2)`
/// for a star of mass `mass_solar`, luminosity `luminosity_solar`, mirror completion, and throttle.
///
/// Uses hemispherical reflection asymmetry efficiency $\eta = 0.5$:
/// $F = \eta \cdot \text{completion} \cdot \text{throttle} \cdot L_\star / c$.
#[must_use]
pub fn compute_shkadov_physical_thrust(
    mass_solar: f64,
    luminosity_solar: f64,
    swarm_completion: f32,
    throttle: f32,
) -> (f64, f64) {
    const HEMISPHERE_EFFICIENCY: f64 = 0.5;
    let eff_lum_w = luminosity_solar.max(0.0) * SOLAR_LUMINOSITY_WATTS;
    let scale = f64::from(swarm_completion.clamp(0.0, 1.0)) * f64::from(throttle.clamp(0.0, 1.0));
    let force_n = HEMISPHERE_EFFICIENCY * scale * eff_lum_w / SPEED_OF_LIGHT_M_S;
    let mass_kg = (mass_solar.max(0.08)) * SOLAR_MASS_KG;
    let accel_m_s2 = force_n / mass_kg;
    (force_n, accel_m_s2)
}

/// Applies continuous Shkadov radiation-pressure thrust to stars equipped with a `DysonSwarm`
/// and active `ShkadovThruster`. Bound planets, moons, and disks co-accelerate naturally via gravity.
pub fn step_shkadov_thrusters_system(
    sim_time: Option<Res<SimTime>>,
    time_warp: Option<Res<TimeWarp>>,
    mut stars_q: Query<
        (
            &mut SimVelocity,
            &Mass,
            &Luminosity,
            &DysonSwarm,
            &mut ShkadovThruster,
        ),
        With<CentralStar>,
    >,
) {
    const M_S2_TO_AU_YR2: f64 = (YEAR_SECONDS * YEAR_SECONDS) / AU_TO_METERS;
    // Cap simulation acceleration to keep inner planetary orbits adiabatically bound (e < 0.02)
    const MAX_ADIABATIC_ACCEL_AU_YR2: f64 = 0.005;

    if time_warp
        .as_deref()
        .is_some_and(|tw| tw.is_paused && !tw.step_once)
    {
        return;
    }
    let dt_yr = sim_time.as_deref().map_or(0.0, |st| st.current_dt_yr);
    if dt_yr <= 0.0 {
        return;
    }

    for (mut vel, mass, lum, swarm, mut thruster) in stars_q.iter_mut() {
        let throttle = thruster.throttle.clamp(0.0, 1.0);
        let dir = thruster.resolve_thrust_dir(vel.0);
        if dir.length_squared() < 0.5 || throttle <= 0.0 || swarm.completion_fraction <= 0.01 {
            thruster.last_physical_thrust_newtons = 0.0;
            thruster.last_physical_accel_m_s2 = 0.0;
            continue;
        }

        let eff_lum = if lum.0 > 1e-6 {
            lum.0
        } else {
            mass.0.max(0.1).powf(3.5)
        };
        let (force_n, accel_m_s2) =
            compute_shkadov_physical_thrust(mass.0, eff_lum, swarm.completion_fraction, throttle);
        thruster.last_physical_thrust_newtons = force_n;
        thruster.last_physical_accel_m_s2 = accel_m_s2;

        let overdrive = thruster.overdrive_multiplier.clamp(1.0, 1.0e9);
        let sim_accel_au_yr2 =
            (accel_m_s2 * M_S2_TO_AU_YR2 * overdrive).min(MAX_ADIABATIC_ACCEL_AU_YR2);
        let dv = dir * (sim_accel_au_yr2 * dt_yr);
        vel.0 += dv;
        thruster.cumulative_delta_v_kms += dv.length() * AU_PER_YR_TO_KM_PER_S;
    }
}
