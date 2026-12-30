//! Automated planetesimal streaming instability spawner, gas disk dissipation, and delayed Proto-Earth spawner.

use bevy::math::DVec3;
use bevy::prelude::*;
use std::f64::consts::PI;

use crate::simulation::components::*;
use crate::simulation::resources::*;
use crate::simulation::scenarios::{ActiveScenarioState, ScenarioPreset};
use crate::utils::constants::*;
use crate::utils::math::FastRngExt;

use super::spawner::sample_disk_radius;

/// Resource tracking the automated planetesimal spawning state.
/// Models the Streaming Instability mechanism where dust grains settle to the
/// disk midplane, concentrate into filaments, and gravitationally collapse into
/// kilometer-scale planetesimals.
#[derive(Resource, Debug, Clone)]
pub struct PlanetesimalSpawner {
    /// Simulation time (in years) when the last planetesimal was spawned.
    pub last_spawn_yr: f64,
    /// Simulation time (in years) when the last minor body streaming instability burst occurred.
    pub last_minor_body_spawn_yr: f64,
    /// Total number of planetesimals auto-spawned so far.
    pub total_spawned: u32,
    /// Counter for generating unique names.
    pub name_counter: u32,
    /// Cap on total ECS bodies to maintain N-body performance.
    pub max_ecs_bodies: u32,
}

impl Default for PlanetesimalSpawner {
    fn default() -> Self {
        Self {
            last_spawn_yr: 0.0,
            last_minor_body_spawn_yr: 0.0,
            total_spawned: 0,
            name_counter: 0,
            max_ecs_bodies: 1024,
        }
    }
}

fn sample_early_massive_disk_niche(
    spawned_count: u32,
    rng: &mut fastrand::Rng,
) -> (f64, Composition) {
    match spawned_count {
        0 => (rng.f64_range(72.0, 88.0), Composition::solar_gas()),
        1 => (rng.f64_range(92.0, 112.0), Composition::pure_hydrogen()),
        2 => (rng.f64_range(118.0, 142.0), Composition::solar_gas()),
        3 => (rng.f64_range(148.0, 178.0), Composition::pure_hydrogen()),
        4 => (rng.f64_range(185.0, 215.0), Composition::solar_gas()),
        5 => (rng.f64_range(220.0, 245.0), Composition::pure_hydrogen()),
        6 => (rng.f64_range(80.0, 130.0), Composition::icy()),
        _ => (rng.f64_range(140.0, 220.0), Composition::solar_gas()),
    }
}

fn sample_early_solar_niche(spawned_count: u32, rng: &mut fastrand::Rng) -> (f64, Composition) {
    match spawned_count {
        0 => (rng.f64_range(0.38, 0.72), Composition::rocky()),
        1 => (rng.f64_range(0.95, 1.52), Composition::rocky()),
        2 => (rng.f64_range(2.4, 3.6), Composition::carbonaceous()),
        3 => (rng.f64_range(5.0, 6.2), Composition::icy()),
        4 => (rng.f64_range(8.8, 10.5), Composition::icy()),
        5 => (rng.f64_range(18.0, 22.0), Composition::icy()),
        6 => (rng.f64_range(28.0, 32.0), Composition::icy()),
        _ => (rng.f64_range(36.0, 45.0), Composition::icy()),
    }
}

fn sample_standard_belt_or_feeding_zone(
    disk_params: &DiskParameters,
    rng: &mut fastrand::Rng,
) -> (f64, Composition, bool) {
    let roll: f64 = rng.f64_range(0.0, 1.0);
    if roll < 0.08 {
        // Outer giant core feeding zones only (Jupiter/Saturn/Ice Giants)
        let zone_roll: f64 = rng.f64_range(0.0, 1.0);
        let (r_zone, comp_zone) = if zone_roll < 0.45 {
            (rng.f64_range(4.5, 6.5), Composition::icy())
        } else if zone_roll < 0.75 {
            (rng.f64_range(8.5, 11.5), Composition::icy())
        } else {
            (rng.f64_range(18.0, 32.0), Composition::icy())
        };
        (r_zone, comp_zone, true)
    } else if roll < 0.62 {
        // Main Asteroid Belt (2.15 - 3.45 AU)
        let r_belt = rng.f64_range(2.15, 3.45);
        let comp_belt = if rng.chance(0.75) {
            Composition::carbonaceous()
        } else {
            Composition::rocky()
        };
        (r_belt, comp_belt, false)
    } else if roll < 0.95 {
        // Kuiper Belt / Scattered Disk (16.0 - 45.0 AU)
        let r_kuiper = rng.f64_range(16.0, 45.0);
        (r_kuiper, Composition::icy(), false)
    } else {
        let (r_samp, comp_samp) = sample_disk_radius(rng, disk_params);
        (r_samp, comp_samp, false)
    }
}

