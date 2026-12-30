//! Core types, resources, components, and events for Big Bang & Early Universe Cosmology.

use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// Half-width of the comoving cosmological simulation box in render units (`[-75_000, +75_000]`).
pub const COSMOLOGY_BOX_HALF_EXTENT: f64 = 75_000.0;

/// Physical comoving diameter of the simulated Observable Universe horizon in comoving Mpc
/// (`28,500 cMpc ≈ 93.0 billion comoving light-years`, matching our real Observable Universe).
pub const COSMOLOGY_BOX_SIZE_CMPC: f64 = 28_500.0;

/// Number of deterministic 3D Fourier perturbation modes shared between CPU halo peak detection
/// and the GPU Zel'dovich Cosmic Web compute shader.
pub const COSMOLOGY_MODE_COUNT: usize = 24;

/// Seconds per Julian year (`365.25 * 86400`).
pub const COSMOLOGY_SECONDS_PER_YEAR: f64 = 31_557_600.0;

/// Present-day Cosmic Microwave Background temperature in Kelvin (Fixsen 2009).
pub const CMB_T0_KELVIN: f64 = 2.7255;

/// Tunable $\Lambda\text{CDM}$ cosmological parameters defaulting to Planck 2018 values.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Reflect, Serialize, Deserialize)]
#[reflect(Resource)]
#[serde(default)]
pub struct CosmologyConfig {
    /// Cold dark matter plus baryon density parameter (Planck 2018 with $\sum m_\nu=0.06$ eV: `0.31357`).
    pub omega_m: f64,
    /// Baryon density parameter $\Omega_{b,0}$ (Planck 2018: `0.0493`).
    pub omega_b: f64,
    /// Dark energy density parameter (Planck 2018 with thermal massive neutrinos: `0.684945`).
    pub omega_lambda: f64,
    /// Photon plus massless-equivalent neutrino density $\Omega_{r,0}$ (`9.24e-5`).
    pub omega_r: f64,
    /// Sum of neutrino masses in eV; the background treats three neutrinos as degenerate.
    pub sum_neutrino_mass_ev: f64,
    /// Midpoint of the prescribed hydrogen reionization history in redshift.
    pub reionization_midpoint_redshift: f64,
    /// Width of the prescribed hydrogen reionization tanh history in redshift.
    pub reionization_width_redshift: f64,
    /// Midpoint of the prescribed helium double-ionization history in redshift.
    pub helium_double_ionization_midpoint_redshift: f64,
    /// Width of the prescribed helium double-ionization tanh history in redshift.
    pub helium_double_ionization_width_redshift: f64,
    /// Hubble constant $H_0$ in $\text{km s}^{-1}\text{ Mpc}^{-1}$ (Planck 2018: `67.4`).
    pub h0_km_s_mpc: f64,
    /// Primordial scalar spectral tilt $n_s$ (Planck 2018: `0.965`).
    pub spectral_index_ns: f64,
    /// Dimensionless multiplier on primordial perturbation amplitude $\sigma_8 / A_s$ (`1.0` = Planck).
    pub fluctuation_amp_mult: f64,
    /// Efficiency multiplier on Lyman–Werner ($11.2\text{–}13.6\text{ eV}$) $\text{H}_2$ photodissociation
    /// driving Direct-Collapse Black Hole (DCBH) seeding (`1.0` = fiducial).
    pub lyman_werner_efficiency: f64,
    /// Deterministic PRNG seed for the 3D Gaussian primordial density field.
    pub seed: u64,
    /// Highlights the 3D Cosmic Web filamentary skeleton & boosts dark-matter web contrast.
    pub highlight_cosmic_web: bool,
    /// Locks a false-color Planck $\Delta T / T$ CMB surface-of-last-scattering anisotropy map onto the horizon.
    pub show_cmb_anisotropy_map: bool,
}

impl Default for CosmologyConfig {
    fn default() -> Self {
        Self::planck_2018()
    }
}

