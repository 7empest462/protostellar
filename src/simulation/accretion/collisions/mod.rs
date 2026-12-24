//! Collision detection and accretion physics processing.

pub mod giant_impact;
pub mod handlers;
pub mod naming;
mod swept;
pub mod types;

pub use giant_impact::*;
pub use handlers::*;
pub use naming::*;
use swept::refine_high_warp_closest_approach;
pub use types::*;

use bevy::math::DVec3;
use bevy::prelude::*;
use rustc_hash::FxHashSet;
use smallvec::SmallVec;

use crate::simulation::components::*;
use crate::simulation::relativity::RelativisticState;
use crate::simulation::resources::*;
use crate::utils::constants::*;

use super::events::*;
use super::impact_regimes::{
    ImpactParams, ImpactRegime, classify_impact, radius_from_mass_density,
};

fn collect_collision_snapshots(
    bodies_query: &AccretionQuery,
    rel_query: &Query<(), With<RelativisticState>>,
    phys_col_query: &Query<(), With<PhysicalCollisionBody>>,
    snapshots: &mut Vec<BodySnapshot>,
) -> (f64, f64) {
    let mut star_mass = 1.0;
    let mut max_nonstar_speed = 0.0_f64;
    snapshots.clear();
    for (e, m, pos, vel, _, rad, temp, comp, body, _, spin, sat, star, opt_elem) in
        bodies_query.iter()
    {
        if star.is_some() {
            star_mass = m.0;
        } else if body.body_type != BodyType::BlackHole {
            max_nonstar_speed = max_nonstar_speed.max(vel.0.length());
        }
        snapshots.push(BodySnapshot {
            entity: e,
            mass: m.0,
            pos: pos.0,
            vel: vel.0,
            radius: rad.0,
            temp: temp.0,
            comp: *comp,
            elem: opt_elem.copied(),
            body_type: body.body_type,
            spin: spin.map_or(DVec3::ZERO, |s| s.spin_vector),
            name: String::new(),
            is_central: star.is_some(),
            satellite_parent: sat.map(|s| s.parent),
            has_relativistic_state: rel_query.contains(e),
            physical_collision_only: phys_col_query.contains(e),
        });
    }
    (star_mass, max_nonstar_speed)
}

