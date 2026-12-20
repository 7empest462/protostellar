//! Core types, components, resources, and events for relativistic gravitation and gravitational waves.

use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::simulation::components::BodyType;

/// Component tracking General Relativistic Post-Newtonian (1PN) and Gravitational Wave quadrupole states.
#[derive(Component, Debug, Clone, Copy, PartialEq, Reflect, Serialize, Deserialize)]
#[reflect(Component)]
pub struct RelativisticState {
    /// 1PN relativistic periastron / perihelion advance rate in arcseconds per century (e.g. 43.0 for Mercury).
    pub precession_rate_arcsec_century: f64,
    /// Relativistic periastron advance per orbital revolution $\Delta \varpi = \frac{6\pi G M}{c^2 a (1-e^2)}$ in radians.
    pub precession_advance_per_orbit_rad: f64,
    /// Instantaneous quadrupole gravitational wave emission power in Watts (Peters 1964).
    pub gw_luminosity_watts: f64,
    /// Dimensionless characteristic gravitational wave strain $h$ at 10 kpc.
    pub gw_strain: f64,
    /// Quadrupole gravitational wave frequency $f_{\text{GW}} = 2 f_{\text{orb}}$ in Hertz.
    pub gw_frequency_hz: f64,
    /// Estimated time to coalescence / merger $\tau_{\text{merge}}$ in years.
    pub inspiral_timescale_yr: f64,
    /// Rate of orbital semi-major axis shrinkage $da/dt$ in AU per million years ($\text{AU/Myr}$).
    pub orbital_decay_rate_au_per_myr: f64,
    /// Total accumulated relativistic periastron advance in radians since simulation start.
    pub accumulated_precession_rad: f64,
    /// Flag indicating whether the binary has reached the Innermost Stable Circular Orbit (ISCO) or contact radius.
    pub is_coalescing: bool,
    /// Cached instantaneous orbital semi-major axis in AU.
    pub semi_major_axis_au: f64,
    /// Cached instantaneous orbital eccentricity.
    pub eccentricity: f64,
    /// Total relativistic redshift (gravitational redshift + transverse Doppler) $z = \Delta \lambda / \lambda_0$.
    pub total_redshift_z: f64,
    /// Relativistic velocity fraction $\beta = v / c$.
    pub beta_v_over_c: f64,
    /// Lense-Thirring frame dragging nodal precession rate in arcseconds per century.
    #[serde(default)]
    pub lense_thirring_rate_arcsec_century: f64,
    /// Cached primary black hole dimensionless Kerr spin parameter $a_* \in (-1.0, 1.0)$.
    #[serde(default)]
    pub kerr_spin_param: f64,
}

impl Default for RelativisticState {
    fn default() -> Self {
        Self {
            precession_rate_arcsec_century: 0.0,
            precession_advance_per_orbit_rad: 0.0,
            gw_luminosity_watts: 0.0,
            gw_strain: 0.0,
            gw_frequency_hz: 0.0,
            inspiral_timescale_yr: f64::INFINITY,
            orbital_decay_rate_au_per_myr: 0.0,
            accumulated_precession_rad: 0.0,
            is_coalescing: false,
            semi_major_axis_au: 1.0,
            eccentricity: 0.0,
            total_redshift_z: 0.0,
            beta_v_over_c: 0.0,
            lense_thirring_rate_arcsec_century: 0.0,
            kerr_spin_param: 0.0,
        }
    }
}

impl RelativisticState {
    /// Constructs a pre-calibrated relativistic state for Proto-Mercury in the Solar MMSN scenario.
    pub fn mercury_like() -> Self {
        Self {
            precession_rate_arcsec_century: 42.98,
            precession_advance_per_orbit_rad: 5.019e-7,
            gw_luminosity_watts: 1.15e4,
            gw_strain: 2.1e-31,
            gw_frequency_hz: 2.6e-7,
            inspiral_timescale_yr: 1.2e29,
            orbital_decay_rate_au_per_myr: -1.3e-22,
            accumulated_precession_rad: 0.0,
            is_coalescing: false,
            semi_major_axis_au: 0.3871,
            eccentricity: 0.2056,
            total_redshift_z: 1.48e-8,
            beta_v_over_c: 0.00016,
            lense_thirring_rate_arcsec_century: 0.0,
            kerr_spin_param: 0.0,
        }
    }

    /// Constructs an active relativistic state for a compact binary system (e.g. PSR B1913+16 or binary black hole).
    pub fn compact_binary(m1_solar: f64, m2_solar: f64, a_au: f64, eccentricity: f64) -> Self {
        use super::post_newtonian::*;

        let (_, rate_cy) = calculate_1pn_precession_rate(m1_solar + m2_solar, a_au, eccentricity);
        let advance_rad =
            calculate_1pn_precession_per_orbit(m1_solar + m2_solar, a_au, eccentricity);
        let power_watts = calculate_peters_gw_power(m1_solar, m2_solar, a_au, eccentricity);
        let da_dt = calculate_peters_da_dt(m1_solar, m2_solar, a_au, eccentricity);
        let tau_yr = calculate_gw_coalescence_time(m1_solar, m2_solar, a_au, eccentricity);
        let (_, f_gw_hz) = calculate_gw_frequency(m1_solar + m2_solar, a_au);

        let mu = (m1_solar * m2_solar) / (m1_solar + m2_solar).max(1e-9);
        let chirp_mass = mu.powf(0.6) * (m1_solar + m2_solar).powf(0.4);
        let strain = calculate_gw_strain(chirp_mass, f_gw_hz, 10.0);

        Self {
            precession_rate_arcsec_century: rate_cy,
            precession_advance_per_orbit_rad: advance_rad,
            gw_luminosity_watts: power_watts,
            gw_strain: strain,
            gw_frequency_hz: f_gw_hz,
            inspiral_timescale_yr: tau_yr,
            orbital_decay_rate_au_per_myr: da_dt * 1e6,
            accumulated_precession_rad: 0.0,
            is_coalescing: false,
            semi_major_axis_au: a_au,
            eccentricity,
            total_redshift_z: 0.0,
            beta_v_over_c: 0.0,
            lense_thirring_rate_arcsec_century: 0.0,
            kerr_spin_param: 0.0,
        }
    }
}

