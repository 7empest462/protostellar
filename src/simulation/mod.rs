//! Core Simulation Plugin bundling physics, disk generation, accretion, and thermodynamics.

pub mod accretion;
pub mod atmosphere_escape;
pub mod biology;
pub mod campaign;
pub mod components;
pub mod cosmology;
pub mod disk;
pub mod disk_migration;
pub mod economy;
pub mod events;
pub mod experiments;
pub mod geology;
pub mod interstellar;
pub mod kozai_lidov;
pub mod naming;
pub mod neutron_stars;
pub mod observatory;
pub mod oort;
pub mod pebble_accretion;
pub mod physics;
pub mod predictor;
pub mod probes;
pub mod relativity;
pub mod resources;
pub mod scenarios;
pub mod serialization;
pub mod seti;
pub mod space_weather;
pub mod telemetry;
pub mod terraforming;
pub mod thermodynamics;
pub mod tides;
pub mod timeline;
pub mod undo_history;
pub mod validation;

use bevy::prelude::*;

pub use crate::simulation::geology::{
    EpochTargetPlanet, GeologicalEpoch, GeologicalState, TimelineScrubber, apply_epoch_to_world,
    calculate_continental_drift_phase, calculate_ocean_oxidation_progress,
    calculate_oxygen_level_pal, calculate_supercontinent_aggregation,
    calculate_vegetation_expansion, sync_geological_evolution_system,
};
pub use crate::simulation::space_weather::{
    AuroralOvalState, CmeShockwaveEvent, GeomagneticStormLevel, StellarFlareState,
    update_planetary_auroral_ovals_system, update_stellar_flares_system,
};

use crate::simulation::accretion::*;
pub use crate::simulation::atmosphere_escape::{
    AtmosphericEscapeConfig, AtmosphericEscapeRegime, AtmosphericEscapeState,
    AtmosphericStrippedEvent, update_atmospheric_escape_evolution,
};
pub use crate::simulation::biology::{
    CivilizationMilestoneEvent, CivilizationState, ColonyFoundedEvent, KardashevEra,
    evolve_civilizations_system, kardashev_from_technosignature,
    sync_progression_and_trophies_system, technosignature_from_kardashev,
};
pub use crate::simulation::campaign::{
    CampaignMissionCompletedEvent, CampaignMissionFailedEvent, CampaignMissionId, CampaignPlugin,
    CampaignState, MissionObjective, MissionStatus, StartCampaignMissionEvent,
    create_mission_objectives, spawn_campaign_mission,
};
use crate::simulation::components::*;
use crate::simulation::disk::*;
pub use crate::simulation::economy::*;
pub use crate::simulation::events::{
    ActiveCosmicEvent, CosmicEventManager, CosmicEventPhase, CosmicEventResolvedEvent,
    CosmicEventStartedEvent, CosmicEventType, CosmicEventsPlugin, CrisisCountermeasureEvent,
    CrisisCountermeasureKind, CrisisImpactor, CrisisInterceptorBolt, CrisisInterceptorPool,
    CrisisOutcome, HazardComet, RogueInterloper, TonemappingDisplayMode, TriggerCosmicEvent,
};
pub use crate::simulation::experiments::{
    BatchDistributionStats, ExperimentBodySpec, ExperimentConstants, ExperimentDefinition,
    ExperimentEditorState, ExperimentRunSummary, ExperimentTemplate, ExperimentsPlugin,
    ExportExperimentBatchEvent, LaunchExperimentRunEvent, ParameterSweepAxis,
    RunExperimentBatchEvent, SaveExperimentPackageEvent,
};
pub use crate::simulation::kozai_lidov::{
    KozaiDisruptionEvent, KozaiLidovConfig, KozaiLidovState, KozaiRegime,
    detect_hierarchical_triples, update_kozai_lidov_evolution,
};
pub use crate::simulation::naming::*;
pub use crate::simulation::neutron_stars::{
    AlfvenBlastWave, C_LIGHT_AU_YR, C_LIGHT_CGS, CRUST_SHEAR_MODULUS_CGS, CRUST_VOLUME_CGS,
    MagnetarCrustStress, MagnetarStarquakeEvent, NEUTRON_STAR_INERTIA_CGS, NeutronStarPlugin,
    PulsarGlitchEvent, PulsarGlitchState, TriggerManualGlitchOrStarquakeEvent,
    evaluate_dipole_spin_down_rate, evaluate_starquake_energy_erg, step_alfven_blast_waves_system,
    step_magnetar_crust_stress_and_starquakes_system, step_pulsar_glitches_system,
    step_single_pulsar_glitch, trigger_instantaneous_glitch, trigger_instantaneous_starquake,
};
pub use crate::simulation::oort::{
    GalacticTideState, OortCloudConfig, OortComet, OortCometInfallEvent, OortPlugin,
    apply_stellar_flyby_perturbation, compute_galactic_omega_sq,
    evaluate_galactic_tide_acceleration, evaluate_galactic_tide_secular_de,
    keplerian_elements_to_cartesian, solve_kepler_eccentric_anomaly, spawn_oort_cloud_swarm,
};
use crate::simulation::pebble_accretion::{
    apply_pebble_accretion, spawn_streaming_instability_minor_bodies,
};
use crate::simulation::physics::*;
pub use crate::simulation::predictor::*;
pub use crate::simulation::relativity::{
    GravitationalWaveMergerEvent, KerrBlackHole, RelativisticState, RelativityConfig,
    update_relativity_evolution,
};
use crate::simulation::resources::*;
pub use crate::simulation::resources::{HabitableZoneConfig, LagrangeOverlayConfig};
use crate::simulation::scenarios::*;
use crate::simulation::serialization::*;
use crate::simulation::telemetry::*;
pub use crate::simulation::terraforming::*;
use crate::simulation::thermodynamics::*;
pub use crate::simulation::tides::{
    TidalConfig, TidalState, cryovolcanic_ring_feeding_system, update_tidal_evolution,
};
pub use crate::simulation::timeline::{
    CaptureTimelineSnapshotEvent, CausalEventCategory, CausalEventGraph, CausalEventNode,
    RewindToTimelineSnapshotEvent, SnapshotNode, TimelineBranchTree, TimelineComparisonDelta,
    TimelinePlugin, TimelineSummaryMetrics,
};