/// Detects close-contact collisions and processes physical collision regimes.
#[allow(
    clippy::too_many_arguments,
    reason = "Accretion and collision processing requires ECS queries, events, and persistent scratch buffers"
)]
pub fn process_accretion_and_collisions(
    mut commands: Commands,
    sim_time: Res<SimTime>,
    config: Res<SimulationConfig>,
    time_warp: Res<TimeWarp>,
    mut player_state: ResMut<PlayerInteractionState>,
    mut merge_events: MessageWriter<AccretionMergeEvent>,
    mut moon_events: MessageWriter<MoonFormationEvent>,
    mut bounce_events: MessageWriter<CollisionBounceEvent>,
    mut roche_events: MessageWriter<RocheDisruptionEvent>,
    mut tde_events: Option<MessageWriter<TidalDisruptionEvent>>,
    (mut bodies_query, rel_query, phys_col_query): (
        AccretionQuery,
        Query<(), With<RelativisticState>>,
        Query<(), With<PhysicalCollisionBody>>,
    ),
    mut snapshots: Local<Vec<BodySnapshot>>,
    mut merged_away: Local<FxHashSet<Entity>>,
    mut newly_formed_moons: Local<FxHashSet<Entity>>,
    mut broadphase_scratch: Local<(Vec<SmallVec<[usize; 8]>>, Vec<[f64; 3]>)>,
) {
    if (time_warp.is_paused && !time_warp.step_once)
        || time_warp.is_reversed
        || sim_time.current_dt_yr < 0.0
    {
        return;
    }

    let (star_mass, max_nonstar_speed) =
        collect_collision_snapshots(&bodies_query, &rel_query, &phys_col_query, &mut snapshots);

    let raw_dt_yr = if sim_time.current_dt_yr > 0.0 {
        sim_time.current_dt_yr
    } else {
        config.base_dt_yr * time_warp.multiplier.max(TimeWarp::MIN_SPEED)
    };
    let standard_reach = (0.35 + max_nonstar_speed * raw_dt_yr.min(0.05) * 2.5).clamp(0.35, 6.0);

    merged_away.clear();
    newly_formed_moons.clear();
    let mut pending_despawns: SmallVec<[Entity; 32]> = SmallVec::new();

    let (candidate_pairs, points_scratch) = &mut *broadphase_scratch;
    build_kdtree_broadphase_candidates_into(
        &snapshots,
        candidate_pairs,
        points_scratch,
        standard_reach,
    );
    let n = snapshots.len();
    for i in 0..n {
        let Some(e1) = snapshots.get(i).map(|s| s.entity) else {
            continue;
        };
        if merged_away.contains(&e1) || newly_formed_moons.contains(&e1) {
            continue;
        }

        let Some(js) = candidate_pairs.get(i) else {
            continue;
        };
        for &j in js {
            let Some(e2) = snapshots.get(j).map(|s| s.entity) else {
                continue;
            };
            if merged_away.contains(&e2)
                || merged_away.contains(&e1)
                || newly_formed_moons.contains(&e2)
                || newly_formed_moons.contains(&e1)
            {
                continue;
            }

            if let (Some(s1), Some(s2)) = (snapshots.get(i), snapshots.get(j)) {
                let max_reach = pair_broadphase_reach(s1, s2);
                let dx = (s1.pos.x - s2.pos.x).abs();
                let dz = (s1.pos.z - s2.pos.z).abs();
                let dy = (s1.pos.y - s2.pos.y).abs();
                if dx > max_reach || dz > max_reach || dy > max_reach {
                    continue;
                }
            }

            let (Some(b1), Some(b2)) = (match i.cmp(&j) {
                std::cmp::Ordering::Less => {
                    let (left, right) = snapshots.split_at_mut(j);
                    (left.get_mut(i), right.first_mut())
                }
                std::cmp::Ordering::Greater => {
                    let (left, right) = snapshots.split_at_mut(i);
                    (right.first_mut(), left.get_mut(j))
                }
                std::cmp::Ordering::Equal => continue,
            }) else {
                continue;
            };

            if b1.name.is_empty()
                && let Ok((_, _, _, _, _, _, _, _, body, ..)) = bodies_query.get(b1.entity)
            {
                b1.name.clone_from(&body.name);
            }
            if b2.name.is_empty()
                && let Ok((_, _, _, _, _, _, _, _, body, ..)) = bodies_query.get(b2.entity)
            {
                b2.name.clone_from(&body.name);
            }

            let mut ctx = CollisionContext {
                commands: &mut commands,
                bodies_query: &mut bodies_query,
                player_state: &mut player_state,
                merge_events: &mut merge_events,
                moon_events: &mut moon_events,
                bounce_events: &mut bounce_events,
                roche_events: &mut roche_events,
                tde_events: tde_events.as_mut(),
                merged_away: &mut merged_away,
                newly_formed_moons: &mut newly_formed_moons,
                pending_despawns: &mut pending_despawns,
                star_mass,
                sim_time_years: sim_time.elapsed_years,
                dt_yr: raw_dt_yr,
            };

            process_body_pair(&mut ctx, &config, b1, b2);
        }
    }

    for entity in pending_despawns {
        if let Ok(mut entity_cmd) = commands.get_entity(entity) {
            entity_cmd.try_despawn();
        }
    }
}

#[inline]
fn pair_broadphase_reach(s1: &BodySnapshot, s2: &BodySnapshot) -> f64 {
    let base_reach: f64 = if (s1.body_type == BodyType::BlackHole && s1.mass > 1_000_000.0)
        || (s2.body_type == BodyType::BlackHole && s2.mass > 1_000_000.0)
    {
        5000.0
    } else if s1.body_type == BodyType::BlackHole || s2.body_type == BodyType::BlackHole {
        50.0
    } else {
        6.0
    };
    base_reach.max((s1.radius + s2.radius) * 2.5)
}

#[inline]
fn within_box_reach(p1: DVec3, p2: DVec3, reach: f64) -> bool {
    p2.is_finite()
        && (p1.x - p2.x).abs() <= reach
        && (p1.y - p2.y).abs() <= reach
        && (p1.z - p2.z).abs() <= reach
}

fn collect_single_body_candidates_into(
    i: usize,
    s1: &BodySnapshot,
    snapshots: &[BodySnapshot],
    tree: &kiddo::ImmutableKdTree<f64, 3>,
    large_or_bh_indices: &[usize],
    cand_i: &mut SmallVec<[usize; 8]>,
    standard_reach: f64,
) {
    let standard_sq_radius: f64 = 3.0 * standard_reach * standard_reach;

    cand_i.clear();
    if !s1.pos.is_finite() {
        return;
    }
    if s1.body_type == BodyType::BlackHole || s1.radius > 0.05 {
        for (j, s2) in snapshots.iter().enumerate().skip(i + 1) {
            if within_box_reach(s1.pos, s2.pos, pair_broadphase_reach(s1, s2)) {
                cand_i.push(j);
            }
        }
        return;
    }

    let neighbors = tree
        .query(&[s1.pos.x, s1.pos.y, s1.pos.z])
        .within::<kiddo::SquaredEuclidean<f64>>(standard_sq_radius)
        .unsorted()
        .execute();
    for nb in neighbors {
        let j = nb.item as usize;
        if j > i
            && snapshots
                .get(j)
                .is_some_and(|s2| within_box_reach(s1.pos, s2.pos, standard_reach))
        {
            cand_i.push(j);
        }
    }

    for &large_j in large_or_bh_indices {
        if large_j > i
            && !cand_i.contains(&large_j)
            && snapshots
                .get(large_j)
                .is_some_and(|s2| within_box_reach(s1.pos, s2.pos, pair_broadphase_reach(s1, s2)))
        {
            cand_i.push(large_j);
        }
    }

    cand_i.sort_unstable();
}

