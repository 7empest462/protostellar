//! Skybox "progenitor" star: a distant neighbor swells with light as it nears core collapse,
//! flares brilliantly when it goes supernova, then fades from the sky.
//!
//! The star is an unlit HDR sphere locked to the camera at skybox distance, so it behaves like a
//! point on the celestial sphere (zero parallax) and blooms through the existing HDR pipeline.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::simulation::scenarios::StellarNeighborhoodState;

/// Distance (AU) at which the sky star sits; inside the 1,000,000 AU skybox sphere.
const SKY_STAR_DISTANCE_AU: f32 = 900_000.0;
/// Baseline angular radius (radians, ~0.12°) of the quiescent star.
const BASE_ANGULAR_RADIUS: f32 = 0.0021;
/// Seconds of real time over which the supernova swell, flash and fade play out.
const FLARE_RISE_SECS: f32 = 4.0;
const FLARE_DECAY_END_SECS: f32 = 12.0;
pub const FLARE_TOTAL_SECS: f32 = 45.0;

/// Marker for the single sky star entity.
#[derive(Component, Debug)]
pub struct NeighborSkyStar;

/// Tracks the active supernova flare animation and which neighbors have already been seen exploding.
#[derive(Resource, Debug, Default)]
pub struct NeighborSkyFlare {
    pub star: Option<usize>,
    pub secs: f32,
    seen_exploded: Vec<bool>,
}

/// Brightness / apparent size / color of the sky star.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyStarLook {
    pub brightness: f32,
    pub size_mult: f32,
    /// `0.0` = cool orange-red giant, `1.0` = hot blue-white flash.
    pub hotness: f32,
}

/// Deterministic unit direction on the celestial sphere for a named neighbor.
#[must_use]
pub fn neighbor_sky_direction(name: &str) -> Vec3 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let u = ((h >> 11) & 0xFFFF) as f32 / 65_535.0;
    let v = ((h >> 32) & 0xFFFF) as f32 / 65_535.0;
    // Keep the star in the upper-middle sky band so it is not hidden at the poles.
    let y = (u * 1.4 - 0.4).clamp(-0.4, 0.9);
    let phi = v * std::f32::consts::TAU;
    let r = (1.0 - y * y).max(0.0).sqrt();
    Vec3::new(r * phi.cos(), y, r * phi.sin()).normalize_or_zero()
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Pre-supernova look: slow swell and reddening as the star exhausts its fuel (`life_frac` 0..1).
#[must_use]
pub fn precursor_look(life_frac: f32) -> SkyStarLook {
    let swell = smoothstep(0.80, 1.0, life_frac);
    SkyStarLook {
        brightness: 1.0 + swell * 5.0,
        size_mult: 1.0 + swell * 1.5,
        hotness: 0.0,
    }
}

/// Supernova flare look at `t` real seconds after detonation; `None` once it has faded away.
#[must_use]
pub fn flare_look(t: f32) -> Option<SkyStarLook> {
    if !(0.0..FLARE_TOTAL_SECS).contains(&t) {
        return None;
    }
    let (brightness, size_mult, hotness) = if t < FLARE_RISE_SECS {
        let k = (t / FLARE_RISE_SECS).powi(2);
        (6.0 + k * 54.0, 2.5 + k * 9.5, k)
    } else if t < FLARE_DECAY_END_SECS {
        let d = (t - FLARE_RISE_SECS) / (FLARE_DECAY_END_SECS - FLARE_RISE_SECS);
        (60.0 * (-2.0 * d).exp() + 2.0, 12.0 - 6.0 * d, 1.0 - 0.4 * d)
    } else {
        let f = 1.0 - (t - FLARE_DECAY_END_SECS) / (FLARE_TOTAL_SECS - FLARE_DECAY_END_SECS);
        let f = f.clamp(0.0, 1.0);
        (2.0 * f * f, 6.0 * f.max(0.15), 0.6 * f)
    };
    Some(SkyStarLook {
        brightness,
        size_mult,
        hotness,
    })
}

/// Lerps orange-red (cool) to blue-white (hot).
#[must_use]
pub fn sky_star_color(hotness: f32) -> Vec3 {
    let h = hotness.clamp(0.0, 1.0);
    Vec3::new(1.0, 0.45, 0.25).lerp(Vec3::new(0.80, 0.90, 1.0), h)
}

/// Spawns the (initially hidden) sky star.
pub fn spawn_neighbor_sky_star(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(1.0).mesh().uv(16, 10))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::BLACK,
            unlit: true,
            ..default()
        })),
        Transform::from_scale(Vec3::splat(1.0)),
        Visibility::Hidden,
        NeighborSkyStar,
        NotShadowCaster,
        Name::new("NeighborSkyStar"),
    ));
}

