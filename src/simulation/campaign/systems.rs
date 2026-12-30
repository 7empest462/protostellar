//! System implementations for campaign mission objective evaluation and lifecycle events.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::missions::{create_mission_objectives, spawn_campaign_mission};
use super::types::*;
use crate::simulation::components::*;
use crate::simulation::economy::ScienceData;
use crate::simulation::probes::SpaceProbe;
use crate::simulation::resources::*;

type CampaignEffectVisualFilter = Or<(
    With<crate::rendering::effects::ImpactPlumeVisual>,
    With<crate::rendering::effects::ImpactFlashLight>,
    With<crate::rendering::effects::FracturedCollisionShard>,
    With<crate::rendering::effects::SynestiaVeilVisual>,
    With<crate::rendering::effects::TdeStreamVisual>,
    With<crate::rendering::effects::TdeShockCore>,
    With<crate::rendering::effects::TdeFlareLight>,
    With<crate::rendering::effects::RocheStreamVisual>,
    With<crate::rendering::effects::SupernovaVisualShell>,
    With<crate::rendering::effects::KilonovaVisualLayer>,
    With<crate::rendering::effects::KilonovaLight>,
    With<crate::rendering::effects::QuasarBlowoutLayer>,
    With<crate::rendering::effects::QuasarBlowoutShard>,
    With<crate::rendering::effects::QuasarBlowoutLight>,
)>;

#[derive(SystemParam)]
pub struct CampaignLaunchReset<'w, 's> {
    probes: Query<'w, 's, Entity, With<SpaceProbe>>,
    waves: Query<'w, 's, Entity, With<crate::simulation::neutron_stars::AlfvenBlastWave>>,
    megastructures: Query<
        'w,
        's,
        Entity,
        Or<(
            With<crate::rendering::effects::DysonRingVisual>,
            With<crate::rendering::effects::ShkadovEngineVisual>,
            With<crate::rendering::effects::CivilizationVisualMarker>,
        )>,
    >,
    effect_visuals: Query<'w, 's, Entity, CampaignEffectVisualFilter>,
    swarm_mesh_query: Query<
        'w,
        's,
        &'static mut Visibility,
        With<crate::rendering::particle_swarm::ParticleSwarmMesh>,
    >,
    camera_query: Query<'w, 's, &'static mut crate::rendering::camera::PanOrbitCamera>,
    supernova_pool: Option<ResMut<'w, crate::rendering::effects::supernova::SupernovaDebrisPool>>,
    impact_shockwave_pool: Option<ResMut<'w, ImpactShockwavePool>>,
    roche_debris_pool: Option<ResMut<'w, RocheDebrisPool>>,
    impact_ejecta_pool: Option<ResMut<'w, ImpactEjectaPool>>,
    fractured_shard_tracker: Option<ResMut<'w, crate::rendering::effects::FracturedShardTracker>>,
    tidal_pool: Option<ResMut<'w, TidalDisruptionPool>>,
    kilonova_pool: Option<ResMut<'w, crate::rendering::effects::kilonova::KilonovaPool>>,
    energy_monitor: Option<ResMut<'w, EnergyMonitor>>,
    phase_manager: Option<ResMut<'w, crate::game::phases::PhaseManager>>,
    theia_state: Option<ResMut<'w, crate::simulation::accretion::TheiaImpactState>>,
    particle_swarm: Option<ResMut<'w, crate::rendering::particle_swarm::ParticleSwarmData>>,
    event_log: Option<ResMut<'w, crate::game::ui::types::CosmicEventLog>>,
    scenario_state: Option<ResMut<'w, crate::simulation::scenarios::ActiveScenarioState>>,
    observatory: Option<ResMut<'w, crate::simulation::observatory::ObservatoryState>>,
    extra_resets: CampaignExtraResets<'w>,
}

type CampaignExtraResets<'w> = (
    Option<ResMut<'w, crate::simulation::biology::CivilizationNetwork>>,
    Option<ResMut<'w, crate::simulation::scenarios::ClusterEvolutionState>>,
    Option<ResMut<'w, crate::simulation::scenarios::StellarNeighborhoodState>>,
    Option<ResMut<'w, crate::simulation::cosmology::CosmologyState>>,
    Option<Res<'w, crate::simulation::cosmology::CosmologyConfig>>,
    Option<ResMut<'w, crate::simulation::cosmology::RecombinationHistory>>,
);