fn build_kdtree_broadphase_candidates_into(
    snapshots: &[BodySnapshot],
    out_candidates: &mut Vec<SmallVec<[usize; 8]>>,
    points: &mut Vec<[f64; 3]>,
    standard_reach: f64,
) {
    let n = snapshots.len();
    for v in out_candidates.iter_mut() {
        v.clear();
    }
    if out_candidates.len() < n {
        out_candidates.resize_with(n, SmallVec::new);
    } else {
        out_candidates.truncate(n);
    }
    if n < 2 {
        return;
    }

    points.clear();
    points.reserve(n.saturating_sub(points.capacity()));
    let mut bh_indices: SmallVec<[usize; 4]> = SmallVec::new();
    for (idx, s) in snapshots.iter().enumerate() {
        let pt = if s.pos.is_finite() {
            [s.pos.x, s.pos.y, s.pos.z]
        } else {
            [0.0, 0.0, 0.0]
        };
        points.push(pt);
        if s.body_type == BodyType::BlackHole || s.radius > 0.05 {
            bh_indices.push(idx);
        }
    }
    let Ok(tree) = kiddo::ImmutableKdTree::<f64, 3>::new_from_slice(points) else {
        return;
    };

    for (i, s1) in snapshots.iter().enumerate() {
        if let Some(slot) = out_candidates.get_mut(i) {
            collect_single_body_candidates_into(
                i,
                s1,
                snapshots,
                &tree,
                &bh_indices,
                slot,
                standard_reach,
            );
        }
    }
}

/// Builds a 3D KD-tree (`kiddo::ImmutableKdTree<f64, 3>`) over `snapshots` and returns, for each body `i`,
/// the sorted list of candidate indices `j > i` within its 3D spatial interaction reach.
pub fn build_kdtree_broadphase_candidates(snapshots: &[BodySnapshot]) -> Vec<SmallVec<[usize; 8]>> {
    let mut out = Vec::new();
    let mut points = Vec::new();
    build_kdtree_broadphase_candidates_into(snapshots, &mut out, &mut points, 6.0);
    out
}

pub fn is_physically_interpenetrating(
    dist: f64,
    min_dist: f64,
    r1: f64,
    r2: f64,
    r_contact: f64,
) -> bool {
    let physical_contact = r1 + r2;
    dist < physical_contact * 0.90
        || dist < r1.max(r2) * 1.05
        || dist < r_contact * 0.95
        || (min_dist < physical_contact * 0.85 && dist < r_contact * 1.25)
}

fn compute_closest_approach(r_rel: DVec3, v_rel_vec: DVec3, dist: f64, dt: f64) -> (f64, DVec3) {
    let r_rel_old = r_rel - v_rel_vec * dt;
    let v_rel_sq = v_rel_vec.length_squared();
    let mut min_dist = dist;
    let mut r_closest = r_rel;

    if v_rel_sq > 1e-12 {
        let t_min = -r_rel_old.dot(v_rel_vec) / v_rel_sq;
        if t_min > 0.0 && t_min < dt {
            let r_at_t = r_rel_old + v_rel_vec * t_min;
            let d_at_t = r_at_t.length();
            if d_at_t < min_dist {
                r_closest = r_at_t;
                min_dist = d_at_t;
            }
        } else {
            let d_old = r_rel_old.length();
            if d_old < min_dist {
                r_closest = r_rel_old;
                min_dist = d_old;
            }
        }
    }
    (min_dist, r_closest)
}

