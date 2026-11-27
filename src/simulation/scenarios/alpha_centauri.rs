//! Scenario 3: Alpha Centauri AB + Proxima Triple (Multi-Star Habitability Sandbox).
//!
//! Models our nearest interstellar neighbor:
//! - Alpha Centauri A (1.10 M☉, 1.519 L☉, G2V) & Alpha Centauri B (0.907 M☉, 0.500 L☉, K1V)
//!   on their exact eccentric binary orbit (a = 23.4 AU, e = 0.518, 11.28–35.52 AU, 79.9 yr).
//! - Stable S-type rocky worlds around both Star A and Star B experiencing 80-year periastron
//!   radiative heating cycles and double-sunrises in Surface View.
//! - Hierarchical outer M5.5V flare star Proxima Centauri (0.122 M☉, 0.0017 L☉) hosting
//!   Proxima d (0.0289 AU) and habitable-zone Proxima b (0.0486 AU).

use bevy::math::DVec3;
use bevy::prelude::*;
use std::f64::consts::PI;

use crate::simulation::components::*;
use crate::simulation::resources::*;
use crate::simulation::space_weather::StellarFlareState;
use crate::utils::constants::*;

/// Alpha Centauri A mass (solar masses).
pub const ALPHA_CEN_A_MASS: f64 = 1.10;
/// Alpha Centauri A luminosity (solar luminosities).
pub const ALPHA_CEN_A_LUM: f64 = 1.519;
/// Alpha Centauri B mass (solar masses).
pub const ALPHA_CEN_B_MASS: f64 = 0.907;
/// Alpha Centauri B luminosity (solar luminosities).
pub const ALPHA_CEN_B_LUM: f64 = 0.500;
/// Alpha Centauri AB binary semi-major axis (AU).
pub const ALPHA_CEN_AB_A_AU: f64 = 23.4;
/// Alpha Centauri AB binary eccentricity.
pub const ALPHA_CEN_AB_ECC: f64 = 0.518;
/// Proxima Centauri mass (solar masses).
pub const PROXIMA_MASS: f64 = 0.122;
/// Proxima Centauri luminosity (solar luminosities).
pub const PROXIMA_LUM: f64 = 0.0017;
/// Proxima Centauri hierarchical semi-major axis around AB barycenter (AU, scaled for in-system exploration).
pub const PROXIMA_ORBIT_A_AU: f64 = 420.0;

fn spawn_alpha_centauri_a(commands: &mut Commands) -> Entity {
    commands
        .spawn((
            CelestialBody {
                body_type: BodyType::YellowWhiteDwarf,
                name: "Alpha Centauri A (G2V)".to_string(),
            },
            CentralStar,
            Mass(ALPHA_CEN_A_MASS),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
            SimAcceleration::default(),
            Radius(0.005_69),
            Temperature(5790.0),
            Luminosity(ALPHA_CEN_A_LUM),
            AngularMomentum::default(),
            Composition::solar_gas(),
            ElementalComposition::solar_nebula(),
            IgnitionState {
                core_temperature: 1.65e7,
                fusion_fraction: 1.0,
                is_ignited: true,
                shockwave_radius: 0.0,
            },
            StellarEvolutionState {
                phase: StellarEvolutionPhase::MainSequence,
                ..default()
            },
            ElectromagneticFieldState {
                magnetic_field_gauss: 1.8,
                rotation_period_sec: 22.0 * 86_400.0,
                magnetic_inclination_rad: 0.12,
                jet_length_au: 0.0,
                synchrotron_intensity: 0.0,
            },
        ))
        .insert({
            let mut spin = SpinState::default();
            spin.set_period_and_tilt(22.0 * 24.0, 7.0, ALPHA_CEN_A_MASS, 0.005_69);
            spin
        })
        .id()
}

