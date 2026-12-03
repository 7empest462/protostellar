//! Scenario 6: "Dying Sun: Billion-Year Exodus" (Red Giant Ascent & Outer-System Relocation).
//!
//! Spawns a mature 10.5 Gyr Solar System with an inhabited K1.1 Earth + Moon, Mars (+ Phobos/Deimos),
//! full-mass Jupiter (+ Galilean moons), Saturn (+ rings, Enceladus, Titan), Uranus, Neptune, and
//! Pluto around an aging 1.0 M☉ subgiant entering an accelerated Red Giant ascent (L: 2.2 -> 180 L☉).

use bevy::math::DVec3;
use bevy::prelude::*;
use std::f64::consts::PI;

use crate::simulation::biology::types::CivilizationState;
use crate::simulation::components::planetary::FloraPigmentClass;
use crate::simulation::components::*;
use crate::simulation::resources::*;
use crate::utils::constants::*;

/// Initial luminosity of the aging subgiant Sun ($2.2\,L_\odot$).
pub const DYING_SUN_INITIAL_LUM_SOLAR: f64 = 2.2;
/// Peak Red Giant luminosity reached during the accelerated ascent ($180\,L_\odot$).
pub const DYING_SUN_PEAK_LUM_SOLAR: f64 = 180.0;
/// Accelerated gameplay timescale (years) over which the Dying Sun climbs from $2.2 \to 180\,L_\odot$.
pub const DYING_SUN_ASCENT_DURATION_YR: f64 = 2_500.0;

/// Computes the Stefan-Boltzmann-consistent `(luminosity_solar, temp_k, radius_au, is_red_giant)`
/// for the Dying Sun's accelerated Red Giant ascent at `elapsed_years`.
#[must_use]
pub fn compute_dying_sun_red_giant_state(elapsed_years: f64) -> (f64, f64, f64, bool) {
    let progress = (elapsed_years.max(0.0) / DYING_SUN_ASCENT_DURATION_YR).clamp(0.0, 1.0);
    let lum = DYING_SUN_INITIAL_LUM_SOLAR
        * (DYING_SUN_PEAK_LUM_SOLAR / DYING_SUN_INITIAL_LUM_SOLAR).powf(progress);
    let temp_k = 5_250.0 - 1_700.0 * progress.powf(0.65);
    let radius_au = SOLAR_RADIUS_AU * lum.sqrt() * (5_778.0 / temp_k).powi(2);
    let is_red_giant = lum >= 12.0;
    (lum, temp_k, radius_au, is_red_giant)
}

fn spawn_dying_sun_star(commands: &mut Commands) -> Entity {
    let (lum, temp_k, radius_au, _) = compute_dying_sun_red_giant_state(0.0);
    commands
        .spawn((
            CelestialBody {
                body_type: BodyType::MainSequenceStar,
                name: "Dying Sun (Subgiant)".to_string(),
            },
            CentralStar,
            Mass(1.0),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
            SimAcceleration(DVec3::ZERO),
            Radius(radius_au),
            Temperature(temp_k),
            Luminosity(lum),
            AngularMomentum(DVec3::ZERO),
            Composition::solar_gas(),
            IgnitionState {
                core_temperature: 2.2e7,
                fusion_fraction: 1.0,
                is_ignited: true,
                shockwave_radius: 0.0,
            },
            StellarEvolutionState {
                phase: StellarEvolutionPhase::MainSequence,
                hydrogen_core_fraction: 0.04,
                helium_core_fraction: 0.94,
                envelope_mass_loss_rate: 1.0e-12,
                phase_timer_years: 0.0,
                nebula_expansion_radius_au: 0.0,
                nebula_opacity: 0.0,
            },
        ))
        .id()
}

