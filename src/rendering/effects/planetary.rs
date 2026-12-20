use bevy::prelude::*;

use super::orbits::{draw_occluded_circle, draw_segmented_ring_arcs, sphere_occlusion_fade};
use crate::simulation::components::*;
use crate::simulation::resources::*;

#[allow(
    clippy::too_many_arguments,
    reason = "Atmospheric escape tail rendering requires physical parameters"
)]
pub fn draw_cometary_escape_tails(
    gizmos: &mut Gizmos,
    body_vec: Vec3,
    star_vec: Vec3,
    vel: &SimVelocity,
    opt_tail: Option<&AtmosphericEscapeTail>,
    visual_radius: f32,
    elapsed: f32,
) {
    if let Some(tail) = opt_tail
        && tail.is_active
        && tail.tail_length_au > 0.05
    {
        let star_to_body = (body_vec - star_vec).normalize_or_zero();
        if star_to_body != Vec3::ZERO {
            let v_orb = Vec3::new(vel.x as f32, vel.y as f32, vel.z as f32);
            let tail_axis = (star_to_body - v_orb * 0.035).normalize();
            let tail_len = tail.tail_length_au;
            let base_r = (visual_radius * 1.15).max(0.0003);

            let n_spine = 16;
            let ds = tail_len / (n_spine as f32);
            for s_idx in 0..n_spine {
                let s1 = (s_idx as f32) * ds;
                let s2 = ((s_idx + 1) as f32) * ds;
                let t_frac = (s_idx as f32) / (n_spine as f32);
                let a_spine = (1.0 - t_frac).powi(2) * 0.90;
                let p1 = body_vec + tail_axis * s1;
                let p2 = body_vec + tail_axis * s2;
                let spine_col = Color::srgba(
                    tail.ion_color.to_srgba().red,
                    tail.ion_color.to_srgba().green,
                    tail.ion_color.to_srgba().blue,
                    a_spine,
                );
                gizmos.line(p1, p2, spine_col);
            }

            let ortho1 = if tail_axis.y.abs() < 0.95 {
                tail_axis.cross(Vec3::Y).normalize()
            } else {
                tail_axis.cross(Vec3::Z).normalize()
            };
            let ortho2 = tail_axis.cross(ortho1).normalize();

            for rib_i in 0..4 {
                let rib_ang = (rib_i as f32) * (std::f32::consts::PI * 0.5);
                let rib_dir = ortho1 * rib_ang.cos() + ortho2 * rib_ang.sin();

                for s_idx in 0..n_spine {
                    let frac1 = (s_idx as f32) / (n_spine as f32);
                    let frac2 = ((s_idx + 1) as f32) / (n_spine as f32);
                    let s1 = frac1 * tail_len;
                    let s2 = frac2 * tail_len;
                    let w1 = base_r + frac1.sqrt() * (base_r * 2.5 + 0.12 * tail_len.sqrt());
                    let w2 = base_r + frac2.sqrt() * (base_r * 2.5 + 0.12 * tail_len.sqrt());

                    let p1 = body_vec + tail_axis * s1 + rib_dir * w1;
                    let p2 = body_vec + tail_axis * s2 + rib_dir * w2;
                    let a_sheath = (1.0 - frac1) * 0.45;
                    let sheath_col = Color::srgba(
                        tail.ion_color.to_srgba().red,
                        tail.ion_color.to_srgba().green,
                        tail.ion_color.to_srgba().blue,
                        a_sheath,
                    );
                    gizmos.line(p1, p2, sheath_col);
                }
            }

            for pulse_i in 0..3 {
                let pulse_phase = ((elapsed * 2.0 + (pulse_i as f32 * 1.33)) % 4.0) / 4.0;
                let pulse_s = pulse_phase * tail_len;
                let knot_pos = body_vec + tail_axis * pulse_s;
                let knot_a = (1.0 - pulse_phase) * 0.8;
                gizmos.sphere(
                    Isometry3d::from_translation(knot_pos),
                    base_r * (0.6 + 0.4 * pulse_phase),
                    Color::srgba(
                        tail.ion_color.to_srgba().red,
                        tail.ion_color.to_srgba().green,
                        tail.ion_color.to_srgba().blue,
                        knot_a,
                    ),
                );
            }
        }
    }
}

