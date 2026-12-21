use super::*;
use rustc_hash::FxHashMap;

#[derive(Default)]
pub struct GpuExtractPrevState {
    prev_positions: FxHashMap<Entity, Vec3>,
    next_positions: FxHashMap<Entity, Vec3>,
    prev_star_state: Option<(Entity, Vec3)>,
    prev_reload_gen: u64,
    prev_elapsed_yr: f64,
    massive_scratch: Vec<(Entity, Vec3, Vec3, f64)>,
}

#[allow(
    clippy::type_complexity,
    reason = "Matches extracted Bevy Query filter for massive bodies"
)]
fn pack_top_massive_bodies(
    massive_query: &Query<
        (
            Entity,
            &SimPosition,
            Option<&SimVelocity>,
            &Mass,
            &CelestialBody,
        ),
        (
            Without<CentralStar>,
            Without<crate::simulation::probes::SpaceProbe>,
        ),
    >,
    sim_dt: f32,
    state: &mut GpuExtractPrevState,
    pre_step: Option<&crate::rendering::particle_swarm::SwarmPreStepPositions>,
) -> ([MassiveBodyGpu; 32], [MassiveBodyGpu; 32], u32, u32) {
    let mut massive_bodies = [MassiveBodyGpu::default(); 32];
    let mut prev_massive_bodies = [MassiveBodyGpu::default(); 32];
    state.massive_scratch.clear();
    state.next_positions.clear();

    for (ent, pos, vel_opt, mass, _body) in massive_query.iter() {
        let curr_pos = Vec3::new(pos.x as f32, pos.y as f32, pos.z as f32);
        let prev_pos = state
            .prev_positions
            .get(&ent)
            .copied()
            .or_else(|| {
                pre_step
                    .and_then(|ps| ps.bodies.get(&ent).copied())
                    .map(|p| Vec3::new(p.x as f32, p.y as f32, p.z as f32))
            })
            .unwrap_or_else(|| {
                let vel = vel_opt.map_or(Vec3::ZERO, |v| {
                    Vec3::new(v.x as f32, v.y as f32, v.z as f32)
                });
                let back = curr_pos - vel * sim_dt;
                if back.is_finite() { back } else { curr_pos }
            });
        state.next_positions.insert(ent, curr_pos);
        state
            .massive_scratch
            .push((ent, curr_pos, prev_pos, mass.0));
    }

    let total_ecs_bodies = state.massive_scratch.len() as u32;
    state
        .massive_scratch
        .sort_by(|a, b| b.3.total_cmp(&a.3).then_with(|| a.0.cmp(&b.0)));

    let mut num_bodies = 0usize;
    for &(_ent, curr_pos, prev_pos, mass) in state.massive_scratch.iter().take(32) {
        if let (Some(target), Some(prev_target)) = (
            massive_bodies.get_mut(num_bodies),
            prev_massive_bodies.get_mut(num_bodies),
        ) {
            *target = MassiveBodyGpu {
                pos_mass: [curr_pos.x, curr_pos.y, curr_pos.z, mass as f32],
            };
            *prev_target = MassiveBodyGpu {
                pos_mass: [prev_pos.x, prev_pos.y, prev_pos.z, mass as f32],
            };
            num_bodies += 1;
        }
    }

    std::mem::swap(&mut state.prev_positions, &mut state.next_positions);
    state.next_positions.clear();

    (
        massive_bodies,
        prev_massive_bodies,
        num_bodies as u32,
        total_ecs_bodies,
    )
}

/// Extracts state from the Main App into the Render Sub-App.
#[allow(
    clippy::type_complexity,
    clippy::too_many_arguments,
    reason = "GPU Sim Data Extraction"
)]
type StarQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimPosition,
        Option<&'static SimVelocity>,
        &'static Mass,
        &'static Radius,
        &'static Temperature,
        &'static Luminosity,
        &'static IgnitionState,
        Option<&'static BlackHoleStarState>,
        &'static CelestialBody,
    ),
    With<CentralStar>,
>;

