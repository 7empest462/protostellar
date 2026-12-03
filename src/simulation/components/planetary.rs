//! Planetary and stellar state ECS components in Protostellar.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::celestial::{BodyType, Composition};

/// Ignition progress state for a forming star (0.0 = cold cloud, 1.0 = fully ignited).
#[derive(Component, Debug, Clone, Copy, Serialize, Deserialize)]
pub struct IgnitionState {
    pub core_temperature: f64,
    pub fusion_fraction: f32,
    pub is_ignited: bool,
    pub shockwave_radius: f64,
}

impl Default for IgnitionState {
    fn default() -> Self {
        Self {
            core_temperature: 1e5,
            fusion_fraction: 0.0,
            is_ignited: false,
            shockwave_radius: 0.0,
        }
    }
}

/// Tracks delivered volatiles (water, nitrogen, organics) delivered via cometary impacts
/// as well as endogenous mantle water outgassed from enstatite chondrite hydroxyls and
/// primordial nebular H2 + FeO magma-ocean oxidation.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct VolatileInventory {
    /// Total water ice mass delivered in Earth masses (M_earth)
    pub delivered_water_m_earth: f64,
    /// Current ocean coverage fraction (0.0 to 1.0)
    pub ocean_coverage_frac: f32,
    /// Atmospheric surface pressure in bars
    pub atmospheric_pressure_bar: f32,
    /// Number of major cometary impacts absorbed
    pub cometary_impact_count: u32,
}

impl VolatileInventory {
    /// Computes endogenous mantle and magma-ocean water (in Earth masses, `M_earth`)
    /// synthesized during rocky planet accretion.
    pub fn compute_endogenous_water_m_earth(
        mass_solar: f64,
        comp: &Composition,
        r_au: f64,
        gas_density_scale: f32,
    ) -> f64 {
        compute_endogenous_water_m_earth(mass_solar, comp, r_au, gas_density_scale)
    }
}

/// Computes endogenous mantle and magma-ocean water (in Earth masses, `M_earth`)
/// synthesized during rocky planet accretion via:
/// 1. Enstatite Chondrite bound structural hydroxyls (`-OH`) in inner-disk silicates, and
/// 2. Primordial nebular `H2 + FeO -> H2O + Fe` magma-ocean oxidation.
pub fn compute_endogenous_water_m_earth(
    mass_solar: f64,
    comp: &Composition,
    r_au: f64,
    gas_density_scale: f32,
) -> f64 {
    if mass_solar <= 0.0 || r_au <= 0.30 {
        return 0.0;
    }
    let mass_earth = mass_solar / crate::utils::constants::EARTH_MASS_SOLAR;
    let mut endogenous_water = 0.0;

    // 1. Enstatite Chondrite Bound Hydroxyls (-OH):
    // For rocky bodies (silicate_frac > 0.35, r_au > 0.30), inner-disk silicate minerals
    // carry ~0.035% to 0.08% extractable H2O by mass.
    if comp.silicate_frac > 0.35 {
        endogenous_water += mass_earth * comp.silicate_frac * 0.00045;
    }

    // 2. Primordial H2 + FeO Magma Ocean Oxidation:
    // When accreting in a gas-rich nebula (gas_density_scale > 0.10) with an iron-bearing
    // core/mantle (metal_frac > 0.10), nebular H2 reacts with FeO in the magma ocean.
    if gas_density_scale > 0.10 && comp.metal_frac > 0.10 {
        let gas_scale = f64::from(gas_density_scale.clamp(0.0, 1.0));
        endogenous_water += mass_earth * comp.metal_frac * 0.00035 * gas_scale;
    }

    endogenous_water.max(0.0)
}

/// Tracks a Late Heavy Bombardment impactor targeting a terrestrial body for volatile delivery.
#[derive(Component, Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LhbImpactor {
    pub target_entity: Entity,
    pub spawn_time_yr: f64,
    pub expected_arrival_yr: f64,
    pub target_r: f64,
    pub target_q: f64,
}

fn default_elongation() -> f32 {
    1.0
}

