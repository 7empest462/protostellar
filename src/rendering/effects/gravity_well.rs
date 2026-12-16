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
use crate::simulation::components::{BodyType, CelestialBody, Mass, SimPosition};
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

/// Computes the physical depth fraction of `extent_au` for the dominant attractor in view so
/// moons, planets, stars, stellar black holes, and supermassive black holes (like Sagittarius A*)
/// have dramatically distinct gravity-well depths (`Moon < Earth < Jupiter < Sun << Black Hole << Sgr A*`).
#[must_use]
pub fn dominant_mass_depth_scale(dominant_mass_solar: f64, is_black_hole: bool) -> f32 {
    let log_m = dominant_mass_solar.max(1e-10).log10() as f32;
    let base = (0.44 + log_m * 0.045).clamp(0.08, 0.92);
    if is_black_hole {
        (base * 1.85).clamp(0.75, 1.65)
    } else {
        base
    }
}

fn well_color(depth_norm: f32, is_black_hole: bool) -> Color {
    let t = depth_norm.clamp(0.0, 1.0);
    if is_black_hole {
        if t < 0.45 {
            let k = t / 0.45;
            Color::srgba(
                0.22 + 0.42 * k,
                0.18 + 0.12 * k,
                0.68 + 0.28 * k,
                0.32 + 0.36 * k,
            )
        } else {
            let k = (t - 0.45) / 0.55;
            Color::srgba(
                0.64 + 0.36 * k,
                0.30 - 0.14 * k + 0.50 * k * k,
                0.96 - 0.80 * k,
                0.68 + 0.30 * k,
            )
        }
    } else if t < 0.5 {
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
    bodies_q: Query<(&CelestialBody, &SimPosition, &Mass)>,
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
    let extent_au = (cam.radius * 1.45).clamp(5.0e-5, 2_500.0);
    let n = cfg.grid_resolution.clamp(12, 40);

    let mut attractors: Vec<(DVec3, f64)> = Vec::new();
    let mut dominant_mass = 0.0_f64;
    let mut dominant_is_bh = false;
    let mut dominant_bh_pos: Option<DVec3> = None;
    let mut best_local_influence = 0.0_f64;

    for (body, p, m) in &bodies_q {
        if m.0 <= 1e-12 || !m.0.is_finite() {
            continue;
        }
        attractors.push((p.0, m.0));
        let dist = (p.0 - center_au).length().max(f64::from(extent_au) * 0.05);
        let influence = m.0 / dist;
        if influence > best_local_influence {
            best_local_influence = influence;
            dominant_mass = m.0;
            let is_bh = matches!(body.body_type, BodyType::BlackHole | BodyType::QuasiStar);
            dominant_is_bh = is_bh;
            dominant_bh_pos = is_bh.then_some(p.0);
        }
    }
    if attractors.is_empty() {
        return;
    }

    let softening = f64::from(extent_au) * if dominant_is_bh { 0.028 } else { 0.055 };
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

    // Scale well depth physically by the dominant attractor's mass tier (so Sgr A* plunges far
    // deeper than the Sun, and planets/moons form shallower proportional wells).
    let phi_span = (max_abs_phi - min_abs_phi).max(1e-14);
    let depth_frac = dominant_mass_depth_scale(dominant_mass, dominant_is_bh);
    let max_visual_depth = extent_au * depth_frac * cfg.depth_scale.clamp(0.1, 4.0);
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
            // Black holes plunge with a steeper relativistic Schwarzschild throat; normal stars/planets
            // use smooth logarithmic compression so both small moons and stars stay readable.
            let norm_depth = if dominant_is_bh {
                rel.powf(0.55) as f32
            } else {
                ((1.0 + rel * 12.0).ln() / 13.0_f64.ln()) as f32
            };
            let dep = norm_depth * max_visual_depth;
            let mut sx = center_au.x + f64::from(dx);
            let mut sz = center_au.z + f64::from(dz);
            // Subtle Kerr frame-dragging twist around black holes near the throat.
            if let Some(bh_p) = dominant_bh_pos {
                let rx = sx - bh_p.x;
                let rz = sz - bh_p.z;
                let twist = f64::from(norm_depth * norm_depth) * 0.55;
                let (st, ct) = twist.sin_cos();
                sx = bh_p.x + rx * ct - rz * st;
                sz = bh_p.z + rx * st + rz * ct;
            }
            let world_pt =
                render_origin.to_render(DVec3::new(sx, center_au.y - f64::from(dep), sz));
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
                let col = well_color(f32::midpoint(d0, d1), dominant_is_bh);
                gizmos.line(p0, p1, col);
            }
            if iz < n
                && let Some(&(p2, d2)) = grid.get((iz + 1) * stride + ix)
            {
                let col = well_color(f32::midpoint(d0, d2), dominant_is_bh);
                gizmos.line(p0, p2, col);
            }
        }
    }
}