/// Bundled ECS queries and resources for v1.2.0 campaign missions (Chapters 6–8).
#[derive(SystemParam)]
pub struct CampaignV12EvalContext<'w, 's> {
    cosmology_config: Option<Res<'w, crate::simulation::cosmology::CosmologyConfig>>,
    cosmology_state: Option<Res<'w, crate::simulation::cosmology::CosmologyState>>,
    theia_state: Option<Res<'w, crate::simulation::accretion::TheiaImpactState>>,
    synestia_markers: Query<
        'w,
        's,
        Entity,
        Or<(
            With<crate::rendering::effects::SynestiaVeilVisual>,
            With<crate::rendering::effects::FracturedCollisionShard>,
        )>,
    >,
    satellites: Query<'w, 's, (Entity, &'static CelestialBody, &'static SatelliteOf)>,
    campaign_bodies: Query<'w, 's, (Entity, &'static CelestialBody)>,
    roche_overflows: Query<'w, 's, &'static crate::simulation::accretion::RocheLobeOverflow>,
    cataclysmics: Query<'w, 's, &'static crate::simulation::accretion::CataclysmicVariable>,
    supernova_events: Option<Res<'w, Messages<SupernovaEvent>>>,
}

fn clear_campaign_world_and_pools(
    commands: &mut Commands,
    bodies_query: &Query<Entity, With<CelestialBody>>,
    reset: &mut CampaignLaunchReset<'_, '_>,
) {
    for ent in bodies_query
        .iter()
        .chain(reset.probes.iter())
        .chain(reset.waves.iter())
        .chain(reset.megastructures.iter())
        .chain(reset.effect_visuals.iter())
    {
        if let Ok(mut cmd) = commands.get_entity(ent) {
            cmd.try_despawn();
        }
    }
    if let Some(pool) = reset.supernova_pool.as_deref_mut() {
        pool.clear();
    }
    if let Some(pool) = reset.impact_shockwave_pool.as_deref_mut() {
        pool.shockwaves.clear();
    }
    if let Some(pool) = reset.roche_debris_pool.as_deref_mut() {
        pool.streams.clear();
    }
    if let Some(pool) = reset.impact_ejecta_pool.as_deref_mut() {
        *pool = ImpactEjectaPool::default();
    }
    if let Some(tracker) = reset.fractured_shard_tracker.as_deref_mut() {
        *tracker = crate::rendering::effects::FracturedShardTracker::default();
    }
    if let Some(pool) = reset.tidal_pool.as_deref_mut() {
        *pool = TidalDisruptionPool::default();
    }
    if let Some(pool) = reset.kilonova_pool.as_deref_mut() {
        pool.clear();
    }
    if let Some(monitor) = reset.energy_monitor.as_deref_mut() {
        *monitor = EnergyMonitor::default();
    }
    if let Some(phase) = reset.phase_manager.as_deref_mut() {
        *phase = crate::game::phases::PhaseManager::default();
    }
    if let Some(theia) = reset.theia_state.as_deref_mut() {
        *theia = crate::simulation::accretion::TheiaImpactState::default();
    }
    if let Some(log) = reset.event_log.as_deref_mut() {
        log.clear();
    }
    if let Some(obs) = reset.observatory.as_deref_mut() {
        *obs = crate::simulation::observatory::ObservatoryState::default();
    }
    if let Some(civ_net) = reset.extra_resets.0.as_deref_mut() {
        *civ_net = crate::simulation::biology::CivilizationNetwork::default();
    }
    if let Some(cluster_evo) = reset.extra_resets.1.as_deref_mut() {
        *cluster_evo = crate::simulation::scenarios::ClusterEvolutionState::default();
    }
    if let Some(neighborhood) = reset.extra_resets.2.as_deref_mut() {
        *neighborhood = crate::simulation::scenarios::StellarNeighborhoodState::default();
    }
}

fn sync_campaign_swarm_and_camera(
    mission_id: CampaignMissionId,
    star_ent: Option<Entity>,
    disk_params: &DiskParameters,
    config: &mut SimulationConfig,
    reset: &mut CampaignLaunchReset<'_, '_>,
) {
    let has_disk = disk_params.disk_mass > 0.0;
    config.active_particles = if has_disk {
        config.target_particle_count as u32
    } else {
        0
    };
    for mut vis in reset.swarm_mesh_query.iter_mut() {
        *vis = if has_disk {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    if let Some(swarm) = reset.particle_swarm.as_deref_mut() {
        swarm.pending_gpu_accretions.clear();
        crate::rendering::particle_swarm::reseed_particle_swarm(swarm, disk_params, config);
    }
    let frame_r = match mission_id {
        CampaignMissionId::HabitableCosmos => 1_200.0,
        CampaignMissionId::Exodus => 32.0,
        CampaignMissionId::TheGrandTour | CampaignMissionId::SolarTwilight => 18.0,
        CampaignMissionId::TheStellarForge
        | CampaignMissionId::GenesisWorld
        | CampaignMissionId::SynestiaForge => 8.0,
        CampaignMissionId::BinaryNovaArchitect => 2.5,
    };
    if let Some(scenario) = reset.scenario_state.as_deref_mut() {
        scenario.scenario_time_years = 0.0;
        scenario.migration_active = false;
        scenario.current_preset = match mission_id {
            CampaignMissionId::SolarTwilight => {
                crate::simulation::scenarios::ScenarioPreset::DyingSunExodus
            }
            CampaignMissionId::HabitableCosmos => {
                crate::simulation::scenarios::ScenarioPreset::BigBangCosmology
            }
            CampaignMissionId::Exodus
            | CampaignMissionId::TheGrandTour
            | CampaignMissionId::GenesisWorld
            | CampaignMissionId::TheStellarForge
            | CampaignMissionId::SynestiaForge
            | CampaignMissionId::BinaryNovaArchitect => {
                crate::simulation::scenarios::ScenarioPreset::SolarNebulaMmsn
            }
        };
    }
    if mission_id == CampaignMissionId::HabitableCosmos {
        if let (Some(cosmo_state), Some(cosmo_cfg), Some(recomb)) = (
            reset.extra_resets.3.as_deref_mut(),
            reset.extra_resets.4.as_deref(),
            reset.extra_resets.5.as_deref_mut(),
        ) {
            let _ = crate::simulation::scenarios::reset_cosmology_for_big_bang(
                cosmo_state,
                cosmo_cfg,
                recomb,
            );
        }
    } else if let Some(cosmo_state) = reset.extra_resets.3.as_deref_mut() {
        cosmo_state.active = false;
    }
    if let Some(mut cam) = reset.camera_query.iter_mut().next() {
        cam.surface_horizon_mode = false;
        cam.set_focus_au(bevy::math::DVec3::ZERO);
        cam.set_target_focus_au(bevy::math::DVec3::ZERO);
        cam.target_entity = star_ent;
        cam.previous_target_entity = star_ent;
        cam.focus_transition_progress = 1.0;
        cam.radius = frame_r;
        cam.target_radius = frame_r;
    }
}

/// Handles launching new campaign missions, resetting the world and initializing mission objectives.
#[allow(
    clippy::too_many_arguments,
    reason = "Scenario reset requires standard simulation world parameters"
)]
pub fn handle_start_campaign_mission(
    mut commands: Commands,
    mut events: MessageReader<StartCampaignMissionEvent>,
    mut campaign_state: ResMut<CampaignState>,
    mut disk_params: ResMut<DiskParameters>,
    mut config: ResMut<SimulationConfig>,
    mut sim_time: ResMut<SimTime>,
    mut time_warp: ResMut<TimeWarp>,
    mut player_state: ResMut<PlayerInteractionState>,
    mut reload_gen: Option<ResMut<crate::simulation::scenarios::ScenarioReloadGeneration>>,
    mut render_origin: Option<ResMut<crate::rendering::origin::RenderOrigin>>,
    bodies_query: Query<Entity, With<CelestialBody>>,
    mut reset: CampaignLaunchReset<'_, '_>,
    mut toast: Option<ResMut<crate::game::ui::NotificationToast>>,
) {
    for event in events.read() {
        let mission_id = event.0;
        info!("🎯 Starting Campaign Mission: {:?}", mission_id);

        clear_campaign_world_and_pools(&mut commands, &bodies_query, &mut reset);

        // Reset clocks and clamp high time-warp back to 1x real-time so timed missions
        // (such as Exodus's 2,000-year supernova countdown) never blow past t=0 in one frame.
        sim_time.elapsed_years = 0.0;
        sim_time.current_dt_yr = config.base_dt_yr;
        time_warp.multiplier = 1.0;
        time_warp.is_reversed = false;
        time_warp.step_once = false;

        // Spawn mission world and synchronize disk particle swarm + camera framing
        *disk_params = DiskParameters::default();
        let star_ent =
            spawn_campaign_mission(mission_id, &mut commands, &mut disk_params, &mut config);
        sync_campaign_swarm_and_camera(mission_id, star_ent, &disk_params, &mut config, &mut reset);
        player_state.selected_entity = star_ent;
        if let Some(generation) = reload_gen.as_deref_mut() {
            generation.0 = generation.0.wrapping_add(1);
        }
        if let Some(origin) = render_origin.as_deref_mut() {
            origin.0 = bevy::math::DVec3::ZERO;
        }

        // Initialize campaign state
        campaign_state.active_mission = Some(mission_id);
        campaign_state.status = MissionStatus::InProgress;
        campaign_state.elapsed_mission_years = 0.0;
        campaign_state.objectives = create_mission_objectives(mission_id);
        campaign_state.reward_claimed = false;
        campaign_state.failure_reason = None;
        campaign_state.flyby_visited_entities.clear();
        campaign_state.stable_biosphere_years = 0.0;
        campaign_state.evacuated_probe_count = 0;
        let mods = campaign_state.chronicle.modifiers_for_chapter(mission_id);
        campaign_state.pending_chapter_modifiers = Some(mods);

        if let Some(ref mut t) = toast {
            let ch = super::consequences::CampaignChronicle::chapter_number(mission_id);
            t.message = format!("🎯 CHAPTER {ch} LAUNCHED // {}", mission_id.title());
            t.timer = 5.0;
        }
    }
}

/// Evaluates active campaign mission objectives each frame against the live simulation state.
#[allow(
    clippy::too_many_arguments,
    reason = "Comprehensive campaign evaluation queries ECS"
)]
pub fn evaluate_campaign_objectives(
    mut campaign_state: ResMut<CampaignState>,
    mut science_data: ResMut<ScienceData>,
    sim_time: Res<SimTime>,
    time_warp: Res<TimeWarp>,
    stars_query: Query<
        (
            &Mass,
            &IgnitionState,
            &Luminosity,
            Option<&StellarEvolutionState>,
        ),
        With<CentralStar>,
    >,
    bodies_query: Query<(
        Entity,
        &CelestialBody,
        &SimPosition,
        Option<&PlanetaryClimate>,
        Option<&Temperature>,
        Option<&VolatileInventory>,
    )>,
    civ_query: Query<(
        &SimPosition,
        Option<&crate::simulation::biology::types::CivilizationState>,
        Option<&BiosphereState>,
    )>,
    probes_query: Query<(Entity, &CelestialBody, &SimPosition, &SpaceProbe)>,
    v12_ctx: CampaignV12EvalContext<'_, '_>,
    mut complete_events: MessageWriter<CampaignMissionCompletedEvent>,
    mut fail_events: MessageWriter<CampaignMissionFailedEvent>,
    mut unlocked_techs: Option<ResMut<crate::simulation::economy::UnlockedTechs>>,
) {
    if !campaign_state.is_mission_active() || (time_warp.is_paused && !time_warp.step_once) {
        return;
    }

    let Some(mission_id) = campaign_state.active_mission else {
        return;
    };
    let dt_yr = sim_time.current_dt_yr;
    campaign_state.elapsed_mission_years += dt_yr;

    match mission_id {
        CampaignMissionId::TheStellarForge => {
            eval_stellar_forge(&mut campaign_state, &stars_query, &bodies_query);
        }
        CampaignMissionId::GenesisWorld => {
            eval_genesis_world(&mut campaign_state, dt_yr, &bodies_query);
        }
        CampaignMissionId::TheGrandTour => {
            eval_grand_tour(&mut campaign_state, &probes_query, &bodies_query);
        }
        CampaignMissionId::Exodus => {
            eval_exodus(&mut campaign_state, &stars_query, &probes_query);
        }
        CampaignMissionId::SolarTwilight => {
            eval_solar_twilight(&mut campaign_state, &stars_query, &civ_query);
        }
        CampaignMissionId::HabitableCosmos => {
            eval_habitable_cosmos(&mut campaign_state, &v12_ctx);
        }
        CampaignMissionId::SynestiaForge => {
            eval_synestia_forge(&mut campaign_state, &v12_ctx);
        }
        CampaignMissionId::BinaryNovaArchitect => {
            eval_binary_nova_architect(&mut campaign_state, &v12_ctx);
        }
    }

    check_mission_completion(
        mission_id,
        &mut campaign_state,
        &mut science_data,
        unlocked_techs.as_deref_mut(),
        &mut complete_events,
        &mut fail_events,
    );
}

