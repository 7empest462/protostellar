//! PDS 70 — Protoplanets & Circumplanetary Moon-Forming Disks scenario.
//!
//! Models the iconic ALMA-imaged young K7 T-Tauri star (`0.76 M☉`, `0.35 L☉`, ~5.4 Myr)
//! with an inner depleted dust ring (`0.4–17 AU`), a wide `18–42 AU` resonant cavity carved
//! by near-2:1 accreting gas giants `PDS 70b` (`3.2 M_Jup` at `21.0 AU`) and `PDS 70c`
//! (`5.5 M_Jup` at `34.3 AU`), an outer `44–85 AU` icy dust ring, and resolved circumplanetary
//! moon-forming sub-disks inside `PDS 70b` and `PDS 70c`'s Hill spheres.

use bevy::math::DVec3;
use bevy::prelude::*;
use std::f64::consts::PI;

use crate::rendering::particle_swarm::ParticleSwarmData;
use crate::simulation::accretion::compute_hill_radius_au;
use crate::simulation::components::*;
use crate::simulation::resources::*;
use crate::simulation::tides::TidalState;
use crate::utils::constants::*;
use crate::utils::math::FastRngExt;

pub const PDS70_STAR_MASS: f64 = 0.76;
pub const PDS70B_A_AU: f64 = 21.0;
pub const PDS70B_MASS_SOLAR: f64 = 3.2 * JUPITER_MASS_SOLAR;
pub const PDS70B_PHI: f64 = 0.55;
pub const PDS70C_A_AU: f64 = 34.3;
pub const PDS70C_MASS_SOLAR: f64 = 5.5 * JUPITER_MASS_SOLAR;
pub const PDS70C_PHI: f64 = 3.45;

fn pds70_circular_kinematics(a_au: f64, phi: f64) -> (DVec3, DVec3) {
    let v_c = (G_ASTRO * PDS70_STAR_MASS / a_au).sqrt();
    let (sin_p, cos_p) = phi.sin_cos();
    (
        DVec3::new(a_au * cos_p, 0.0, a_au * sin_p),
        DVec3::new(-v_c * sin_p, 0.0, v_c * cos_p),
    )
}

fn spawn_pds70_host_star(commands: &mut Commands) -> Entity {
    let rad = SOLAR_RADIUS_AU * 1.26;
    let mut spin = SpinState::default();
    spin.set_period_and_tilt(72.0, 5.0, PDS70_STAR_MASS, rad);

    commands
        .spawn((
            CelestialBody {
                body_type: BodyType::OrangeDwarf,
                name: "PDS 70 (K7 T-Tauri)".to_string(),
            },
            CentralStar,
            Mass(PDS70_STAR_MASS),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
            SimAcceleration::default(),
            Radius(rad),
            Temperature(3972.0),
            Luminosity(0.35),
            AngularMomentum::default(),
            Composition::solar_gas(),
            spin,
            IgnitionState {
                core_temperature: 1.1e7,
                fusion_fraction: 1.0,
                is_ignited: true,
                shockwave_radius: 0.0,
            },
            StellarEvolutionState {
                phase: StellarEvolutionPhase::MainSequence,
                ..default()
            },
            ElectromagneticFieldState {
                magnetic_field_gauss: 22.0,
                rotation_period_sec: 72.0 * 3600.0,
                magnetic_inclination_rad: 0.14,
                jet_length_au: 0.0,
                synchrotron_intensity: 0.0,
            },
        ))
        .id()
}

fn spawn_pds70_giant(
    commands: &mut Commands,
    name: &str,
    a_au: f64,
    phi: f64,
    mass_solar: f64,
    radius_earth_mult: f64,
    temp_k: f64,
    ring_optical_depth: f32,
) -> (Entity, DVec3, DVec3) {
    let (pos, vel) = pds70_circular_kinematics(a_au, phi);
    let rad = EARTH_RADIUS_AU * radius_earth_mult;
    let comp = Composition::solar_gas();
    let mut diff = InternalDifferentiation::default();
    diff.recalculate(mass_solar, rad, &comp);
    let mut spin = SpinState::default();
    spin.set_period_and_tilt(9.8, 6.5, mass_solar, rad);

    let ent = commands
        .spawn((
            CelestialBody {
                body_type: BodyType::GasGiant,
                name: name.to_string(),
            },
            Mass(mass_solar),
            SimPosition(pos),
            SimVelocity(vel),
            SimAcceleration::default(),
            Radius(rad),
            Temperature(temp_k),
            Luminosity(0.0),
            AngularMomentum(pos.cross(vel) * mass_solar),
            comp,
            diff,
            spin,
            AtmosphericStormState::jupiter(),
            PlanetaryRingSystem {
                inner_radius_au: (rad * 1.45) as f32,
                outer_radius_au: (rad * 3.80) as f32,
                ring_mass_earth: 0.0025,
                optical_depth: ring_optical_depth,
                ice_fraction: 0.65,
                silicate_fraction: 0.35,
                ..default()
            },
        ))
        .id();
    (ent, pos, vel)
}