fn spawn_alpha_centauri_b(commands: &mut Commands) -> (Entity, DVec3, DVec3) {
    let m_ab = ALPHA_CEN_A_MASS + ALPHA_CEN_B_MASS;
    // Start at apastron Q = a(1 + e) = 35.521 AU so players watch B plunge to 11.279 AU periastron
    let r_apastron = ALPHA_CEN_AB_A_AU * (1.0 + ALPHA_CEN_AB_ECC);
    let v_apastron = (G_ASTRO * m_ab * (1.0 - ALPHA_CEN_AB_ECC)
        / (ALPHA_CEN_AB_A_AU * (1.0 + ALPHA_CEN_AB_ECC)))
        .sqrt();
    let incl = 4.0_f64.to_radians();
    let pos_b = DVec3::new(r_apastron, 0.0, 0.0);
    let vel_b = DVec3::new(0.0, v_apastron * incl.sin(), v_apastron * incl.cos());

    let ent_b = commands
        .spawn((
            CelestialBody {
                body_type: BodyType::YellowDwarf,
                name: "Alpha Centauri B (K1V)".to_string(),
            },
            Mass(ALPHA_CEN_B_MASS),
            SimPosition(pos_b),
            SimVelocity(vel_b),
            SimAcceleration::default(),
            Radius(0.004_01),
            Temperature(5260.0),
            Luminosity(ALPHA_CEN_B_LUM),
            AngularMomentum(pos_b.cross(vel_b) * ALPHA_CEN_B_MASS),
            Composition::solar_gas(),
            ElementalComposition::solar_nebula(),
            IgnitionState {
                core_temperature: 1.45e7,
                fusion_fraction: 1.0,
                is_ignited: true,
                shockwave_radius: 0.0,
            },
            StellarEvolutionState {
                phase: StellarEvolutionPhase::MainSequence,
                ..default()
            },
            ElectromagneticFieldState {
                magnetic_field_gauss: 6.5,
                rotation_period_sec: 36.2 * 86_400.0,
                magnetic_inclination_rad: 0.16,
                jet_length_au: 0.0,
                synchrotron_intensity: 0.0,
            },
        ))
        .insert({
            let mut spin = SpinState::default();
            spin.set_period_and_tilt(36.2 * 24.0, 9.0, ALPHA_CEN_B_MASS, 0.004_01);
            spin
        })
        .id();
    (ent_b, pos_b, vel_b)
}

fn spawn_proxima_centauri(
    commands: &mut Commands,
    pos_b: DVec3,
    vel_b: DVec3,
) -> (Entity, DVec3, DVec3) {
    let m_ab = ALPHA_CEN_A_MASS + ALPHA_CEN_B_MASS;
    let m_triple = m_ab + PROXIMA_MASS;
    let bary_ab_pos = (pos_b * ALPHA_CEN_B_MASS) / m_ab;
    let bary_ab_vel = (vel_b * ALPHA_CEN_B_MASS) / m_ab;

    let e_prox = 0.18;
    let r_prox = PROXIMA_ORBIT_A_AU * (1.0 - e_prox);
    let v_prox =
        (G_ASTRO * m_triple * (1.0 + e_prox) / (PROXIMA_ORBIT_A_AU * (1.0 - e_prox))).sqrt();
    let incl = 12.0_f64.to_radians();
    let rel_pos = DVec3::new(-r_prox * 0.45, r_prox * incl.sin(), r_prox * 0.88);
    let rel_dir = DVec3::new(rel_pos.x, 0.0, rel_pos.z).normalize_or_zero();
    let tangent = DVec3::new(-rel_dir.z, 0.0, rel_dir.x);
    let pos_p = bary_ab_pos + rel_pos;
    let vel_p = bary_ab_vel + tangent * v_prox;

    let ent_p = commands
        .spawn((
            CelestialBody {
                body_type: BodyType::RedDwarf,
                name: "Proxima Centauri (M5.5V Flare Star)".to_string(),
            },
            Mass(PROXIMA_MASS),
            SimPosition(pos_p),
            SimVelocity(vel_p),
            SimAcceleration::default(),
            Radius(0.000_72),
            Temperature(3042.0),
            Luminosity(PROXIMA_LUM),
            AngularMomentum(pos_p.cross(vel_p) * PROXIMA_MASS),
            Composition::solar_gas(),
            ElementalComposition::solar_nebula(),
            IgnitionState {
                core_temperature: 8.5e6,
                fusion_fraction: 1.0,
                is_ignited: true,
                shockwave_radius: 0.0,
            },
            StellarEvolutionState {
                phase: StellarEvolutionPhase::MainSequence,
                ..default()
            },
            StellarFlareState {
                flare_frequency: 12.0,
                current_flare_intensity: 0.4,
                flare_decay_timer_years: 0.0,
                cme_front_radius_au: 0.0,
                cme_speed_au_day: 0.25,
                cme_density_multiplier: 10.0,
                cme_active: false,
            },
            ElectromagneticFieldState {
                magnetic_field_gauss: 600.0,
                rotation_period_sec: 83.5 * 86_400.0,
                magnetic_inclination_rad: 0.35,
                jet_length_au: 0.0,
                synchrotron_intensity: 0.0,
            },
        ))
        .insert({
            let mut spin = SpinState::default();
            spin.set_period_and_tilt(83.5 * 24.0, 15.0, PROXIMA_MASS, 0.000_72);
            spin
        })
        .id();
    (ent_p, pos_p, vel_p)
}