pub struct SimulationPlugin;

fn register_simulation_resources_and_events(app: &mut App) {
    app.init_resource::<SimulationConfig>()
        .init_resource::<TimeWarp>()
        .init_resource::<SimTime>()
        .init_resource::<EnergyMonitor>()
        .init_resource::<DiskParameters>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<SlingshotState>()
        .init_resource::<PlanetesimalSpawner>()
        .init_resource::<ActiveScenarioState>()
        .init_resource::<SimulationTelemetryHistory>()
        .init_resource::<TheiaImpactState>()
        .init_resource::<crate::simulation::biology::CivilizationExpansionPolicy>()
        .init_resource::<crate::simulation::biology::CivilizationNetwork>()
        .init_resource::<crate::simulation::tides::MoonSystemDynamicsState>()
        .init_resource::<crate::simulation::scenarios::ClusterEvolutionState>()
        .init_resource::<crate::simulation::scenarios::StellarNeighborhoodState>()
        .init_resource::<crate::simulation::seti::SetiScanState>()
        .init_resource::<crate::simulation::probes::ProbeMissionPlannerState>()
        .init_resource::<crate::simulation::probes::SpacecraftFailureSettings>()
        .init_resource::<crate::simulation::terraforming::SurfaceLaserState>()
        .init_resource::<crate::simulation::physics::OrbitShaperState>()
        .init_resource::<crate::simulation::scenarios::SolarAlmanacState>()
        .init_resource::<crate::simulation::cosmology::CosmologyConfig>()
        .init_resource::<crate::simulation::cosmology::CosmologyState>()
        .init_resource::<crate::simulation::cosmology::RecombinationHistory>()
        .add_message::<crate::simulation::cosmology::CosmologyJumpEpochEvent>()
        .add_message::<crate::simulation::cosmology::ZoomIntoLittleRedDotEvent>()
        .add_message::<crate::simulation::accretion::FragmentBodyEvent>()
        .add_message::<crate::simulation::physics::OrbitShapeNudgeEvent>()
        .add_message::<crate::simulation::scenarios::SpawnCatalogObjectEvent>()
        .add_message::<crate::simulation::scenarios::ApplyEphemerisPresetEvent>()
        .add_message::<crate::simulation::scenarios::ApplyCustomEphemerisDateEvent>()
        .add_message::<crate::simulation::probes::ExportProbeMissionReportEvent>()
        .add_message::<crate::simulation::validation::RunScientificValidationEvent>()
        .init_resource::<TrajectoryPredictorState>()
        .init_resource::<TidalConfig>()
        .init_resource::<RelativityConfig>()
        .init_resource::<AtmosphericEscapeConfig>()
        .init_resource::<KozaiLidovConfig>()
        .init_resource::<TidalDisruptionPool>()
        .init_resource::<HabitableZoneConfig>()
        .init_resource::<LagrangeOverlayConfig>()
        .init_resource::<GmcClusterDiskManager>()
        .init_resource::<crate::simulation::observatory::ObservatoryState>()
        .init_resource::<crate::simulation::interstellar::InterstellarLineage>()
        .add_message::<crate::simulation::interstellar::LaunchInterstellarArkEvent>()
        .add_message::<AccretionMergeEvent>()
        .add_message::<MoonFormationEvent>()
        .add_message::<CollisionBounceEvent>()
        .add_message::<RocheDisruptionEvent>()
        .add_message::<TidalDisruptionEvent>()
        .add_message::<StarIgnitionEvent>()
        .add_message::<PlanetaryEngulfmentEvent>()
        .add_message::<SupernovaEvent>()
        .add_message::<LoadScenarioEvent>()
        .add_message::<SaveSystemEvent>()
        .add_message::<LoadSystemEvent>()
        .add_message::<CopySystemSeedClipboardEvent>()
        .add_message::<PasteSystemSeedClipboardEvent>()
        .add_message::<crate::simulation::biology::AdvanceAstrobiologyMissionEvent>()
        .add_message::<ImportSystemSeedJsonEvent>()
        .add_message::<BombardmentEvent>()
        .add_message::<GravitationalWaveMergerEvent>()
        .add_message::<AtmosphericStrippedEvent>()
        .add_message::<KozaiDisruptionEvent>()
        .add_message::<CmeShockwaveEvent>()
        .add_message::<CivilizationMilestoneEvent>()
        .init_resource::<crate::simulation::scenarios::GlobularClusterState>()
        .init_resource::<crate::simulation::scenarios::DegenerateEraState>()
        .add_message::<ColonyFoundedEvent>()
        .add_message::<crate::simulation::observatory::ExportObservatoryDataEvent>();
}

