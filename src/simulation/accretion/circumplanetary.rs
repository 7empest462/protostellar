//! Circumplanetary Sub-Disks & Organic Exomoon Nucleation.
//!
//! Identifies massive giant-planet hosts (`M >= 0.05 M_Jup`, `GasGiant` / `IceGiant`)
//! embedded in a protoplanetary disk, evaluates local particle overdensity inside each
//! giant's stable moon-forming annulus (`2.6 R_planet < r < 0.40 R_Hill`), and organically
//! nucleates prograde `BodyType::Moon` satellites with `SatelliteOf` and 1:1 Keplerian
//! velocities without runaway parent swallowing.

use bevy::math::DVec3;
use bevy::prelude::*;
use std::f64::consts::PI;

use crate::rendering::particle_swarm::ParticleSwarmData;
use crate::simulation::components::*;
use crate::simulation::resources::DiskParameters;
use crate::simulation::tides::TidalState;
use crate::utils::constants::*;

/// Minimum host mass to sustain a circumplanetary moon-forming sub-disk (`0.015 M_Jup`, ~4.8 M_earth).
pub const MIN_CPD_HOST_MASS_SOLAR: f64 = 0.015 * JUPITER_MASS_SOLAR;
/// Maximum host mass for planetary circumplanetary disks (below hydrogen-burning stars).
pub const MAX_CPD_HOST_MASS_SOLAR: f64 = 0.08;
/// Inner Roche exclusion multiplier (`2.6 R_planet`): dust inside this radius accretes or forms rings.
pub const CPD_ROCHE_INNER_MULT: f64 = 2.6;
/// Outer stable prograde satellite limit as a fraction of the planet's Hill radius (`0.52 R_Hill`).
pub const CPD_NUCLEATION_OUTER_HILL_FRAC: f64 = 0.52;
/// Outer circumplanetary sub-disk capture & circularization radius (`0.65 R_Hill`).
pub const CPD_CAPTURE_OUTER_HILL_FRAC: f64 = 0.65;
/// Maximum number of organic satellites nucleated around a single giant host.
pub const MAX_MOONS_PER_GIANT_HOST: usize = 10;

/// Snapshot of a giant planet capable of hosting a circumplanetary sub-disk and nucleating exomoons.
#[derive(Debug, Clone)]
pub struct GiantHostInfo {
    pub entity: Entity,
    pub name: String,
    pub pos: DVec3,
    pub vel: DVec3,
    pub mass: f64,
    pub radius: f64,
    pub hill_radius_au: f64,
    pub existing_moons: usize,
    pub existing_moon_radii: Vec<f64>,
}

impl GiantHostInfo {
    /// Returns `true` if a candidate circumplanetary radius `dist_au` lies safely outside the
    /// fluid Roche limit (`2.6 R_planet`) and inside the stable prograde zone (`0.52 R_Hill`).
    #[inline]
    pub fn is_in_moon_forming_annulus(&self, dist_au: f64) -> bool {
        let r_inner = self.radius.max(EARTH_RADIUS_AU * 0.5) * CPD_ROCHE_INNER_MULT;
        let r_outer = self.hill_radius_au * CPD_NUCLEATION_OUTER_HILL_FRAC;
        r_outer > r_inner * 1.25 && dist_au > r_inner && dist_au < r_outer
    }

    /// Returns `true` if `a_au` is well separated in semi-major axis from existing satellites.
    pub fn has_orbital_clearance(&self, a_au: f64) -> bool {
        self.existing_moon_radii.iter().all(|&existing_a| {
            let ratio = a_au.max(existing_a) / a_au.min(existing_a).max(1e-9);
            ratio >= 1.24 && (a_au - existing_a).abs() >= self.radius * 1.4
        })
    }
}

/// Returns `true` if a celestial body qualifies as a giant planet circumplanetary disk host.
#[inline]
pub fn is_giant_cpd_host(mass_solar: f64, body_type: BodyType) -> bool {
    mass_solar.is_finite()
        && (MIN_CPD_HOST_MASS_SOLAR..MAX_CPD_HOST_MASS_SOLAR).contains(&mass_solar)
        && matches!(body_type, BodyType::GasGiant | BodyType::IceGiant)
}

