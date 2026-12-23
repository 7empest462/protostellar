//! Integration tests for Feature 3.2: Real-time Planetary Eclipse & Ring Shadow Casting.

use bevy::prelude::*;
use protostellar::rendering::bodies::{
    compute_moon_eclipse_shadow, compute_planetary_ring_shadow, compute_ring_shadow_on_planet,
};
use protostellar::rendering::materials::{PlanetUniforms, RingUniforms};

#[test]
fn test_planetary_ring_shadow_dayside_and_nightside() {
    let planet_rad_norm = 0.35f32; // 1.0 / 2.85 ring ratio
    let star_dir = Vec3::new(0.0, 0.5, 0.866).normalize(); // Sun in +Z hemisphere (Ly = 0.5)

    // 1. Dayside fragment (Z > 0, towards star): ray towards star points away from planet center
    let dayside_ring_pt = Vec2::new(0.0, 0.65);
    let day_factor = compute_planetary_ring_shadow(dayside_ring_pt, star_dir, planet_rad_norm);
    assert!(
        (day_factor - 1.0).abs() < 1e-5,
        "Dayside ring fragment must be fully illuminated"
    );

    // 2. Nightside fragment directly behind planet (Z = -0.50, X = 0.0): inside shadow cylinder
    // d_closest = |Z| * Ly = 0.50 * 0.5 = 0.25 < 0.35
    let nightside_shadow_pt = Vec2::new(0.0, -0.50);
    let shadow_factor =
        compute_planetary_ring_shadow(nightside_shadow_pt, star_dir, planet_rad_norm);
    assert!(
        shadow_factor.abs() < 1e-5,
        "Nightside fragment behind planet core must be in total umbra"
    );

    // 3. Nightside fragment far to the side (X = 0.80, Z = -0.50): outside cylinder
    let nightside_outside_pt = Vec2::new(0.80, -0.50);
    let outside_factor =
        compute_planetary_ring_shadow(nightside_outside_pt, star_dir, planet_rad_norm);
    assert!(
        (outside_factor - 1.0).abs() < 1e-5,
        "Fragment outside shadow cylinder must be illuminated"
    );

    // 4. Penumbra edge transition at x = sqrt(0.35^2 - (0.50 * 0.5)^2) ~ 0.245, z = -0.50
    // At this point, d_closest = sqrt(0.245^2 + 0.25^2) = 0.35 = planet_rad_norm!
    let penumbra_pt = Vec2::new(0.245, -0.50);
    let penumbra_factor = compute_planetary_ring_shadow(penumbra_pt, star_dir, planet_rad_norm);
    assert!(
        penumbra_factor > 0.10 && penumbra_factor < 0.90,
        "Edge fragment must have a smooth penumbra value between 0 and 1, got {penumbra_factor}"
    );
}

#[test]
fn test_ring_shadow_on_planet_cassini_division_and_hemispheres() {
    let spin_axis = Vec3::Y; // Equator in XZ plane
    // Star in northern celestial hemisphere at ~18 degrees inclination (Ly = 0.309, Lz = 0.951)
    // Max shadow distance is 1 / 0.309 = 3.236, which fully spans past the outer ring (2.85).
    let star_dir = Vec3::new(0.0, 0.3090, 0.9511).normalize();

    let r_inner = 1.25f32;
    let r_outer = 2.85f32;
    let opt_depth = 0.85f32;

    // 1. Point in Northern hemisphere (same hemisphere as star):
    // Rays towards star travel away from the equatorial plane -> no ring shadow!
    let north_surf = Vec3::new(0.0, 0.707, 0.707).normalize();
    let north_shadow =
        compute_ring_shadow_on_planet(north_surf, star_dir, spin_axis, r_inner, r_outer, opt_depth);
    assert!(
        (north_shadow - 1.0).abs() < 1e-5,
        "Northern hemisphere facing star must receive no ring shadow"
    );

    // 2. Point in Southern hemisphere where ray intersects dense B-Ring:
    let mut b_ring_darkest = 1.0f32;
    let mut cassini_seen = false;

    // Sweep southern latitudes from -10 to -70 degrees:
    for deg in 10..75 {
        let lat = -(deg as f32).to_radians();
        let s = Vec3::new(0.0, lat.sin(), lat.cos());
        let sh = compute_ring_shadow_on_planet(s, star_dir, spin_axis, r_inner, r_outer, opt_depth);
        if sh < b_ring_darkest {
            b_ring_darkest = sh;
        }

        let t = -s.y / star_dir.y;
        if t > 0.0 {
            let p_int = s + t * star_dir;
            let r_int = p_int.length();
            let u = (r_int - r_inner) / (r_outer - r_inner);
            if (0.67..0.70).contains(&u) {
                assert!(
                    sh > 0.75,
                    "Cassini division gap at u={u:.3} must transmit bright sunlight, got shadow {sh}"
                );
                cassini_seen = true;
            }
        }
    }

    assert!(
        b_ring_darkest < 0.35,
        "Dense B-Ring shadow must heavily darken surface, minimum got {b_ring_darkest}"
    );
    assert!(
        cassini_seen,
        "Cassini division sunlight transmission stripe must be traversed"
    );
}