fn register_simulation_plugins_and_special_scenarios(app: &mut App) {
    app.add_plugins(crate::simulation::probes::ProbesPlugin)
        .add_plugins(crate::simulation::economy::EconomyPlugin)
        .add_plugins(crate::simulation::campaign::CampaignPlugin)
        .add_plugins(crate::simulation::events::CosmicEventsPlugin)
        .add_plugins(crate::simulation::oort::OortPlugin)
        .add_plugins(crate::simulation::neutron_stars::NeutronStarPlugin)
        .add_plugins(crate::simulation::timeline::TimelinePlugin)
        .add_plugins(crate::simulation::undo_history::SandboxUndoPlugin)
        .add_plugins(crate::simulation::experiments::ExperimentsPlugin)
        .add_systems(
            Update,
            (
                reset_globular_and_degenerate_on_load_system
                    .after(crate::simulation::scenarios::handle_load_scenario_events),
                crate::simulation::scenarios::step_globular_cluster_dynamics_system
                    .after(step_physics_simulation),
                crate::simulation::scenarios::step_degenerate_era_system
                    .after(step_physics_simulation),
            ),
        );
}

impl Plugin for SimulationPlugin {
    fn build(&self, app: &mut App) {
        register_simulation_plugins_and_special_scenarios(app);
        register_simulation_resources_and_events(app);
        app.add_systems(Startup, setup_simulation)
            .add_systems(
                Update,
                (
                    handle_load_scenario_events,
                    crate::simulation::interstellar::process_pending_interstellar_arrival,
                    handle_save_system_events,
                    handle_load_system_events,
                    handle_clipboard_seed_export_events,
                    handle_clipboard_seed_import_events,
                    update_active_scenarios,
                    update_dying_sun_scenario_ascent,
                    sync_missing_elemental_compositions,
                )
                    .chain()
                    .after(step_physics_simulation)
                    .after(auto_spawn_planetesimals)
                    .after(spawn_streaming_instability_minor_bodies)
                    .after(auto_spawn_delayed_proto_earth),
            )
            .add_systems(
                Update,
                (
                    update_simulation_visual_time,
                    step_physics_simulation,
                    process_accretion_and_collisions.after(step_physics_simulation),
                    apply_pebble_accretion
                        .after(step_physics_simulation)
                        .after(process_accretion_and_collisions),
                    spawn_streaming_instability_minor_bodies
                        .after(step_physics_simulation)
                        .after(process_accretion_and_collisions),
                    direct_nebular_gas_accretion
                        .after(step_physics_simulation)
                        .after(apply_pebble_accretion),
                    update_thermodynamics
                        .after(step_physics_simulation)
                        .after(process_accretion_and_collisions)
                        .after(direct_nebular_gas_accretion),
                    update_impact_basin_relaxation.after(step_physics_simulation),
                    update_atmospheric_escape_evolution
                        .after(update_thermodynamics)
                        .after(update_terraforming_atmospheres),
                    auto_spawn_planetesimals.after(step_physics_simulation),
                    auto_spawn_delayed_proto_earth.after(step_physics_simulation),
                    update_theia_rendezvous.after(process_accretion_and_collisions),
                    update_late_heavy_bombardment_cascade
                        .after(step_physics_simulation)
                        .before(process_accretion_and_collisions),
                    update_black_hole_star_dynamics.after(step_physics_simulation),
                    dissipate_gas_disk
                        .after(step_physics_simulation)
                        .after(update_thermodynamics),
                    record_planetary_telemetry.after(process_accretion_and_collisions),
                ),
            )
            .add_systems(
                Update,
                (
                    gmc_cluster_gas_accretion.after(step_physics_simulation),
                    crate::simulation::accretion::black_holes::update_black_hole_accretion_jets
                        .after(process_accretion_and_collisions),
                    update_guided_bombardment_projectiles.after(step_physics_simulation),
                    update_kozai_lidov_evolution
                        .after(detect_hierarchical_triples)
                        .before(update_tidal_evolution),
                    update_tidal_evolution
                        .after(process_accretion_and_collisions)
                        .after(update_thermodynamics),
                    update_terraforming_atmospheres
                        .after(update_thermodynamics)
                        .after(update_tidal_evolution),
                    update_trajectory_predictor.after(step_physics_simulation),
                    cryovolcanic_ring_feeding_system.after(update_tidal_evolution),
                    update_relativity_evolution.after(process_accretion_and_collisions),
                    detect_hierarchical_triples.after(step_physics_simulation),
                    sync_geological_evolution_system
                        .after(update_thermodynamics)
                        .after(update_terraforming_atmospheres),
                    update_stellar_flares_system.after(step_physics_simulation),
                    update_planetary_auroral_ovals_system.after(update_stellar_flares_system),
                    crate::simulation::naming::update_auto_generated_names
                        .after(step_physics_simulation),
                    crate::simulation::biology::civilization::habitability_tracking_system
                        .after(step_physics_simulation)
                        .after(update_thermodynamics)
                        .after(update_terraforming_atmospheres)
                        .after(crate::simulation::economy::update_orbital_megastructures_system),
                    evolve_civilizations_system
                        .after(
                            crate::simulation::biology::civilization::habitability_tracking_system,
                        )
                        .after(update_thermodynamics)
                        .after(update_terraforming_atmospheres),
                    sync_progression_and_trophies_system.after(evolve_civilizations_system),
                    process_roche_lobe_overflow
                        .after(process_accretion_and_collisions)
                        .before(update_thermodynamics),
                    cleanup_roche_lobe_overflow.after(process_roche_lobe_overflow),
                    process_classical_novae
                        .after(process_roche_lobe_overflow)
                        .before(update_thermodynamics),
                ),
            )
            .add_systems(
                Update,
                (
                    crate::simulation::observatory::update_observatory_system
                        .after(step_physics_simulation)
                        .after(update_thermodynamics),
                    crate::simulation::observatory::handle_export_observatory_events_system
                        .after(crate::simulation::observatory::update_observatory_system),
                    crate::simulation::interstellar::handle_launch_interstellar_ark_events
                        .after(step_physics_simulation),
                    crate::simulation::interstellar::monitor_outbound_interstellar_ark_jump
                        .after(crate::simulation::probes::navigation::probe_navigation_system)
                        .after(
                            crate::simulation::interstellar::process_pending_interstellar_arrival,
                        ),
                    crate::simulation::accretion::ring_shepherding::update_shepherd_moon_ring_gaps
                        .after(cryovolcanic_ring_feeding_system),
                    crate::simulation::biology::systems::update_subsurface_ocean_biospheres
                        .after(update_tidal_evolution)
                        .after(update_thermodynamics),
                    crate::simulation::biology::progress_world_terraforming_directives_system
                        .after(evolve_civilizations_system),
                ),
            )
            .add_systems(
                Update,
                (
                    promote_stabilized_gmc_protostars.after(update_thermodynamics),
                    update_gmc_circumstellar_disks.after(step_physics_simulation),
                    update_gmc_cluster_com_camera.after(step_physics_simulation),
                ),
            )
            .init_resource::<TimelineScrubber>()
            .init_resource::<crate::simulation::geology::SurfaceBrushState>()
            .add_message::<crate::simulation::geology::ApplySurfaceBrushEvent>()
            .init_resource::<crate::simulation::scenarios::ScenarioReloadGeneration>();
        register_phase2_simulation_systems(app);
    }
}