pub fn draw_planetary_magnetospheres(
    gizmos: &mut Gizmos,
    body_vec: Vec3,
    star_vec: Vec3,
    visual_radius: f32,
    diff: &InternalDifferentiation,
    opt_spin: Option<&SpinState>,
    cam_pos: Option<Vec3>,
) {
    if diff.magnetic_field_gauss < 0.15 {
        return;
    }
    let spin_axis = opt_spin
        .and_then(|s| {
            let v = s.spin_vector.as_vec3();
            (v.length_squared() > 1e-6).then(|| v.normalize())
        })
        .unwrap_or_else(|| {
            let tilt_rad = opt_spin
                .map_or(23.5_f32, |s| s.axial_tilt_degrees as f32)
                .to_radians();
            Vec3::new(tilt_rad.sin(), tilt_rad.cos(), 0.0)
        });
    let tilt_rot = Quat::from_rotation_arc(Vec3::Y, spin_axis);
    let b_strength = (diff.magnetic_field_gauss as f32).min(3.0);
    let shield_r = (visual_radius * (3.8 + b_strength * 1.8)).max(0.0012);
    let field_alpha = 0.28 * (b_strength / 3.0);

    let planes = 6usize;
    let steps = 40usize;
    for plane in 0..planes {
        let quad_rot =
            Quat::from_rotation_y((plane as f32) * (std::f32::consts::TAU / planes as f32));
        let mut prev_pt: Option<Vec3> = None;
        for step in 0..=steps {
            let theta = (step as f32 / steps as f32) * std::f32::consts::PI;
            let (sin_th, cos_th) = theta.sin_cos();
            let r = shield_r * sin_th * sin_th;
            let local_pt = quad_rot * Vec3::new(r * sin_th, r * cos_th, 0.0);
            let world_pt = body_vec + tilt_rot * local_pt;

            if let Some(prev) = prev_pt {
                let mid = prev.midpoint(world_pt);
                let occ = sphere_occlusion_fade(mid, cam_pos, body_vec, visual_radius);
                let polar_taper = (0.35 + 0.65 * sin_th).min(1.0);
                let a = field_alpha * polar_taper * occ;
                if a > 0.015 {
                    gizmos.line(prev, world_pt, Color::srgba(0.28, 0.78, 1.0, a));
                }
            }
            prev_pt = Some(world_pt);
        }
    }

    // Smooth parabolic sunward magnetopause bow-shock curve instead of a 2-segment V chevron
    let to_sun = (star_vec - body_vec).normalize_or_zero();
    if to_sun == Vec3::ZERO {
        return;
    }
    let up_ref = if to_sun.y.abs() < 0.9 {
        Vec3::Y
    } else {
        Vec3::X
    };
    let tangent = to_sun.cross(up_ref).normalize_or_zero();
    let bow_steps = 36usize;
    let mut prev_bow: Option<Vec3> = None;
    for s in 0..=bow_steps {
        let u = (s as f32 / bow_steps as f32) * 2.0 - 1.0; // -1..+1 along flank
        let sun_offset = shield_r * (1.26 - 0.65 * u * u);
        let lat_offset = shield_r * 1.22 * u;
        let pt = body_vec + to_sun * sun_offset + tangent * lat_offset;
        if let Some(prev) = prev_bow {
            let mid = prev.midpoint(pt);
            let occ = sphere_occlusion_fade(mid, cam_pos, body_vec, visual_radius);
            let flank_fade = (1.0 - u.abs().powf(2.2)) * 0.48 * occ;
            if flank_fade > 0.015 {
                gizmos.line(prev, pt, Color::srgba(1.0, 0.85, 0.35, flank_fade));
            }
        }
        prev_bow = Some(pt);
    }
}