fn default_scar_intensity() -> f32 {
    1.0
}

/// A dynamic impact basin formed by a major cometary / asteroidal impact or grazing flyby.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ImpactBasin {
    /// Normal vector on the unit sphere
    pub surface_normal: Vec3,
    /// Basin angular radius in radians
    pub angular_radius: f32,
    /// Timestamp when impact occurred (sim_yr)
    pub formation_time_yr: f64,
    /// Current cooling state: 1.0 = glowing magma melt pool, 0.0 = solidified dark basalt mare
    pub melt_glow_fraction: f32,
    /// Impact elongation (1.0 = circular crater, >1.0 = elongated grazing trench)
    #[serde(default = "default_elongation")]
    pub elongation: f32,
    /// Scar intensity: 1.0 = fresh crater rim and basalt mare, fading to 0.0 as the crust weathers and heals
    #[serde(default = "default_scar_intensity")]
    pub scar_intensity: f32,
}

/// Tracks recent impact basins on a planetary surface.
#[derive(Component, Debug, Clone, Default, Serialize, Deserialize)]
pub struct PlanetaryBasins {
    pub basins: Vec<ImpactBasin>,
}

/// Circumplanetary planetary ring system formed by tidal Roche disruption.
#[derive(Component, Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PlanetaryRingSystem {
    pub inner_radius_au: f32,
    pub outer_radius_au: f32,
    pub ring_mass_earth: f64,
    pub optical_depth: f32,
    pub ice_fraction: f32,
    pub silicate_fraction: f32,
    /// Up to 4 dynamic shepherd-moon / 2:1 Lindblad resonance gap centers in normalized ring coordinates `(0.0..1.0)`.
    /// `0.0` indicates an inactive slot.
    #[serde(default)]
    pub shepherd_gap_radii_norm: [f32; 4],
    /// Normalized half-widths (`0.0..0.10`) corresponding to each active gap in `shepherd_gap_radii_norm`.
    #[serde(default)]
    pub shepherd_gap_widths_norm: [f32; 4],
}

impl Default for PlanetaryRingSystem {
    fn default() -> Self {
        Self {
            inner_radius_au: 0.0008,
            outer_radius_au: 0.0022,
            ring_mass_earth: 0.0001,
            optical_depth: 0.85,
            ice_fraction: 0.95,
            silicate_fraction: 0.05,
            shepherd_gap_radii_norm: [0.0; 4],
            shepherd_gap_widths_norm: [0.0; 4],
        }
    }
}

impl PlanetaryRingSystem {
    /// Builds a physical Roche-zone planetary ring system (`1.35 R_p .. 2.44 R_p`) scaled to a host's 1:1 radius.
    pub fn for_host_radius(host_radius_au: f64) -> Self {
        let r = if host_radius_au.is_finite() && host_radius_au > 0.0 {
            host_radius_au as f32
        } else {
            crate::utils::constants::EARTH_RADIUS_AU as f32
        };
        Self {
            inner_radius_au: (r * 1.35).max(1e-6),
            outer_radius_au: (r * 2.44).max(2e-6),
            ring_mass_earth: 0.0002,
            optical_depth: 0.88,
            ice_fraction: 0.95,
            silicate_fraction: 0.05,
            shepherd_gap_radii_norm: [0.0; 4],
            shepherd_gap_widths_norm: [0.0; 4],
        }
    }