fn eval_stellar_forge(
    state: &mut CampaignState,
    stars_query: &Query<
        (
            &Mass,
            &IgnitionState,
            &Luminosity,
            Option<&StellarEvolutionState>,
        ),
        With<CentralStar>,
    >,
    bodies_query: &Query<(
        Entity,
        &CelestialBody,
        &SimPosition,
        Option<&PlanetaryClimate>,
        Option<&Temperature>,
        Option<&VolatileInventory>,
    )>,
) {
    // 1. Check central star mass and ignition
    if let Some((star_mass, ignition, _, _)) = stars_query.iter().next() {
        if let Some(obj) = state.objectives.iter_mut().find(|o| o.id == "forge_mass") {
            obj.current_value = star_mass.0;
            if star_mass.0 >= obj.target_value {
                obj.is_completed = true;
            }
        }
        if let Some(obj) = state
            .objectives
            .iter_mut()
            .find(|o| o.id == "forge_ignition")
        {
            obj.current_value = if ignition.is_ignited { 1.0 } else { 0.0 };
            if ignition.is_ignited {
                obj.is_completed = true;
            }
        }
    }

    // 2. Check preservation of rocky protoplanet embryos
    let surviving_embryos = bodies_query
        .iter()
        .filter(|(_, body, pos, _, _, _)| {
            body.name.contains("Forge Rocky Embryo") && pos.0.length() < 20.0
        })
        .count();

    let ignition_done = state
        .objectives
        .iter()
        .any(|o| o.id == "forge_ignition" && o.is_completed);
    if let Some(obj) = state
        .objectives
        .iter_mut()
        .find(|o| o.id == "forge_preserve_embryos")
    {
        obj.current_value = surviving_embryos as f64;
        if surviving_embryos < 2 {
            obj.is_failed = true;
        } else if ignition_done {
            obj.is_completed = true;
        }
    }
    if surviving_embryos < 2 {
        state.failure_reason = Some(
            "A rocky protoplanet embryo was destroyed or ejected from the system!".to_string(),
        );
    }
}