pub fn draw_diagnostic_overlays(
    gizmos: &mut Gizmos,
    body_vec: Vec3,
    star_vec: Vec3,
    r_orbit: f32,
    mass: &Mass,
    comp: &Composition,
    body: &CelestialBody,
    star_mass_val: f64,
    overlay_mode: DiagnosticOverlayMode,
    cam_pos: Option<Vec3>,
    star_vis_r: f32,
) {
    match overlay_mode {
        DiagnosticOverlayMode::SpectralComposition => {
            let dominant_color = if comp.metal_frac > 0.4 {
                Color::srgba(1.0, 0.8, 0.2, 0.52)
            } else if comp.ice_frac > 0.4 {
                Color::srgba(0.2, 0.85, 1.0, 0.52)
            } else if comp.gas_frac > 0.4 {
                Color::srgba(0.9, 0.5, 0.1, 0.52)
            } else {
                Color::srgba(0.8, 0.4, 0.2, 0.52)
            };

            gizmos
                .circle(
                    Isometry3d::new(body_vec, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                    0.25,
                    dominant_color,
                )
                .resolution(64);
        }
        DiagnosticOverlayMode::HillSpheresAndGaps => {
            let is_planet = matches!(
                body.body_type,
                BodyType::Protoplanet
                    | BodyType::TerrestrialPlanet
                    | BodyType::SuperEarth
                    | BodyType::GasGiant
                    | BodyType::IceGiant
            );
            if is_planet {
                let hill_r =
                    (r_orbit * ((mass.0 / (3.0 * star_mass_val)).cbrt() as f32)).clamp(0.08, 2.5);

                gizmos
                    .sphere(
                        Isometry3d::from_translation(body_vec),
                        hill_r,
                        Color::srgba(0.2, 0.9, 0.4, 0.22),
                    )
                    .resolution(48);

                let ring_rot = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
                draw_occluded_circle(
                    gizmos,
                    star_vec,
                    ring_rot,
                    (r_orbit - hill_r).max(0.1),
                    Color::srgba(0.4, 0.8, 0.9, 0.26),
                    128,
                    cam_pos,
                    (Some((star_vec, star_vis_r)), None),
                );
                draw_occluded_circle(
                    gizmos,
                    star_vec,
                    ring_rot,
                    r_orbit + hill_r,
                    Color::srgba(0.4, 0.8, 0.9, 0.26),
                    128,
                    cam_pos,
                    (Some((star_vec, star_vis_r)), None),
                );
            }
        }
        DiagnosticOverlayMode::Realistic
        | DiagnosticOverlayMode::Hidden
        | DiagnosticOverlayMode::InternalCutaway
        | DiagnosticOverlayMode::MagneticFields
        | DiagnosticOverlayMode::DarkMatterHalos => {}
    }
}

pub fn draw_body_selection_and_beacons(
    gizmos: &mut Gizmos,
    body_vec: Vec3,
    body: &CelestialBody,
    visual_r: f32,
    cam_pos: Option<Vec3>,
) {
    let is_star = body.body_type.is_star_or_remnant();
    let safe_vis_r = visual_r.max(1e-9);

    let cam_dist = cam_pos.map_or(12.0, |cp| cp.distance(body_vec)).max(1e-8);
    // Smoothly fade selection reticle & beacon when zoomed right up to a planet's surface
    // so rings and markers do not clutter a close planetary inspection view.
    let close_fade = ((cam_dist / safe_vis_r - 2.3) / 5.5).clamp(0.0, 1.0);
    if close_fade < 0.02 {
        return;
    }

    let reticle_r = (safe_vis_r * 1.42).max(cam_dist * 0.034);
    let beacon_base_y = safe_vis_r * 1.32;
    let beacon_h = (safe_vis_r * 2.55).max(cam_dist * 0.072);
    let tick_inner = reticle_r * 0.92;
    let tick_outer = reticle_r * 1.24;

    let base_rgb = if is_star {
        Srgba::new(1.0, 0.86, 0.28, 0.82 * close_fade)
    } else {
        Srgba::new(0.24, 0.94, 1.0, 0.78 * close_fade)
    };
    let reticle_color = Color::from(base_rgb);
    let subtle_color = Color::srgba(
        base_rgb.red,
        base_rgb.green,
        base_rgb.blue,
        0.22 * close_fade,
    );
    let ring_rot = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);

    // Sleek segmented 4-quadrant bracket ring + fine outer concentric hairline
    draw_segmented_ring_arcs(
        gizmos,
        body_vec,
        ring_rot,
        reticle_r,
        reticle_color,
        1.05,
        16,
    );
    gizmos
        .circle(
            Isometry3d::new(body_vec, ring_rot),
            reticle_r * 1.24,
            subtle_color,
        )
        .resolution(96);

    for axis in [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z] {
        gizmos.line(
            body_vec + axis * tick_inner,
            body_vec + axis * tick_outer,
            reticle_color,
        );
    }

    if beacon_h > beacon_base_y {
        // Subtle graduated telemetry pin capped by an open hairline ring instead of a solid ball
        let stem_base = body_vec + Vec3::Y * beacon_base_y;
        let stem_top = body_vec + Vec3::Y * beacon_h;
        let stem_steps = 8usize;
        for s in 0..stem_steps {
            let t0 = s as f32 / stem_steps as f32;
            let t1 = (s + 1) as f32 / stem_steps as f32;
            let a = (0.14 + 0.56 * t0) * close_fade;
            gizmos.line(
                stem_base.lerp(stem_top, t0),
                stem_base.lerp(stem_top, t1),
                Color::srgba(base_rgb.red, base_rgb.green, base_rgb.blue, a),
            );
        }
        let tip_r = (safe_vis_r * 0.16).max(cam_dist * 0.0055);
        gizmos
            .circle(Isometry3d::new(stem_top, ring_rot), tip_r, reticle_color)
            .resolution(32);
    }
}