struct MaturePlanetSeed<'a> {
    name: &'a str,
    r_au: f64,
    mass_earth: f64,
    radius_earth: f64,
    body_type: BodyType,
    comp: Composition,
    phi: f64,
    period_hours: f64,
    tilt_deg: f64,
    pressure_bar: f32,
    ocean_frac: f32,
}

fn mature_solar_seeds() -> [MaturePlanetSeed<'static>; 9] {
    [
        MaturePlanetSeed {
            name: "Mercury",
            r_au: 0.387,
            mass_earth: 0.0553,
            radius_earth: 0.383,
            body_type: BodyType::TerrestrialPlanet,
            comp: Composition::metal_rich(),
            phi: 0.4,
            period_hours: 1407.6,
            tilt_deg: 0.03,
            pressure_bar: 0.0,
            ocean_frac: 0.0,
        },
        MaturePlanetSeed {
            name: "Venus",
            r_au: 0.723,
            mass_earth: 0.815,
            radius_earth: 0.949,
            body_type: BodyType::TerrestrialPlanet,
            comp: Composition::rocky(),
            phi: 1.6,
            period_hours: -5832.5,
            tilt_deg: 177.4,
            pressure_bar: 92.0,
            ocean_frac: 0.0,
        },
        MaturePlanetSeed {
            name: "Earth",
            r_au: 1.000,
            mass_earth: 1.000,
            radius_earth: 1.000,
            body_type: BodyType::TerrestrialPlanet,
            comp: Composition {
                metal_frac: 0.32,
                silicate_frac: 0.65,
                ice_frac: 0.015,
                organics_frac: 0.015,
                gas_frac: 0.0,
            },
            phi: 0.0,
            period_hours: 24.0,
            tilt_deg: 23.44,
            pressure_bar: 1.0,
            ocean_frac: 0.71,
        },
        MaturePlanetSeed {
            name: "Mars",
            r_au: 1.524,
            mass_earth: 0.107,
            radius_earth: 0.532,
            body_type: BodyType::TerrestrialPlanet,
            comp: Composition::rocky(),
            phi: 2.4,
            period_hours: 24.62,
            tilt_deg: 25.19,
            pressure_bar: 0.006,
            ocean_frac: 0.0,
        },
        MaturePlanetSeed {
            name: "Jupiter",
            r_au: 5.204,
            mass_earth: 317.8,
            radius_earth: 11.21,
            body_type: BodyType::GasGiant,
            comp: Composition::solar_gas(),
            phi: 0.85,
            period_hours: 9.93,
            tilt_deg: 3.13,
            pressure_bar: 0.0,
            ocean_frac: 0.0,
        },
        MaturePlanetSeed {
            name: "Saturn",
            r_au: 9.582,
            mass_earth: 95.16,
            radius_earth: 9.45,
            body_type: BodyType::GasGiant,
            comp: Composition::solar_gas(),
            phi: 3.7,
            period_hours: 10.7,
            tilt_deg: 26.73,
            pressure_bar: 0.0,
            ocean_frac: 0.0,
        },
        MaturePlanetSeed {
            name: "Uranus",
            r_au: 19.20,
            mass_earth: 14.54,
            radius_earth: 4.01,
            body_type: BodyType::IceGiant,
            comp: Composition {
                metal_frac: 0.05,
                silicate_frac: 0.15,
                ice_frac: 0.65,
                organics_frac: 0.0,
                gas_frac: 0.15,
            },
            phi: 5.0,
            period_hours: -17.24,
            tilt_deg: 97.77,
            pressure_bar: 0.0,
            ocean_frac: 0.0,
        },
        MaturePlanetSeed {
            name: "Neptune",
            r_au: 30.07,
            mass_earth: 17.15,
            radius_earth: 3.88,
            body_type: BodyType::IceGiant,
            comp: Composition {
                metal_frac: 0.05,
                silicate_frac: 0.15,
                ice_frac: 0.65,
                organics_frac: 0.0,
                gas_frac: 0.15,
            },
            phi: 1.9,
            period_hours: 16.11,
            tilt_deg: 28.32,
            pressure_bar: 0.0,
            ocean_frac: 0.0,
        },
        MaturePlanetSeed {
            name: "Pluto",
            r_au: 39.48,
            mass_earth: 0.0022,
            radius_earth: 0.186,
            body_type: BodyType::TerrestrialPlanet,
            comp: Composition::icy(),
            phi: 4.4,
            period_hours: -153.3,
            tilt_deg: 122.5,
            pressure_bar: 0.0,
            ocean_frac: 0.0,
        },
    ]
}