fn eval_genesis_world(
    state: &mut CampaignState,
    dt_yr: f64,
    bodies_query: &Query<(
        Entity,
        &CelestialBody,
        &SimPosition,
        Option<&PlanetaryClimate>,
        Option<&Temperature>,
        Option<&VolatileInventory>,
    )>,
) {
    let candidate = bodies_query
        .iter()
        .find(|(_, body, _, _, _, _)| body.name.contains("Candidate Genesis"));

    let Some((_, _, _, opt_climate, opt_temp, opt_volatiles)) = candidate else {
        if let Some(obj) = state
            .objectives
            .iter_mut()
            .find(|o| o.id == "genesis_biosphere")
        {
            obj.is_failed = true;
        }
        state.failure_reason = Some("Candidate Genesis was destroyed or ejected!".to_string());
        return;
    };

    let temp_k = opt_climate.map_or_else(
        || opt_temp.map_or(160.0, |t| t.0),
        |c| f64::from(c.surface_temperature_k),
    );
    let water_frac = opt_volatiles.map_or_else(
        || opt_climate.map_or(0.0, |c| f64::from((1.0 - c.ice_coverage_frac).max(0.0))),
        |v| f64::from(v.ocean_coverage_frac),
    );

    let is_temp_habitable = (273.0..=320.0).contains(&temp_k);
    if let Some(obj) = state.objectives.iter_mut().find(|o| o.id == "genesis_temp") {
        obj.current_value = temp_k;
        if is_temp_habitable {
            obj.is_completed = true;
        }
    }

    let is_water_habitable = water_frac >= 0.20;
    if let Some(obj) = state
        .objectives
        .iter_mut()
        .find(|o| o.id == "genesis_oceans")
    {
        obj.current_value = water_frac;
        if is_water_habitable {
            obj.is_completed = true;
        }
    }

    if is_temp_habitable && is_water_habitable {
        state.stable_biosphere_years += dt_yr;
    }

    if let Some(obj) = state
        .objectives
        .iter_mut()
        .find(|o| o.id == "genesis_biosphere")
    {
        obj.current_value = state.stable_biosphere_years;
        if state.stable_biosphere_years >= obj.target_value {
            obj.is_completed = true;
        }
    }
}

