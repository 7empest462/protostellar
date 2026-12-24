//! Simulation ECS components for celestial bodies in Protostellar.

use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

use crate::utils::constants::*;
use crate::utils::math::OrbitalElements;

/// Mass hierarchy classification for accretion and physics scaling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MassTier {
    /// Microscopic to meter-scale dust and pebbles (< 1e-4 Earth Masses)
    DustPebble,
    /// Kilometer-scale planetesimals (1e-4 to 0.005 Earth Masses)
    Planetesimal,
    /// Protoplanetary embryos (0.005 to 0.1 Earth Masses) - Promoted to ECS
    Embryo,
    /// Mature major planets (>= 0.1 Earth Masses) - Full N-body gravity
    MajorPlanet,
}

impl MassTier {
    pub fn from_mass(mass_solar: f64) -> Self {
        let m_earth = mass_solar / EARTH_MASS_SOLAR;
        if m_earth >= 0.1 {
            MassTier::MajorPlanet
        } else if m_earth >= 0.005 {
            MassTier::Embryo
        } else if m_earth >= 1e-4 {
            MassTier::Planetesimal
        } else {
            MassTier::DustPebble
        }
    }
}

/// Marker and classification component for all astronomical bodies.
#[derive(Component, Debug, Clone, Serialize, Deserialize)]
pub struct CelestialBody {
    pub body_type: BodyType,
    pub name: String,
}

/// Marker for player-spawned Builder / Slingshot bodies that collide only on true physical
/// surface contact (`r1 + r2`), never inflated overview visual radii or Hill-sphere accretion vacuums.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct PhysicalCollisionBody;

/// Astrophysical classification of a body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BodyType {
    /// Microscopic to millimeter dust grains (aggregated in super-particles)
    DustGrain,
    /// Kilometer-scale rocky/icy bodies
    Planetesimal,
    /// Moon- to Mars-scale embryo in runaway/oligarchic accretion
    Protoplanet,
    /// Cleared-orbit rocky world (Mercury, Venus, Earth, Mars type)
    TerrestrialPlanet,
    /// Massive rocky / terrestrial planet (1.5 - 10 Earth masses, e.g. Kepler-10b, 55 Cancri e)
    SuperEarth,
    /// Massive hydrogen/helium envelope world (Jupiter, Saturn type)
    GasGiant,
    /// Water/ammonia/methane mantle world (Uranus, Neptune type)
    IceGiant,
    /// Sub-stellar brown dwarf (deuterium burning only, M < 0.08 M_sun)
    BrownDwarf,
    /// Low-mass, fully convective red dwarf (M < 0.45 M_sun, M-type)
    RedDwarf,
    /// Stable orange dwarf star (K-type, 0.45 - 0.80 M_sun, ideal habitability host)
    OrangeDwarf,
    /// Sun-like yellow dwarf star (G-type, 0.80 - 1.04 M_sun)
    YellowDwarf,
    /// Bright yellow-white dwarf star (F-type, 1.04 - 1.40 M_sun)
    YellowWhiteDwarf,
    /// Dazzling white main-sequence star (A-type, 1.40 - 2.10 M_sun, Sirius/Vega type)
    WhiteMainSequence,
    /// Luminous blue-white main-sequence star (B-type, 2.10 - 16.0 M_sun)
    BlueMainSequence,
    /// Hot, massive blue giant star (B-type evolved, 8-15 M_sun)
    BlueGiant,
    /// Luminous blue supergiant star (O-type, 15-25 M_sun)
    BlueSupergiant,
    /// Expanded hydrogen-shell burning red giant
    RedGiant,
    /// Highly evolved massive red supergiant (Betelgeuse type)
    RedSupergiant,
    /// Rare, violently pulsating yellow hypergiant (Rho Cassiopeiae type)
    YellowHypergiant,
    /// Extremely luminous hypergiant star (M > 25 M_sun)
    Hypergiant,
    /// Asymptotic Giant Branch star enriched with dredged carbon soot
    CarbonStar,
    /// Eruptive massive hypergiant near Eddington limit (Eta Carinae type)
    LuminousBlueVariable,
    /// Evolved massive star shedding envelope with supersonic winds
    WolfRayet,
    /// Pristine zero-metallicity hypermassive star (Pop-III, 30 - 300 M_sun)
    PopulationIIIStar,
    /// Pre-main-sequence contracting protostellar core
    Protostar,
    /// Young pre-main-sequence star with accretion disk and flares (M < 2 M_sun)
    TTauriStar,
    /// Intermediate-mass pre-main-sequence star with circumstellar dust (2 - 8 M_sun)
    HerbigAeBeStar,
    /// Rejuvenated high-mass main-sequence star formed by stellar merger
    BlueStraggler,
    /// Hydrogen-burning ignited star
    MainSequenceStar,
    /// Degenerate carbon-oxygen Earth-sized stellar remnant (M <= 1.44 M_sun)
    WhiteDwarf,
    /// Far-future cooled degenerate diamond sphere (T < 100 K)
    BlackDwarf,
    /// Ultra-dense degenerate neutron star core (M <= 2.17 M_sun)
    NeutronStar,
    /// Rapidly spinning magnetized neutron star with relativistic beams
    Pulsar,
    /// Neutron star with extreme magnetic field (10^14 - 10^15 Gauss)
    Magnetar,
    /// Deconfined strange-quark matter star with ultra-high electric crust
    QuarkStar,
    /// Theoretical early universe star powered by dark matter (WIMP) annihilation
    DarkStar,
    /// Gravitational soliton composed of fundamental bosons (axions/scalar dark matter)
    BosonStar,
    /// Far-future degenerate sphere composed of pure Iron-56
    IronStar,
    /// Hybrid red supergiant harboring a neutron star at its core
    ThorneZytkow,
    /// Gravitational singularity with event horizon and accretion disk
    BlackHole,
    /// JWST Little Red Dot / Black Hole Star: Supermassive black hole seed encased in a dense 60 AU hydrogen cocoon
    QuasiStar,
    /// Minor rocky body
    Asteroid,
    /// Volatile-rich icy body
    Comet,
    /// Debris ring or post-disruption fragment swarm
    DebrisRing,
    /// Natural satellite or moon orbiting a parent planet
    Moon,
}

