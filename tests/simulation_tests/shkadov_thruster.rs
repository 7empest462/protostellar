//! Milestone 10 regression tests: Class-A Shkadov Stellar Engine radiation-pressure thrust
//! accuracy, serde round-trip, and bound-planet co-acceleration under Myr/century steering.

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::game::phases::LateHeavyBombardmentState;
use protostellar::rendering::effects::megastructures::DysonSwarm;
use protostellar::simulation::components::*;
use protostellar::simulation::economy::{
    ShkadovThrustMode, ShkadovThruster, compute_shkadov_physical_thrust,
    step_shkadov_thrusters_system,
};
use protostellar::simulation::physics::step_physics_simulation;
use protostellar::simulation::resources::*;
use protostellar::simulation::scenarios::ActiveScenarioState;
use protostellar::utils::constants::{EARTH_MASS_SOLAR, EARTH_RADIUS_AU, G_ASTRO};
use protostellar::utils::math::state_vectors_to_orbital_elements;

#[test]
fn test_shkadov_physical_radiation_thrust_and_serde_roundtrip() {
    // 1.0 M_sun, 1.0 L_sun, 100% Dyson mirror, 100% throttle:
    // F = 0.5 * L_sun / c ≈ 6.384e17 N, a = F / M_sun ≈ 3.211e-13 m/s²
    let (force_n, accel_m_s2) = compute_shkadov_physical_thrust(1.0, 1.0, 1.0, 1.0);
    assert!(
        (force_n - 6.384e17).abs() / 6.384e17 < 0.02,
        "Expected 1 L_sun Shkadov thrust ~6.38e17 N, got {force_n:.3e} N"
    );
    assert!(
        (accel_m_s2 - 3.21e-13).abs() / 3.21e-13 < 0.02,
        "Expected 1 M_sun Shkadov accel ~3.21e-13 m/s², got {accel_m_s2:.3e} m/s²"
    );

    // Custom heading vector check (yaw=90°, pitch=0° -> +Z)
    let thruster = ShkadovThruster {
        mode: ShkadovThrustMode::CustomHeading,
        throttle: 0.75,
        yaw_deg: 90.0,
        pitch_deg: 0.0,
        ..Default::default()
    };
    let dir = thruster.resolve_thrust_dir(DVec3::ZERO);
    assert!(
        (dir - DVec3::Z).length() < 1e-6,
        "Yaw 90 deg must point along +Z, got {dir:?}"
    );

    // Serde round-trip check
    let encoded = serde_json::to_string(&thruster).expect("serialize ShkadovThruster");
    let decoded: ShkadovThruster =
        serde_json::from_str(&encoded).expect("deserialize ShkadovThruster");
    assert_eq!(decoded.mode, ShkadovThrustMode::CustomHeading);
    assert!((decoded.throttle - 0.75).abs() < 1e-6);
    assert!((decoded.yaw_deg - 90.0).abs() < 1e-6);
}

#[test]
fn test_shkadov_thruster_accelerates_star_while_keeping_1au_planet_bound() {
    let mut app = App::new();
    app.init_resource::<SimulationConfig>()
        .init_resource::<TimeWarp>()
        .init_resource::<SimTime>()
        .init_resource::<DiskParameters>()
        .init_resource::<EnergyMonitor>()
        .init_resource::<ActiveScenarioState>()
        .init_resource::<LateHeavyBombardmentState>()
        .init_resource::<PlayerInteractionState>()
        .add_systems(
            Update,
            (
                step_physics_simulation,
                step_shkadov_thrusters_system.after(step_physics_simulation),
            ),
        );

    // Enable multi-body N-body stepping (star must be free to move!)
    {
        let mut cfg = app.world_mut().resource_mut::<SimulationConfig>();
        cfg.gas_density_scale = 0.0;
        cfg.base_dt_yr = 0.005;
    }
    app.world_mut().resource_mut::<TimeWarp>().multiplier = 200.0;

    let star_ent = app
        .world_mut()
        .spawn((
            CentralStar,
            CelestialBody {
                name: "Sun".to_string(),
                body_type: BodyType::MainSequenceStar,
            },
            Mass(1.0),
            Radius(0.00465),
            Luminosity(1.0),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
            SimAcceleration::default(),
            DysonSwarm {
                completion_fraction: 1.0,
                mirror_count: 100_000,
            },
            ShkadovThruster {
                mode: ShkadovThrustMode::CustomHeading,
                throttle: 1.0,
                yaw_deg: 0.0, // Thrust along +X
                pitch_deg: 0.0,
                overdrive_multiplier: 2.0e5,
                ..Default::default()
            },
        ))
        .id();

    let v_earth = G_ASTRO.sqrt();
    let earth_ent = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Earth".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(EARTH_MASS_SOLAR),
            Radius(EARTH_RADIUS_AU),
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, v_earth)),
            SimAcceleration::default(),
            Composition::rocky(),
        ))
        .id();

    // Advance ~100 simulated years (6,000 frames)
    for _ in 0..6000 {
        app.update();
    }

    let star_pos = app.world().get::<SimPosition>(star_ent).unwrap().0;
    let star_vel = app.world().get::<SimVelocity>(star_ent).unwrap().0;
    let thruster = app.world().get::<ShkadovThruster>(star_ent).unwrap();

    assert!(
        star_pos.x > 1.5 && star_vel.x > 0.03,
        "Star with active Shkadov Thruster must accelerate smoothly along +X (pos={star_pos:?}, vel={star_vel:?})"
    );
    assert!(
        thruster.cumulative_delta_v_kms > 0.15,
        "Expected cumulative Δv > 0.15 km/s, got {:.3} km/s",
        thruster.cumulative_delta_v_kms
    );

    let earth_pos = app.world().get::<SimPosition>(earth_ent).unwrap().0;
    let earth_vel = app.world().get::<SimVelocity>(earth_ent).unwrap().0;
    let rel_pos = earth_pos - star_pos;
    let rel_vel = earth_vel - star_vel;
    let els = state_vectors_to_orbital_elements(rel_pos, rel_vel, 1.0, EARTH_MASS_SOLAR)
        .expect("Earth must remain on a valid Keplerian orbit around the accelerating star");
    assert!(
        els.eccentricity < 0.02 && (els.semi_major_axis - 1.0).abs() < 0.05,
        "Earth must co-accelerate adiabatically with the star (a={:.4} AU, e={:.4})",
        els.semi_major_axis,
        els.eccentricity
    );
}