fn eval_grand_tour(
    state: &mut CampaignState,
    probes_query: &Query<(Entity, &CelestialBody, &SimPosition, &SpaceProbe)>,
    bodies_query: &Query<(
        Entity,
        &CelestialBody,
        &SimPosition,
        Option<&PlanetaryClimate>,
        Option<&Temperature>,
        Option<&VolatileInventory>,
    )>,
) {
    let voyager = probes_query
        .iter()
        .find(|(_, body, _, _)| body.name.contains("Voyager"));

    if voyager.is_none() {
        if let Some(obj) = state
            .objectives
            .iter_mut()
            .find(|o| o.id == "tour_probe_survival")
        {
            obj.is_failed = true;
        }
        state.failure_reason = Some("Voyager III probe was destroyed or lost!".to_string());
        return;
    }

    // Flyby proximity threshold is 0.50 AU across Voyager III or any player-launched probes
    for (_, _, probe_pos, _) in probes_query.iter() {
        for (planet_ent, planet_body, planet_pos, _, _, _) in bodies_query.iter() {
            if planet_body.name.starts_with("Planet ")
                && (probe_pos.0 - planet_pos.0).length() <= 0.50
            {
                state.flyby_visited_entities.insert(planet_ent);
            }
        }
    }

    let flyby_count = state.flyby_visited_entities.len();
    let flyby_done = flyby_count >= 4;
    if let Some(obj) = state.objectives.iter_mut().find(|o| o.id == "tour_flybys") {
        obj.current_value = flyby_count as f64;
        if flyby_done {
            obj.is_completed = true;
        }
    }

    if let Some(obj) = state
        .objectives
        .iter_mut()
        .find(|o| o.id == "tour_probe_survival")
    {
        obj.current_value = 1.0;
        if flyby_done {
            obj.is_completed = true;
        }
    }
}