fn compute_effective_collision_radius(
    config: &SimulationConfig,
    star_mass: f64,
    b1: &BodySnapshot,
    b2: &BodySnapshot,
) -> (f64, f64, f64, f64) {
    let is_minor = |t: BodyType| {
        matches!(
            t,
            BodyType::Asteroid
                | BodyType::Comet
                | BodyType::Planetesimal
                | BodyType::DustGrain
                | BodyType::DebrisRing
        )
    };

    let is_stellar = b1.is_central
        || b2.is_central
        || b1.body_type.is_star_or_remnant()
        || b2.body_type.is_star_or_remnant();
    let both_major = b1.body_type.is_planet() && b2.body_type.is_planet();
    let has_satellite = b1.satellite_parent.is_some() || b2.satellite_parent.is_some();
    let both_satellites = b1.satellite_parent.is_some() && b2.satellite_parent.is_some();

    let r_phys = b1.radius + b2.radius;
    let r_contact = if is_stellar {
        let (star_b, other_b) = if b1.is_central || b1.body_type.is_star_or_remnant() {
            (b1, b2)
        } else {
            (b2, b1)
        };
        let is_bh =
            star_b.body_type == BodyType::BlackHole || other_b.body_type == BodyType::BlackHole;
        let r_star_vis =
            f64::from(config.calc_visual_radius_for_type(star_b.radius, star_b.body_type));
        let r_other_vis =
            f64::from(config.calc_visual_radius_for_type(other_b.radius, other_b.body_type));
        if is_bh {
            let (bh_b, target_b) = if star_b.body_type == BodyType::BlackHole {
                (star_b, other_b)
            } else {
                (other_b, star_b)
            };
            let r_isco = (1.974e-8 * bh_b.mass * 3.0).max(1e-6);
            if target_b.body_type == BodyType::BlackHole {
                // Dual black holes: physical coalescence occurs at relativistic ISCO or physical contact
                // However, in our N-body simulation, gravitational wave emission is not explicitly modeled.
                // To allow them to merge into a Supermassive Black Hole at the galactic center, we artificially
                // expand their capture radius based on their masses to guarantee they fuse once they sink into a tight binary.
                let capture = if bh_b.mass > 1_000_000.0 && target_b.mass > 1_000_000.0 {
                    2500.0
                } else {
                    let cap =
                        f64::midpoint(bh_b.mass.max(1.0).sqrt(), target_b.mass.max(1.0).sqrt());
                    cap.clamp(1.0, 50.0)
                };
                capture.max(r_phys)
            } else {
                // Star or planet around Black Hole: devoured within tidal disruption or extended gravitational capture radius
                let r_tidal = target_b.radius * (bh_b.mass / target_b.mass.max(1e-12)).cbrt();
                let r_swallow = if bh_b.mass >= 5.0 && bh_b.mass < 1_000_000.0 {
                    // Massive black holes in dense cluster / galactic cores actively capture plunging stars
                    (0.35 * bh_b.mass.cbrt()).clamp(0.8, 5.0)
                } else if bh_b.mass >= 1_000_000.0 {
                    // Supermassive black holes: clamp tidal disruption capture to prevent diffuse clouds from false-triggering
                    r_tidal.min(15.0)
                } else {
                    r_tidal
                };
                (r_isco.max(r_swallow)).max(r_phys)
            }
        } else {
            // Devourment occurs if body plunges into the star's visual photosphere
            (r_star_vis + other_b.radius.max(r_other_vis * 0.40)).max(r_phys)
        }
    } else if has_satellite || b1.physical_collision_only || b2.physical_collision_only {
        // Bound satellites and player-launched Builder/Slingshot bodies operate on close-up
        // circumplanetary scales: use true physical contact `r_phys` rather than inflated
        // solar-system-overview visual radii or Hill-sphere planetesimal capture vacuums.
        r_phys
    } else if both_major {
        let r_orb1 = (b1.pos.x * b1.pos.x + b1.pos.z * b1.pos.z).sqrt() as f32;
        let r_orb2 = (b2.pos.x * b2.pos.x + b2.pos.z * b2.pos.z).sqrt() as f32;
        let min_r = r_orb1.min(r_orb2).max(0.001);
        let r1_vis =
            f64::from(config.calc_visual_radius_with_orbit(b1.radius, b1.body_type, r_orb1, min_r));
        let r2_vis =
            f64::from(config.calc_visual_radius_with_orbit(b2.radius, b2.body_type, r_orb2, min_r));
        // Major planets collide if physically touching or passing halfway through each other visually
        ((r1_vis + r2_vis) * 0.40).max(r_phys)
    } else {
        let r1_vis = f64::from(config.calc_visual_radius_for_type(b1.radius, b1.body_type));
        let r2_vis = f64::from(config.calc_visual_radius_for_type(b2.radius, b2.body_type));
        let r_orb = (b1.pos.length().min(b2.pos.length())).max(0.01);
        let max_minor_r = r_orb * 0.15;
        ((r1_vis + r2_vis) * 0.35).min(max_minor_r).max(r_phys)
    };

    let v_esc = (2.0 * G_ASTRO * (b1.mass + b2.mass) / r_contact.max(1e-6)).sqrt();
    let v_rel_vec = b1.vel - b2.vel;
    let v_rel = v_rel_vec.length();

    let is_physical_only = b1.physical_collision_only || b2.physical_collision_only;
    let safronov_factor = if is_stellar || both_major || both_satellites || is_physical_only {
        1.0
    } else {
        1.0 + (v_esc * v_esc) / (v_rel * v_rel + 1e-4)
    };
    let capture_r = if !has_satellite
        && !is_physical_only
        && ((b1.body_type.is_planet() && is_minor(b2.body_type))
            || (b2.body_type.is_planet() && is_minor(b1.body_type)))
    {
        let (p_m, p_pos) = if b1.body_type.is_planet() {
            (b1.mass, b1.pos)
        } else {
            (b2.mass, b2.pos)
        };
        let r_orb = (p_pos.x * p_pos.x + p_pos.z * p_pos.z).sqrt().max(0.1);
        r_orb * (p_m / (3.0 * star_mass.max(0.01))).cbrt() * 0.40
    } else {
        0.0
    };

    let effective_collision_radius = (r_contact * safronov_factor.sqrt())
        .max(r_contact)
        .max(capture_r)
        .min(r_contact * 3.0 + capture_r);

    (r_contact, v_esc, v_rel, effective_collision_radius)
}

