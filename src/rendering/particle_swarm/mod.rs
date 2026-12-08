//! High-performance real-time particle swarm renderer for glowing protoplanetary particles.

pub mod billboards;
pub mod material;
pub mod promotions;
pub mod setup;
pub mod simulation;

use bevy::math::DVec3;
use bevy::prelude::*;
use std::f32::consts::PI;

use crate::simulation::components::*;
use crate::simulation::resources::*;
use crate::utils::constants::*;

pub use billboards::{
    sync_mesh_attributes, update_billboard_mesh_quads, update_gpu_billboard_mesh,
    update_gpu_billboard_mesh_selective, update_gpu_billboard_mesh_with_normals,
};
pub use material::{ParticleSwarmMaterial, ParticleSwarmUniforms};
pub use promotions::{
    check_clump_promotions, determine_promoted_body_type_and_name, replenish_cleared_particles,
    spawn_promoted_bodies, spawn_promoted_body,
};
pub use setup::{
    clear_inner_swarm_particles, create_soft_particle_texture, reseed_particle_swarm,
    setup_particle_swarm,
};
pub use simulation::{
    ParticleIntegrationParams, apply_particle_accretion_to_bodies, build_spatial_hash_bins,
    compute_gas_aerodynamic_drift, integrate_particles_and_collect_accretions,
    process_particle_collisions_and_sticking,
};

/// Marker component for the 50,000 particle visual swarm mesh.
#[derive(Component)]
pub struct ParticleSwarmMesh;

/// Zero-vertex placeholder mesh swapped onto [`ParticleSwarmMesh`] while GPU Vertex Pulling
/// renders all 500k particles directly from VRAM, eliminating redundant legacy mesh draws
/// without mutating scenario-controlled [`Visibility`].
#[derive(Resource, Debug, Clone)]
pub struct ParticleSwarmEmptyMesh(pub Handle<Mesh>);

/// CPU storage for particle state synchronized with visual mesh buffers.
#[derive(Resource)]
pub struct ParticleSwarmData {
    pub positions: Vec<[f32; 3]>,
    pub velocities: Vec<[f32; 3]>,
    pub masses: Vec<f32>,
    pub compositions: Vec<Composition>,
    pub temperatures: Vec<f32>,
    pub colors: Vec<[f32; 4]>,
    pub mesh_positions: Vec<[f32; 3]>,
    pub mesh_colors: Vec<[f32; 4]>,
    pub bin_heads: Vec<i32>,
    pub bin_next: Vec<i32>,
    pub mesh_handle: Handle<Mesh>,
    pub count: usize,
    pub base_mass: f32,
    pub is_dirty: bool,
    pub pending_gpu_accretions: Vec<(usize, f32)>,
}

fn sync_swarm_mesh_handle_for_gpu_pulling(
    gpu_active: bool,
    data: &mut ParticleSwarmData,
    empty_mesh: Option<&ParticleSwarmEmptyMesh>,
    mesh_query: &mut Query<(&mut Mesh3d, &mut Transform), With<ParticleSwarmMesh>>,
) {
    let target = if gpu_active && let Some(empty) = empty_mesh {
        &empty.0
    } else {
        &data.mesh_handle
    };
    for (mut mesh3d, _) in mesh_query.iter_mut() {
        if mesh3d.0 != *target {
            mesh3d.0 = target.clone();
            if !gpu_active {
                data.is_dirty = true;
            }
        }
    }
}

fn sync_swarm_material_render_scale(
    render_scale: f32,
    opt_materials: &mut Option<ResMut<Assets<ParticleSwarmMaterial>>>,
    mat_query: &Query<&MeshMaterial3d<ParticleSwarmMaterial>, With<ParticleSwarmMesh>>,
) {
    let Some(materials) = opt_materials.as_deref_mut() else {
        return;
    };
    for handle in mat_query.iter() {
        if let Some(mat) = materials.get(&handle.0)
            && (mat.uniforms.params.x - render_scale).abs() <= 1e-5
        {
            continue;
        }
        if let Some(mut mat) = materials.get_mut(&handle.0) {
            mat.uniforms.params.x = render_scale;
        }
    }
}

fn flush_dirty_mesh_if_paused(
    swarm: &mut Option<ResMut<ParticleSwarmData>>,
    disk_params: &DiskParameters,
    meshes: &mut Assets<Mesh>,
) {
    if let Some(data) = swarm
        && data.is_dirty
    {
        update_gpu_billboard_mesh(data, disk_params, meshes);
        data.is_dirty = false;
    }
}