#[allow(
    clippy::too_many_arguments,
    reason = "Spawns an S-type world around a stellar host"
)]
fn spawn_s_type_world(
    commands: &mut Commands,
    parent: Option<Entity>,
    host_pos: DVec3,
    host_vel: DVec3,
    host_mass: f64,
    name: &str,
    body_type: BodyType,
    a_au: f64,
    phi_rad: f64,
    mass_earth: f64,
    rad_earth: f64,
    temp_k: f64,
    comp: Composition,
    ocean_frac: f32,
    pressure_bar: f32,
    has_biosphere: bool,
) -> (Entity, DVec3, DVec3) {
    let m_solar = mass_earth * EARTH_MASS_SOLAR;
    let r_au = rad_earth * EARTH_RADIUS_AU;
    let v_orb = (G_ASTRO * host_mass / a_au).sqrt();
    let period_yr = 2.0 * PI * (a_au.powi(3) / (G_ASTRO * host_mass)).sqrt();
    let (sp, cp) = phi_rad.sin_cos();
    let pos = host_pos + DVec3::new(a_au * cp, 0.0, a_au * sp);
    let vel = host_vel + DVec3::new(-v_orb * sp, 0.0, v_orb * cp);

    let mut diff = InternalDifferentiation::default();
    diff.recalculate(m_solar, r_au, &comp);
    let mut spin = SpinState::default();
    let spin_hr = if a_au < 0.08 {
        (period_yr * YEAR_SECONDS / 3600.0).clamp(12.0, 400.0)
    } else {
        23.5
    };
    spin.set_period_and_tilt(spin_hr, 18.0, m_solar, r_au);

    let mut cmd = commands.spawn((
        CelestialBody {
            body_type,
            name: name.to_string(),
        },
        Mass(m_solar),
        SimPosition(pos),
        SimVelocity(vel),
        SimAcceleration::default(),
        Radius(r_au),
        Temperature(temp_k),
        Luminosity(0.0),
        AngularMomentum(pos.cross(vel) * m_solar),
        comp,
        diff,
        spin,
        VolatileInventory {
            delivered_water_m_earth: if ocean_frac > 0.0 {
                mass_earth * 0.0005 * f64::from(ocean_frac)
            } else {
                0.0
            },
            ocean_coverage_frac: ocean_frac,
            atmospheric_pressure_bar: pressure_bar,
            cometary_impact_count: if ocean_frac > 0.0 { 18 } else { 4 },
        },
        PlanetaryClimate {
            surface_temperature_k: temp_k as f32,
            equilibrium_temperature_k: (temp_k - 22.0).max(40.0) as f32,
            greenhouse_delta_k: if pressure_bar > 0.2 { 22.0 } else { 2.0 },
            albedo: if ocean_frac > 0.3 { 0.30 } else { 0.22 },
            cloud_coverage_frac: if ocean_frac > 0.3 { 0.45 } else { 0.08 },
            ice_coverage_frac: if temp_k < 270.0 { 0.35 } else { 0.08 },
            climate_regime: if ocean_frac > 0.25 && (255.0..=320.0).contains(&temp_k) {
                ClimateRegime::TemperateHabitable
            } else if temp_k > 370.0 && pressure_bar > 1.0 {
                ClimateRegime::RunawayVenusian
            } else if temp_k < 250.0 {
                ClimateRegime::SnowballIceAge
            } else {
                ClimateRegime::AirlessVacuum
            },
            ..default()
        },
    ));
    if let Some(parent_ent) = parent {
        cmd.insert(SatelliteOf {
            parent: parent_ent,
            semi_major_axis_au: a_au,
            orbital_period_years: period_yr,
            true_anomaly: phi_rad.rem_euclid(2.0 * PI),
        });
    }
    if has_biosphere {
        cmd.insert(BiosphereState {
            habitability_score: 0.82,
            biomass_coverage_frac: 0.42,
            oxygen_fraction: 0.19,
            ..default()
        });
    }
    (cmd.id(), pos, vel)
}

