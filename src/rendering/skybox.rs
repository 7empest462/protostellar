//! Deep space environment, scenario-specific procedural celestial skybox, and cosmic lighting.
//!
//! Features:
//! - Modern Milky Way & Star Clusters (Normal scenarios: Solar Nebula, TRAPPIST-1, Kepler-16, etc.)
//! - Early Universe High-Redshift Cosmic Web (JWST Little Red Dot Quasi-Star scenario, z ~ 8.5)
//! - Camera-locked celestial sphere tracking (infinite depth, zero parallax, no clipping)
//! - Smooth scenario morphing and adaptive ambient cosmic dawn lighting

use bevy::prelude::*;

use crate::rendering::materials::SkyboxMaterial;
use crate::simulation::components::{
    BlackHoleStarState, BodyType, CelestialBody, CentralStar, Mass, Radius, SimPosition,
};
use crate::simulation::resources::{SimulationConfig, TimeWarp};
use crate::simulation::scenarios::{ActiveScenarioState, ScenarioPreset};

/// Marker component for the procedural celestial skybox sphere.
#[derive(Component, Debug)]
pub struct CelestialSkybox;

/// Spawns the procedural celestial sphere and ambient cosmic lighting.
pub fn setup_space_environment(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SkyboxMaterial>>,
) {
    // 1. Ambient cosmic illumination (dim background starlight)
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.08, 0.09, 0.14),
        brightness: 120.0,
        ..default()
    });

    // 2. Distant galactic directional light
    commands.spawn((
        DirectionalLight {
            color: Color::srgb(0.92, 0.95, 1.0),
            illuminance: 350.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.6, 0.8, 0.0)),
    ));

    // 3. Procedural Celestial Sphere (1,000,000 AU radius, camera-centered)
    let skybox_mesh = meshes.add(
        Sphere::new(1_000_000.0)
            .mesh()
            .ico(5)
            .unwrap_or_else(|_| Sphere::new(1_000_000.0).mesh().uv(32, 18)),
    );
    let skybox_material = materials.add(SkyboxMaterial::default());

    commands.spawn((
        Mesh3d(skybox_mesh),
        MeshMaterial3d(skybox_material),
        Transform::from_translation(Vec3::ZERO),
        CelestialSkybox,
        bevy::light::NotShadowCaster,
    ));

    info!("🌌 setup_space_environment: Procedural Celestial Skybox spawned (1,000,000 AU)");
}

/// Keeps the celestial sphere locked to the camera position and dynamically scaled beyond the
/// camera's orbital radius so the viewer is always at the center with zero depth clipping or
/// icosphere-facet occlusion at extreme cosmological zoom-out distances.
pub fn sync_skybox_to_camera(
    camera_query: Query<
        (
            &Transform,
            Option<&crate::rendering::camera::PanOrbitCamera>,
        ),
        (With<Camera3d>, Without<CelestialSkybox>),
    >,
    mut skybox_query: Query<&mut Transform, With<CelestialSkybox>>,
) {
    if let Ok((camera_tf, opt_orbit)) = camera_query.single() {
        let cam_dist = opt_orbit.map_or(0.0, |c| c.radius);
        let scale_factor = ((cam_dist * 8.0) / 1_000_000.0).max(1.0);
        for mut skybox_tf in skybox_query.iter_mut() {
            skybox_tf.translation = camera_tf.translation;
            skybox_tf.scale = Vec3::splat(scale_factor);
        }
    }
}