fn compute_tractor_pos_mass(player_state: &PlayerInteractionState) -> [f32; 4] {
    if let (PlayerTool::GravitationalTractor, Some(pos)) =
        (player_state.active_tool, player_state.tractor_position)
    {
        [
            pos.x as f32,
            pos.y as f32,
            pos.z as f32,
            player_state.tractor_mass as f32,
        ]
    } else {
        [0.0; 4]
    }
}

pub fn compute_swarm_sim_dt(
    sim_time: &SimTime,
    time_warp: &TimeWarp,
    config: &SimulationConfig,
) -> f32 {
    if time_warp.is_paused && !time_warp.step_once {
        0.0
    } else if sim_time.current_dt_yr > 0.0 && sim_time.current_dt_yr.is_finite() {
        sim_time.current_dt_yr as f32
    } else if sim_time.step_count == 0 {
        let dt = (config.base_dt_yr * time_warp.multiplier.max(TimeWarp::MIN_SPEED)) as f32;
        if dt.is_finite() { dt.max(0.0) } else { 0.0 }
    } else {
        0.0
    }
}

#[derive(Resource, Default)]
pub struct SwarmPreStepPositions {
    pub star_pos: Option<(Option<Entity>, DVec3)>,
    pub bodies: rustc_hash::FxHashMap<Entity, DVec3>,
}

/// Captures exact pre-step positions of the central star and massive bodies before
/// `step_physics_simulation` advances them, avoiding first-frame back-projection error
/// when bodies experience strong gravitational acceleration over large `dt`.
pub fn snapshot_particle_swarm_pre_physics(
    mut pre_step: ResMut<SwarmPreStepPositions>,
    star_query: Query<(Entity, &SimPosition), With<CentralStar>>,
    massive_query: Query<(Entity, &SimPosition), Without<CentralStar>>,
) {
    pre_step.star_pos = star_query.iter().next().map(|(e, p)| (Some(e), p.0));
    pre_step.bodies.clear();
    for (e, p) in massive_query.iter() {
        pre_step.bodies.insert(e, p.0);
    }
}

#[derive(Default)]
pub struct SwarmPrevState {
    prev_positions: rustc_hash::FxHashMap<Entity, DVec3>,
    next_positions: rustc_hash::FxHashMap<Entity, DVec3>,
    prev_star_state: Option<(Option<Entity>, DVec3)>,
    prev_reload_gen: u64,
    prev_elapsed_yr: f64,
    last_size_state: (usize, f32, f64, bool, usize, u32),
}

type SwarmMassiveBodiesQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimPosition,
        Option<&'static SimVelocity>,
        &'static mut Mass,
        &'static mut Radius,
        Option<&'static mut Composition>,
        &'static mut CelestialBody,
        Option<&'static mut VolatileInventory>,
        Option<&'static SatelliteOf>,
    ),
    Without<CentralStar>,
>;

type SwarmCentralStarQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimPosition,
        Option<&'static SimVelocity>,
        &'static Mass,
        &'static IgnitionState,
        Option<&'static BlackHoleStarState>,
        &'static CelestialBody,
    ),
    With<CentralStar>,
>;