fn register_phase2_simulation_systems(app: &mut App) {
    app.add_systems(
        Update,
        (
            crate::simulation::geology::update_planetary_surface_grids_system
                .after(update_thermodynamics),
            crate::simulation::geology::handle_surface_brush_events_system
                .after(crate::simulation::geology::update_planetary_surface_grids_system),
        ),
    );
    app.add_systems(
        Update,
        (
            crate::simulation::biology::step_civilization_demographics_and_climate_system
                .after(evolve_civilizations_system),
            crate::simulation::biology::step_civilization_diplomacy_and_migration_system.after(
                crate::simulation::biology::step_civilization_demographics_and_climate_system,
            ),
            crate::simulation::thermodynamics::update_carbon_cycle_and_photochemistry_system
                .after(update_thermodynamics),
            crate::simulation::biology::update_biosphere_evolution_system.after(
                crate::simulation::thermodynamics::update_carbon_cycle_and_photochemistry_system,
            ),
            crate::simulation::biology::update_astrobiology_assessments_system
                .after(crate::simulation::biology::update_biosphere_evolution_system),
            crate::simulation::tides::update_moon_system_dynamics_system
                .after(step_physics_simulation),
            crate::simulation::scenarios::update_cluster_evolution_system
                .after(step_physics_simulation),
            crate::simulation::scenarios::update_stellar_neighborhood_system
                .after(crate::simulation::scenarios::update_cluster_evolution_system)
                .before(crate::simulation::biology::update_biosphere_evolution_system),
            crate::simulation::seti::update_seti_technosignature_scan_system.after(
                crate::simulation::biology::step_civilization_demographics_and_climate_system,
            ),
            reset_phase2_resources_on_scenario_load_system
                .after(crate::simulation::scenarios::handle_load_scenario_events),
            crate::simulation::probes::update_spacecraft_degradation_system
                .after(crate::simulation::probes::navigation::probe_navigation_system)
                .before(crate::simulation::probes::update_probe_communications_and_downlink_system),
            crate::simulation::probes::update_probe_communications_and_downlink_system
                .after(crate::simulation::probes::navigation::probe_navigation_system)
                .before(crate::simulation::probes::credit_probe_mission_science_system),
            crate::simulation::probes::credit_probe_mission_science_system
                .after(crate::simulation::probes::navigation::probe_navigation_system),
            crate::simulation::probes::handle_export_probe_mission_report_system,
            crate::simulation::validation::handle_run_scientific_validation_system,
            crate::simulation::terraforming::update_surface_laser_system
                .after(update_thermodynamics),
            crate::simulation::accretion::handle_fragment_body_events_system
                .after(step_physics_simulation)
                .after(crate::simulation::undo_history::capture_sandbox_undo_checkpoint_system),
            crate::simulation::physics::handle_orbit_shape_nudge_events_system
                .before(step_physics_simulation),
            crate::simulation::scenarios::handle_spawn_catalog_object_events_system
                .before(step_physics_simulation)
                .after(crate::simulation::undo_history::capture_sandbox_undo_checkpoint_system),
            crate::simulation::scenarios::handle_apply_ephemeris_preset_events_system
                .before(step_physics_simulation),
        ),
    );
    app.add_systems(
        Update,
        (
            crate::simulation::cosmology::handle_cosmology_epoch_jump_system
                .after(crate::simulation::scenarios::handle_load_scenario_events)
                .before(crate::simulation::cosmology::step_cosmology_evolution_system),
            crate::simulation::cosmology::step_cosmology_evolution_system
                .after(step_physics_simulation),
            crate::simulation::cosmology::handle_zoom_into_lrd_system
                .before(crate::simulation::scenarios::handle_load_scenario_events),
        ),
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Resets auxiliary simulation resources across scenario, save-load, and seed-import transitions"
)]
fn reset_phase2_resources_on_scenario_load_system(
    mut load_events: MessageReader<LoadScenarioEvent>,
    mut load_save_events: MessageReader<LoadSystemEvent>,
    mut import_seed_events: MessageReader<ImportSystemSeedJsonEvent>,
    mut paste_seed_events: MessageReader<PasteSystemSeedClipboardEvent>,
    mut civ_net: Option<ResMut<crate::simulation::biology::CivilizationNetwork>>,
    mut moons: Option<ResMut<crate::simulation::tides::MoonSystemDynamicsState>>,
    mut cluster: Option<ResMut<crate::simulation::scenarios::ClusterEvolutionState>>,
    mut neighborhood: Option<ResMut<crate::simulation::scenarios::StellarNeighborhoodState>>,
    mut seti: Option<ResMut<crate::simulation::seti::SetiScanState>>,
    mut orbit_shaper: Option<ResMut<crate::simulation::physics::orbit_shaper::OrbitShaperState>>,
    mut surface_laser: Option<ResMut<crate::simulation::terraforming::laser::SurfaceLaserState>>,
    mut galaxy_map: Option<ResMut<crate::simulation::campaign::GalaxyCampaignMap>>,
    mut undo_history: Option<ResMut<crate::simulation::undo_history::SandboxUndoHistory>>,
    (mut cosmology_state, cosmology_config, mut recombination_history): (
        Option<ResMut<crate::simulation::cosmology::CosmologyState>>,
        Option<Res<crate::simulation::cosmology::CosmologyConfig>>,
        ResMut<crate::simulation::cosmology::RecombinationHistory>,
    ),
    mut lrd_bodies: Query<(&mut Mass, &mut BlackHoleStarState), With<CentralStar>>,
) {
    let last_scenario = load_events.read().last().map(|ev| ev.0);
    let loaded_save = load_save_events.read().next().is_some();
    let imported_seed = import_seed_events.read().next().is_some();
    let pasted_seed = paste_seed_events.read().next().is_some();
    let any_load_or_import = last_scenario.is_some() || loaded_save || imported_seed || pasted_seed;
    if !any_load_or_import {
        return;
    }
    if (last_scenario.is_some() || loaded_save || pasted_seed)
        && let Some(ref mut undo) = undo_history
    {
        undo.clear();
    }
    if let Some(ref mut net) = civ_net {
        net.clear();
    }
    if let Some(ref mut m) = moons {
        **m = crate::simulation::tides::MoonSystemDynamicsState::default();
    }
    if let Some(ref mut c) = cluster {
        **c = crate::simulation::scenarios::ClusterEvolutionState::default();
    }
    if let Some(ref mut n) = neighborhood {
        **n = crate::simulation::scenarios::StellarNeighborhoodState::default();
    }
    if let Some(ref mut s) = seti {
        **s = crate::simulation::seti::SetiScanState::default();
    }
    if let Some(ref mut shaper) = orbit_shaper {
        shaper.active_drag = None;
    }
    if let Some(ref mut laser) = surface_laser {
        laser.active = false;
        laser.hit_cell = None;
    }
    if let Some(ref mut cosmo) = cosmology_state {
        if last_scenario == Some(ScenarioPreset::BigBangCosmology) {
            let cfg = cosmology_config.as_deref().copied().unwrap_or_default();
            if let Err(error) = crate::simulation::scenarios::reset_cosmology_for_big_bang(
                cosmo,
                &cfg,
                &mut recombination_history,
            ) {
                bevy::log::error!("Failed to initialize HYREC-2 cosmology history: {error}");
            }
        } else {
            cosmo.active = false;
            if last_scenario == Some(ScenarioPreset::LittleRedDot)
                && let Some(handoff) = cosmo.pending_lrd_zoom.take()
            {
                for (mut mass, mut bhs) in lrd_bodies.iter_mut() {
                    bhs.black_hole_mass_solar = handoff.bh_mass_solar;
                    bhs.cocoon_mass_solar = handoff.cocoon_mass_solar;
                    mass.0 = bhs.total_mass_solar();
                }
            }
        }
    }
    // Sync GalaxyCampaignMap active node when switching scenarios manually (not mid-star-hop).
    if let Some(preset) = last_scenario
        && let Some(ref mut gm) = galaxy_map
        && gm.carried_science.is_none()
        && let Some(node_id) = gm
            .nodes
            .iter()
            .find(|n| n.preset == preset)
            .map(|n| n.id.clone())
    {
        gm.active_system_id = node_id;
    }
}

