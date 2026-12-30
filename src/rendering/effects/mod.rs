mod body_gizmos;
pub mod civilizations;
pub mod constellations;
pub mod cosmology_markers;
pub mod dark_matter;
pub mod elevator_shadow;
pub mod fractured_shards;
pub mod gravity_well;
pub mod habitable_zone;
pub mod impact_debris;
pub mod kilonova;
pub mod lagrange;
pub mod megastructure_upgrades;
pub mod megastructures;
pub mod neighbor_sky;
pub mod orbits;
pub mod physics_vectors;
pub mod planetary;
pub mod quasar_blowout;
pub mod reentry;
pub mod relativistic;
pub mod remnants;
pub mod ring_particles;
pub mod roche_stream;
pub mod shockwaves;
pub mod supernova;
pub mod tde;
pub mod tech_materials;
pub mod tech_meshes;
pub mod tools;
pub mod volcanism;

pub use civilizations::*;
pub use constellations::*;
pub use cosmology_markers::draw_cosmology_markers_system;
pub use dark_matter::{draw_cosmic_web_overlay_system, draw_dark_matter_halos};
pub use fractured_shards::*;
pub use gravity_well::*;
pub use habitable_zone::*;
pub use impact_debris::*;
pub use kilonova::*;
pub use lagrange::*;
pub use megastructure_upgrades::*;
pub use megastructures::*;
pub use orbits::*;
pub use physics_vectors::*;
pub use planetary::*;
pub use quasar_blowout::*;
pub use reentry::*;
pub use relativistic::*;
pub use remnants::*;
pub use ring_particles::*;
pub use roche_stream::*;
pub use shockwaves::*;
pub use supernova::*;
pub use tde::*;
pub use tech_materials::*;
pub use tools::*;
pub use volcanism::*;

use bevy::math::DVec3;
use bevy::prelude::*;

use crate::simulation::components::*;
use crate::simulation::resources::*;
use body_gizmos::{BodyEffectParams, draw_single_body_gizmos, draw_star_effects};

fn draw_cataclysm_and_environment_effects(
    gizmos: &mut Gizmos,
    player_state: &PlayerInteractionState,
    shockwave_pool: &ImpactShockwavePool,
    debris_pool: &RocheDebrisPool,
    supernova_pool: Option<&SupernovaDebrisPool>,
    params: &BodyEffectParams,
) {
    if player_state.overlay_mode != DiagnosticOverlayMode::Hidden {
        draw_impact_shockwaves(gizmos, shockwave_pool, params.origin);
        draw_roche_debris_streamers(gizmos, debris_pool, params.origin);
    }
    if let Some(pool) = supernova_pool {
        draw_supernova_explosions(gizmos, pool, params.origin);
    }
    // AU distance guides look like planetary orbits — hide them with orbit trails.
    if player_state.orbit_mode != OrbitVisualizationMode::Off
        && player_state.overlay_mode != DiagnosticOverlayMode::Hidden
    {
        draw_au_guide_rings(
            gizmos,
            params.star_vec,
            params.cam_tf.map(|t| t.translation),
            (
                params.selected_occluder,
                Some((params.star_vec, params.star_vis_r)),
            ),
        );
    }
}

type CelestialBodiesQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimPosition,
        &'static SimVelocity,
        &'static Mass,
        &'static Composition,
        &'static CelestialBody,
        Option<&'static InternalDifferentiation>,
        Option<&'static SpinState>,
        Option<&'static Radius>,
        Option<&'static AtmosphericEscapeTail>,
        Option<&'static SatelliteOf>,
        Option<&'static VolcanicState>,
        Option<&'static Transform>,
        Option<&'static Temperature>,
        Option<&'static BlackHoleStarState>,
    ),
    Without<crate::simulation::probes::SpaceProbe>,
>;

fn draw_celestial_bodies_batch(
    gizmos: &mut Gizmos,
    bodies_query: &CelestialBodiesQuery<'_, '_>,
    params: &BodyEffectParams,
    player_state: &PlayerInteractionState,
    config: &SimulationConfig,
    parent_query: &Query<(&SimPosition, &SimVelocity, &Mass)>,
) {
    for (
        entity,
        pos,
        vel,
        mass,
        comp,
        body,
        opt_diff,
        opt_spin,
        opt_rad,
        opt_tail,
        opt_sat,
        opt_volc,
        opt_tf,
        opt_temp,
        opt_bhs,
    ) in bodies_query.iter()
    {
        draw_single_body_gizmos(
            gizmos,
            entity,
            pos,
            vel,
            mass,
            comp,
            body,
            opt_diff,
            opt_spin,
            opt_rad,
            opt_tail,
            opt_sat,
            opt_volc,
            opt_tf,
            opt_temp,
            opt_bhs,
            params,
            player_state,
            config,
            parent_query,
        );
    }
}

type CentralStarQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimPosition,
        &'static SimVelocity,
        &'static Mass,
        &'static Radius,
        Option<&'static IgnitionState>,
        &'static CelestialBody,
        Option<&'static StellarEvolutionState>,
        Option<&'static ElectromagneticFieldState>,
        Option<&'static BlackHoleStarState>,
        Option<&'static crate::simulation::relativity::kerr::KerrBlackHole>,
    ),
    With<CentralStar>,
>;

#[allow(clippy::type_complexity, reason = "Orbital Effects Gizmos")]
pub fn draw_orbital_effects_and_gizmos(
    mut gizmos: Gizmos,
    config: Res<SimulationConfig>,
    player_state: Res<PlayerInteractionState>,
    shockwave_pool: Res<ImpactShockwavePool>,
    debris_pool: Res<RocheDebrisPool>,
    supernova_pool: Option<Res<SupernovaDebrisPool>>,
    sim_time: Option<Res<SimTime>>,
    camera_query: Query<
        (
            &Transform,
            Option<&crate::rendering::camera::PanOrbitCamera>,
        ),
        With<Camera3d>,
    >,
    star_query: CentralStarQuery<'_, '_>,
    bodies_query: CelestialBodiesQuery<'_, '_>,
    parent_query: Query<(&SimPosition, &SimVelocity, &Mass)>,
    opt_builder: Option<Res<crate::game::ui::PlanetBuilderState>>,
    opt_slingshot: Option<Res<crate::simulation::resources::SlingshotState>>,
    opt_predictor: Option<Res<crate::simulation::predictor::TrajectoryPredictorState>>,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
    scenario_state: Option<Res<crate::simulation::scenarios::ActiveScenarioState>>,
) {
    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let cam_entry = camera_query.iter().next();
    let has_supernova = supernova_pool
        .as_deref()
        .is_some_and(|p| !p.explosions.is_empty());
    if should_skip_orbital_gizmos(&player_state, has_supernova, scenario_state.as_deref())
        || cam_entry.is_some_and(|(_, c)| c.is_some_and(|cam| cam.surface_horizon_mode))
    {
        return;
    }
    let opt_star = star_query.iter().next();
    let (star_pos_dvec, star_vel_dvec, star_mass_val, star_vec) =
        if let Some((s_pos, s_vel, s_mass, ..)) = opt_star {
            (s_pos.0, s_vel.0, s_mass.0, origin.to_render(s_pos.0))
        } else {
            (DVec3::ZERO, DVec3::ZERO, 1.0, origin.to_render(DVec3::ZERO))
        };

    let (elapsed, elapsed_years) = sim_time
        .as_deref()
        .map_or((0.0, 0.0), |st| (st.visual_time_secs, st.elapsed_years));
    let cam_tf = cam_entry.map(|(t, _)| *t);
    let cam_pos = cam_tf.map(|t| t.translation);
    let star_vis_r = opt_star.map_or(0.05, |(_, _, _, s_rad, _, s_body, ..)| {
        let cam_dist = cam_pos.map_or(25.0, |cp| cp.distance(star_vec));
        crate::rendering::bodies::transforms::resolve_synced_visual_radius(
            None,
            s_rad.0,
            s_body.body_type,
            0.0,
            cam_dist,
            &config,
        )
    });
    let selected_occluder = player_state.selected_entity.and_then(|sel| {
        bodies_query.get(sel).ok().map(
            |(_, pos, _, _, _, body, _, _, opt_rad, _, _, _, opt_tf, ..)| {
                let bv = origin.to_render(pos.0);
                let cd = cam_pos.map_or(25.0, |cp| cp.distance(bv));
                let vr = crate::rendering::bodies::transforms::resolve_synced_visual_radius(
                    opt_tf,
                    opt_rad.map_or(0.00005, |r| r.0),
                    body.body_type,
                    bv.distance(star_vec),
                    cd,
                    &config,
                );
                (bv, vr)
            },
        )
    });

    if let Some((_, _, s_mass, s_rad, opt_ign, s_body, opt_evo, _, opt_quasi, opt_kerr)) = opt_star
    {
        draw_star_effects(
            &mut gizmos,
            star_vec,
            s_rad,
            s_mass,
            s_body,
            opt_ign,
            opt_evo,
            opt_quasi,
            opt_kerr,
            &config,
            player_state.overlay_mode,
            elapsed,
        );
    }

    let params = BodyEffectParams {
        origin,
        star_vec,
        star_pos_dvec,
        star_vel_dvec,
        star_mass_val,
        star_vis_r,
        selected_occluder,
        elapsed,
        elapsed_years,
        cam_tf,
    };

    draw_cataclysm_and_environment_effects(
        &mut gizmos,
        &player_state,
        &shockwave_pool,
        &debris_pool,
        supernova_pool.as_deref(),
        &params,
    );

    draw_celestial_bodies_batch(
        &mut gizmos,
        &bodies_query,
        &params,
        &player_state,
        &config,
        &parent_query,
    );

    let slingshot_target_state = opt_slingshot
        .as_deref()
        .and_then(|s| s.target_entity)
        .and_then(|ent| {
            bodies_query
                .get(ent)
                .ok()
                .map(|(_, _, vel, mass, ..)| (vel.0, mass.0))
        });

    draw_interactive_tool_gizmos(
        &mut gizmos,
        &player_state,
        opt_builder.as_deref(),
        opt_slingshot.as_deref(),
        slingshot_target_state,
        opt_predictor.as_deref(),
        &params,
    );
}