#[allow(
    clippy::too_many_arguments,
    reason = "Protoplanetary disk evolution step"
)]
fn step_protoplanetary_disk_mechanics(
    commands: &mut Commands,
    data: &mut ParticleSwarmData,
    params: &ParticleIntegrationParams,
    massive_query: &mut SwarmMassiveBodiesQuery<'_, '_>,
    massive_bodies: &[(Entity, DVec3, f64, BodyType)],
    prev_star_pos: DVec3,
    curr_star_pos: DVec3,
    prev_massive_positions: &[DVec3],
    disk_params: &DiskParameters,
    config: &mut SimulationConfig,
    speed_mult: f32,
    elapsed_years: f64,
) -> bool {
    const MAX_CPU_SUBSTEPS: usize = 64;
    const MAX_COMPANION_CPU_SUBSTEPS: usize = 2048;
    const CPU_SUBSTEP_MAX_DISP_AU: f64 = 0.25;
    let accreted_events = if params.gpu_active || params.visual_flow_dt <= 0.0 {
        Vec::new()
    } else {
        let base_substeps =
            ((params.visual_flow_dt / 0.015).ceil() as usize).clamp(1, MAX_CPU_SUBSTEPS);
        let mut max_companion_disp = if prev_star_pos.is_finite() && curr_star_pos.is_finite() {
            curr_star_pos.distance(prev_star_pos)
        } else {
            0.0
        };
        for (idx, &(_ent, curr_pos, mass, _btype)) in massive_bodies.iter().enumerate() {
            if mass >= 0.08
                && let Some(&prev_pos) = prev_massive_positions.get(idx)
            {
                let d = curr_pos.distance(prev_pos);
                if d.is_finite() {
                    max_companion_disp = max_companion_disp.max(d);
                }
            }
        }
        let disp_substeps = if max_companion_disp > CPU_SUBSTEP_MAX_DISP_AU {
            (max_companion_disp / CPU_SUBSTEP_MAX_DISP_AU).ceil() as usize
        } else {
            1
        };
        let n_substeps = base_substeps
            .max(disp_substeps)
            .min(MAX_COMPANION_CPU_SUBSTEPS);
        if n_substeps <= 1 {
            integrate_particles_and_collect_accretions(data, params)
        } else {
            let sub_dt = params.visual_flow_dt / (n_substeps as f32);
            let mut sub_bodies = Vec::with_capacity(massive_bodies.len());
            let mut all_accretions = Vec::new();
            for s in 0..n_substeps {
                let alpha = (s as f64 + 0.5) / (n_substeps as f64);
                let interp_star = prev_star_pos.lerp(curr_star_pos, alpha);
                sub_bodies.clear();
                for (idx, &(ent, curr_pos, mass, btype)) in massive_bodies.iter().enumerate() {
                    let prev_pos = prev_massive_positions.get(idx).copied().unwrap_or(curr_pos);
                    let interp_pos = prev_pos.lerp(curr_pos, alpha);
                    sub_bodies.push((ent, interp_pos, mass, btype));
                }
                let sub_params = ParticleIntegrationParams {
                    star_pos_f32: [
                        interp_star.x as f32,
                        interp_star.y as f32,
                        interp_star.z as f32,
                    ],
                    star_m: params.star_m,
                    g_const: params.g_const,
                    shockwave_r: params.shockwave_r,
                    enable_gas_drag: params.enable_gas_drag,
                    gas_scale: params.gas_scale,
                    star_is_ignited: params.star_is_ignited,
                    quasar_blown_out: params.quasar_blown_out,
                    tractor_pos_mass: params.tractor_pos_mass,
                    speed_mult: params.speed_mult,
                    visual_flow_dt: sub_dt,
                    gpu_active: params.gpu_active,
                    lhb_active: params.lhb_active,
                    lhb_resonance: params.lhb_resonance,
                    disk_params: params.disk_params,
                    massive_bodies: &sub_bodies,
                    base_mass: params.base_mass,
                };
                all_accretions.extend(integrate_particles_and_collect_accretions(
                    data,
                    &sub_params,
                ));
            }
            all_accretions
        }
    };
    let had_accretions = !accreted_events.is_empty() || !data.pending_gpu_accretions.is_empty();
    let mut pending_accretions = std::mem::take(&mut data.pending_gpu_accretions);
    apply_particle_accretion_to_bodies_with_vel(
        massive_query,
        massive_bodies,
        accreted_events,
        &mut pending_accretions,
        f64::from(params.star_m),
        params.gas_scale,
        disk_params,
    );
    data.pending_gpu_accretions = pending_accretions;

    // When GPU Vertex Pulling is active, particle positions stay purely in VRAM (no 24 MB readback
    // and no 500k CPU loop); only compact GPU accretion events are applied on CPU.
    if params.gpu_active {
        return had_accretions;
    }

    let prev_active = config.active_particles;
    let had_promotions = step_cpu_disk_promotions_and_replenish(
        commands,
        data,
        params,
        massive_query,
        massive_bodies.len(),
        disk_params,
        config,
        speed_mult,
        elapsed_years,
    );

    if had_accretions || had_promotions {
        data.is_dirty = true;
    }

    had_accretions || had_promotions || config.active_particles != prev_active
}

#[allow(
    clippy::too_many_arguments,
    reason = "Coordinates CPU spatial coagulation, circumplanetary exomoon nucleation, and particle replenishment"
)]
fn step_cpu_disk_promotions_and_replenish(
    commands: &mut Commands,
    data: &mut ParticleSwarmData,
    params: &ParticleIntegrationParams,
    massive_query: &SwarmMassiveBodiesQuery<'_, '_>,
    current_ecs_count: usize,
    disk_params: &DiskParameters,
    config: &mut SimulationConfig,
    speed_mult: f32,
    elapsed_years: f64,
) -> bool {
    if elapsed_years >= 15.0 {
        build_spatial_hash_bins(data, disk_params);
        process_particle_collisions_and_sticking(data, disk_params, speed_mult);
    }

    let is_massive_disk = params.star_m > 10.0;
    let had_cpd_moons = if !is_massive_disk && elapsed_years >= 15.0 {
        let mut hosts = promotions::collect_giant_hosts_from_iter(
            massive_query.iter().map(|(e, p, v, m, r, _, b, _, s)| {
                (
                    e,
                    p.0,
                    v.map_or(DVec3::ZERO, |vv| vv.0),
                    m.0,
                    r.0,
                    b.body_type,
                    b.name.as_str(),
                    s,
                )
            }),
            f64::from(params.star_m),
        );
        !crate::simulation::accretion::nucleate_circumplanetary_moons_from_swarm(
            commands,
            data,
            &mut hosts,
            disk_params,
            elapsed_years,
        )
        .is_empty()
    } else {
        false
    };
    let (promotions, active_count) = check_clump_promotions(
        data,
        disk_params,
        current_ecs_count,
        is_massive_disk,
        elapsed_years,
    );
    let had_promotions = !promotions.is_empty() || had_cpd_moons;
    spawn_promoted_bodies(commands, promotions, disk_params, is_massive_disk);

    replenish_cleared_particles(
        data,
        disk_params,
        config,
        params.star_is_ignited,
        speed_mult,
        active_count,
    );
    had_promotions
}

