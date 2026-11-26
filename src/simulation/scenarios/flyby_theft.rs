//! Stellar Flyby Disk Theft ("Sedna / Young Cluster Encounter") scenario.
//!
//! Models a young 1.0 M☉ G-type star hosting inner rocky embryos, giant planet seeds,
//! outer trans-Neptunian dwarf progenitors, and a rich 0.5–65 AU protoplanetary disk,
//! approached by an inclined (22°) hyperbolic (e = 1.18, q = 42 AU) 4.2 M☉ B-type star.
//! As the B-star sweeps through periapsis, tidal torques carve grand-design spiral arms,
//! pump outer planetesimals onto detached Sedna-like orbits, and capture a stolen
//! circumstellar disk around the departing interloper.

use bevy::math::DVec3;
use bevy::prelude::*;
use std::f64::consts::PI;

use crate::simulation::components::*;
use crate::simulation::resources::*;
use crate::utils::constants::*;

/// Computes exact 2-body inbound hyperbolic position and velocity `(pos, vel)` relative to
/// the host star for periapsis `q_au`, eccentricity `ecc > 1.0`, inclination `incl_deg`,
/// initial separation `r0_au > q_au`, and total mass `m_total_solar`.
pub fn compute_hyperbolic_flyby_state(
    m_total_solar: f64,
    q_au: f64,
    ecc: f64,
    incl_deg: f64,
    r0_au: f64,
) -> (DVec3, DVec3) {
    let mu = G_ASTRO * m_total_solar.max(1e-6);
    let p = q_au * (1.0 + ecc);
    let cos_nu = ((p / r0_au.max(q_au + 1e-4)) - 1.0) / ecc.max(1.001);
    let nu = -cos_nu.clamp(-1.0, 1.0).acos(); // negative true anomaly = inbound pre-periapsis

    let (sin_nu, cos_nu_exact) = nu.sin_cos();
    let h = (mu * p).sqrt();
    let v_r = (mu / h) * ecc * sin_nu; // < 0 (inbound)
    let v_theta = (mu / h) * (1.0 + ecc * cos_nu_exact); // > 0 (prograde)

    let x_orb = r0_au * cos_nu_exact;
    let z_orb = r0_au * sin_nu;
    let vx_orb = v_r * cos_nu_exact - v_theta * sin_nu;
    let vz_orb = v_r * sin_nu + v_theta * cos_nu_exact;

    let (sin_i, cos_i) = incl_deg.to_radians().sin_cos();
    let pos = DVec3::new(x_orb, z_orb * sin_i, z_orb * cos_i);
    let vel = DVec3::new(vx_orb, vz_orb * sin_i, vz_orb * cos_i);
    (pos, vel)
}

fn spawn_flyby_host_star(commands: &mut Commands) -> Entity {
    let star_mass = 1.0;
    let star_rad = SOLAR_RADIUS_AU * 1.15;
    let mut spin = SpinState::default();
    spin.set_period_and_tilt(144.0, 7.25, star_mass, star_rad);

    commands
        .spawn((
            CelestialBody {
                body_type: BodyType::YellowDwarf,
                name: "Young Sun (G2V Host)".to_string(),
            },
            CentralStar,
            Mass(star_mass),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
            SimAcceleration::default(),
            Radius(star_rad),
            Temperature(5778.0),
            Luminosity(1.15),
            AngularMomentum::default(),
            Composition::solar_gas(),
            spin,
            IgnitionState {
                core_temperature: 1.5e7,
                fusion_fraction: 1.0,
                is_ignited: true,
                shockwave_radius: 0.0,
            },
            StellarEvolutionState {
                phase: StellarEvolutionPhase::MainSequence,
                ..default()
            },
            ElectromagneticFieldState {
                magnetic_field_gauss: 8.5,
                rotation_period_sec: 144.0 * 3600.0,
                magnetic_inclination_rad: 0.12,
                jet_length_au: 0.0,
                synchrotron_intensity: 0.0,
            },
        ))
        .id()
}

fn spawn_flyby_b_star_intruder(commands: &mut Commands, host_mass: f64) -> Entity {
    let intruder_mass = 4.2;
    let intruder_rad = SOLAR_RADIUS_AU * 2.8;
    // Start far inbound (260 AU) so the outer 18–65 AU protoplanetary disk settles and expands
    // before the 4.2 M☉ B-star sweeps through a single hyperbolic periapsis at 34 AU (e = 1.12, i = 16°).
    let (pos, vel) =
        compute_hyperbolic_flyby_state(host_mass + intruder_mass, 34.0, 1.12, 16.0, 260.0);

    let mut spin = SpinState::default();
    spin.set_period_and_tilt(18.0, 14.0, intruder_mass, intruder_rad);

    commands
        .spawn((
            CelestialBody {
                body_type: BodyType::BlueGiant,
                name: "Cluster Flyby B-Star (HD 19420B)".to_string(),
            },
            Mass(intruder_mass),
            SimPosition(pos),
            SimVelocity(vel),
            SimAcceleration::default(),
            Radius(intruder_rad),
            Temperature(15_200.0),
            Luminosity(280.0),
            AngularMomentum(pos.cross(vel) * intruder_mass),
            Composition::solar_gas(),
            spin,
            IgnitionState {
                core_temperature: 2.6e7,
                fusion_fraction: 1.0,
                is_ignited: true,
                shockwave_radius: 0.0,
            },
            StellarEvolutionState {
                phase: StellarEvolutionPhase::MainSequence,
                ..default()
            },
            ElectromagneticFieldState {
                magnetic_field_gauss: 35.0,
                rotation_period_sec: 18.0 * 3600.0,
                magnetic_inclination_rad: 0.24,
                jet_length_au: 0.0,
                synchrotron_intensity: 0.0,
            },
        ))
        .id()
}

