use crate::simulation::geology::types::EpochTargetPlanet;

use super::types::{ControlsDrawerTab, InspectorTab, UiButtonAction};

impl UiButtonAction {
    /// Returns the HUD hover tooltip text associated with this UI button action.
    pub fn tooltip_description(&self) -> &'static str {
        self.time_and_scenario_tooltip()
            .or_else(|| self.selector_and_builder_tooltip())
            .or_else(|| self.panels_and_geology_tooltip())
            .or_else(|| science_drawer_tooltip(self))
            .or_else(|| self.view_and_body_manipulation_tooltip())
            .or_else(|| self.biosphere_and_volatiles_tooltip())
            .or_else(|| chrome_saves_and_inspector_tooltip(self))
            .unwrap_or("")
    }

    fn time_and_scenario_tooltip(&self) -> Option<&'static str> {
        Some(match self {
            UiButtonAction::TimePause => {
                "[Space]: Pause or resume continuous orbital physics flow."
            }
            UiButtonAction::TimeToggleDirection => {
                "Toggle time direction between Forward (▶ FWD) and Reverse (◀ REV) at any selected speed."
            }
            UiButtonAction::TimeSpeedRealtime => "[1]: 1:1 Real-time progression (1s = 1s).",
            UiButtonAction::TimeSpeed1Min => {
                "[9] or [S-1]: 1 second = 1 minute simulation time (60x real-time)."
            }
            UiButtonAction::TimeSpeed5Min => {
                "[0] or [S-2]: 1 second = 5 minutes simulation time (300x real-time)."
            }
            UiButtonAction::TimeSpeed6Hr => {
                "[S-3]: 1 second = 6 hours simulation time (21,600x real-time)."
            }
            UiButtonAction::TimeSpeed12Hr => {
                "[S-4]: 1 second = 12 hours simulation time (43,200x real-time)."
            }
            UiButtonAction::TimeSpeed24Hr => {
                "[S-5]: 1 second = 24 hours / 1 day simulation time (86,400x real-time)."
            }
            UiButtonAction::TimeSpeed72Hr => {
                "[S-6]: 1 second = 72 hours / 3 days simulation time (259,200x real-time)."
            }
            UiButtonAction::TimeSpeed1 => "[2]: 1.0x Orbital flow speed (1s = 11.0 days).",
            UiButtonAction::TimeSpeed100 => "[4]: 100x Accelerated time progression (~3.0 yr/sec).",
            UiButtonAction::TimeSpeed10k => {
                "[6]: 10,000x High-speed planetary accretion flow (~300 yr/sec)."
            }
            UiButtonAction::TimeSpeed1M => {
                "[8]: 1,000,000x Deep astronomical time-warp (~30 kyr/sec)."
            }
            UiButtonAction::LoadScenarioSolar => {
                "[F1]: Reset to standard 4.5 Gyr Hayashi Solar Nebula MMSN with central protostar and 10 embryos."
            }
            UiButtonAction::LoadScenarioGenesis => {
                "[S-F1]: Load Protoplanetary Disk Genesis: SPH viscous gas, aerodynamic drag, snow line trap & organic planet formation."
            }
            UiButtonAction::LoadScenarioTrappist => {
                "[F2]: Load TRAPPIST-1 ultracool red dwarf system with 7 resonant Earths (3 in Habitable Zone)."
            }
            UiButtonAction::LoadScenarioKepler16 => {
                "[F3]: Load Kepler-16 'Tatooine' circumbinary system with K/M binary star pair and giant planet."
            }
            UiButtonAction::LoadScenarioHotJupiter => {
                "[F4]: Load Hot Jupiter inward migration scenario (Type II disk migration from 5.2 AU -> 0.045 AU)."
            }
            UiButtonAction::LoadScenarioRoguePlanet => {
                "[F5]: Load Rogue Planet Flyby scenario (Hyperbolic 3.5 M_Jup interloper scattering the solar system)."
            }
            UiButtonAction::LoadScenarioLittleRedDot => {
                "[F6]: Load JWST Little Red Dot (100,000 M☉ Black Hole Star encased in 60 AU hydrogen cocoon)."
            }
            UiButtonAction::LoadScenarioPulsar => {
                "[F7]: Load PSR B1257+12 (Millisecond pulsar Lich with 3 confirmed zombie exoplanets)."
            }
            UiButtonAction::LoadScenarioMagnetar => {
                "[F9]: Load SGR 1806-20 (Ultra-magnetized 10¹⁵ G magnetar with starquake flares & companion)."
            }
            UiButtonAction::LoadScenarioRelativisticBinary => {
                "[F10]: Load PSR B1913+16 Hulse-Taylor relativistic binary pulsar and gravitational waves."
            }
            UiButtonAction::LoadScenarioKozaiTriple => {
                "[F11]: Load HD 80606 Kozai-Lidov hierarchical triple secular resonance and tidal migration."
            }
            UiButtonAction::LoadScenarioSagittariusAStar => {
                "[F10]: Load Sagittarius A* supermassive black hole (4.3×10⁶ M☉) with relativistic S-star cluster."
            }
            UiButtonAction::LoadScenarioMolecularCloud => {
                "Load Giant Molecular Cloud (24 M☉) Jeans instability cluster collapse with 10 protostellar seeds."
            }
            UiButtonAction::LoadScenarioGalacticCollision => {
                "Load Milkomeda Galactic Collision: N-Body Galaxy merger with Dark Matter Halos and 200,000 stars."
            }
            UiButtonAction::LoadScenarioTidalDisruption => {
                "Load Tidal Disruption Event: Sun-like star plunging inside a supermassive black hole's tidal radius."
            }
            UiButtonAction::LoadScenarioStellarFlybyTheft => {
                "Load Stellar Flyby Disk Theft: Close encounter stripping outer protoplanetary disk material and scattering planets."
            }
            UiButtonAction::LoadScenarioPds70MoonFactory => {
                "Load PDS 70 Moon Factory: Young circumplanetary disk actively accreting exomoons around proto-gas giants."
            }
            UiButtonAction::LoadScenarioAlphaCentauriTriple => {
                "Load Alpha Centauri AB + Proxima: Hierarchical triple-star system with inner binary and distant red dwarf."
            }
            UiButtonAction::LoadScenarioDyingSunExodus => {
                "Load Dying Sun Exodus: Aging red-giant host star expanding toward inner worlds as civilizations prepare to evacuate."
            }
            UiButtonAction::LoadScenarioBinaryWhiteDwarfTypeIa => {
                "Load Binary White Dwarf Type Ia: Compact degenerate pair spiraling together toward Chandrasekhar detonation."
            }
            UiButtonAction::LoadScenarioNeutronStarBlackHoleMerger => {
                "Load Neutron Star–Black Hole Merger: Relativistic inspiral with gravitational-wave chirp and kilonova ejecta."
            }
            UiButtonAction::LoadScenarioBigBangCosmology
            | UiButtonAction::LoadScenarioFirstGalaxies
            | UiButtonAction::LoadScenarioGlobularClusterCoreCollapse
            | UiButtonAction::LoadScenarioDegenerateBlackHoleEra => {
                return extra_cosmic_scenario_tooltip(self);
            }
            _ => return None,
        })
    }

    fn selector_and_builder_tooltip(&self) -> Option<&'static str> {
        Some(match self {
            UiButtonAction::SelectEntity(_) => "Focus and inspect this celestial body.",
            UiButtonAction::SelectStar => {
                "Select the central star to inspect solar mass, temperature, and corona."
            }
            UiButtonAction::SelectMercury => "Select the innermost rocky terrestrial planet.",
            UiButtonAction::SelectEarth => "Select the habitable-zone terrestrial planet.",
            UiButtonAction::SelectJupiter => "Select the dominant outer gas giant planet.",
            UiButtonAction::SelectKuiper => "Select the outermost icy Kuiper belt planetesimal.",
            UiButtonAction::CycleTarget => {
                "[Tab]: Cycle camera focus through all active celestial bodies."
            }
            UiButtonAction::ToggleMinimizeQuickBar => {
                "[H]: Minimize or expand the top celestial body shortcut bar."
            }
            UiButtonAction::ToggleMinorBodies => {
                "Toggle visibility of minor asteroids and planetesimals."
            }
            UiButtonAction::ToggleBelt(zone) => zone.title(),
            UiButtonAction::ExpandAllBelts => {
                "Expand all astronomical belt groups in the quick selector."
            }
            UiButtonAction::CollapseAllBelts => {
                "Contract all astronomical belt groups into compact summary counts."
            }
            UiButtonAction::ToggleEmbryos => "Toggle visibility of protoplanetary embryos.",
            UiButtonAction::SpawnOortCloudSwarm => {
                "[Shift+O]: Procedurally populate the isotropic Hills (200-2,000 AU) and Outer Oort (2,000-25,000 AU) cometary swarm."
            }
            UiButtonAction::TogglePlanetBuilder => {
                "[P]: Open or close the interactive Planet Builder & Spawner panel."
            }
            UiButtonAction::BuilderSelectPreset(_) => {
                "Load this physical planetary archetype preset into the Planet Builder."
            }
            UiButtonAction::BuilderMassStep(s) => {
                if *s > 0 {
                    "Scale up target world mass."
                } else {
                    "Scale down target world mass."
                }
            }
            UiButtonAction::BuilderDistanceStep(s) => {
                if *s > 0 {
                    "Increase target orbital semi-major axis (radius in AU)."
                } else {
                    "Decrease target orbital semi-major axis (radius in AU)."
                }
            }
            UiButtonAction::BuilderCycleEccentricity => {
                "Cycle orbital eccentricity between Circular (0.00), Moderate (0.15), High (0.60), and Hyperbolic (1.25)."
            }
            UiButtonAction::BuilderCycleComposition => {
                "Cycle composition fractions (Rocky, Oceanic Ice, Metal Core, Gas Giant)."
            }
            UiButtonAction::BuilderToggleClickSpawn => {
                "Toggle Click-to-Place mode: click anywhere in 3D space to place your custom body in the focused body's orbital frame."
            }
            UiButtonAction::BuilderExecuteSpawn => {
                "Spawn the configured celestial world into orbit immediately!"
            }
            UiButtonAction::SpawnSubRocheMoon => {
                "Spawn a volatile-rich moon directly inside the selected planet's fluid Roche limit to trigger tidal shredding and ring creation!"
            }
            _ => return None,
        })
    }

    fn panels_and_geology_tooltip(&self) -> Option<&'static str> {
        Some(match self {
            UiButtonAction::ToggleTelemetryPanel => {
                "[F10]: Open or close the planetary climate & habitability telemetry graphing panel."
            }
            UiButtonAction::ToggleTrophiesPanel => {
                "🏆 Trophies: View unlocked scientific milestones and scenario achievements."
            }
            UiButtonAction::ToggleTechTreePanel => {
                "🔬 Tech Tree [Shift-T]: Research advanced propulsion, terraforming tools, and megastructures."
            }
            UiButtonAction::ToggleCampaignPanel => {
                "🎯 Campaign [Shift-M]: Goal-oriented astrophysics missions and scenario challenges."
            }
            UiButtonAction::ToggleCampaignTracker => {
                "Minimize or expand the on-screen campaign mission objectives tracker."
            }
            UiButtonAction::StartCampaignMission(_) => {
                "Launch this goal-oriented scenario challenge."
            }
            UiButtonAction::ClaimCampaignReward => {
                "Claim Science Data bounty for completing the campaign mission."
            }
            UiButtonAction::AbandonCampaignMission => {
                "Abort active campaign mission and return to sandbox."
            }
            UiButtonAction::ResearchTech(_) => {
                "Research and unlock this advanced scientific capability using accumulated Science Data."
            }
            UiButtonAction::ToggleGameMode => {
                "Switch between Sandbox (unrestricted tools) and Progression Mode (tech-gated capabilities & mastery rank)."
            }
            UiButtonAction::ToggleHazardsPanel => {
                "⚡ Hazards [Shift-H]: Trigger deep-space cosmic hazards and deploy planetary defense countermeasures."
            }
            UiButtonAction::TriggerCosmicHazard(h) => h.title(),
            UiButtonAction::ToggleAutoHazards => {
                "Toggle stochastic background generation of deep-space cosmic hazards."
            }
            UiButtonAction::FocusActiveCrisis => {
                "Focus camera and selection directly onto the incoming cosmic crisis threat."
            }
            UiButtonAction::ExecuteCrisisCountermeasure => {
                "Deploy the recommended active planetary defense countermeasure against the current crisis."
            }
            UiButtonAction::DeployPlanetaryDefense(kind) => match kind {
                crate::simulation::events::CrisisCountermeasureKind::LaunchKineticDeflector => {
                    "Launch a kinetic impactor salvo to knock Planet-Killer asteroids or comets off collision course."
                }
                crate::simulation::events::CrisisCountermeasureKind::ActivateShieldOverdrive => {
                    "Overcharge magnetospheric dipole shields for 28s to deflect GRBs and Superflares."
                }
                crate::simulation::events::CrisisCountermeasureKind::DeployClimateStabilizer => {
                    "Deploy orbital climate mirrors & dust scrubbers for 32s to neutralize Great Filter runaway."
                }
            },
            UiButtonAction::CycleTonemappingMode => {
                "🎨 Tonemapping [Shift-C]: Cycle screen post-processing display curves (AgX -> ACES -> Reinhard)."
            }
            UiButtonAction::SelectTelemetryMetric(_) => {
                "Switch active telemetry graph metric (Habitability, Temperature, Ocean, Pressure, Orbit)."
            }
            UiButtonAction::ExportTelemetryCsv => {
                "Export current planetary telemetry history to a standard CSV file in ./exports/."
            }
            UiButtonAction::ToggleEpochScrubberPanel => {
                "[F11]: Open or close the deep geological epoch scrubber and continental drift timeline."
            }
            UiButtonAction::SelectEpochTargetPlanet(planet) => match planet {
                EpochTargetPlanet::Earth => {
                    "Switch epoch scrubber to Earth's 4.56 Gyr geological history."
                }
                EpochTargetPlanet::Mars => {
                    "Switch epoch scrubber to Mars's Noachian & Amazonian planetary history."
                }
                EpochTargetPlanet::Venus => {
                    "Switch epoch scrubber to Venus's temperate ocean & runaway greenhouse history."
                }
            },
            UiButtonAction::ScrubToEpoch(epoch) => epoch.supercontinent_name(),
            UiButtonAction::ScrubTimeStep(myr) => {
                if *myr > 0 {
                    "Advance geological timeline into the future."
                } else {
                    "Step geological timeline backwards in deep time."
                }
            }
            UiButtonAction::ToggleScrubAutoAdvance => {
                "Toggle continuous simulation time auto-advance for the geological clock."
            }
            _ => return None,
        })
    }

    fn view_and_body_manipulation_tooltip(&self) -> Option<&'static str> {
        Some(match self {
            UiButtonAction::ToggleOrbitMode => {
                "[Y]: Cycle orbit trails (All -> Selected Target Only -> Hidden)."
            }
            UiButtonAction::CycleOverlayMode => {
                "[V]: Cycle diagnostic HUD overlays (Natural Color -> Spectral Temperature -> Hill Spheres & Gaps)."
            }
            UiButtonAction::CycleParticleDensity => {
                "Cycle GPU particle swarm density preset (100k Standard -> 250k High -> 500k Ultra)."
            }
            UiButtonAction::ToggleTractor => {
                "[T]: Toggles Gravitational Tractor Beam to pull particles & planetesimals."
            }
            UiButtonAction::ToggleTrajectoryPredictor => {
                "[N]: Toggle real-time trajectory prediction and close-encounter / impact warning reticles."
            }
            UiButtonAction::ToggleLagrangePoints => {
                "[Shift-L]: Toggle gravitational Lagrange libration points (L1-L5) and Hill sphere wireframe."
            }
            UiButtonAction::ToggleHabitableZone => {
                "[Shift-Z]: Toggle circumstellar Habitable Zone (Conservative & Optimistic) and Water Ice Frost Line."
            }
            UiButtonAction::ToggleAtmospheres => {
                "[Shift-A]: Strip or restore planetary atmospheres and gas giant envelopes to inspect rocky/metallic/icy interiors beneath."
            }
            UiButtonAction::ToggleClouds => {
                "[Shift-W]: Hide or restore cloud decks while keeping planetary atmospheres, Rayleigh skies, and deep gas bands visible."
            }
            UiButtonAction::ToggleHrDiagram => {
                "[Shift-R]: Open or close the interactive Hertzsprung–Russell Stellar Evolution Diagram window."
            }
            UiButtonAction::ToggleMinimizeHrDiagram => {
                "Minimize or restore the Hertzsprung–Russell Stellar Evolution panel."
            }
            UiButtonAction::ObservatoryNextAgendaTarget => {
                "Select the next discovered exoplanet candidate in the Observatory Science Agenda."
            }
            UiButtonAction::ObservatoryCycleFollowUpMode => {
                "Cycle follow-up instrument mode (Deep Transit 18h → High-Res RV 24h → Transmission Spectroscopy 30h)."
            }
            UiButtonAction::ObservatoryStartFollowUp => {
                "Spend recharging telescope hours to run a follow-up observation on the selected candidate, reducing uncertainty and resolving or overturning its hypothesis."
            }
            UiButtonAction::ToggleObservatoryPanel => {
                "[Shift-B]: Open or close the Exoplanet Transit & Spectroscopy Observatory (live light curve, RV, astrometry & 0.6–14 µm spectrum)."
            }
            UiButtonAction::ObservatorySetViewMode(_) => {
                "Switch Observatory instrument view (Transit & Spectrum, Radial Velocity, Astrometry, Blind Discoveries)."
            }
            UiButtonAction::ObservatoryCyclePlatform => {
                "Cycle observing platform (Earth Ground → Space Telescope → Interferometer → In-System Orbit), changing instrument noise floors."
            }
            UiButtonAction::ObservatoryToggleNoise => {
                "Toggle realistic Gaussian photon/instrument noise on photometric, RV, and astrometric channels."
            }
            UiButtonAction::ObservatoryToggleBlindDiscovery => {
                "Toggle Blind Discovery mode (confirm exoplanet candidates only when SNR clears instrument detection limits)."
            }
            UiButtonAction::ObservatoryExportData => {
                "Export publication-ready CSV time-series, JSON summary, and SVG vector plots to exports/."
            }
            UiButtonAction::ToggleExperimentEditorPanel => {
                "[Shift-G]: Open or close the Scenario & Experiment Editor + Monte Carlo Batch Lab."
            }
            UiButtonAction::ExperimentCycleTemplate => {
                "Cycle experiment template (Orbital Stability, Habitable-Zone Sweep, Giant-Impact Lab, Circumbinary)."
            }
            UiButtonAction::ExperimentCycleSweepAxis => {
                "Cycle swept parameter axis (Monte Carlo Seeds, Eccentricity, Semi-Major Axis, Planet Mass, Luminosity)."
            }
            UiButtonAction::ExperimentBumpSeed => {
                "Increment deterministic experiment base seed (+1)."
            }
            UiButtonAction::ExperimentCycleRuns => {
                "Cycle Monte Carlo batch ensemble size (6 → 12 → 25 → 50 runs)."
            }
            UiButtonAction::ExperimentAddComets => {
                "Add +5 seeded comets to the experiment comet swarm (wraps at 25)."
            }
            UiButtonAction::ExperimentLaunchSingleRun => {
                "Load the configured experiment (with base seed) directly into the live 3D simulation."
            }
            UiButtonAction::ExperimentRunBatch => {
                "Run deterministic headless Monte Carlo / parameter-grid batch and compute survival statistics."
            }
            UiButtonAction::ExperimentSavePackage => {
                "Save a shareable .protostellar.json scenario package to exports/packages/."
            }
            UiButtonAction::ExperimentExportBatch => {
                "Export batch runs CSV, statistical JSON summary, and scenario package to exports/."
            }
            UiButtonAction::IncreaseMass => "[U / Shift+=]: Accrete +25% mass into selected body.",
            UiButtonAction::DecreaseMass => {
                "[J / Shift+-]: Strip -20% outer envelope mass from selected body."
            }
            UiButtonAction::ExpandOrbit => {
                "[O]: Boost orbital energy to expand orbital radius +10%."
            }
            UiButtonAction::ContractOrbit => {
                "[L]: Brake orbital energy to contract orbital radius -10%."
            }
            UiButtonAction::CycleComposition => {
                "[C]: Cycle composition between Rocky, Metallic, Icy, and Volatile."
            }
            UiButtonAction::BoostDeltaV => "[B]: Prograde orbital velocity acceleration boost.",
            UiButtonAction::BrakeDeltaV => "[Alt-B]: Retrograde orbital velocity braking burn.",
            UiButtonAction::InjectEmbryo => {
                "[Alt-M]: Trigger Theia-Earth Moon-forming giant impact / intercept trajectory."
            }
            UiButtonAction::VaporizeBody => {
                "[Del]: Shatter selected celestial body into dust & fragments."
            }
            UiButtonAction::FocusLock => "[F]: Focus & track camera onto selected celestial body.",
            UiButtonAction::ToggleSurfaceHorizonCamera => {
                "[Shift+V]: Toggle First-Person Rover / Planetary Surface Horizon Camera (WASD to drive, R-Drag to look 360°)."
            }
            UiButtonAction::ToggleInternalCutaway => {
                "[Shift+X]: Toggle 3D internal planetary cutaway cross-section & core geodynamics."
            }
            UiButtonAction::ResetView => "[R]: Reset camera to overview orientation.",
            UiButtonAction::DeselectBody => "[Esc]: Close inspector and clear selection.",
            UiButtonAction::FixOrbit => "[Z]: Circularize orbital eccentricity to 0.00.",
            UiButtonAction::IgniteStar => "[I]: Force instant core ignition / coronal solar blast.",
            UiButtonAction::TriggerCoronalMassEjection => {
                "[Shift+I]: Trigger extreme Coronal Mass Ejection (CME) flare & plasma shockwave."
            }
            UiButtonAction::TriggerLhb => {
                "[G]: Trigger 2:1 resonance migration & Late Heavy Bombardment."
            }
            UiButtonAction::ShatterIntoRings => {
                "[X]: Tidally disrupt selected moon/body into glowing planetary rings."
            }
            _ => return None,
        })
    }

    fn biosphere_and_volatiles_tooltip(&self) -> Option<&'static str> {
        Some(match self {
            UiButtonAction::SeedLife => {
                "[E]: Seed primordial water oceans, atmosphere, and photosynthetic biosphere."
            }
            UiButtonAction::ToggleCivOrbitalRing => {
                "Toggle the proportional Orbital Habitat Ring megastructure on the selected world."
            }
            UiButtonAction::ToggleCivSolarMirrors => {
                "Toggle the free-flying JWST-style Orbital Solar Mirrors around the selected world."
            }
            UiButtonAction::ToggleCivPlanetaryShield => {
                "Toggle the electromagnetic Planetary Shield envelope around the selected world."
            }
            UiButtonAction::CycleFloraAndBiolum => {
                "Cycle exotic flora pigment (Chlorophyll -> Red -> Amber -> Indigo) and nocturnal bioluminescence."
            }
            UiButtonAction::ClearCivilization => {
                "Remove civilization state, night lights, and orbital megastructures from the selected world."
            }
            UiButtonAction::CycleCivilizationPolicy => {
                "Cycle Planetary Policy: Balanced → Growth (+Output/+Pollution) → Conservation (-Pollution/+Trust) → Defense (+Readiness/+Tension) → Exploration (-Colony Cooldown/+Trust)."
            }
            UiButtonAction::CycleCivilizationSpecialization => {
                "Cycle civilization specialization: Industrial (high minerals/pollution) → Ecological (scrubs CO₂) → Voidfarer (low upkeep) → Research."
            }
            UiButtonAction::AgeStar => {
                "[N]: Advance star by mass-dependent lifecycle (<8 M☉ Giant -> Nebula -> White/Black Dwarf; >=8 M☉ Supergiant -> Supernova -> Pulsar/Black Hole; >1.44 M☉ WD -> Type Ia SN)."
            }
            UiButtonAction::BombardComet => {
                "Launch guided water-rich comet to deliver H2O volatiles & create oceans."
            }
            UiButtonAction::BombardChondrite => {
                "Launch carbonaceous chondrite to deliver N2 and CO2, boosting atmospheric pressure."
            }
            UiButtonAction::BombardSalvo => {
                "Launch aerobraking volatile salvo for gentle atmospheric influx without cratering."
            }
            UiButtonAction::BombardCore => {
                "Launch dense iron-nickel impactor to stimulate core temperature and magnetic dynamo."
            }
            UiButtonAction::AddOceanWater => {
                "[]]: Add surface water (+10% sea level) to expand oceans and submerge continental lowlands."
            }
            UiButtonAction::DrainOceanWater => {
                "[[]: Drain surface water (-10% sea level) to expose continental shelves, ridges, and trenches."
            }
            UiButtonAction::DryBasin => {
                "[Shift+[]: Drain all surface liquid water to expose desiccated oceanic lithosphere and bathymetry."
            }
            UiButtonAction::EarthSeaLevel => {
                "Restore terrestrial sea level to Earth baseline (71% ocean coverage, 1.0 atm)."
            }
            UiButtonAction::TidalLock => {
                "Synchronize planetary rotation with orbital period (1:1 lock) and align spin axis."
            }
            UiButtonAction::AccelerateInspiral => {
                "Accelerate gravitational wave inspiral decay for selected compact binary pair."
            }
            UiButtonAction::StripAtmosphere => {
                "Trigger extreme photoevaporative XUV burst to strip volatile envelope down to bare rocky core."
            }
            UiButtonAction::ToggleSuperEddington => {
                "[X]: Toggle Super-Eddington hyper-accretion onto the central black hole seed."
            }
            UiButtonAction::TriggerBlowoutCocoon => {
                "[B]: Trigger radiation envelope blowout to unveil the naked Supermassive Quasar."
            }
            UiButtonAction::SpawnInfallPop3Star => {
                "[T]: Spawn an infalling Population III hypergiant star to observe a Tidal Disruption Event (TDE)."
            }
            UiButtonAction::TriggerGmcSupernovaShock => {
                "💥 Detonate an external massive star into a Supernova outside the cloud, driving a compressive shockwave."
            }
            _ => return None,
        })
    }
}

