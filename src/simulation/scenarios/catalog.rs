//! Real-World Astrophysical Object Catalog & 1:1 Scale Comparison Metrics (Phase 4).
//!
//! Provides a curated database of 28 real planets, moons, dwarf planets, exoplanets, stars, and
//! compact remnants that can be spawned directly into any running simulation or compared side-by-side
//! at true 1:1 relative diameter, mass, surface gravity, and escape velocity.

use bevy::math::DVec3;
use bevy::prelude::*;

use crate::game::ui::NotificationToast;
use crate::simulation::components::{
    BodyType, CelestialBody, CentralStar, ClimateRegime, Composition, ElectromagneticFieldState,
    IgnitionState, InternalDifferentiation, Luminosity, Mass, PlanetaryClimate, Radius,
    RelativisticJetState, SatelliteOf, SimAcceleration, SimPosition, SimVelocity, SpinState,
    StellarEvolutionState, Temperature, VolatileInventory,
};
use crate::simulation::resources::PlayerInteractionState;
use crate::utils::constants::{AU_TO_KM, EARTH_MASS_KG, EARTH_MASS_SOLAR, G_ASTRO, G_SI};

/// Category filter for the Real-World Object Catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CatalogCategory {
    #[default]
    Terrestrial,
    MoonsAndDwarfs,
    Giants,
    Exoplanets,
    StarsAndRemnants,
}

impl CatalogCategory {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Terrestrial => "Terrestrial Worlds",
            Self::MoonsAndDwarfs => "Moons & Dwarfs",
            Self::Giants => "Gas & Ice Giants",
            Self::Exoplanets => "Real Exoplanets",
            Self::StarsAndRemnants => "Stars & Remnants",
        }
    }

    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::Terrestrial => Self::MoonsAndDwarfs,
            Self::MoonsAndDwarfs => Self::Giants,
            Self::Giants => Self::Exoplanets,
            Self::Exoplanets => Self::StarsAndRemnants,
            Self::StarsAndRemnants => Self::Terrestrial,
        }
    }
}

/// Verified physical specification for a drop-in real astrophysical object.
#[derive(Debug, Clone, Copy)]
pub struct CatalogObjectSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub category: CatalogCategory,
    pub body_type: BodyType,
    pub mass_earth: f64,
    pub radius_km: f64,
    pub temp_k: f64,
    pub default_orbit_au: f64,
    pub ocean_frac: f32,
    pub metal_frac: f32,
    pub silicate_frac: f32,
    pub ice_frac: f32,
    pub gas_frac: f32,
    pub tagline: &'static str,
}

impl CatalogObjectSpec {
    #[must_use]
    pub fn radius_au(&self) -> f64 {
        (self.radius_km / AU_TO_KM).max(1e-8)
    }

    #[must_use]
    pub fn mass_solar(&self) -> f64 {
        self.mass_earth * EARTH_MASS_SOLAR
    }

    fn si_mu_and_radius(&self) -> (f64, f64) {
        (
            G_SI * self.mass_earth * EARTH_MASS_KG,
            (self.radius_km * 1000.0).max(1.0),
        )
    }

    #[must_use]
    pub fn surface_gravity_g(&self) -> f64 {
        let (mu, r_m) = self.si_mu_and_radius();
        (mu / (r_m * r_m)) / 9.80665
    }

    #[must_use]
    pub fn escape_velocity_km_s(&self) -> f64 {
        let (mu, r_m) = self.si_mu_and_radius();
        (2.0 * mu / r_m).sqrt() * 1.0e-3
    }
}