fn eval_exodus(
    state: &mut CampaignState,
    stars_query: &Query<
        (
            &Mass,
            &IgnitionState,
            &Luminosity,
            Option<&StellarEvolutionState>,
        ),
        With<CentralStar>,
    >,
    probes_query: &Query<(Entity, &CelestialBody, &SimPosition, &SpaceProbe)>,
) {
    // 1. Count escaped spacecraft (> 200 AU), including both pre-spawned Ark Colony Ships
    // and player-launched evacuation probes sent from Haven IV to Sedna Sanctuary / Oort Haven.
    let escaped_count = probes_query
        .iter()
        .filter(|(_, _, pos, _)| pos.0.length() >= 200.0)
        .count();

    state.evacuated_probe_count = escaped_count;
    if let Some(obj) = state
        .objectives
        .iter_mut()
        .find(|o| o.id == "exodus_evacuate")
    {
        obj.current_value = escaped_count as f64;
        if escaped_count >= obj.target_value as usize {
            obj.is_completed = true;
        }
    }

    // 2. Check if supernova occurred before evacuation completed
    let is_supernova = stars_query.iter().any(|(_, _, _, opt_evo)| {
        opt_evo.is_some_and(|e| {
            matches!(
                e.phase,
                StellarEvolutionPhase::SupernovaExplosion
                    | StellarEvolutionPhase::NeutronStarPulsar
                    | StellarEvolutionPhase::MagnetarRemnant
                    | StellarEvolutionPhase::BlackHoleRemnant
            )
        })
    });

    let evacuation_done = state
        .objectives
        .iter()
        .any(|o| o.id == "exodus_evacuate" && o.is_completed);

    if let Some(obj) = state
        .objectives
        .iter_mut()
        .find(|o| o.id == "exodus_outrun_supernova")
    {
        if is_supernova && !evacuation_done {
            obj.is_failed = true;
            state.failure_reason = Some(
                "The red supergiant exploded before the colony ships escaped beyond 200 AU!"
                    .to_string(),
            );
        } else if evacuation_done {
            obj.current_value = 1.0;
            obj.is_completed = true;
        }
    }
}

fn eval_solar_twilight(
    state: &mut CampaignState,
    stars_query: &Query<
        (
            &Mass,
            &IgnitionState,
            &Luminosity,
            Option<&StellarEvolutionState>,
        ),
        With<CentralStar>,
    >,
    civ_query: &Query<(
        &SimPosition,
        Option<&crate::simulation::biology::types::CivilizationState>,
        Option<&BiosphereState>,
    )>,
) {
    let star_lum = stars_query
        .iter()
        .next()
        .map_or(0.0, |(_, _, lum, _)| lum.0);
    if let Some(obj) = state
        .objectives
        .iter_mut()
        .find(|o| o.id == "twilight_hz_shift")
    {
        obj.current_value = star_lum;
        if star_lum >= obj.target_value {
            obj.is_completed = true;
        }
    }

    let outer_colonies = civ_query
        .iter()
        .filter(|(pos, opt_civ, _)| pos.0.length() >= 4.5 && opt_civ.is_some_and(|c| c.is_colony))
        .count();
    if let Some(obj) = state
        .objectives
        .iter_mut()
        .find(|o| o.id == "twilight_relocate")
    {
        obj.current_value = outer_colonies as f64;
        if outer_colonies >= obj.target_value as usize {
            obj.is_completed = true;
        }
    }

    let living_outer_sanctuaries = civ_query
        .iter()
        .filter(|(pos, opt_civ, opt_bio)| {
            pos.0.length() >= 4.5
                && (opt_civ.is_some_and(|c| c.is_colony)
                    || opt_bio.is_some_and(|b| {
                        b.biomass_coverage_frac > 0.05 || b.hydrothermal_biomass > 0.05
                    }))
        })
        .count();
    let any_living_civ = civ_query.iter().any(|(_, opt_civ, opt_bio)| {
        opt_civ.is_some()
            || opt_bio
                .is_some_and(|b| b.biomass_coverage_frac > 0.05 || b.hydrothermal_biomass > 0.05)
    });

    if let Some(obj) = state
        .objectives
        .iter_mut()
        .find(|o| o.id == "twilight_survive")
    {
        if !any_living_civ {
            obj.is_failed = true;
            state.failure_reason = Some(
                "All biospheres and colonies perished during the Red Giant ascent!".to_string(),
            );
        } else if star_lum >= 50.0 && living_outer_sanctuaries >= 1 {
            obj.current_value = 1.0;
            obj.is_completed = true;
        }
    }
}

