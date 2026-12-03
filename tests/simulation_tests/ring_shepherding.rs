//! Milestone 13 regression tests: shepherd-moon & 2:1 Lindblad resonance ring gap carving,
//! `RingUniforms` GPU layout, backwards-compatible `PlanetaryRingSystem` serde, and volumetric
//! 3D ring ice-boulder physics helpers.

use bevy::prelude::Vec3;
use protostellar::rendering::effects::ring_particles::{
    compute_ring_boulder_local_pos, compute_ring_boulder_orbit_angle,
    compute_ring_boulder_shadow_factor, is_ring_boulder_in_gap,
};
use protostellar::rendering::materials::RingUniforms;
use protostellar::simulation::accretion::ring_shepherding::{
    LINDBLAD_2_TO_1_RATIO, compute_shepherd_ring_gaps,
};
use protostellar::simulation::components::PlanetaryRingSystem;

#[test]
fn embedded_shepherd_moon_carves_gap_at_expected_u_and_hill_width() {
    let saturn_mass = 2.858e-4; // M_sun
    let inner = 0.00050;
    let outer = 0.00095;
    let a_pan = 0.00080; // u = (0.80 - 0.50) / 0.45 = 0.6667
    let m_pan = 2.5e-11; // shepherd moon mass

    let (radii, widths) = compute_shepherd_ring_gaps(saturn_mass, inner, outer, &[(a_pan, m_pan)]);
    assert!(
        (radii[0] - 0.6667).abs() < 0.01,
        "expected embedded shepherd gap near u=0.667, got {}",
        radii[0]
    );
    assert!(
        widths[0] >= 0.010 && widths[0] <= 0.065,
        "expected clamped Hill-sphere half-width in [0.010, 0.065], got {}",
        widths[0]
    );
    assert_eq!(radii[1], 0.0);
}

#[test]
fn outer_moon_carves_2_to_1_inner_lindblad_resonance_gap() {
    let saturn_mass = 2.858e-4;
    let inner = 0.00048;
    let outer = 0.00092;
    // Outer moon whose 2:1 inner Lindblad resonance falls inside [inner, outer]
    let a_mimas = 0.00124;
    let m_mimas = 1.88e-11;
    let expected_res = a_mimas * LINDBLAD_2_TO_1_RATIO;
    let expected_u = ((expected_res - inner) / (outer - inner)) as f32;

    let (radii, widths) =
        compute_shepherd_ring_gaps(saturn_mass, inner, outer, &[(a_mimas, m_mimas)]);
    assert!(
        (radii[0] - expected_u).abs() < 0.005,
        "expected 2:1 Lindblad gap at u={expected_u}, got {}",
        radii[0]
    );
    assert!(
        widths[0] >= 0.009 && widths[0] <= 0.048,
        "expected Lindblad gap width in [0.009, 0.048], got {}",
        widths[0]
    );
}

#[test]
fn shepherd_gap_slots_prioritize_widest_and_deduplicate_overlaps() {
    let host_mass = 3.0e-4;
    let inner = 0.0004;
    let outer = 0.0010;
    // Two overlapping moons near u=0.5 (different masses) plus 4 distinct moons
    let moons = [
        (0.00070, 1.0e-12), // weak moon at u=0.50
        (0.00071, 5.0e-9), // massive shepherd right next to it -> should win slot and suppress overlap
        (0.00050, 2.0e-9), // u=0.167
        (0.00060, 1.5e-9), // u=0.333
        (0.00085, 3.0e-9), // u=0.750
        (0.00092, 1.0e-10), // u=0.867 (5th distinct -> capped at 4 slots)
    ];

    let (radii, widths) = compute_shepherd_ring_gaps(host_mass, inner, outer, &moons);
    for i in 0..4 {
        assert!(
            radii[i] > 0.03 && radii[i] < 0.97,
            "slot {i} should be populated"
        );
        assert!(widths[i] > 0.0, "slot {i} width should be positive");
    }
    // Verify no two populated slots are closer than 0.035 in normalized u
    for i in 0..4 {
        for j in (i + 1)..4 {
            assert!(
                (radii[i] - radii[j]).abs() >= 0.035,
                "overlapping gap slots {i} ({}) and {j} ({}) should be deduplicated",
                radii[i],
                radii[j]
            );
        }
    }
}