    /// Scales ring radial bounds proportionally when a host planet's radius changes so
    /// circumplanetary rings preserve their physical `R_ring / R_planet` span without
    /// engulfment or one-way ratchet inflation across transient radius shifts.
    pub fn scale_with_host_radius(&mut self, old_radius_au: f64, new_radius_au: f64) {
        if new_radius_au <= 0.0 || !new_radius_au.is_finite() {
            return;
        }
        let new_r = new_radius_au as f32;
        if old_radius_au > 0.0 && old_radius_au.is_finite() {
            let ratio = (new_radius_au / old_radius_au) as f32;
            if ratio.is_finite() && ratio > 0.0 {
                self.inner_radius_au *= ratio;
                self.outer_radius_au *= ratio;
            }
        }
        // Recover engulfed proto-core ring bounds while preserving ring aspect ratio (~1.24..2.35 R_p)
        if self.outer_radius_au < new_r * 1.25 {
            let aspect =
                if self.inner_radius_au > 0.0 && self.outer_radius_au > self.inner_radius_au {
                    (self.outer_radius_au / self.inner_radius_au).clamp(1.75, 2.80)
                } else {
                    2.35 / 1.24
                };
            self.inner_radius_au = new_r * 1.24;
            self.outer_radius_au =
                (self.inner_radius_au * aspect).clamp(new_r * 2.25, new_r * 3.50);
        } else if self.inner_radius_au < new_r * 1.08 {
            self.inner_radius_au = (new_r * 1.20).min(self.outer_radius_au * 0.85);
        }
    }
}

/// Circumstellar protoplanetary accretion disk orbiting a young stabilized star.
#[derive(Component, Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CircumstellarDisk {
    pub inner_radius_au: f32,
    pub outer_radius_au: f32,
    pub disk_mass_solar: f64,
    pub is_active_full_disk: bool,
    pub age_years: f64,
    pub lifetime_years: f64,
}

impl CircumstellarDisk {
    pub fn new(inner_radius_au: f32, outer_radius_au: f32, disk_mass_solar: f64) -> Self {
        Self {
            inner_radius_au,
            outer_radius_au,
            disk_mass_solar,
            is_active_full_disk: true,
            age_years: 0.0,
            lifetime_years: 75_000.0,
        }
    }
}

impl Default for CircumstellarDisk {
    fn default() -> Self {
        Self::new(0.60, 8.0, 0.015)
    }
}

/// Major thermodynamic climate regimes for terrestrial and giant planets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ClimateRegime {
    /// Frozen global ice sheets with high albedo (T < 260 K)
    SnowballIceAge,
    /// Liquid surface water oceans, moderate greenhouse balance, dynamic clouds (273 - 340 K)
    #[default]
    TemperateHabitable,
    /// Evaporated oceans, dense CO2/steam greenhouse runaway (T > 400 K, P > 20 bar)
    RunawayVenusian,
    /// Massive hydrogen/helium envelope (Gas/Ice Giants)
    GasGiantEnvelope,
    /// Airless frozen or baked rock (Mercury / Moon)
    AirlessVacuum,
}

/// Atmospheric radiative greenhouse climate equilibrium state.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlanetaryClimate {
    /// Actual surface temperature in Kelvin (T_eq + dT_GH)
    pub surface_temperature_k: f32,
    /// Pure radiative equilibrium blackbody temperature from stellar flux (Kelvin)
    pub equilibrium_temperature_k: f32,
    /// Radiative atmospheric greenhouse temperature elevation (Kelvin)
    pub greenhouse_delta_k: f32,
    /// Bond albedo (0.0 to 1.0, e.g. 0.30 for Earth, 0.65 for Snowball Earth)
    pub albedo: f32,
    /// Surface fractional ice coverage (0.0 to 1.0)
    pub ice_coverage_frac: f32,
    /// Atmospheric cloud coverage fraction (0.0 to 1.0)
    pub cloud_coverage_frac: f32,
    /// Dominant climate regime classification
    pub climate_regime: ClimateRegime,
    /// Dynamic polar ice cap equatorward latitude boundary in degrees (90° = ice-free pole, 0° = Snowball Earth equator).
    #[serde(default = "default_polar_ice_lat")]
    pub polar_ice_cap_latitude_deg: f32,
}

fn default_polar_ice_lat() -> f32 {
    75.0
}

impl Default for PlanetaryClimate {
    fn default() -> Self {
        Self {
            surface_temperature_k: 288.0,
            equilibrium_temperature_k: 255.0,
            greenhouse_delta_k: 33.0,
            albedo: 0.30,
            ice_coverage_frac: 0.10,
            cloud_coverage_frac: 0.50,
            climate_regime: ClimateRegime::TemperateHabitable,
            polar_ice_cap_latitude_deg: 75.0,
        }
    }
}