fn spawn_earth_moon(
    commands: &mut Commands,
    earth_ent: Entity,
    earth_pos: DVec3,
    earth_vel: DVec3,
    earth_mass: f64,
) {
    let a = 0.002_57;
    let period_yr = 2.0 * PI * (a * a * a / (G_ASTRO * earth_mass)).sqrt();
    let v_circ = (G_ASTRO * earth_mass / a).sqrt();
    let pos = earth_pos + DVec3::new(a, 0.0, 0.0);
    let vel = earth_vel + DVec3::new(0.0, 0.0, v_circ);
    let mass = 0.0123 * EARTH_MASS_SOLAR;
    let rad = 0.273 * EARTH_RADIUS_AU;
    let comp = Composition::rocky();
    let mut diff = InternalDifferentiation::default();
    diff.recalculate(mass, rad, &comp);
    let mut spin = SpinState::default();
    spin.set_period_and_tilt(period_yr * YEAR_SECONDS / 3600.0, 6.68, mass, rad);

    commands.spawn((
        CelestialBody {
            body_type: BodyType::Moon,
            name: "The Moon".to_string(),
        },
        Mass(mass),
        SimPosition(pos),
        SimVelocity(vel),
        SimAcceleration(DVec3::ZERO),
        Radius(rad),
        Temperature(310.0),
        Luminosity(0.0),
        AngularMomentum(pos.cross(vel) * mass),
        comp,
        diff,
        spin,
        VolatileInventory::default(),
        SatelliteOf {
            parent: earth_ent,
            semi_major_axis_au: a,
            orbital_period_years: period_yr,
            true_anomaly: 0.0,
        },
    ));
}

fn attach_dying_sun_earth_civilization(entity_cmds: &mut EntityCommands) {
    entity_cmds.insert((
        PlanetaryClimate {
            surface_temperature_k: 312.0,
            equilibrium_temperature_k: 310.0,
            greenhouse_delta_k: 33.0,
            albedo: 0.29,
            ice_coverage_frac: 0.02,
            cloud_coverage_frac: 0.55,
            climate_regime: ClimateRegime::TemperateHabitable,
            polar_ice_cap_latitude_deg: 82.0,
        },
        BiosphereState {
            habitability_score: 0.88,
            biomass_coverage_frac: 0.62,
            oxygen_fraction: 0.21,
            technosignature: 0.92,
            flora_pigment: FloraPigmentClass::SolarChlorophyll,
            ..default()
        },
        CivilizationState {
            kardashev_level: 1.12,
            population_billions: 12.5,
            stability: 0.90,
            defense_readiness: 0.78,
            orbital_infrastructure: 0.85,
            colony_cooldown_years: 1.0,
            is_colony: false,
            is_domed_colony: false,
            ..default()
        },
    ));
}