fn chrome_saves_and_inspector_tooltip(action: &UiButtonAction) -> Option<&'static str> {
    Some(match action {
        UiButtonAction::ToggleFullScreenHud => {
            "[`] or [Alt+H]: Toggle clean Cinema Mode (hide HUD overlays & diagnostic lines; press [Esc] or [`] to restore)."
        }
        UiButtonAction::ToggleTopLeftPanel => {
            "Minimize or expand top-left system statistics panel."
        }
        UiButtonAction::ToggleTopRightPanel => {
            "Minimize or expand top-right diagnostics and time controls."
        }
        UiButtonAction::ToggleInspectorPanel => {
            "Minimize or expand celestial body inspector & action toolbar."
        }
        UiButtonAction::ToggleScenariosPanel => {
            "Open or close the astrophysical sandbox scenario presets drawer [F1–F11]."
        }
        UiButtonAction::ToggleTopControlsPanel => {
            "Minimize or expand top-right view & tool controls card."
        }
        UiButtonAction::ToggleBottomRightPanel => {
            "Minimize or expand bottom-right navigation and keyboard shortcuts panel."
        }
        UiButtonAction::ToggleBottomCenterPanel => {
            "Minimize or expand bottom-center simulation timer and speed controls."
        }
        UiButtonAction::ToggleMinimizePlanetBuilder => {
            "Minimize or expand the interactive Planet Builder drawer."
        }
        UiButtonAction::ToggleMinimizeTelemetryPanel => {
            "Minimize or expand the planetary telemetry & climate graph drawer."
        }
        UiButtonAction::ToggleSlingshotMode => {
            "[K]: Toggle Interactive Orbital Slingshot Launcher (click-and-drag to aim & launch)."
        }
        UiButtonAction::CycleSlingshotArchetype => {
            "[C]: Cycle Slingshot body archetype (Asteroid -> Comet -> Terrestrial -> Water World -> Gas Giant -> Rogue)."
        }
        UiButtonAction::QuickSave => "[F12]: Quick Save solar system state to disk (JSON).",
        UiButtonAction::QuickLoad => "[Shift+F12]: Quick Load saved solar system state from disk.",
        UiButtonAction::SaveNamedSlot => "Save current solar system state to the named save slot.",
        UiButtonAction::LoadNamedSlot => "Load solar system state from the named save slot.",
        UiButtonAction::CopySystemSeedClipboard => {
            "Copy active system state as a compact seed to the clipboard."
        }
        UiButtonAction::PasteSystemSeedClipboard => {
            "Import and restore system seed from the clipboard."
        }
        UiButtonAction::ToggleSavesPanel => "Open or close the Multi-Save & Scenario Slot Manager.",
        UiButtonAction::RefreshSaveSlots => "Rescan the saves/ directory for saved systems.",
        UiButtonAction::SaveNewScenarioSlot => {
            "Create a new numbered save slot tagged for the active scenario."
        }
        UiButtonAction::ToggleSavesScenarioFilter => {
            "Toggle filtering the save list to only the currently active scenario."
        }
        UiButtonAction::LoadSaveSlot(_) => "Load this saved solar system state from disk.",
        UiButtonAction::OverwriteSaveSlot(_) => {
            "Overwrite this save slot with the current solar system state."
        }
        UiButtonAction::SelectSaveSlot(_) => {
            "Load this slot name into the active Save Slot input box."
        }
        UiButtonAction::DeleteSaveSlot(_) => {
            "Delete this save file from disk (click twice to confirm)."
        }
        UiButtonAction::ClearQuickBarFilter => "Clear active quick bar search filter.",
        UiButtonAction::ToggleQuickBarFilter => "Show or hide the quick body selector search bar.",
        UiButtonAction::ToggleQuickBarWrap => {
            "Toggle body selector layout between single-row horizontal strip and wrapped rows."
        }
        UiButtonAction::ScrollQuickBarLeft => "Scroll body selector strip left.",
        UiButtonAction::ScrollQuickBarRight => "Scroll body selector strip right.",
        UiButtonAction::ToggleEventFeed => {
            "[Shift+E]: Expand or minimize the clickable Cosmic Event Feed log."
        }
        UiButtonAction::JumpToEvent(_) => {
            "Select and focus camera onto this cosmic event's target body."
        }
        UiButtonAction::ClearEventLog => "Clear all recorded events from the Cosmic Event Feed.",
        UiButtonAction::SelectInspectorTab(tab) => match tab {
            InspectorTab::Overview => {
                "Switch to the Overview inspector tab (orbital parameters, mass, and bulk composition)."
            }
            InspectorTab::GeodynamicsBio => {
                "Switch to Geodynamics & Biosphere tab (volcanism, tectonics, oceans, and terraforming)."
            }
            InspectorTab::RelativityFields => {
                "Switch to Fields & Relativity tab (magnetic fields, general relativity, and high-energy physics)."
            }
        },
        UiButtonAction::SelectControlsTab(tab) => match tab {
            ControlsDrawerTab::Tools => {
                "Sandbox Tools: Surface Painter, Live Sliders, Laser, Detonate, Orbit Handles, Slingshot, Builder & Catalog."
            }
            ControlsDrawerTab::Science => {
                "Science & Telemetry: Observatory, Telemetry Graphs, H-R Diagram, Timeline, Experiments, Epochs & Almanac."
            }
            ControlsDrawerTab::Visuals => {
                "Visuals & Overlays: Gravity Well, Vectors, Constellations, Orbits, Cinema Mode, Atmospheres & Clouds."
            }
            ControlsDrawerTab::Campaign => {
                "Campaign & Events: Scenarios, Campaign Chapters, Star Map, Tech Tree, Hazards, Trophies & Stellar Events."
            }
            ControlsDrawerTab::System => {
                "System & Settings: Display Units, Saves, Main Menu, Body Filters, Keymap, Auto-Quality & Capture Plate."
            }
        },
        UiButtonAction::ToggleCommandPalette => {
            "[Cmd/Ctrl+K]: Open the Quick Command Palette to search and jump to any tool, panel, or scenario."
        }
        UiButtonAction::ResetWindowLayout => {
            "Snap all draggable floating drawers back to their clean default HUD positions."
        }
        UiButtonAction::OpenTitleScreen => "Return to the live-backdrop Main Menu / Title Screen.",
        UiButtonAction::ToggleBorderlessFullscreen => {
            "Switch between Windowed and Borderless Fullscreen display mode (saved to settings.json)."
        }
        UiButtonAction::CycleUiScale => {
            "Cycle HUD interface scale between 85%, 100%, 115%, and 130% (saved to settings.json)."
        }
        UiButtonAction::CycleAudioMasterVolume => {
            "Cycle Master audio volume between 0%, 25%, 50%, 75%, and 100%."
        }
        UiButtonAction::CycleAudioAmbientVolume => {
            "Cycle Space Drone & Planetary Surface Ambient audio volume (0%–100%)."
        }
        UiButtonAction::CycleAudioSfxVolume => {
            "Cycle Cosmic Event SFX & UI Click feedback volume (0%–100%)."
        }
        UiButtonAction::CycleAudioSonificationVolume => {
            "Cycle Gravitational-Wave Chirp & Astrophysical Sonification volume (0%–100%)."
        }
        UiButtonAction::ToggleShowTitleOnLaunch => {
            "Toggle whether the live-backdrop Title Screen appears automatically on launch."
        }
        UiButtonAction::ToggleColorblindPalette => {
            "Toggle colorblind-friendly high-contrast overlay palettes for Habitable Zone & Telemetry."
        }
        _ => return civilization_and_probe_tooltip(action),
    })
}