fn sample_planetesimal_location(
    spawner_count: u32,
    is_massive_disk: bool,
    disk_params: &DiskParameters,
    rng: &mut fastrand::Rng,
) -> (f64, Composition, bool) {
    if (spawner_count as usize) < 8 {
        if is_massive_disk {
            let (r, c) = sample_early_massive_disk_niche(spawner_count, rng);
            (r, c, true)
        } else {
            let (r, c) = sample_early_solar_niche(spawner_count, rng);
            (r, c, true)
        }
    } else if !is_massive_disk {
        sample_standard_belt_or_feeding_zone(disk_params, rng)
    } else {
        let (r_samp, comp_samp) = sample_disk_radius(rng, disk_params);
        (r_samp, comp_samp, false)
    }
}

/// Samples an isotropically oriented 3D inclined circular/near-circular Keplerian orbit
/// so both position and velocity carry mutually orthogonal inclination components (`y` & `vy`).
pub(crate) fn sample_inclined_keplerian_state(
    r: f64,
    star_mass: f64,
    max_inc_rad: f64,
    ecc_range: (f64, f64),
    rng: &mut fastrand::Rng,
) -> (DVec3, DVec3) {
    let node: f64 = rng.f64_range(0.0, 2.0 * PI);
    let arg_lat: f64 = rng.f64_range(0.0, 2.0 * PI);
    let inc: f64 = rng.f64_range(-max_inc_rad, max_inc_rad);

    let n_node = DVec3::new(node.cos(), 0.0, node.sin());
    let n_ortho = DVec3::new(-node.sin(), 0.0, node.cos());
    let n_tilted = n_ortho * inc.cos() + DVec3::Y * inc.sin();

    let (sin_u, cos_u) = arg_lat.sin_cos();
    let r_dir = n_node * cos_u + n_tilted * sin_u;
    let v_dir = -n_node * sin_u + n_tilted * cos_u;

    let pos = r_dir * r;
    let v_k = (G_ASTRO * star_mass / r).sqrt();
    let ecc_kick: f64 = rng.f64_range(ecc_range.0, ecc_range.1);
    let vel = v_dir * (v_k * ecc_kick);
    (pos, vel)
}