/// Computes relativistic gravitational lensing uniforms for compact/exotic stars and black holes.
pub fn compute_skybox_lensing_uniforms(
    camera_pos: Vec3,
    config: &SimulationConfig,
    star_pos: &SimPosition,
    star_radius: &Radius,
    star_body: &CelestialBody,
    opt_bhs: Option<&BlackHoleStarState>,
) -> Option<(Vec4, Vec4)> {
    let is_quasi = star_body.body_type == BodyType::QuasiStar;
    let is_bh = star_body.body_type == BodyType::BlackHole;
    let is_boson = star_body.body_type == BodyType::BosonStar;
    let is_compact = matches!(
        star_body.body_type,
        BodyType::QuarkStar | BodyType::NeutronStar | BodyType::Pulsar | BodyType::Magnetar
    );

    if !(is_quasi || is_bh || is_boson || is_compact) {
        return None;
    }

    let bh_pos = Vec3::new(star_pos.x as f32, star_pos.y as f32, star_pos.z as f32);
    let bh_rel = bh_pos - camera_pos;
    let dist_to_bh = bh_rel.length().max(0.01);
    let visual_r = config.calc_visual_radius_for_type(star_radius.0, star_body.body_type);

    let (effective_lens_r, shadow_r) = if is_boson {
        // Boson Star: Horizonless scalar soliton with strong Einstein ring deflection
        ((visual_r * 1.45).max(0.005), 0.0)
    } else if is_compact {
        // Quark Star / Neutron Star: Relativistic photon-sphere light bending
        ((visual_r * 1.15).max(0.004), (visual_r * 0.85).max(0.002))
    } else {
        let is_blown_out = opt_bhs.map_or(is_bh, |s| s.is_blown_out);
        let blowout_p =
            opt_bhs.map_or(if is_blown_out { 1.0 } else { 0.0 }, |s| s.blowout_progress);
        let lens_r = if is_blown_out {
            (visual_r * 1.50).max(0.005)
        } else {
            let r_cocoon_lens = (visual_r * 0.20).clamp(2.0, 12.0);
            let r_bh_lens = (visual_r * 1.85).clamp(2.0, 6.0);
            r_cocoon_lens + (r_bh_lens - r_cocoon_lens) * blowout_p
        };
        let sh_r = if is_blown_out {
            (visual_r * 0.98).max(0.003)
        } else {
            (visual_r * 0.05).clamp(0.5, 3.0)
        };
        (lens_r, sh_r)
    };

    let theta_e = (effective_lens_r / dist_to_bh).atan();
    let theta_shadow = (shadow_r / dist_to_bh).atan();
    let photon_ring_width = (theta_e * 0.045).clamp(0.0005, 0.06);

    Some((
        Vec4::new(bh_rel.x, bh_rel.y, bh_rel.z, theta_e),
        Vec4::new(theta_shadow, photon_ring_width, 1.0, 1.0),
    ))
}