/// Draws a high-tech sci-fi holographic targeting reticle around a hovered celestial body,
/// complete with 4 billboarded corner brackets facing the camera and segmented inner arc rings.
pub fn draw_hover_targeting_reticle(
    gizmos: &mut Gizmos,
    body_vec: Vec3,
    body: &CelestialBody,
    visual_r: f32,
    cam_tf: Option<&Transform>,
    elapsed: f32,
) {
    let is_star = body.body_type.is_star_or_remnant();
    let safe_vis_r = visual_r.max(0.00005);

    let cam_pos = cam_tf.map(|t| t.translation);
    let cam_dist = cam_pos.map_or(12.0, |cp| cp.distance(body_vec)).max(0.0002);

    let box_half = (safe_vis_r * 1.55).max(cam_dist * 0.040);
    let corner_len = box_half * 0.34;
    let pulse = (elapsed * 6.0).sin().mul_add(0.15, 0.85);

    let reticle_color = if is_star {
        Color::srgba(1.0, 0.88, 0.25, 0.88 * pulse)
    } else {
        Color::srgba(0.20, 0.95, 1.0, 0.84 * pulse)
    };

    let base_srgba = reticle_color.to_srgba();
    let ring_color = Color::srgba(
        base_srgba.red,
        base_srgba.green,
        base_srgba.blue,
        0.34 * pulse,
    );

    let cam_rot = cam_tf.map_or(Quat::IDENTITY, |t| t.rotation);
    let right = cam_rot * Vec3::X;
    let up = cam_rot * Vec3::Y;

    // Segmented inner rotating lock arcs + smooth hairline ring
    let spin_rot = cam_rot * Quat::from_rotation_z(elapsed * 0.45);
    draw_segmented_ring_arcs(
        gizmos,
        body_vec,
        spin_rot,
        box_half * 0.88,
        reticle_color.with_alpha(0.55 * pulse),
        0.92,
        14,
    );
    gizmos
        .circle(
            Isometry3d::new(body_vec, cam_rot),
            box_half * 0.72,
            ring_color,
        )
        .resolution(64);

    // Four corner brackets pointing inward toward the body
    for (sx, sy) in [(1.0_f32, 1.0_f32), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
        let corner = body_vec + right * (box_half * sx) + up * (box_half * sy);
        gizmos.line(corner, corner - right * (corner_len * sx), reticle_color);
        gizmos.line(corner, corner - up * (corner_len * sy), reticle_color);
    }
}

/// Internal strata radii and visual colors for 3D cutaway rendering.
#[derive(Debug, Clone, Copy)]
pub struct CutawayStrata {
    pub inner_core_r: f32,
    pub core_r: f32,
    pub mantle_r: f32,
    pub crust_r: f32,
    pub has_theia_llsvp: bool,
    pub inner_core_col: Color,
    pub outer_core_col: Color,
    pub mantle_col: Color,
    pub crust_col: Color,
}

pub fn resolve_cutaway_strata(
    body: &CelestialBody,
    rad_val: f64,
    opt_diff: Option<&InternalDifferentiation>,
    config: &SimulationConfig,
) -> CutawayStrata {
    let visual_r = config.calc_visual_radius_for_type(rad_val, body.body_type);
    resolve_cutaway_strata_with_visual_radius(body, rad_val, visual_r, opt_diff)
}

fn is_undifferentiated_body(
    body: &CelestialBody,
    opt_diff: Option<&InternalDifferentiation>,
) -> bool {
    if let Some(d) = opt_diff {
        !d.is_differentiated || d.core_radius_au <= 1e-10
    } else {
        matches!(
            body.body_type,
            BodyType::Asteroid | BodyType::Comet | BodyType::Planetesimal
        )
    }
}