/// Extracts state from the Main App into the Render Sub-App.
#[allow(
    clippy::type_complexity,
    clippy::too_many_arguments,
    reason = "GPU Sim Data Extraction"
)]
pub fn extract_gpu_sim_data(
    mut commands: Commands,
    config: Extract<Res<SimulationConfig>>,
    disk_params: Extract<Res<DiskParameters>>,
    time_warp: Extract<Res<TimeWarp>>,
    sim_time: Extract<Res<SimTime>>,
    player_state: Extract<Res<PlayerInteractionState>>,
    star_query: Extract<
        Query<
            (
                Entity,
                &SimPosition,
                Option<&SimVelocity>,
                &Mass,
                &Radius,
                &Temperature,
                &Luminosity,
                &IgnitionState,
                Option<&BlackHoleStarState>,
                &CelestialBody,
            ),
            With<CentralStar>,
        >,
    >,
    massive_query: Extract<
        Query<
            (
                Entity,
                &SimPosition,
                Option<&SimVelocity>,
                &Mass,
                &CelestialBody,
            ),
            (
                Without<CentralStar>,
                Without<crate::simulation::probes::SpaceProbe>,
            ),
        >,
    >,
    swarm_vis_query: Extract<
        Query<&Visibility, With<crate::rendering::particle_swarm::ParticleSwarmMesh>>,
    >,
    cam_query: Extract<Query<&crate::rendering::camera::PanOrbitCamera>>,
    scenario_state: Extract<Option<Res<crate::simulation::scenarios::ActiveScenarioState>>>,
    (reload_gen, pre_step): (
        Extract<Option<Res<crate::simulation::scenarios::ScenarioReloadGeneration>>>,
        Extract<Option<Res<crate::rendering::particle_swarm::SwarmPreStepPositions>>>,
    ),
    mut prev_state: Local<GpuExtractPrevState>,
) {
    let reload_generation = reload_gen.as_ref().map_or(0, |g| g.0);
    reset_prev_state_on_rewind(
        reload_generation,
        sim_time.elapsed_years,
        time_warp.is_reversed,
        &mut prev_state,
    );

    let _in_surface_mode = cam_query.iter().any(|c| c.surface_horizon_mode);
    let is_swarm_visible = swarm_vis_query
        .iter()
        .next()
        .is_none_or(|v| *v != Visibility::Hidden);
    if scenario_state.as_ref().is_some_and(|s| {
        matches!(
            s.current_preset,
            crate::simulation::scenarios::ScenarioPreset::GalacticCollision
                | crate::simulation::scenarios::ScenarioPreset::BigBangCosmology
        )
    }) {
        prev_state.prev_positions.clear();
        prev_state.prev_star_state = None;
        commands.insert_resource(GpuSimExtractedParams {
            is_paused: time_warp.is_paused,
            step_once: time_warp.step_once,
            is_reversed: time_warp.is_reversed,
            enable_gpu_compute: false,
            is_swarm_visible: false,
            particle_render_scale: config.particle_render_scale,
            reload_generation,
            snow_line_au: 2.7,
            ..default()
        });
        return;
    }

    let sim_dt = extraction_dt(&config, &time_warp, &sim_time);
    let star = extract_star_state(
        &star_query,
        pre_step.as_deref(),
        sim_dt,
        &mut prev_state,
        disk_params.central_star_mass as f32,
    );
    let (massive_bodies, prev_massive_bodies, num_massive_bodies, total_ecs_bodies) =
        pack_top_massive_bodies(&massive_query, sim_dt, &mut prev_state, pre_step.as_deref());

    let tractor_pos_mass = if player_state.active_tool == PlayerTool::GravitationalTractor {
        if let (Some(pos), mass) = (player_state.tractor_position, player_state.tractor_mass) {
            [pos.x as f32, pos.y as f32, pos.z as f32, mass as f32]
        } else {
            [0.0; 4]
        }
    } else {
        [0.0; 4]
    };

    commands.insert_resource(GpuSimExtractedParams {
        is_paused: time_warp.is_paused,
        step_once: time_warp.step_once,
        is_reversed: time_warp.is_reversed,
        enable_gpu_compute: config.enable_gpu_compute,
        is_swarm_visible,
        particle_render_scale: config.particle_render_scale,
        dt: sim_dt,
        star_pos: star.position,
        prev_star_pos: star.previous_position,
        star_mass: star.mass,
        gas_scale: config.gas_density_scale,
        inner_radius: disk_params.inner_radius_au as f32,
        outer_radius: disk_params.outer_radius_au as f32,
        enable_gas_drag: u32::from(config.enable_gas_drag),
        ref_temp_1au: disk_params.reference_temp_1au as f32,
        shockwave_radius: star.shockwave_radius,
        softening_sq: (config.softening_au * config.softening_au) as f32,
        num_massive_bodies,
        tractor_pos_mass,
        massive_bodies,
        prev_massive_bodies,
        has_prev_state: true,
        count: config.target_particle_count as u32,
        active_particles: config.active_particles,
        disk_mass: disk_params.disk_mass as f32,
        elapsed_years: sim_time.elapsed_years,
        reload_generation,
        snow_line_au: disk_params.snow_line_au as f32,
        total_ecs_bodies,
        quasar_blown_out: star.quasar_blown_out,
        is_pds70: scenario_state.as_ref().is_some_and(|s| {
            s.current_preset == crate::simulation::scenarios::ScenarioPreset::Pds70MoonFactory
        }),
    });
}

