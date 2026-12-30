//! Descriptive metadata, save slugs, and initial stellar ages for [`ScenarioPreset`].

use super::ScenarioPreset;

impl ScenarioPreset {
    /// Baseline stellar age offset in years for mature astrophysical presets so 4.5+ Gyr stars
    /// do not start in 100 Myr T-Tauri XUV coronal saturation at `sim_time.elapsed_years = 0`.
    pub fn initial_stellar_age_yr(&self) -> f64 {
        match self {
            ScenarioPreset::AccretionDiskGenesis
            | ScenarioPreset::Pds70MoonFactory
            | ScenarioPreset::MolecularCloudCluster
            | ScenarioPreset::LittleRedDot
            | ScenarioPreset::HotJupiterMigration
            | ScenarioPreset::BigBangCosmology
            | ScenarioPreset::FirstGalaxies => 0.0,
            ScenarioPreset::Trappist1System => 7.6e9,
            ScenarioPreset::AlphaCentauriTriple => 5.0e9,
            ScenarioPreset::DyingSunExodus => 1.05e10,
            ScenarioPreset::Kepler16Circumbinary => 2.0e9,
            ScenarioPreset::SolarNebulaMmsn
            | ScenarioPreset::RoguePlanetFlyby
            | ScenarioPreset::KozaiLidovTriple
            | ScenarioPreset::PulsarSystem
            | ScenarioPreset::MagnetarOutburst
            | ScenarioPreset::RelativisticBinary
            | ScenarioPreset::SagittariusAStar
            | ScenarioPreset::GalacticCollision
            | ScenarioPreset::TidalDisruptionEvent
            | ScenarioPreset::StellarFlybyDiskTheft
            | ScenarioPreset::BinaryWhiteDwarfTypeIa
            | ScenarioPreset::NeutronStarBlackHoleMerger => 4.5e9,
            ScenarioPreset::GlobularClusterCoreCollapse => 1.2e10,
            ScenarioPreset::DegenerateBlackHoleEra => 1.0e14,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            ScenarioPreset::GalacticCollision => "N-Body Galaxy Merger",
            ScenarioPreset::SolarNebulaMmsn => "Hayashi Solar Nebula",
            ScenarioPreset::AccretionDiskGenesis => "Disk Genesis (Organic Planet Formation)",
            ScenarioPreset::Trappist1System => "TRAPPIST-1 (7 Resonant Earths)",
            ScenarioPreset::Kepler16Circumbinary => "Kepler-16 (Circumbinary Binary)",
            ScenarioPreset::HotJupiterMigration => "Hot Jupiter Migration",
            ScenarioPreset::RoguePlanetFlyby => "Rogue Planet Flyby",
            ScenarioPreset::LittleRedDot => "JWST Little Red Dot (Black Hole Star)",
            ScenarioPreset::PulsarSystem => "PSR B1257+12 (Pulsar & Zombie Planets)",
            ScenarioPreset::MagnetarOutburst => "SGR 1806-20 (Magnetar Giant Flare)",
            ScenarioPreset::RelativisticBinary => "PSR B1913+16 (Relativistic Binary)",
            ScenarioPreset::KozaiLidovTriple => "HD 80606 (Kozai-Lidov Triple)",
            ScenarioPreset::SagittariusAStar => "Sagittarius A* & S-Stars (Galactic Center)",
            ScenarioPreset::MolecularCloudCluster => "GMC Cluster (Jeans Instability)",
            ScenarioPreset::TidalDisruptionEvent => "Tidal Disruption Spaghetti",
            ScenarioPreset::StellarFlybyDiskTheft => "Stellar Flyby Disk Theft (Sedna Encounter)",
            ScenarioPreset::Pds70MoonFactory => "PDS 70 (Circumplanetary Moon Factory)",
            ScenarioPreset::AlphaCentauriTriple => "Alpha Centauri AB + Proxima Triple",
            ScenarioPreset::DyingSunExodus => "Dying Sun: Billion-Year Exodus",
            ScenarioPreset::BinaryWhiteDwarfTypeIa => "Binary White Dwarf Merger (Type Ia)",
            ScenarioPreset::NeutronStarBlackHoleMerger => "NS–BH Tidal Merger (Kilonova + GRB)",
            ScenarioPreset::BigBangCosmology => "Big Bang, Inflation & Little Red Dots",
            ScenarioPreset::FirstGalaxies => "First Galaxies (z = 6 → 1 Mergers)",
            ScenarioPreset::GlobularClusterCoreCollapse => "Globular Cluster Core Collapse",
            ScenarioPreset::DegenerateBlackHoleEra => "Degenerate & Black Hole Era",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            ScenarioPreset::GalacticCollision => {
                "Witness the collision of two massive 100,000 N-body star clusters bound by dark matter."
            }
            ScenarioPreset::SolarNebulaMmsn => {
                "Default 4.5 Gyr Hayashi Minimum Mass Solar Nebula (MMSN) with central protostar and 10 protoplanetary embryos."
            }
            ScenarioPreset::AccretionDiskGenesis => {
                "Pristine Class II T-Tauri disk without starter planets. SPH viscous gas aerodynamic drag, water ice snow line trap (2.7 AU), and electrostatic coagulation build planets organically."
            }
            ScenarioPreset::Trappist1System => {
                "Ultracool M-dwarf (0.09 M☉) with 7 Earth-sized terrestrial worlds in a compact resonant Laplace chain (3 habitable)."
            }
            ScenarioPreset::Kepler16Circumbinary => {
                "Tatooine-like circumbinary system with K/M-dwarf binary pair and a Saturn-mass circumbinary giant at 0.70 AU."
            }
            ScenarioPreset::HotJupiterMigration => {
                "Massive gas giant (1.4 M_Jup) undergoing Type II disk torque inward migration from 5.2 AU down to 0.045 AU."
            }
            ScenarioPreset::RoguePlanetFlyby => {
                "A 3.5 M_Jup interstellar rogue planet screaming through the solar system at 38 km/s, scattering orbits."
            }
            ScenarioPreset::LittleRedDot => {
                "Cosmic Dawn (z ~ 8.5): A 400,000 M☉ (100,000 M☉-class) supermassive black hole seed encased in a dense, dust-free primordial hydrogen gas cocoon spanning 60 AU."
            }
            ScenarioPreset::PulsarSystem => {
                "Millisecond pulsar (1.40 M☉, 6.22 ms relativistic spin) with 3 confirmed zombie exoplanets (Draugr, Poltergeist, Phobetor) and an irradiated post-supernova fallback disk."
            }
            ScenarioPreset::MagnetarOutburst => {
                "Ultra-magnetized 10¹⁵ Gauss magnetar (SGR 1806-20) with starquake crustal fractures, glowing magnetic arches, an LBV hypergiant companion, and relativistic ejecta."
            }
            ScenarioPreset::RelativisticBinary => {
                "Hulse-Taylor binary pulsar with a 1.44 M☉ pulsar and 1.38 M☉ companion neutron star in an eccentric 0.013 AU orbit, exhibiting 4.22°/yr periastron advance and GW inspiral decay."
            }
            ScenarioPreset::KozaiLidovTriple => {
                "Hierarchical triple system: G-dwarf primary, inner giant inclined at 68°, and distant M-dwarf companion driving secular eccentricity pumping (e -> 0.88) and tidal migration."
            }
            ScenarioPreset::SagittariusAStar => {
                "Supermassive black hole Sgr A* (4.3×10⁶ M☉) with the relativistic S-star cluster (S2, S4714 at 8% c, S62, S29, S38) and the tidally sheared G2 cloud."
            }
            ScenarioPreset::MolecularCloudCluster => {
                "Cold pre-stellar molecular cloud core (24 M☉, 1100 AU) undergoing turbulent Jeans instability collapse, birthing an open cluster of protostellar seeds and galactic spiral arms."
            }
            ScenarioPreset::TidalDisruptionEvent => {
                "A doomed red giant star on a highly elliptical orbit plunges inside the Roche limit of a Supermassive Black Hole, triggering a violent Tidal Disruption Event (TDE)."
            }
            ScenarioPreset::StellarFlybyDiskTheft => {
                "An inclined (16°) hyperbolic 4.2 M☉ B-star approaches from 260 AU and sweeps past a young 1.0 M☉ star's rich 65 AU outer disk at 34 AU, tearing out tidal spiral arms, detaching Sedna-like orbits, and stealing a captured disk."
            }
            ScenarioPreset::Pds70MoonFactory => {
                "ALMA-imaged K7 T-Tauri star (0.76 M☉) with an 18–42 AU resonant cavity carved by PDS 70b (3.2 M_Jup) and PDS 70c (5.5 M_Jup), hosting active circumplanetary moon-forming sub-disks."
            }
            ScenarioPreset::AlphaCentauriTriple => {
                "Our nearest interstellar neighbor: eccentric G2V/K1V binary Alpha Centauri AB (23.4 AU, e=0.518, 79.9 yr) with S-type habitable worlds and distant M5.5V flare star Proxima Centauri hosting Proxima b & d."
            }
            ScenarioPreset::DyingSunExodus => {
                "An aging 1.0 M☉ subgiant Sun enters accelerated Red Giant ascent (2.2 → 180 L☉). As Earth's oceans boil and the Habitable Zone sweeps past Jupiter and Saturn, Europa and Titan thaw into temperate ocean worlds for humanity's outward exodus."
            }
            ScenarioPreset::BinaryWhiteDwarfTypeIa => {
                "Double-degenerate CO white dwarf binary (0.85 M☉ + 0.72 M☉ > 1.44 M☉ Chandrasekhar limit) inspiraling via Peters GW decay with active Roche-lobe overflow into a complete zero-remnant Type Ia thermonuclear supernova."
            }
            ScenarioPreset::NeutronStarBlackHoleMerger => {
                "Magnetized 1.45 M☉ neutron star inspiraling into a rapidly spinning 7.5 M☉ Kerr black hole (a* = 0.88): live GW chirp, tidal disruption outside ISCO, collimated short-GRB polar jets, and an r-process kilonova fireball."
            }
            ScenarioPreset::BigBangCosmology => {
                "93 Gly ΛCDM Observable Universe from Slow-Roll Inflation (10⁻³⁶ s), BBN & Saha Recombination (z=1090 CMB flash) through 3D Cosmic Web collapse, Pop-III Dawn, and JWST Little Red Dots."
            }
            ScenarioPreset::FirstGalaxies => {
                "Direct sequel to the Big Bang (z = 6 → 1): three merging protogalactic SMBH & Little Red Dot quasar nuclei carrying rotating Pop-II/III starburst disks, tidal bridges, and collimated quasar outflows."
            }
            ScenarioPreset::GlobularClusterCoreCollapse => {
                "Dense 64-body 3D Plummer globular cluster undergoing gravothermal catastrophe: Chandrasekhar mass segregation, blue straggler mergers, hypervelocity runaway ejections, and central IMBH growth."
            }
            ScenarioPreset::DegenerateBlackHoleEra => {
                "Far-future deep-time cosmology (10¹⁴ → 10¹⁰⁰+ yr): cooling white dwarfs crystallizing into black dwarfs & Iron Stars, rogue brown-dwarf collision ignitions, and accelerated Hawking evaporation flashes."
            }
        }
    }