/// Photosynthetic pigment adaptation to the host star's spectral energy distribution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FloraPigmentClass {
    /// G/F-type Solar spectrum (~5000–6800 K): Chlorophyll-a/b reflecting green (emerald/jade foliage).
    #[default]
    SolarChlorophyll,
    /// M-type Red Dwarf spectrum (< 3900 K): Near-IR bacteriochlorophyll / anthocyanin absorbing red & NIR (crimson/burgundy foliage).
    RedDwarfCrimson,
    /// K-type Orange Dwarf / Binary spectrum (3900–5000 K): Carotenoid / phycobilin dominance (amber/gold/ochre foliage).
    OrangeDwarfCarotenoid,
    /// High-UV A/B-type or Compact Remnant spectrum (> 6800 K): UV-shielding scytonemin & fluorescent cyan pigments (indigo/cyan foliage).
    HighUvIndigo,
}

impl FloraPigmentClass {
    /// Determines optimal photosynthetic pigment class from host star effective temperature (K).
    pub fn from_star_temperature(star_temp_k: f64) -> Self {
        if star_temp_k < 3900.0 {
            Self::RedDwarfCrimson
        } else if star_temp_k < 5000.0 {
            Self::OrangeDwarfCarotenoid
        } else if star_temp_k <= 6800.0 {
            Self::SolarChlorophyll
        } else {
            Self::HighUvIndigo
        }
    }

    /// Numeric code passed in `PlanetUniforms::civilization_params.y` to `planet.wgsl`.
    pub fn shader_code(self) -> f32 {
        match self {
            Self::SolarChlorophyll => 0.0,
            Self::RedDwarfCrimson => 1.0,
            Self::OrangeDwarfCarotenoid => 2.0,
            Self::HighUvIndigo => 3.0,
        }
    }

    /// Human-readable telemetry label for the Target Inspector HUD.
    pub fn label(self) -> &'static str {
        match self {
            Self::SolarChlorophyll => "Chlorophyll-A/B (Emerald Canopy)",
            Self::RedDwarfCrimson => "NIR Anthocyanin (Crimson-Burgundy)",
            Self::OrangeDwarfCarotenoid => "Carotenoid-Phycobilin (Amber-Gold)",
            Self::HighUvIndigo => "UV-Shielded Scytonemin (Indigo-Cyan)",
        }
    }
}

/// Dynamic habitability and living biosphere on terrestrial worlds.
#[derive(Component, Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BiosphereState {
    /// Habitability score (0.0 = sterile/hostile, 1.0 = ideal Eden)
    pub habitability_score: f32,
    /// Fractional surface coverage by photosynthetic vegetation / biomass (0.0 to 1.0)
    pub biomass_coverage_frac: f32,
    /// Atmospheric oxygen gas fraction (0.0 to 0.21)
    pub oxygen_fraction: f32,
    /// Timestamp when primordial life emerged (sim_yr)
    pub emergence_year: Option<f64>,
    #[serde(default)]
    pub technosignature: f32,
    /// Dominant photosynthetic pigment adapted to the host star's spectrum
    #[serde(default)]
    pub flora_pigment: FloraPigmentClass,
    /// Nocturnal and terminator bioluminescence intensity (0.0 to 1.0)
    #[serde(default)]
    pub bioluminescence_intensity: f32,
    /// Cumulative crustal & astrobiological samples collected by surface rovers and orbiters
    #[serde(default)]
    pub surface_samples_collected: u32,
    /// Tidal subsurface ocean habitability score (0.0 to 1.0) for icy worlds/moons outside the HZ
    #[serde(default)]
    pub subsurface_ocean_habitability: f32,
    /// Chemosynthetic hydrothermal seafloor biomass fraction (0.0 to 1.0)
    #[serde(default)]
    pub hydrothermal_biomass: f32,
}

impl Default for BiosphereState {
    fn default() -> Self {
        Self {
            habitability_score: 0.0,
            biomass_coverage_frac: 0.0,
            oxygen_fraction: 0.0,
            emergence_year: None,
            technosignature: 0.0,
            flora_pigment: FloraPigmentClass::SolarChlorophyll,
            bioluminescence_intensity: 0.0,
            surface_samples_collected: 0,
            subsurface_ocean_habitability: 0.0,
            hydrothermal_biomass: 0.0,
        }
    }
}