fn is_theia_earth_snapshot(b1: &BodySnapshot, b2: &BodySnapshot) -> bool {
    let is_earth = |b: &BodySnapshot| {
        let n = b.name.as_str();
        let is_explicit = n == "Earth"
            || n == "Proto-Earth"
            || n.starts_with("Proto-Earth")
            || n.starts_with("Earth (")
            || (n.contains("Earth") && !n.contains("Super-Earth"));
        let is_procedural =
            b.pos.length() >= 0.85 && b.pos.length() <= 1.15 && b.body_type.is_planet();
        let is_excluded = n.contains("Planet Nine")
            || n.contains("Planet 9")
            || n.contains("Super-Earth")
            || n.contains("Theia")
            || n.contains("Moon")
            || n.contains("Venus")
            || n.contains("Mercury")
            || n.contains("Mars")
            || n.contains("Jupiter")
            || n.contains("Saturn")
            || n.contains("Uranus")
            || n.contains("Neptune")
            || n.contains("Pluto");
        (is_explicit || is_procedural) && !is_excluded
    };
    let is_theia =
        |b: &BodySnapshot| crate::simulation::accretion::theia::is_explicit_theia(b.name.as_str());
    (is_theia(b1) && is_earth(b2)) || (is_theia(b2) && is_earth(b1))
}

fn handle_parent_satellite_close_encounter(
    ctx: &mut CollisionContext,
    b1: &mut BodySnapshot,
    b2: &mut BodySnapshot,
    dist: f64,
    is_parent_satellite: bool,
) {
    let r_phys = b1.radius + b2.radius;
    let pair = sort_collision_pair(b1, b2);
    let p_phys_rad = if pair.primary_entity == b1.entity {
        b1.radius
    } else {
        b2.radius
    };
    if dist <= r_phys * 1.05 {
        let v_rel = (b1.vel - b2.vel).length();
        handle_inelastic_merger(ctx, &pair, v_rel, b1, b2);
        return;
    }
    let p_dens = (pair.p_m / ((4.0 / 3.0) * std::f64::consts::PI * p_phys_rad.max(1e-6).powi(3)))
        .max(pair.p_comp.average_density())
        .max(1e-4);
    let s_dens = pair.s_comp.average_density().max(1e-4);
    let d_roche = 2.44 * p_phys_rad * (p_dens / s_dens).cbrt();
    if is_parent_satellite
        && !pair.p_type.is_star_or_remnant()
        && !pair.s_type.is_star_or_remnant()
        && pair.s_m / pair.p_m.max(1e-30) <= 0.08
        && dist < d_roche * 0.90
    {
        handle_roche_disruption(ctx, &pair, dist, d_roche, p_phys_rad);
    }
}

/// Returns `true` for stellar-mass compact remnant pairs with [`RelativisticState`] that are
/// governed by Peters GW inspiral & coalescence in `update_relativity_evolution` rather than
/// Newtonian swept-chord accretion (SMBH mergers >= 1,000 M☉ and non-GR collisions stay here).
#[inline]
fn is_gr_deferred_remnant_pair(b1: &BodySnapshot, b2: &BodySnapshot) -> bool {
    b1.body_type.is_remnant()
        && b2.body_type.is_remnant()
        && (b1.has_relativistic_state || b2.has_relativistic_state)
        && b1.mass.max(b2.mass) < 1_000.0
}