/// Spawns the PDS 70 Moon-Forming Protoplanetary Disk scenario.
pub fn spawn_pds70_moon_factory_scenario(
    commands: &mut Commands,
    disk_params: &mut DiskParameters,
) -> Entity {
    disk_params.central_star_mass = PDS70_STAR_MASS;
    disk_params.inner_radius_au = 0.40;
    disk_params.outer_radius_au = 85.0;
    disk_params.disk_mass = 0.025;
    disk_params.gas_disk_lifetime_yr = 5.0e6;

    let star = spawn_pds70_host_star(commands);

    let _ = spawn_pds70_giant(
        commands,
        "PDS 70b (Protoplanet)",
        PDS70B_A_AU,
        PDS70B_PHI,
        PDS70B_MASS_SOLAR,
        13.5,
        1200.0,
        0.55,
    );
    let (pds70c_ent, c_pos, c_vel) = spawn_pds70_giant(
        commands,
        "PDS 70c (Moon-Forming Giant)",
        PDS70C_A_AU,
        PDS70C_PHI,
        PDS70C_MASS_SOLAR,
        14.8,
        950.0,
        0.85,
    );

    // Pre-seeded Galilean-scale protomoon actively orbiting inside PDS 70c's circumplanetary disk
    let a_moon: f64 = 0.012;
    let m_moon = 0.028 * EARTH_MASS_SOLAR;
    let r_moon = EARTH_RADIUS_AU * 0.42;
    let mu_c = G_ASTRO * PDS70C_MASS_SOLAR;
    let period_moon = 2.0 * PI * (a_moon.powi(3) / mu_c).sqrt();
    let v_moon = (mu_c / a_moon).sqrt();
    let moon_pos = c_pos + DVec3::new(a_moon, 0.0, 0.0);
    let moon_vel = c_vel + DVec3::new(0.0, 0.0, v_moon);
    let moon_comp = Composition {
        metal_frac: 0.10,
        silicate_frac: 0.48,
        ice_frac: 0.42,
        organics_frac: 0.0,
        gas_frac: 0.0,
    };
    let mut moon_diff = InternalDifferentiation::default();
    moon_diff.recalculate(m_moon, r_moon, &moon_comp);
    let mut moon_spin = SpinState::default();
    moon_spin.set_period_and_tilt(
        (period_moon * YEAR_SECONDS / 3600.0).clamp(6.0, 1200.0),
        1.0,
        m_moon,
        r_moon,
    );
    commands.spawn((
        CelestialBody {
            body_type: BodyType::Moon,
            name: "PDS 70c I (Protomoon)".to_string(),
        },
        SatelliteOf {
            parent: pds70c_ent,
            semi_major_axis_au: a_moon,
            orbital_period_years: period_moon,
            true_anomaly: 0.0,
        },
        Mass(m_moon),
        SimPosition(moon_pos),
        SimVelocity(moon_vel),
        SimAcceleration::default(),
        Radius(r_moon),
        Temperature(115.0),
        Luminosity(0.0),
        AngularMomentum(moon_pos.cross(moon_vel) * m_moon),
        moon_comp,
        moon_diff,
        moon_spin,
        VolatileInventory {
            delivered_water_m_earth: 0.0008,
            ocean_coverage_frac: 0.0,
            atmospheric_pressure_bar: 0.0,
            cometary_impact_count: 0,
        },
        TidalState {
            host_entity: Some(pds70c_ent),
            love_number_k2: 0.25,
            tidal_q: 50.0,
            is_tidally_locked: true,
            locking_progress: 1.0,
            resonance_ratio: 1.0,
            tidal_heating_power_watts: 1.2e12,
            tidal_heating_flux_w_m2: 0.14,
            circularization_rate_per_myr: 0.0,
            circularization_timescale_yr: 1.0e6,
            sync_timescale_yr: 1.0e4,
        },
    ));

    // Inner depleted-disk rocky embryo & outer dust-ring icy dwarf
    let minor_worlds = [
        (
            "PDS 70 Inner Embryo",
            3.2,
            1.8,
            0.35 * EARTH_MASS_SOLAR,
            EARTH_RADIUS_AU * 0.72,
            BodyType::Protoplanet,
            Composition::rocky(),
        ),
        (
            "Outer Ring Planetesimal",
            56.0,
            4.8,
            0.02 * EARTH_MASS_SOLAR,
            EARTH_RADIUS_AU * 0.30,
            BodyType::TerrestrialPlanet,
            Composition::icy(),
        ),
    ];
    for (name, a_au, phi, m_s, rad, b_type, comp) in minor_worlds {
        let (pos, vel) = pds70_circular_kinematics(a_au, phi);
        let mut diff = InternalDifferentiation::default();
        diff.recalculate(m_s, rad, &comp);
        commands.spawn((
            CelestialBody {
                body_type: b_type,
                name: name.to_string(),
            },
            Mass(m_s),
            SimPosition(pos),
            SimVelocity(vel),
            SimAcceleration::default(),
            Radius(rad),
            Temperature((230.0 / a_au.sqrt()).max(24.0)),
            Luminosity(0.0),
            AngularMomentum(pos.cross(vel) * m_s),
            comp,
            diff,
            SpinState::default(),
        ));
    }

    star
}

