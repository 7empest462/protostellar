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

/// Dedicated gizmo group for the Spacetime Gravity-Well Grid with `depth_bias = 0.0`
/// so planets properly occlude grid lines passing underneath/behind them.
#[derive(Default, Reflect, GizmoConfigGroup)]
pub struct GravityWellGizmoGroup;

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

fn sum_weighted_inv_distance(
    point_au: DVec3,
    attractors: &[(DVec3, f64)],
    min_softening: f64,
    softening_au: f64,
    min_mass: f64,
    weight_fn: impl Fn(f64) -> f64,
) -> f64 {
    let eps_sq = softening_au.max(min_softening).powi(2);
    let mut acc = 0.0_f64;
    for &(pos, mass) in attractors {
        if mass <= min_mass || !mass.is_finite() {
            continue;
        }
        let d_sq = (point_au - pos).length_squared() + eps_sq;
        acc += weight_fn(mass) / d_sq.sqrt();
    }
    acc
}

/// Evaluates the softened gravitational potential $\Phi(\vec{x})$ in $\text{AU}^2 / \text{yr}^2$
/// at `point_au` from a slice of `(position_au, mass_solar)` attractors.
#[must_use]
pub fn evaluate_gravitational_potential(
    point_au: DVec3,
    attractors: &[(DVec3, f64)],
    softening_au: f64,
) -> f64 {
    sum_weighted_inv_distance(point_au, attractors, 1e-4, softening_au, 0.0, |m| {
        -G_ASTRO * m
    })
}

/// Evaluates a perceptually compressed multi-body well field ($M^{0.22} / \sqrt{r^2 + \epsilon^2}$)
/// so terrestrial planets and moons form visible local dimples alongside stars and gas giants
/// while strictly preserving physical mass ordering (`Sun > Jupiter > Earth > Moon`).
#[must_use]
pub fn evaluate_visual_well_field(
    point_au: DVec3,
    attractors: &[(DVec3, f64)],
    softening_au: f64,
) -> f64 {
    sum_weighted_inv_distance(point_au, attractors, 1e-6, softening_au, 1e-12, |m| {
        m.powf(0.22)
    })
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

/// Configures [`GravityWellGizmoGroup`] with true 3D depth testing (`depth_bias = 0.0`)
/// so planets naturally sit *above* and occlude the spacetime grid underneath them.
pub fn configure_gravity_well_gizmos(mut config_store: ResMut<GizmoConfigStore>) {
    let (config, _) = config_store.config_mut::<GravityWellGizmoGroup>();
    config.depth_bias = 0.0;
    config.line.width = 1.25;
}

/// Renders the deformed spacetime gravity-well lattice around the camera focus when enabled.
pub fn draw_gravity_well_grid_system(
    mut gizmos: Gizmos<GravityWellGizmoGroup>,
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
    let extent_au = (cam.radius * 1.45).clamp(5.0e-5, 250.0);
    let n = cfg.grid_resolution.clamp(12, 40);
    let softening = f64::from(extent_au) * 0.055;

    let attractors: Vec<(DVec3, f64)> = bodies_q
        .iter()
        .filter(|(_, m)| m.0 > 1e-12)
        .map(|(p, m)| (p.0, m.0))
        .collect();
    if attractors.is_empty() {
        return;
    }

    let step = (extent_au * 2.0) / (n as f32);
    let stride = n + 1;
    let mut raw_phi = vec![0.0_f64; stride * stride];
    let mut min_abs_phi = f64::INFINITY;
    let mut max_abs_phi = 0.0_f64;

    for iz in 0..=n {
        let dz = -extent_au + (iz as f32) * step;
        for ix in 0..=n {
            let dx = -extent_au + (ix as f32) * step;
            let sample_au = DVec3::new(
                center_au.x + f64::from(dx),
                center_au.y,
                center_au.z + f64::from(dz),
            );
            let abs_phi = evaluate_visual_well_field(sample_au, &attractors, softening);
            min_abs_phi = min_abs_phi.min(abs_phi);
            max_abs_phi = max_abs_phi.max(abs_phi);
            if let Some(slot) = raw_phi.get_mut(iz * stride + ix) {
                *slot = abs_phi;
            }
        }
    }

    // Subtract the flat background potential of distant stars so local planets (Earth, Moon, Mars)
    // form crisp, proportional gravity wells at any zoom level.
    let phi_span = (max_abs_phi - min_abs_phi).max(1e-14);
    let max_visual_depth = extent_au * 0.42 * cfg.depth_scale.clamp(0.1, 4.0);
    let mut grid = vec![(Vec3::ZERO, 0.0_f32); stride * stride];

    for iz in 0..=n {
        let dz = -extent_au + (iz as f32) * step;
        for ix in 0..=n {
            let dx = -extent_au + (ix as f32) * step;
            let abs_phi = raw_phi
                .get(iz * stride + ix)
                .copied()
                .unwrap_or(min_abs_phi);
            let rel = ((abs_phi - min_abs_phi) / phi_span).clamp(0.0, 1.0);
            // Smooth logarithmic compression: keeps both small moons and giant stars clearly visible.
            let norm_depth = ((1.0 + rel * 12.0).ln() / 13.0_f64.ln()) as f32;
            let dep = norm_depth * max_visual_depth;
            let world_pt = render_origin.to_render(DVec3::new(
                center_au.x + f64::from(dx),
                center_au.y - f64::from(dep),
                center_au.z + f64::from(dz),
            ));
            if let Some(slot) = grid.get_mut(iz * stride + ix) {
                *slot = (world_pt, norm_depth);
            }
        }
    }

    for iz in 0..=n {
        for ix in 0..=n {
            let Some(&(p0, d0)) = grid.get(iz * stride + ix) else {
                continue;
            };
            if ix < n
                && let Some(&(p1, d1)) = grid.get(iz * stride + ix + 1)
            {
                let col = well_color(f32::midpoint(d0, d1));
                gizmos.line(p0, p1, col);
            }
            if iz < n
                && let Some(&(p2, d2)) = grid.get((iz + 1) * stride + ix)
            {
                let col = well_color(f32::midpoint(d0, d2));
                gizmos.line(p0, p2, col);
            }
        }
    }
}