    /// Clean filename slug for scenario-specific multi-save slots (e.g. `"trappist1"`).
    pub fn save_slot_slug(&self) -> &'static str {
        match self {
            ScenarioPreset::GalacticCollision => "galactic_collision",
            ScenarioPreset::SolarNebulaMmsn => "solar",
            ScenarioPreset::AccretionDiskGenesis => "disk_genesis",
            ScenarioPreset::Trappist1System => "trappist1",
            ScenarioPreset::Kepler16Circumbinary => "kepler16",
            ScenarioPreset::HotJupiterMigration => "hot_jupiter",
            ScenarioPreset::RoguePlanetFlyby => "rogue_flyby",
            ScenarioPreset::LittleRedDot => "little_red_dot",
            ScenarioPreset::PulsarSystem => "pulsar_system",
            ScenarioPreset::MagnetarOutburst => "magnetar",
            ScenarioPreset::RelativisticBinary => "relativistic_binary",
            ScenarioPreset::KozaiLidovTriple => "kozai_triple",
            ScenarioPreset::SagittariusAStar => "sgr_a_star",
            ScenarioPreset::MolecularCloudCluster => "molecular_cloud",
            ScenarioPreset::TidalDisruptionEvent => "tidal_disruption",
            ScenarioPreset::StellarFlybyDiskTheft => "stellar_flyby_theft",
            ScenarioPreset::Pds70MoonFactory => "pds70_moon_factory",
            ScenarioPreset::AlphaCentauriTriple => "alpha_centauri_triple",
            ScenarioPreset::DyingSunExodus => "dying_sun",
            ScenarioPreset::BinaryWhiteDwarfTypeIa => "binary_wd_type_ia",
            ScenarioPreset::NeutronStarBlackHoleMerger => "ns_bh_merger",
            ScenarioPreset::BigBangCosmology => "big_bang_cosmology",
            ScenarioPreset::FirstGalaxies => "first_galaxies",
            ScenarioPreset::GlobularClusterCoreCollapse => "globular_cluster",
            ScenarioPreset::DegenerateBlackHoleEra => "degenerate_black_hole_era",
        }
    }

    /// Compact badge label for save-slot cards and HUD pills.
    pub fn short_label(&self) -> &'static str {
        match self {
            ScenarioPreset::GalacticCollision => "Galaxy Merger",
            ScenarioPreset::SolarNebulaMmsn => "Solar Nebula",
            ScenarioPreset::AccretionDiskGenesis => "Disk Genesis",
            ScenarioPreset::Trappist1System => "TRAPPIST-1",
            ScenarioPreset::Kepler16Circumbinary => "Kepler-16",
            ScenarioPreset::HotJupiterMigration => "Hot Jupiter",
            ScenarioPreset::RoguePlanetFlyby => "Rogue Flyby",
            ScenarioPreset::LittleRedDot => "Little Red Dot",
            ScenarioPreset::PulsarSystem => "PSR B1257+12",
            ScenarioPreset::MagnetarOutburst => "Magnetar",
            ScenarioPreset::RelativisticBinary => "Relativistic Binary",
            ScenarioPreset::KozaiLidovTriple => "Kozai-Lidov",
            ScenarioPreset::SagittariusAStar => "Sgr A*",
            ScenarioPreset::MolecularCloudCluster => "GMC Cluster",
            ScenarioPreset::TidalDisruptionEvent => "TDE",
            ScenarioPreset::StellarFlybyDiskTheft => "Flyby Disk Theft",
            ScenarioPreset::Pds70MoonFactory => "PDS 70",
            ScenarioPreset::AlphaCentauriTriple => "Alpha Centauri",
            ScenarioPreset::DyingSunExodus => "Dying Sun",
            ScenarioPreset::BinaryWhiteDwarfTypeIa => "WD Type Ia",
            ScenarioPreset::NeutronStarBlackHoleMerger => "NS–BH Merger",
            ScenarioPreset::BigBangCosmology => "Big Bang",
            ScenarioPreset::FirstGalaxies => "First Galaxies",
            ScenarioPreset::GlobularClusterCoreCollapse => "Globular Cluster",
            ScenarioPreset::DegenerateBlackHoleEra => "Degenerate Era",
        }
    }
}