fn spawn_alpha_cen_ab_moon(
    commands: &mut Commands,
    parent: Entity,
    p_pos: DVec3,
    p_vel: DVec3,
    p_mass: f64,
) {
    let a_m: f64 = 0.0026;
    let m_m = 0.015 * EARTH_MASS_SOLAR;
    let r_m = EARTH_RADIUS_AU * 0.28;
    let v_m = (G_ASTRO * p_mass / a_m).sqrt();
    let period_m = 2.0 * PI * (a_m.powi(3) / (G_ASTRO * p_mass)).sqrt();
    let pos = p_pos + DVec3::new(a_m, 0.0, 0.0);
    let vel = p_vel + DVec3::new(0.0, 0.0, v_m);
    let comp = Composition::silicate_rich();
    let mut diff = InternalDifferentiation::default();
    diff.recalculate(m_m, r_m, &comp);
    commands.spawn((
        CelestialBody {
            body_type: BodyType::Moon,
            name: "Alpha Cen Ab I (Chiron Moon)".to_string(),
        },
        SatelliteOf {
            parent,
            semi_major_axis_au: a_m,
            orbital_period_years: period_m,
            true_anomaly: 0.0,
        },
        Mass(m_m),
        SimPosition(pos),
        SimVelocity(vel),
        SimAcceleration::default(),
        Radius(r_m),
        Temperature(285.0),
        Luminosity(0.0),
        AngularMomentum::default(),
        comp,
        diff,
        SpinState::default(),
    ));
}

fn spawn_alpha_cen_a_worlds(commands: &mut Commands) {
    // S-type worlds around Alpha Centauri A (a_crit ~ 2.75 AU)
    let _ = spawn_s_type_world(
        commands,
        None,
        DVec3::ZERO,
        DVec3::ZERO,
        ALPHA_CEN_A_MASS,
        "Alpha Cen Ac (Arid Super-Earth)",
        BodyType::SuperEarth,
        0.68,
        0.9,
        2.15,
        1.28,
        375.0,
        Composition::rocky(),
        0.02,
        1.6,
        false,
    );
    let (ab_ent, ab_pos, ab_vel) = spawn_s_type_world(
        commands,
        None,
        DVec3::ZERO,
        DVec3::ZERO,
        ALPHA_CEN_A_MASS,
        "Alpha Cen Ab (Chiron)",
        BodyType::TerrestrialPlanet,
        1.24,
        2.6,
        1.18,
        1.06,
        290.0,
        Composition::rocky(),
        0.68,
        1.15,
        true,
    );
    spawn_alpha_cen_ab_moon(commands, ab_ent, ab_pos, ab_vel, 1.18 * EARTH_MASS_SOLAR);
    let _ = spawn_s_type_world(
        commands,
        None,
        DVec3::ZERO,
        DVec3::ZERO,
        ALPHA_CEN_A_MASS,
        "Alpha Cen Ad (Outer Frontier)",
        BodyType::TerrestrialPlanet,
        2.05,
        4.4,
        0.55,
        0.82,
        220.0,
        Composition::carbonaceous(),
        0.12,
        0.45,
        false,
    );
}