fn apply_particle_accretion_to_bodies_with_vel(
    massive_query: &mut SwarmMassiveBodiesQuery<'_, '_>,
    massive_bodies: &[(Entity, DVec3, f64, BodyType)],
    accreted_events: Vec<(Entity, f64)>,
    pending_gpu_accretions: &mut Vec<(usize, f32)>,
    star_mass: f64,
    gas_scale: f32,
    disk_params: &DiskParameters,
) {
    if accreted_events.is_empty() && pending_gpu_accretions.is_empty() {
        return;
    }
    let mut mass_gains: rustc_hash::FxHashMap<Entity, f64> = rustc_hash::FxHashMap::default();
    for (ent, delta_m) in accreted_events {
        *mass_gains.entry(ent).or_insert(0.0) += delta_m;
    }
    for (body_idx, delta_m) in pending_gpu_accretions.drain(..) {
        if let Some(&(ent, ..)) = massive_bodies.get(body_idx) {
            *mass_gains.entry(ent).or_insert(0.0) += f64::from(delta_m);
        }
    }

    for (ent, pos, _vel_opt, mut mass, mut radius, opt_comp, mut body, mut opt_vol, _) in
        massive_query.iter_mut()
    {
        if let Some(&gain) = mass_gains.get(&ent)
            && let Some(mut comp) = opt_comp
        {
            simulation::apply_single_body_accretion(
                &mut mass,
                &mut radius,
                &mut comp,
                &mut body,
                opt_vol.as_deref_mut(),
                gain,
                pos.0.length(),
                star_mass,
                gas_scale,
                disk_params,
            );
        }
    }
}

fn collect_sorted_massive_bodies(
    massive_query: &SwarmMassiveBodiesQuery<'_, '_>,
    sim_dt: f32,
    prev_state: &mut SwarmPrevState,
    pre_step: Option<&SwarmPreStepPositions>,
) -> (Vec<(Entity, DVec3, f64, BodyType)>, Vec<DVec3>) {
    let dt_f64 = f64::from(sim_dt);
    prev_state.next_positions.clear();
    let mut entries: Vec<(Entity, DVec3, DVec3, f64, BodyType)> = massive_query
        .iter()
        .map(|(e, p, vel_opt, m, _, _, body, _, _)| {
            let curr_pos = p.0;
            let prev_pos = prev_state
                .prev_positions
                .get(&e)
                .copied()
                .or_else(|| pre_step.and_then(|ps| ps.bodies.get(&e).copied()))
                .unwrap_or_else(|| {
                    let vel = vel_opt.map_or(DVec3::ZERO, |v| v.0);
                    let back = curr_pos - vel * dt_f64;
                    if back.is_finite() { back } else { curr_pos }
                });
            prev_state.next_positions.insert(e, curr_pos);
            (e, curr_pos, prev_pos, m.0, body.body_type)
        })
        .collect();
    entries.sort_by(|a, b| b.3.total_cmp(&a.3).then_with(|| a.0.cmp(&b.0)));

    std::mem::swap(
        &mut prev_state.prev_positions,
        &mut prev_state.next_positions,
    );
    prev_state.next_positions.clear();

    let mut massive_bodies = Vec::with_capacity(entries.len());
    let mut prev_positions = Vec::with_capacity(entries.len());
    for (e, curr_pos, prev_pos, mass, btype) in entries {
        massive_bodies.push((e, curr_pos, mass, btype));
        prev_positions.push(prev_pos);
    }
    (massive_bodies, prev_positions)
}

