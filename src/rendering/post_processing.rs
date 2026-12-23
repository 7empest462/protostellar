//! Screen-space post-processing pipeline for Bevy 0.20 `FullscreenMaterial`:
//! relativistic gravitational-wave ripples, spacetime black hole curvature lensing,
//! dynamic bloom, and hazard shockwaves.

use bevy::camera::Exposure;
use bevy::core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::*;
use bevy::shader::ShaderRef;

use crate::rendering::camera::PanOrbitCamera;
use crate::rendering::effects::kilonova::KilonovaPool;
use crate::rendering::effects::supernova::{SupernovaDebrisPool, SupernovaType};
use crate::simulation::components::{BlackHoleStarState, BodyType, CelestialBody, Mass, SpinState};

/// Physical telescope aperture diffraction PSF preset applied to bright HDR emitters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Reflect)]
pub enum TelescopeOpticsPreset {
    /// Clean human-eye / unobstructed aperture (no artificial diffraction spikes).
    #[default]
    NaturalEye,
    /// Hubble Space Telescope 4-spike orthogonal secondary-spider diffraction PSF.
    HubbleFourSpike,
    /// James Webb Space Telescope 6-spike hexagonal mirror + 2 horizontal strut PSF.
    JwstSixSpike,
}

impl TelescopeOpticsPreset {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::NaturalEye => "Natural Eye",
            Self::HubbleFourSpike => "Hubble 4-Spike",
            Self::JwstSixSpike => "JWST 6-Spike",
        }
    }

    #[must_use]
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::NaturalEye => "🔭 Optics: Natural",
            Self::HubbleFourSpike => "🔭 Optics: Hubble 4×",
            Self::JwstSixSpike => "🔭 Optics: JWST 6×",
        }
    }

    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::NaturalEye => Self::HubbleFourSpike,
            Self::HubbleFourSpike => Self::JwstSixSpike,
            Self::JwstSixSpike => Self::NaturalEye,
        }
    }

    #[must_use]
    pub const fn shader_mode_id(self) -> f32 {
        match self {
            Self::NaturalEye => 0.0,
            Self::HubbleFourSpike => 1.0,
            Self::JwstSixSpike => 2.0,
        }
    }

    /// Diffraction PSF intensity & HDR luminance threshold `(intensity, threshold)`.
    #[must_use]
    pub const fn psf_strength_and_threshold(self) -> (f32, f32) {
        match self {
            Self::NaturalEye => (0.0, 2.0),
            Self::HubbleFourSpike => (0.42, 1.35),
            Self::JwstSixSpike => (0.52, 1.25),
        }
    }
}

/// Active optical diffraction state synchronized from Photo Mode & Visuals UI.
#[derive(Resource, Debug, Clone, Copy, Default, Reflect)]
pub struct TelescopeOpticsState {
    pub preset: TelescopeOpticsPreset,
}

/// Uniform parameters driving the fullscreen post-processing shader.
#[derive(Component, Clone, Copy, ExtractComponent, ShaderType, Debug, Reflect)]
#[extract_app(RenderApp)]
pub struct PostProcessingSettings {
    pub exposure: f32,
    pub bloom_intensity: f32,
    pub lensing_strength: f32,
    pub tonemapping_mode: u32,
    pub black_hole_screen_pos: Vec2,
    pub hazard_flash_intensity: f32,
    pub time: f32,
    pub shockwave_phase: f32,
    pub shockwave_amplitude: f32,
    pub shockwave_center: Vec2,
    /// Primary GR lens: `(screen_u, screen_v, einstein_radius_v, shadow_radius_v)`.
    pub lens0_pos_and_radii: Vec4,
    /// Primary GR lens spin & strength: `(kerr_spin_x, kerr_spin_y, strength, aspect_ratio)`.
    pub lens0_spin_and_strength: Vec4,
    /// Secondary GR lens (e.g. binary BH / LRD pair): `(screen_u, screen_v, einstein_r_v, shadow_r_v)`.
    pub lens1_pos_and_radii: Vec4,
    /// Secondary GR lens spin & strength: `(kerr_spin_x, kerr_spin_y, strength, aspect_ratio)`.
    pub lens1_spin_and_strength: Vec4,
    /// Physical telescope diffraction PSF: `(mode_id, intensity, hdr_threshold, aspect_ratio)`.
    pub optics_params: Vec4,
}