/// Curated 28-object real-world catalog spanning Solar System worlds, exoplanets, and stars.
pub const REAL_WORLD_CATALOG: &[CatalogObjectSpec] = &[
    // Terrestrial
    CatalogObjectSpec {
        id: "mercury",
        name: "Mercury",
        category: CatalogCategory::Terrestrial,
        body_type: BodyType::TerrestrialPlanet,
        mass_earth: 0.0553,
        radius_km: 2439.7,
        temp_k: 440.0,
        default_orbit_au: 0.39,
        ocean_frac: 0.0,
        metal_frac: 0.70,
        silicate_frac: 0.30,
        ice_frac: 0.0,
        gas_frac: 0.0,
        tagline: "Iron-rich innermost rocky world",
    },
    CatalogObjectSpec {
        id: "venus",
        name: "Venus",
        category: CatalogCategory::Terrestrial,
        body_type: BodyType::TerrestrialPlanet,
        mass_earth: 0.815,
        radius_km: 6051.8,
        temp_k: 737.0,
        default_orbit_au: 0.72,
        ocean_frac: 0.0,
        metal_frac: 0.30,
        silicate_frac: 0.68,
        ice_frac: 0.0,
        gas_frac: 0.02,
        tagline: "Supercritical CO2 greenhouse twin",
    },
    CatalogObjectSpec {
        id: "earth",
        name: "Earth",
        category: CatalogCategory::Terrestrial,
        body_type: BodyType::TerrestrialPlanet,
        mass_earth: 1.0,
        radius_km: 6371.0,
        temp_k: 288.0,
        default_orbit_au: 1.00,
        ocean_frac: 0.71,
        metal_frac: 0.32,
        silicate_frac: 0.66,
        ice_frac: 0.01,
        gas_frac: 0.01,
        tagline: "Temperate ocean biosphere reference",
    },
    CatalogObjectSpec {
        id: "mars",
        name: "Mars",
        category: CatalogCategory::Terrestrial,
        body_type: BodyType::TerrestrialPlanet,
        mass_earth: 0.107,
        radius_km: 3389.5,
        temp_k: 210.0,
        default_orbit_au: 1.52,
        ocean_frac: 0.0,
        metal_frac: 0.25,
        silicate_frac: 0.73,
        ice_frac: 0.02,
        gas_frac: 0.0,
        tagline: "Arid iron-oxide desert world",
    },
    // Moons & Dwarfs
    CatalogObjectSpec {
        id: "moon",
        name: "The Moon",
        category: CatalogCategory::MoonsAndDwarfs,
        body_type: BodyType::Moon,
        mass_earth: 0.0123,
        radius_km: 1737.4,
        temp_k: 250.0,
        default_orbit_au: 1.02,
        ocean_frac: 0.0,
        metal_frac: 0.05,
        silicate_frac: 0.95,
        ice_frac: 0.0,
        gas_frac: 0.0,
        tagline: "Earth's tidally locked silicate satellite",
    },
    CatalogObjectSpec {
        id: "ceres",
        name: "Ceres",
        category: CatalogCategory::MoonsAndDwarfs,
        body_type: BodyType::TerrestrialPlanet,
        mass_earth: 0.000_157,
        radius_km: 469.7,
        temp_k: 168.0,
        default_orbit_au: 2.77,
        ocean_frac: 0.0,
        metal_frac: 0.05,
        silicate_frac: 0.68,
        ice_frac: 0.27,
        gas_frac: 0.0,
        tagline: "Main-belt icy dwarf planet",
    },
    CatalogObjectSpec {
        id: "io",
        name: "Io",
        category: CatalogCategory::MoonsAndDwarfs,
        body_type: BodyType::Moon,
        mass_earth: 0.015,
        radius_km: 1821.6,
        temp_k: 130.0,
        default_orbit_au: 5.10,
        ocean_frac: 0.0,
        metal_frac: 0.20,
        silicate_frac: 0.80,
        ice_frac: 0.0,
        gas_frac: 0.0,
        tagline: "Tidally heated volcanic moon",
    },
    CatalogObjectSpec {
        id: "europa",
        name: "Europa",
        category: CatalogCategory::MoonsAndDwarfs,
        body_type: BodyType::Moon,
        mass_earth: 0.008,
        radius_km: 1560.8,
        temp_k: 102.0,
        default_orbit_au: 5.15,
        ocean_frac: 0.0,
        metal_frac: 0.10,
        silicate_frac: 0.75,
        ice_frac: 0.15,
        gas_frac: 0.0,
        tagline: "Subsurface-ocean icy moon",
    },
    CatalogObjectSpec {
        id: "ganymede",
        name: "Ganymede",
        category: CatalogCategory::MoonsAndDwarfs,
        body_type: BodyType::Moon,
        mass_earth: 0.0248,
        radius_km: 2634.1,
        temp_k: 110.0,
        default_orbit_au: 5.25,
        ocean_frac: 0.0,
        metal_frac: 0.12,
        silicate_frac: 0.48,
        ice_frac: 0.40,
        gas_frac: 0.0,
        tagline: "Largest moon with intrinsic dynamo",
    },
    CatalogObjectSpec {
        id: "titan",
        name: "Titan",
        category: CatalogCategory::MoonsAndDwarfs,
        body_type: BodyType::Moon,
        mass_earth: 0.0225,
        radius_km: 2574.7,
        temp_k: 94.0,
        default_orbit_au: 9.50,
        ocean_frac: 0.0,
        metal_frac: 0.08,
        silicate_frac: 0.45,
        ice_frac: 0.45,
        gas_frac: 0.02,
        tagline: "Dense N2 haze & liquid methane seas",
    },
    CatalogObjectSpec {
        id: "enceladus",
        name: "Enceladus",
        category: CatalogCategory::MoonsAndDwarfs,
        body_type: BodyType::Moon,
        mass_earth: 0.000_018,
        radius_km: 252.1,
        temp_k: 75.0,
        default_orbit_au: 9.55,
        ocean_frac: 0.0,
        metal_frac: 0.05,
        silicate_frac: 0.55,
        ice_frac: 0.40,
        gas_frac: 0.0,
        tagline: "Cryovolcanic south-polar geyser moon",
    },
    CatalogObjectSpec {
        id: "triton",
        name: "Triton",
        category: CatalogCategory::MoonsAndDwarfs,
        body_type: BodyType::Moon,
        mass_earth: 0.00359,
        radius_km: 1353.4,
        temp_k: 38.0,
        default_orbit_au: 30.1,
        ocean_frac: 0.0,
        metal_frac: 0.08,
        silicate_frac: 0.62,
        ice_frac: 0.30,
        gas_frac: 0.0,
        tagline: "Captured retrograde Kuiper moon",
    },
    CatalogObjectSpec {
        id: "pluto",
        name: "Pluto",
        category: CatalogCategory::MoonsAndDwarfs,
        body_type: BodyType::TerrestrialPlanet,
        mass_earth: 0.00218,
        radius_km: 1188.3,
        temp_k: 44.0,
        default_orbit_au: 39.5,
        ocean_frac: 0.0,
        metal_frac: 0.05,
        silicate_frac: 0.65,
        ice_frac: 0.30,
        gas_frac: 0.0,
        tagline: "Nitrogen-glacier Kuiper dwarf",
    },
    // Giants
    CatalogObjectSpec {
        id: "jupiter",
        name: "Jupiter",
        category: CatalogCategory::Giants,
        body_type: BodyType::GasGiant,
        mass_earth: 317.8,
        radius_km: 69911.0,
        temp_k: 165.0,
        default_orbit_au: 5.20,
        ocean_frac: 0.0,
        metal_frac: 0.02,
        silicate_frac: 0.04,
        ice_frac: 0.04,
        gas_frac: 0.90,
        tagline: "Solar System's dominant gas giant",
    },
    CatalogObjectSpec {
        id: "saturn",
        name: "Saturn",
        category: CatalogCategory::Giants,
        body_type: BodyType::GasGiant,
        mass_earth: 95.16,
        radius_km: 58232.0,
        temp_k: 134.0,
        default_orbit_au: 9.58,
        ocean_frac: 0.0,
        metal_frac: 0.03,
        silicate_frac: 0.06,
        ice_frac: 0.06,
        gas_frac: 0.85,
        tagline: "Low-density ringed gas giant",
    },
    CatalogObjectSpec {
        id: "uranus",
        name: "Uranus",
        category: CatalogCategory::Giants,
        body_type: BodyType::IceGiant,
        mass_earth: 14.54,
        radius_km: 25362.0,
        temp_k: 76.0,
        default_orbit_au: 19.2,
        ocean_frac: 0.0,
        metal_frac: 0.04,
        silicate_frac: 0.16,
        ice_frac: 0.60,
        gas_frac: 0.20,
        tagline: "98°-tilted methane ice giant",
    },
    CatalogObjectSpec {
        id: "neptune",
        name: "Neptune",
        category: CatalogCategory::Giants,
        body_type: BodyType::IceGiant,
        mass_earth: 17.15,
        radius_km: 24622.0,
        temp_k: 72.0,
        default_orbit_au: 30.05,
        ocean_frac: 0.0,
        metal_frac: 0.05,
        silicate_frac: 0.18,
        ice_frac: 0.57,
        gas_frac: 0.20,
        tagline: "Supersonic-wind outer ice giant",
    },
    // Exoplanets
    CatalogObjectSpec {
        id: "proxima_b",
        name: "Proxima Centauri b",
        category: CatalogCategory::Exoplanets,
        body_type: BodyType::TerrestrialPlanet,
        mass_earth: 1.07,
        radius_km: 6800.0,
        temp_k: 265.0,
        default_orbit_au: 0.85,
        ocean_frac: 0.45,
        metal_frac: 0.30,
        silicate_frac: 0.68,
        ice_frac: 0.01,
        gas_frac: 0.01,
        tagline: "Nearest known habitable-zone exoplanet",
    },
    CatalogObjectSpec {
        id: "trappist_1e",
        name: "TRAPPIST-1e",
        category: CatalogCategory::Exoplanets,
        body_type: BodyType::TerrestrialPlanet,
        mass_earth: 0.692,
        radius_km: 5861.0,
        temp_k: 280.0,
        default_orbit_au: 0.95,
        ocean_frac: 0.62,
        metal_frac: 0.35,
        silicate_frac: 0.64,
        ice_frac: 0.01,
        gas_frac: 0.0,
        tagline: "Iron-rich temperate ocean candidate",
    },
    CatalogObjectSpec {
        id: "kepler_186f",
        name: "Kepler-186f",
        category: CatalogCategory::Exoplanets,
        body_type: BodyType::TerrestrialPlanet,
        mass_earth: 1.44,
        radius_km: 7454.0,
        temp_k: 255.0,
        default_orbit_au: 1.25,
        ocean_frac: 0.40,
        metal_frac: 0.28,
        silicate_frac: 0.68,
        ice_frac: 0.04,
        gas_frac: 0.0,
        tagline: "First Earth-sized HZ exoplanet",
    },
    CatalogObjectSpec {
        id: "55_cancri_e",
        name: "55 Cancri e",
        category: CatalogCategory::Exoplanets,
        body_type: BodyType::TerrestrialPlanet,
        mass_earth: 7.99,
        radius_km: 11945.0,
        temp_k: 2400.0,
        default_orbit_au: 0.12,
        ocean_frac: 0.0,
        metal_frac: 0.30,
        silicate_frac: 0.70,
        ice_frac: 0.0,
        gas_frac: 0.0,
        tagline: "Ultra-short-period lava super-Earth",
    },
    CatalogObjectSpec {
        id: "hd_189733b",
        name: "HD 189733b",
        category: CatalogCategory::Exoplanets,
        body_type: BodyType::GasGiant,
        mass_earth: 363.0,
        radius_km: 81000.0,
        temp_k: 1200.0,
        default_orbit_au: 0.15,
        ocean_frac: 0.0,
        metal_frac: 0.02,
        silicate_frac: 0.04,
        ice_frac: 0.02,
        gas_frac: 0.92,
        tagline: "Cobalt-blue silicate-rain Hot Jupiter",
    },
    CatalogObjectSpec {
        id: "wasp_12b",
        name: "WASP-12b",
        category: CatalogCategory::Exoplanets,
        body_type: BodyType::GasGiant,
        mass_earth: 467.0,
        radius_km: 135_000.0,
        temp_k: 2580.0,
        default_orbit_au: 0.10,
        ocean_frac: 0.0,
        metal_frac: 0.01,
        silicate_frac: 0.03,
        ice_frac: 0.0,
        gas_frac: 0.96,
        tagline: "Tidally inflated egg-shaped Hot Jupiter",
    },
    // Stars & Remnants
    CatalogObjectSpec {
        id: "proxima_cen",
        name: "Proxima Centauri",
        category: CatalogCategory::StarsAndRemnants,
        body_type: BodyType::MainSequenceStar,
        mass_earth: 40_600.0,
        radius_km: 107_280.0,
        temp_k: 3042.0,
        default_orbit_au: 22.0,
        ocean_frac: 0.0,
        metal_frac: 0.01,
        silicate_frac: 0.01,
        ice_frac: 0.0,
        gas_frac: 0.98,
        tagline: "0.12 M☉ M5.5V red dwarf star",
    },
    CatalogObjectSpec {
        id: "sun",
        name: "The Sun",
        category: CatalogCategory::StarsAndRemnants,
        body_type: BodyType::MainSequenceStar,
        mass_earth: 332_946.0,
        radius_km: 696_340.0,
        temp_k: 5778.0,
        default_orbit_au: 30.0,
        ocean_frac: 0.0,
        metal_frac: 0.01,
        silicate_frac: 0.01,
        ice_frac: 0.0,
        gas_frac: 0.98,
        tagline: "1.00 M☉ G2V main-sequence star",
    },
    CatalogObjectSpec {
        id: "sirius_a",
        name: "Sirius A",
        category: CatalogCategory::StarsAndRemnants,
        body_type: BodyType::MainSequenceStar,
        mass_earth: 686_000.0,
        radius_km: 1_190_000.0,
        temp_k: 9940.0,
        default_orbit_au: 38.0,
        ocean_frac: 0.0,
        metal_frac: 0.01,
        silicate_frac: 0.01,
        ice_frac: 0.0,
        gas_frac: 0.98,
        tagline: "2.06 M☉ A1V brightest night star",
    },
    CatalogObjectSpec {
        id: "betelgeuse",
        name: "Betelgeuse",
        category: CatalogCategory::StarsAndRemnants,
        body_type: BodyType::RedGiant,
        mass_earth: 5_500_000.0,
        radius_km: 530_000_000.0,
        temp_k: 3600.0,
        default_orbit_au: 80.0,
        ocean_frac: 0.0,
        metal_frac: 0.01,
        silicate_frac: 0.01,
        ice_frac: 0.0,
        gas_frac: 0.98,
        tagline: "16.5 M☉ red supergiant (764 R☉)",
    },
    CatalogObjectSpec {
        id: "crab_pulsar",
        name: "Crab Pulsar",
        category: CatalogCategory::StarsAndRemnants,
        body_type: BodyType::Pulsar,
        mass_earth: 466_000.0,
        radius_km: 10.5,
        temp_k: 1_600_000.0,
        default_orbit_au: 25.0,
        ocean_frac: 0.0,
        metal_frac: 1.0,
        silicate_frac: 0.0,
        ice_frac: 0.0,
        gas_frac: 0.0,
        tagline: "1.4 M☉ 33 ms spinning neutron star",
    },
];