/// Returns `true` if a non-satellite planet (`>= 0.5 M_earth`) can capture particles inside
/// its Hill sphere and coalesce captured asteroid-moons, baby moonlets, or regular moons.
#[inline]
pub fn is_moon_capturing_planet_host(
    mass_solar: f64,
    body_type: BodyType,
    is_satellite: bool,
) -> bool {
    !is_satellite
        && mass_solar.is_finite()
        && (0.5 * EARTH_MASS_SOLAR..MAX_CPD_HOST_MASS_SOLAR).contains(&mass_solar)
        && matches!(
            body_type,
            BodyType::GasGiant
                | BodyType::IceGiant
                | BodyType::SuperEarth
                | BodyType::TerrestrialPlanet
                | BodyType::Protoplanet
        )
}

/// Maximum number of organically nucleated moons supported by a planet of `mass_solar`.
#[inline]
pub fn max_moons_for_host(mass_solar: f64) -> usize {
    if mass_solar >= 10.0 * EARTH_MASS_SOLAR {
        MAX_MOONS_PER_GIANT_HOST
    } else if mass_solar >= 2.0 * EARTH_MASS_SOLAR {
        4
    } else {
        2
    }
}

/// Computes the planetary Hill radius `R_Hill = r_p * (M_p / (3 M_star))^(1/3)` in AU.
#[inline]
pub fn compute_hill_radius_au(
    planet_dist_au: f64,
    planet_mass_solar: f64,
    star_mass_solar: f64,
) -> f64 {
    let safe_r = planet_dist_au.max(0.01);
    let safe_star = star_mass_solar.max(0.05);
    let safe_p = planet_mass_solar.max(0.0);
    safe_r * (safe_p / (3.0 * safe_star)).cbrt()
}

/// Finds the first eligible planet host whose Hill capture sphere (`d < 1.05 R_Hill`)
/// contains `clump_pos` and has remaining moon capacity + a clear orbital slot.
pub fn find_circumplanetary_host_for_clump(
    clump_pos: DVec3,
    hosts: &[GiantHostInfo],
) -> Option<(usize, f64)> {
    let mut best: Option<(usize, f64)> = None;
    for (idx, host) in hosts.iter().enumerate() {
        if host.existing_moons >= max_moons_for_host(host.mass) {
            continue;
        }
        let dist = (clump_pos - host.pos).length();
        let r_inner = host.radius.max(EARTH_RADIUS_AU * 0.5) * CPD_ROCHE_INNER_MULT;
        let r_outer = host.hill_radius_au * CPD_NUCLEATION_OUTER_HILL_FRAC;
        if r_outer <= r_inner * 1.25 || dist <= r_inner || dist >= host.hill_radius_au * 1.05 {
            continue;
        }
        let candidate_a =
            if host.is_in_moon_forming_annulus(dist) && host.has_orbital_clearance(dist) {
                Some(dist)
            } else {
                // Find the nearest clear prograde moon slot inside the planet's moon-forming annulus,
                // including outer slots beyond the Galilean moons (0.15..0.50 R_Hill).
                [0.06, 0.10, 0.15, 0.21, 0.28, 0.35, 0.42, 0.49]
                    .iter()
                    .map(|&f| (host.hill_radius_au * f).clamp(r_inner * 1.1, r_outer * 0.96))
                    .find(|&a| host.is_in_moon_forming_annulus(a) && host.has_orbital_clearance(a))
            };
        if let Some(a_slot) = candidate_a
            && best.is_none_or(|(_, best_d)| dist < best_d)
        {
            best = Some((idx, a_slot));
        }
    }
    best
}

fn roman_numeral(ordinal: usize) -> &'static str {
    match ordinal {
        1 => "I",
        2 => "II",
        3 => "III",
        4 => "IV",
        5 => "V",
        6 => "VI",
        7 => "VII",
        8 => "VIII",
        _ => "IX",
    }
}

fn clean_host_base_name(name: &str) -> String {
    name.split('(')
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Giant")
        .to_string()
}