impl Default for PostProcessingSettings {
    fn default() -> Self {
        Self {
            exposure: 1.15,
            bloom_intensity: 0.30,
            lensing_strength: 0.0,
            tonemapping_mode: 0,
            black_hole_screen_pos: Vec2::splat(0.5),
            hazard_flash_intensity: 0.0,
            time: 0.0,
            shockwave_phase: 0.0,
            shockwave_amplitude: 0.0,
            shockwave_center: Vec2::splat(0.5),
            lens0_pos_and_radii: Vec4::ZERO,
            lens0_spin_and_strength: Vec4::new(0.0, 0.0, 0.0, 16.0 / 9.0),
            lens1_pos_and_radii: Vec4::ZERO,
            lens1_spin_and_strength: Vec4::new(0.0, 0.0, 0.0, 16.0 / 9.0),
            optics_params: Vec4::new(0.0, 0.0, 2.0, 16.0 / 9.0),
        }
    }
}

impl PostProcessingSettings {
    #[must_use]
    pub fn new(exposure: f32, bloom_intensity: f32) -> Self {
        Self {
            exposure,
            bloom_intensity,
            ..default()
        }
    }
}

impl FullscreenMaterial for PostProcessingSettings {
    fn fragment_shader() -> ShaderRef {
        "shaders/post_processing.wesl".into()
    }
}

/// Smoothly adapts camera `Exposure` (`ev100`) and HDR `Bloom` prefilter knees on the CPU
/// based on solar proximity and outer-system heliocentric distance.
pub fn update_adaptive_exposure_and_bloom(
    time: Res<Time>,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
    mut cam_q: Query<(&PanOrbitCamera, &Transform, &mut Exposure, &mut Bloom)>,
    star_q: Query<(&Transform, &CelestialBody), Without<PanOrbitCamera>>,
    supernova_pool: Option<Res<SupernovaDebrisPool>>,
    kilonova_pool: Option<Res<KilonovaPool>>,
) {
    let dt = time.delta_secs().clamp(0.001, 0.1);
    let lerp_t = (dt * 3.5).clamp(0.0, 1.0);
    let origin = opt_origin.as_deref().copied().unwrap_or_default();

    let blowout_bloom_boost = supernova_pool.as_deref().map_or(0.0_f32, |pool| {
        pool.explosions
            .iter()
            .filter(|e| e.explosion_type == SupernovaType::QuasarBlowout)
            .map(|e| {
                let env = (1.0 - e.timer / 6.0).clamp(0.0, 1.0);
                (0.35 + 0.65 * e.flash_intensity) * env
            })
            .fold(0.0_f32, f32::max)
    });
    let kilonova_bloom_boost = kilonova_pool.as_deref().map_or(0.0_f32, |pool| {
        pool.instances
            .iter()
            .map(|k| {
                let env = (1.0 - k.timer / 4.5).clamp(0.0, 1.0);
                let scale = if k.is_ns_merger { 0.90 } else { 0.45 };
                (0.30 + 0.70 * k.flash_intensity) * env * scale
            })
            .fold(0.0_f32, f32::max)
    });
    let event_bloom_boost = blowout_bloom_boost.max(kilonova_bloom_boost);

    let mut nearest_star_pos = Vec3::ZERO;
    let mut min_star_dist_sq = f32::MAX;

    for (pan_orbit, cam_tf, mut exposure, mut bloom) in &mut cam_q {
        for (s_tf, body) in &star_q {
            if body.body_type.is_star_or_remnant() {
                let d_sq = cam_tf.translation.distance_squared(s_tf.translation);
                if d_sq < min_star_dist_sq {
                    min_star_dist_sq = d_sq;
                    nearest_star_pos = s_tf.translation;
                }
            }
        }

        let cam_to_star = if min_star_dist_sq < f32::MAX {
            min_star_dist_sq.sqrt()
        } else {
            cam_tf.translation.length()
        };
        let focus_render = origin.to_render(pan_orbit.focus_au);
        let focus_helio_dist = focus_render.distance(nearest_star_pos);

        // 1. Proximity stop-down when inspecting a star up close (< 0.45 AU)
        let star_close_factor = (1.0 - (cam_to_star - 0.03) / 0.42).clamp(0.0, 1.0);

        // 2. Outer-system aperture boost when exploring beyond Jupiter/Saturn (> 6 AU out to 400+ AU)
        let outer_system_factor = ((focus_helio_dist - 6.0) / 34.0).clamp(0.0, 1.0);

        // 3. Planetary close-up factor when zoomed near a planet's atmosphere/surface
        let closeup_factor = (1.0 - (pan_orbit.radius - 0.005) / 0.15).clamp(0.0, 1.0);

        // Target EV100: 9.7 baseline; up to 10.15 near star; down to 9.18 in deep outer system
        let target_ev100 = 9.70 + star_close_factor * 0.45 - outer_system_factor * 0.52;

        let target_threshold = (1.65 + star_close_factor * 0.25
            - outer_system_factor * 0.20
            - closeup_factor * 0.08
            - event_bloom_boost * 0.55)
            .max(0.85);
        let target_softness = (0.46 - star_close_factor * 0.06
            + outer_system_factor * 0.08
            + closeup_factor * 0.04
            + event_bloom_boost * 0.16)
            .clamp(0.1, 0.9);
        let target_intensity = 0.155 - star_close_factor * 0.02
            + outer_system_factor * 0.025
            + closeup_factor * 0.015
            + event_bloom_boost * 0.22;

        exposure.ev100 += (target_ev100 - exposure.ev100) * lerp_t;
        bloom.prefilter.threshold += (target_threshold - bloom.prefilter.threshold) * lerp_t;
        bloom.prefilter.threshold_softness +=
            (target_softness - bloom.prefilter.threshold_softness) * lerp_t;
        bloom.intensity += (target_intensity - bloom.intensity) * lerp_t;
    }
}