#[inline]
fn should_skip_orbital_gizmos(
    player_state: &PlayerInteractionState,
    has_supernova: bool,
    scenario_state: Option<&crate::simulation::scenarios::ActiveScenarioState>,
) -> bool {
    (player_state.overlay_mode == DiagnosticOverlayMode::Hidden && !has_supernova)
        || scenario_state.is_some_and(|s| {
            matches!(
                s.current_preset,
                crate::simulation::scenarios::ScenarioPreset::BigBangCosmology
                    | crate::simulation::scenarios::ScenarioPreset::FirstGalaxies
            )
        })
}

fn draw_interactive_tool_gizmos(
    gizmos: &mut Gizmos,
    player_state: &PlayerInteractionState,
    opt_builder: Option<&crate::game::ui::PlanetBuilderState>,
    opt_slingshot: Option<&crate::simulation::resources::SlingshotState>,
    slingshot_target_state: Option<(DVec3, f64)>,
    opt_predictor: Option<&crate::simulation::predictor::TrajectoryPredictorState>,
    params: &BodyEffectParams,
) {
    if player_state.overlay_mode == DiagnosticOverlayMode::Hidden {
        return;
    }

    if player_state.active_tool == PlayerTool::GravitationalTractor {
        draw_tractor_beam_gizmo(gizmos, player_state, params.origin);
    }

    if let Some(builder) = opt_builder {
        draw_planet_builder_preview(
            gizmos,
            builder,
            params.star_pos_dvec - params.origin.0,
            params.star_mass_val,
            params.elapsed,
            params.origin,
            params.cam_tf.map(|t| t.translation),
        );
    }

    if let Some(slingshot) = opt_slingshot {
        draw_slingshot_preview(
            gizmos,
            slingshot,
            SlingshotStarState {
                pos: params.star_pos_dvec,
                vel: params.star_vel_dvec,
                mass: params.star_mass_val,
            },
            slingshot_target_state,
            params.elapsed,
            params.origin,
        );
    }

    if let Some(predictor) = opt_predictor {
        draw_trajectory_prediction_gizmos(
            gizmos,
            predictor,
            params.star_vec,
            params.cam_tf.map(|t| t.translation),
            (
                params.selected_occluder,
                Some((params.star_vec, params.star_vis_r)),
            ),
            params.elapsed,
            params.origin,
        );
    }
}

pub fn draw_bombardment_gizmos(
    mut gizmos: Gizmos,
    projectiles_query: Query<(
        &SimPosition,
        &crate::simulation::terraforming::BombardmentProjectile,
    )>,
    targets_query: Query<(&SimPosition, &Radius)>,
    sim_time: Option<Res<SimTime>>,
    player_state: Res<PlayerInteractionState>,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
) {
    if player_state.overlay_mode == DiagnosticOverlayMode::Hidden {
        return;
    }
    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let elapsed = sim_time.as_deref().map_or(0.0, |st| st.visual_time_secs);
    draw_bombardment_projectiles_gizmo(
        &mut gizmos,
        &projectiles_query,
        &targets_query,
        elapsed,
        origin,
    );
}

pub fn draw_persistent_remnants_gizmos(
    mut gizmos: Gizmos,
    remnant_pool: Option<Res<PersistentRemnantPool>>,
    sim_time: Option<Res<SimTime>>,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
) {
    let Some(pool) = remnant_pool else {
        return;
    };
    if pool.remnants.is_empty() {
        return;
    }
    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let visual_time = sim_time.as_deref().map_or(0.0, |st| st.visual_time_secs);
    draw_persistent_supernova_remnants(&mut gizmos, &pool, visual_time, origin);
}

pub fn draw_kilonova_gizmos(mut gizmos: Gizmos, kilonova_pool: Option<Res<KilonovaPool>>) {
    if let Some(pool) = kilonova_pool.filter(|p| !p.instances.is_empty()) {
        draw_kilonova_effects(&mut gizmos, &pool);
    }
}

pub fn draw_tde_gizmos(mut gizmos: Gizmos, tde_pool: Option<Res<TidalDisruptionPool>>) {
    let Some(pool) = tde_pool else {
        return;
    };
    if pool.streams.is_empty() {
        return;
    }
    draw_tidal_disruption_streams(&mut gizmos, &pool);
}
