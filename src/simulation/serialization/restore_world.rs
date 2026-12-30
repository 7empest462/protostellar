//! World resource restoration, campaign/cosmology state wiring, scenario preset inference,
//! and camera/swarm configuration helpers on save load.

use bevy::prelude::*;

use crate::simulation::components::CelestialBody;
use crate::simulation::resources::*;

use super::restore::LinkedSpawnResult;
use super::types::{CelestialBodySave, SystemSaveData};

pub(super) fn despawn_active_bodies(
    commands: &mut Commands,
    bodies_query: &Query<Entity, With<CelestialBody>>,
) {
    for ent in bodies_query.iter() {
        if let Ok(mut cmd) = commands.get_entity(ent) {
            cmd.try_despawn();
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Restores all top-level simulation resources cleanly on load"
)]
pub(super) fn restore_simulation_resources(
    save_data: &SystemSaveData,
    sim_time: &mut ResMut<SimTime>,
    time_warp: &mut ResMut<TimeWarp>,
    disk_params: &mut ResMut<DiskParameters>,
    config: &mut ResMut<SimulationConfig>,
    energy_monitor: &mut ResMut<EnergyMonitor>,
    theia_state: &mut Option<ResMut<crate::simulation::accretion::TheiaImpactState>>,
    lhb_state: &mut Option<ResMut<crate::game::phases::LateHeavyBombardmentState>>,
) {
    sim_time.elapsed_years = save_data.timestamp_epoch_yr;
    sim_time.step_count = save_data.step_count;
    time_warp.multiplier = save_data.time_warp.multiplier;
    time_warp.is_paused = save_data.time_warp.is_paused;
    time_warp.is_reversed = save_data.time_warp.is_reversed;
    **disk_params = save_data.disk_parameters.clone();
    config.gas_density_scale = save_data.config_save.gas_density_scale;
    config.size_exaggeration = save_data.config_save.size_exaggeration;

    energy_monitor.initial_total_energy = 0.0;
    energy_monitor.kinetic_energy = 0.0;
    energy_monitor.potential_energy = 0.0;
    energy_monitor.total_energy = 0.0;
    energy_monitor.relative_energy_drift = 0.0;
    energy_monitor.initialized = false;

    if let Some(theia) = theia_state {
        theia.intercept_active = false;
        theia.moon_formed = save_data.event_flags.theia_moon_formed;
        theia.intercept_start_year = None;
        theia.manual_trigger_requested = false;
        theia.intercept_steps = 0;
        theia.target_primary = None;
    }

    if let Some(lhb) = lhb_state {
        lhb.is_active = save_data.event_flags.lhb_active;
        lhb.resonance_crossed = save_data.event_flags.lhb_resonance_crossed;
        lhb.migration_progress = save_data.event_flags.lhb_migration_progress;
        lhb.resonance_ratio = if save_data.event_flags.lhb_resonance_ratio > 0.0 {
            save_data.event_flags.lhb_resonance_ratio
        } else {
            1.85
        };
        lhb.water_delivered_earth_masses = save_data.event_flags.lhb_water_delivered_earth_masses;
        lhb.comets_scattered = save_data.event_flags.lhb_comets_scattered;
        lhb.time_active_years = save_data.event_flags.lhb_time_active_years;
        lhb.manual_trigger_requested = save_data.event_flags.lhb_manual_trigger_requested;
        lhb.scattered_bodies.clear();
    }
}

pub(super) fn restore_progression_and_events(
    save_data: &SystemSaveData,
    reset_res: &mut crate::simulation::scenarios::ScenarioResetResources,
) {
    if let Some(ref mut lineage) = reset_res.gpu_and_reload.7 {
        **lineage = save_data.interstellar_lineage.clone().unwrap_or_default();
    }
    if let Some(ref saved) = save_data.progression {
        if let Some(ref mut science) = reset_res.science {
            **science = saved.science_data.clone();
        }
        if let Some(ref mut techs) = reset_res.techs {
            techs.unlocked.clear();
            for id in &saved.unlocked_techs {
                techs.unlocked.insert(*id);
            }
        }
        if let Some(ref mut mgr) = reset_res.event_mgr {
            mgr.auto_hazards_enabled = saved.auto_hazards_enabled;
            mgr.total_hazards_survived = saved.total_hazards_survived;
        }
        if let Some(ref mut prog) = reset_res.pools.8 {
            prog.mode = saved.mode;
            prog.crises_averted = saved.crises_averted;
            prog.crises_mitigated = saved.crises_mitigated;
            prog.crises_catastrophic = saved.crises_catastrophic;
            prog.stellar_engine_active = saved.stellar_engine_active;
        }
    }

    if let Some(ref mut prog) = reset_res.pools.8 {
        let mut highest_k = 0.0f32;
        let mut civ_count = 0u32;
        let mut colony_count = 0u32;
        for body in &save_data.bodies {
            if let Some(ref civ) = body.civilization {
                civ_count += 1;
                highest_k = highest_k.max(civ.kardashev_level);
                if civ.is_colony {
                    colony_count += 1;
                }
            }
        }
        prog.highest_kardashev = highest_k;
        prog.active_civilization_count = civ_count;
        prog.colony_world_count = colony_count;
    }
}

pub(super) fn restore_campaign_state(
    save_data: &SystemSaveData,
    links: &LinkedSpawnResult,
    reset_res: &mut crate::simulation::scenarios::ScenarioResetResources,
) {
    let Some(camp) = reset_res.campaign.as_mut() else {
        return;
    };
    let Some(saved_camp) = &save_data.campaign_state else {
        **camp = crate::simulation::campaign::CampaignState::default();
        return;
    };
    let mut restored = saved_camp.state.clone();
    restored.flyby_visited_entities.clear();
    for raw_id in &saved_camp.flyby_visited_ids {
        if let Some(&mapped_ent) = links.id_to_entity.get(raw_id) {
            restored.flyby_visited_entities.insert(mapped_ent);
        }
    }
    **camp = restored;
}

pub(super) fn restore_cosmology_snapshot(
    save_data: &SystemSaveData,
    links: &LinkedSpawnResult,
    cosmology_config: &mut Option<ResMut<crate::simulation::cosmology::CosmologyConfig>>,
    cosmology_state: &mut Option<ResMut<crate::simulation::cosmology::CosmologyState>>,
) {
    if let Some(config) = cosmology_config.as_deref_mut() {
        *config = save_data.cosmology_config.unwrap_or_default();
    }

    let Some(state) = cosmology_state.as_deref_mut() else {
        return;
    };
    *state = save_data.cosmology_state.clone().unwrap_or_default();
    for halo in &mut state.halos {
        halo.entity = save_data
            .bodies
            .iter()
            .find(|body| {
                body.cosmological_seed_telemetry
                    .as_ref()
                    .is_some_and(|telemetry| telemetry.node_id == halo.node_id)
            })
            .and_then(|body| {
                body.save_id
                    .and_then(|id| links.id_to_entity.get(&id).copied())
                    .or_else(|| links.name_to_entity.get(&body.name).copied())
            });
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Scenario and camera state restoration requires several subsystem references"
)]
pub(super) fn apply_loaded_scenario_and_camera(
    save_data: &SystemSaveData,
    detected_preset: crate::simulation::scenarios::ScenarioPreset,
    scenario_state: &mut Option<ResMut<crate::simulation::scenarios::ActiveScenarioState>>,
    phase_mgr: &mut Option<ResMut<crate::game::phases::PhaseManager>>,
    next_phase: &mut Option<ResMut<NextState<crate::game::phases::SystemPhase>>>,
    disk_params: &DiskParameters,
    config: &mut ResMut<SimulationConfig>,
    swarm_mesh_query: &mut Query<
        &mut Visibility,
        With<crate::rendering::particle_swarm::ParticleSwarmMesh>,
    >,
    primary_ent: Option<Entity>,
    camera_query: &mut Query<&mut crate::rendering::camera::PanOrbitCamera>,
) {
    if let Some(s_state) = scenario_state {
        s_state.current_preset = detected_preset;
        s_state.scenario_time_years = save_data.timestamp_epoch_yr;
        s_state.migration_active = false;
        s_state.rogue_planet_entity = None;
    }

    crate::simulation::scenarios::update_scenario_system_phase(
        detected_preset,
        phase_mgr,
        next_phase,
    );

    let is_empty_swarm =
        crate::simulation::scenarios::is_empty_swarm_preset(detected_preset, disk_params.disk_mass);

    config.active_particles = if is_empty_swarm {
        0
    } else {
        config.target_particle_count as u32
    };

    for mut vis in swarm_mesh_query.iter_mut() {
        *vis = if is_empty_swarm {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }

    if let Some(mut cam) = camera_query.iter_mut().next() {
        cam.surface_horizon_mode = false;
        let is_wide_preset = matches!(
            detected_preset,
            crate::simulation::scenarios::ScenarioPreset::MolecularCloudCluster
                | crate::simulation::scenarios::ScenarioPreset::BigBangCosmology
                | crate::simulation::scenarios::ScenarioPreset::FirstGalaxies
                | crate::simulation::scenarios::ScenarioPreset::GalacticCollision
                | crate::simulation::scenarios::ScenarioPreset::DegenerateBlackHoleEra
        );
        cam.target_entity = if matches!(
            detected_preset,
            crate::simulation::scenarios::ScenarioPreset::BigBangCosmology
                | crate::simulation::scenarios::ScenarioPreset::GalacticCollision
        ) {
            None
        } else {
            primary_ent
        };
        if is_wide_preset {
            let (target_r, target_yaw, target_pitch) =
                crate::simulation::scenarios::scenario_preset_camera_pose(detected_preset);
            cam.radius = target_r;
            cam.target_radius = target_r;
            cam.yaw = target_yaw;
            cam.target_yaw = target_yaw;
            cam.pitch = target_pitch;
            cam.target_pitch = target_pitch;
        }
    }
}

/// Infers the intended scenario preset from the contents of a saved celestial body list
/// when the save file was created without an explicit `scenario_preset` tag.
pub fn infer_scenario_preset(
    bodies: &[CelestialBodySave],
) -> crate::simulation::scenarios::ScenarioPreset {
    use crate::simulation::scenarios::ScenarioPreset;

    let has = |pat: &str| bodies.iter().any(|b| b.name.contains(pat));
    let star_count = bodies
        .iter()
        .filter(|b| b.body_type.is_star_or_remnant())
        .count();

    let has_cosmology_comp = bodies
        .iter()
        .any(|b| b.cosmological_seed_telemetry.is_some() || b.protogalactic_orbit_star.is_some());
    let has_deep_remnant = bodies.iter().any(|b| {
        matches!(
            b.body_type,
            crate::simulation::components::BodyType::BlackDwarf
                | crate::simulation::components::BodyType::IronStar
        )
    });

    if has("Genesis") && !has("Candidate Genesis") {
        ScenarioPreset::AccretionDiskGenesis
    } else if has("TRAPPIST-1") {
        ScenarioPreset::Trappist1System
    } else if has("Kepler-16") {
        ScenarioPreset::Kepler16Circumbinary
    } else if has_cosmology_comp
        || has("JWST Little Red Dot #")
        || has("Pop-III Halo #")
        || has("Pop-III Light BH Seed #")
        || has("Primordial BH #")
        || has("Cluster IMBH Seed #")
    {
        ScenarioPreset::BigBangCosmology
    } else if has("GN-z11 Quasar Core")
        || has("JADES-z6 Starburst Core")
        || has("LRD-Gamma Dwarf Halo")
        || has("Starburst O-Cluster")
    {
        ScenarioPreset::FirstGalaxies
    } else if has("Little Red Dot") {
        ScenarioPreset::LittleRedDot
    } else if has("PSR B1257+12") || has("Lich") {
        ScenarioPreset::PulsarSystem
    } else if has("SGR 1806-20") {
        ScenarioPreset::MagnetarOutburst
    } else if has("PSR B1913+16") {
        ScenarioPreset::RelativisticBinary
    } else if has("HD 80606") {
        ScenarioPreset::KozaiLidovTriple
    } else if has("Sagittarius A*") || has("S2") {
        ScenarioPreset::SagittariusAStar
    } else if has("Andromeda") || has("Milky Way") {
        ScenarioPreset::GalacticCollision
    } else if has("TDE Supermassive") || has("Doomed Red Giant") {
        ScenarioPreset::TidalDisruptionEvent
    } else if has("Cluster Flyby B-Star") || has("Sedna Progenitor") {
        ScenarioPreset::StellarFlybyDiskTheft
    } else if has("PDS 70") {
        ScenarioPreset::Pds70MoonFactory
    } else if has("Alpha Centauri") || has("Proxima Centauri") {
        ScenarioPreset::AlphaCentauriTriple
    } else if has("Dying Sun") {
        ScenarioPreset::DyingSunExodus
    } else if has("CO White Dwarf Primary") || has("CO White Dwarf Donor") {
        ScenarioPreset::BinaryWhiteDwarfTypeIa
    } else if has("Kerr Black Hole Primary (7.5") || has("Magnetized Neutron Star (1.45") {
        ScenarioPreset::NeutronStarBlackHoleMerger
    } else if has("Cluster Core IMBH Seed") || has("Cluster Red Dwarf #") {
        ScenarioPreset::GlobularClusterCoreCollapse
    } else if has_deep_remnant || has("Ultramassive Relic BH #") || has("Ancient White Dwarf #") {
        ScenarioPreset::DegenerateBlackHoleEra
    } else if star_count > 3 || has("SMBH") || has("NovaCore") {
        ScenarioPreset::MolecularCloudCluster
    } else if has("Rogue") {
        ScenarioPreset::RoguePlanetFlyby
    } else if has("Hot Jupiter") {
        ScenarioPreset::HotJupiterMigration
    } else {
        ScenarioPreset::SolarNebulaMmsn
    }
}
