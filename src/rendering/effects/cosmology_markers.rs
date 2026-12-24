//! Constant-screen-size "beacon" markers for the `BigBangCosmology` scenario.
//!
//! In that scenario stars and black holes are drawn at their true physical size
//! (AU / Schwarzschild radii) inside a box that spans hundreds of millions of light-years,
//! so they are far smaller than a pixel when viewed at web scale. This system draws a
//! camera-facing ring of fixed angular size around each body whose true mesh is too small
//! to see, and fades it out as you zoom in until the real object takes over.

use bevy::prelude::*;

use crate::rendering::camera::PanOrbitCamera;
use crate::simulation::components::{BodyType, CelestialBody};
use crate::simulation::scenarios::{ActiveScenarioState, ScenarioPreset};

/// Angular size of a beacon ring as a fraction of camera-to-body distance.
const MARKER_ANGULAR_RADIUS: f32 = 0.006;

fn marker_color(body_type: BodyType) -> Option<Color> {
    match body_type {
        BodyType::BlackHole => Some(Color::srgb(0.85, 0.35, 1.0)),
        BodyType::QuasiStar => Some(Color::srgb(1.0, 0.25, 0.20)),
        BodyType::PopulationIIIStar => Some(Color::srgb(0.55, 0.95, 1.0)),
        BodyType::MainSequenceStar => Some(Color::srgb(0.75, 0.85, 1.0)),
        _ => None,
    }
}

/// Draws fixed-screen-size rings around sub-pixel stars and black holes in the Big Bang scenario.
pub fn draw_cosmology_markers_system(
    mut gizmos: Gizmos,
    scenario: Option<Res<ActiveScenarioState>>,
    camera_q: Query<&Transform, (With<Camera3d>, With<PanOrbitCamera>)>,
    bodies: Query<(&Transform, &CelestialBody), Without<Camera3d>>,
) {
    if scenario.is_none_or(|s| s.current_preset != ScenarioPreset::BigBangCosmology) {
        return;
    }
    let Ok(cam_tf) = camera_q.single() else {
        return;
    };
    let cam_pos = cam_tf.translation;
    let cam_rot = cam_tf.rotation;

    for (tf, body) in &bodies {
        let Some(base) = marker_color(body.body_type) else {
            continue;
        };
        let dist = (tf.translation - cam_pos).length().max(1e-6);
        let ring_r = dist * MARKER_ANGULAR_RADIUS;
        let vis_r = tf.scale.x;
        // Fade out once the real mesh covers a meaningful part of the ring.
        let coverage = (vis_r / ring_r).clamp(0.0, 1.0);
        let alpha = (1.0 - coverage * 1.6).clamp(0.0, 1.0);
        if alpha < 0.02 {
            continue;
        }
        let rgba = base.to_srgba();
        let col = Color::srgba(rgba.red, rgba.green, rgba.blue, 0.85 * alpha);
        let core = Color::srgba(1.0, 1.0, 1.0, 0.9 * alpha);
        gizmos.circle(Isometry3d::new(tf.translation, cam_rot), ring_r, col);
        gizmos.circle(
            Isometry3d::new(tf.translation, cam_rot),
            ring_r * 0.28,
            core,
        );
    }
}