impl CosmologyConfig {
    /// Fiducial Planck 2018 flat $\Lambda\text{CDM}$ cosmological parameters.
    #[must_use]
    pub const fn planck_2018() -> Self {
        Self {
            omega_m: 0.31357,
            omega_b: 0.0493,
            omega_lambda: 0.684_945,
            omega_r: 9.24e-5,
            sum_neutrino_mass_ev: 0.06,
            reionization_midpoint_redshift: 7.7,
            reionization_width_redshift: 0.5,
            helium_double_ionization_midpoint_redshift: 3.5,
            helium_double_ionization_width_redshift: 0.5,
            h0_km_s_mpc: 67.4,
            spectral_index_ns: 0.965,
            fluctuation_amp_mult: 1.0,
            lyman_werner_efficiency: 1.0,
            seed: 2026_0001,
            highlight_cosmic_web: false,
            show_cmb_anisotropy_map: false,
        }
    }

    /// Spatial curvature parameter, closing against the present cold-matter, photon, and
    /// thermal-neutrino densities.
    #[must_use]
    pub fn omega_k(&self) -> f64 {
        let omega_gamma = super::friedmann::omega_gamma_today(self);
        let omega_nu = super::friedmann::massive_neutrino_density(self, 1.0);
        1.0 - self.omega_m - self.omega_lambda - omega_gamma - omega_nu
    }

    /// Reduced Hubble parameter $h = H_0 / 100$.
    #[must_use]
    pub fn little_h(&self) -> f64 {
        (self.h0_km_s_mpc / 100.0).max(0.1)
    }

    /// Physical baryon density $\Omega_b h^2$.
    #[must_use]
    pub fn omega_b_h2(&self) -> f64 {
        let h = self.little_h();
        self.omega_b * h * h
    }

    /// Matter–radiation equality redshift $z_{\text{eq}} = \Omega_m / \Omega_r - 1$.
    #[must_use]
    pub fn z_equality(&self) -> f64 {
        (self.omega_m / self.omega_r.max(1e-8) - 1.0).max(0.0)
    }
}

/// Distinct physical epochs of the Big Bang → JWST Little Red Dot simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Reflect, Serialize, Deserialize)]
pub enum CosmologyEpoch {
    /// Slow-roll cosmic inflation & reheating ($t \in [10^{-36}, 10^{-30}]\text{ s}$).
    #[default]
    Inflation,
    /// Quark–gluon plasma, baryogenesis & Big Bang Nucleosynthesis ($10^{-6}\text{ s} \to 20\text{ min}$).
    QuarkGluonAndBbn,
    /// Photon–baryon plasma & Baryon Acoustic Oscillations ($20\text{ min} \to 380\text{ kyr}$, $z > 1300$).
    PhotonBaryonBao,
    /// Hydrogen recombination & Cosmic Microwave Background decoupling ($z \approx 1300 \to 850$).
    RecombinationCmb,
    /// Neutral Cosmic Dark Ages & dark-matter Zel'dovich pancake growth ($z \approx 850 \to 28$).
    DarkAges,
    /// First Population III stars, Pair-Instability SNe & Lyman-UV Reionization ($z \approx 28 \to 12$).
    CosmicDawnPopIII,
    /// Direct-Collapse SMBH seeds & super-Eddington JWST Little Red Dots ($z \approx 12 \to 4.5$).
    LittleRedDotEra,
    /// Closed-universe contraction toward a blueshifted Big Crunch ($H < 0$).
    BigCrunch,
}

impl CosmologyEpoch {
    /// Short human-readable epoch banner title.
    #[must_use]
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Inflation => "SLOW-ROLL INFLATION & REHEATING",
            Self::QuarkGluonAndBbn => "QUARK-GLUON PLASMA & BBN",
            Self::PhotonBaryonBao => "PHOTON-BARYON PLASMA & BAO",
            Self::RecombinationCmb => "HYDROGEN RECOMBINATION & CMB FLASH",
            Self::DarkAges => "COSMIC DARK AGES (ZEL'DOVICH WEB)",
            Self::CosmicDawnPopIII => "COSMIC DAWN (POP-III & REIONIZATION)",
            Self::LittleRedDotEra => "EARLY SMBHs & JWST LITTLE RED DOTS",
            Self::BigCrunch => "CLOSED UNIVERSE — BIG CRUNCH",
        }
    }

    /// Target `log10(cosmic_time_seconds)` for one-click epoch jump pills.
    #[must_use]
    pub const fn jump_log10_seconds(&self) -> f64 {
        match self {
            Self::Inflation => -35.5,
            Self::QuarkGluonAndBbn => 2.25,   // ~3 minutes (peak BBN)
            Self::PhotonBaryonBao => 11.4,    // ~8 kyr (active BAO ripples)
            Self::RecombinationCmb => 13.075, // ~377 kyr (z ~ 1090 CMB flash)
            Self::DarkAges => 14.95,          // ~28 Myr (z ~ 70)
            Self::CosmicDawnPopIII => 15.80,  // ~200 Myr (z ~ 18.5)
            Self::LittleRedDotEra => 16.38,   // ~760 Myr (z ~ 7.0)
            Self::BigCrunch => 17.50,
        }
    }
}