fn reset_globular_and_degenerate_on_load_system(
    mut load_events: MessageReader<LoadScenarioEvent>,
    mut globular_state: Option<ResMut<crate::simulation::scenarios::GlobularClusterState>>,
    mut degenerate_state: Option<ResMut<crate::simulation::scenarios::DegenerateEraState>>,
) {
    let Some(last_scenario) = load_events.read().last().map(|ev| ev.0) else {
        return;
    };
    if let Some(ref mut glob) = globular_state {
        if last_scenario == ScenarioPreset::GlobularClusterCoreCollapse {
            crate::simulation::scenarios::reset_globular_cluster_state(glob);
        } else {
            glob.active = false;
        }
    }
    if let Some(ref mut deg) = degenerate_state {
        if last_scenario == ScenarioPreset::DegenerateBlackHoleEra {
            crate::simulation::scenarios::reset_degenerate_era_state(deg);
        } else {
            deg.active = false;
        }
    }
}

fn setup_simulation(
    mut commands: Commands,
    disk_params: Res<DiskParameters>,
    config: Res<SimulationConfig>,
    mut player_state: ResMut<PlayerInteractionState>,
) {
    let star_ent = spawn_protoplanetary_disk(&mut commands, &disk_params, &config);
    player_state.selected_entity = Some(star_ent);
}