/// Spawns an organically nucleated `BodyType::Moon` exomoon with `SatelliteOf(host.entity)`
/// on a 1:1 prograde circular Keplerian orbit around `host`.
pub fn spawn_organic_exomoon(
    commands: &mut Commands,
    host: &GiantHostInfo,
    clump_pos: DVec3,
    raw_mass_solar: f64,
    comp: Composition,
    disk_params: &DiskParameters,
    moon_ordinal: usize,
) -> (Entity, String) {
    let r_inner = host.radius.max(EARTH_RADIUS_AU * 0.5) * (CPD_ROCHE_INNER_MULT + 0.2);
    let r_outer =
        (host.hill_radius_au * (CPD_NUCLEATION_OUTER_HILL_FRAC - 0.02)).max(r_inner * 1.1);
    let rel = clump_pos - host.pos;
    let planar = DVec3::new(rel.x, 0.0, rel.z);
    let a_moon = planar.length().clamp(r_inner, r_outer);
    let dir = if planar.length_squared() > 1e-12 {
        planar.normalize()
    } else {
        DVec3::X
    };

    // Support the full natural spectrum from captured asteroid-moons (~1e-6 M_earth) through
    // baby moonlets up to full Galilean-class moons that continue accreting captured particles.
    let moon_mass = raw_mass_solar.clamp(
        1.0e-6 * EARTH_MASS_SOLAR,
        (host.mass * 0.015).max(0.004 * EARTH_MASS_SOLAR),
    );
    let avg_density = comp.average_density().max(0.5);
    let moon_rad = ((3.0 * moon_mass / avg_density) / (4.0 * PI))
        .cbrt()
        .clamp(EARTH_RADIUS_AU * 0.015, EARTH_RADIUS_AU * 0.65);

    let mu_host = G_ASTRO * host.mass.max(1e-8);
    let period_yr = 2.0 * PI * (a_moon.powi(3) / mu_host).sqrt();
    let v_circ = (mu_host / a_moon).sqrt();
    let true_anomaly = dir.z.atan2(dir.x).rem_euclid(2.0 * PI);
    let (sin_anom, cos_anom) = true_anomaly.sin_cos();

    let moon_pos = host.pos + DVec3::new(a_moon * cos_anom, 0.0, a_moon * sin_anom);
    let moon_vel = host.vel + DVec3::new(-v_circ * sin_anom, 0.0, v_circ * cos_anom);

    let host_r_au = host.pos.length().max(0.1);
    let temp = (disk_params.reference_temp_1au * host_r_au.powf(-0.5)).clamp(35.0, 650.0);

    let mut diff = InternalDifferentiation::default();
    diff.recalculate(moon_mass, moon_rad, &comp);

    let mut spin = SpinState::default();
    spin.set_period_and_tilt(
        (period_yr * YEAR_SECONDS / 3600.0).clamp(4.0, 2000.0),
        1.2,
        moon_mass,
        moon_rad,
    );

    let vol = VolatileInventory {
        delivered_water_m_earth: if comp.ice_frac >= 0.15 {
            (moon_mass / EARTH_MASS_SOLAR) * comp.ice_frac * 0.08
        } else {
            0.0
        },
        ocean_coverage_frac: 0.0,
        atmospheric_pressure_bar: 0.0,
        cometary_impact_count: 0,
    };

    let tidal = TidalState {
        host_entity: Some(host.entity),
        love_number_k2: if comp.ice_frac > 0.25 { 0.25 } else { 0.12 },
        tidal_q: if comp.ice_frac > 0.25 { 60.0 } else { 40.0 },
        is_tidally_locked: true,
        locking_progress: 1.0,
        resonance_ratio: 1.0,
        tidal_heating_power_watts: 0.0,
        tidal_heating_flux_w_m2: 0.0,
        circularization_rate_per_myr: 0.0,
        circularization_timescale_yr: 1.0e6,
        sync_timescale_yr: 1.0e4,
    };

    let base = clean_host_base_name(&host.name);
    let label = if moon_mass < 3.0e-5 * EARTH_MASS_SOLAR {
        "Asteroid Moon"
    } else if moon_mass < 1.0e-3 * EARTH_MASS_SOLAR {
        "Baby Moon"
    } else {
        "Exomoon"
    };
    let roman = match moon_ordinal {
        1..=9 => roman_numeral(moon_ordinal).to_string(),
        n => format!("{n}"),
    };
    let name = format!("{base} {roman} ({label})");

    let entity = commands
        .spawn((
            CelestialBody {
                body_type: BodyType::Moon,
                name: name.clone(),
            },
            SatelliteOf {
                parent: host.entity,
                semi_major_axis_au: a_moon,
                orbital_period_years: period_yr,
                true_anomaly,
            },
            Mass(moon_mass),
            SimPosition(moon_pos),
            SimVelocity(moon_vel),
            SimAcceleration::default(),
            Radius(moon_rad),
            Temperature(temp),
            Luminosity(0.0),
            AngularMomentum(moon_pos.cross(moon_vel) * moon_mass),
            comp,
            diff,
            spin,
            vol,
            tidal,
        ))
        .id();

    (entity, name)
}