/// Compact relativistic gravitational lens projected to screen coordinates.
#[derive(Debug, Clone, Copy, Default)]
pub struct ScreenSpaceGrLens {
    pub screen_uv: Vec2,
    pub einstein_radius_v: f32,
    pub shadow_radius_v: f32,
    pub kerr_spin_2d: Vec2,
    pub strength: f32,
}

/// Computes normalized vertical-screen Einstein radius & photon shadow radius `(theta_e_v, r_shadow_v)`
/// for a compact relativistic body from its visual radius, camera forward depth, mass, and vertical FOV.
#[must_use]
pub fn compute_einstein_angular_radius_v(
    body_type: BodyType,
    is_collapsed_quasi: bool,
    mass_msun: f64,
    visual_radius: f32,
    cam_depth: f32,
    fov_y_rad: f32,
) -> Option<(f32, f32, f32)> {
    let is_bh = body_type == BodyType::BlackHole
        || (body_type == BodyType::QuasiStar && is_collapsed_quasi);
    let is_compact_ns = matches!(
        body_type,
        BodyType::NeutronStar | BodyType::Pulsar | BodyType::Magnetar | BodyType::QuarkStar
    );
    if (!is_bh && !is_compact_ns) || cam_depth <= 1e-6 || visual_radius <= 1e-8 {
        return None;
    }

    let tan_half_fov = (fov_y_rad.clamp(0.15, 2.6) * 0.5).tan().max(0.05);
    let ang_vis_v = visual_radius / (2.0 * cam_depth * tan_half_fov);
    if !ang_vis_v.is_finite() || ang_vis_v < 0.0012 {
        return None;
    }

    let (einstein_mult, base_strength, shadow_scale) = if is_bh {
        let log_m = mass_msun.max(1.0).log10() as f32;
        let mult = (2.05 + (log_m * 0.11)).clamp(2.05, 2.95);
        (mult, 1.0_f32, 0.96_f32)
    } else {
        // Neutron stars / magnetars produce subtler close-range relativistic bending
        if ang_vis_v < 0.006 {
            return None;
        }
        (1.42, 0.36_f32, 0.92_f32)
    };

    let einstein_r_v = (ang_vis_v * einstein_mult).clamp(0.0, 0.32);
    let shadow_r_v = (ang_vis_v * shadow_scale).clamp(0.0, einstein_r_v * 0.85);
    // Smoothly fade in as the body becomes resolvable on screen
    let size_fade = ((ang_vis_v - 0.0012) / 0.005).clamp(0.0, 1.0);
    Some((einstein_r_v, shadow_r_v, base_strength * size_fade))
}