fn spawn_single_planetesimal(
    commands: &mut Commands,
    disk_params: &DiskParameters,
    spawner: &mut PlanetesimalSpawner,
    r: f64,
    comp: Composition,
    is_feeding_zone: bool,
    is_massive_disk: bool,
    planet_exclusions: &[(DVec3, f64, f64)],
    rng: &mut fastrand::Rng,
) -> bool {
    let mut candidate = None;
    for _ in 0..8 {
        let (pos, vel) = sample_inclined_keplerian_state(
            r,
            disk_params.central_star_mass,
            0.03,
            (0.98, 1.02),
            rng,
        );
        let blocked = planet_exclusions.iter().any(|&(p_pos, excl_r, gap_r)| {
            let d2 = (pos - p_pos).length_squared();
            let in_local_hill = d2 < excl_r * excl_r;
            let in_giant_gap = gap_r > 0.0 && (r - p_pos.length()).abs() < gap_r;
            in_local_hill || in_giant_gap
        });
        if !blocked {
            candidate = Some((pos, vel));
            break;
        }
    }
    let Some((pos, vel)) = candidate else {
        return false;
    };

    let is_protoplanet: bool = (spawner.total_spawned as usize) < 8 && is_feeding_zone;
    let is_belt_dwarf: bool = !is_protoplanet
        && !is_massive_disk
        && ((2.0..=3.6).contains(&r) || r >= 16.0)
        && rng.chance(0.16);
    let log_mass_earth: f64 = if is_protoplanet {
        if is_massive_disk {
            rng.f64_range(0.0, 1.7)
        } else if r > disk_params.snow_line_au {
            rng.f64_range(-1.2, -0.6)
        } else {
            rng.f64_range(-1.7, -1.0)
        }
    } else if is_belt_dwarf {
        // Ceres / Vesta / Hygiea / Pluto-class hydrostatic dwarf planets (~3e-4 .. 3e-3 M_earth)
        rng.f64_range(-3.45, -2.55)
    } else {
        // True minor bodies in belts have asteroid/comet masses
        rng.f64_range(-5.5, -3.8)
    };
    let mass = EARTH_MASS_SOLAR * 10.0_f64.powf(log_mass_earth);

    let density = comp.average_density();
    let volume = mass / density;
    let phys_radius = ((3.0 * volume) / (4.0 * PI))
        .cbrt()
        .max(EARTH_RADIUS_AU * 0.05);

    let temp = disk_params.reference_temp_1au * (r / 1.0).powf(-0.5);

    let body_type = if is_protoplanet {
        BodyType::Protoplanet
    } else if is_belt_dwarf {
        BodyType::Planetesimal
    } else if (2.0..=3.8).contains(&r) {
        BodyType::Asteroid
    } else if r >= 15.0 || comp.ice_frac > 0.35 {
        BodyType::Comet
    } else {
        BodyType::Planetesimal
    };

    spawner.name_counter += 1;
    let name = match body_type {
        BodyType::Protoplanet => format!("Embryo #{}", spawner.name_counter),
        BodyType::Asteroid => format!("Asteroid #{}", spawner.name_counter),
        BodyType::Comet => format!("Comet #{}", spawner.name_counter),
        BodyType::Planetesimal if is_belt_dwarf => {
            if r < 5.0 {
                format!("Dwarf Planet #{}", spawner.name_counter)
            } else {
                format!("Ice Dwarf #{}", spawner.name_counter)
            }
        }
        _ => format!("Planetesimal #{}", spawner.name_counter),
    };

    let mut diff = InternalDifferentiation::default();
    diff.recalculate(mass, phys_radius, &comp);

    let mut spin = SpinState::default();
    let spin_period_hrs: f64 = rng.f64_range(4.0, 48.0);
    let omega = 2.0 * PI / (spin_period_hrs * 3600.0 / YEAR_SECONDS);
    let initial_spin = 0.33 * mass * phys_radius * phys_radius * DVec3::new(0.0, omega, 0.0);
    spin.update_from_spin(initial_spin, mass, phys_radius);

    commands.spawn((
        CelestialBody { body_type, name },
        Mass(mass),
        SimPosition(pos),
        SimVelocity(vel),
        SimAcceleration::default(),
        Radius(phys_radius),
        Temperature(temp),
        Luminosity(0.0),
        AngularMomentum(pos.cross(vel) * mass),
        comp,
        diff,
        spin,
    ));
    true
}

