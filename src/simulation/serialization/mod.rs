//! System State Save / Load & Scenario Serializer (JSON & Postcard Binary).
//!
//! Provides full serialization and deserialization of the active solar system state,
//! capturing orbital positions, velocities, masses, thermodynamic parameters, chemical
//! compositions, planetary rings, impact basins, and global disk configurations.

pub mod io;
mod restore;
mod restore_world;
mod snapshot;
pub mod types;

pub use io::*;
use restore::*;
pub use restore_world::infer_scenario_preset;
use restore_world::*;
pub(crate) use snapshot::{
    BodySerializeQuery, attach_cosmology_snapshot, build_campaign_save, build_progression_save,
    collect_bodies_save, collect_entity_name_map, collect_probes_save,
    collect_standalone_alfven_save,
};
pub use snapshot::{Phase5SerializeQueries, build_system_save_data};
pub use types::*;

use bevy::prelude::*;

use crate::simulation::components::CelestialBody;
use crate::simulation::resources::*;

/// System that listens for `SaveSystemEvent` and writes the solar system snapshot to disk.
#[allow(
    clippy::too_many_arguments,
    reason = "Save event handler collects simulation resources, bodies, probes, and Alfvén waves"
)]
pub fn handle_save_system_events(
    mut events: MessageReader<SaveSystemEvent>,
    sim_time: Res<SimTime>,
    time_warp: Res<TimeWarp>,
    disk_params: Res<DiskParameters>,
    config: Res<SimulationConfig>,
    theia_state: Option<Res<crate::simulation::accretion::TheiaImpactState>>,
    lhb_state: Option<Res<crate::game::phases::LateHeavyBombardmentState>>,
    scenario_state: Option<Res<crate::simulation::scenarios::ActiveScenarioState>>,
    cosmology_config: Option<Res<crate::simulation::cosmology::CosmologyConfig>>,
    cosmology_state: Option<Res<crate::simulation::cosmology::CosmologyState>>,
    mut toast: Option<ResMut<crate::game::ui::NotificationToast>>,
    bodies_query: BodySerializeQuery,
    phase5_queries: Phase5SerializeQueries,
) {
    for event in events.read() {
        let path = normalize_save_path(&event.filename);
        let entity_to_name = collect_entity_name_map(&bodies_query);
        let (bodies, biosphere_evolution) =
            collect_bodies_save(&bodies_query, &entity_to_name, &phase5_queries.bodies_extra);
        let probes = collect_probes_save(&phase5_queries.probes);
        let alfven_waves =
            collect_standalone_alfven_save(&entity_to_name, &phase5_queries.alfven_waves);
        let mut save_data = build_system_save_data(
            &sim_time,
            &time_warp,
            &disk_params,
            &config,
            theia_state.as_deref(),
            lhb_state.as_deref(),
            scenario_state.as_deref(),
            bodies,
            probes,
            alfven_waves,
        );
        attach_cosmology_snapshot(
            &mut save_data,
            scenario_state.as_deref(),
            cosmology_config.as_deref(),
            cosmology_state.as_deref(),
        );
        save_data.biosphere_evolution = biosphere_evolution;
        save_data.progression = build_progression_save(&phase5_queries);
        save_data.campaign_state = build_campaign_save(&phase5_queries);
        save_data.interstellar_lineage = phase5_queries.progression.5.as_deref().cloned();

        match save_system_to_file(&save_data, &path) {
            Ok(()) => {
                info!(
                    "💾 Saved system state ({} bodies) to: {}",
                    save_data.bodies.len(),
                    path
                );
                if let Some(ref mut t) = toast {
                    t.message = format!("💾 Saved {} bodies [{}]", save_data.bodies.len(), path);
                    t.timer = 4.0;
                }
            }
            Err(e) => {
                error!("❌ Failed to save system state to {}: {}", path, e);
                if let Some(ref mut t) = toast {
                    t.message = format!("❌ Save failed: {e}");
                    t.timer = 4.0;
                }
            }
        }
    }
}

