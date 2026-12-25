//! Integration tests for Stages 1-4 Graphics & Physical Realism Overhaul and
//! Planet Builder 3D Click-to-Place / Drag-to-Launch raycasting.

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::game::interaction::compute_builder_click_spawn_point;
use protostellar::rendering::bodies::atmospheres::compute_effective_ozone_column_health;
use protostellar::rendering::bodies::stellar_lighting::{
    compute_dynamic_star_light_with_flares, compute_stellar_maclaurin_oblateness,
    von_zeipel_temp_ratio,
};
use protostellar::rendering::bodies::structures::compute_live_shepherd_moon_slots;
use protostellar::rendering::effects::fractured_shards::{
    compute_shard_blackbody_temp_k, generate_voronoi_fractured_shard_mesh,
    shard_temp_to_emissive_rgba,
};
use protostellar::rendering::origin::RenderOrigin;
use protostellar::rendering::post_processing::{
    TelescopeOpticsPreset, compute_einstein_angular_radius_v, compute_foreground_occlusion_weight,
};
use protostellar::simulation::components::{BodyType, PlanetaryRingSystem, SpinState};
use protostellar::simulation::space_weather::StellarFlareState;
use protostellar::utils::constants::SOLAR_RADIUS_AU;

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
    let smbh = compute_einstein_angular_radius_v(BodyType::BlackHole, false, 4.0e6, 0.05, 1.0, fov)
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
        compute_einstein_angular_radius_v(BodyType::TerrestrialPlanet, false, 1.0, 0.05, 1.0, fov,)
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

#[test]
fn test_ozone_column_health_couples_to_supernova_depletion() {
    assert_eq!(compute_effective_ozone_column_health(false, 0.0), 0.0);
    assert_eq!(compute_effective_ozone_column_health(false, 0.7), 0.0);
    assert!((compute_effective_ozone_column_health(true, 0.0) - 1.0).abs() < 1e-6);
    let depleted = compute_effective_ozone_column_health(true, 0.75);
    assert!((depleted - 0.25).abs() < 1e-6);
    assert!(compute_effective_ozone_column_health(true, 1.5) >= 0.02);
}

#[test]
fn test_maclaurin_oblateness_for_slow_sun_vs_rapid_rotator() {
    let slow_spin = SpinState {
        rotation_period_hours: 600.0,
        ..default()
    };
    let sun_f = compute_stellar_maclaurin_oblateness(
        BodyType::YellowDwarf,
        1.0,
        SOLAR_RADIUS_AU,
        Some(&slow_spin),
    );
    assert_eq!(
        sun_f, 0.0,
        "Slowly rotating Sun should have negligible oblateness"
    );

    let fast_spin = SpinState {
        rotation_period_hours: 9.0,
        ..default()
    };
    let vega_f = compute_stellar_maclaurin_oblateness(
        BodyType::WhiteMainSequence,
        2.1,
        SOLAR_RADIUS_AU * 2.4,
        Some(&fast_spin),
    );
    assert!(
        vega_f > 0.05 && vega_f <= 0.24,
        "Rapidly rotating A-type star should show substantial Maclaurin oblateness, got {vega_f}"
    );
}

#[test]
fn test_von_zeipel_poles_hotter_than_equator() {
    let pole = von_zeipel_temp_ratio(0.18, true, 1.0);
    let eq = von_zeipel_temp_ratio(0.18, true, 0.0);
    assert!((pole - 1.0).abs() < 1e-6);
    assert!(
        eq < pole,
        "Fast-rotator equator must be cooler than poles via von Zeipel theorem"
    );
}

#[test]
fn test_dynamic_flare_light_pulse_amplifies_and_blueshifts() {
    let quiet = compute_dynamic_star_light_with_flares(BodyType::RedDwarf, false, 1.0, None);
    let flaring = StellarFlareState {
        current_flare_intensity: 1.5,
        ..default()
    };
    let active =
        compute_dynamic_star_light_with_flares(BodyType::RedDwarf, false, 1.0, Some(&flaring));
    assert!(
        active.1 > quiet.1 * 2.5,
        "Superflare must boost scene PointLight intensity"
    );
    let q_lin = LinearRgba::from(quiet.0);
    let a_lin = LinearRgba::from(active.0);
    assert!(
        a_lin.blue > q_lin.blue,
        "Superflare must shift PointLight toward blue-white continuum"
    );
}

#[test]
fn test_live_shepherd_moon_slots_project_radius_hill_width_and_azimuth() {
    let ring_sys = PlanetaryRingSystem::default();
    let moons = [(Vec3::new(1.5, 0.0, 0.0), 1.0e-10)];
    let (radii, widths, azimuths) = compute_live_shepherd_moon_slots(
        &ring_sys,
        Vec3::ZERO,
        Quat::IDENTITY,
        1.0,
        4.0,
        0.5,
        3.0e-4,
        &moons,
    );
    assert!(
        (radii.x - 0.5).abs() < 1e-4,
        "Expected moon at mid-ring u=0.5, got {}",
        radii.x
    );
    assert!(
        widths.x >= 0.0055 && widths.x <= 0.042,
        "Hill gap width out of bounds: {}",
        widths.x
    );
    assert!(
        azimuths.x.abs() < 1e-4,
        "Expected moon azimuth near 0 rad, got {}",
        azimuths.x
    );
    assert!(
        azimuths.y > 100.0,
        "Unused slot must carry static sentinel azimuth"
    );
}

