use bevy::math::DVec3;
use bevy::prelude::*;
use std::f64::consts::PI;

use crate::simulation::components::*;
use crate::simulation::disk::sample_disk_radius;
use crate::simulation::resources::*;
use crate::utils::constants::*;
use crate::utils::math::FastRngExt;

use super::ParticleSwarmData;

pub type PromotedBodyBatch = smallvec::SmallVec<[(DVec3, DVec3, f64, f64, Composition); 4]>;

/// Collects eligible planet circumplanetary/Hill-capture hosts and their existing satellite counts.
pub fn collect_giant_hosts_from_iter<'a, I>(
    iter: I,
    star_mass_solar: f64,
) -> Vec<crate::simulation::accretion::GiantHostInfo>
where
    I: IntoIterator<
        Item = (
            Entity,
            DVec3,
            DVec3,
            f64,
            f64,
            BodyType,
            &'a str,
            Option<&'a SatelliteOf>,
        ),
    >,
{
    let mut hosts = Vec::new();
    let mut satellites = Vec::new();
    for (ent, pos, vel, mass, rad, btype, name, opt_sat) in iter {
        if crate::simulation::accretion::is_moon_capturing_planet_host(
            mass,
            btype,
            opt_sat.is_some(),
        ) {
            let hill_r = crate::simulation::accretion::compute_hill_radius_au(
                pos.length(),
                mass,
                star_mass_solar,
            );
            hosts.push(crate::simulation::accretion::GiantHostInfo {
                entity: ent,
                name: name.to_string(),
                pos,
                vel,
                mass,
                radius: rad,
                hill_radius_au: hill_r,
                existing_moons: 0,
                existing_moon_radii: Vec::new(),
            });
        }
        if let Some(sat) = opt_sat {
            satellites.push((sat.parent, sat.semi_major_axis_au));
        }
    }
    for (parent, sma) in satellites {
        if let Some(host) = hosts.iter_mut().find(|h| h.entity == parent) {
            host.existing_moons += 1;
            host.existing_moon_radii.push(sma);
        }
    }
    hosts
}

pub fn check_clump_promotions(
    data: &mut ParticleSwarmData,
    disk_params: &DiskParameters,
    current_ecs_count: usize,
    is_massive_disk: bool,
    sim_time_years: f64,
) -> (PromotedBodyBatch, u32) {
    let n = data.count;
    let b_mass = data.base_mass;
    let max_ecs_bodies = if is_massive_disk { 32 } else { 1024 };
    let promo_threshold = if is_massive_disk {
        (64.0 * b_mass).max(0.5 * JUPITER_MASS_SOLAR as f32)
    } else {
        (16.0 * b_mass).max(0.003 * EARTH_MASS_SOLAR as f32)
    };
    let mut promotions: PromotedBodyBatch = smallvec::SmallVec::new();
    let mut active_count = 0u32;

    // Early disk settling: Dust grains require at least ~15 simulation years of aerodynamic drag
    // and midplane settling before forming dense self-gravitating planetesimals.
    // This guarantees Genesis launches cleanly with 0 starter bodies.
    let can_promote = sim_time_years >= 15.0 && b_mass > 0.0;

    let snow_line = disk_params.snow_line_au as f32;
    let snow_min = (snow_line - 0.45).max(0.5);
    let snow_max = snow_line + 0.45;

    for i in 0..n {
        let Some(&m) = data.masses.get(i) else {
            continue;
        };
        if m > 0.0 {
            active_count += 1;
        }

        let Some(&pos) = data.positions.get(i) else {
            continue;
        };
        let r_sq = pos[0] * pos[0] + pos[2] * pos[2];
        let r = r_sq.sqrt();

        if !can_promote {
            continue;
        }

        let threshold = if is_massive_disk {
            promo_threshold
        } else if (snow_min..=snow_max).contains(&r) {
            // Snow line condensation trap: high local density facilitates planetesimal formation
            (12.0 * b_mass).max(0.002 * EARTH_MASS_SOLAR as f32)
        } else if (1.85..=3.85).contains(&r) || r >= 15.0 {
            // Post-ignition & outer belts: particles slowly coalesce into asteroids, comets, and dwarf planets
            (6.0 * b_mass).max(4.0e-5 * EARTH_MASS_SOLAR as f32)
        } else if r < 2.0 {
            // Inner disk: electrostatic coagulation into terrestrial planetesimals and embryos
            (12.0 * b_mass).max(0.002 * EARTH_MASS_SOLAR as f32)
        } else {
            32.0 * b_mass
        };

        if m >= threshold
            && promotions.len() < 3
            && current_ecs_count + promotions.len() < max_ecs_bodies
        {
            let min_r = if is_massive_disk { 65.0 } else { 0.15 };
            let max_r = (disk_params.outer_radius_au as f32 * 4.0).max(200.0);
            if pos[1] < -1000.0 {
                if let Some(m_slot) = data.masses.get_mut(i) {
                    *m_slot = 0.0;
                }
                if let Some(p_slot) = data.positions.get_mut(i) {
                    *p_slot = [0.0, -5000.0, 0.0];
                }
                continue;
            }
            if r < min_r || r > max_r {
                continue;
            }

            let m_f64 = f64::from(m);
            let Some(&comp_val) = data.compositions.get(i) else {
                continue;
            };
            let avg_density = comp_val.average_density();
            let rad_f64 = ((3.0 * m_f64 / avg_density) / (4.0 * PI))
                .cbrt()
                .max(EARTH_RADIUS_AU * 0.2);

            let Some(&vel) = data.velocities.get(i) else {
                continue;
            };
            promotions.push((
                DVec3::new(f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2])),
                DVec3::new(f64::from(vel[0]), f64::from(vel[1]), f64::from(vel[2])),
                m_f64,
                rad_f64,
                comp_val,
            ));

            if let Some(m_slot) = data.masses.get_mut(i) {
                *m_slot = 0.0;
            }
            if let Some(p_slot) = data.positions.get_mut(i) {
                *p_slot = [0.0, -5000.0, 0.0];
            }
            active_count = active_count.saturating_sub(1);
        }
    }

    (promotions, active_count)
}