/// Automatically spawns planetesimals from the particle field via Streaming Instability.
#[allow(
    clippy::too_many_arguments,
    reason = "Streaming-instability spawner checks disk parameters, scenario guards, and planet Hill gaps"
)]
pub fn auto_spawn_planetesimals(
    mut commands: Commands,
    sim_time: Res<SimTime>,
    time_warp: Res<TimeWarp>,
    config: Res<SimulationConfig>,
    disk_params: Res<DiskParameters>,
    mut spawner: ResMut<PlanetesimalSpawner>,
    scenario_state: Option<Res<ActiveScenarioState>>,
    body_query: Query<(&SimPosition, &Mass), (With<CelestialBody>, Without<CentralStar>)>,
) {
    if (time_warp.is_paused && !time_warp.step_once)
        || (config.enable_gpu_compute
            && config.gpu_compute_active
            && config.active_particles > 1_000)
    {
        return;
    }

    if disk_params.disk_mass <= 0.0
        || scenario_state.as_ref().is_some_and(|s| {
            matches!(
                s.current_preset,
                ScenarioPreset::MolecularCloudCluster
                    | ScenarioPreset::GalacticCollision
                    | ScenarioPreset::TidalDisruptionEvent
                    | ScenarioPreset::Pds70MoonFactory
            )
        })
    {
        return;
    }

    let t = sim_time.elapsed_years;
    let star_m = disk_params.central_star_mass.max(0.05);
    let mut current_body_count = 0u32;
    let mut planet_exclusions: smallvec::SmallVec<[(DVec3, f64, f64); 16]> =
        smallvec::SmallVec::new();
    for (p_pos, p_mass) in body_query.iter() {
        current_body_count += 1;
        if p_mass.0 >= 0.5 * EARTH_MASS_SOLAR {
            let r_p = p_pos.0.length().max(0.05);
            let r_hill = r_p * (p_mass.0 / (3.0 * star_m)).cbrt();
            // Giant planets (>= 10 M_earth) carve a full radial annular gap (~2.2 R_Hill)
            // so new embryos do not materialize in an unstable co-orbital resonance.
            let giant_gap = if p_mass.0 >= 10.0 * EARTH_MASS_SOLAR {
                r_hill * 2.2
            } else {
                0.0
            };
            planet_exclusions.push((p_pos.0, (r_hill * 1.25).max(0.15), giant_gap));
        }
    }
    if current_body_count >= spawner.max_ecs_bodies {
        return;
    }
    let deficit = spawner.max_ecs_bodies.saturating_sub(current_body_count);

    let is_gas_era = t <= disk_params.gas_disk_lifetime_yr;
    let (spawn_interval, cluster_size, max_batch) = if is_gas_era {
        if deficit > 500 {
            (25.0, 4usize, 24usize)
        } else if deficit > 100 {
            (40.0, 2usize, 16usize)
        } else {
            (80.0, 1usize, 8usize)
        }
    } else if deficit > 200 {
        (30.0, 3usize, 20usize)
    } else if deficit > 50 {
        (50.0, 2usize, 12usize)
    } else {
        (80.0, 1usize, 6usize)
    };

    let time_since_last = t - spawner.last_spawn_yr;
    if time_since_last < spawn_interval {
        return;
    }

    let intervals = (time_since_last / spawn_interval).floor() as usize;
    let num_spawns = (intervals * cluster_size).clamp(1, max_batch.min(deficit as usize));
    let mut rng = fastrand::Rng::new();
    let is_massive_disk =
        disk_params.central_star_mass > 10.0 || disk_params.outer_radius_au > 100.0;

    let mut spawned_now = 0u32;
    for _ in 0..num_spawns {
        if current_body_count + spawned_now >= spawner.max_ecs_bodies {
            break;
        }

        let (r, comp, is_feeding_zone) = sample_planetesimal_location(
            spawner.total_spawned,
            is_massive_disk,
            &disk_params,
            &mut rng,
        );

        if spawn_single_planetesimal(
            &mut commands,
            &disk_params,
            &mut spawner,
            r,
            comp,
            is_feeding_zone,
            is_massive_disk,
            &planet_exclusions,
            &mut rng,
        ) {
            spawned_now += 1;
            spawner.total_spawned += 1;
        }
    }

    if spawned_now > 0 {
        spawner.last_spawn_yr =
            (spawner.last_spawn_yr + (num_spawns as f64) * spawn_interval).min(t);
    }
}