impl BodyType {
    /// Returns true if this body is an active star or degenerate stellar remnant.
    pub fn is_star_or_remnant(&self) -> bool {
        matches!(
            self,
            BodyType::Protostar
                | BodyType::TTauriStar
                | BodyType::HerbigAeBeStar
                | BodyType::MainSequenceStar
                | BodyType::BrownDwarf
                | BodyType::RedDwarf
                | BodyType::OrangeDwarf
                | BodyType::YellowDwarf
                | BodyType::YellowWhiteDwarf
                | BodyType::WhiteMainSequence
                | BodyType::BlueMainSequence
                | BodyType::BlueGiant
                | BodyType::BlueSupergiant
                | BodyType::RedGiant
                | BodyType::RedSupergiant
                | BodyType::YellowHypergiant
                | BodyType::Hypergiant
                | BodyType::CarbonStar
                | BodyType::LuminousBlueVariable
                | BodyType::WolfRayet
                | BodyType::PopulationIIIStar
                | BodyType::BlueStraggler
                | BodyType::WhiteDwarf
                | BodyType::BlackDwarf
                | BodyType::NeutronStar
                | BodyType::Pulsar
                | BodyType::Magnetar
                | BodyType::QuarkStar
                | BodyType::DarkStar
                | BodyType::BosonStar
                | BodyType::IronStar
                | BodyType::ThorneZytkow
                | BodyType::BlackHole
                | BodyType::QuasiStar
        )
    }

    /// Returns true if this body is a degenerate compact remnant.
    pub fn is_remnant(&self) -> bool {
        matches!(
            self,
            BodyType::WhiteDwarf
                | BodyType::BlackDwarf
                | BodyType::NeutronStar
                | BodyType::Pulsar
                | BodyType::Magnetar
                | BodyType::QuarkStar
                | BodyType::BosonStar
                | BodyType::IronStar
                | BodyType::BlackHole
                | BodyType::QuasiStar
        )
    }

    /// Returns true if this body is an active star (nuclear fusion or pre-main-sequence contraction).
    #[must_use]
    pub fn is_star(&self) -> bool {
        self.is_star_or_remnant() && !self.is_remnant()
    }

    /// Returns true if this body is a post-main-sequence red giant, carbon star, supergiant, or yellow hypergiant.
    #[must_use]
    pub fn is_evolved_giant(&self) -> bool {
        matches!(
            self,
            Self::RedGiant | Self::RedSupergiant | Self::YellowHypergiant | Self::CarbonStar
        )
    }

    /// Returns true if this body is a theoretical or hypothetical star.
    pub fn is_hypothetical(&self) -> bool {
        matches!(
            self,
            BodyType::QuarkStar
                | BodyType::DarkStar
                | BodyType::BosonStar
                | BodyType::IronStar
                | BodyType::ThorneZytkow
                | BodyType::BlackDwarf
        )
    }

    /// Returns true if this body is a major planet.
    pub fn is_planet(&self) -> bool {
        matches!(
            self,
            BodyType::TerrestrialPlanet
                | BodyType::SuperEarth
                | BodyType::GasGiant
                | BodyType::IceGiant
                | BodyType::Protoplanet
        )
    }
}

/// Classifies stellar mass (`>= 0.08 M_sun`) and composition into Morgan-Keenan / evolved spectral type and display label.
pub fn classify_stellar_type_and_label(
    mass_solar: f64,
    comp: &Composition,
) -> (BodyType, &'static str) {
    if mass_solar >= 500.0 {
        // Direct collapse beyond 500 M_sun into Intermediate-Mass Black Hole
        (BodyType::BlackHole, "Intermediate-Mass Black Hole")
    } else if comp.gas_frac >= 0.999 && comp.metal_frac < 0.0001 && mass_solar >= 30.0 {
        // Pristine zero-metallicity primordial gas forms Population III hypergiants
        (BodyType::PopulationIIIStar, "Pop-III Hypergiant")
    } else if mass_solar < 0.08 {
        (BodyType::BrownDwarf, "Brown Dwarf")
    } else if mass_solar < 0.45 {
        (BodyType::RedDwarf, "Red Dwarf")
    } else if mass_solar < 0.80 {
        (BodyType::OrangeDwarf, "Orange Dwarf")
    } else if mass_solar < 1.04 {
        (BodyType::YellowDwarf, "Yellow Dwarf")
    } else if mass_solar < 1.40 {
        (BodyType::YellowWhiteDwarf, "F-Type Star")
    } else if mass_solar < 2.10 {
        (BodyType::WhiteMainSequence, "A-Type White Star")
    } else if mass_solar < 8.0 {
        (BodyType::BlueGiant, "B-Type Blue Giant")
    } else if mass_solar < 25.0 {
        (BodyType::BlueSupergiant, "O-Type Blue Supergiant")
    } else {
        (BodyType::Hypergiant, "Luminous Hypergiant")
    }
}