#[test]
fn test_moon_solar_eclipse_umbra_and_penumbra() {
    let star_dir = Vec3::new(0.0, 0.0, 1.0); // Star along +Z

    // Planet at origin with radius 1.0 (normalized).
    // Moon in orbit along +Z at distance 6.0 planet radii, with visual radius 0.25 planet radii:
    let moon_pos_norm = Vec3::new(0.0, 0.0, 6.0);
    let moon_rad_norm = 0.25f32;

    // 1. Subsolar point directly facing star and moon: N = (0, 0, 1)
    let subsolar_surf = Vec3::new(0.0, 0.0, 1.0);
    let center_illum =
        compute_moon_eclipse_shadow(subsolar_surf, star_dir, moon_pos_norm, moon_rad_norm);
    assert!(
        center_illum <= 0.05,
        "Subsolar point under transiting moon must be in total solar eclipse umbra, got {center_illum}"
    );

    // 2. Point far away from eclipse (e.g. 45 degrees away on surface):
    let off_axis_surf = Vec3::new(0.707, 0.0, 0.707).normalize();
    let off_axis_illum =
        compute_moon_eclipse_shadow(off_axis_surf, star_dir, moon_pos_norm, moon_rad_norm);
    assert!(
        (off_axis_illum - 1.0).abs() < 1e-5,
        "Surface point far from moon shadow cone must have full daylight"
    );

    // 3. Point in penumbral rim (d_perp ~ 0.24 planet radii):
    let theta = 0.24f32.asin();
    let penumbra_surf = Vec3::new(theta.sin(), 0.0, theta.cos());
    let penumbra_illum =
        compute_moon_eclipse_shadow(penumbra_surf, star_dir, moon_pos_norm, moon_rad_norm);
    assert!(
        penumbra_illum > 0.05 && penumbra_illum < 1.0,
        "Penumbral edge must have partial illumination, got {penumbra_illum}"
    );

    // 4. Moon on nightside (Z < 0): no eclipse on dayside!
    let nightside_moon = Vec3::new(0.0, 0.0, -6.0);
    let night_moon_illum =
        compute_moon_eclipse_shadow(subsolar_surf, star_dir, nightside_moon, moon_rad_norm);
    assert!(
        (night_moon_illum - 1.0).abs() < 1e-5,
        "Moon behind the planet must not cast eclipse shadow on dayside"
    );
}

#[test]
fn test_material_uniform_defaults_and_alignment() {
    let p_unif = PlanetUniforms::default();
    assert_eq!(p_unif.ring_shadow_params, Vec4::ZERO);
    assert_eq!(p_unif.eclipse_moons_pos[0], Vec4::ZERO);
    assert_eq!(p_unif.eclipse_moons_data[0], Vec4::ZERO);

    let r_unif = RingUniforms::default();
    assert!(r_unif.star_dir_local.w > 0.0);
    assert!(r_unif.shadow_params.x > 0.0);
}