fn civilization_and_probe_tooltip(action: &UiButtonAction) -> Option<&'static str> {
    Some(match action {
        UiButtonAction::AdvanceCivilization => {
            "Advance civilization: uplifts the world step-by-step through Kardashev tiers, growing orbital rings and defense readiness."
        }
        UiButtonAction::LaunchProbe => {
            "Launch a Space Probe: sends an Orbiter or Rover from a technologically advanced world (or star) to explore the selected target."
        }
        UiButtonAction::LaunchBallisticProbe => {
            "Launch a Ballistic Hohmann Probe: injects an N-body transfer ellipse with real gravity-assist flybys and R_SOI capture burn."
        }
        UiButtonAction::LaunchColonyArk => {
            "Launch Colony Ark: dispatches an O'Neill rotating-habitat Colony Ark from your homeworld to settle the selected world."
        }
        UiButtonAction::ToggleSpaceElevator => {
            "Build or decommission an equatorial Space Elevator (visible in orbit & Surface View [Shift-V], cuts launch cooldowns by 60%)."
        }
        UiButtonAction::BuildRingworldSegment => {
            "Assemble another sunlit 30° Ringworld habitat arc (up to 12/12) with shadow squares around the central star."
        }
        UiButtonAction::ToggleDysonPowerBeam => {
            "Lock a collimated Dyson Power Beam from the star onto the selected frozen planet or icy moon to warm it into a habitable world."
        }
        UiButtonAction::LaunchInterstellarArk(_) => {
            "Launch an Interstellar Laser-Sail Ark: once it accelerates past 18 AU, jump to the destination star system preserving your tech, Science Data & lineage!"
        }
        UiButtonAction::DirectiveTerraformThenColonize => {
            "Terraform -> Colonize Directive: dispatches a Terraformer Vanguard to engineer atmosphere, climate & oceans, then automatically launches a Colony Ark at 100%."
        }
        UiButtonAction::DirectiveProtectWorld => {
            "Protect Reserve: designates the selected world as a hands-off sanctuary so autonomous civilizations will never terraform or colonize it."
        }
        UiButtonAction::CycleExpansionPolicy => {
            "Cycle Expansion Policy: switches civilization autonomy between Assisted (player targets first), Manual Only, and Autonomous."
        }
        UiButtonAction::CycleColonyArchetype => {
            "Cycle Colony Archetype: chooses specialization for new colonies (Garden Sanctuary, Research Station, Mining Forge, or Orbital Metropolis)."
        }
        UiButtonAction::CycleColonizationStrategy => {
            "Cycle Colonization Strategy: switches between Terraform First (open-air), Domed Outpost (pressurized domes), and Adaptive Auto."
        }
        UiButtonAction::ShkadovCycleMode => {
            "Shkadov Stellar Engine Mode: installs/engages a Class-A Dyson mirror thruster on the selected star and cycles Hold, Prograde, Retrograde, and Custom Heading."
        }
        UiButtonAction::ShkadovThrottleStep => {
            "Shkadov Throttle (+25%): adjusts radiation-pressure photon thrust throttle (0% -> 25% -> 50% -> 75% -> 100% -> 0%)."
        }
        UiButtonAction::ShkadovSteerHeading => {
            "Shkadov Steer (+45°): rotates the parabolic mirror hemisphere heading by +45° to steer the entire star system along a custom galactic vector."
        }
        UiButtonAction::ProbeEscapeBurn => {
            "Interstellar Escape Burn: breaks orbit and fires continuous outward thrusters away from the star to escape beyond 200+ AU."
        }
        UiButtonAction::ProbeCycleTarget => {
            "Cycle Target World: retargets this spacecraft's flight computer to the next major planet or sanctuary world and engages transit."
        }
        UiButtonAction::ProbeBoostSpeed => {
            "Full Burn (+Boost): fires an immediate overdrive thruster pulse (+8 AU/yr cruise speed) along the spacecraft's flight vector."
        }
        UiButtonAction::ProbeHoldPosition => {
            "Hold Orbit / Stationkeep: cuts interstellar escape thrust and parks in orbit around the current target world."
        }
        UiButtonAction::ToggleListSortMode => {
            "Toggle whether the list of celestial bodies is sorted by distance from the central star or by descending mass."
        }
        UiButtonAction::ToggleAudioMute => {
            "[M]: Mute or unmute procedural cosmic sonification audio (muted by default)."
        }
        _ => return None,
    })
}