fn build_particle_integration_params<'a>(
    star: (
        &SimPosition,
        &Mass,
        &IgnitionState,
        Option<&BlackHoleStarState>,
        &CelestialBody,
    ),
    sim: (
        &SimulationConfig,
        &PlayerInteractionState,
        &TimeWarp,
        Option<&crate::game::phases::LateHeavyBombardmentState>,
    ),
    disk_params: &'a DiskParameters,
    massive_bodies: &'a [(Entity, DVec3, f64, BodyType)],
    (base_mass, gpu_active, sim_dt): (f32, bool, f32),
) -> ParticleIntegrationParams<'a> {
    let (star_pos, star_mass, ignition, opt_bhs, star_body) = star;
    let (config, player_state, time_warp, lhb_state) = sim;
    let quasar_blown_out =
        opt_bhs.is_some_and(|s| s.is_blown_out) || star_body.body_type == BodyType::BlackHole;
    let speed_mult = time_warp.multiplier as f32;
    let (lhb_active, lhb_resonance) =
        lhb_state.map_or((false, false), |lhb| (lhb.is_active, lhb.resonance_crossed));
    ParticleIntegrationParams {
        star_pos_f32: [star_pos.x as f32, star_pos.y as f32, star_pos.z as f32],
        star_m: star_mass.0 as f32,
        g_const: G_ASTRO as f32,
        shockwave_r: ignition.shockwave_radius as f32,
        enable_gas_drag: config.enable_gas_drag,
        gas_scale: config.gas_density_scale,
        star_is_ignited: ignition.is_ignited,
        quasar_blown_out,
        tractor_pos_mass: compute_tractor_pos_mass(player_state),
        speed_mult,
        visual_flow_dt: sim_dt,
        gpu_active,
        lhb_active,
        lhb_resonance,
        disk_params,
        massive_bodies,
        base_mass,
    }
}

fn sync_swarm_render_origin(
    opt_origin: Option<&crate::rendering::origin::RenderOrigin>,
    swarm_mesh_query: &mut Query<(&mut Mesh3d, &mut Transform), With<ParticleSwarmMesh>>,
) {
    let target_t = -opt_origin.copied().unwrap_or_default().0.as_vec3();
    for (_mesh, mut tf) in swarm_mesh_query.iter_mut() {
        if tf.translation != target_t {
            tf.translation = target_t;
        }
    }
}

fn reset_swarm_tracking_after_reload(
    prev_state: &mut SwarmPrevState,
    reload_generation: u64,
    elapsed_years: f64,
    is_reversed: bool,
) {
    if reload_generation != prev_state.prev_reload_gen
        || (!is_reversed && elapsed_years < prev_state.prev_elapsed_yr)
    {
        prev_state.prev_positions.clear();
        prev_state.prev_star_state = None;
    }
    prev_state.prev_reload_gen = reload_generation;
    prev_state.prev_elapsed_yr = elapsed_years;
}

fn sync_swarm_mesh_handle_for_gpu_pulling_for_update(
    gpu_active: bool,
    swarm: &mut Option<ResMut<ParticleSwarmData>>,
    empty_mesh: Option<&ParticleSwarmEmptyMesh>,
    mesh_query: &mut Query<(&mut Mesh3d, &mut Transform), With<ParticleSwarmMesh>>,
) {
    if let Some(data) = swarm.as_deref_mut() {
        sync_swarm_mesh_handle_for_gpu_pulling(gpu_active, data, empty_mesh, mesh_query);
    }
}

fn should_skip_particle_swarm_update(
    swarm: &mut Option<ResMut<ParticleSwarmData>>,
    time_warp: &TimeWarp,
    gpu_active: bool,
    disk_params: &DiskParameters,
    meshes: &mut Assets<Mesh>,
    prev_state: &mut SwarmPrevState,
) -> bool {
    if time_warp.is_paused && !time_warp.step_once {
        if !gpu_active {
            flush_dirty_mesh_if_paused(swarm, disk_params, meshes);
        }
        return true;
    }

    let Some(data) = swarm else {
        return true;
    };
    if disk_params.outer_radius_au >= 10_000.0 {
        if gpu_active {
            data.is_dirty = false;
        } else if data.is_dirty {
            update_gpu_billboard_mesh(data, disk_params, meshes);
            prev_state.last_size_state.4 = data.count;
            data.is_dirty = false;
        }
        return true;
    }
    if gpu_active && data.pending_gpu_accretions.is_empty() {
        data.is_dirty = false;
        return true;
    }
    false
}