fn process_body_pair(
    ctx: &mut CollisionContext,
    config: &SimulationConfig,
    b1: &mut BodySnapshot,
    b2: &mut BodySnapshot,
) {
    if is_gr_deferred_remnant_pair(b1, b2) {
        return;
    }

    let r_rel = b1.pos - b2.pos;
    let dist = r_rel.length();

    let is_parent_satellite =
        b1.satellite_parent == Some(b2.entity) || b2.satellite_parent == Some(b1.entity);
    let is_earth_name = |n: &str, b_type: BodyType| {
        b_type.is_planet()
            && !n.contains("Moon")
            && (n == "Earth"
                || n == "Proto-Earth"
                || n.starts_with("Earth")
                || n.starts_with("Proto-Earth"))
            && !n.contains("Planet Nine")
            && !n.contains("Planet 9")
            && !n.contains("Super-Earth")
            && !n.contains("Venus")
            && !n.contains("Mercury")
            && !n.contains("Mars")
    };
    let is_earth_moon = (is_earth_name(&b1.name, b1.body_type)
        && b2.name.contains("Moon")
        && (b2.satellite_parent == Some(b1.entity) || b2.name == "The Moon" || b2.name == "Moon"))
        || (is_earth_name(&b2.name, b2.body_type)
            && b1.name.contains("Moon")
            && (b1.satellite_parent == Some(b2.entity)
                || b1.name == "The Moon"
                || b1.name == "Moon"));
    if is_parent_satellite || is_earth_moon {
        handle_parent_satellite_close_encounter(ctx, b1, b2, dist, is_parent_satellite);
        return;
    }

    let (r_contact, v_esc, v_rel, effective_collision_radius) =
        compute_effective_collision_radius(config, ctx.star_mass, b1, b2);

    let sibling_satellites =
        b1.satellite_parent.is_some() && b1.satellite_parent == b2.satellite_parent;
    let has_satellite = b1.satellite_parent.is_some() || b2.satellite_parent.is_some();
    let max_linear_dt = if sibling_satellites {
        // Sibling moons orbit their host on ~1-20 day periods; linear tangent extrapolation
        // over high-warp frames shoots straight chords across concentric non-crossing orbits.
        0.0
    } else if has_satellite {
        (0.10 * dist / v_rel.max(1e-2)).min(0.0005)
    } else if b1.body_type.is_planet() && b2.body_type.is_planet() {
        let r_min = b1.pos.length().min(b2.pos.length());
        (0.20 * r_min / v_rel.max(1e-2)).min(0.005)
    } else if b1.body_type == BodyType::BlackHole || b2.body_type == BodyType::BlackHole {
        ctx.dt_yr.min(25.0)
    } else {
        0.05
    };
    let dt = ctx.dt_yr.min(max_linear_dt);
    let v_rel_vec = b1.vel - b2.vel;
    let (lin_min_dist, lin_r_closest) = compute_closest_approach(r_rel, v_rel_vec, dist, dt);
    let (min_dist, r_closest) = refine_high_warp_closest_approach(
        b1,
        b2,
        ctx.star_mass,
        ctx.dt_yr,
        max_linear_dt,
        effective_collision_radius,
        lin_min_dist,
        lin_r_closest,
    );

    let can_candidate_moon = !b1.is_central
        && !b2.is_central
        && !b1.body_type.is_star_or_remnant()
        && !b2.body_type.is_star_or_remnant()
        && !is_parent_satellite
        && {
            let m_min = b1.mass.min(b2.mass);
            let m_max = b1.mass.max(b2.mass);
            let gamma = m_min / m_max.max(1e-30);
            (0.05..=0.45).contains(&gamma) && m_max >= EARTH_MASS_SOLAR * 0.05
        };

    let is_giant_minor_roche_pair = {
        let b1_giant = matches!(b1.body_type, BodyType::GasGiant | BodyType::IceGiant)
            || b1.mass >= EARTH_MASS_SOLAR * 2.5;
        let b2_giant = matches!(b2.body_type, BodyType::GasGiant | BodyType::IceGiant)
            || b2.mass >= EARTH_MASS_SOLAR * 2.5;
        let is_minor_or_small = |b: &BodySnapshot, other_m: f64| {
            !b.body_type.is_star_or_remnant()
                && (matches!(
                    b.body_type,
                    BodyType::Asteroid
                        | BodyType::Comet
                        | BodyType::Planetesimal
                        | BodyType::DustGrain
                ) || b.mass / other_m.max(1e-30) <= 0.05)
        };
        (b1_giant && !b1.body_type.is_star_or_remnant() && is_minor_or_small(b2, b1.mass))
            || (b2_giant && !b2.body_type.is_star_or_remnant() && is_minor_or_small(b1, b2.mass))
    };

    let is_theia_earth = is_theia_earth_snapshot(b1, b2);
    let interpenetrating = if is_giant_minor_roche_pair {
        // Only short-circuit for actual physical core overlap around giants so comets/moons entering
        // the inflated visual radius still reach `execute_collision_regimes` for Roche disruption.
        let r_phys = b1.radius + b2.radius;
        dist < r_phys * 0.90 || min_dist < r_phys * 0.85
    } else {
        is_physically_interpenetrating(dist, min_dist, b1.radius, b2.radius, r_contact)
    };

    if !can_candidate_moon && !is_theia_earth && interpenetrating {
        let pair = sort_collision_pair(b1, b2);
        if pair.p_type == BodyType::BlackHole && pair.s_type != BodyType::BlackHole {
            handle_tidal_disruption_event(ctx, &pair, min_dist, b1, b2);
            return;
        }
        handle_inelastic_merger(ctx, &pair, v_rel, b1, b2);
        return;
    }

    if min_dist <= effective_collision_radius {
        execute_collision_regimes(
            ctx,
            config,
            b1,
            b2,
            min_dist,
            r_closest,
            v_rel_vec,
            v_rel,
            v_esc,
            effective_collision_radius,
            r_contact,
        );
    } else {
        handle_aerocapture(ctx, config, b1, b2, min_dist, v_rel);
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Builds decoupled physical/visual impact classification parameters and fluid Roche limit"
)]
fn compute_pair_roche_and_params(
    pair: &SortedPair,
    p_snap_radius: f64,
    s_snap_radius: f64,
    min_dist: f64,
    b: f64,
    angular_momentum_rel: f64,
    v_rel: f64,
    v_esc: f64,
    r_contact: f64,
) -> (ImpactParams, f64, f64) {
    let p_comp_density = pair.p_comp.average_density();
    let s_density = pair.s_comp.average_density();
    let p_rad_from_comp =
        radius_from_mass_density(pair.p_m, p_comp_density).max(EARTH_RADIUS_AU * 0.3);
    let p_phys_rad =
        if matches!(pair.p_type, BodyType::GasGiant | BodyType::IceGiant) && p_snap_radius > 0.0 {
            p_snap_radius.max(EARTH_RADIUS_AU * 0.3)
        } else if p_snap_radius > 0.0 {
            p_snap_radius.min(p_rad_from_comp)
        } else {
            p_rad_from_comp
        };
    let p_phys_density = if matches!(pair.p_type, BodyType::GasGiant | BodyType::IceGiant) {
        (pair.p_m / ((4.0 / 3.0) * std::f64::consts::PI * p_phys_rad.powi(3))).max(1e-4)
    } else {
        p_comp_density
    };
    let s_rad_comp = radius_from_mass_density(pair.s_m, s_density);
    let s_rad_au =
        if s_snap_radius > 0.0 && !matches!(pair.s_type, BodyType::GasGiant | BodyType::IceGiant) {
            s_snap_radius.min(s_rad_comp)
        } else {
            s_rad_comp
        };
    let d_roche = 2.44 * p_phys_rad * (p_phys_density / s_density.max(1e-4)).cbrt();

    let is_giant_minor_roche = !pair.p_type.is_star_or_remnant()
        && !pair.s_type.is_star_or_remnant()
        && (matches!(pair.p_type, BodyType::GasGiant | BodyType::IceGiant)
            || pair.p_m >= EARTH_MASS_SOLAR * 2.5)
        && (matches!(
            pair.s_type,
            BodyType::Asteroid | BodyType::Comet | BodyType::Planetesimal | BodyType::DustGrain
        ) || pair.s_m / pair.p_m.max(1e-30) <= 0.05);

    let b_for_regime = if is_giant_minor_roche && min_dist <= d_roche * 1.1 {
        let roche_scale = d_roche.max(p_phys_rad + s_rad_au).max(1e-8);
        (angular_momentum_rel / (v_rel.max(1e-8) * roche_scale)).clamp(0.0, 1.0)
    } else {
        b
    };

    let params = ImpactParams {
        primary_mass: pair.p_m,
        secondary_mass: pair.s_m,
        primary_radius_au: if is_giant_minor_roche {
            p_phys_rad
        } else {
            p_phys_rad.max((r_contact - s_rad_au) * 0.85)
        },
        secondary_radius_au: s_rad_au,
        primary_type: pair.p_type,
        secondary_type: pair.s_type,
        min_dist,
        b: b_for_regime,
        v_rel,
        v_esc,
    };
    (params, d_roche, p_phys_rad)
}