pub fn resolve_cutaway_strata_with_visual_radius(
    body: &CelestialBody,
    rad_val: f64,
    visual_r: f32,
    opt_diff: Option<&InternalDifferentiation>,
) -> CutawayStrata {
    if body.body_type.is_star_or_remnant() {
        CutawayStrata {
            inner_core_r: visual_r * 0.12,
            core_r: visual_r * 0.28,
            mantle_r: visual_r * 0.72,
            crust_r: visual_r,
            has_theia_llsvp: false,
            inner_core_col: Color::srgba(1.0, 1.0, 0.95, 0.98),
            outer_core_col: Color::srgba(1.0, 0.75, 0.20, 0.88),
            mantle_col: Color::srgba(1.0, 0.45, 0.08, 0.80),
            crust_col: Color::srgba(0.95, 0.25, 0.05, 0.85),
        }
    } else if body.body_type == BodyType::GasGiant {
        CutawayStrata {
            inner_core_r: visual_r * 0.08,
            core_r: visual_r * 0.20,
            mantle_r: visual_r * 0.76,
            crust_r: visual_r,
            has_theia_llsvp: false,
            inner_core_col: Color::srgba(0.85, 0.75, 0.35, 0.95),
            outer_core_col: Color::srgba(0.35, 0.75, 1.0, 0.90),
            mantle_col: Color::srgba(0.20, 0.55, 0.85, 0.82),
            crust_col: Color::srgba(0.95, 0.65, 0.25, 0.85),
        }
    } else if body.body_type == BodyType::IceGiant {
        CutawayStrata {
            inner_core_r: visual_r * 0.09,
            core_r: visual_r * 0.22,
            mantle_r: visual_r * 0.80,
            crust_r: visual_r,
            has_theia_llsvp: false,
            inner_core_col: Color::srgba(0.70, 0.60, 0.35, 0.95),
            outer_core_col: Color::srgba(0.15, 0.88, 0.95, 0.90),
            mantle_col: Color::srgba(0.12, 0.70, 0.85, 0.82),
            crust_col: Color::srgba(0.35, 0.65, 1.0, 0.85),
        }
    } else if is_undifferentiated_body(body, opt_diff) {
        CutawayStrata {
            inner_core_r: 0.0,
            core_r: 0.0,
            mantle_r: visual_r * 0.90,
            crust_r: visual_r,
            has_theia_llsvp: false,
            inner_core_col: Color::srgba(0.45, 0.42, 0.38, 0.0),
            outer_core_col: Color::srgba(0.45, 0.42, 0.38, 0.0),
            mantle_col: Color::srgba(0.54, 0.48, 0.42, 0.85),
            crust_col: Color::srgba(0.38, 0.72, 0.88, 0.85),
        }
    } else {
        let (core_r, mantle_r, has_theia_llsvp) =
            opt_diff.map_or((visual_r * 0.55, visual_r * 0.95, false), |d| {
                let c = if rad_val > 1e-6 {
                    visual_r * (d.core_radius_au / rad_val).clamp(0.15, 0.75) as f32
                } else {
                    visual_r * 0.55
                };
                let m = if rad_val > 1e-6 {
                    visual_r * (d.mantle_radius_au / rad_val).clamp(0.70, 0.98) as f32
                } else {
                    visual_r * 0.95
                };
                (c, m, d.has_theia_llsvp)
            });

        CutawayStrata {
            inner_core_r: core_r * 0.38,
            core_r,
            mantle_r,
            crust_r: visual_r,
            has_theia_llsvp,
            inner_core_col: Color::srgba(1.0, 0.94, 0.55, 0.95),
            outer_core_col: Color::srgba(1.0, 0.52, 0.10, 0.88),
            mantle_col: Color::srgba(0.85, 0.30, 0.12, 0.80),
            crust_col: Color::srgba(0.35, 0.85, 1.0, 0.85),
        }
    }
}

fn draw_cutaway_planar_faces(
    gizmos: &mut Gizmos,
    body_vec: Vec3,
    s_axis: Vec3,
    s_tangent_x: Vec3,
    s_tangent_z: Vec3,
    strata: &CutawayStrata,
) {
    let steps = 18;
    for &dir in &[s_tangent_x, s_tangent_z] {
        // Spokes along primary axes
        gizmos.line(body_vec, body_vec + dir * strata.crust_r, strata.crust_col);
        gizmos.line(
            body_vec,
            body_vec + s_axis * strata.crust_r,
            strata.crust_col,
        );
        gizmos.line(
            body_vec,
            body_vec - s_axis * strata.crust_r,
            strata.crust_col,
        );

        // Concentric strata boundary arcs from -Y to +Y pole
        for i in 0..steps {
            let theta1 =
                -std::f32::consts::FRAC_PI_2 + (i as f32 / steps as f32) * std::f32::consts::PI;
            let theta2 = -std::f32::consts::FRAC_PI_2
                + ((i + 1) as f32 / steps as f32) * std::f32::consts::PI;

            // Inner Core Arc
            if strata.inner_core_r > 1e-5 {
                let p1_ic = body_vec
                    + dir * (strata.inner_core_r * theta1.cos())
                    + s_axis * (strata.inner_core_r * theta1.sin());
                let p2_ic = body_vec
                    + dir * (strata.inner_core_r * theta2.cos())
                    + s_axis * (strata.inner_core_r * theta2.sin());
                gizmos.line(p1_ic, p2_ic, strata.inner_core_col);
            }

            // Outer Core Arc
            if strata.core_r > 1e-5 {
                let p1_oc = body_vec
                    + dir * (strata.core_r * theta1.cos())
                    + s_axis * (strata.core_r * theta1.sin());
                let p2_oc = body_vec
                    + dir * (strata.core_r * theta2.cos())
                    + s_axis * (strata.core_r * theta2.sin());
                gizmos.line(p1_oc, p2_oc, strata.outer_core_col);
            }

            // Mantle Arc
            let p1_m = body_vec
                + dir * (strata.mantle_r * theta1.cos())
                + s_axis * (strata.mantle_r * theta1.sin());
            let p2_m = body_vec
                + dir * (strata.mantle_r * theta2.cos())
                + s_axis * (strata.mantle_r * theta2.sin());
            gizmos.line(p1_m, p2_m, strata.mantle_col);

            // Crust Arc
            let p1_c = body_vec
                + dir * (strata.crust_r * theta1.cos())
                + s_axis * (strata.crust_r * theta1.sin());
            let p2_c = body_vec
                + dir * (strata.crust_r * theta2.cos())
                + s_axis * (strata.crust_r * theta2.sin());
            gizmos.line(p1_c, p2_c, strata.crust_col);
        }
    }
}