/// Computes foreground occlusion attenuation in `[0.0, 1.0]` when a closer non-lens body sits in front
/// of a background gravitational lens along the camera line of sight.
#[must_use]
pub fn compute_foreground_occlusion_weight(
    lens_uv: Vec2,
    lens_depth: f32,
    lens_einstein_v: f32,
    aspect: f32,
    foreground_bodies: &[(Vec2, f32, f32)],
) -> f32 {
    let mut transmittance = 1.0_f32;
    for &(fg_uv, fg_depth, fg_radius_v) in foreground_bodies {
        if fg_depth >= lens_depth {
            continue;
        }
        let d_iso = Vec2::new((fg_uv.x - lens_uv.x) * aspect, fg_uv.y - lens_uv.y);
        let dist = d_iso.length();
        let cover_r = fg_radius_v + lens_einstein_v * 0.45;
        if dist < cover_r {
            let overlap = 1.0 - (dist / cover_r.max(1e-4)).clamp(0.0, 1.0);
            transmittance *= (1.0 - overlap * 0.92).clamp(0.05, 1.0);
        }
    }
    transmittance
}

type PostProcBodyQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static Transform,
        &'static CelestialBody,
        &'static Mass,
        Option<&'static SpinState>,
        Option<&'static BlackHoleStarState>,
    ),
    Without<PanOrbitCamera>,
>;