/// Major evolutionary epochs across the multi-billion-year lifecycle of a star.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StellarEvolutionPhase {
    /// Gravitational Kelvin-Helmholtz contraction before core hydrogen fusion
    #[default]
    ProtostarContraction,
    /// Stable core hydrogen fusion (e.g. Current Sun, ~10 Billion Year Lifespan)
    MainSequence,
    /// Core hydrogen exhausted; hydrogen shell burning swells star into a Red Giant (R ~ 1.25 AU, L ~ 2500 L_sun)
    RedGiantBranch,
    /// Advanced shell-burning and helium flash pulsations
    HeliumFlashAgb,
    /// Massive star expanded into a luminous Red Supergiant (Betelgeuse type)
    RedSupergiantBranch,
    /// Stellar envelope pulsation and mass shedding into multi-layer ionized planetary nebulae
    PlanetaryNebulaEjection,
    /// Cataclysmic core-collapse explosion of a massive star (>= 8 M_sun)
    SupernovaExplosion,
    /// Degenerate carbon-oxygen Earth-sized core remnant (R ~ 0.009 AU, T ~ 30,000 K)
    WhiteDwarf,
    /// Ultra-dense spinning magnetized neutron star with relativistic beams
    NeutronStarPulsar,
    /// Neutron star with ultra-intense magnetic field (10^14 - 10^15 Gauss)
    MagnetarRemnant,
    /// Gravitational singularity with event horizon, photon ring, and accretion disk
    BlackHoleRemnant,
}

impl StellarEvolutionPhase {
    /// Returns true if this evolutionary phase represents a degenerate stellar remnant.
    #[must_use]
    pub const fn is_remnant(&self) -> bool {
        matches!(
            self,
            Self::WhiteDwarf
                | Self::NeutronStarPulsar
                | Self::MagnetarRemnant
                | Self::BlackHoleRemnant
        )
    }
}

/// Far-future stellar evolution, fuel consumption, and planetary nebula state.
#[derive(Component, Debug, Clone, Copy, Serialize, Deserialize)]
pub struct StellarEvolutionState {
    /// Current evolutionary phase of the central star
    pub phase: StellarEvolutionPhase,
    /// Core hydrogen nuclear fuel fraction remaining (1.0 = pristine, 0.0 = exhausted)
    pub hydrogen_core_fraction: f64,
    /// Core helium nuclear fuel fraction (0.0 to 1.0)
    pub helium_core_fraction: f64,
    /// Ongoing stellar wind mass loss rate in solar masses per year (M_sun / yr)
    pub envelope_mass_loss_rate: f64,
    /// Time spent in the current evolutionary phase in simulation years
    pub phase_timer_years: f64,
    /// Expanding planetary nebula / supernova ionized shell radius in AU
    pub nebula_expansion_radius_au: f32,
    /// Optical opacity of the ejected nebula (0.0 = clear, 1.0 = opaque)
    pub nebula_opacity: f32,
}

impl Default for StellarEvolutionState {
    fn default() -> Self {
        Self {
            phase: StellarEvolutionPhase::ProtostarContraction,
            hydrogen_core_fraction: 1.0,
            helium_core_fraction: 0.0,
            envelope_mass_loss_rate: 0.0,
            phase_timer_years: 0.0,
            nebula_expansion_radius_au: 0.0,
            nebula_opacity: 0.0,
        }
    }
}

/// Extreme electromagnetic properties for stars and stellar remnants (White Dwarfs, Pulsars, Magnetars, Black Holes).
#[derive(Component, Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ElectromagneticFieldState {
    /// Magnetic surface dipole field strength in Gauss
    pub magnetic_field_gauss: f64,
    /// Rotational period in seconds
    pub rotation_period_sec: f64,
    /// Magnetic dipole inclination angle relative to rotational axis (radians)
    pub magnetic_inclination_rad: f32,
    /// Relativistic beam jet length in AU
    pub jet_length_au: f32,
    /// Synchrotron luminosity / radiance factor
    pub synchrotron_intensity: f32,
}