/// Centralized hydrostatic equilibrium and mass-dependent classification function.
pub fn classify_body_by_mass_and_comp(
    mass_solar: f64,
    comp: &Composition,
    is_central_star: bool,
) -> BodyType {
    let mass_solar = if mass_solar.is_finite() {
        mass_solar.max(0.0)
    } else {
        0.0
    };
    let mass_earth = mass_solar / crate::utils::constants::EARTH_MASS_SOLAR;
    let mass_jupiter = mass_solar / crate::utils::constants::JUPITER_MASS_SOLAR;

    if is_central_star || mass_solar >= 0.08 {
        classify_stellar_type_and_label(mass_solar, comp).0
    } else {
        // Planetary / Minor body classification
        if mass_solar >= 0.0125 - 1e-7 {
            // ~13 Jupiter Masses
            BodyType::BrownDwarf
        } else if mass_jupiter >= 0.05 - 1e-6 || mass_earth >= 12.0 - 1e-5 {
            let norm = comp.normalized();
            let refractory_frac = norm.silicate_frac + norm.metal_frac + norm.organics_frac;
            // Giant Planet Regime (>= 12 Earth Masses / >= 16 M_earth):
            // 1. Ice Giant: Substantial volatile ices (ice >= 20% or ice >= gas with ice >= 15%)
            //    and gas envelope does not overwhelm the heavy mantle (gas <= 45%).
            // 2. Gas Giant: Dominant hydrogen/helium envelope (gas > 45%, or gas > 20% with ice < 20%).
            // 3. Mega-Earth / Massive Terrestrial: Dominantly rocky/metallic (refractory >= 55%, gas <= 12%, ice < 20%).
            if (norm.ice_frac >= 0.20 || (norm.ice_frac >= 0.15 && norm.ice_frac >= norm.gas_frac))
                && norm.gas_frac <= 0.45
            {
                BodyType::IceGiant
            } else if norm.gas_frac > 0.20 {
                BodyType::GasGiant
            } else if refractory_frac >= 0.55 && norm.gas_frac <= 0.12 {
                BodyType::SuperEarth // Mega-Earth / massive rocky terrestrial world
            } else if norm.gas_frac > 0.12 {
                BodyType::GasGiant
            } else {
                BodyType::SuperEarth
            }
        } else if mass_earth >= 1.75 - 1e-5 {
            let norm = comp.normalized();
            let refractory_frac = norm.silicate_frac + norm.metal_frac + norm.organics_frac;
            // Physical & Material Limits for Super-Earth Classification:
            // 1. Gas Envelope Limit: True Super-Earths have solid rocky/iron surfaces with only a thin
            //    secondary atmosphere (gas <= 0.08, or <= 8% by mass). If gas > 0.15, it is a Gas Dwarf / Mini-Neptune.
            // 2. Refractory Limit: Must be dominantly rock and iron core (silicates + metal + organics >= 0.55).
            // 3. Volatile Ice Limit: If ice >= 0.25, it is a volatile-rich Water World / Sub-Neptune (Ice Giant).
            // 4. Bulk Density Limit: Must have high rocky/metallic density (rho >= 0.80 * DENSITY_ROCK_ASTRO, ~2640 kg/m^3).
            if norm.gas_frac > 0.15 {
                BodyType::GasGiant // Gas Dwarf / Mini-Neptune
            } else if norm.ice_frac >= 0.25 || (norm.gas_frac > 0.08 && norm.ice_frac > 0.15) {
                BodyType::IceGiant // Sub-Neptune / Water World (MUST have hefty ice!)
            } else if norm.gas_frac <= 0.08
                && refractory_frac >= 0.55
                && norm.average_density() >= 0.80 * crate::utils::constants::DENSITY_ROCK_ASTRO
            {
                BodyType::SuperEarth // True Rocky Super-Earth!
            } else if norm.gas_frac > 0.08 {
                BodyType::GasGiant // Thick volatile envelope
            } else {
                BodyType::TerrestrialPlanet
            }
        } else if mass_earth >= 0.40 - 1e-5 {
            let norm = comp.normalized();
            if norm.gas_frac > 0.20 {
                BodyType::GasGiant
            } else if norm.ice_frac >= 0.25 {
                BodyType::IceGiant
            } else {
                BodyType::TerrestrialPlanet
            }
        } else if mass_earth >= 0.02 - 1e-5 {
            BodyType::Protoplanet
        } else if mass_earth >= 0.001 - 1e-6 {
            BodyType::Planetesimal
        } else if comp.ice_frac > 0.35 {
            BodyType::Comet
        } else {
            BodyType::Asteroid
        }
    }
}