/// Looks up a catalog object by its stable slug `id`.
#[must_use]
pub fn find_catalog_object(id: &str) -> Option<&'static CatalogObjectSpec> {
    REAL_WORLD_CATALOG.iter().find(|o| o.id == id)
}

/// Returns all catalog entries in a given [`CatalogCategory`].
#[must_use]
pub fn catalog_objects_in_category(cat: CatalogCategory) -> Vec<&'static CatalogObjectSpec> {
    REAL_WORLD_CATALOG
        .iter()
        .filter(|o| o.category == cat)
        .collect()
}

/// One row of a side-by-side 1:1 scale comparison chart.
#[derive(Debug, Clone, PartialEq)]
pub struct ScaleComparisonRow {
    pub name: String,
    pub radius_km: f64,
    pub radius_ratio_to_max: f64,
    pub radius_earth: f64,
    pub mass_earth: f64,
    pub gravity_g: f64,
    pub escape_v_km_s: f64,
}

/// Computes exact 1:1 relative diameter & physical comparison rows for selected catalog objects.
#[must_use]
pub fn compute_scale_comparison(ids: &[&str]) -> Vec<ScaleComparisonRow> {
    let specs: Vec<&CatalogObjectSpec> = ids
        .iter()
        .filter_map(|id| find_catalog_object(id))
        .collect();
    let max_r = specs.iter().map(|s| s.radius_km).fold(1.0_f64, f64::max);

    specs
        .into_iter()
        .map(|s| ScaleComparisonRow {
            name: s.name.to_string(),
            radius_km: s.radius_km,
            radius_ratio_to_max: (s.radius_km / max_r).clamp(0.0, 1.0),
            radius_earth: s.radius_km / 6371.0,
            mass_earth: s.mass_earth,
            gravity_g: s.surface_gravity_g(),
            escape_v_km_s: s.escape_velocity_km_s(),
        })
        .collect()
}