#[allow(
    clippy::too_many_arguments,
    reason = "Collision regime dispatch requires kinematics, effective radii, and ECS context"
)]
fn execute_collision_regimes(
    ctx: &mut CollisionContext,
    config: &SimulationConfig,
    b1: &mut BodySnapshot,
    b2: &mut BodySnapshot,
    min_dist: f64,
    r_closest: DVec3,
    v_rel_vec: DVec3,
    v_rel: f64,
    v_esc: f64,
    effective_collision_radius: f64,
    r_contact: f64,
) {
    let v_rel_km_s = v_rel * AU_PER_YR_TO_KM_PER_S;

    let angular_momentum_rel = r_closest.cross(v_rel_vec).length();
    let b = (angular_momentum_rel / (v_rel.max(1e-8) * effective_collision_radius.max(1e-8)))
        .clamp(0.0, 1.0);

    let pair = sort_collision_pair(b1, b2);
    let (p_snap_radius, s_snap_radius) = if pair.primary_entity == b1.entity {
        (b1.radius, b2.radius)
    } else {
        (b2.radius, b1.radius)
    };

    let (params, d_roche, p_rad_au) = compute_pair_roche_and_params(
        &pair,
        p_snap_radius,
        s_snap_radius,
        min_dist,
        b,
        angular_momentum_rel,
        v_rel,
        v_esc,
        r_contact,
    );

    let is_earth_cand = |n: &str, pos: DVec3, b_type: BodyType| {
        let is_explicit = n == "Earth"
            || n == "Proto-Earth"
            || n.starts_with("Proto-Earth")
            || n.starts_with("Earth (")
            || (n.contains("Earth") && !n.contains("Super-Earth"));
        let is_procedural = pos.length() >= 0.85 && pos.length() <= 1.15 && b_type.is_planet();
        let is_excluded = n.contains("Planet Nine")
            || n.contains("Planet 9")
            || n.contains("Super-Earth")
            || n.contains("Theia")
            || n.contains("Moon")
            || n.contains("Venus")
            || n.contains("Mercury")
            || n.contains("Mars")
            || n.contains("Jupiter")
            || n.contains("Saturn")
            || n.contains("Uranus")
            || n.contains("Neptune")
            || n.contains("Pluto");
        (is_explicit || is_procedural) && !is_excluded
    };
    let is_theia_cand = |n: &str| crate::simulation::accretion::theia::is_explicit_theia(n);
    let is_theia_earth = (is_theia_cand(&pair.p_name)
        && is_earth_cand(&pair.s_name, pair.s_pos, pair.s_type))
        || (is_theia_cand(&pair.s_name) && is_earth_cand(&pair.p_name, pair.p_pos, pair.p_type));

    let regime = if is_theia_earth {
        ImpactRegime::GiantImpactMoon
    } else {
        classify_impact(params, d_roche)
    };

    if pair.p_type == BodyType::BlackHole && pair.s_type != BodyType::BlackHole {
        handle_tidal_disruption_event(ctx, &pair, min_dist, b1, b2);
        return;
    }

    match regime {
        ImpactRegime::EmbeddedMerge | ImpactRegime::Merger => {
            handle_inelastic_merger(ctx, &pair, v_rel, b1, b2);
        }
        ImpactRegime::Disrupt => {
            handle_roche_disruption(ctx, &pair, min_dist, d_roche, p_rad_au);
        }
        ImpactRegime::GiantMoonCapture => {
            // Non-destructive gravitational capture into a circumplanetary moon orbit
            // (never triggers Theia mantle-stripping or giant radius bloating).
            handle_aerocapture(ctx, config, b1, b2, min_dist, v_rel);
        }
        ImpactRegime::GiantImpactMoon => {
            handle_giant_impact_moon(ctx, &pair, b, r_closest, r_contact, b1, b2);
        }
        ImpactRegime::HitAndRun | ImpactRegime::Graze => {
            // `r_closest` and `v_rel_vec` were computed in `(b1 - b2)` order; orient them in
            // `(primary - secondary)` order so impulse and separation push bodies apart cleanly
            // regardless of ECS iteration order.
            let sign = if pair.primary_entity == b1.entity {
                1.0
            } else {
                -1.0
            };
            handle_grazing_bounce(
                ctx,
                pair.primary_entity,
                pair.secondary_entity,
                pair.p_m,
                pair.s_m,
                pair.p_is_central,
                false,
                r_closest * sign,
                v_rel_vec * sign,
                v_rel_km_s,
                b,
                r_contact,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_physical_collision_body_uses_exact_surface_radius_near_mars() {
        let config = SimulationConfig::default();
        let mars = BodySnapshot {
            entity: Entity::from_bits(1),
            mass: EARTH_MASS_SOLAR * 0.25,
            pos: DVec3::new(1.62, 0.0, 0.0),
            vel: DVec3::new(0.0, 0.0, 4.8),
            radius: 4.39e-5, // ~6571 km
            temp: 320.0,
            comp: Composition::default(),
            elem: None,
            body_type: BodyType::TerrestrialPlanet,
            spin: DVec3::ZERO,
            name: "Proto-Mars".to_string(),
            is_central: false,
            satellite_parent: None,
            has_relativistic_state: false,
            physical_collision_only: false,
        };
        let mut enceladus = mars.clone();
        enceladus.entity = Entity::from_bits(2);
        enceladus.mass = EARTH_MASS_SOLAR * 0.0001;
        enceladus.pos = DVec3::new(1.62 + 0.0005, 0.0, 0.0);
        enceladus.radius = 2.5e-6;
        enceladus.body_type = BodyType::Asteroid;
        enceladus.name = "Cryo-Enceladus".to_string();
        enceladus.physical_collision_only = true;

        let (r_contact, _, _, eff_r) =
            compute_effective_collision_radius(&config, 1.0, &mars, &enceladus);
        let expected_phys = mars.radius + enceladus.radius;
        assert!(
            (r_contact - expected_phys).abs() < 1e-10 && (eff_r - expected_phys).abs() < 1e-10,
            "Player-launched moon must only collide on physical surface contact ({expected_phys}), got r_contact={r_contact}, eff_r={eff_r}"
        );
    }
}