/// Scans CPU particle swarm sub-disks around every eligible giant planet host.
/// When local circumplanetary particle density inside `2.6 R_planet .. 0.40 R_Hill` exceeds the
/// Toomre/Roche coagulation threshold, consumes those sub-disk particles and spawns an organic
/// `SatelliteOf` exomoon.
pub fn nucleate_circumplanetary_moons_from_swarm(
    commands: &mut Commands,
    swarm: &mut ParticleSwarmData,
    hosts: &mut [GiantHostInfo],
    disk_params: &DiskParameters,
    sim_time_years: f64,
) -> Vec<(Entity, String)> {
    const RADIAL_BINS: usize = 8;
    const MIN_CLUMP_PARTICLES: usize = 3;

    let mut spawned = Vec::new();
    if sim_time_years < 3.0 || hosts.is_empty() || swarm.count == 0 {
        return spawned;
    }

    for host in hosts.iter_mut() {
        if host.existing_moons >= max_moons_for_host(host.mass) || spawned.len() >= 2 {
            continue;
        }
        let r_inner = host.radius.max(EARTH_RADIUS_AU * 0.5) * CPD_ROCHE_INNER_MULT;
        let r_outer = host.hill_radius_au * 0.75;
        if r_outer <= r_inner * 1.25 {
            continue;
        }

        let mut bin_counts = [0usize; RADIAL_BINS];
        let mut bin_masses = [0.0_f64; RADIAL_BINS];
        let mut bin_pos_sum = [DVec3::ZERO; RADIAL_BINS];
        let mut bin_ice_sum = [0.0_f64; RADIAL_BINS];

        for i in 0..swarm.count {
            let Some(&m) = swarm.masses.get(i) else {
                continue;
            };
            if m <= 0.0 {
                continue;
            }
            let Some(&p) = swarm.positions.get(i) else {
                continue;
            };
            let pos = DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
            let dist = (pos - host.pos).length();
            if dist <= r_inner || dist >= r_outer {
                continue;
            }
            let frac = ((dist - r_inner) / (r_outer - r_inner)).clamp(0.0, 0.9999);
            let bin = (frac * (RADIAL_BINS as f64)) as usize;
            if let (Some(c), Some(bm), Some(bp), Some(bi)) = (
                bin_counts.get_mut(bin),
                bin_masses.get_mut(bin),
                bin_pos_sum.get_mut(bin),
                bin_ice_sum.get_mut(bin),
            ) {
                *c += 1;
                let mf = f64::from(m);
                *bm += mf;
                *bp += pos * mf;
                let ice = swarm.compositions.get(i).map_or(0.35, |comp| comp.ice_frac);
                *bi += ice * mf;
            }
        }

        let best_bin = bin_counts
            .iter()
            .enumerate()
            .filter(|&(b, &c)| {
                let bin_r =
                    r_inner + ((b as f64 + 0.5) / (RADIAL_BINS as f64)) * (r_outer - r_inner);
                c >= MIN_CLUMP_PARTICLES && host.has_orbital_clearance(bin_r)
            })
            .max_by_key(|&(_, &c)| c)
            .map(|(b, _)| b);

        let Some(bin) = best_bin else {
            continue;
        };
        let total_m = bin_masses.get(bin).copied().unwrap_or(0.0);
        if total_m <= 0.0 {
            continue;
        }
        let com_pos = bin_pos_sum.get(bin).copied().unwrap_or(host.pos) / total_m;
        let ice_frac = (bin_ice_sum.get(bin).copied().unwrap_or(0.0) / total_m).clamp(0.0, 0.65);
        let comp = Composition {
            metal_frac: (0.18 * (1.0 - ice_frac)).clamp(0.05, 0.25),
            silicate_frac: (0.82 * (1.0 - ice_frac)).clamp(0.25, 0.85),
            ice_frac,
            organics_frac: 0.0,
            gas_frac: 0.0,
        };

        // Consume particles in the collapsing circumplanetary bin
        let bin_r_lo = r_inner + (bin as f64 / (RADIAL_BINS as f64)) * (r_outer - r_inner);
        let bin_r_hi = r_inner + ((bin + 1) as f64 / (RADIAL_BINS as f64)) * (r_outer - r_inner);
        for i in 0..swarm.count {
            let Some(&m) = swarm.masses.get(i) else {
                continue;
            };
            if m <= 0.0 {
                continue;
            }
            let Some(&p) = swarm.positions.get(i) else {
                continue;
            };
            let dist =
                (DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])) - host.pos).length();
            if dist >= bin_r_lo && dist < bin_r_hi {
                if let Some(m_slot) = swarm.masses.get_mut(i) {
                    *m_slot = 0.0;
                }
                if let Some(p_slot) = swarm.positions.get_mut(i) {
                    *p_slot = [0.0, -5000.0, 0.0];
                }
                if let Some(v_slot) = swarm.velocities.get_mut(i) {
                    *v_slot = [0.0, 0.0, 0.0];
                }
            }
        }

        let ordinal = host.existing_moons + 1;
        let (moon_ent, moon_name) = spawn_organic_exomoon(
            commands,
            host,
            com_pos,
            total_m.max(0.008 * EARTH_MASS_SOLAR),
            comp,
            disk_params,
            ordinal,
        );
        let new_a = (com_pos - host.pos).length();
        host.existing_moons += 1;
        host.existing_moon_radii.push(new_a);
        spawned.push((moon_ent, moon_name));
    }

    spawned
}

