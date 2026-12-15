//! Integration tests for Phase 2: Surface Laser, Multi-Fragment Breakup & Orbit Shaper.

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::simulation::accretion::{
    FragmentBodyEvent, compute_fragment_kinematics, handle_fragment_body_events_system,
};
use protostellar::simulation::components::{
    BodyType, CelestialBody, ClimateRegime, Mass, PlanetaryClimate, Radius, SimPosition,
    SimVelocity, Temperature, VolatileInventory,
};
use protostellar::simulation::physics::reshape_body_orbit_state;
use protostellar::simulation::terraforming::apply_laser_thermal_pulse;
use protostellar::utils::constants::{EARTH_MASS_SOLAR, EARTH_RADIUS_AU, G_ASTRO};
use protostellar::utils::math::state_vectors_to_orbital_elements;

#[test]
fn surface_laser_heats_boils_oceans_and_cools_to_snowball() {
    let mut temp = Temperature(288.0);
    let mut climate = PlanetaryClimate {
        surface_temperature_k: 288.0,
        climate_regime: ClimateRegime::TemperateHabitable,
        polar_ice_cap_latitude_deg: 65.0,
        ..Default::default()
    };
    let mut vol = VolatileInventory {
        delivered_water_m_earth: 1.0,
        ocean_coverage_frac: 0.70,
        atmospheric_pressure_bar: 1.0,
        cometary_impact_count: 0,
    };

    // Heating mode boils oceans above 373 K
    for _ in 0..12 {
        apply_laser_thermal_pulse(
            &mut temp,
            Some(&mut climate),
            Some(&mut vol),
            2.5e6,
            false,
            0.2,
        );
    }
    assert!(temp.0 > 400.0, "Heating laser must raise temp > 400 K");
    assert!(
        vol.ocean_coverage_frac < 0.70,
        "Superheated oceans must evaporate"
    );
    assert_eq!(climate.climate_regime, ClimateRegime::RunawayVenusian);

    // Cooling mode freezes back down to Snowball
    for _ in 0..35 {
        apply_laser_thermal_pulse(
            &mut temp,
            Some(&mut climate),
            Some(&mut vol),
            2.5e6,
            true,
            0.2,
        );
    }
    assert!(temp.0 <= 245.0);
    assert_eq!(climate.climate_regime, ClimateRegime::SnowballIceAge);
}

#[test]
fn fragmentation_strictly_conserves_total_mass_and_linear_momentum() {
    let parent_pos = DVec3::new(1.0, 0.0, 0.0);
    let parent_vel = DVec3::new(0.0, 0.0, std::f64::consts::TAU);
    let parent_mass = EARTH_MASS_SOLAR;
    let parent_rad = EARTH_RADIUS_AU;

    let specs = compute_fragment_kinematics(
        parent_pos,
        parent_vel,
        parent_mass,
        parent_rad,
        12,
        1.25,
        0xCAFE_BABE,
    );
    assert_eq!(specs.len(), 12);

    let total_m: f64 = specs.iter().map(|s| s.mass_solar).sum();
    let total_p: DVec3 = specs.iter().map(|s| s.vel_au_yr * s.mass_solar).sum();
    let expected_p = parent_vel * parent_mass;

    assert!(
        (total_m - parent_mass).abs() / parent_mass < 1e-12,
        "Total mass must be conserved (got {total_m}, expected {parent_mass})"
    );
    assert!(
        (total_p - expected_p).length() / expected_p.length() < 1e-11,
        "Total linear momentum must be conserved"
    );

    // Verify ECS system spawns fragments and despawns parent
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_message::<FragmentBodyEvent>()
        .add_systems(Update, handle_fragment_body_events_system);

    let target = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Test-World".into(),
                body_type: BodyType::TerrestrialPlanet,
            },
            SimPosition(parent_pos),
            SimVelocity(parent_vel),
            Mass(parent_mass),
            Radius(parent_rad),
        ))
        .id();
    app.world_mut().write_message(FragmentBodyEvent {
        target,
        fragment_count: 8,
        ejection_speed_factor: 1.1,
    });
    app.update();

    let count = app
        .world_mut()
        .query::<(
            &CelestialBody,
            &protostellar::simulation::components::SimAcceleration,
        )>()
        .iter(app.world())
        .count();
    assert_eq!(
        count, 8,
        "Parent must despawn and 8 physics-active fragments (with SimAcceleration) must exist"
    );
}

#[test]
fn orbit_shaper_recomputes_exact_keplerian_elements() {
    let star_mass = 1.0;
    let r0 = DVec3::new(1.0, 0.0, 0.0);
    let v_circ = (G_ASTRO * star_mass).sqrt();
    let v0 = DVec3::new(0.0, 0.0, v_circ);

    let (r1, v1) = reshape_body_orbit_state(r0, v0, star_mass, 1.5, 0.35, 12.0)
        .expect("orbit reshape must succeed");
    let elems = state_vectors_to_orbital_elements(r1, v1, star_mass, 0.0).expect("valid orbit");

    assert!(
        (elems.semi_major_axis - 1.5).abs() < 1e-3,
        "Expected a=1.5 AU, got {}",
        elems.semi_major_axis
    );
    assert!(
        (elems.eccentricity - 0.35).abs() < 1e-3,
        "Expected e=0.35, got {}",
        elems.eccentricity
    );
    assert!(
        (elems.inclination.to_degrees() - 12.0).abs() < 0.2,
        "Expected i=12 deg, got {}",
        elems.inclination.to_degrees()
    );

    // Dragging Apoapsis Q from 1.0 AU to 3.0 AU with q=1.0 AU yields a=2.0 AU, e=0.5
    let (drag_a, drag_e) = protostellar::simulation::physics::compute_orbit_reshape_from_apsis_drag(
        1.0,
        1.0,
        protostellar::simulation::physics::OrbitHandleKind::Apoapsis,
        3.0,
    );
    assert!((drag_a - 2.0).abs() < 1e-6);
    assert!((drag_e - 0.5).abs() < 1e-6);
}
