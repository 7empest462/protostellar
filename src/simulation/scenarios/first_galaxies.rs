//! *First Galaxies ($z = 6 \to 1$)* Scenario — Direct Follow-Up to `BigBangCosmology`.
//!
//! Simulates three merging protogalactic nuclei centered on early Supermassive Black Holes and
//! JWST Little Red Dot quasar cores, each carrying a rotating disk of luminous Pop-II/III
//! starburst clusters on mutually converging orbits that shear tidal bridges and coalesce
//! into a nascent spiral galaxy.

use std::f64::consts::TAU;

use bevy::math::DVec3;
use bevy::prelude::*;

use crate::simulation::components::*;
use crate::simulation::relativity::kerr::KerrBlackHole;
use crate::simulation::relativity::types::RelativisticState;
use crate::simulation::resources::DiskParameters;
use crate::utils::constants::G_ASTRO;

struct ProtoGalaxySpec {
    name: &'static str,
    is_central: bool,
    is_quasar_lrd: bool,
    mass_solar: f64,
    pos: DVec3,
    vel: DVec3,
    tilt_rad: f64,
    star_count: usize,
    inner_r: f64,
    outer_r: f64,
}

fn prograde_inspiral_velocity(
    relative_pos: DVec3,
    primary_mass_solar: f64,
    secondary_mass_solar: f64,
    inclination_rad: f64,
) -> DVec3 {
    let radius = relative_pos.length().max(1.0);
    let radial = relative_pos / radius;
    let reference_axis = if radial.dot(DVec3::Y).abs() > 0.9 {
        DVec3::Z
    } else {
        DVec3::Y
    };
    let tangent = reference_axis.cross(radial).normalize_or_zero();
    let inclined_tangent = (tangent * inclination_rad.cos()
        + radial.cross(tangent).normalize_or_zero() * inclination_rad.sin())
    .normalize_or_zero();
    let circular_speed = (G_ASTRO * (primary_mass_solar + secondary_mass_solar) / radius).sqrt();
    inclined_tangent * (circular_speed * 0.82)
}

fn spawn_starburst_disk_around_nucleus(
    commands: &mut Commands,
    spec: &ProtoGalaxySpec,
    gal_idx: usize,
) {
    let cos_t = spec.tilt_rad.cos();
    let sin_t = spec.tilt_rad.sin();
    for s in 0..spec.star_count {
        let frac = (s as f64 + 0.5) / (spec.star_count as f64);
        let r = spec.inner_r + (spec.outer_r - spec.inner_r) * frac.powf(0.85);
        // Logarithmic two-arm starburst spiral phase
        let arm = (s % 2) as f64 * std::f64::consts::PI;
        let theta = arm + frac * TAU * 1.45 + (gal_idx as f64) * 1.1;
        let z_off = ((s * 7 + gal_idx * 3) as f64).sin() * r * 0.045;

        let local_pos = DVec3::new(r * theta.cos(), z_off, r * theta.sin());
        let rot_pos = DVec3::new(
            local_pos.x,
            local_pos.y * cos_t - local_pos.z * sin_t,
            local_pos.y * sin_t + local_pos.z * cos_t,
        );

        let v_circ = (G_ASTRO * spec.mass_solar / r.max(10.0)).sqrt();
        let local_vel = DVec3::new(-v_circ * theta.sin(), 0.0, v_circ * theta.cos());
        let rot_vel = DVec3::new(
            local_vel.x,
            local_vel.y * cos_t - local_vel.z * sin_t,
            local_vel.y * sin_t + local_vel.z * cos_t,
        );

        let (body_type, mass_s, rad_au, temp_k, lum_s, label) = match s % 4 {
            0 => (
                BodyType::BlueSupergiant,
                32.0,
                0.24,
                29_000.0,
                180_000.0,
                "Starburst O-Cluster",
            ),
            1 => (
                BodyType::BlueMainSequence,
                14.0,
                0.08,
                19_500.0,
                14_000.0,
                "Pop-II B-Cluster",
            ),
            2 => (
                BodyType::YellowDwarf,
                2.4,
                0.014,
                7_800.0,
                28.0,
                "Proto-Disk Association",
            ),
            _ => (
                BodyType::RedGiant,
                6.5,
                0.42,
                4_200.0,
                1_800.0,
                "Evolved Giant Knot",
            ),
        };

        commands.spawn((
            CelestialBody {
                name: format!("{} {label} #{}", spec.name, s + 1),
                body_type,
            },
            Mass(mass_s),
            Radius(rad_au),
            SimPosition(spec.pos + rot_pos),
            SimVelocity(spec.vel + rot_vel),
            SimAcceleration::default(),
            Temperature(temp_k),
            Luminosity(lum_s),
            AngularMomentum::default(),
            Composition::solar_gas(),
            SpinState::default(),
            IgnitionState {
                core_temperature: 2.8e7,
                fusion_fraction: 1.0,
                is_ignited: true,
                shockwave_radius: 0.0,
            },
            StellarEvolutionState {
                phase: if body_type == BodyType::RedGiant {
                    StellarEvolutionPhase::RedGiantBranch
                } else {
                    StellarEvolutionPhase::MainSequence
                },
                ..default()
            },
        ));
    }
}