/// Reshapes a freshly seeded `ParticleSwarmData` into PDS 70's ALMA double-ring architecture:
/// - Inner depleted dust ring (`0.4–17 AU`, ~18% of particles)
/// - Cleared `18–42 AU` resonant cavity
/// - Bright outer `44–85 AU` dust ring (~64% of particles)
/// - Resolved circumplanetary moon-forming sub-disks inside `PDS 70c` (~13%) and `PDS 70b` (~5%) Hill spheres
pub fn sculpt_pds70_particle_swarm(swarm: &mut ParticleSwarmData) {
    let n = swarm.count;
    if n == 0 {
        return;
    }
    let (b_pos, b_vel) = pds70_circular_kinematics(PDS70B_A_AU, PDS70B_PHI);
    let (c_pos, c_vel) = pds70_circular_kinematics(PDS70C_A_AU, PDS70C_PHI);
    let hill_b = compute_hill_radius_au(PDS70B_A_AU, PDS70B_MASS_SOLAR, PDS70_STAR_MASS);
    let hill_c = compute_hill_radius_au(PDS70C_A_AU, PDS70C_MASS_SOLAR, PDS70_STAR_MASS);
    let mut rng = fastrand::Rng::with_seed(70_2026);

    for i in 0..n {
        let roll: f64 = rng.f64_range(0.0, 1.0);
        let (pos, vel, comp, temp) = if roll < 0.13 {
            // Circumplanetary moon-forming sub-disk around PDS 70c (0.04..0.36 R_Hill)
            let d = hill_c * rng.f64_range(0.04, 0.36);
            let phi = rng.f64_range(0.0, 2.0 * PI);
            let y = rng.normal_f64(0.0, d * 0.025);
            let v_c = (G_ASTRO * PDS70C_MASS_SOLAR / d).sqrt();
            let (sin_p, cos_p) = phi.sin_cos();
            let p = c_pos + DVec3::new(d * cos_p, y, d * sin_p);
            let v = c_vel + DVec3::new(-v_c * sin_p, 0.0, v_c * cos_p);
            (p, v, Composition::icy(), 110.0_f32)
        } else if roll < 0.18 {
            // Secondary circumplanetary sub-disk around PDS 70b (0.05..0.34 R_Hill)
            let d = hill_b * rng.f64_range(0.05, 0.34);
            let phi = rng.f64_range(0.0, 2.0 * PI);
            let y = rng.normal_f64(0.0, d * 0.025);
            let v_c = (G_ASTRO * PDS70B_MASS_SOLAR / d).sqrt();
            let (sin_p, cos_p) = phi.sin_cos();
            let p = b_pos + DVec3::new(d * cos_p, y, d * sin_p);
            let v = b_vel + DVec3::new(-v_c * sin_p, 0.0, v_c * cos_p);
            (p, v, Composition::icy(), 135.0_f32)
        } else if roll < 0.36 {
            // Inner depleted dust ring (0.40..17.0 AU)
            let u = rng.f64_range(0.0, 1.0);
            let r = (0.40_f64 * 0.40 + u * (17.0 * 17.0 - 0.40 * 0.40)).sqrt();
            let phi = rng.f64_range(0.0, 2.0 * PI);
            let y = rng.normal_f64(0.0, 0.028 * r);
            let (p0, v) = pds70_circular_kinematics(r, phi);
            let comp = if r < 2.2 {
                Composition::rocky()
            } else {
                Composition::carbonaceous()
            };
            (
                DVec3::new(p0.x, y, p0.z),
                v,
                comp,
                (230.0 / r.sqrt()) as f32,
            )
        } else {
            // Bright ALMA outer dust ring (44.0..85.0 AU)
            let u = rng.f64_range(0.0, 1.0);
            let r = (44.0_f64 * 44.0 + u * (85.0 * 85.0 - 44.0 * 44.0)).sqrt();
            let phi = rng.f64_range(0.0, 2.0 * PI);
            let y = rng.normal_f64(0.0, 0.032 * r);
            let (p0, v) = pds70_circular_kinematics(r, phi);
            (
                DVec3::new(p0.x, y, p0.z),
                v,
                Composition::icy(),
                (230.0 / r.sqrt()) as f32,
            )
        };

        if let Some(p_slot) = swarm.positions.get_mut(i) {
            *p_slot = [pos.x as f32, pos.y as f32, pos.z as f32];
        }
        if let Some(v_slot) = swarm.velocities.get_mut(i) {
            *v_slot = [vel.x as f32, vel.y as f32, vel.z as f32];
        }
        if let Some(c_slot) = swarm.compositions.get_mut(i) {
            *c_slot = comp;
        }
        if let Some(t_slot) = swarm.temperatures.get_mut(i) {
            *t_slot = temp;
        }
    }
    swarm.is_dirty = true;
}