/// System that listens for `LoadSystemEvent`, clears the current bodies, and instantiates the saved system.
#[allow(
    clippy::type_complexity,
    reason = "System load requires comprehensive world and scenario state"
)]
pub fn handle_load_system_events(
    mut commands: Commands,
    mut events: MessageReader<LoadSystemEvent>,
    mut disk_params: ResMut<DiskParameters>,
    mut sim_time: ResMut<SimTime>,
    mut energy_monitor: ResMut<EnergyMonitor>,
    mut time_warp: ResMut<TimeWarp>,
    mut player_state: ResMut<PlayerInteractionState>,
    mut config: ResMut<SimulationConfig>,
    mut cosmology_config: Option<ResMut<crate::simulation::cosmology::CosmologyConfig>>,
    mut cosmology_state: Option<ResMut<crate::simulation::cosmology::CosmologyState>>,
    mut lhb_state: Option<ResMut<crate::game::phases::LateHeavyBombardmentState>>,
    bodies_query: Query<Entity, With<CelestialBody>>,
    mut camera_query: Query<&mut crate::rendering::camera::PanOrbitCamera>,
    (mut swarm, mut swarm_mesh_query): (
        Option<ResMut<crate::rendering::particle_swarm::ParticleSwarmData>>,
        Query<&mut Visibility, With<crate::rendering::particle_swarm::ParticleSwarmMesh>>,
    ),
    (mut scenario_state, mut toast): (
        Option<ResMut<crate::simulation::scenarios::ActiveScenarioState>>,
        Option<ResMut<crate::game::ui::NotificationToast>>,
    ),
    (mut phase_mgr, mut next_phase, mut reset_res): (
        Option<ResMut<crate::game::phases::PhaseManager>>,
        Option<ResMut<NextState<crate::game::phases::SystemPhase>>>,
        crate::simulation::scenarios::ScenarioResetResources,
    ),
) {
    let Some(filename) = events.read().last().map(|e| e.filename.clone()) else {
        return;
    };
    let path = normalize_save_path(&filename);
    let save_data = match load_system_from_file(&path) {
        Ok(data) => data,
        Err(e) => {
            error!("❌ Failed to load system state from {}: {}", path, e);
            if let Some(ref mut t) = toast {
                t.message = format!("❌ Load failed: {e}");
                t.timer = 5.0;
            }
            return;
        }
    };

    // 1. Despawn existing celestial bodies, probes, and clear transient pools
    despawn_active_bodies(&mut commands, &bodies_query);
    crate::simulation::scenarios::clear_transient_pools_and_entities(&mut commands, &mut reset_res);

    // 2. Restore simulation resources and flags
    restore_simulation_resources(
        &save_data,
        &mut sim_time,
        &mut time_warp,
        &mut disk_params,
        &mut config,
        &mut energy_monitor,
        &mut reset_res.theia_state,
        &mut lhb_state,
    );
    restore_progression_and_events(&save_data, &mut reset_res);

    // 3. Spawn bodies, resolve entity links, and restore probes/waves
    let links = spawn_and_link_saved_bodies(&mut commands, &save_data);
    restore_cosmology_snapshot(
        &save_data,
        &links,
        &mut cosmology_config,
        &mut cosmology_state,
    );
    restore_campaign_state(&save_data, &links, &mut reset_res);
    spawn_saved_probes_and_waves(
        &mut commands,
        &save_data,
        &links,
        &mut reset_res.probe_counter,
    );

    // 4. Update scenario preset, system phase, and camera
    let detected_preset = save_data
        .scenario_preset
        .unwrap_or_else(|| infer_scenario_preset(&save_data.bodies));
    let primary_ent = links.central_star_ent.or(links.first_body_ent);
    player_state.selected_entity = primary_ent;
    player_state.hovered_entity = None;
    player_state.impulse_target_entity = None;
    player_state.tractor_position = None;
    player_state.impulse_delta_v = None;

    apply_loaded_scenario_and_camera(
        &save_data,
        detected_preset,
        &mut scenario_state,
        &mut phase_mgr,
        &mut next_phase,
        &disk_params,
        &mut config,
        &mut swarm_mesh_query,
        primary_ent,
        &mut camera_query,
    );

    // 5. Reseed particle swarm if present
    if let Some(ref mut swarm_data) = swarm {
        crate::rendering::particle_swarm::reseed_particle_swarm(swarm_data, &disk_params, &config);
        let clear_r = save_data
            .bodies
            .iter()
            .find(|b| b.is_central_star)
            .and_then(|b| b.ignition_state)
            .map_or(0.0, |ig| ig.shockwave_radius.min(2.2)) as f32;
        crate::rendering::particle_swarm::clear_inner_swarm_particles(swarm_data, clear_r);
    }

    if let Some(ref mut t) = toast {
        t.message = format!(
            "📂 Loaded {} bodies [{}]",
            save_data.bodies.len(),
            detected_preset.display_name()
        );
        t.timer = 5.0;
    }

    info!(
        "📂 Loaded solar system state ({} bodies, {:?}) from: {}",
        save_data.bodies.len(),
        detected_preset,
        path
    );
}

