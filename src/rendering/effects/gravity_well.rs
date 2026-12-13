//! Spacetime Gravity-Well ("Rubber Sheet") 3D Wireframe Grid (Phase 1).
//!
//! Renders a deformable 3D gravitational-potential lattice beneath stars, planets, and black holes
//! using softened Newtonian potential $\Phi(\vec{x}) = -\sum G M_i / \sqrt{r^2 + \epsilon^2}$
//! with smooth logarithmic vertical compression so both terrestrial worlds and compact remnants
//! produce clear, readable spacetime wells.

use bevy::math::DVec3;
use bevy::prelude::*;

use crate::rendering::camera::PanOrbitCamera;
use crate::rendering::origin::RenderOrigin;
use crate::simulation::components::{CelestialBody, Mass, SimPosition};
use crate::utils::constants::G_ASTRO;

/// Toggleable configuration for the 3D Spacetime Gravity-Well wireframe overlay.
#[derive(Resource, Debug, Clone)]
pub struct GravityWellOverlayConfig {
    pub enabled: bool,
    /// Number of lattice divisions along each horizontal axis (`16..=40`).
    pub grid_resolution: usize,
    /// Visual vertical depth scale multiplier.
    pub depth_scale: f32,
}

impl Default for GravityWellOverlayConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            grid_resolution: 26,
            depth_scale: 1.0,
        }
    }
}

/// Evaluates the softened gravitational potential $\Phi(\vec{x})$ in $\text{AU}^2 / \text{yr}^2$
/// at `point_au` from a slice of `(position_au, mass_solar)` attractors.
#[must_use]
pub fn evaluate_gravitational_potential(
    point_au: DVec3,
    attractors: &[(DVec3, f64)],
    softening_au: f64,
) -> f64 {
    let eps_sq = softening_au.max(1e-4).powi(2);
    let mut phi = 0.0_f64;
    for &(pos, mass) in attractors {
        if mass <= 0.0 || !mass.is_finite() {
            continue;
        }
        let d_sq = (point_au - pos).length_squared() + eps_sq;
        phi -= G_ASTRO * mass / d_sq.sqrt();
    }
    phi
}

/// Maps gravitational potential $\Phi \le 0$ to a smooth downward visual offset (`>= 0`) in AU.
#[must_use]
pub fn potential_well_depression(phi: f64, extent_au: f32, depth_scale: f32) -> f32 {
    if !phi.is_finite() || phi >= 0.0 {
        return 0.0;
    }
    let mag = (-phi / G_ASTRO).max(0.0);
    let compressed = (1.0 + mag * 1.4).ln() as f32;
    (compressed * extent_au * 0.095 * depth_scale.clamp(0.1, 4.0)).min(extent_au * 0.65)
}

fn well_color(depth_norm: f32) -> Color {
    let t = depth_norm.clamp(0.0, 1.0);
    if t < 0.5 {
        let k = t * 2.0;
        Color::srgba(
            0.16 + 0.08 * k,
            0.22 + 0.52 * k,
            0.55 + 0.40 * k,
            0.28 + 0.32 * k,
        )
    } else {
        let k = (t - 0.5) * 2.0;
        Color::srgba(
            0.24 + 0.74 * k,
            0.74 - 0.24 * k,
            0.95 - 0.55 * k,
            0.60 + 0.30 * k,
        )
    }
}

/// Renders the deformed spacetime gravity-well lattice around the camera focus when enabled.
pub fn draw_gravity_well_grid_system(
    mut gizmos: Gizmos,
    cfg: Option<Res<GravityWellOverlayConfig>>,
    origin: Option<Res<RenderOrigin>>,
    camera_q: Query<&PanOrbitCamera>,
    bodies_q: Query<(&SimPosition, &Mass), With<CelestialBody>>,
) {
    let Some(cfg) = cfg else {
        return;
    };
    if !cfg.enabled {
        return;
    }
    let Some(cam) = camera_q.iter().next() else {
        return;
    };

    let render_origin = origin.as_deref().copied().unwrap_or_default();
    let center_au = cam.focus_au;
    let extent_au = (cam.radius * 1.15).clamp(0.15, 250.0);
    let n = cfg.grid_resolution.clamp(12, 40);
    let softening = f64::from(extent_au) * 0.045;

    let attractors: Vec<(DVec3, f64)> = bodies_q
        .iter()
        .filter(|(_, m)| m.0 > 1e-9)
        .map(|(p, m)| (p.0, m.0))
        .collect();
    if attractors.is_empty() {
        return;
    }

    let step = (extent_au * 2.0) / (n as f32);
    let mut grid = vec![(Vec3::ZERO, 0.0_f32); (n + 1) * (n + 1)];
    let mut max_dep = 0.001_f32;

    for iz in 0..=n {
        let dz = -extent_au + (iz as f32) * step;
        for ix in 0..=n {
            let dx = -extent_au + (ix as f32) * step;
            let sample_au = DVec3::new(
                center_au.x + f64::from(dx),
                center_au.y,
                center_au.z + f64::from(dz),
            );
            let phi = evaluate_gravitational_potential(sample_au, &attractors, softening);
            let dep = potential_well_depression(phi, extent_au, cfg.depth_scale);
            max_dep = max_dep.max(dep);
            let world_pt = render_origin.to_render(DVec3::new(
                sample_au.x,
                sample_au.y - f64::from(dep),
                sample_au.z,
            ));
            if let Some(slot) = grid.get_mut(iz * (n + 1) + ix) {
                *slot = (world_pt, dep);
            }
        }
    }

    let stride = n + 1;
    for iz in 0..=n {
        for ix in 0..=n {
            let Some(&(p0, d0)) = grid.get(iz * stride + ix) else {
                continue;
            };
            if ix < n
                && let Some(&(p1, d1)) = grid.get(iz * stride + ix + 1)
            {
                let col = well_color((f32::midpoint(d0, d1) / max_dep).clamp(0.0, 1.0));
                gizmos.line(p0, p1, col);
            }
            if iz < n
                && let Some(&(p2, d2)) = grid.get((iz + 1) * stride + ix)
            {
                let col = well_color((f32::midpoint(d0, d2) / max_dep).clamp(0.0, 1.0));
                gizmos.line(p0, p2, col);
            }
        }
    }
}