/// Spawns the *First Galaxies ($z = 6 \to 1$)* merging protogalaxy scenario and returns the
/// central quasar/LRD core entity for initial camera focus.
pub fn spawn_first_galaxies_scenario(
    commands: &mut Commands,
    disk_params: &mut DiskParameters,
) -> Entity {
    disk_params.central_star_mass = 6.5e6;
    disk_params.disk_mass = 0.0;
    disk_params.inner_radius_au = 100.0;
    disk_params.outer_radius_au = 6_000.0;
    disk_params.gas_disk_lifetime_yr = 0.0;

    let mut specs = [
        ProtoGalaxySpec {
            name: "GN-z11 Quasar Core",
            is_central: true,
            is_quasar_lrd: true,
            mass_solar: 6.5e6,
            pos: DVec3::new(0.0, 0.0, 0.0),
            vel: DVec3::ZERO,
            tilt_rad: 0.24,
            star_count: 16,
            inner_r: 220.0,
            outer_r: 1_150.0,
        },
        ProtoGalaxySpec {
            name: "JADES-z6 Starburst Core",
            is_central: false,
            is_quasar_lrd: false,
            mass_solar: 2.8e6,
            pos: DVec3::new(-2_350.0, 280.0, -1_250.0),
            vel: DVec3::ZERO,
            tilt_rad: -0.48,
            star_count: 12,
            inner_r: 180.0,
            outer_r: 860.0,
        },
        ProtoGalaxySpec {
            name: "LRD-Gamma Dwarf Halo",
            is_central: false,
            is_quasar_lrd: true,
            mass_solar: 1.1e6,
            pos: DVec3::new(2_100.0, -340.0, 1_550.0),
            vel: DVec3::ZERO,
            tilt_rad: 0.62,
            star_count: 8,
            inner_r: 150.0,
            outer_r: 640.0,
        },
    ];

    let (primary_pos, primary_mass) = (specs[0].pos, specs[0].mass_solar);
    for spec in specs.iter_mut().skip(1) {
        spec.vel = prograde_inspiral_velocity(
            spec.pos - primary_pos,
            primary_mass,
            spec.mass_solar,
            spec.tilt_rad,
        );
    }

    let mut primary_entity = Entity::PLACEHOLDER;
    for (idx, spec) in specs.iter().enumerate() {
        let body_type = if spec.is_quasar_lrd {
            BodyType::QuasiStar
        } else {
            BodyType::BlackHole
        };
        let radius_au = if spec.is_quasar_lrd {
            (28.0 + (spec.mass_solar / 1.0e6).sqrt() * 8.0).clamp(24.0, 52.0)
        } else {
            (1.974e-8 * spec.mass_solar).max(0.05)
        };
        let temp_k = if spec.is_quasar_lrd { 4_400.0 } else { 1.0e-6 };
        let lum_s = if spec.is_quasar_lrd { 1.8e9 } else { 4.2e8 };

        let mut ecmd = commands.spawn((
            CelestialBody {
                name: spec.name.to_string(),
                body_type,
            },
            Mass(spec.mass_solar),
            Radius(radius_au),
            SimPosition(spec.pos),
            SimVelocity(spec.vel),
            SimAcceleration::default(),
            Temperature(temp_k),
            Luminosity(lum_s),
            AngularMomentum::default(),
            Composition::pure_hydrogen(),
            SpinState::default(),
            IgnitionState {
                core_temperature: 1.0e7,
                fusion_fraction: 1.0,
                is_ignited: true,
                shockwave_radius: 0.0,
            },
            StellarEvolutionState {
                phase: StellarEvolutionPhase::BlackHoleRemnant,
                ..default()
            },
            RelativisticState::default(),
            if spec.is_quasar_lrd {
                RelativisticJetState::quasi_star()
            } else {
                let mut jet = RelativisticJetState::black_hole(spec.mass_solar);
                jet.is_accreting = true;
                jet.accretion_timer_years = 100.0;
                jet
            },
        ));
        if spec.is_central {
            ecmd.insert(CentralStar);
        }
        if spec.is_quasar_lrd {
            ecmd.insert(BlackHoleStarState {
                black_hole_mass_solar: spec.mass_solar * 0.42,
                cocoon_mass_solar: spec.mass_solar * 0.58,
                cocoon_radius_au: radius_au,
                eddington_ratio: 1.85,
                is_blown_out: false,
                ..default()
            });
        } else {
            ecmd.insert(KerrBlackHole::new(spec.mass_solar, 0.88, DVec3::Y));
        }

        let ent = ecmd.id();
        if spec.is_central {
            primary_entity = ent;
        }
        spawn_starburst_disk_around_nucleus(commands, spec, idx);
    }

    primary_entity
}