fn sync_screen_space_gr_lenses_and_optics(
    camera: &Camera,
    cam_gtf: &GlobalTransform,
    projection: &Projection,
    bodies_q: &PostProcBodyQuery,
    optics_preset: TelescopeOpticsPreset,
    settings: &mut PostProcessingSettings,
) {
    let viewport = camera
        .logical_viewport_size()
        .unwrap_or(Vec2::new(1280.0, 720.0));
    let aspect = (viewport.x / viewport.y.max(1.0)).clamp(0.4, 4.0);
    let fov_y = match projection {
        Projection::Perspective(p) => p.fov,
        _ => 45.0_f32.to_radians(),
    };
    let tan_half_fov = (fov_y * 0.5).tan().max(0.05);
    let cam_pos = cam_gtf.translation();
    let cam_forward = cam_gtf.forward().as_vec3();
    let cam_right = cam_gtf.right().as_vec3();
    let cam_up = cam_gtf.up().as_vec3();

    let mut foreground_occluders: Vec<(Vec2, f32, f32)> = Vec::new();
    let mut raw_lenses: Vec<(ScreenSpaceGrLens, f32)> = Vec::new();

    for (tf, body, mass, opt_spin, opt_bhs) in bodies_q.iter() {
        let rel = tf.translation - cam_pos;
        let depth = rel.dot(cam_forward);
        if depth <= 1e-5 {
            continue;
        }
        let Ok(px) = camera.world_to_viewport(cam_gtf, tf.translation) else {
            continue;
        };
        let uv = Vec2::new(px.x / viewport.x.max(1.0), px.y / viewport.y.max(1.0));
        if uv.x < -0.35 || uv.x > 1.35 || uv.y < -0.35 || uv.y > 1.35 {
            continue;
        }

        let is_collapsed_quasi = opt_bhs.is_some_and(|b| b.is_blown_out);
        let vis_r = tf.scale.x.max(1e-7);

        if let Some((theta_e, r_shadow, base_strength)) = compute_einstein_angular_radius_v(
            body.body_type,
            is_collapsed_quasi,
            mass.0,
            vis_r,
            depth,
            fov_y,
        ) {
            let edge_dx = (uv.x - 0.5).abs();
            let edge_dy = (uv.y - 0.5).abs();
            let edge_fade =
                (1.0 - ((edge_dx.max(edge_dy) - 0.50) / 0.30).clamp(0.0, 1.0)).clamp(0.0, 1.0);
            let spin_axis =
                opt_spin.map_or(Vec3::Y, |s| s.spin_vector.as_vec3().normalize_or(Vec3::Y));
            let spin_mag = if body.body_type == BodyType::BlackHole {
                0.78_f32
            } else {
                0.35_f32
            };
            let kerr_2d = Vec2::new(spin_axis.dot(cam_right), -spin_axis.dot(cam_up)) * spin_mag;

            raw_lenses.push((
                ScreenSpaceGrLens {
                    screen_uv: uv,
                    einstein_radius_v: theta_e,
                    shadow_radius_v: r_shadow,
                    kerr_spin_2d: kerr_2d,
                    strength: base_strength * edge_fade,
                },
                depth,
            ));
        } else {
            let fg_r_v = vis_r / (2.0 * depth * tan_half_fov);
            if fg_r_v > 0.01 {
                foreground_occluders.push((uv, depth - vis_r, fg_r_v));
            }
        }
    }

    for (lens, depth) in &mut raw_lenses {
        let occ = compute_foreground_occlusion_weight(
            lens.screen_uv,
            *depth,
            lens.einstein_radius_v,
            aspect,
            &foreground_occluders,
        );
        lens.strength *= occ;
    }
    raw_lenses.sort_by(|a, b| {
        let score_a = a.0.einstein_radius_v * a.0.strength;
        let score_b = b.0.einstein_radius_v * b.0.strength;
        score_b.total_cmp(&score_a)
    });

    if let Some((l0, _)) = raw_lenses.first().copied() {
        settings.lensing_strength = l0.strength;
        settings.black_hole_screen_pos = l0.screen_uv;
        settings.lens0_pos_and_radii = Vec4::new(
            l0.screen_uv.x,
            l0.screen_uv.y,
            l0.einstein_radius_v,
            l0.shadow_radius_v,
        );
        settings.lens0_spin_and_strength =
            Vec4::new(l0.kerr_spin_2d.x, l0.kerr_spin_2d.y, l0.strength, aspect);
    } else {
        settings.lensing_strength = 0.0;
        settings.black_hole_screen_pos = Vec2::splat(0.5);
        settings.lens0_pos_and_radii = Vec4::ZERO;
        settings.lens0_spin_and_strength = Vec4::new(0.0, 0.0, 0.0, aspect);
    }

    if let Some((l1, _)) = raw_lenses.get(1).copied() {
        settings.lens1_pos_and_radii = Vec4::new(
            l1.screen_uv.x,
            l1.screen_uv.y,
            l1.einstein_radius_v,
            l1.shadow_radius_v,
        );
        settings.lens1_spin_and_strength =
            Vec4::new(l1.kerr_spin_2d.x, l1.kerr_spin_2d.y, l1.strength, aspect);
    } else {
        settings.lens1_pos_and_radii = Vec4::ZERO;
        settings.lens1_spin_and_strength = Vec4::new(0.0, 0.0, 0.0, aspect);
    }

    let (psf_intensity, psf_threshold) = optics_preset.psf_strength_and_threshold();
    settings.optics_params = Vec4::new(
        optics_preset.shader_mode_id(),
        psf_intensity,
        psf_threshold,
        aspect,
    );
}