/// Placement mode when spawning a real-world catalog body into the live simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CatalogSpawnMode {
    #[default]
    OrbitStar,
    OrbitSelectedAsMoon,
    CollideWithSelected,
}

impl CatalogSpawnMode {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OrbitStar => "Orbit Star",
            Self::OrbitSelectedAsMoon => "Orbit Selected as Moon",
            Self::CollideWithSelected => "Collide with Selected",
        }
    }

    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::OrbitStar => Self::OrbitSelectedAsMoon,
            Self::OrbitSelectedAsMoon => Self::CollideWithSelected,
            Self::CollideWithSelected => Self::OrbitStar,
        }
    }
}

/// Request event to drop a real-world catalog object into the active system.
#[derive(Message, Debug, Clone)]
pub struct SpawnCatalogObjectEvent {
    pub object_id: String,
    pub orbit_au: Option<f64>,
    pub spawn_mode: CatalogSpawnMode,
}

type SpawnTargetRef<'a> = (
    Entity,
    (
        &'a CelestialBody,
        &'a SimPosition,
        &'a SimVelocity,
        &'a Mass,
        &'a Radius,
    ),
);

fn resolve_catalog_spawn_kinematics(
    spec: &CatalogObjectSpec,
    ev: &SpawnCatalogObjectEvent,
    angle: f64,
    star_pos: DVec3,
    star_vel: DVec3,
    star_mass: f64,
    selected_target: Option<SpawnTargetRef<'_>>,
) -> (DVec3, DVec3, Option<SatelliteOf>, String) {
    match (ev.spawn_mode, selected_target) {
        (
            CatalogSpawnMode::OrbitSelectedAsMoon,
            Some((host_ent, (host_body, h_pos, h_vel, h_mass, h_rad))),
        ) if !host_body.body_type.is_star_or_remnant() => {
            let moon_a = (h_rad.0 * 14.0).clamp(0.0012, 0.08);
            let mu = G_ASTRO * (h_mass.0.max(1e-9) + spec.mass_solar());
            let v_circ = (mu / moon_a).sqrt();
            let rel_p = DVec3::new(moon_a * angle.cos(), 0.0, moon_a * angle.sin());
            let rel_v = DVec3::new(-v_circ * angle.sin(), 0.0, v_circ * angle.cos());
            let period_yr = (std::f64::consts::TAU * (moon_a.powi(3) / mu).sqrt()).max(1e-4);
            (
                h_pos.0 + rel_p,
                h_vel.0 + rel_v,
                Some(SatelliteOf {
                    parent: host_ent,
                    semi_major_axis_au: moon_a,
                    orbital_period_years: period_yr,
                    true_anomaly: angle,
                }),
                format!("in moon orbit around {}", host_body.name),
            )
        }
        (
            CatalogSpawnMode::CollideWithSelected,
            Some((_, (t_body, t_pos, t_vel, t_mass, t_rad))),
        ) => {
            let standoff = ((t_rad.0 + spec.radius_au()) * 16.0).clamp(0.005, 0.08);
            let dir = DVec3::new(angle.cos(), 0.08, angle.sin()).normalize();
            let v_esc =
                (2.0 * G_ASTRO * (t_mass.0 + spec.mass_solar()).max(1e-9) / standoff).sqrt();
            let v_imp = (v_esc * 2.2).clamp(1.2, 12.0);
            (
                t_pos.0 + dir * standoff,
                t_vel.0 - dir * v_imp,
                None,
                format!("on collision course with {}", t_body.name),
            )
        }
        _ => {
            let a = ev
                .orbit_au
                .unwrap_or(spec.default_orbit_au)
                .clamp(0.05, 120.0);
            let v_circ = (G_ASTRO * (star_mass + spec.mass_solar()) / a).sqrt();
            let rel_p = DVec3::new(a * angle.cos(), 0.0, a * angle.sin());
            let rel_v = DVec3::new(-v_circ * angle.sin(), 0.0, v_circ * angle.cos());
            (
                star_pos + rel_p,
                star_vel + rel_v,
                None,
                format!("at {a:.2} AU"),
            )
        }
    }
}