/// Physical formation channel for an early-universe star, IMBH, or Supermassive Black Hole seed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Reflect, Serialize, Deserialize)]
pub enum SmhbSeedChannel {
    /// Rare high-$\sigma$ curvature perturbation collapsing on horizon entry during the radiation era.
    PrimordialBlackHole,
    /// Zero-metallicity Population III star ($60\text{–}280\,M_\odot$) leaving a light $100\text{–}300\,M_\odot$ BH seed.
    #[default]
    PopIIILightSeed,
    /// Dense nuclear star cluster runaway collisions producing a medium $10^3\text{–}5\times 10^3\,M_\odot$ IMBH seed.
    ClusterRunawayMedium,
    /// Lyman–Werner ($J_{21} > J_{\text{crit}}$) $\text{H}_2$-suppressed atomic-cooling halo collapsing
    /// monolithically into a heavy $10^4\text{–}10^5\,M_\odot$ Quasi-Star / JWST Little Red Dot.
    LymanWernerDirectCollapse,
}

impl SmhbSeedChannel {
    /// Human-readable label for inspector and Cosmology Lab telemetry.
    #[must_use]
    pub const fn label(&self) -> &'static str {
        match self {
            Self::PrimordialBlackHole => "Primordial BH (Horizon Collapse)",
            Self::PopIIILightSeed => "Light Seed (Pop-III Remnant)",
            Self::ClusterRunawayMedium => "Medium Seed (Runaway Cluster)",
            Self::LymanWernerDirectCollapse => "Heavy Seed (Lyman-Werner DCBH -> LRD)",
        }
    }
}

/// Deterministic 3D Fourier mode of the inflationary curvature perturbation field.
#[derive(Debug, Clone, Copy, PartialEq, Reflect, Serialize, Deserialize)]
pub struct CosmologyMode {
    /// Wavevector $\mathbf{k}$ in cycles per comoving box.
    pub wavevector: [f32; 3],
    /// Spectral amplitude weighted by $k^{n_s/2} T_{\text{BBKS}}(k)$.
    pub amplitude: f32,
    /// Random Gaussian phase in $[0, 2\pi)$.
    pub phase: f32,
}

/// Pre-identified overdensity peak in the comoving density field that collapses into a halo node.
#[derive(Debug, Clone, PartialEq, Reflect, Serialize, Deserialize)]
pub struct CosmologyHaloNode {
    /// Stable node index in `CosmologyState::halos`.
    pub node_id: u32,
    /// Comoving position inside `[-900, +900]^3` render units.
    pub comoving_pos: DVec3,
    /// Peak dimensionless overdensity significance $\nu = \delta / \sigma$.
    pub sigma_peak: f64,
    /// Spherical-collapse virialization redshift $z_{\text{vir}}$.
    pub collapse_redshift: f64,
    /// Host dark-matter halo mass in $M_\odot$ at virialization.
    pub host_halo_mass_solar: f64,
    /// Assigned astrophysical seeding channel.
    pub seed_channel: SmhbSeedChannel,
    /// Local Lyman–Werner UV intensity $J_{21}$ (in units of $10^{-21}\text{ erg s}^{-1}\text{ cm}^{-2}\text{ Hz}^{-1}\text{ sr}^{-1}$).
    pub lyman_werner_j21: f64,
    /// Whether this halo node has already spawned its ECS body (`Pop-III`, `BH`, or `Little Red Dot`).
    pub has_spawned: bool,
    /// Whether a Pop-III star at this node has already collapsed into its remnant BH seed.
    pub has_collapsed_to_bh: bool,
    /// Spawned ECS entity if present in the active world.
    #[serde(skip)]
    pub entity: Option<Entity>,
}