fn draw_cutaway_spheres_and_plumes(
    gizmos: &mut Gizmos,
    body_vec: Vec3,
    s_tangent_x: Vec3,
    strata: &CutawayStrata,
    elapsed: f32,
) {
    let core_pulse = (elapsed * 3.0).sin().mul_add(0.08, 0.92);
    let pulsed_inner_col = Color::srgba(
        strata.inner_core_col.to_srgba().red,
        strata.inner_core_col.to_srgba().green,
        strata.inner_core_col.to_srgba().blue,
        0.95 * core_pulse,
    );

    // 1. Incandescent 3D Solid Inner Core Sphere
    if strata.inner_core_r > 1e-5 {
        gizmos.sphere(
            Isometry3d::from_translation(body_vec),
            strata.inner_core_r,
            pulsed_inner_col,
        );
    }

    // 2. Liquid Outer Core Concentric Rings
    if strata.core_r > 1e-5 {
        gizmos.circle(
            Isometry3d::new(body_vec, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            strata.core_r,
            strata.outer_core_col,
        );
    }

    // 3. Mantle Boundary Circle
    gizmos.circle(
        Isometry3d::new(body_vec, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
        strata.mantle_r,
        strata.mantle_col,
    );

    // 4. Sunken Theia LLSVP Thermochemical Plumes
    if strata.has_theia_llsvp && strata.core_r > 1e-5 {
        let blob_r = (strata.core_r * 0.22).clamp(0.002, 0.8);
        let blob_1 = body_vec + s_tangent_x * (strata.core_r * 1.04);
        let blob_2 = body_vec - s_tangent_x * (strata.core_r * 1.04);
        let blob_col = Color::srgba(0.85, 0.15, 0.85, 0.92);

        gizmos.sphere(Isometry3d::from_translation(blob_1), blob_r, blob_col);
        gizmos.sphere(Isometry3d::from_translation(blob_2), blob_r, blob_col);

        // Plume upwelling thermal conduits
        gizmos.line(blob_1, blob_1 + Vec3::Y * (blob_r * 1.8), blob_col);
        gizmos.line(blob_2, blob_2 + Vec3::Y * (blob_r * 1.8), blob_col);
    }
}

fn draw_cutaway_callout_leaders(
    gizmos: &mut Gizmos,
    body_vec: Vec3,
    s_tangent_x: Vec3,
    s_tangent_z: Vec3,
    strata: &CutawayStrata,
    cam_tf: Option<&Transform>,
) {
    let cam_rot = cam_tf.map_or(Quat::IDENTITY, |t| t.rotation);
    let right = cam_rot * Vec3::X;
    let up = cam_rot * Vec3::Y;
    let dot_r = (strata.crust_r * 0.035).max(0.001);

    // Diagonal anchor direction into space in screen plane
    let diag_up_right = (right * 0.85 + up * 0.55).normalize();
    let diag_up_left = (-right * 0.85 + up * 0.55).normalize();
    let diag_down_right = (right * 0.85 - up * 0.55).normalize();
    let diag_down_left = (-right * 0.85 - up * 0.55).normalize();

    let offset_scale = strata.crust_r * 1.35;

    // 1. Inner Core Callout
    if strata.inner_core_r > 1e-5 {
        let anchor_ic = body_vec + diag_down_left * (offset_scale * 0.85);
        gizmos.line(body_vec, anchor_ic, strata.inner_core_col);
        gizmos.circle(
            Isometry3d::new(anchor_ic, cam_rot),
            dot_r,
            strata.inner_core_col,
        );
    }

    // 2. Outer Core Callout
    if strata.core_r > 1e-5 {
        let pt_oc = body_vec + s_tangent_x * strata.core_r;
        let anchor_oc = body_vec + diag_down_right * (offset_scale * 1.05);
        gizmos.line(pt_oc, anchor_oc, strata.outer_core_col);
        gizmos.circle(
            Isometry3d::new(anchor_oc, cam_rot),
            dot_r,
            strata.outer_core_col,
        );
    }

    // 3. Mantle Callout
    let pt_m = body_vec + (s_tangent_x * 0.707 + s_tangent_z * 0.707) * strata.mantle_r;
    let anchor_m = body_vec + diag_up_right * (offset_scale * 1.25);
    gizmos.line(pt_m, anchor_m, strata.mantle_col);
    gizmos.circle(Isometry3d::new(anchor_m, cam_rot), dot_r, strata.mantle_col);

    // 4. Crust Callout
    let pt_c = body_vec + s_tangent_z * strata.crust_r;
    let anchor_c = body_vec + diag_up_left * (offset_scale * 1.35);
    gizmos.line(pt_c, anchor_c, strata.crust_col);
    gizmos.circle(Isometry3d::new(anchor_c, cam_rot), dot_r, strata.crust_col);

    // 5. Theia LLSVP Callout
    if strata.has_theia_llsvp && strata.core_r > 1e-5 {
        let pt_blob = body_vec + s_tangent_x * (strata.core_r * 1.04);
        let anchor_blob = body_vec + (right * 1.15) * offset_scale;
        let blob_col = Color::srgba(0.85, 0.15, 0.85, 0.95);
        gizmos.line(pt_blob, anchor_blob, blob_col);
        gizmos.circle(Isometry3d::new(anchor_blob, cam_rot), dot_r, blob_col);
    }
}

/// Renders a full 3D internal planetary / stellar cross-section cutaway view.
/// Shows solid inner core, liquid outer core geodynamo, mantle convection strata,
/// sunken Theia LLSVP piles, thin lithospheric crust, and holographic callout leaders.
#[allow(
    clippy::too_many_arguments,
    reason = "3D internal cutaway rendering requires body differentiation, composition, spin, and camera parameters"
)]
pub fn draw_internal_planetary_cutaway(
    gizmos: &mut Gizmos,
    body_vec: Vec3,
    body: &CelestialBody,
    opt_rad: Option<&Radius>,
    visual_r: f32,
    opt_diff: Option<&InternalDifferentiation>,
    opt_spin: Option<&SpinState>,
    cam_tf: Option<&Transform>,
    elapsed: f32,
) {
    let rad_val = opt_rad.map_or(0.005, |r| r.0);
    let strata = resolve_cutaway_strata_with_visual_radius(body, rad_val, visual_r, opt_diff);

    // Compute 3D spin-aligned orthonormal basis
    let s_axis = if let Some(spin) = opt_spin {
        if spin.spin_vector.length_squared() > 1e-12 {
            let n = spin.spin_vector.normalize();
            Vec3::new(n.x as f32, n.y as f32, n.z as f32)
        } else {
            let tilt = (spin.axial_tilt_degrees as f32).to_radians();
            Vec3::new(tilt.sin(), tilt.cos(), 0.0)
        }
    } else {
        Vec3::Y
    };

    let s_ref = if s_axis.z.abs() > 0.95 {
        Vec3::X
    } else {
        Vec3::Z
    };
    let s_tangent_x = s_axis.cross(s_ref).normalize();
    let s_tangent_z = s_tangent_x.cross(s_axis).normalize();

    draw_cutaway_planar_faces(gizmos, body_vec, s_axis, s_tangent_x, s_tangent_z, &strata);
    draw_cutaway_spheres_and_plumes(gizmos, body_vec, s_tangent_x, &strata, elapsed);
    draw_cutaway_callout_leaders(gizmos, body_vec, s_tangent_x, s_tangent_z, &strata, cam_tf);
}