fn reset_prev_state_on_rewind(
    reload_generation: u64,
    elapsed_years: f64,
    is_reversed: bool,
    prev_state: &mut GpuExtractPrevState,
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

fn extraction_dt(config: &SimulationConfig, time_warp: &TimeWarp, sim_time: &SimTime) -> f32 {
    let raw_sim_dt = if time_warp.is_paused && !time_warp.step_once {
        0.0
    } else if sim_time.current_dt_yr > 0.0 && sim_time.current_dt_yr.is_finite() {
        sim_time.current_dt_yr as f32
    } else if sim_time.step_count == 0 {
        (config.base_dt_yr * time_warp.multiplier.max(TimeWarp::MIN_SPEED)) as f32
    } else {
        0.0
    };
    if raw_sim_dt.is_finite() {
        raw_sim_dt.max(0.0)
    } else {
        0.0
    }
}

#[derive(Default)]
struct ExtractedStarState {
    position: [f32; 3],
    previous_position: [f32; 3],
    mass: f32,
    shockwave_radius: f32,
    quasar_blown_out: bool,
}

fn extract_star_state(
    star_query: &StarQuery<'_, '_>,
    pre_step: Option<&crate::rendering::particle_swarm::SwarmPreStepPositions>,
    sim_dt: f32,
    prev_state: &mut GpuExtractPrevState,
    fallback_mass: f32,
) -> ExtractedStarState {
    let mut star = ExtractedStarState {
        mass: fallback_mass,
        ..default()
    };
    if let Ok((star_ent, pos, vel_opt, mass, _rad, _temp, _lum, ignition, opt_bhs, star_body)) =
        star_query.single()
    {
        let curr_star = Vec3::new(pos.x as f32, pos.y as f32, pos.z as f32);
        star.position = curr_star.to_array();
        let prev_star = match prev_state.prev_star_state {
            Some((prev_ent, prev_p)) if prev_ent == star_ent => prev_p,
            _ => pre_step
                .and_then(|ps| match ps.star_pos {
                    Some((Some(e), p)) if e == star_ent => {
                        Some(Vec3::new(p.x as f32, p.y as f32, p.z as f32))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| {
                    let vel = vel_opt.map_or(Vec3::ZERO, |v| {
                        Vec3::new(v.x as f32, v.y as f32, v.z as f32)
                    });
                    let back = curr_star - vel * sim_dt;
                    if back.is_finite() { back } else { curr_star }
                }),
        };
        star.previous_position = prev_star.to_array();
        prev_state.prev_star_state = Some((star_ent, curr_star));
        star.mass = mass.0 as f32;
        star.shockwave_radius = ignition.shockwave_radius as f32;
        star.quasar_blown_out =
            opt_bhs.is_some_and(|s| s.is_blown_out) || star_body.body_type == BodyType::BlackHole;
    } else {
        prev_state.prev_star_state = None;
    }
    star
}

pub(super) fn push_pds70_gpu_particles(
    particles: &mut Vec<GpuParticle>,
    active: u32,
    individual_mass: f32,
    rng: &mut fastrand::Rng,
) {
    use crate::simulation::accretion::compute_hill_radius_au;
    use crate::simulation::scenarios::{
        PDS70_STAR_MASS, PDS70B_A_AU, PDS70B_MASS_SOLAR, PDS70B_PHI, PDS70C_A_AU,
        PDS70C_MASS_SOLAR, PDS70C_PHI,
    };

    let orb = |a: f64, phi: f64| {
        let v = (G_ASTRO * PDS70_STAR_MASS / a).sqrt();
        let (sp, cp) = phi.sin_cos();
        (
            bevy::math::DVec3::new(a * cp, 0.0, a * sp),
            bevy::math::DVec3::new(-v * sp, 0.0, v * cp),
        )
    };
    let (b_pos, b_vel) = orb(PDS70B_A_AU, PDS70B_PHI);
    let (c_pos, c_vel) = orb(PDS70C_A_AU, PDS70C_PHI);
    let hill_b = compute_hill_radius_au(PDS70B_A_AU, PDS70B_MASS_SOLAR, PDS70_STAR_MASS);
    let hill_c = compute_hill_radius_au(PDS70C_A_AU, PDS70C_MASS_SOLAR, PDS70_STAR_MASS);

    for _ in 0..active {
        let roll: f64 = rng.f64_range(0.0, 1.0);
        let (pos, vel, comp_s, temp) = if roll < 0.14 {
            let d = hill_c * rng.f64_range(0.04, 0.36);
            let phi = rng.f64_range(0.0, 2.0 * PI);
            let y = rng.normal_f64(0.0, d * 0.025);
            let vc = (G_ASTRO * PDS70C_MASS_SOLAR / d).sqrt();
            let (sp, cp) = phi.sin_cos();
            (
                c_pos + bevy::math::DVec3::new(d * cp, y, d * sp),
                c_vel + bevy::math::DVec3::new(-vc * sp, 0.0, vc * cp),
                Composition::icy(),
                110.0_f32,
            )
        } else if roll < 0.20 {
            let d = hill_b * rng.f64_range(0.05, 0.34);
            let phi = rng.f64_range(0.0, 2.0 * PI);
            let y = rng.normal_f64(0.0, d * 0.025);
            let vc = (G_ASTRO * PDS70B_MASS_SOLAR / d).sqrt();
            let (sp, cp) = phi.sin_cos();
            (
                b_pos + bevy::math::DVec3::new(d * cp, y, d * sp),
                b_vel + bevy::math::DVec3::new(-vc * sp, 0.0, vc * cp),
                Composition::icy(),
                135.0_f32,
            )
        } else if roll < 0.36 {
            let u = rng.f64_range(0.0, 1.0);
            let r = (0.40_f64 * 0.40 + u * (17.0 * 17.0 - 0.40 * 0.40)).sqrt();
            let phi = rng.f64_range(0.0, 2.0 * PI);
            let y = rng.normal_f64(0.0, 0.028 * r);
            let (p0, v) = orb(r, phi);
            let comp = if r < 2.2 {
                Composition::rocky()
            } else {
                Composition::carbonaceous()
            };
            (
                bevy::math::DVec3::new(p0.x, y, p0.z),
                v,
                comp,
                (230.0 / r.sqrt()) as f32,
            )
        } else {
            let u = rng.f64_range(0.0, 1.0);
            let r = (44.0_f64 * 44.0 + u * (85.0 * 85.0 - 44.0 * 44.0)).sqrt();
            let phi = rng.f64_range(0.0, 2.0 * PI);
            let y = rng.normal_f64(0.0, 0.032 * r);
            let (p0, v) = orb(r, phi);
            (
                bevy::math::DVec3::new(p0.x, y, p0.z),
                v,
                Composition::icy(),
                (230.0 / r.sqrt()) as f32,
            )
        };
        particles.push(GpuParticle {
            pos_mass: [pos.x as f32, pos.y as f32, pos.z as f32, individual_mass],
            vel_temp: [vel.x as f32, vel.y as f32, vel.z as f32, temp],
            composition: [
                comp_s.silicate_frac as f32,
                comp_s.ice_frac as f32,
                comp_s.metal_frac as f32,
                comp_s.gas_frac as f32,
            ],
        });
    }
}