/// System that listens for `CopySystemSeedClipboardEvent`, serializes the active state to a seed string,
/// and copies it to the system clipboard with toast confirmation.
#[allow(
    clippy::too_many_arguments,
    reason = "Seed export collects simulation resources, bodies, probes, and Alfvén waves"
)]
pub fn handle_clipboard_seed_export_events(
    mut events: MessageReader<CopySystemSeedClipboardEvent>,
    sim_time: Res<SimTime>,
    time_warp: Res<TimeWarp>,
    disk_params: Res<DiskParameters>,
    config: Res<SimulationConfig>,
    theia_state: Option<Res<crate::simulation::accretion::TheiaImpactState>>,
    lhb_state: Option<Res<crate::game::phases::LateHeavyBombardmentState>>,
    scenario_state: Option<Res<crate::simulation::scenarios::ActiveScenarioState>>,
    cosmology_config: Option<Res<crate::simulation::cosmology::CosmologyConfig>>,
    cosmology_state: Option<Res<crate::simulation::cosmology::CosmologyState>>,
    mut clipboard: Option<ResMut<bevy::clipboard::Clipboard>>,
    mut toast: Option<ResMut<crate::game::ui::NotificationToast>>,
    bodies_query: BodySerializeQuery,
    phase5_queries: Phase5SerializeQueries,
) {
    for _ in events.read() {
        let entity_to_name = collect_entity_name_map(&bodies_query);
        let (bodies, biosphere_evolution) =
            collect_bodies_save(&bodies_query, &entity_to_name, &phase5_queries.bodies_extra);
        let probes = collect_probes_save(&phase5_queries.probes);
        let alfven_waves =
            collect_standalone_alfven_save(&entity_to_name, &phase5_queries.alfven_waves);
        let mut save_data = build_system_save_data(
            &sim_time,
            &time_warp,
            &disk_params,
            &config,
            theia_state.as_deref(),
            lhb_state.as_deref(),
            scenario_state.as_deref(),
            bodies,
            probes,
            alfven_waves,
        );
        attach_cosmology_snapshot(
            &mut save_data,
            scenario_state.as_deref(),
            cosmology_config.as_deref(),
            cosmology_state.as_deref(),
        );
        save_data.biosphere_evolution = biosphere_evolution;
        save_data.progression = build_progression_save(&phase5_queries);
        save_data.campaign_state = build_campaign_save(&phase5_queries);
        save_data.interstellar_lineage = phase5_queries.progression.5.as_deref().cloned();

        match encode_system_seed_json(&save_data) {
            Ok(seed) => {
                if let Some(ref mut clip) = clipboard
                    && let Err(e) = clip.set_text(seed)
                {
                    warn!("Failed to copy seed to system clipboard: {e:?}");
                }
                if let Some(ref mut t) = toast {
                    t.message = format!(
                        "📋 Copied system seed ({} bodies) to clipboard!",
                        save_data.bodies.len()
                    );
                    t.timer = 4.0;
                }
            }
            Err(e) => {
                if let Some(ref mut t) = toast {
                    t.message = format!("❌ Failed to encode seed: {e}");
                    t.timer = 4.0;
                }
            }
        }
    }
}