/// Live progress snapshot of circumplanetary dust accumulation toward moon nucleation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CircumplanetaryNucleationReadout {
    pub captured_particles: usize,
    pub peak_bin_particles: usize,
    pub threshold_particles: usize,
    pub existing_moons: usize,
    pub max_moons: usize,
}

impl CircumplanetaryNucleationReadout {
    /// Percentage progress (`0..=100`) of the densest radial bin toward moon nucleation.
    #[must_use]
    pub fn progress_pct(&self) -> u32 {
        if self.existing_moons >= self.max_moons {
            return 100;
        }
        let denom = self.threshold_particles.max(1);
        ((self.peak_bin_particles.min(denom) * 100) / denom) as u32
    }
}

/// Samples live circumplanetary dust accumulation around a single selected planet host.
#[must_use]
pub fn sample_circumplanetary_nucleation_readout(
    host_pos: DVec3,
    host_radius_au: f64,
    host_mass_solar: f64,
    host_type: BodyType,
    is_satellite: bool,
    star_mass_solar: f64,
    existing_moons: usize,
    swarm: &ParticleSwarmData,
) -> Option<CircumplanetaryNucleationReadout> {
    const RADIAL_BINS: usize = 8;
    const MIN_CLUMP_PARTICLES: usize = 3;

    if !is_moon_capturing_planet_host(host_mass_solar, host_type, is_satellite) || swarm.count == 0
    {
        return None;
    }
    let hill_r = compute_hill_radius_au(host_pos.length(), host_mass_solar, star_mass_solar);
    let r_inner = host_radius_au.max(EARTH_RADIUS_AU * 0.5) * CPD_ROCHE_INNER_MULT;
    let r_outer = hill_r * 0.75;
    if r_outer <= r_inner * 1.25 {
        return None;
    }

    let mut bin_counts = [0usize; RADIAL_BINS];
    let mut captured_particles = 0usize;
    let scan_limit = swarm
        .count
        .min(swarm.positions.len())
        .min(swarm.masses.len());
    for i in 0..scan_limit {
        let Some(&m) = swarm.masses.get(i) else {
            continue;
        };
        if m <= 0.0 {
            continue;
        }
        let Some(&p) = swarm.positions.get(i) else {
            continue;
        };
        let pos = DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
        let dist = (pos - host_pos).length();
        if dist <= r_inner || dist >= r_outer {
            continue;
        }
        captured_particles += 1;
        let frac = ((dist - r_inner) / (r_outer - r_inner)).clamp(0.0, 0.9999);
        let bin = (frac * (RADIAL_BINS as f64)) as usize;
        if let Some(slot) = bin_counts.get_mut(bin) {
            *slot += 1;
        }
    }

    if captured_particles == 0 {
        return None;
    }

    let peak_bin_particles = bin_counts.into_iter().max().unwrap_or(0);
    Some(CircumplanetaryNucleationReadout {
        captured_particles,
        peak_bin_particles,
        threshold_particles: MIN_CLUMP_PARTICLES,
        existing_moons,
        max_moons: max_moons_for_host(host_mass_solar),
    })
}