type FlybyWorldSeed = (f64, f64, f64, &'static str, BodyType, Composition, f64);

fn flyby_theft_world_seeds() -> [FlybyWorldSeed; 10] {
    [
        // Inner rocky embryos & young giant planets inside Star A's protected inner disk
        (
            0.78,
            0.45 * EARTH_MASS_SOLAR,
            EARTH_RADIUS_AU * 0.78,
            "Inner Embryo I (Proto-Venus)",
            BodyType::Protoplanet,
            Composition::rocky(),
            0.40,
        ),
        (
            1.15,
            0.95 * EARTH_MASS_SOLAR,
            EARTH_RADIUS_AU * 0.98,
            "Inner Embryo II (Proto-Earth)",
            BodyType::TerrestrialPlanet,
            Composition::rocky(),
            2.10,
        ),
        (
            2.40,
            0.35 * EARTH_MASS_SOLAR,
            EARTH_RADIUS_AU * 0.70,
            "Outer Embryo III (Super-Mars)",
            BodyType::Protoplanet,
            Composition::rocky(),
            4.25,
        ),
        (
            6.50,
            1.20 * JUPITER_MASS_SOLAR,
            EARTH_RADIUS_AU * 11.4,
            "Young Gas Giant (Proto-Jupiter)",
            BodyType::GasGiant,
            Composition::solar_gas(),
            1.35,
        ),
        (
            18.50,
            16.0 * EARTH_MASS_SOLAR,
            EARTH_RADIUS_AU * 3.85,
            "Young Ice Giant (Proto-Neptune)",
            BodyType::IceGiant,
            Composition::icy(),
            3.60,
        ),
        // Outer trans-Neptunian / Sedna-progenitor icy dwarfs spanning the 36–60 AU tidal zone
        (
            36.0,
            0.0022 * EARTH_MASS_SOLAR,
            EARTH_RADIUS_AU * 0.19,
            "Sedna Progenitor",
            BodyType::TerrestrialPlanet,
            Composition::icy(),
            0.18,
        ),
        (
            44.0,
            0.0030 * EARTH_MASS_SOLAR,
            EARTH_RADIUS_AU * 0.21,
            "Kuiper Embryo Alpha",
            BodyType::TerrestrialPlanet,
            Composition::icy(),
            5.85,
        ),
        (
            48.0,
            0.0018 * EARTH_MASS_SOLAR,
            EARTH_RADIUS_AU * 0.17,
            "Tidal Bridge Dwarf Delta",
            BodyType::TerrestrialPlanet,
            Composition::icy(),
            0.65,
        ),
        (
            52.0,
            0.0025 * EARTH_MASS_SOLAR,
            EARTH_RADIUS_AU * 0.20,
            "Kuiper Embryo Beta",
            BodyType::TerrestrialPlanet,
            Composition::icy(),
            PI * 0.55,
        ),
        (
            58.0,
            0.0020 * EARTH_MASS_SOLAR,
            EARTH_RADIUS_AU * 0.18,
            "Outer Disk Dwarf Gamma",
            BodyType::TerrestrialPlanet,
            Composition::icy(),
            PI * 1.15,
        ),
    ]
}

/// Spawns the Stellar Flyby Disk Theft ("Sedna / Young Cluster Encounter") scenario.
/// Returns `(host_star_entity, intruder_b_star_entity)`.
pub fn spawn_stellar_flyby_disk_theft_scenario(
    commands: &mut Commands,
    disk_params: &mut DiskParameters,
) -> (Entity, Entity) {
    disk_params.central_star_mass = 1.0;
    disk_params.inner_radius_au = 0.50;
    disk_params.outer_radius_au = 65.0;
    disk_params.disk_mass = 0.035;
    disk_params.gas_disk_lifetime_yr = 5.0e6;

    let host_star = spawn_flyby_host_star(commands);
    let intruder_star = spawn_flyby_b_star_intruder(commands, 1.0);

    for (a_au, m_s, rad_au, name, b_type, comp, phi) in flyby_theft_world_seeds() {
        let v_circ = (G_ASTRO * 1.0 / a_au).sqrt();
        let (sin_p, cos_p) = phi.sin_cos();
        let pos = DVec3::new(a_au * cos_p, 0.0, a_au * sin_p);
        let vel = DVec3::new(-v_circ * sin_p, 0.0, v_circ * cos_p);

        let mut diff = InternalDifferentiation::default();
        diff.recalculate(m_s, rad_au, &comp);
        let mut spin = SpinState::default();
        spin.set_period_and_tilt(16.0, 12.0, m_s, rad_au);

        let mut cmd = commands.spawn((
            CelestialBody {
                body_type: b_type,
                name: name.to_string(),
            },
            Mass(m_s),
            SimPosition(pos),
            SimVelocity(vel),
            SimAcceleration::default(),
            Radius(rad_au),
            Temperature((285.0 / a_au.sqrt()).max(22.0)),
            Luminosity(0.0),
            AngularMomentum(pos.cross(vel) * m_s),
            comp,
            diff,
            spin,
            VolatileInventory {
                delivered_water_m_earth: if a_au > 0.9 && a_au < 3.0 {
                    0.0005
                } else {
                    0.0
                },
                ocean_coverage_frac: 0.0,
                atmospheric_pressure_bar: if a_au < 3.0 { 0.35 } else { 0.0 },
                cometary_impact_count: 0,
            },
        ));
        if b_type == BodyType::GasGiant {
            cmd.insert(AtmosphericStormState::jupiter());
        } else if b_type == BodyType::IceGiant {
            cmd.insert(AtmosphericStormState::neptune());
        }
    }

    (host_star, intruder_star)
}