/// Computes the physical hydrostatic equilibrium radius (in AU) for a planetary or sub-stellar
/// body from its mass, classification, and bulk composition.
///
/// - **Gas Giants & Brown Dwarfs**: Degenerate H/He equation-of-state scaling
///   ($R \approx R_J (M/M_J)^{0.08}$, clamped to $0.73\text{–}1.78\,R_J$) instead of
///   uncompressed nebular gas density ($66\text{ kg/m}^3$), preventing $2.7\times\text{–}3.7\times$
///   radius bloating during mergers or pebble/swarm accretion.
/// - **Ice Giants**: Uses compressed high-pressure envelope density ($\rho_{\text{gas}} = 1400\text{ kg/m}^3$,
///   $\sim 100\text{ GPa}$ interior), floored at $1.5\,R_\oplus$.
/// - **Rocky / Icy / Terrestrial / Minor Worlds**: Harmonic zero-pressure bulk density mixing.
#[must_use]
pub fn compute_planetary_equilibrium_radius_au(
    mass_solar: f64,
    body_type: BodyType,
    comp: &Composition,
    min_radius_au: f64,
) -> f64 {
    let safe_mass = mass_solar.max(1e-18);
    if body_type == BodyType::BlackHole {
        return (1.974e-8 * safe_mass).max(1e-7);
    }
    if safe_mass >= 0.08 && body_type.is_star_or_remnant() {
        return (0.00465 * safe_mass.powf(0.8)).clamp(0.003, 10.0);
    }
    match body_type {
        BodyType::GasGiant | BodyType::BrownDwarf => {
            (0.000_477 * (safe_mass / 0.000_954).max(0.05).powf(0.08)).clamp(0.00035, 0.00085)
        }
        BodyType::IceGiant => {
            let norm = comp.normalized();
            // Compressed H/He envelope under ~100 GPa interior pressure (rho ~ 1400 kg/m^3)
            let rho_gas_ig = DENSITY_ORGANICS_ASTRO;
            let inv_rho = norm.metal_frac / DENSITY_IRON_ASTRO
                + norm.silicate_frac / DENSITY_ROCK_ASTRO
                + norm.ice_frac / DENSITY_ICE_ASTRO
                + norm.organics_frac / DENSITY_ORGANICS_ASTRO
                + norm.gas_frac / rho_gas_ig;
            let density = if inv_rho > 1e-12 {
                1.0 / inv_rho
            } else {
                DENSITY_ICE_ASTRO
            };
            ((3.0 * safe_mass / density) / (4.0 * PI))
                .cbrt()
                .max(EARTH_RADIUS_AU * 1.5)
                .max(min_radius_au)
        }
        _ => {
            let density = comp.average_density().max(1e-30);
            ((3.0 * safe_mass / density) / (4.0 * PI))
                .cbrt()
                .max(min_radius_au)
        }
    }
}

/// Identifies a natural moon / satellite orbiting a parent celestial body.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SatelliteOf {
    /// Entity of the parent world (e.g. Earth, Jupiter, Protoplanet)
    pub parent: Entity,
    /// Semi-major axis in AU relative to parent body
    pub semi_major_axis_au: f64,
    /// Orbital period in years around parent body
    pub orbital_period_years: f64,
    /// Current true anomaly / orbital angle in radians
    pub true_anomaly: f64,
}

/// Mass of the body in Solar Masses ($M_\odot$).
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Deref, DerefMut)]
pub struct Mass(pub f64);

/// Simulation position in Astronomical Units ($\text{AU}$) (Double Precision).
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Deref, DerefMut)]
pub struct SimPosition(pub DVec3);

/// Simulation velocity in $\text{AU / yr}$ (Double Precision).
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Deref, DerefMut)]
pub struct SimVelocity(pub DVec3);

/// Gravitational acceleration in $\text{AU / yr}^2$ (Double Precision).
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Deref, DerefMut)]
pub struct SimAcceleration(pub DVec3);

impl Default for SimAcceleration {
    fn default() -> Self {
        Self(DVec3::ZERO)
    }
}

/// Physical radius of the body in $\text{AU}$.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Deref, DerefMut)]
pub struct Radius(pub f64);

/// Surface temperature of the body in Kelvin ($\text{K}$).
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Deref, DerefMut)]
pub struct Temperature(pub f64);

/// Bolometric luminosity of the body in Solar Luminosities ($L_\odot$).
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Deref, DerefMut)]
pub struct Luminosity(pub f64);

impl Default for Luminosity {
    fn default() -> Self {
        Self(0.0)
    }
}

/// Spin and orbital angular momentum vector in $M_\odot \cdot \text{AU}^2 / \text{yr}$.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Deref, DerefMut)]
pub struct AngularMomentum(pub DVec3);

impl Default for AngularMomentum {
    fn default() -> Self {
        Self(DVec3::ZERO)
    }
}

/// Planetary rotation period, spin vector, and axial tilt.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpinState {
    /// Spin angular momentum vector $\vec{S}$ in $M_\odot \cdot \text{AU}^2 / \text{yr}$.
    pub spin_vector: DVec3,
    /// Rotation period in Earth hours (day length).
    pub rotation_period_hours: f64,
    /// Axial tilt (obliquity) relative to orbital plane in degrees.
    pub axial_tilt_degrees: f64,
}

