//! Integration tests for Phase 1: Spacetime Gravity-Well Grid & 3D Physics Vectors.

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::rendering::effects::{
    GravityWellOverlayConfig, PhysicsVectorOverlayConfig, compute_net_gravitational_acceleration,
    evaluate_gravitational_potential, potential_well_depression, scale_vector_arrow_length,
};
use protostellar::utils::constants::G_ASTRO;

#[test]
fn gravity_well_potential_is_monotonic_and_softened_at_singularity() {
    let star = vec![(DVec3::ZERO, 1.0)];
    let phi_near = evaluate_gravitational_potential(DVec3::new(0.5, 0.0, 0.0), &star, 0.05);
    let phi_mid = evaluate_gravitational_potential(DVec3::new(1.0, 0.0, 0.0), &star, 0.05);
    let phi_far = evaluate_gravitational_potential(DVec3::new(5.0, 0.0, 0.0), &star, 0.05);
    let phi_center = evaluate_gravitational_potential(DVec3::ZERO, &star, 0.05);

    assert!(phi_center.is_finite() && phi_center < phi_near);
    assert!(phi_near < phi_mid && phi_mid < phi_far && phi_far < 0.0);

    let dep_near = potential_well_depression(phi_near, 10.0, 1.0);
    let dep_far = potential_well_depression(phi_far, 10.0, 1.0);
    assert!(dep_near > dep_far && dep_far > 0.0);
    assert_eq!(potential_well_depression(0.0, 10.0, 1.0), 0.0);

    let cfg = GravityWellOverlayConfig::default();
    assert!(!cfg.enabled);

    // Physical mass-tier scaling: Moon < Earth < Jupiter < Sun < Stellar BH < Sgr A*
    let d_moon = protostellar::rendering::effects::dominant_mass_depth_scale(3.7e-8, false);
    let d_earth = protostellar::rendering::effects::dominant_mass_depth_scale(3.0e-6, false);
    let d_jupiter = protostellar::rendering::effects::dominant_mass_depth_scale(9.5e-4, false);
    let d_sun = protostellar::rendering::effects::dominant_mass_depth_scale(1.0, false);
    let d_stellar_bh = protostellar::rendering::effects::dominant_mass_depth_scale(10.0, true);
    let d_sgr_a = protostellar::rendering::effects::dominant_mass_depth_scale(4.297e6, true);
    assert!(d_moon < d_earth && d_earth < d_jupiter && d_jupiter < d_sun);
    assert!(d_sun < d_stellar_bh && d_stellar_bh < d_sgr_a);
    assert!(
        d_sgr_a > d_sun * 2.5,
        "Sgr A* well ({d_sgr_a:.2}) must be > 2.5x deeper than Sun ({d_sun:.2})"
    );
}

#[test]
fn physics_vectors_compute_exact_newtonian_gravity_direction_and_scale() {
    let mut world = World::new();
    let star = world.spawn_empty().id();
    let planet = world.spawn_empty().id();

    let bodies = vec![
        (star, DVec3::ZERO, 1.0),
        (planet, DVec3::new(1.0, 0.0, 0.0), 3e-6),
    ];
    let acc =
        compute_net_gravitational_acceleration(planet, DVec3::new(1.0, 0.0, 0.0), &bodies, 1e-6);

    // Must point strictly toward the central star (-X) with magnitude ~G_ASTRO.
    assert!(acc.x < 0.0);
    assert!(acc.y.abs() < 1e-12 && acc.z.abs() < 1e-12);
    assert!(
        (acc.length() - G_ASTRO).abs() / G_ASTRO < 1e-4,
        "1 AU acceleration must match G_ASTRO (got {}, expected {})",
        acc.length(),
        G_ASTRO
    );

    let len_slow = scale_vector_arrow_length(1.0, 0.05, 2.0);
    let len_fast = scale_vector_arrow_length(25.0, 0.05, 2.0);
    assert!(len_fast > len_slow && len_slow > 0.0);
    assert_eq!(scale_vector_arrow_length(0.0, 0.05, 2.0), 0.0);

    let cfg = PhysicsVectorOverlayConfig::default();
    assert!(!cfg.enabled && cfg.show_velocity && cfg.show_acceleration && cfg.show_spin_axis);
}