/// ECS component attached to every body formed in `BigBangCosmology` for inspector & LRD handoff telemetry.
#[derive(Component, Debug, Clone, PartialEq, Reflect, Serialize, Deserialize)]
#[reflect(Component)]
pub struct CosmologicalSeedTelemetry {
    pub node_id: u32,
    pub seed_channel: SmhbSeedChannel,
    pub birth_redshift: f64,
    pub host_halo_mass_solar: f64,
    pub lyman_werner_j21: f64,
    pub hydrogen_column_density_cm2: f64,
    pub is_little_red_dot: bool,
}

/// Live cosmological state resource stepped every frame while `BigBangCosmology` is active.
#[derive(Resource, Debug, Clone, PartialEq, Reflect, Serialize, Deserialize)]
#[reflect(Resource)]
#[serde(default)]
pub struct CosmologyState {
    pub active: bool,
    pub epoch: CosmologyEpoch,
    /// Canonical cosmic proper time represented as $\log_{10}(t / 1\text{ s}) \in [-36.0, +18.0]$.
    pub log10_cosmic_seconds: f64,
    /// Cosmic proper time in years ($t_{\text{sec}} / 3.15576 \times 10^7$).
    pub cosmic_time_years: f64,
    /// Friedmann scale factor $a(t)$ ($a = 1$ today, $a = 1/(1+z)$).
    pub scale_factor: f64,
    /// Cosmological redshift $z = 1/a - 1$.
    pub redshift: f64,
    /// Instantaneous Hubble expansion rate $H(z)$ in $\text{km s}^{-1}\text{ Mpc}^{-1}$ (negative in Big Crunch).
    pub hubble_km_s_mpc: f64,
    /// True once a closed universe ($\Omega_k < 0$) passes maximum expansion and contracts.
    pub is_contracting: bool,
    /// Linear structure growth factor $D(a)$ normalized so $D(a=1) = 1$ for Planck 2018.
    pub growth_factor_d: f64,
    /// CMB photon temperature $T_{\text{CMB}} = 2.7255 (1 + z)$ in Kelvin (clamped above reheating).
    pub cmb_temp_k: f64,
    /// HYREC-2 free electrons per hydrogen nucleus, including primordial helium electrons.
    pub ionization_xe: f64,
    /// Integrated Thomson scattering optical depth $\tau_T(z)$.
    pub thomson_tau: f64,
    /// Comoving BAO sound horizon $r_s(a)$ in comoving Mpc.
    pub sound_horizon_cmpc: f64,
    /// Volume-filling cosmic reionization fraction $Q_{\text{HII}} \in [0, 1]$ for $z < 28$.
    pub reionized_fraction: f64,
    /// Slow-roll inflation e-folds completed $N_e \in [0, 60]$.
    pub inflaton_efolds: f64,
    /// Slow-roll potential parameter $\epsilon_V$.
    pub inflaton_epsilon: f64,
    /// Starobinsky tensor-to-scalar ratio at the CMB pivot, $N_* = 60$ e-folds before inflation ends.
    pub tensor_to_scalar_r: f64,
    /// BBN primordial hydrogen mass fraction $X_{\text{H}}$.
    pub bbn_h_mass_frac: f64,
    /// BBN primordial helium-4 mass fraction $Y_p$.
    pub bbn_he4_mass_frac: f64,
    /// BBN primordial deuterium-to-hydrogen number ratio $\text{D/H}$.
    pub bbn_d_over_h: f64,
    /// BBN primordial lithium-7-to-hydrogen number ratio $^{7}\text{Li/H}$.
    pub bbn_li7_over_h: f64,
    /// Count of spawned Primordial Black Holes.
    pub pbh_count: u32,
    /// Count of spawned Pop-III stars.
    pub pop3_count: u32,
    /// Count of Light-Seed Pop-III remnant black holes.
    pub light_seed_bh_count: u32,
    /// Count of Medium-Seed runaway cluster IMBHs.
    pub medium_seed_bh_count: u32,
    /// Count of Heavy Direct-Collapse BHs (Quasi-Stars / JWST Little Red Dots).
    pub lrd_count: u32,
    /// Highest SMBH core mass formed in the box ($M_\odot$).
    pub max_smbh_mass_solar: f64,
    /// Monotonic generation incremented when modes/halos are regenerated (e.g. parameter reset).
    pub field_generation: u64,
    /// Current expanding 3D visual radius of the observable universe sphere (`15` at singularity -> `40_000`).
    pub universe_visual_radius: f64,
    /// Normalized intensity of the primordial singularity detonation & inflationary flash (`0..1`).
    pub explosion_intensity: f64,
    /// Pending handoff override when zooming from a formed LRD into system-scale `LittleRedDot`.
    pub pending_lrd_zoom: Option<LrdZoomHandoff>,
    /// Deterministic 3D Fourier perturbation modes shared with the GPU Cosmic Web kernel.
    pub modes: Vec<CosmologyMode>,
    /// Overdensity halo nodes in the comoving box.
    pub halos: Vec<CosmologyHaloNode>,
}