fn initial_catalog_stellar_phase(
    body_type: BodyType,
) -> crate::simulation::components::StellarEvolutionPhase {
    match body_type {
        BodyType::RedGiant => crate::simulation::components::StellarEvolutionPhase::RedGiantBranch,
        BodyType::RedSupergiant | BodyType::BlueSupergiant => {
            crate::simulation::components::StellarEvolutionPhase::RedSupergiantBranch
        }
        BodyType::WhiteDwarf => crate::simulation::components::StellarEvolutionPhase::WhiteDwarf,
        BodyType::BlackHole => {
            crate::simulation::components::StellarEvolutionPhase::BlackHoleRemnant
        }
        BodyType::NeutronStar | BodyType::Pulsar => {
            crate::simulation::components::StellarEvolutionPhase::NeutronStarPulsar
        }
        BodyType::Magnetar => crate::simulation::components::StellarEvolutionPhase::MagnetarRemnant,
        _ => crate::simulation::components::StellarEvolutionPhase::MainSequence,
    }
}

/// Spawns requested real-world catalog bodies into heliocentric orbit, moon orbit around the
/// selected world, or on a direct collision trajectory toward the selected world.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Spawns catalog worlds in star-orbit, moon-orbit, or collision mode relative to host/target"
)]
pub fn handle_spawn_catalog_object_events_system(
    mut commands: Commands,
    mut events: MessageReader<SpawnCatalogObjectEvent>,
    mut player_state: Option<ResMut<PlayerInteractionState>>,
    mut toast: Option<ResMut<NotificationToast>>,
    mut spawn_counter: Local<u32>,
    stars: Query<(&SimPosition, &SimVelocity, &Mass), With<CentralStar>>,
    targets: Query<(&CelestialBody, &SimPosition, &SimVelocity, &Mass, &Radius)>,
) {
    let (star_pos, star_vel, star_mass) = stars
        .iter()
        .next()
        .map_or((DVec3::ZERO, DVec3::ZERO, 1.0), |(p, v, m)| {
            (p.0, v.0, m.0.max(0.05))
        });

    for ev in events.read() {
        let Some(spec) = find_catalog_object(&ev.object_id) else {
            continue;
        };
        let angle = (spec.radius_km * 0.013 + f64::from(*spawn_counter) * 2.399_963_229_728_653)
            .rem_euclid(std::f64::consts::TAU);
        *spawn_counter = spawn_counter.wrapping_add(1);

        let selected_ent = player_state.as_deref().and_then(|ps| ps.selected_entity);
        let selected_target = selected_ent.and_then(|e| targets.get(e).ok().map(|t| (e, t)));

        let (spawn_pos, spawn_vel, opt_sat, summary) = resolve_catalog_spawn_kinematics(
            spec,
            ev,
            angle,
            star_pos,
            star_vel,
            star_mass,
            selected_target,
        );

        let comp = Composition {
            metal_frac: f64::from(spec.metal_frac),
            silicate_frac: f64::from(spec.silicate_frac),
            ice_frac: f64::from(spec.ice_frac),
            organics_frac: 0.0,
            gas_frac: f64::from(spec.gas_frac),
        };
        let mut cmd = commands.spawn((
            CelestialBody {
                name: spec.name.to_string(),
                body_type: spec.body_type,
            },
            SimPosition(spawn_pos),
            SimVelocity(spawn_vel),
            SimAcceleration::default(),
            Mass(spec.mass_solar()),
            Radius(spec.radius_au()),
            Temperature(spec.temp_k),
            comp,
            SpinState::default(),
        ));
        if let Some(sat) = opt_sat {
            cmd.insert(sat);
        }

        if spec.body_type.is_star_or_remnant() {
            let initial_phase = initial_catalog_stellar_phase(spec.body_type);
            cmd.insert((
                Luminosity(spec.mass_solar().powf(3.5).clamp(0.001, 1.0e5)),
                IgnitionState {
                    is_ignited: true,
                    ..Default::default()
                },
                StellarEvolutionState {
                    phase: initial_phase,
                    ..Default::default()
                },
            ));
            match spec.body_type {
                BodyType::Pulsar => {
                    cmd.insert((
                        crate::simulation::neutron_stars::PulsarGlitchState::default(),
                        RelativisticJetState::pulsar(0.033),
                        ElectromagneticFieldState {
                            magnetic_field_gauss: 1.0e12,
                            rotation_period_sec: 0.033,
                            magnetic_inclination_rad: 0.35,
                            jet_length_au: 0.45,
                            synchrotron_intensity: 1.8,
                        },
                    ));
                }
                BodyType::Magnetar => {
                    cmd.insert((
                        crate::simulation::neutron_stars::MagnetarCrustStress::default(),
                        ElectromagneticFieldState {
                            magnetic_field_gauss: 1.0e15,
                            rotation_period_sec: 5.0,
                            magnetic_inclination_rad: 0.40,
                            jet_length_au: 0.35,
                            synchrotron_intensity: 2.5,
                        },
                    ));
                }
                _ => {}
            }
        } else {
            let regime = if spec.temp_k > 380.0 {
                ClimateRegime::RunawayVenusian
            } else if spec.temp_k < 250.0 {
                ClimateRegime::SnowballIceAge
            } else {
                ClimateRegime::TemperateHabitable
            };
            let mut diff = InternalDifferentiation::default();
            diff.recalculate(spec.mass_solar(), spec.radius_au(), &comp);
            cmd.insert((
                diff,
                PlanetaryClimate {
                    surface_temperature_k: spec.temp_k as f32,
                    climate_regime: regime,
                    ..Default::default()
                },
                VolatileInventory {
                    delivered_water_m_earth: f64::from(spec.ocean_frac) * 1.2,
                    ocean_coverage_frac: spec.ocean_frac,
                    atmospheric_pressure_bar: if spec.ocean_frac > 0.0 { 1.0 } else { 0.01 },
                    cometary_impact_count: 0,
                },
            ));
        }

        let spawned = cmd.id();
        if let Some(ref mut ps) = player_state {
            ps.selected_entity = Some(spawned);
        }
        if let Some(ref mut t) = toast {
            t.message = format!(
                "📚 Spawned {} ({:.0} km, {:.2} M⊕) {summary}!",
                spec.name, spec.radius_km, spec.mass_earth
            );
            t.timer = 3.5;
        }
    }
}