/// System that listens for `PasteSystemSeedClipboardEvent` or `ImportSystemSeedJsonEvent`,
/// deserializes the system seed, and rebuilds the solar system state.
#[allow(
    clippy::type_complexity,
    reason = "Full world restoration from clipboard/seed payload"
)]
pub fn handle_clipboard_seed_import_events(
    mut commands: Commands,
    mut paste_events: MessageReader<PasteSystemSeedClipboardEvent>,
    mut import_events: MessageReader<ImportSystemSeedJsonEvent>,
    mut clipboard: Option<ResMut<bevy::clipboard::Clipboard>>,
    mut disk_params: ResMut<DiskParameters>,
    mut sim_time: ResMut<SimTime>,
    mut energy_monitor: ResMut<EnergyMonitor>,
    mut time_warp: ResMut<TimeWarp>,
    mut player_state: ResMut<PlayerInteractionState>,
    (mut cosmology_config, mut cosmology_state, mut config): (
        Option<ResMut<crate::simulation::cosmology::CosmologyConfig>>,
        Option<ResMut<crate::simulation::cosmology::CosmologyState>>,
        ResMut<SimulationConfig>,
    ),
    mut lhb_state: Option<ResMut<crate::game::phases::LateHeavyBombardmentState>>,
    bodies_query: Query<Entity, With<CelestialBody>>,
    mut camera_query: Query<&mut crate::rendering::camera::PanOrbitCamera>,
    (mut swarm, mut swarm_mesh_query): (
        Option<ResMut<crate::rendering::particle_swarm::ParticleSwarmData>>,
        Query<&mut Visibility, With<crate::rendering::particle_swarm::ParticleSwarmMesh>>,
    ),
    (mut scenario_state, mut toast): (
        Option<ResMut<crate::simulation::scenarios::ActiveScenarioState>>,
        Option<ResMut<crate::game::ui::NotificationToast>>,
    ),
    (mut phase_mgr, mut next_phase, mut reset_res): (
        Option<ResMut<crate::game::phases::PhaseManager>>,
        Option<ResMut<NextState<crate::game::phases::SystemPhase>>>,
        crate::simulation::scenarios::ScenarioResetResources,
    ),
) {
    let mut payload = None;
    for _ in paste_events.read() {
        if let Some(ref mut clip) = clipboard {
            match clip.fetch_text() {
                bevy::clipboard::ClipboardRead::Ready(Ok(text)) => payload = Some(text),
                mut pending => {
                    if let Some(Ok(text)) = pending.poll_result() {
                        payload = Some(text);
                    }
                }
            }
        }
    }
    for ev in import_events.read() {
        payload = Some(ev.payload.clone());
    }

    let Some(text) = payload else { return };

    let save_data = match decode_system_seed_json(&text) {
        Ok(data) => data,
        Err(e) => {
            warn!("Failed to parse system seed: {e}");
            if let Some(ref mut t) = toast {
                t.message = format!("❌ Invalid system seed: {e}");
                t.timer = 5.0;
            }
            return;
        }
    };

    despawn_active_bodies(&mut commands, &bodies_query);
    crate::simulation::scenarios::clear_transient_pools_and_entities(&mut commands, &mut reset_res);
    restore_simulation_resources(
        &save_data,
        &mut sim_time,
        &mut time_warp,
        &mut disk_params,
        &mut config,
        &mut energy_monitor,
        &mut reset_res.theia_state,
        &mut lhb_state,
    );
    restore_progression_and_events(&save_data, &mut reset_res);
    let links = spawn_and_link_saved_bodies(&mut commands, &save_data);
    restore_cosmology_snapshot(
        &save_data,
        &links,
        &mut cosmology_config,
        &mut cosmology_state,
    );
    restore_campaign_state(&save_data, &links, &mut reset_res);
    spawn_saved_probes_and_waves(
        &mut commands,
        &save_data,
        &links,
        &mut reset_res.probe_counter,
    );
    let detected_preset = save_data
        .scenario_preset
        .unwrap_or_else(|| infer_scenario_preset(&save_data.bodies));
    let primary_ent = links.central_star_ent.or(links.first_body_ent);
    player_state.selected_entity = primary_ent;
    player_state.hovered_entity = None;
    player_state.impulse_target_entity = None;
    player_state.tractor_position = None;
    player_state.impulse_delta_v = None;

    apply_loaded_scenario_and_camera(
        &save_data,
        detected_preset,
        &mut scenario_state,
        &mut phase_mgr,
        &mut next_phase,
        &disk_params,
        &mut config,
        &mut swarm_mesh_query,
        primary_ent,
        &mut camera_query,
    );

    if let Some(ref mut swarm_data) = swarm {
        crate::rendering::particle_swarm::reseed_particle_swarm(swarm_data, &disk_params, &config);
        let clear_r = save_data
            .bodies
            .iter()
            .find(|b| b.is_central_star)
            .and_then(|b| b.ignition_state)
            .map_or(0.0, |ig| ig.shockwave_radius.min(2.2)) as f32;
        crate::rendering::particle_swarm::clear_inner_swarm_particles(swarm_data, clear_r);
    }

    if let Some(ref mut t) = toast
        && !((t.timer > 3.0
            && (t.message.starts_with('⏪')
                || t.message.starts_with("🌿")
                || t.message.starts_with("🧪")
                || t.message.starts_with("🌌")))
            || (t.timer > 1.5 && (t.message.starts_with('↩') || t.message.starts_with('↪'))))
    {
        t.message = format!(
            "📥 Imported seed ({} bodies) [{}]",
            save_data.bodies.len(),
            detected_preset.display_name()
        );
        t.timer = 5.0;
    }
}