/// Updates procedural skybox uniforms, advancing time, smoothly morphing between
/// the Modern Milky Way (0.0) and the Early Universe Cosmic Web (1.0), and computing
/// General Relativistic gravitational lensing parameters for massive black holes and exotic solitons.
#[allow(
    clippy::too_many_arguments,
    reason = "Skybox uniform and lensing synchronization"
)]
pub fn update_skybox_uniforms(
    time: Res<Time>,
    time_warp: Option<Res<TimeWarp>>,
    config: Res<SimulationConfig>,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
    scenario_state: Option<Res<ActiveScenarioState>>,
    mut materials: ResMut<Assets<SkyboxMaterial>>,
    skybox_query: Query<&MeshMaterial3d<SkyboxMaterial>, With<CelestialSkybox>>,
    camera_query: Query<&Transform, (With<Camera3d>, Without<CelestialSkybox>)>,
    star_query: Query<(
        &SimPosition,
        &Mass,
        &Radius,
        &CelestialBody,
        Option<&BlackHoleStarState>,
        Option<&CentralStar>,
    )>,
    mut ambient_light: Option<ResMut<GlobalAmbientLight>>,
) {
    let dt = time.delta_secs();

    // 1. Determine target scenario blend: 1.0 for Little Red Dot (Early Universe), 0.0 for Milky Way.
    // BigBangCosmology and DegenerateBlackHoleEra render pure pitch-black void (`scenario_params.y = 1.0`).
    let is_void_sky = scenario_state.as_ref().is_some_and(|s| {
        matches!(
            s.current_preset,
            ScenarioPreset::BigBangCosmology | ScenarioPreset::DegenerateBlackHoleEra
        )
    });
    let target_blend = if let Some(ref state) = scenario_state {
        if state.current_preset == ScenarioPreset::LittleRedDot {
            1.0_f32
        } else if state.current_preset == ScenarioPreset::GalacticCollision {
            2.0_f32
        } else {
            0.0_f32
        }
    } else {
        0.0_f32
    };
    let target_void_blend = if is_void_sky { 1.0_f32 } else { 0.0_f32 };

    let target_gc_blend = if let Some(ref state) = scenario_state {
        if state.current_preset == ScenarioPreset::SagittariusAStar {
            1.0_f32
        } else {
            0.0_f32
        }
    } else {
        0.0_f32
    };

    // 2. Gravitational Lensing Parameters Calculation
    let camera_pos = camera_query
        .single()
        .map_or(Vec3::ZERO, |tf| tf.translation);
    let mut lens_pos_and_mass = Vec4::ZERO;
    let mut lens_params = Vec4::ZERO;

    // Select the relativistic lens with the largest angular Einstein radius from the camera's viewpoint
    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let mut best_theta_e = 0.0_f32;
    for (star_pos, _star_mass, star_radius, star_body, opt_bhs, _opt_central) in star_query.iter() {
        let shifted_star_pos = SimPosition(star_pos.0 - origin.0);
        if let Some((pos_mass, params)) = compute_skybox_lensing_uniforms(
            camera_pos,
            &config,
            &shifted_star_pos,
            star_radius,
            star_body,
            opt_bhs,
        ) && pos_mass.w > best_theta_e
        {
            best_theta_e = pos_mass.w;
            lens_pos_and_mass = pos_mass;
            lens_params = params;
        }
    }

    for handle in skybox_query.iter() {
        if let Some(mat) = materials.get(handle) {
            // Smooth exponential lerp toward target mode (transition speed ~ 2.2 / sec)
            let current_blend = mat.uniforms.params.y;
            let current_gc_blend = mat.uniforms.scenario_params.x;
            let current_void_blend = mat.uniforms.scenario_params.y;
            let blend_speed = 2.2;
            let new_blend =
                current_blend + (target_blend - current_blend) * (dt * blend_speed).min(1.0);
            let new_gc_blend = current_gc_blend
                + (target_gc_blend - current_gc_blend) * (dt * blend_speed).min(1.0);
            let new_void_blend = if is_void_sky {
                1.0_f32 // Snap immediately to pitch-black void at Big Bang singularity
            } else {
                current_void_blend + (target_void_blend - current_void_blend) * (dt * 4.0).min(1.0)
            };

            let is_paused = time_warp.as_deref().is_some_and(|tw| tw.is_paused);
            let mut new_uniforms = mat.uniforms.clone();
            if !is_paused {
                new_uniforms.params.x += dt; // Animation time
            }
            new_uniforms.params.y = new_blend; // Mode blend: 0.0 = Milky Way, 1.0 = Early Universe
            new_uniforms.scenario_params.x = new_gc_blend; // 1.0 = Galactic Center
            new_uniforms.scenario_params.y = new_void_blend; // 1.0 = Primordial Black Void (Big Bang)
            new_uniforms.params.z = 1.30; // Exposure
            new_uniforms.params.w = 1.0; // Star twinkle intensity

            // Fine-tune web and filament parameters
            new_uniforms.tuning.x = 1.0; // Star density
            new_uniforms.tuning.y = 1.0; // Nebula intensity
            new_uniforms.tuning.z = 1.0; // Cosmic web scale
            new_uniforms.tuning.w = 1.0; // Filament emission brightness

            // Update gravitational lensing parameters
            new_uniforms.lens_pos_and_mass = lens_pos_and_mass;
            new_uniforms.lens_params = lens_params;

            if mat.uniforms != new_uniforms
                && let Some(mut mat_mut) = materials.get_mut(handle)
            {
                mat_mut.uniforms = new_uniforms;
            }

            // Dynamically adapt ambient cosmic lighting to match the era
            if let Some(ref mut amb) = ambient_light {
                // Milky Way: cool starlight silver-blue (0.08, 0.09, 0.14)
                // Early Universe: warm redshifted cosmic dawn amber-crimson (0.15, 0.05, 0.07)
                let r = 0.08 + new_blend * 0.07;
                let g = 0.09 - new_blend * 0.04;
                let b = 0.14 - new_blend * 0.07;
                let target_color = Color::srgb(r, g, b);
                let target_brightness = 120.0 + new_blend * 30.0;
                if amb.color != target_color {
                    amb.color = target_color;
                }
                if (amb.brightness - target_brightness).abs() > 0.01 {
                    amb.brightness = target_brightness;
                }
            }
        }
    }
}