#[test]
fn ring_system_deserialization_backwards_compatible_without_shepherd_fields() {
    let legacy_json = r#"{
        "inner_radius_au": 0.0005,
        "outer_radius_au": 0.00095,
        "ring_mass_earth": 0.000028,
        "optical_depth": 0.88,
        "ice_fraction": 0.96,
        "silicate_fraction": 0.04
    }"#;
    let parsed: PlanetaryRingSystem = serde_json::from_str(legacy_json)
        .expect("legacy PlanetaryRingSystem JSON must deserialize");
    assert_eq!(parsed.shepherd_gap_radii_norm, [0.0; 4]);
    assert_eq!(parsed.shepherd_gap_widths_norm, [0.0; 4]);
}

#[test]
fn ring_uniforms_alignment_is_16_byte_multiple() {
    let size = std::mem::size_of::<RingUniforms>();
    assert_eq!(
        size % 16,
        0,
        "RingUniforms must remain 16-byte aligned for WGSL/WESL uniform buffers (got {size} bytes)"
    );
}

#[test]
fn volumetric_ring_boulder_gap_exclusion_and_keplerian_differential_orbit() {
    let dynamic_radii = [0.42, 0.0, 0.0, 0.0];
    let dynamic_widths = [0.025, 0.0, 0.0, 0.0];

    // Static Cassini Division and Encke Gap must exclude boulders
    assert!(is_ring_boulder_in_gap(0.67, dynamic_radii, dynamic_widths));
    assert!(is_ring_boulder_in_gap(0.87, dynamic_radii, dynamic_widths));
    // Dynamic shepherd gap at u=0.42 ± 0.025 must exclude boulders
    assert!(is_ring_boulder_in_gap(0.42, dynamic_radii, dynamic_widths));
    // Clear B-ring and A-ring lanes allow boulders
    assert!(!is_ring_boulder_in_gap(0.52, dynamic_radii, dynamic_widths));
    assert!(!is_ring_boulder_in_gap(0.78, dynamic_radii, dynamic_widths));

    // Inner boulders must orbit faster than outer boulders (Keplerian r^-3/2)
    let inner_angle = compute_ring_boulder_orbit_angle(0.0, 0.10, 5.0);
    let outer_angle = compute_ring_boulder_orbit_angle(0.0, 0.90, 5.0);
    assert!(
        inner_angle > outer_angle,
        "inner ring boulder ({inner_angle}) must outrun outer boulder ({outer_angle})"
    );
}

#[test]
fn volumetric_ring_boulder_planet_umbra_shadow_and_local_pos() {
    let star_dir = Vec3::X;
    let planet_r = 1.0;

    // Directly behind the planet relative to star -> deep umbra
    let in_umbra =
        compute_ring_boulder_shadow_factor(Vec3::new(-1.8, 0.0, 0.0), star_dir, planet_r);
    assert!(
        in_umbra < 0.10,
        "expected deep umbra shadow, got {in_umbra}"
    );

    // On the sunlit side of the planet -> fully lit
    let sunlit = compute_ring_boulder_shadow_factor(Vec3::new(1.8, 0.0, 0.0), star_dir, planet_r);
    assert!(
        (sunlit - 1.0).abs() < 1e-4,
        "expected full sunlight, got {sunlit}"
    );

    // Local cylindrical position sits cleanly between inner and outer visual ring bounds
    let pos = compute_ring_boulder_local_pos(0.5, 0.0, 0.0, 1.25, 2.35);
    assert!((pos.x - 1.80).abs() < 1e-4);
    assert!(pos.y.abs() < 1e-4);
}

#[test]
fn volumetric_ring_particles_and_shepherd_systems_have_no_bevy_query_conflicts() {
    use bevy::prelude::*;
    use protostellar::rendering::bodies::setup_visual_assets;
    use protostellar::rendering::effects::ring_particles::sync_volumetric_ring_particles;
    use protostellar::simulation::accretion::ring_shepherding::update_shepherd_moon_ring_gaps;
    use protostellar::simulation::resources::TimeWarp;

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(bevy::asset::AssetPlugin::default());
    app.init_asset::<Mesh>();
    app.init_asset::<StandardMaterial>();
    app.init_resource::<TimeWarp>();
    app.add_systems(Startup, setup_visual_assets);
    app.add_systems(
        Update,
        (
            update_shepherd_moon_ring_gaps,
            sync_volumetric_ring_particles,
        ),
    );
    app.update();
}