impl Default for ElectromagneticFieldState {
    fn default() -> Self {
        Self {
            magnetic_field_gauss: 1.0,
            rotation_period_sec: 25.0 * 86400.0,
            magnetic_inclination_rad: 0.15,
            jet_length_au: 0.0,
            synchrotron_intensity: 0.0,
        }
    }
}

/// Relativistic polar jet and synchrotron emission state for compact astrophysical remnants
/// (Pulsars, Magnetars, Kerr Black Holes, Microquasars, Quasi-Stars).
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RelativisticJetState {
    /// Lorentz factor gamma (\Gamma = (1 - \beta^2)^{-1/2}), typically 2.0 to 30.0
    pub lorentz_factor: f32,
    /// Half-opening collimation angle in radians (e.g. 0.05 to 0.15 rad ~ 3 to 9 degrees)
    pub opening_angle_rad: f32,
    /// Total visual jet length in AU
    pub jet_length_au: f32,
    /// Precession period in seconds (0.0 = static / no precession)
    pub precession_period_s: f32,
    /// Precession cone half-angle in radians (e.g. 0.05 to 0.4 rad)
    pub precession_angle_rad: f32,
    /// Base synchrotron emission radiance intensity
    pub synchrotron_luminosity: f32,
    /// Power-law electron energy distribution spectral index p (~2.2 - 2.5)
    pub spectral_index: f32,
    /// Relativistic shock knot propagation velocity as fraction of c (e.g. 0.90 - 0.98 c)
    pub knot_speed_c: f32,
    /// Spatial frequency of internal shock knots (Mach disks)
    pub knot_frequency: f32,
    /// Pitch angle / twist frequency of braided magnetic field streamlines
    pub helical_pitch: f32,
    /// Whether relativistic Doppler beaming is calculated relative to camera
    pub doppler_boosting_enabled: bool,
    /// Core emission color RGBA (normalized 0.0 to 1.0)
    pub core_color: Vec4,
    /// Outer lobe / sheath emission color RGBA (normalized 0.0 to 1.0)
    pub lobe_color: Vec4,
    /// Whether the compact object is actively accreting matter.
    #[serde(default)]
    pub is_accreting: bool,
    /// Accretion activity cooldown timer in years.
    #[serde(default)]
    pub accretion_timer_years: f32,
}

impl Default for RelativisticJetState {
    fn default() -> Self {
        Self::pulsar(0.00622)
    }
}

impl RelativisticJetState {
    /// Preset calibrated for high-frequency millisecond pulsars (e.g. PSR B1257+12 "Lich").
    pub fn pulsar(period_s: f32) -> Self {
        Self {
            lorentz_factor: 8.5,
            opening_angle_rad: 0.075, // ~4.3 degrees
            jet_length_au: 3.2,
            precession_period_s: (period_s * 480.0).max(1.0),
            precession_angle_rad: 0.12,
            synchrotron_luminosity: 4.5,
            spectral_index: 2.35,
            knot_speed_c: 0.94,
            knot_frequency: 3.5,
            helical_pitch: 5.0,
            doppler_boosting_enabled: true,
            core_color: Vec4::new(0.85, 0.95, 1.0, 1.0), // Violet-white incandescence
            lobe_color: Vec4::new(0.30, 0.65, 1.0, 0.85), // Electric cobalt blue
            is_accreting: false,
            accretion_timer_years: 0.0,
        }
    }

    /// Preset calibrated for ultra-magnetized magnetars (e.g. SGR 1806-20).
    pub fn magnetar() -> Self {
        Self {
            lorentz_factor: 12.0,
            opening_angle_rad: 0.055, // ~3.1 degrees
            jet_length_au: 5.5,
            precession_period_s: 60.0,
            precession_angle_rad: 0.22,
            synchrotron_luminosity: 8.0,
            spectral_index: 2.15,
            knot_speed_c: 0.98,
            knot_frequency: 5.0,
            helical_pitch: 8.0,
            doppler_boosting_enabled: true,
            core_color: Vec4::new(1.0, 0.85, 0.95, 1.0), // Magenta-white starquake
            lobe_color: Vec4::new(0.70, 0.20, 0.90, 0.90), // Deep ultraviolet/purple
            is_accreting: false,
            accretion_timer_years: 0.0,
        }
    }