/// Spawns Scenario 6: "Dying Sun: Billion-Year Exodus" (also used by Campaign Mission 5 `SolarTwilight`).
pub fn spawn_dying_sun_exodus(commands: &mut Commands, disk_params: &mut DiskParameters) -> Entity {
    disk_params.central_star_mass = 1.0;
    disk_params.inner_radius_au = 0.25;
    disk_params.outer_radius_au = 45.0;
    disk_params.disk_mass = 0.0;
    disk_params.gas_disk_lifetime_yr = 0.0;

    let star = spawn_dying_sun_star(commands);

    let mut earth_info = None;
    let mut mars_info = None;
    let mut jupiter_info = None;
    let mut saturn_info = None;

    for seed in mature_solar_seeds() {
        let mass_s = seed.mass_earth * EARTH_MASS_SOLAR;
        let rad_au = seed.radius_earth * EARTH_RADIUS_AU;
        let v_circ = (G_ASTRO * 1.0 / seed.r_au).sqrt();
        let (sin_p, cos_p) = seed.phi.sin_cos();
        let pos = DVec3::new(seed.r_au * cos_p, 0.0, seed.r_au * sin_p);
        let vel = DVec3::new(-v_circ * sin_p, 0.0, v_circ * cos_p);
        let eq_temp = 278.0 * DYING_SUN_INITIAL_LUM_SOLAR.powf(0.25) / seed.r_au.sqrt();

        let mut diff = InternalDifferentiation::default();
        diff.recalculate(mass_s, rad_au, &seed.comp);
        let mut spin = SpinState::default();
        spin.set_period_and_tilt(seed.period_hours, seed.tilt_deg, mass_s, rad_au);

        let vol = VolatileInventory {
            delivered_water_m_earth: if seed.ocean_frac > 0.0 { 0.00025 } else { 0.0 },
            ocean_coverage_frac: seed.ocean_frac,
            atmospheric_pressure_bar: seed.pressure_bar,
            ..default()
        };

        let mut entity_cmds = commands.spawn((
            CelestialBody {
                body_type: seed.body_type,
                name: seed.name.to_string(),
            },
            Mass(mass_s),
            SimPosition(pos),
            SimVelocity(vel),
            SimAcceleration(DVec3::ZERO),
            Radius(rad_au),
            Temperature(eq_temp),
            Luminosity(0.0),
            AngularMomentum(pos.cross(vel) * mass_s),
            seed.comp,
            diff,
            spin,
            vol,
        ));

        if seed.name == "Earth" {
            attach_dying_sun_earth_civilization(&mut entity_cmds);
        } else if seed.name == "Saturn" {
            entity_cmds.insert(PlanetaryRingSystem {
                inner_radius_au: (rad_au * 1.24) as f32,
                outer_radius_au: (rad_au * 2.32) as f32,
                ring_mass_earth: 0.000_005,
                ice_fraction: 0.97,
                silicate_fraction: 0.03,
                optical_depth: 0.85,
                ..default()
            });
        }

        let id = entity_cmds.id();
        match seed.name {
            "Earth" => earth_info = Some((id, pos, vel, mass_s)),
            "Mars" => mars_info = Some((id, pos, vel, mass_s)),
            "Jupiter" => jupiter_info = Some((id, pos, vel, mass_s)),
            "Saturn" => saturn_info = Some((id, pos, vel, mass_s)),
            _ => {}
        }
    }

    if let Some((e_ent, e_pos, e_vel, e_mass)) = earth_info {
        spawn_earth_moon(commands, e_ent, e_pos, e_vel, e_mass);
    }
    super::solar::spawn_mmsn_satellites(commands, mars_info, jupiter_info, saturn_info);

    star
}