#[test]
fn test_voronoi_fractured_shard_mesh_is_valid_and_faceted() {
    for seed in [101_u32, 217, 389, 547] {
        let mesh = generate_voronoi_fractured_shard_mesh(seed, Vec3::new(1.3, 0.6, 0.9));
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|a| a.as_float3())
            .expect("shard mesh must have positions");
        let normals = mesh
            .attribute(Mesh::ATTRIBUTE_NORMAL)
            .and_then(|a| a.as_float3())
            .expect("shard mesh must have normals");
        assert!(
            positions.len() >= 60,
            "shard mesh must contain faceted triangles"
        );
        assert_eq!(positions.len(), normals.len());
        for (&p, &n) in positions.iter().zip(normals.iter()) {
            assert!(p[0].is_finite() && p[1].is_finite() && p[2].is_finite());
            let n_len = Vec3::from_array(n).length();
            assert!((n_len - 1.0).abs() < 1e-3, "normal must be unit length");
        }
    }
}

#[test]
fn test_shard_blackbody_cooling_decays_monotonically() {
    let t0 = compute_shard_blackbody_temp_k(3800.0, 0.0, 1.5);
    let t1 = compute_shard_blackbody_temp_k(3800.0, 2.0, 1.5);
    let t2 = compute_shard_blackbody_temp_k(3800.0, 10.0, 1.5);
    assert!((t0 - 3800.0).abs() < 1e-3);
    assert!(
        t1 < t0 && t2 < t1,
        "Radiative cooling must decrease temperature monotonically"
    );

    let hot_glow = shard_temp_to_emissive_rgba(3800.0);
    let cool_glow = shard_temp_to_emissive_rgba(1200.0);
    let cold_glow = shard_temp_to_emissive_rgba(600.0);
    assert!(hot_glow.red > cool_glow.red);
    assert_eq!(cold_glow, LinearRgba::BLACK);
}

fn assert_builder_click_spawn_near_focus(
    focus_pos: DVec3,
    ray_origin: Vec3,
    ray_dir: Vec3,
    cam_fwd: Vec3,
    require_exact_plane_y: bool,
) {
    let origin = RenderOrigin(focus_pos);
    let ray = Ray3d::new(ray_origin, Dir3::new(ray_dir.normalize()).unwrap());
    let hit = compute_builder_click_spawn_point(ray, cam_fwd.normalize(), focus_pos, origin)
        .expect("Builder 3D click must resolve a spawn coordinate near focus");

    if require_exact_plane_y {
        assert!(
            (hit.y - focus_pos.y).abs() < 1e-6,
            "Spawned body must lie in the target's orbital plane (y={}), got {}",
            focus_pos.y,
            hit.y
        );
    }
    assert!(
        (hit - focus_pos).length() < 0.02,
        "Spawned body must appear near the focused target, got dist {}",
        (hit - focus_pos).length()
    );
}

#[test]
fn test_builder_click_spawn_inclined_plane_and_above_horizon_fallback() {
    assert_builder_click_spawn_near_focus(
        DVec3::new(1.52, -0.04, 0.20),
        Vec3::new(0.0, 0.002, 0.005),
        Vec3::new(0.15, -0.35, -0.92),
        Vec3::new(0.0, -0.35, -0.94),
        true,
    );

    assert_builder_click_spawn_near_focus(
        DVec3::new(1.52, 0.0, 0.0),
        Vec3::new(0.0, 0.001, 0.005),
        Vec3::new(0.20, 0.12, -0.97),
        Vec3::new(0.0, 0.0, -1.0),
        false,
    );
}

#[test]
fn cosmological_scale_bar_uses_fixed_ruler_and_universe_physically_expands() {
    use protostellar::rendering::capture::compute_cosmological_scale_bar;
    use protostellar::simulation::cosmology::compute_universe_visual_expansion;

    // Fixed ruler: 1 render unit = 100,000 ly (0.1 Mly), independent of time
    let (near_label, near_ly) = compute_cosmological_scale_bar(120.0);
    assert!(
        near_label.ends_with("Mly"),
        "Expected Mly scale bar at cam=120, got {near_label}"
    );
    assert!(
        (1.0e6..=5.0e6).contains(&near_ly),
        "Expected ~2 Mly at cam=120, got {near_ly}"
    );

    let (far_label, far_ly) = compute_cosmological_scale_bar(500_000.0);
    assert!(
        far_label.ends_with("Gly"),
        "Expected Gly scale bar at cam=500k, got {far_label}"
    );
    assert!(
        far_ly >= 1.0e10,
        "Expected >=10 Gly at cam=500k, got {far_ly}"
    );

    // Universe physically expands across 6 orders of magnitude in 3D render units
    let (r_sing, _) = compute_universe_visual_expansion(-36.0, false, 1e-30);
    let (r_cmb, _) = compute_universe_visual_expansion(13.08, false, 1.0 / 1091.0);
    let (r_lrd, _) = compute_universe_visual_expansion(16.27, false, 1.0 / 9.5);
    let (r_now, _) = compute_universe_visual_expansion(17.64, false, 1.0);
    assert!(r_sing < 1.0, "Singularity must start tiny: {r_sing}");
    assert!(r_cmb > 300.0 && r_cmb < 600.0, "CMB ~426 units: {r_cmb}");
    assert!(
        r_lrd > 40_000.0 && r_lrd < 60_000.0,
        "LRD ~49k units: {r_lrd}"
    );
    assert!(
        r_now > 450_000.0 && r_now < 480_000.0,
        "Present ~465k units: {r_now}"
    );
}