fn spawn_alpha_cen_b_worlds(commands: &mut Commands, star_b: Entity, pos_b: DVec3, vel_b: DVec3) {
    // S-type worlds around Alpha Centauri B (bound via SatelliteOf for high-warp binary precision)
    let _ = spawn_s_type_world(
        commands,
        Some(star_b),
        pos_b,
        vel_b,
        ALPHA_CEN_B_MASS,
        "Alpha Cen Bc (Torrid World)",
        BodyType::SuperEarth,
        0.38,
        1.2,
        1.40,
        1.12,
        385.0,
        Composition::metal_rich(),
        0.0,
        2.4,
        false,
    );
    let _ = spawn_s_type_world(
        commands,
        Some(star_b),
        pos_b,
        vel_b,
        ALPHA_CEN_B_MASS,
        "Alpha Cen Bb (Amber Haven)",
        BodyType::TerrestrialPlanet,
        0.74,
        3.9,
        0.95,
        0.98,
        282.0,
        Composition::rocky(),
        0.58,
        1.05,
        true,
    );
}

fn spawn_proxima_worlds(commands: &mut Commands, proxima: Entity, pos_p: DVec3, vel_p: DVec3) {
    // Confirmed exoplanets orbiting Proxima Centauri
    let _ = spawn_s_type_world(
        commands,
        Some(proxima),
        pos_p,
        vel_p,
        PROXIMA_MASS,
        "Proxima d (Sub-Earth)",
        BodyType::TerrestrialPlanet,
        0.028_85,
        0.7,
        0.26,
        0.81,
        360.0,
        Composition::metal_rich(),
        0.0,
        0.05,
        false,
    );
    let _ = spawn_s_type_world(
        commands,
        Some(proxima),
        pos_p,
        vel_p,
        PROXIMA_MASS,
        "Proxima b (Habitable Red-Dwarf World)",
        BodyType::TerrestrialPlanet,
        0.048_56,
        2.4,
        1.07,
        1.03,
        268.0,
        Composition::rocky(),
        0.48,
        0.95,
        true,
    );
}

/// Spawns the Alpha Centauri AB + Proxima Centauri hierarchical triple star system.
pub fn spawn_alpha_centauri_triple_scenario(
    commands: &mut Commands,
    disk_params: &mut DiskParameters,
) -> Entity {
    disk_params.central_star_mass = ALPHA_CEN_A_MASS;
    disk_params.inner_radius_au = 0.15;
    disk_params.outer_radius_au = 50.0;
    disk_params.disk_mass = 0.0;
    disk_params.reference_temp_1au = 278.5 * ALPHA_CEN_A_LUM.powf(0.25);

    let star_a = spawn_alpha_centauri_a(commands);
    let (star_b, pos_b, vel_b) = spawn_alpha_centauri_b(commands);
    let (proxima, pos_p, vel_p) = spawn_proxima_centauri(commands, pos_b, vel_b);

    spawn_alpha_cen_a_worlds(commands);
    spawn_alpha_cen_b_worlds(commands, star_b, pos_b, vel_b);
    spawn_proxima_worlds(commands, proxima, pos_p, vel_p);

    star_a
}