fn science_drawer_tooltip(action: &UiButtonAction) -> Option<&'static str> {
    Some(match action {
        UiButtonAction::ToggleTimelinePanel => {
            "[Shift-Y]: Open or close the Timeline Branches, Rewind & Causal History drawer."
        }
        UiButtonAction::TimelineCaptureSnapshot => {
            "Capture an instant snapshot of the active system on the current timeline branch (in-memory; use Save Snap to write to disk)."
        }
        UiButtonAction::TimelineCycleBranch => {
            "Cycle between saved timeline branches (Main, Alt-1, Alt-2, ...) and highlight that branch's latest snapshot."
        }
        UiButtonAction::TimelineSelectSnapshot(_) => {
            "Step the highlighted target snapshot (🎯) backward or forward for Jump, Fork, or Save."
        }
        UiButtonAction::TimelineRewindPrevious => {
            "Jump/rewind to the highlighted snapshot (or previous snapshot) paused cleanly so time never blasts forward."
        }
        UiButtonAction::TimelineForkBranch => {
            "Fork a new alternate-history branch (Alt-N) starting from the highlighted snapshot."
        }
        UiButtonAction::TimelineSaveSelectedToDisk => {
            "Save the highlighted snapshot to disk under saves/timeline_snap_*.json."
        }
        UiButtonAction::TimelineCycleCompareA(_) => {
            "Select which snapshot is assigned to Compare Slot [A]."
        }
        UiButtonAction::TimelineCycleCompareB(_) => {
            "Select which snapshot is assigned to Compare Slot [B]."
        }
        UiButtonAction::TimelineCompareRootLatest => {
            "Quickly assign Root (#1) to [A] and Latest to [B] for side-by-side comparison."
        }
        UiButtonAction::TimelineToggleAutoSnapshot => {
            "Toggle automatic timeline snapshots every 100 simulated years."
        }
        UiButtonAction::ToggleGalaxyMapPanel => {
            "[Shift-J]: Open or close the Persistent Star-Hopping Campaign Map & Interstellar Expedition Planner."
        }
        UiButtonAction::GalaxyMapCycleTarget(_) => {
            "Select the destination star system node on the galactic sector map."
        }
        UiButtonAction::GalaxyMapCycleProfile => {
            "Cycle interstellar ship class: Generation Ship (0.05c) → Hibernation Ark (0.12c) → Relativistic Sail (0.45c)."
        }
        UiButtonAction::GalaxyMapBumpShielding => {
            "Adjust ISM dust & radiation shielding level (35% → 65% → 95%)."
        }
        UiButtonAction::GalaxyMapLaunchExpedition => {
            "Snapshot the active star system and launch the planned interstellar expedition to the selected destination."
        }
        UiButtonAction::AdvanceAstrobiologyMission => {
            "Dispatch a follow-up astrobiology mission (Orbiter → Atmospheric Probe → Surface Rover) to resolve biosignature ambiguity."
        }
        UiButtonAction::ToggleTutorialBanner => {
            "Toggle the context-sensitive Guided Science Missions walkthrough banner."
        }
        UiButtonAction::TutorialNextMission => "Cycle to the next Guided Science Mission track.",
        UiButtonAction::CycleBodyFilterGroup => {
            "Cycle body filter chip (All → Stars → Planets → Moons → Belts → Probes → Habitable)."
        }
        UiButtonAction::CycleKeymapProfile => {
            "Cycle keyboard preset profile (Default → Kerbal / Orbit → Minimal). Use Ctrl+1..9 / Alt+1..9 for camera bookmarks & Alt+Left/Right for focus history."
        }
        UiButtonAction::ToggleAutoQualityGovernor => {
            "Toggle the hysteresis-stabilized Auto-Quality frame-budget governor (auto-scales swarm density & visual tiers to hold 60 FPS)."
        }
        UiButtonAction::CapturePublicationFrame => {
            "Export a reproducible publication plate (SVG astronomical scale bar + JSON metadata sidecar) to exports/captures/."
        }
        UiButtonAction::TogglePublicationScaleBar => {
            "Cycle the publication astronomical scale bar overlay (AU → km → R⊕ → Hidden)."
        }
        UiButtonAction::ToggleCrashViewerPanel => {
            "Open or close the Crash-Report Viewer & Safe Mode launcher diagnostics panel."
        }
        UiButtonAction::CrashViewerRefresh => {
            "Rescan crash_reports/ for structured JSON panic bundles."
        }
        UiButtonAction::CrashViewerCycle(_) => {
            "Step through saved crash report bundles in crash_reports/."
        }
        UiButtonAction::ToggleSafeMode => {
            "Toggle Safe Mode (CPU fallback, 100k particle cap, paused simulation)."
        }
        UiButtonAction::CycleProbeMissionPreset => {
            "Cycle default Probe Mission Survey Plan (Full Multi-Band → Atmosphere & Climate → Surface & Interior → Biosignatures → Magnetosphere)."
        }
        UiButtonAction::ExportProbeMissionReport => {
            "Export the selected probe's complete mission plan, reading comparisons, and time-series observations (JSON + CSV) to exports/missions/."
        }
        UiButtonAction::ToggleSettingsPanel => {
            "Open the Settings & Display Units menu (Temperature K/°C/°F, Distance Auto km/mi, Quality, Keymaps)."
        }
        UiButtonAction::ToggleNeighborhoodPanel => {
            "Open the Stellar Neighborhood drawer: nearby stars, time to supernova, cosmic-ray flux and ozone loss."
        }
        UiButtonAction::TriggerNeighborSupernova => {
            "Force the nearest massive neighbor to explode (unpause to watch it swell and flare in the sky)."
        }
        UiButtonAction::ToggleCampaignConnectedMode => {
            "Toggle Connected Storyline mode: carry chapter outcomes, tech unlocks, and starting modifiers into downstream chapters."
        }
        UiButtonAction::CycleTemperatureUnit => {
            "Switch displayed temperatures between Kelvin (K), Celsius (°C), and Fahrenheit (°F)."
        }
        UiButtonAction::CycleDistanceUnit => {
            "Switch scale bar units: Auto (ly / AU / km) → Auto (ly / AU / mi) → km → mi → R⊕ → AU → ly."
        }
        UiButtonAction::CycleSpacecraftFailureMode => {
            "Cycle Probe Degradation Mode: Realistic Wear → Harsh Hazards (2.2×) → Relaxed (No Wear)."
        }
        UiButtonAction::RunScientificValidationSuite => {
            "Run the 6-benchmark Scientific Validation Suite (Kepler, Mars, Earth EBM, Solar MS, Mercury GR, Earth–Moon LLR) and export JSON + Markdown to exports/validation/."
        }
        _ => return sandbox_and_catalog_tooltip(action),
    })
}