fn eval_habitable_cosmos(state: &mut CampaignState, ctx: &CampaignV12EvalContext<'_, '_>) {
    let (omega_k, omega_b) = ctx
        .cosmology_config
        .as_deref()
        .map_or((0.0, 0.049), |config| (config.omega_k(), config.omega_b));
    let flat_fertile = omega_k.abs() <= 0.05 && (0.03..=0.08).contains(&omega_b);
    let lrd_count = ctx.cosmology_state.as_deref().map_or(0, |s| s.lrd_count);

    if let Some(obj) = state
        .objectives
        .iter_mut()
        .find(|o| o.id == "cosmos_flatness")
    {
        obj.current_value = if flat_fertile { 1.0 } else { 0.0 };
        obj.is_completed = flat_fertile;
    }
    if let Some(obj) = state.objectives.iter_mut().find(|o| o.id == "cosmos_lrd") {
        obj.current_value = f64::from(lrd_count);
        obj.is_completed = f64::from(lrd_count) >= obj.target_value;
    }
}

fn eval_synestia_forge(state: &mut CampaignState, ctx: &CampaignV12EvalContext<'_, '_>) {
    let proto_earth = ctx
        .campaign_bodies
        .iter()
        .find(|(_, body)| body.name == "Proto-Earth" || body.name == "Earth")
        .map(|(entity, _)| entity);
    let has_impact = ctx.theia_state.as_deref().is_some_and(|t| t.moon_formed)
        || ctx.synestia_markers.iter().next().is_some();
    if let Some(obj) = state
        .objectives
        .iter_mut()
        .find(|o| o.id == "synestia_impact")
        && has_impact
    {
        obj.current_value = 1.0;
        obj.is_completed = true;
    }

    let moon_count = proto_earth.map_or(0, |parent| {
        ctx.satellites
            .iter()
            .filter(|(_, body, satellite)| {
                satellite.parent == parent
                    && (body.body_type == BodyType::Moon || body.name.contains("Moon"))
            })
            .count()
    });
    if let Some(obj) = state
        .objectives
        .iter_mut()
        .find(|o| o.id == "synestia_moon")
    {
        obj.current_value = moon_count as f64;
        if moon_count as f64 >= obj.target_value {
            obj.is_completed = true;
        }
    }

    if state.elapsed_mission_years > 1.0
        && proto_earth.is_none()
        && let Some(obj) = state
            .objectives
            .iter_mut()
            .find(|o| o.id == "synestia_impact")
    {
        obj.is_failed = true;
        state.failure_reason =
            Some("Proto-Earth was lost before the Moon-forming impact.".to_string());
    }
}

fn eval_binary_nova_architect(state: &mut CampaignState, ctx: &CampaignV12EvalContext<'_, '_>) {
    let has_roche = ctx.roche_overflows.iter().next().is_some();
    if let Some(obj) = state.objectives.iter_mut().find(|o| o.id == "binary_roche")
        && has_roche
    {
        obj.current_value = 1.0;
        obj.is_completed = true;
    }

    let has_eruption = ctx.cataclysmics.iter().any(|cv| cv.nova_count >= 1)
        || ctx
            .supernova_events
            .as_deref()
            .is_some_and(|m| !m.is_empty());
    if let Some(obj) = state
        .objectives
        .iter_mut()
        .find(|o| o.id == "binary_eruption")
        && has_eruption
    {
        obj.current_value = 1.0;
        obj.is_completed = true;
    }
}