/// Advances the Dying Sun's accelerated Red Giant luminosity/radius ramp and updates outer-moon
/// ocean thawing / inner-ocean boiling as the Habitable Zone migrates outward from 1.5 -> 13 AU.
pub fn advance_dying_sun_red_giant_ascent(
    elapsed_years: f64,
    dt_yr: f64,
    stars_query: &mut Query<
        (
            &mut CelestialBody,
            &mut Luminosity,
            &mut Temperature,
            &mut Radius,
            Option<&mut StellarEvolutionState>,
        ),
        With<CentralStar>,
    >,
    worlds_query: &mut Query<
        (
            &CelestialBody,
            &Temperature,
            &mut VolatileInventory,
            Option<&mut PlanetaryClimate>,
        ),
        Without<CentralStar>,
    >,
) {
    let (lum, temp_k, radius_au, is_red_giant) = compute_dying_sun_red_giant_state(elapsed_years);
    for (mut body, mut star_lum, mut star_temp, mut star_rad, opt_evo) in stars_query.iter_mut() {
        star_lum.0 = lum;
        star_temp.0 = temp_k;
        star_rad.0 = radius_au;
        if is_red_giant {
            if body.body_type != BodyType::RedGiant {
                body.body_type = BodyType::RedGiant;
                body.name = "Dying Sun (Red Giant)".to_string();
            }
            if let Some(mut evo) = opt_evo {
                evo.phase = StellarEvolutionPhase::RedGiantBranch;
                evo.hydrogen_core_fraction = 0.0;
            }
        }
    }

    if dt_yr <= 0.0 {
        return;
    }
    let thaw_rate = (dt_yr / 40.0).clamp(0.0, 0.35) as f32;
    for (body, temp, mut vol, opt_climate) in worlds_query.iter_mut() {
        let surf_t = opt_climate
            .as_ref()
            .map_or(temp.0, |c| f64::from(c.surface_temperature_k));
        let is_icy_outer_moon = body.body_type == BodyType::Moon
            && (body.name.contains("Europa")
                || body.name.contains("Titan")
                || body.name.contains("Ganymede")
                || body.name.contains("Callisto")
                || body.name.contains("Enceladus"));
        if is_icy_outer_moon && (255.0..=365.0).contains(&surf_t) {
            // Subsurface/surface water-ice shell melts into a global temperate ocean as HZ sweeps outward
            vol.delivered_water_m_earth = vol.delivered_water_m_earth.max(0.0005);
            vol.ocean_coverage_frac = (vol.ocean_coverage_frac + thaw_rate).min(0.88);
            vol.atmospheric_pressure_bar = vol.atmospheric_pressure_bar.max(0.35);
            if let Some(mut climate) = opt_climate {
                climate.ice_coverage_frac = (climate.ice_coverage_frac - thaw_rate).max(0.05);
                climate.climate_regime = ClimateRegime::TemperateHabitable;
            }
        } else if body.name == "Earth" && surf_t > 373.0 {
            // Earth's oceans boil into a moist/runaway greenhouse under the swelling Red Giant
            vol.ocean_coverage_frac = (vol.ocean_coverage_frac - thaw_rate * 0.8).max(0.0);
            if let Some(mut climate) = opt_climate {
                climate.climate_regime = ClimateRegime::RunawayVenusian;
            }
        }
    }
}

/// Bevy system driving the Dying Sun's accelerated Red Giant ascent in both Sandbox and Campaign.
#[allow(
    clippy::type_complexity,
    reason = "Disjoint ECS queries for central star ascent and planetary ocean thawing"
)]
pub fn update_dying_sun_scenario_ascent(
    time_warp: Res<TimeWarp>,
    sim_time: Res<SimTime>,
    scenario_state: Res<super::ActiveScenarioState>,
    mut stars_query: Query<
        (
            &mut CelestialBody,
            &mut Luminosity,
            &mut Temperature,
            &mut Radius,
            Option<&mut StellarEvolutionState>,
        ),
        With<CentralStar>,
    >,
    mut worlds_query: Query<
        (
            &CelestialBody,
            &Temperature,
            &mut VolatileInventory,
            Option<&mut PlanetaryClimate>,
        ),
        Without<CentralStar>,
    >,
) {
    if scenario_state.current_preset != super::ScenarioPreset::DyingSunExodus
        || (time_warp.is_paused && !time_warp.step_once)
    {
        return;
    }
    advance_dying_sun_red_giant_ascent(
        scenario_state.scenario_time_years,
        sim_time.current_dt_yr,
        &mut stars_query,
        &mut worlds_query,
    );
}