/// Updates real-time screen-space coordinates, tonemapping, GR gravitational lensing,
/// telescope diffraction optics, and gravitational-wave shockwave ripples.
#[allow(
    clippy::too_many_arguments,
    reason = "Coordinates camera post-processing, GR lensing, optics PSF, and cosmic shockwaves"
)]
pub fn update_post_processing_effects(
    time: Res<Time>,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
    opt_optics: Option<Res<TelescopeOpticsState>>,
    mut cam_q: Query<(
        &Camera,
        &GlobalTransform,
        &Projection,
        &mut PostProcessingSettings,
        &mut Tonemapping,
    )>,
    bodies_q: PostProcBodyQuery,
    hazard_mgr: Option<Res<crate::simulation::events::CosmicEventManager>>,
    supernova_pool: Option<Res<SupernovaDebrisPool>>,
    kilonova_pool: Option<Res<KilonovaPool>>,
) {
    let dt = time.delta_secs();
    let elapsed = time.elapsed_secs();
    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let optics_preset = opt_optics
        .as_deref()
        .map_or(TelescopeOpticsPreset::NaturalEye, |o| o.preset);

    let active_blowout = supernova_pool.as_deref().and_then(|pool| {
        pool.explosions
            .iter()
            .find(|e| e.explosion_type == SupernovaType::QuasarBlowout && e.timer < 3.2)
    });
    let active_kilonova = kilonova_pool
        .as_deref()
        .and_then(|pool| pool.instances.iter().find(|k| k.timer < 3.0));

    for (camera, cam_gtf, projection, mut settings, mut tonemapping) in &mut cam_q {
        settings.time = elapsed;

        // 1. Synchronize tonemapping mode with hazard manager & camera display transform
        let mut target_flash = 0.0_f32;
        if let Some(ref mgr) = hazard_mgr {
            settings.tonemapping_mode = mgr.tonemapping_mode.shader_mode_id();
            let target_tm = match mgr.tonemapping_mode {
                crate::simulation::events::TonemappingDisplayMode::AgX => Tonemapping::AgX,
                crate::simulation::events::TonemappingDisplayMode::ACES => Tonemapping::AcesFitted,
                crate::simulation::events::TonemappingDisplayMode::Reinhard => {
                    Tonemapping::Reinhard
                }
            };
            if *tonemapping != target_tm {
                *tonemapping = target_tm;
            }
            target_flash = mgr.hazard_flash_intensity;
            if mgr.hazard_flash_intensity > 0.1 && settings.shockwave_amplitude < 0.05 {
                settings.shockwave_amplitude = mgr.hazard_flash_intensity * 0.8;
                settings.shockwave_phase = 0.0;
                settings.shockwave_center = Vec2::splat(0.5);
            }
        }

        // 2. Relativistic Quasar Blowout fullscreen distortion shockwave & prompt flash
        if let Some(exp) = active_blowout {
            let screen_uv = camera
                .world_to_viewport(cam_gtf, origin.shift_vec3(exp.center))
                .ok()
                .zip(camera.logical_viewport_size())
                .map_or(Vec2::splat(0.5), |(px, size)| {
                    Vec2::new(
                        (px.x / size.x.max(1.0)).clamp(0.05, 0.95),
                        (px.y / size.y.max(1.0)).clamp(0.05, 0.95),
                    )
                });
            settings.shockwave_center = screen_uv;

            // Primary shockwave crest at breakout + secondary chromatic ripple echo
            let primary_wave = if exp.timer < 2.4 {
                let rise = (exp.timer / 0.14).clamp(0.0, 1.0);
                rise * (-1.15 * exp.timer).exp() * 0.95
            } else {
                0.0
            };
            let secondary_wave = if exp.timer > 0.45 && exp.timer < 2.8 {
                let t2 = exp.timer - 0.45;
                let rise2 = (t2 / 0.12).clamp(0.0, 1.0);
                rise2 * (-1.35 * t2).exp() * 0.65
            } else {
                0.0
            };
            settings.shockwave_amplitude = settings
                .shockwave_amplitude
                .max(primary_wave.max(secondary_wave));
            settings.shockwave_phase = exp.timer * 1.45;

            let blowout_flash = if exp.timer < 1.35 {
                let ramp = (exp.timer / 0.10).clamp(0.0, 1.0);
                ramp * (-2.8 * (exp.timer - 0.08).max(0.0)).exp() * 0.68
            } else {
                0.0
            };
            target_flash = target_flash.max(blowout_flash);
        } else if let Some(kn) = active_kilonova {
            let screen_uv = camera
                .world_to_viewport(cam_gtf, origin.shift_vec3(kn.position))
                .ok()
                .zip(camera.logical_viewport_size())
                .map_or(Vec2::splat(0.5), |(px, size)| {
                    Vec2::new(
                        (px.x / size.x.max(1.0)).clamp(0.05, 0.95),
                        (px.y / size.y.max(1.0)).clamp(0.05, 0.95),
                    )
                });
            settings.shockwave_center = screen_uv;
            let gw_rise = (kn.timer / 0.10).clamp(0.0, 1.0);
            let gw_amp =
                gw_rise * (-1.10 * kn.timer).exp() * if kn.is_bbh_merger { 0.92 } else { 0.78 };
            settings.shockwave_amplitude = settings.shockwave_amplitude.max(gw_amp);
            settings.shockwave_phase = kn.timer * 1.85;
            if kn.is_ns_merger && kn.timer < 1.1 {
                let grb_flash = gw_rise * (-3.2 * kn.timer).exp() * 0.58;
                target_flash = target_flash.max(grb_flash);
            }
        } else if settings.shockwave_amplitude > 0.0001 {
            // Standard gravitational-wave shockwave progression & decay
            settings.shockwave_phase += dt;
            settings.shockwave_amplitude = (settings.shockwave_amplitude - dt * 0.45).max(0.0);
        }
        settings.hazard_flash_intensity = target_flash;

        // 3. Full-scene General Relativistic lensing & physical telescope diffraction optics
        sync_screen_space_gr_lenses_and_optics(
            camera,
            cam_gtf,
            projection,
            &bodies_q,
            optics_preset,
            &mut settings,
        );
    }
}