fn extra_cosmic_scenario_tooltip(action: &UiButtonAction) -> Option<&'static str> {
    Some(match action {
        UiButtonAction::LoadScenarioBigBangCosmology => {
            "Load Big Bang & Inflation: 93 Gly ΛCDM Observable Universe from 10⁻³⁶ s through BBN, CMB Recombination, 3D Cosmic Web, and JWST Little Red Dots."
        }
        UiButtonAction::LoadScenarioFirstGalaxies => {
            "Load First Galaxies (z = 6 → 1): Three merging protogalactic SMBH & Little Red Dot quasar nuclei with rotating starburst disks and relativistic jets."
        }
        UiButtonAction::LoadScenarioGlobularClusterCoreCollapse => {
            "Load Globular Cluster Core Collapse: 64-body 3D Plummer cluster with mass segregation, blue straggler mergers, runaway ejections, and central IMBH growth."
        }
        UiButtonAction::LoadScenarioDegenerateBlackHoleEra => {
            "Load Degenerate & Black Hole Era: Far-future universe (10¹⁴ → 10¹⁰⁰+ yr) with cooling black dwarfs, brown-dwarf ignitions, Iron Stars, and Hawking evaporation flashes."
        }
        _ => return None,
    })
}

fn sandbox_and_catalog_tooltip(action: &UiButtonAction) -> Option<&'static str> {
    Some(match action {
        UiButtonAction::CycleSolarAlmanacDate => {
            "Align Solar System planets to real-world JPL J2000 historical/future dates (J2000, Voyager 2 Grand Tour 1977, Neptune Flyby 1989, Great Conjunction 2020, Eclipse 2024, Apophis 2029)."
        }
        UiButtonAction::ToggleConstellationsOverlay => {
            "Toggle real Hipparcos/Gaia bright stars & constellation stick lines (Orion, Ursa Major, Cassiopeia, Cygnus, Scorpius) on the celestial sphere."
        }
        UiButtonAction::ToggleLiveSlidersPanel => {
            "Open the Live Property Sliders drawer for smooth continuous editing of Mass, Radius, Tilt, Day, Albedo, Orbit a, and Eccentricity."
        }
        UiButtonAction::ToggleCatalogPanel => {
            "Open the Real-World Object Catalog & 1:1 Scale Comparison Chart (28 planets, moons, exoplanets, and stars)."
        }
        UiButtonAction::CatalogCycleCategory => {
            "Filter catalog by category: Terrestrial → Moons & Dwarfs → Giants → Real Exoplanets → Stars & Remnants."
        }
        UiButtonAction::CatalogNextObject => {
            "Browse to the next real-world object in the active category."
        }
        UiButtonAction::CatalogCycleSpawnMode => {
            "Cycle Catalog spawn placement: Orbit Star → Orbit Selected as Moon → Collide with Selected."
        }
        UiButtonAction::CatalogSpawnSelected => {
            "Spawn the selected real-world catalog body using the active placement mode."
        }
        UiButtonAction::CatalogPinComparison => {
            "Pin the selected object to the side-by-side 1:1 diameter & gravity comparison chart."
        }
        UiButtonAction::CatalogClearComparison => {
            "Clear all pinned objects from the 1:1 comparison chart."
        }
        UiButtonAction::CycleSurfacePaintBrush => {
            "Cycle 2D Planetary Surface Brush: Add Water → Raise Continent → Carve Basin → Scorch Magma → Freeze Ice."
        }
        UiButtonAction::ApplySurfacePaintBrush | UiButtonAction::ToggleSurfacePainterPanel => {
            "Open the interactive Planetary Surface Painter Studio (32×16 live biome map, click-and-drag terrain/ocean/ice/magma brushes, brush sizes, and planetary sculpt presets)."
        }
        UiButtonAction::ToggleSurfaceLaser => {
            "Cycle Surface Laser on the selected world: OFF → 🔥 Heating Beam (boil oceans/melt crust) → ❄️ Cooling Beam (freeze to Snowball) → OFF."
        }
        UiButtonAction::FragmentSelectedBody => {
            "Shatter the selected planet or moon into 10 persistent, mass- and momentum-conserving N-body rocky/molten fragments."
        }
        UiButtonAction::ToggleOrbitShaperHandles => {
            "Toggle interactive 3D Periapsis (green) & Apoapsis (magenta) orbit handles on the selected body."
        }
        UiButtonAction::ToggleGravityWellOverlay => {
            "Toggle the 3D Spacetime Gravity-Well ('Rubber Sheet') wireframe lattice showing gravitational potential wells."
        }
        UiButtonAction::TogglePhysicsVectorsOverlay => {
            "Toggle 3D Physics Vectors on bodies: Velocity (Cyan), Gravitational Acceleration (Orange-Red), and Spin Axis (Gold)."
        }
        UiButtonAction::SandboxUndo => {
            "Undo the last sandbox edit (Surface Painter stroke, Detonate, Laser, Sliders, Orbit Shaper, or Spawn) [Cmd/Ctrl+Z]."
        }
        UiButtonAction::SandboxRedo => "Redo the last undone sandbox edit [Cmd/Ctrl+Shift+Z].",
        UiButtonAction::PhotoModeFovDown => {
            "Narrow camera vertical FOV by 5° (telephoto / cinematic framing, 25°–85°)."
        }
        UiButtonAction::PhotoModeFovUp => {
            "Widen camera vertical FOV by 5° (wide-angle cosmic vista, 25°–85°)."
        }
        UiButtonAction::PhotoModeCycleBloom => {
            "Cycle HDR Bloom intensity preset in Cinema/Photo Mode: Off → Subtle → Cinematic → Dramatic."
        }
        UiButtonAction::CycleTelescopeOptics => {
            "Cycle physical telescope aperture diffraction PSF on bright stars & AGN: Natural Eye → Hubble 4-Spike → JWST 6-Spike."
        }
        UiButtonAction::PhotoModeToggleCollapse => {
            "Collapse or expand the floating Photo Mode toolbar."
        }
        UiButtonAction::PhotoModeCaptureCleanPng => {
            "Hide the Photo Bar and save a clean, HUD-free PNG screenshot to your exports/captures folder."
        }
        UiButtonAction::CinemaSplineAddKeyframe => {
            "Capture the current camera angle, zoom, and FOV as a Catmull-Rom Cinema Spline keyframe."
        }
        UiButtonAction::CinemaSplineTogglePlay => {
            "Play or stop smooth Catmull-Rom fly-through playback across your recorded Cinema Spline keyframes."
        }
        UiButtonAction::CinemaSplineToggleLoop => {
            "Toggle continuous looping for Cinema Mode camera spline playback."
        }
        UiButtonAction::CinemaSplineShowcasePreset => {
            "Auto-generate and play a dramatic 4-keyframe orbital zoom showcase reveal around the current target."
        }
        UiButtonAction::CinemaSplineClear => {
            "Clear all recorded Cinema Mode camera spline keyframes."
        }
        UiButtonAction::DismissOnboarding => {
            "Dismiss the First-Launch Onboarding checklist (you can replay it anytime from Settings)."
        }
        UiButtonAction::ReplayOnboarding => {
            "Reset and replay the 5-step interactive First-Launch Onboarding checklist."
        }
        UiButtonAction::ExitActiveTool => {
            "Disarm the currently active interactive sandbox tool and return to normal camera navigation [Esc]."
        }
        UiButtonAction::CycleEventLogFilter => {
            "Cycle Cosmic Event History filter: All → ★ Major (hides space weather) → ☄️ Impacts → 🌱 Life → ⚡ Weather."
        }
        UiButtonAction::BuilderToggleSlingshotLaunch => {
            "Toggle Universe Sandbox–style Drag-to-Launch mode: click & drag anywhere in 3D space to aim velocity and launch your custom body!"
        }
        _ => return None,
    })
}