pub fn determine_promoted_body_type_and_name(
    mass: f64,
    radius_au: f64,
    comp: &Composition,
    snow_line_au: f64,
    is_massive_disk: bool,
) -> (BodyType, String) {
    let mass_earth = mass / EARTH_MASS_SOLAR;
    let belt_scale = (snow_line_au / 2.7).clamp(0.25, 4.0);
    let in_asteroid_belt = (1.85 * belt_scale..=3.60 * belt_scale).contains(&radius_au);
    let in_kuiper_belt = radius_au >= 15.0 * belt_scale;
    let is_snowline_trap = (radius_au - snow_line_au).abs() <= 0.35 && mass_earth >= 0.005;

    let body_type = if is_massive_disk || mass_earth >= 0.40 {
        crate::simulation::components::classify_body_by_mass_and_comp(mass, comp, false)
    } else if mass_earth >= 0.02 {
        BodyType::Protoplanet
    } else if in_asteroid_belt && mass_earth < 0.00035 && !is_snowline_trap {
        BodyType::Asteroid
    } else if mass_earth >= 0.00035 {
        BodyType::Planetesimal
    } else if in_kuiper_belt || comp.ice_frac > 0.35 {
        BodyType::Comet
    } else {
        BodyType::Planetesimal
    };

    let near_snowline =
        (2.4..=3.2).contains(&radius_au) || (radius_au - snow_line_au).abs() <= 0.55;
    let name = match body_type {
        BodyType::BrownDwarf => format!("Brown Dwarf ({:.1} M_J)", mass / JUPITER_MASS_SOLAR),
        BodyType::GasGiant => format!("Planet-{radius_au:.1}AU (Gas Giant)"),
        BodyType::IceGiant => format!("Planet-{radius_au:.1}AU (Ice Giant)"),
        BodyType::SuperEarth => format!("Planet-{radius_au:.1}AU (Super-Earth)"),
        BodyType::TerrestrialPlanet => format!("Planet-{radius_au:.1}AU (Terrestrial)"),
        BodyType::Protoplanet => format!("Embryo-{radius_au:.1}AU"),
        BodyType::Planetesimal => {
            if in_asteroid_belt && !is_snowline_trap && mass_earth < 0.005 {
                format!("Dwarf Planet-{radius_au:.1}AU")
            } else if in_kuiper_belt && mass_earth < 0.015 {
                format!("Ice Dwarf-{radius_au:.1}AU")
            } else if near_snowline {
                format!("Snowline Planetesimal-{radius_au:.1}AU")
            } else if radius_au < 2.0 {
                format!("Rocky Planetesimal-{radius_au:.1}AU")
            } else {
                format!("Planetesimal-{radius_au:.1}AU")
            }
        }
        BodyType::Comet => format!("Comet-{radius_au:.1}AU"),
        _ => format!("Asteroid-{radius_au:.1}AU"),
    };

    (body_type, name)
}