pub struct PostProcessingPlugin;

impl Plugin for PostProcessingPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FullscreenMaterialPlugin::<PostProcessingSettings>::default())
            .init_resource::<TelescopeOpticsState>()
            .register_type::<PostProcessingSettings>()
            .register_type::<TelescopeOpticsPreset>()
            .register_type::<TelescopeOpticsState>()
            .add_systems(
                Update,
                (
                    update_adaptive_exposure_and_bloom
                        .after(crate::rendering::camera::update_pan_orbit_camera),
                    update_post_processing_effects,
                ),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_telescope_optics_preset_cycle_and_shader_ids() {
        let p = TelescopeOpticsPreset::default();
        assert_eq!(p, TelescopeOpticsPreset::NaturalEye);
        assert_eq!(p.shader_mode_id(), 0.0);
        assert_eq!(p.psf_strength_and_threshold().0, 0.0);

        let hubble = p.cycle();
        assert_eq!(hubble, TelescopeOpticsPreset::HubbleFourSpike);
        assert_eq!(hubble.shader_mode_id(), 1.0);
        assert!(hubble.psf_strength_and_threshold().0 > 0.0);

        let jwst = hubble.cycle();
        assert_eq!(jwst, TelescopeOpticsPreset::JwstSixSpike);
        assert_eq!(jwst.shader_mode_id(), 2.0);
        assert!(jwst.psf_strength_and_threshold().0 > hubble.psf_strength_and_threshold().0);
        assert_eq!(jwst.cycle(), TelescopeOpticsPreset::NaturalEye);
    }

    #[test]
    fn test_einstein_angular_radius_scales_with_mass_and_bounds() {
        let fov = 45.0_f32.to_radians();
        let stellar =
            compute_einstein_angular_radius_v(BodyType::BlackHole, false, 10.0, 0.05, 1.0, fov)
                .expect("stellar BH should produce valid lensing radii");
        let smbh =
            compute_einstein_angular_radius_v(BodyType::BlackHole, false, 4.0e6, 0.05, 1.0, fov)
                .expect("SMBH should produce valid lensing radii");

        assert!(
            smbh.0 > stellar.0,
            "SMBH Einstein radius must exceed stellar BH at equal visual size"
        );
        assert!(smbh.0 <= 0.32, "Einstein radius must stay bounded");
        assert!(
            smbh.1 < smbh.0,
            "Shadow radius must stay inside Einstein radius"
        );
        assert!(
            compute_einstein_angular_radius_v(
                BodyType::TerrestrialPlanet,
                false,
                1.0,
                0.05,
                1.0,
                fov,
            )
            .is_none()
        );
    }

    #[test]
    fn test_foreground_occlusion_attenuates_background_lens() {
        let unoccluded = compute_foreground_occlusion_weight(
            Vec2::new(0.5, 0.5),
            10.0,
            0.10,
            16.0 / 9.0,
            &[(Vec2::new(0.5, 0.5), 20.0, 0.08)],
        );
        assert!(
            (unoccluded - 1.0).abs() < 1e-5,
            "Background bodies must not occlude a foreground lens"
        );

        let occluded = compute_foreground_occlusion_weight(
            Vec2::new(0.5, 0.5),
            10.0,
            0.10,
            16.0 / 9.0,
            &[(Vec2::new(0.5, 0.5), 4.0, 0.08)],
        );
        assert!(
            occluded < 0.25,
            "Closer foreground body directly in front must strongly attenuate background lensing"
        );
    }
}