    /// Preset calibrated for stellar-mass or supermassive black holes / microquasars.
    pub fn black_hole(mass_solar: f64) -> Self {
        let length = if mass_solar > 100.0 { 35.0 } else { 8.0 };
        Self {
            lorentz_factor: 15.0,
            opening_angle_rad: 0.045, // ~2.6 degrees
            jet_length_au: length,
            precession_period_s: 18.0,
            precession_angle_rad: 0.26,
            synchrotron_luminosity: 10.0,
            spectral_index: 2.45,
            knot_speed_c: 0.96,
            knot_frequency: 2.5,
            helical_pitch: 4.0,
            doppler_boosting_enabled: true,
            core_color: Vec4::new(0.95, 0.90, 1.0, 1.0), // Brilliant blazar core
            lobe_color: Vec4::new(0.20, 0.45, 0.95, 0.85), // Synchrotron jet sheath
            is_accreting: false,
            accretion_timer_years: 0.0,
        }
    }

    /// Preset calibrated for JWST Little Red Dot / primordial quasi-stars.
    pub fn quasi_star() -> Self {
        Self {
            lorentz_factor: 18.0,
            opening_angle_rad: 0.065,
            jet_length_au: 45.0,
            precession_period_s: 35.0,
            precession_angle_rad: 0.18,
            synchrotron_luminosity: 14.0,
            spectral_index: 2.25,
            knot_speed_c: 0.97,
            knot_frequency: 4.0,
            helical_pitch: 6.0,
            doppler_boosting_enabled: true,
            core_color: Vec4::new(1.0, 0.80, 0.40, 1.0), // Incandescent gold/amber
            lobe_color: Vec4::new(0.85, 0.35, 0.15, 0.80), // Deep infrared/crimson cocoon
            is_accreting: false,
            accretion_timer_years: 0.0,
        }
    }
}

/// Event triggered when an inner planet enters the expanding Red Giant envelope and is vaporized.
#[derive(Message, Debug, Clone)]
pub struct PlanetaryEngulfmentEvent {
    pub planet_entity: Entity,
    pub planet_name: String,
    pub distance_au: f64,
    pub planet_mass_earth: f64,
}

/// Event triggered when a massive star (>= 8 M_sun) or over-mass White Dwarf (> 1.44 M_sun) explodes.
#[derive(Message, Debug, Clone)]
pub struct SupernovaEvent {
    pub star_entity: Entity,
    pub star_name: String,
    pub initial_mass_solar: f64,
    pub remnant_mass_solar: f64,
    pub remnant_type: BodyType,
    pub shockwave_velocity_km_s: f64,
    pub ejected_metals_solar: f64,
    pub ejected_composition: Composition,
}

/// Atmospheric escape and photoevaporative cometary tail component.
#[derive(Component, Debug, Clone, Copy, PartialEq, Reflect, Serialize, Deserialize)]
pub struct AtmosphericEscapeTail {
    /// Mass loss rate in Earth masses per million years
    pub loss_rate_m_earth_per_myr: f32,
    /// Dynamic tail length in AU (driven by XUV flux and solar wind)
    pub tail_length_au: f32,
    /// Ionization color based on atmospheric composition (cyan for H/He, amber for mineral vapor)
    pub ion_color: Color,
    /// True if planet is actively undergoing hydrodynamic escape
    pub is_active: bool,
}

impl Default for AtmosphericEscapeTail {
    fn default() -> Self {
        Self {
            loss_rate_m_earth_per_myr: 0.0,
            tail_length_au: 0.0,
            ion_color: Color::srgba(0.35, 0.85, 1.0, 0.75),
            is_active: false,
        }
    }
}