/// Carries a selected Little Red Dot's evolved core and cocoon masses into the 60 AU `LittleRedDot` view.
#[derive(Debug, Clone, Copy, PartialEq, Reflect, Serialize, Deserialize)]
pub struct LrdZoomHandoff {
    pub bh_mass_solar: f64,
    pub cocoon_mass_solar: f64,
    pub birth_redshift: f64,
    pub host_halo_mass_solar: f64,
}

impl Default for CosmologyState {
    fn default() -> Self {
        Self {
            active: false,
            epoch: CosmologyEpoch::Inflation,
            log10_cosmic_seconds: -36.0,
            cosmic_time_years: 1.0e-36 / COSMOLOGY_SECONDS_PER_YEAR,
            scale_factor: 1.0e-28,
            redshift: 1.0e28,
            hubble_km_s_mpc: 67.4,
            is_contracting: false,
            growth_factor_d: 0.0,
            cmb_temp_k: 1.0e28,
            ionization_xe: 1.0,
            thomson_tau: 100.0,
            sound_horizon_cmpc: 0.0,
            reionized_fraction: 0.0,
            inflaton_efolds: 0.0,
            inflaton_epsilon: 0.0002,
            tensor_to_scalar_r: 12.0 / (60.0 * 60.0),
            bbn_h_mass_frac: 1.0,
            bbn_he4_mass_frac: 0.0,
            bbn_d_over_h: 0.0,
            bbn_li7_over_h: 0.0,
            pbh_count: 0,
            pop3_count: 0,
            light_seed_bh_count: 0,
            medium_seed_bh_count: 0,
            lrd_count: 0,
            max_smbh_mass_solar: 0.0,
            field_generation: 0,
            universe_visual_radius: 1.0e-6,
            explosion_intensity: 0.0,
            pending_lrd_zoom: None,
            modes: Vec::new(),
            halos: Vec::new(),
        }
    }
}

/// Attached to young protogalactic stars orbiting a cosmological SMBH / Little Red Dot host.
#[derive(Component, Debug, Clone, Copy, PartialEq, Reflect, Serialize, Deserialize)]
#[reflect(Component)]
pub struct ProtogalacticOrbitStar {
    pub host_node_id: u32,
    pub semi_major_radius: f64,
    pub inclination_rad: f64,
    pub asc_node_rad: f64,
    pub phase_rad: f64,
    pub angular_speed_rad_per_sec: f64,
}

/// Message requesting an instant jump to a target cosmological epoch in `BigBangCosmology`.
#[derive(Event, Message, Debug, Clone, Copy)]
pub struct CosmologyJumpEpochEvent(pub CosmologyEpoch);

/// Message requesting a seamless zoom from a selected cosmological Little Red Dot into the
/// 60 AU system-scale `ScenarioPreset::LittleRedDot` simulation.
#[derive(Event, Message, Debug, Clone, Copy)]
pub struct ZoomIntoLittleRedDotEvent {
    pub bh_mass_solar: f64,
    pub cocoon_mass_solar: f64,
    pub birth_redshift: f64,
    pub host_halo_mass_solar: f64,
}