impl Default for SpinState {
    fn default() -> Self {
        Self {
            spin_vector: DVec3::new(0.0, 1e-12, 0.0),
            rotation_period_hours: 24.0,
            axial_tilt_degrees: 5.0,
        }
    }
}

impl SpinState {
    /// Recalculates day length and obliquity from spin angular momentum, mass, and radius.
    pub fn update_from_spin(&mut self, spin_vec: DVec3, mass_solar: f64, radius_au: f64) {
        if !spin_vec.is_finite() || !mass_solar.is_finite() || !radius_au.is_finite() {
            self.spin_vector = DVec3::new(0.0, 1e-12, 0.0);
            self.rotation_period_hours = 24.0;
            self.axial_tilt_degrees = 0.0;
            return;
        }
        self.spin_vector = spin_vec;
        let spin_mag = spin_vec.length();

        if spin_mag > 1e-20 && mass_solar > 1e-12 && radius_au > 1e-10 {
            // Moment of Inertia I = 0.33 * M * R^2 (differentiated planetary interior)
            let i_moment = 0.33 * mass_solar * radius_au * radius_au;
            let omega_rad_yr = spin_mag / i_moment;

            // Convert rad/yr to hours/rotation (unified clamp with set_period_and_tilt)
            let period_yr = (2.0 * PI) / omega_rad_yr.max(1e-10);
            let period_hours = period_yr * YEAR_SECONDS / 3600.0;
            self.rotation_period_hours = period_hours.clamp(1e-7, 50000.0);

            // Axial tilt relative to disk normal (Y-axis)
            let cos_theta = (spin_vec.y / spin_mag).clamp(-1.0, 1.0);
            self.axial_tilt_degrees = cos_theta.acos().to_degrees();
        } else {
            self.rotation_period_hours = 24.0;
            self.axial_tilt_degrees = 0.0;
        }
    }

    /// Sets rotation period (hours) and axial tilt (degrees) while synchronizing `spin_vector`
    /// with the body's moment of inertia so subsequent updates preserve the period,
    /// retrograde spin sign (`period_hours < 0.0`), and existing spin-axis azimuth.
    pub fn set_period_and_tilt(
        &mut self,
        period_hours: f64,
        tilt_degrees: f64,
        mass_solar: f64,
        radius_au: f64,
    ) {
        let is_retro = period_hours.is_finite() && period_hours < 0.0;
        let safe_period = Some(period_hours)
            .filter(|v| v.is_finite())
            .map_or(24.0, |v| v.abs().clamp(1e-7, 50000.0));
        let raw_tilt = Some(tilt_degrees)
            .filter(|v| v.is_finite())
            .map_or(0.0, |v| v.clamp(0.0, 180.0));
        self.rotation_period_hours = safe_period;
        self.axial_tilt_degrees = if is_retro && raw_tilt < 90.0 {
            (180.0 - raw_tilt).clamp(90.0, 180.0)
        } else {
            raw_tilt
        };
        let safe_mass = Some(mass_solar)
            .filter(|v| v.is_finite())
            .map_or(1e-12, |v| v.max(1e-12));
        let safe_radius = Some(radius_au)
            .filter(|v| v.is_finite())
            .map_or(1e-10, |v| v.max(1e-10));
        let period_yr = (self.rotation_period_hours * (3600.0 / YEAR_SECONDS)).max(1e-12);
        let omega_rad_yr = (2.0 * PI) / period_yr;
        let i_moment = 0.33 * safe_mass * safe_radius.powi(2);
        let tilt_rad = self.axial_tilt_degrees.to_radians();
        let horiz_sq =
            self.spin_vector.x * self.spin_vector.x + self.spin_vector.z * self.spin_vector.z;
        let (az_cos, az_sin) = if horiz_sq > 1e-24 {
            let h_len = horiz_sq.sqrt();
            (self.spin_vector.x / h_len, self.spin_vector.z / h_len)
        } else {
            (1.0, 0.0)
        };
        let spin_dir = DVec3::new(
            tilt_rad.sin() * az_cos,
            tilt_rad.cos(),
            tilt_rad.sin() * az_sin,
        );
        self.spin_vector = (i_moment * omega_rad_yr) * spin_dir;
    }
}

/// State tracking the internal dynamics of a JWST Little Red Dot / Black Hole Star (Quasi-Star).
#[derive(Component, Debug, Clone, Serialize, Deserialize)]
pub struct BlackHoleStarState {
    /// Mass of the central supermassive black hole seed in $M_\odot$ (~100,000 M_sun).
    pub black_hole_mass_solar: f64,
    /// Mass of the surrounding pristine hydrogen gas cocoon in $M_\odot$ (~50,000 M_sun).
    pub cocoon_mass_solar: f64,
    /// Radius of the outer hydrogen photosphere in AU (~60 AU).
    pub cocoon_radius_au: f64,
    /// Current accretion rate onto the central black hole relative to the Eddington limit ($L / L_{\text{Edd}}$).
    pub eddington_ratio: f64,
    /// Progress of radiative envelope blow-off (0.0 = intact cocoon, 1.0 = fully blown-off Quasar).
    pub blowout_progress: f32,
    /// Whether super-Eddington hyper-accretion mode is currently active.
    pub super_eddington_active: bool,
    /// Whether the envelope has been blown off into interstellar space.
    pub is_blown_out: bool,
    /// Cumulative mass swallowed by the black hole seed in $M_\odot$.
    pub accreted_envelope_mass: f64,
    /// Cumulative propagation distance of the relativistic polar laser light beams in AU (advances at speed of light c).
    pub jet_travel_distance_au: f64,
}