/// Spawns a single promoted clump (from either CPU spatial coagulation or GPU disk nucleation)
/// into full ECS physics/thermodynamics/differentiation simulation.
pub fn spawn_promoted_body(
    commands: &mut Commands,
    pos: DVec3,
    vel: DVec3,
    mass: f64,
    radius: f64,
    comp: Composition,
    disk_params: &DiskParameters,
    is_massive_disk: bool,
) -> (Entity, BodyType, String) {
    let r_dist = pos.length().max(0.05);
    let (body_type, name) = determine_promoted_body_type_and_name(
        mass,
        r_dist,
        &comp,
        disk_params.snow_line_au,
        is_massive_disk,
    );
    let temp = (disk_params.reference_temp_1au) * (r_dist / 1.0).powf(-0.5);

    let mut diff = InternalDifferentiation::default();
    diff.recalculate(mass, radius, &comp);

    let mut spin = SpinState::default();
    let initial_spin =
        (mass * radius * radius * 0.33) * DVec3::new(0.0, 2.0 * PI / (24.0 / 8766.0), 0.0);
    spin.update_from_spin(initial_spin, mass, radius);

    let is_rocky_body = matches!(
        body_type,
        BodyType::Planetesimal
            | BodyType::Protoplanet
            | BodyType::TerrestrialPlanet
            | BodyType::SuperEarth
    );
    let initial_water_m_earth = if is_rocky_body && r_dist > 0.35 {
        compute_endogenous_water_m_earth(mass, &comp, r_dist, 1.0)
    } else {
        0.0
    };

    let vol = VolatileInventory {
        delivered_water_m_earth: initial_water_m_earth,
        ocean_coverage_frac: 0.0,
        atmospheric_pressure_bar: if r_dist < disk_params.snow_line_au {
            0.5
        } else {
            0.0
        },
        cometary_impact_count: 0,
    };

    let entity = commands
        .spawn((
            CelestialBody {
                body_type,
                name: name.clone(),
            },
            Mass(mass),
            SimPosition(pos),
            SimVelocity(vel),
            SimAcceleration::default(),
            Radius(radius),
            Temperature(temp),
            Luminosity(0.0),
            AngularMomentum(pos.cross(vel) * mass),
            comp,
            diff,
            spin,
            vol,
        ))
        .id();

    (entity, body_type, name)
}

pub fn spawn_promoted_bodies(
    commands: &mut Commands,
    promotions: PromotedBodyBatch,
    disk_params: &DiskParameters,
    is_massive_disk: bool,
) {
    for (pos, vel, mass, radius, comp) in promotions {
        spawn_promoted_body(
            commands,
            pos,
            vel,
            mass,
            radius,
            comp,
            disk_params,
            is_massive_disk,
        );
    }
}

pub fn replenish_cleared_particles(
    data: &mut ParticleSwarmData,
    disk_params: &DiskParameters,
    config: &mut SimulationConfig,
    ignition_is_ignited: bool,
    speed_mult: f32,
    mut active_count: u32,
) {
    let max_allowed_particles = if ignition_is_ignited
        || config.gas_density_scale <= 0.05
        || disk_params.disk_mass <= 0.0
    {
        0u32
    } else {
        (config.target_particle_count as f32 * config.gas_density_scale.powf(1.5)) as u32
    };

    if config.gas_density_scale > 0.15
        && !ignition_is_ignited
        && active_count < max_allowed_particles
    {
        let missing = max_allowed_particles.saturating_sub(active_count);
        let seed = 0x5052_4F54_4F5F_5245u64
            ^ (u64::from(active_count) << 32)
            ^ u64::from(config.active_particles)
            ^ (data.count as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ disk_params.outer_radius_au.to_bits();
        let mut rng = fastrand::Rng::with_seed(seed);
        let mut replenished = 0u32;
        let star_mass_f64 = disk_params.central_star_mass;
        let replenish_scale = 1.0 + (speed_mult.log10().max(0.0) * 1.25);
        let max_replenish = missing.min((128.0 * replenish_scale) as u32);
        let n = data.count;
        let b_mass = data.base_mass;

        for i in 0..n {
            let Some(&m) = data.masses.get(i) else {
                continue;
            };
            if m <= 0.0 && replenished < max_replenish {
                let (r_spawn, comp) = sample_disk_radius(&mut rng, disk_params);
                let phi = rng.f64_range(0.0, 2.0 * PI);
                let v_k = if r_spawn > 0.0 && star_mass_f64 >= 0.0 {
                    (G_ASTRO * star_mass_f64 / r_spawn).sqrt()
                } else {
                    0.0
                };
                let v_disp = rng.f64_range(-0.02, 0.02) * v_k;
                let v_tot = (v_k + v_disp) as f32;

                if let Some(pos) = data.positions.get_mut(i) {
                    *pos = [
                        (r_spawn * phi.cos()) as f32,
                        rng.f64_range(-0.015, 0.015) as f32,
                        (r_spawn * phi.sin()) as f32,
                    ];
                }
                if let Some(vel) = data.velocities.get_mut(i) {
                    *vel = [-v_tot * phi.sin() as f32, 0.0, v_tot * phi.cos() as f32];
                }
                if let Some(mass_slot) = data.masses.get_mut(i) {
                    *mass_slot = b_mass;
                }
                if let Some(comp_slot) = data.compositions.get_mut(i) {
                    *comp_slot = comp;
                }
                if let Some(temp_slot) = data.temperatures.get_mut(i) {
                    *temp_slot =
                        (disk_params.reference_temp_1au as f32) * (r_spawn as f32 / 1.0).powf(-0.5);
                }

                replenished += 1;
                active_count += 1;
            }
        }
    }

    if active_count != config.active_particles {
        data.is_dirty = true;
    }
    config.active_particles = active_count;
}