/// Index of the unexploded massive neighbor closest to its end of life.
fn pick_progenitor(state: &StellarNeighborhoodState) -> Option<(usize, f32)> {
    state
        .neighbors
        .iter()
        .enumerate()
        .filter(|(_, n)| !n.has_gone_supernova && n.mass_solar >= 8.0)
        .map(|(i, n)| (i, (n.age_myr / n.ms_lifespan_myr.max(1e-6)) as f32))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Starts flares on newly detonated neighbors and advances the animation clock.
fn advance_flare(flare: &mut NeighborSkyFlare, state: &StellarNeighborhoodState, dt: f32) {
    if flare.seen_exploded.len() != state.neighbors.len() {
        flare.seen_exploded = state
            .neighbors
            .iter()
            .map(|n| n.has_gone_supernova)
            .collect();
    }
    for (i, n) in state.neighbors.iter().enumerate() {
        let seen = flare.seen_exploded.get(i).copied().unwrap_or(false);
        if n.has_gone_supernova && !seen {
            flare.star = Some(i);
            flare.secs = 0.0;
        }
        if let Some(slot) = flare.seen_exploded.get_mut(i) {
            *slot = n.has_gone_supernova;
        }
    }
    if flare.star.is_some() {
        flare.secs += dt;
        if flare.secs >= FLARE_TOTAL_SECS {
            flare.star = None;
        }
    }
}

/// Positions, scales, and lights the sky star from the neighborhood state.
pub fn update_neighbor_sky_star_system(
    time: Res<Time>,
    neighborhood: Option<Res<StellarNeighborhoodState>>,
    scenario_state: Option<Res<crate::simulation::scenarios::ActiveScenarioState>>,
    mut flare: ResMut<NeighborSkyFlare>,
    camera_q: Query<&Transform, (With<Camera3d>, Without<NeighborSkyStar>)>,
    mut star_q: Query<
        (
            &mut Transform,
            &mut Visibility,
            &MeshMaterial3d<StandardMaterial>,
        ),
        With<NeighborSkyStar>,
    >,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if scenario_state.as_deref().is_some_and(|s| {
        matches!(
            s.current_preset,
            crate::simulation::scenarios::ScenarioPreset::BigBangCosmology
                | crate::simulation::scenarios::ScenarioPreset::FirstGalaxies
                | crate::simulation::scenarios::ScenarioPreset::DegenerateBlackHoleEra
        )
    }) {
        flare.star = None;
        if let Ok((_, mut vis, _)) = star_q.single_mut() {
            *vis = Visibility::Hidden;
        }
        return;
    }
    let (Some(state), Ok(cam)) = (neighborhood, camera_q.single()) else {
        return;
    };
    advance_flare(&mut flare, &state, time.delta_secs());

    let target = if let Some(i) = flare.star {
        flare_look(flare.secs).map(|look| (i, look))
    } else {
        pick_progenitor(&state).map(|(i, frac)| (i, precursor_look(frac)))
    };

    for (mut tf, mut vis, mat) in star_q.iter_mut() {
        let Some((idx, look)) = target else {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
            continue;
        };
        let Some(neighbor) = state.neighbors.get(idx) else {
            continue;
        };
        let dir = neighbor_sky_direction(&neighbor.name);
        tf.translation = cam.translation + dir * SKY_STAR_DISTANCE_AU;
        tf.scale = Vec3::splat(SKY_STAR_DISTANCE_AU * BASE_ANGULAR_RADIUS * look.size_mult);
        if *vis != Visibility::Visible {
            *vis = Visibility::Visible;
        }
        let c = sky_star_color(look.hotness) * (look.brightness * 4.0);
        let next_col = Color::linear_rgb(c.x, c.y, c.z);
        if let Some(m) = materials.get(&mat.0)
            && m.base_color != next_col
            && let Some(mut m_mut) = materials.get_mut(&mat.0)
        {
            m_mut.base_color = next_col;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_is_unit_and_deterministic() {
        let a = neighbor_sky_direction("Wolf-Rayet Progenitor");
        assert!((a.length() - 1.0).abs() < 1e-4);
        assert_eq!(a, neighbor_sky_direction("Wolf-Rayet Progenitor"));
        assert_ne!(a, neighbor_sky_direction("Cluster B2 Giant"));
    }

    #[test]
    fn precursor_swells_then_flare_peaks_and_fades() {
        assert!(precursor_look(0.99).brightness > precursor_look(0.5).brightness);
        let peak = flare_look(FLARE_RISE_SECS - 0.01).map_or(0.0, |l| l.brightness);
        let mid = flare_look(8.0).map_or(0.0, |l| l.brightness);
        let late = flare_look(40.0).map_or(0.0, |l| l.brightness);
        assert!(peak > mid && mid > late);
        assert!(flare_look(FLARE_TOTAL_SECS + 1.0).is_none());
    }
}