impl Default for BlackHoleStarState {
    fn default() -> Self {
        Self {
            black_hole_mass_solar: 400_000.0,
            cocoon_mass_solar: 50_000.0,
            cocoon_radius_au: 60.0,
            eddington_ratio: 3.5,
            blowout_progress: 0.0,
            super_eddington_active: true,
            is_blown_out: false,
            accreted_envelope_mass: 0.0,
            jet_travel_distance_au: 0.0,
        }
    }
}

impl BlackHoleStarState {
    /// Returns the total combined mass of the black hole seed plus remaining cocoon.
    pub fn total_mass_solar(&self) -> f64 {
        self.black_hole_mass_solar + self.cocoon_mass_solar
    }

    /// Triggers envelope blowout into a naked active Quasar.
    pub fn trigger_blowout(&mut self) {
        self.is_blown_out = true;
    }

    /// Toggles super-Eddington hyper-accretion on/off.
    pub fn toggle_super_eddington(&mut self) {
        self.super_eddington_active = !self.super_eddington_active;
        self.eddington_ratio = if self.super_eddington_active {
            4.5
        } else {
            0.9
        };
    }
}

/// Fractional chemical/bulk composition of the body (sums to 1.0).
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Composition {
    /// Metallic core elements ($\text{Fe}$, $\text{Ni}$, $\rho \approx 7870\text{ kg/m}^3$)
    pub metal_frac: f64,
    /// Rocky silicates ($\text{MgSiO}_3$, $\text{Fe}_2\text{SiO}_4$, $\rho \approx 3300\text{ kg/m}^3$)
    pub silicate_frac: f64,
    /// Volatile ices ($\text{H}_2\text{O}$, $\text{CO}_2$, $\text{CH}_4$, $\text{NH}_3$, $\rho \approx 930\text{ kg/m}^3$)
    pub ice_frac: f64,
    /// Complex carbonaceous organics / tholins ($\rho \approx 1400\text{ kg/m}^3$)
    pub organics_frac: f64,
    /// Primordial hydrogen/helium gas ($\rho \approx 100\text{ kg/m}^3$)
    pub gas_frac: f64,
}

impl Default for Composition {
    fn default() -> Self {
        Self {
            metal_frac: 0.15,
            silicate_frac: 0.65,
            ice_frac: 0.10,
            organics_frac: 0.05,
            gas_frac: 0.05,
        }
    }
}

impl Composition {
    /// Refractory metal-rich composition (Inner disk / Mercury-type)
    pub fn metal_rich() -> Self {
        Self {
            metal_frac: 0.65,
            silicate_frac: 0.30,
            ice_frac: 0.00,
            organics_frac: 0.05,
            gas_frac: 0.00,
        }
    }

    /// Rocky terrestrial composition (Earth, Venus, Mars)
    pub fn rocky() -> Self {
        Self {
            metal_frac: 0.32,
            silicate_frac: 0.63,
            ice_frac: 0.00,
            organics_frac: 0.05,
            gas_frac: 0.00,
        }
    }

    /// Silicate-rich mantle debris composition (The Moon, Galilean satellites)
    pub fn silicate_rich() -> Self {
        Self {
            metal_frac: 0.08,
            silicate_frac: 0.88,
            ice_frac: 0.02,
            organics_frac: 0.02,
            gas_frac: 0.00,
        }
    }

    /// Carbonaceous chondrite composition (Asteroid belt / Ceres)
    pub fn carbonaceous() -> Self {
        Self {
            metal_frac: 0.10,
            silicate_frac: 0.50,
            ice_frac: 0.15,
            organics_frac: 0.25,
            gas_frac: 0.00,
        }
    }

    /// Outer disk volatile ice-rich composition (Outer belt, Comets, Kuiper worlds)
    pub fn icy() -> Self {
        Self {
            metal_frac: 0.05,
            silicate_frac: 0.25,
            ice_frac: 0.55,
            organics_frac: 0.15,
            gas_frac: 0.00,
        }
    }

    /// Solar primordial gas composition (Jupiter, Saturn, Protostar)
    pub fn solar_gas() -> Self {
        Self {
            metal_frac: 0.001,
            silicate_frac: 0.004,
            ice_frac: 0.015,
            organics_frac: 0.000,
            gas_frac: 0.980,
        }
    }

    /// Pristine dust-free primordial hydrogen gas (JWST Little Red Dot / Population III environment)
    pub fn pure_hydrogen() -> Self {
        Self {
            metal_frac: 0.0,
            silicate_frac: 0.0,
            ice_frac: 0.0,
            organics_frac: 0.0,
            gas_frac: 1.0,
        }
    }