pub fn update_particle_swarm(
    mut commands: Commands,
    (sim_time, time_warp, reload_gen, pre_step): (
        Res<SimTime>,
        Res<TimeWarp>,
        Option<Res<crate::simulation::scenarios::ScenarioReloadGeneration>>,
        Option<Res<SwarmPreStepPositions>>,
    ),
    mut config: ResMut<SimulationConfig>,
    disk_params: Res<DiskParameters>,
    player_state: Res<PlayerInteractionState>,
    star_query: SwarmCentralStarQuery<'_, '_>,
    mut massive_query: SwarmMassiveBodiesQuery<'_, '_>,
    lhb_state: Option<Res<crate::game::phases::LateHeavyBombardmentState>>,
    mut swarm: Option<ResMut<ParticleSwarmData>>,
    (empty_mesh, opt_origin): (
        Option<Res<ParticleSwarmEmptyMesh>>,
        Option<Res<crate::rendering::origin::RenderOrigin>>,
    ),
    mut meshes: ResMut<Assets<Mesh>>,
    mut opt_swarm_materials: Option<ResMut<Assets<ParticleSwarmMaterial>>>,
    swarm_mat_query: Query<&MeshMaterial3d<ParticleSwarmMaterial>, With<ParticleSwarmMesh>>,
    mut swarm_mesh_query: Query<(&mut Mesh3d, &mut Transform), With<ParticleSwarmMesh>>,
    mut prev_state: Local<SwarmPrevState>,
) {
    reset_swarm_tracking_after_reload(
        &mut prev_state,
        reload_gen.as_deref().map_or(0, |g| g.0),
        sim_time.elapsed_years,
        time_warp.is_reversed,
    );

    sync_swarm_render_origin(opt_origin.as_deref(), &mut swarm_mesh_query);

    sync_swarm_material_render_scale(
        config.particle_render_scale,
        &mut opt_swarm_materials,
        &swarm_mat_query,
    );

    let gpu_active = config.enable_gpu_compute && config.gpu_compute_active;
    sync_swarm_mesh_handle_for_gpu_pulling_for_update(
        gpu_active,
        &mut swarm,
        empty_mesh.as_deref(),
        &mut swarm_mesh_query,
    );

    if should_skip_particle_swarm_update(
        &mut swarm,
        &time_warp,
        gpu_active,
        &disk_params,
        &mut meshes,
        &mut prev_state,
    ) {
        return;
    }
    let Some(mut data) = swarm else {
        return;
    };

    let fallback = if star_query.is_empty() {
        Some(default_central_star_fallback(disk_params.central_star_mass))
    } else {
        None
    };
    let (star_ent_opt, star_vel_opt, star_ref) =
        if let Some((ent, pos, vel_opt, m, ign, bhs, body)) = star_query.iter().next() {
            (Some(ent), vel_opt, (pos, m, ign, bhs, body))
        } else if let Some(ref d) = fallback {
            (None, None, (&d.0, &d.1, &d.2, None, &d.3))
        } else {
            return;
        };

    let sim_dt = compute_swarm_sim_dt(&sim_time, &time_warp, &config);
    let curr_star_pos = star_ref.0.0;
    let prev_star_pos = match prev_state.prev_star_state {
        Some((prev_ent, prev_p)) if prev_ent == star_ent_opt => prev_p,
        _ => pre_step
            .as_deref()
            .and_then(|ps| match ps.star_pos {
                Some((ent, p)) if ent == star_ent_opt => Some(p),
                _ => None,
            })
            .unwrap_or_else(|| {
                let vel = star_vel_opt.map_or(DVec3::ZERO, |v| v.0);
                let back = curr_star_pos - vel * f64::from(sim_dt);
                if back.is_finite() {
                    back
                } else {
                    curr_star_pos
                }
            }),
    };
    prev_state.prev_star_state = Some((star_ent_opt, curr_star_pos));

    let (massive_bodies, prev_massive_positions) =
        collect_sorted_massive_bodies(&massive_query, sim_dt, &mut prev_state, pre_step.as_deref());
    let speed_mult = time_warp.multiplier as f32;
    let params = build_particle_integration_params(
        star_ref,
        (&config, &player_state, &time_warp, lhb_state.as_deref()),
        &disk_params,
        &massive_bodies,
        (data.base_mass, gpu_active, sim_dt),
    );

    let masses_changed = step_protoplanetary_disk_mechanics(
        &mut commands,
        &mut data,
        &params,
        &mut massive_query,
        &massive_bodies,
        prev_star_pos,
        curr_star_pos,
        &prev_massive_positions,
        &disk_params,
        &mut config,
        speed_mult,
        sim_time.elapsed_years,
    );

    if gpu_active {
        data.is_dirty = false;
        return;
    }

    sync_swarm_billboard_mesh_selective(
        &mut data,
        &disk_params,
        &mut meshes,
        &mut prev_state.last_size_state,
        masses_changed,
        gpu_active,
        sim_time.elapsed_years,
    );
}