/// Gradually dissipates the protoplanetary gas disk and dust particles as the
/// protostar blows them away via radiation pressure and stellar winds (T-Tauri phase).
pub fn dissipate_gas_disk(
    sim_time: Res<SimTime>,
    time_warp: Res<TimeWarp>,
    disk_params: Res<DiskParameters>,
    mut config: ResMut<SimulationConfig>,
    scenario_state: Option<Res<ActiveScenarioState>>,
) {
    if time_warp.is_paused && !time_warp.step_once {
        return;
    }

    let t = sim_time.elapsed_years;
    let lifetime = disk_params.gas_disk_lifetime_yr;
    let is_gmc = scenario_state
        .as_ref()
        .is_some_and(|s| s.current_preset == ScenarioPreset::MolecularCloudCluster);
    let is_galaxy = disk_params.outer_radius_au >= 10_000.0
        || scenario_state.as_ref().is_some_and(|s| {
            matches!(
                s.current_preset,
                ScenarioPreset::GalacticCollision
                    | ScenarioPreset::BigBangCosmology
                    | ScenarioPreset::FirstGalaxies
            )
        });

    if is_gmc {
        // Hide the 2D Keplerian particle swarm disk in the 3D Molecular Cloud scenario
        config.active_particles = 0;
        config.gas_density_scale = if lifetime <= 0.0 || t >= lifetime {
            0.0
        } else {
            ((-4.605 / lifetime) * t).exp() as f32
        };
        return;
    }

    if disk_params.disk_mass <= 0.0 {
        config.gas_density_scale = 0.0;
        config.active_particles = 0;
        return;
    }

    if is_galaxy {
        config.gas_density_scale = 0.0;
        return;
    }

    if lifetime <= 0.0 || t >= lifetime {
        // Gas photo-evaporates, but surviving solid/captured particles keep orbiting.
        config.gas_density_scale = 0.0;
        return;
    }

    let decay_constant = -4.605 / lifetime;
    config.gas_density_scale = (decay_constant * t).exp() as f32;
    config.active_particles = config
        .active_particles
        .min(config.target_particle_count as u32);
}

/// Delayed spawner for Proto-Earth.
pub fn auto_spawn_delayed_proto_earth(
    mut spawned: Local<bool>,
    mut last_gen: Local<u64>,
    mut commands: Commands,
    sim_time: Res<SimTime>,
    time_warp: Res<TimeWarp>,
    disk_params: Res<DiskParameters>,
    scenario_state: Option<Res<ActiveScenarioState>>,
    reload_gen: Option<Res<crate::simulation::scenarios::ScenarioReloadGeneration>>,
    query: Query<&CelestialBody>,
) {
    let current_gen = reload_gen.as_deref().map_or(0, |g| g.0);
    if current_gen != *last_gen || sim_time.elapsed_years < 1.0 {
        *last_gen = current_gen;
        *spawned = false;
    }
    if *spawned {
        return;
    }

    if scenario_state
        .as_ref()
        .is_some_and(|s| s.current_preset != ScenarioPreset::SolarNebulaMmsn)
        || disk_params.central_star_mass < 0.5
        || disk_params.outer_radius_au < 1.0
    {
        return;
    }

    let exists = query.iter().any(|b| {
        b.name == "Proto-Earth"
            || b.name == "Earth"
            || b.name.contains("Proto-Earth")
            || b.name.contains("1AU")
            || b.name.contains("Earth")
    });
    if exists {
        *spawned = true;
        return;
    }

    if time_warp.is_paused && !time_warp.step_once {
        return;
    }

    if sim_time.elapsed_years < 15.0 {
        return;
    }

    *spawned = true;

    let r_au = 1.00;
    let mass_s = 0.55 * EARTH_MASS_SOLAR;
    let rad_au = EARTH_RADIUS_AU * 0.85;
    let comp = Composition::rocky();
    let v_circ = (G_ASTRO * disk_params.central_star_mass / r_au).sqrt();
    let pos = DVec3::new(r_au, 0.0, 0.0);
    let vel = DVec3::new(0.0, 0.0, v_circ);

    let mut diff = InternalDifferentiation::default();
    diff.recalculate(mass_s, rad_au, &comp);

    let temp_k = disk_params.reference_temp_1au;

    commands.spawn((
        SimPosition(pos),
        SimVelocity(vel),
        SimAcceleration(DVec3::ZERO),
        Mass(mass_s),
        Radius(rad_au),
        Temperature(temp_k),
        comp,
        diff,
        CelestialBody {
            name: "Proto-Earth".to_string(),
            body_type: BodyType::Protoplanet,
        },
        VolatileInventory {
            delivered_water_m_earth: VolatileInventory::compute_endogenous_water_m_earth(
                mass_s, &comp, r_au, 1.0,
            ),
            cometary_impact_count: 0,
            ocean_coverage_frac: 0.0,
            atmospheric_pressure_bar: 0.20,
        },
        {
            let mut spin = SpinState::default();
            spin.set_period_and_tilt(24.0, 23.44, mass_s, rad_au);
            spin
        },
    ));

    info!(
        "🌍 Proto-Earth spawned at 1.00 AU at T + {:.1} yr into cleared circumstellar disk.",
        sim_time.elapsed_years
    );
}