    /// Solar nebula composition alias
    pub fn solar_nebula() -> Self {
        Self::solar_gas()
    }

    /// Nucleosynthetic core-collapse supernova ejecta (enriched in iron-group metals and rock silicates)
    pub fn supernova_ejecta() -> Self {
        Self {
            metal_frac: 0.25,
            silicate_frac: 0.55,
            ice_frac: 0.15,
            organics_frac: 0.00,
            gas_frac: 0.05,
        }
    }

    /// Cycles to next major chemical archetype
    pub fn cycle_next_composition(&self) -> Self {
        if self.silicate_frac > 0.6 {
            Self::metal_rich()
        } else if self.metal_frac > 0.6 {
            Self::icy()
        } else if self.ice_frac > 0.4 {
            Self::solar_gas()
        } else {
            Self::rocky()
        }
    }

    /// Normalizes fractions so that their exact sum equals 1.000000, guarding against non-finite or negative inputs.
    pub fn normalized(&self) -> Self {
        let sanitize = |v: f64| if v.is_finite() { v.max(0.0) } else { 0.0 };
        let metal = sanitize(self.metal_frac);
        let silicate = sanitize(self.silicate_frac);
        let ice = sanitize(self.ice_frac);
        let organics = sanitize(self.organics_frac);
        let gas = sanitize(self.gas_frac);
        let sum = metal + silicate + ice + organics + gas;
        if sum > 1e-12 && sum.is_finite() {
            Self {
                metal_frac: metal / sum,
                silicate_frac: silicate / sum,
                ice_frac: ice / sum,
                organics_frac: organics / sum,
                gas_frac: gas / sum,
            }
        } else {
            Self::rocky()
        }
    }

    /// Strict mass-weighted deterministic merger (conserves total mass of all 5 components).
    pub fn mass_weighted_merge(
        &self,
        m_self: f64,
        other: &Composition,
        m_other: f64,
    ) -> Composition {
        let w_self = if m_self.is_finite() {
            m_self.max(0.0)
        } else {
            0.0
        };
        let w_other = if m_other.is_finite() {
            m_other.max(0.0)
        } else {
            0.0
        };
        let total_mass = (w_self + w_other).max(1e-12);
        let a = self.normalized();
        let b = other.normalized();
        let raw = Composition {
            metal_frac: (a.metal_frac * w_self + b.metal_frac * w_other) / total_mass,
            silicate_frac: (a.silicate_frac * w_self + b.silicate_frac * w_other) / total_mass,
            ice_frac: (a.ice_frac * w_self + b.ice_frac * w_other) / total_mass,
            organics_frac: (a.organics_frac * w_self + b.organics_frac * w_other) / total_mass,
            gas_frac: (a.gas_frac * w_self + b.gas_frac * w_other) / total_mass,
        };
        raw.normalized()
    }

    /// Exact harmonic bulk density mixing in $M_\odot / \text{AU}^3$ (auto-normalizing fractions).
    pub fn average_density(&self) -> f64 {
        let norm = self.normalized();
        let inv_density = (norm.metal_frac / DENSITY_IRON_ASTRO)
            + (norm.silicate_frac / DENSITY_ROCK_ASTRO)
            + (norm.ice_frac / DENSITY_ICE_ASTRO)
            + (norm.organics_frac / DENSITY_ORGANICS_ASTRO)
            + (norm.gas_frac / (0.02 * DENSITY_ROCK_ASTRO));

        if inv_density > 0.0 && inv_density.is_finite() {
            1.0 / inv_density
        } else {
            DENSITY_ROCK_ASTRO
        }
    }

    /// Critical impact velocity ($v_{\text{crit}}$ in $\text{km/s}$) above which collisions bounce/fragment.
    pub fn stickiness_critical_velocity_km_s(&self) -> f64 {
        (self.ice_frac * 15.0)
            + (self.organics_frac * 8.0)
            + (self.silicate_frac * 4.0)
            + (self.metal_frac * 1.5)
    }

    /// Computes subtle RGB visual color tint from composition.
    pub fn visual_color_tint(&self) -> (f32, f32, f32) {
        let r = (self.metal_frac * 0.85
            + self.silicate_frac * 0.80
            + self.ice_frac * 0.70
            + self.organics_frac * 0.35) as f32;
        let g = (self.metal_frac * 0.70
            + self.silicate_frac * 0.55
            + self.ice_frac * 0.85
            + self.organics_frac * 0.30) as f32;
        let b = (self.metal_frac * 0.60
            + self.silicate_frac * 0.40
            + self.ice_frac * 0.95
            + self.organics_frac * 0.25) as f32;
        (r.clamp(0.1, 1.0), g.clamp(0.1, 1.0), b.clamp(0.1, 1.0))
    }
}