fn default_central_star_fallback(
    central_star_mass: f64,
) -> (SimPosition, Mass, IgnitionState, CelestialBody) {
    (
        SimPosition(DVec3::ZERO),
        Mass(central_star_mass),
        IgnitionState {
            core_temperature: 1.5e7,
            fusion_fraction: 1.0,
            is_ignited: true,
            shockwave_radius: 0.0,
        },
        CelestialBody {
            name: "Central Star".to_string(),
            body_type: BodyType::YellowDwarf,
        },
    )
}

fn sync_swarm_billboard_mesh_selective(
    data: &mut ParticleSwarmData,
    disk_params: &DiskParameters,
    meshes: &mut Assets<Mesh>,
    last_size_state: &mut (usize, f32, f64, bool, usize, u32),
    masses_changed: bool,
    gpu_active: bool,
    elapsed_years: f64,
) {
    let size_state = (
        data.count,
        data.base_mass,
        disk_params.outer_radius_au,
        gpu_active,
    );
    let size_params_changed = (
        last_size_state.0,
        last_size_state.1,
        last_size_state.2,
        last_size_state.3,
    ) != size_state;
    let count_changed = last_size_state.4 != data.count;

    // In GPU compute mode, avoid rebuilding and re-uploading the 500k mesh on frames
    // where neither GPU readback nor CPU mechanics dirtied particle state.
    if !gpu_active || data.is_dirty {
        let update_normals =
            masses_changed || size_params_changed || count_changed || elapsed_years < 0.05;
        let update_colors = update_normals || last_size_state.5.is_multiple_of(4);
        let full_buffer_sync = last_size_state.4 == 0 || count_changed || size_params_changed;
        update_gpu_billboard_mesh_selective(
            data,
            disk_params,
            meshes,
            update_colors,
            update_normals,
            full_buffer_sync,
        );
        if update_normals {
            last_size_state.0 = size_state.0;
            last_size_state.1 = size_state.1;
            last_size_state.2 = size_state.2;
            last_size_state.3 = size_state.3;
        }
        last_size_state.4 = data.count;
        last_size_state.5 = last_size_state.5.wrapping_add(1);
        data.is_dirty = false;
    }
}

pub(crate) struct CpuKeplerianContext {
    pub dt: f32,
    pub r: f32,
    pub phi: f32,
    pub omega: f32,
    pub v_k: f32,
    pub safe_star_m: f32,
    pub outer_radius: f32,
}