#[test]
fn test_true_1_to_1_earth_moon_perigee_totality_and_apogee_annular() {
    use protostellar::rendering::bodies::{
        DEFAULT_SOLAR_SIN_THETA_1AU, compute_moon_eclipse_cone_shadow,
    };

    let star_dir = Vec3::Z;
    let subsolar = Vec3::Z;
    // True 1:1 R_moon / R_earth = 1737.4 km / 6371.0 km = 0.2727
    let moon_rad_norm = 0.2727_f32;

    // 1. Perigee (~363,104 km = 56.99 R_earth): Moon angular diameter > Solar angular diameter -> Total Eclipse!
    let moon_perigee = Vec3::new(0.0, 0.0, 56.99);
    let center_perigee = compute_moon_eclipse_cone_shadow(
        subsolar,
        star_dir,
        moon_perigee,
        moon_rad_norm,
        DEFAULT_SOLAR_SIN_THETA_1AU,
        0.985,
    );
    assert!(
        center_perigee <= 0.02,
        "Perigee subsolar point must be in 100% total solar eclipse umbra, got {center_perigee}"
    );

    // At d_perp = 0.20 R_earth (~1,270 km from centerline), True 1:1 finite-sun geometry places us
    // cleanly in the partial penumbra (NOT an oversized 2,400 km black cylinder!).
    let mid_penumbra_dir = Vec3::new(0.20_f32.sin(), 0.0, 0.20_f32.cos());
    let mid_penumbra = compute_moon_eclipse_cone_shadow(
        mid_penumbra_dir,
        star_dir,
        moon_perigee,
        moon_rad_norm,
        DEFAULT_SOLAR_SIN_THETA_1AU,
        0.985,
    );
    assert!(
        mid_penumbra > 0.35 && mid_penumbra < 0.85,
        "At 1,270 km off-axis on 1:1 Earth, finite-sun cone must be partial penumbra (not black umbra), got {mid_penumbra}"
    );

    // 2. Apogee (~405,696 km = 63.68 R_earth): Moon angular diameter < Solar angular diameter -> Annular Antumbra!
    let moon_apogee = Vec3::new(0.0, 0.0, 63.68);
    let center_apogee = compute_moon_eclipse_cone_shadow(
        subsolar,
        star_dir,
        moon_apogee,
        moon_rad_norm,
        DEFAULT_SOLAR_SIN_THETA_1AU,
        0.985,
    );
    // Expected blocked area ratio = (0.2727 / (62.68 * 0.00465047))^2 ~ 0.875 -> ~14% ring-of-fire daylight remains!
    assert!(
        center_apogee > 0.10 && center_apogee < 0.20,
        "Apogee central antumbra must leave annular ring-of-fire sunlight (~0.14), got {center_apogee}"
    );
}

#[test]
fn test_true_1_to_1_jupiter_eclipsing_io_unclamped_giant_shadow() {
    use protostellar::rendering::bodies::{
        compute_eclipse_moons_data_physical, compute_moon_eclipse_cone_shadow,
    };

    let jupiter = Entity::from_raw_u32(50).unwrap();
    let io = Entity::from_raw_u32(51).unwrap();
    let jupiter_pos = Vec3::new(5.2, 0.0, 0.0);
    let star_dir = Vec3::NEG_X; // Sun at origin
    let r_jupiter_au = 4.7789e-4_f32;
    let r_io_au = 1.2178e-5_f32; // R_Jupiter / R_Io = 39.24
    let sin_theta_5au = 0.004_650_47 / 5.2;

    // Place Io behind Jupiter AND displaced 25 R_Io laterally (still well inside Jupiter's 39.2 R_Io radius,
    // which previously missed completely when parent norm_rad was clamped to 8.0!).
    let io_pos = jupiter_pos + Vec3::new(0.00282, 25.0 * r_io_au, 0.0);
    let bodies = vec![
        (jupiter, jupiter_pos, r_jupiter_au, Some(jupiter)),
        (io, io_pos, r_io_au, Some(jupiter)),
    ];

    let (pos_ec, data_ec) = compute_eclipse_moons_data_physical(
        io,
        io_pos,
        r_io_au,
        star_dir,
        sin_theta_5au,
        1.0,
        0.005,
        &bodies,
    );
    assert_eq!(
        data_ec[0].x, 1.0,
        "Jupiter must eclipse Io at 25 R_Io offset"
    );
    assert!(
        pos_ec[0].w > 35.0,
        "Jupiter normalized radius on Io must preserve true ~39.2 ratio instead of clamping to 8.0, got {}",
        pos_ec[0].w
    );

    let io_illum = compute_moon_eclipse_cone_shadow(
        Vec3::NEG_X,
        star_dir,
        pos_ec[0].xyz(),
        pos_ec[0].w,
        data_ec[0].w,
        data_ec[0].z,
    );
    assert!(
        io_illum <= 0.02,
        "Io at 25 R_Io behind 39.2 R_Io Jupiter must be in full totality, got {io_illum}"
    );
}