/// Internal geophysical differentiation of a growing planet into core, mantle, and crust.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct InternalDifferentiation {
    /// Whether the interior has melted and differentiated into layers (Iron Catastrophe).
    pub is_differentiated: bool,
    /// Fractional core differentiation progress (0.0 = undifferentiated chondritic mix, 1.0 = fully segregated core).
    pub differentiation_fraction: f32,
    /// Metallic core radius in AU.
    pub core_radius_au: f64,
    /// Silicate mantle outer boundary radius in AU.
    pub mantle_radius_au: f64,
    /// Silicate/Basaltic crust thickness in AU.
    pub crust_thickness_au: f64,
    /// Volatile hydrosphere / ice shell thickness in AU.
    pub ocean_ice_thickness_au: f64,
    /// Internal core temperature in Kelvin.
    pub core_temp_k: f64,
    /// Generated magnetic geodynamo field strength in Gauss.
    pub magnetic_field_gauss: f64,
    /// Whether the mantle contains sunken iron-rich protoplanetary remnants from Theia (LLSVPs / "the blobs").
    pub has_theia_llsvp: bool,
    /// Density contrast anomaly of the LLSVPs relative to surrounding mantle (+1.5% to +3.5%, Nature 2023).
    pub llsvp_density_contrast: f32,
}

impl Default for InternalDifferentiation {
    fn default() -> Self {
        Self {
            is_differentiated: false,
            differentiation_fraction: 0.0,
            core_radius_au: 0.0,
            mantle_radius_au: 0.0,
            crust_thickness_au: 0.0,
            ocean_ice_thickness_au: 0.0,
            core_temp_k: 300.0,
            magnetic_field_gauss: 0.0,
            has_theia_llsvp: false,
            llsvp_density_contrast: 0.0,
        }
    }
}

impl InternalDifferentiation {
    /// Computes physical layer boundaries and geodynamo magnetic field from mass, radius, and composition.
    pub fn recalculate(&mut self, mass_solar: f64, total_radius_au: f64, comp: &Composition) {
        let mass_earth = (mass_solar / EARTH_MASS_SOLAR).max(1e-6);
        let radius_earth = (total_radius_au / EARTH_RADIUS_AU).max(1e-4);

        // Accretional impact heating + radionuclide decay (preserve existing hotter shock/radiogenic core state)
        let accretional_temp_boost = 4200.0 * mass_earth.powf(0.67) / radius_earth;
        let baseline_temp = (300.0 + accretional_temp_boost).clamp(300.0, 30000.0);
        self.core_temp_k = if self.core_temp_k.is_finite() {
            self.core_temp_k.max(baseline_temp).clamp(300.0, 30000.0)
        } else {
            baseline_temp
        };

        // Differentiation occurs if mass > 0.005 Earth Masses or T_core > 1400 K (Iron Melting Point)
        if mass_earth >= 0.005 || self.core_temp_k > 1400.0 {
            self.is_differentiated = true;
            self.differentiation_fraction = (mass_earth as f32 / 0.05).clamp(0.2, 1.0);

            let avg_density = comp.average_density();

            // Iron/Nickel metallic core (sink to center via Stokes drag)
            let metal_vol_frac =
                (comp.metal_frac * avg_density / DENSITY_IRON_ASTRO).clamp(0.0, 1.0);
            self.core_radius_au =
                total_radius_au * metal_vol_frac.cbrt() * f64::from(self.differentiation_fraction);

            // Silicate rocky mantle enclosing core + silicate volume
            let silicate_vol_frac =
                (comp.silicate_frac * avg_density / DENSITY_ROCK_ASTRO).clamp(0.0, 1.0);
            let rock_vol_frac = (metal_vol_frac + silicate_vol_frac).clamp(0.0, 1.0);
            self.mantle_radius_au = total_radius_au * rock_vol_frac.cbrt().min(1.0);

            // Surface crust and volatile oceans/ice
            let crust_frac = (0.01 / (mass_earth + 1.0)).clamp(0.001, 0.05);
            self.crust_thickness_au = total_radius_au * crust_frac;

            let ocean_vol_frac = ((comp.ice_frac + comp.organics_frac) * avg_density
                / DENSITY_ICE_ASTRO)
                .clamp(0.0, 1.0);
            self.ocean_ice_thickness_au =
                (total_radius_au - self.mantle_radius_au).max(0.0) * ocean_vol_frac;

            // Geodynamo Magnetic Field (Gauss): B ~ 0.35 * sqrt(M/M_earth) * (R_core / R_core_earth)
            if self.core_radius_au > 0.0 && self.core_temp_k > 1200.0 {
                let r_core_earth = EARTH_RADIUS_AU * 0.55;
                self.magnetic_field_gauss = 0.35
                    * mass_earth.sqrt()
                    * (self.core_radius_au / r_core_earth)
                    * f64::from(self.differentiation_fraction);
            } else {
                self.magnetic_field_gauss = 0.0;
            }
        } else {
            self.is_differentiated = false;
            self.differentiation_fraction = 0.0;
            self.core_radius_au = 0.0;
            self.mantle_radius_au = total_radius_au;
            self.crust_thickness_au = 0.0;
            self.ocean_ice_thickness_au = 0.0;
            self.magnetic_field_gauss = 0.0;
        }
    }
}

/// Cached orbital elements computed relative to a central body.
#[derive(Component, Debug, Clone, Serialize, Deserialize)]
pub struct TrackedOrbit {
    pub central_entity: Option<Entity>,
    pub elements: OrbitalElements,
    pub last_updated_yr: f64,
}

/// Marker component for the body currently selected by the player.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SelectedBody;

/// Marker component for the central star / protostar.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct CentralStar;