/// Global configuration resource for General Relativistic physics and Gravitational Wave dissipation.
#[derive(Resource, Debug, Clone, Reflect)]
#[reflect(Resource)]
pub struct RelativityConfig {
    /// Enable Post-Newtonian (1PN) relativistic periastron advance corrections.
    pub enable_1pn_precession: bool,
    /// Enable Peters (1964) gravitational wave quadrupole radiation tracking.
    pub enable_gw_radiation: bool,
    /// Enable secular orbital semi-major axis and eccentricity decay from gravitational radiation.
    pub enable_inspiral_decay: bool,
    /// Enable Kerr metric Lense-Thirring frame dragging nodal precession.
    pub enable_lense_thirring: bool,
    /// Interactive time-scale multiplier for gravitational wave inspiral decay (default 1.0).
    pub time_scale: f64,
}

impl Default for RelativityConfig {
    fn default() -> Self {
        Self {
            enable_1pn_precession: true,
            enable_gw_radiation: true,
            enable_inspiral_decay: true,
            enable_lense_thirring: true,
            time_scale: 1.0,
        }
    }
}

/// Physical astrophysical channel of a compact binary gravitational-wave merger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Reflect, Serialize, Deserialize)]
pub enum CompactMergerKind {
    /// Binary Black Hole merger (pure spacetime curvature ringdown, no baryonic kilonova).
    BinaryBlackHole,
    /// Binary Neutron Star merger (r-process kilonova + short-GRB jets).
    #[default]
    BinaryNeutronStar,
    /// Neutron Star tidally disrupted by a spinning Kerr Black Hole (kilonova + short-GRB jets + BH growth).
    NeutronStarBlackHole,
    /// Double-degenerate White Dwarf merger exceeding Chandrasekhar mass (complete zero-remnant Type Ia supernova).
    BinaryWhiteDwarfTypeIa,
    /// Sub-Chandrasekhar White Dwarf merger leaving a massive White Dwarf remnant.
    BinaryWhiteDwarfRemnant,
}

/// Event emitted when two compact bodies inspiral past ISCO, tidal disruption, or contact radius and merge.
#[derive(Event, Message, Debug, Clone)]
pub struct GravitationalWaveMergerEvent {
    /// Entity ID of the primary compact body.
    pub primary_entity: Entity,
    /// Entity ID of the companion compact body that was coalesced.
    pub companion_entity: Entity,
    /// Resulting entity of the merged remnant body (or primary entity for zero-remnant Type Ia detonations).
    pub merged_entity: Entity,
    /// Spatial position of the merger event in AU.
    pub position: DVec3,
    /// Total final mass of the merged remnant in Solar Masses (`0.0` for zero-remnant Type Ia detonations).
    pub remnant_mass_solar: f64,
    /// Total equivalent mass radiated away as gravitational waves ($E = \Delta M c^2$) in Solar Masses.
    pub radiated_gw_mass_solar: f64,
    /// Peak gravitational wave chirp frequency at coalescence in Hertz.
    pub peak_gw_frequency_hz: f64,
    /// Classified body type of the resulting remnant (e.g. `BlackHole`, `Magnetar`).
    pub remnant_type: BodyType,
    /// Astrophysical merger channel distinguishing BBH, BNS, NS-BH, and Type Ia WD-WD detonations.
    pub merger_kind: CompactMergerKind,
}

impl GravitationalWaveMergerEvent {
    /// Returns `true` when this merger ejects neutron-rich r-process debris powering a kilonova & short-GRB jets.
    #[must_use]
    pub const fn produces_kilonova(&self) -> bool {
        matches!(
            self.merger_kind,
            CompactMergerKind::BinaryNeutronStar | CompactMergerKind::NeutronStarBlackHole
        )
    }

    /// Returns `true` when this merger is a complete zero-remnant double-degenerate Type Ia detonation.
    #[must_use]
    pub const fn is_type_ia_detonation(&self) -> bool {
        matches!(self.merger_kind, CompactMergerKind::BinaryWhiteDwarfTypeIa)
    }
}

/// Kinematic context for an orbiting body relative to its gravitational primary.
#[derive(Debug, Clone, Copy)]
pub struct RelativisticHostContext {
    pub host_entity: Entity,
    pub host_mass: f64,
    pub host_pos: DVec3,
    pub host_vel: DVec3,
    pub host_radius: f64,
    pub host_body_type: BodyType,
    pub is_host_remnant: bool,
    pub kerr_spin: Option<(f64, DVec3)>,
    pub rel_pos: DVec3,
    pub rel_vel: DVec3,
    pub semi_major_axis: f64,
    pub eccentricity: f64,
    pub orbital_period_years: f64,
}

/// Primary host properties tuple: `(Entity, pos, vel, mass, radius, body_type, kerr_spin)`.
pub type PrimaryHostContextTuple = (
    Entity,
    DVec3,
    DVec3,
    f64,
    f64,
    BodyType,
    Option<(f64, DVec3)>,
);