#[test]
fn test_multi_star_flux_share_and_atmosphere_eclipse_sync() {
    use protostellar::rendering::bodies::atmospheres::build_planet_atmosphere_uniforms;
    use protostellar::rendering::bodies::{
        compute_eclipse_moons_data_physical, resolve_star_eclipse_profile,
    };
    use protostellar::rendering::materials::{PlanetMaterial, PlanetMaterialExtension};
    use protostellar::simulation::components::{
        BodyType, CelestialBody, Composition, SimPosition, Temperature,
    };

    let planet = Entity::from_raw_u32(1).unwrap();
    let star_a = Entity::from_raw_u32(2).unwrap();
    let star_b = Entity::from_raw_u32(3).unwrap();
    let moon = Entity::from_raw_u32(4).unwrap();

    // Binary star system: Star A provides ~75% flux, Star B provides ~25% flux
    let star_radii = vec![
        (star_a, Vec3::new(1.0, 0.0, 0.0), 3.0_f32, 0.00465_f32),
        (star_b, Vec3::new(-1.0, 0.0, 0.0), 1.0_f32, 0.00400_f32),
    ];
    let (sin_theta, flux_share) = resolve_star_eclipse_profile(planet, Vec3::ZERO, &star_radii);
    assert!((sin_theta - 0.00465).abs() < 1e-4);
    assert!(
        (flux_share - 0.75).abs() < 0.01,
        "Expected 0.75 flux share from Star A, got {flux_share}"
    );

    // Planetshine slot must carry negative y mode (-1.0) so atmospheres ignore it as an occluder
    let parent_pos = Vec3::new(-0.01, 0.0, 0.0);
    let moon_pos = Vec3::new(-0.02, 0.0, 0.0);
    let shine_bodies = vec![
        (planet, parent_pos, 0.0005, Some(planet)),
        (moon, moon_pos, 0.0001, Some(planet)),
    ];
    let (ps_pos, ps_data) = compute_eclipse_moons_data_physical(
        moon,
        moon_pos,
        0.0001,
        Vec3::NEG_X,
        sin_theta,
        flux_share,
        0.005,
        &shine_bodies,
    );
    assert_eq!(ps_data[0].x, 1.0);
    assert!(
        ps_data[0].y < 0.0,
        "Night-side planetshine slot must tag y < 0 so atmosphere shader skips shadow cone"
    );

    let mut p_mat = PlanetMaterial {
        base: StandardMaterial::default(),
        extension: PlanetMaterialExtension {
            uniforms: PlanetUniforms::default(),
            surface_paint_texture: None,
        },
    };
    p_mat.extension.uniforms.eclipse_moons_pos = ps_pos;
    p_mat.extension.uniforms.eclipse_moons_data = ps_data;

    let (atmo_u, has_atmo, _) = build_planet_atmosphere_uniforms(
        &SimPosition(bevy::math::DVec3::ZERO),
        0.0001,
        &CelestialBody {
            name: "Titan".to_string(),
            body_type: BodyType::Moon,
        },
        &Composition {
            metal_frac: 0.10,
            silicate_frac: 0.45,
            ice_frac: 0.40,
            organics_frac: 0.03,
            gas_frac: 0.02,
        },
        1.0e-7,
        &Temperature(94.0),
        None,
        None,
        None,
        None,
        None,
        Some(&p_mat),
        Vec3::X,
        1.0,
        true,
        0.0,
    );
    assert!(has_atmo);
    assert_eq!(atmo_u.eclipse_moons_pos[0], ps_pos[0]);
    assert_eq!(atmo_u.eclipse_moons_data[0], ps_data[0]);
}