/// Renders a SpaceEngine / Universe Sandbox style optical starlight point-spread glint
/// (billboarded concentric Airy disk + tapered diffraction cross) when a luminous star
/// or sunlit planet/moon is unresolved at large viewing distances.
#[allow(
    clippy::too_many_arguments,
    reason = "Optical point-spread glint rendering requires camera basis and body parameters"
)]
pub fn draw_distant_optical_glint(
    gizmos: &mut Gizmos,
    body_vec: Vec3,
    cam_pos: Vec3,
    cam_up: Vec3,
    cam_right: Vec3,
    visual_radius: f32,
    body_color: Color,
    body_type: BodyType,
) {
    if !crate::rendering::bodies::palettes::is_optically_luminous_or_reflective_glint_body(
        body_type, false,
    ) {
        return;
    }
    if !visual_radius.is_finite() || visual_radius <= 0.0 {
        return;
    }

    let to_cam_raw = cam_pos - body_vec;
    let cam_dist = to_cam_raw.length();
    if !cam_dist.is_finite() || cam_dist <= 1e-7 {
        return;
    }

    let angular_size = visual_radius / cam_dist;
    if angular_size >= 0.010 {
        return;
    }

    let rgba = body_color.to_srgba();
    let weight = rgba.alpha.clamp(0.0, 1.4);
    if weight <= 0.01 {
        return;
    }

    let glint_visibility = ((0.010 - angular_size) / 0.007).clamp(0.0, 1.0);
    let smooth_vis = glint_visibility * glint_visibility * (3.0 - 2.0 * glint_visibility);
    let alpha = (smooth_vis * 0.86 * weight).clamp(0.0, 0.98);
    if alpha <= 0.008 {
        return;
    }

    let to_cam = to_cam_raw / cam_dist;
    let billboard_iso = Isometry3d::new(body_vec, Quat::from_rotation_arc(Vec3::Z, to_cam));
    let size_scale = (0.72 + 0.28 * weight).clamp(0.60, 1.18);
    let glint_r = cam_dist * 0.0025 * size_scale;

    let core_col = Color::srgba(
        (rgba.red * 0.55 + 0.45).min(1.0),
        (rgba.green * 0.55 + 0.45).min(1.0),
        (rgba.blue * 0.55 + 0.45).min(1.0),
        alpha,
    );
    let coma_col = Color::srgba(
        (rgba.red * 0.80 + 0.20).min(1.0),
        (rgba.green * 0.80 + 0.20).min(1.0),
        (rgba.blue * 0.80 + 0.20).min(1.0),
        alpha * 0.62,
    );
    let airy_ring_col = Color::srgba(rgba.red, rgba.green, rgba.blue, alpha * 0.26);

    // Camera-plane billboarded concentric Airy PSF (no 3D wireframe sphere artifacts)
    gizmos.circle(billboard_iso, glint_r * 0.22, core_col);
    gizmos.circle(billboard_iso, glint_r * 0.52, coma_col);
    gizmos.circle(billboard_iso, glint_r * 1.12, airy_ring_col);

    // Multi-stage tapered 4-point optical diffraction spikes
    let inner_spike = glint_r * 0.90;
    let outer_spike = glint_r * 2.35;
    let inner_spike_col = Color::srgba(
        (rgba.red * 0.72 + 0.28).min(1.0),
        (rgba.green * 0.72 + 0.28).min(1.0),
        (rgba.blue * 0.72 + 0.28).min(1.0),
        alpha * 0.56,
    );
    let outer_spike_col = Color::srgba(rgba.red, rgba.green, rgba.blue, alpha * 0.22);

    gizmos.line(
        body_vec - cam_right * inner_spike,
        body_vec + cam_right * inner_spike,
        inner_spike_col,
    );
    gizmos.line(
        body_vec + cam_right * inner_spike,
        body_vec + cam_right * outer_spike,
        outer_spike_col,
    );
    gizmos.line(
        body_vec - cam_right * outer_spike,
        body_vec - cam_right * inner_spike,
        outer_spike_col,
    );

    gizmos.line(
        body_vec - cam_up * inner_spike,
        body_vec + cam_up * inner_spike,
        inner_spike_col,
    );
    gizmos.line(
        body_vec + cam_up * inner_spike,
        body_vec + cam_up * outer_spike,
        outer_spike_col,
    );
    gizmos.line(
        body_vec - cam_up * outer_spike,
        body_vec - cam_up * inner_spike,
        outer_spike_col,
    );

    // Self-luminous stars exhibit faint secondary 45° aperture micro-rays
    if body_type.is_star_or_remnant() {
        let diag1 = (cam_right + cam_up) * std::f32::consts::FRAC_1_SQRT_2;
        let diag2 = (cam_right - cam_up) * std::f32::consts::FRAC_1_SQRT_2;
        let diag_len = glint_r * 1.28;
        let diag_col = Color::srgba(rgba.red, rgba.green, rgba.blue, alpha * 0.18);
        gizmos.line(
            body_vec - diag1 * diag_len,
            body_vec + diag1 * diag_len,
            diag_col,
        );
        gizmos.line(
            body_vec - diag2 * diag_len,
            body_vec + diag2 * diag_len,
            diag_col,
        );
    }
}

pub use super::volcanism::draw_volcanic_and_cryo_plumes;