fn check_mission_completion(
    mission: CampaignMissionId,
    state: &mut CampaignState,
    science_data: &mut ScienceData,
    unlocked_techs: Option<&mut crate::simulation::economy::UnlockedTechs>,
    complete_events: &mut MessageWriter<CampaignMissionCompletedEvent>,
    fail_events: &mut MessageWriter<CampaignMissionFailedEvent>,
) {
    let has_failure = state.objectives.iter().any(|o| o.is_failed);
    let all_completed = state
        .objectives
        .iter()
        .all(|o| !o.is_mandatory || o.is_completed);

    if has_failure && state.status != MissionStatus::Defeat {
        state.status = MissionStatus::Defeat;
        let reason = state
            .failure_reason
            .clone()
            .unwrap_or_else(|| "Mission objective failed".to_string());
        fail_events.write(CampaignMissionFailedEvent { mission, reason });
    } else if all_completed && state.status != MissionStatus::Victory {
        state.status = MissionStatus::Victory;
        state.completed_missions.insert(mission);

        let primary_metric = match mission {
            CampaignMissionId::TheStellarForge => state
                .objectives
                .iter()
                .find(|o| o.id == "forge_mass")
                .map_or(0.08, |o| o.current_value),
            CampaignMissionId::GenesisWorld => state
                .objectives
                .iter()
                .find(|o| o.id == "genesis_oceans")
                .map_or(0.20, |o| o.current_value),
            _ => 0.0,
        };
        let branch = super::consequences::classify_chapter_outcome(
            mission,
            state.elapsed_mission_years,
            primary_metric,
            state.evacuated_probe_count,
        );
        let surviving = state.evacuated_probe_count.max(1) as u32;
        state
            .chronicle
            .record_outcome(mission, branch, state.elapsed_mission_years, surviving);
        if let Some(techs) = unlocked_techs {
            state.chronicle.apply_tech_unlocks(techs);
        }

        if !state.reward_claimed {
            let reward = mission.reward_science();
            science_data.points += reward;
            science_data.lifetime_points += reward;
            state.reward_claimed = true;

            complete_events.write(CampaignMissionCompletedEvent {
                mission,
                science_reward: reward,
            });
        }
    }
}

/// Applies deferred [`CampaignModifiers`] from completed prior chapters once newly spawned chapter
/// entities exist in the ECS world.
#[allow(
    clippy::type_complexity,
    reason = "Applies connected-campaign carry-over modifiers across spawned stars, worlds, civs, and probes"
)]
pub fn apply_pending_campaign_modifiers_system(
    mut campaign_state: ResMut<CampaignState>,
    mut science_data: Option<ResMut<ScienceData>>,
    mut unlocked_techs: Option<ResMut<crate::simulation::economy::UnlockedTechs>>,
    mut stars: Query<&mut Luminosity, With<CentralStar>>,
    mut worlds: Query<(
        Option<&mut VolatileInventory>,
        Option<&mut crate::simulation::biology::types::CivilizationState>,
        Option<&mut crate::simulation::biology::BiosphereEvolutionState>,
    )>,
    mut probes: Query<&mut SpaceProbe>,
) {
    let Some(mods) = campaign_state.pending_chapter_modifiers.take() else {
        return;
    };
    if let Some(ref mut techs) = unlocked_techs {
        campaign_state.chronicle.apply_tech_unlocks(techs);
    }
    if mods.starting_science_bonus > 0.0
        && let Some(ref mut sci) = science_data
    {
        sci.add_science(mods.starting_science_bonus);
    }
    if (mods.star_luminosity_mult - 1.0).abs() > 1e-4 {
        for mut lum in &mut stars {
            lum.0 *= mods.star_luminosity_mult;
        }
    }
    for (opt_vol, opt_civ, opt_evo) in &mut worlds {
        if let Some(mut vol) = opt_vol
            && (mods.volatile_bonus_mult - 1.0).abs() > 1e-4
        {
            vol.delivered_water_m_earth *= f64::from(mods.volatile_bonus_mult);
            vol.ocean_coverage_frac = (vol.ocean_coverage_frac * mods.volatile_bonus_mult).min(1.0);
        }
        if let Some(mut civ) = opt_civ {
            civ.mineral_stockpile =
                (civ.mineral_stockpile * mods.mineral_stockpile_mult).clamp(5.0, 10_000.0);
            civ.stability = (civ.stability + mods.civ_stability_bonus).clamp(0.05, 1.0);
            civ.kardashev_level = (civ.kardashev_level + mods.civ_kardashev_bonus).clamp(0.4, 2.2);
            civ.defense_readiness =
                (civ.defense_readiness + mods.civ_defense_bonus).clamp(0.0, 1.0);
        }
        if let Some(mut evo) = opt_evo
            && mods.biosphere_resilience_bonus > 0.0
        {
            evo.resilience = (evo.resilience + mods.biosphere_resilience_bonus).clamp(0.1, 0.98);
        }
    }
    if (mods.probe_dv_mult - 1.0).abs() > 1e-4 {
        for mut probe in &mut probes {
            probe.mcc_delta_v_remaining_kms =
                (probe.mcc_delta_v_remaining_kms.max(4.0) * mods.probe_dv_mult).min(40.0);
        }
    }
}