pub(crate) fn step_particle_cpu_keplerian(
    pos: &mut [f32; 3],
    vel: &mut [f32; 3],
    m: f32,
    temp_slot: &mut f32,
    col_slot: &mut [f32; 4],
    mass_slot: &mut f32,
    pos_slot: &mut [f32; 3],
    vel_slot: &mut [f32; 3],
    params: &simulation::ParticleIntegrationParams,
    chunk_accretions: &mut Vec<(Entity, f64)>,
    ctx: CpuKeplerianContext,
) {
    let dt = ctx.dt;
    let outer_radius = ctx.outer_radius;
    let omega = ctx.omega;
    let v_k = ctx.v_k;
    let safe_star_m = ctx.safe_star_m;
    let mut r = ctx.r;
    let mut phi = ctx.phi;
    phi = (phi + omega * dt) % (2.0 * PI);
    if phi < 0.0 {
        phi += 2.0 * PI;
    }
    if params.enable_gas_drag && params.gas_scale > 0.001 && r <= outer_radius * 1.10 {
        let v_drift = compute_gas_aerodynamic_drift(
            r,
            v_k,
            m,
            params.base_mass,
            params.disk_params.snow_line_au as f32,
            params.gas_scale,
        );
        let max_inward = if r < 1.8 { -r * 0.002 } else { -r * 0.008 };
        let migration = (v_drift * dt).clamp(max_inward, r * 0.004);
        r = (r + migration).max(params.disk_params.inner_radius_au as f32 * 0.8);
    }
    let in_giant_wind_shadow = simulation::is_in_giant_wind_shadow(*pos, safe_star_m, params);
    if params.quasar_blown_out && r < 25.0 {
        *mass_slot = 0.0;
        *pos_slot = [0.0, -5000.0, 0.0];
        if let Some(alpha) = col_slot.get_mut(3) {
            *alpha = 0.0;
        }
        return;
    } else if params.shockwave_r > 0.0 && !in_giant_wind_shadow {
        let inner_clear_r = params.shockwave_r.min(2.2);
        if r < inner_clear_r {
            let push_rate = 1.20 * dt;
            r = (r + push_rate).min(outer_radius);
        } else if (r - params.shockwave_r).abs() < 1.5 {
            let shock_boost = (1.5 - (r - params.shockwave_r).abs()) / 1.5;
            r += shock_boost * 0.25 * dt;
        }
    }

    for &(p_ent, p_pos, p_m, p_type) in params.massive_bodies {
        let is_major_body = p_m >= 0.01 * EARTH_MASS_SOLAR
            && !matches!(p_type, BodyType::Asteroid | BodyType::Comet);

        let pdx = pos[0] - p_pos.x as f32;
        let pdz = pos[2] - p_pos.z as f32;
        let p_dist = (pdx * pdx + pdz * pdz).sqrt().max(0.001);
        let p_dist_au = p_pos.length() as f32;
        let acc_r = simulation::compute_body_accretion_radius(
            p_m,
            p_dist_au,
            is_major_body,
            params.star_m,
            params.speed_mult,
        );

        if p_dist < acc_r {
            chunk_accretions.push((p_ent, f64::from(m)));
            *mass_slot = 0.0;
            *pos_slot = [0.0, -5000.0, 0.0];
            return;
        }

        if is_major_body {
            let hill_r =
                p_pos.length() as f32 * ((p_m / (3.0 * f64::from(safe_star_m))).cbrt() as f32);
            if p_dist < hill_r * 2.5 {
                let kick = (params.g_const * p_m as f32 / (p_dist * p_dist + 0.01)) * dt.min(0.02);
                r += (pdx * kick * 0.04).clamp(-0.08, 0.08);
            }
        }
    }

    if params.tractor_pos_mass[3] > 0.0 {
        let tdx = params.tractor_pos_mass[0] - pos[0];
        let tdz = params.tractor_pos_mass[2] - pos[2];
        let t_dist = (tdx * tdx + tdz * tdz).sqrt().max(0.1);
        let pull =
            (params.g_const * params.tractor_pos_mass[3] / (t_dist * t_dist + 0.1)) * dt.min(0.05);
        r += (tdx * pull * 0.05).clamp(-0.2, 0.2);
    }
    if params.lhb_active && params.lhb_resonance && ((2.0..=3.8).contains(&r) || r >= 12.0) {
        r -= (dt * 0.05).clamp(0.0, 0.02);
    }
    if params.star_is_ignited && r < 2.15 {
        r += (dt * 0.08).clamp(0.0, 0.035);
    }
    let deep_space_limit = (outer_radius * 12.0).max(600.0);
    if r > deep_space_limit {
        *mass_slot = 0.0;
        *pos_slot = [0.0, -5000.0, 0.0];
        *vel_slot = [0.0, 0.0, 0.0];
        return;
    }
    r = r.clamp(
        params.disk_params.inner_radius_au as f32 * 0.80,
        deep_space_limit,
    );
    pos[0] = params.star_pos_f32[0] + r * phi.cos();
    let h_disk = (0.030f32 * r * (r / 1.0f32).powf(0.25f32)).max(0.0002f32);
    let mass_ratio = if params.base_mass > 0.0 {
        (m / params.base_mass).cbrt().clamp(0.5, 8.0)
    } else {
        1.0
    };
    let stokes = (0.045 * mass_ratio).clamp(0.005, 0.40);
    let settle = (-stokes * omega * dt).exp();
    pos[1] = (pos[1] * settle).clamp(-h_disk * 2.5, h_disk * 2.5);
    pos[2] = params.star_pos_f32[2] + r * phi.sin();
    vel[0] = -v_k * phi.sin();
    vel[1] = 0.0;
    vel[2] = v_k * phi.cos();
    let temp = (params.disk_params.reference_temp_1au as f32) * (r / 1.0).powf(-0.5);
    *temp_slot = temp;
    let (br, bg, bb) = blackbody_to_srgb(f64::from(temp));
    col_slot[0] = (br * 0.4 + col_slot[0] * 0.6).clamp(0.25, 1.0);
    col_slot[1] = (bg * 0.4 + col_slot[1] * 0.6).clamp(0.2, 1.0);
    col_slot[2] = (bb * 0.4 + col_slot[2] * 0.6).clamp(0.2, 1.0);
    *pos_slot = *pos;
    *vel_slot = *vel;
}

/// Plugin registering the 50,000 particle visual swarm.
pub struct ParticleSwarmPlugin;

impl Plugin for ParticleSwarmPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SwarmPreStepPositions>()
            .add_systems(Startup, setup_particle_swarm)
            .add_systems(
                Update,
                (
                    snapshot_particle_swarm_pre_physics
                        .before(crate::simulation::physics::step_physics_simulation),
                    update_particle_swarm
                        .after(crate::simulation::physics::step_physics_simulation),
                ),
            );
    }
}
