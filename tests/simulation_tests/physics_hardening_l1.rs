//! Stage L1 Planetary Physics Hardening Regression Tests (Low Polish & Physical Scaling).

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::rendering::bodies::atmospheres::physical_scale_height_ratio;
use protostellar::simulation::components::*;
use protostellar::simulation::resources::*;
use protostellar::simulation::terraforming::{
    TerraformingAtmosphere, update_body_terraforming_climate_with_radius,
};
use protostellar::simulation::tides::cryovolcanic_ring_feeding_system;
use protostellar::utils::constants::{EARTH_MASS_SOLAR, EARTH_RADIUS_AU};

/// L1.1: `SpinState::set_period_and_tilt` preserves retrograde spin sign (`period_hours < 0.0`),
/// preserves existing spin-axis azimuth in the XZ plane, and shares the `1e-7..=50000.0` clamp
/// with `update_from_spin`.
#[test]
fn test_l1_retrograde_spin_sign_and_azimuth_preservation() {
    let mut venus_spin = SpinState::default();
    venus_spin.set_period_and_tilt(-5832.5, 2.64, EARTH_MASS_SOLAR, EARTH_RADIUS_AU);
    assert!(
        (venus_spin.rotation_period_hours - 5832.5).abs() < 1e-6,
        "Retrograde period magnitude must be preserved: {}",
        venus_spin.rotation_period_hours
    );
    assert!(
        venus_spin.axial_tilt_degrees > 175.0 && venus_spin.spin_vector.y < 0.0,
        "Negative period_hours must flip tilt to retrograde (> 90 deg) with spin_vector.y < 0: tilt={}, vec={:?}",
        venus_spin.axial_tilt_degrees,
        venus_spin.spin_vector
    );

    // Preserve pre-existing +Z spin-axis azimuth instead of resetting to +X
    let mut az_spin = SpinState {
        spin_vector: DVec3::new(0.0, 0.5, 0.866_025_4),
        ..default()
    };
    az_spin.set_period_and_tilt(12.0, 30.0, EARTH_MASS_SOLAR, EARTH_RADIUS_AU);
    assert!(
        az_spin.spin_vector.z > 0.0 && az_spin.spin_vector.x.abs() < 1e-12,
        "set_period_and_tilt must preserve existing XZ azimuth: {:?}",
        az_spin.spin_vector
    );

    // Unified period clamp allows rapid pulsar spin (< 1.5 h) in update_from_spin
    let mut pulsar_spin = SpinState::default();
    pulsar_spin.set_period_and_tilt(0.01, 15.0, 1.4, 1e-7);
    let vec_before = pulsar_spin.spin_vector;
    pulsar_spin.update_from_spin(vec_before, 1.4, 1e-7);
    assert!(
        pulsar_spin.rotation_period_hours < 0.05,
        "Unified clamp must not clip rapid pulsar spin to 1.5 h: {}",
        pulsar_spin.rotation_period_hours
    );
}

/// L1.2: Physical atmospheric scale height scales with T * R_p / (mu * M_p),
/// giving a puffed low-gravity/H2 world a much larger scale height than a dense Super-Earth.
#[test]
fn test_l1_physical_atmospheric_scale_height_scaling() {
    let h_earth = physical_scale_height_ratio(
        BodyType::TerrestrialPlanet,
        &Composition::rocky(),
        288.0,
        1.0,
        EARTH_MASS_SOLAR,
        EARTH_RADIUS_AU,
    );
    let h_super_earth = physical_scale_height_ratio(
        BodyType::SuperEarth,
        &Composition::rocky(),
        288.0,
        1.0,
        8.0 * EARTH_MASS_SOLAR,
        1.6 * EARTH_RADIUS_AU,
    );
    let h_hot_puff = physical_scale_height_ratio(
        BodyType::GasGiant,
        &Composition::pure_hydrogen(),
        900.0,
        10.0,
        10.0 * EARTH_MASS_SOLAR,
        4.0 * EARTH_RADIUS_AU,
    );

    assert!(
        (h_earth - 0.08).abs() < 0.01,
        "Earth scale height must anchor near 0.08, got {h_earth:.4}"
    );
    assert!(
        h_super_earth < h_earth * 0.75,
        "High-gravity Super-Earth must have a more compressed scale height than Earth: SE={h_super_earth:.4}, Earth={h_earth:.4}"
    );
    assert!(
        h_hot_puff > h_earth * 1.5,
        "Hot H2-rich puff world must have a much larger scale height than Earth: puff={h_hot_puff:.4}, Earth={h_earth:.4}"
    );
}

/// L1.3: Terraforming greenhouse baseline is weighted by IR-active gases (CO2, H2O)
/// so pure homonuclear N2 does not create an unphysical 33 K greenhouse effect.
#[test]
fn test_l1_ir_active_greenhouse_weighting_no_pure_n2_warming() {
    let mut vol_n2 = VolatileInventory::default();
    let mut terra_n2 = TerraformingAtmosphere {
        nitrogen_pressure_bar: 1.0,
        co2_pressure_bar: 0.0,
        surface_liquid_water_m_earth: 0.0,
        atmospheric_water_m_earth: 0.0,
        ..default()
    };
    let mut climate_n2 = PlanetaryClimate {
        equilibrium_temperature_k: 255.0,
        surface_temperature_k: 255.0,
        ..default()
    };
    let mut comp_n2 = Composition::rocky();
    update_body_terraforming_climate_with_radius(
        &mut vol_n2,
        &mut terra_n2,
        &mut climate_n2,
        &mut comp_n2,
        EARTH_MASS_SOLAR,
        Some(EARTH_RADIUS_AU),
        1.0,
    );

    let mut vol_co2 = VolatileInventory::default();
    let mut terra_co2 = TerraformingAtmosphere {
        nitrogen_pressure_bar: 0.0,
        co2_pressure_bar: 1.0,
        surface_liquid_water_m_earth: 0.0,
        atmospheric_water_m_earth: 0.0,
        ..default()
    };
    let mut climate_co2 = PlanetaryClimate {
        equilibrium_temperature_k: 255.0,
        surface_temperature_k: 255.0,
        ..default()
    };
    let mut comp_co2 = Composition::rocky();
    update_body_terraforming_climate_with_radius(
        &mut vol_co2,
        &mut terra_co2,
        &mut climate_co2,
        &mut comp_co2,
        EARTH_MASS_SOLAR,
        Some(EARTH_RADIUS_AU),
        1.0,
    );

    assert!(
        climate_n2.greenhouse_delta_k < 5.0,
        "Pure 1 bar N2 must produce minimal greenhouse warming (< 5 K), got {:.2} K",
        climate_n2.greenhouse_delta_k
    );
    assert!(
        climate_co2.greenhouse_delta_k > 60.0,
        "Pure 1 bar CO2 must produce strong greenhouse warming (> 60 K), got {:.2} K",
        climate_co2.greenhouse_delta_k
    );
}

/// L1.4: Cryovolcanic ring feeding deducts ejected ice mass from the host moon's mass and
/// ice budget so total moon + ring mass is conserved.
#[test]
fn test_l1_cryovolcanic_ring_feed_conserves_moon_mass() {
    let mut app = App::new();
    app.insert_resource(TimeWarp::default());
    app.insert_resource(SimTime {
        elapsed_years: 100.0,
        current_dt_yr: 1.0e5,
        ..default()
    });
    app.insert_resource(SimulationConfig::default());
    app.add_systems(Update, cryovolcanic_ring_feeding_system);

    let ring_init_m_earth = 1.0e-7;
    let saturn = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Saturn".into(),
                body_type: BodyType::GasGiant,
            },
            PlanetaryRingSystem {
                ring_mass_earth: ring_init_m_earth,
                optical_depth: 0.5,
                ice_fraction: 0.90,
                silicate_fraction: 0.10,
                ..default()
            },
        ))
        .id();

    let moon_init_m_earth = 1.8e-5; // Enceladus-like
    let moon_init_solar = moon_init_m_earth * EARTH_MASS_SOLAR;
    let enceladus = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Enceladus".into(),
                body_type: BodyType::Moon,
            },
            Mass(moon_init_solar),
            Composition {
                ice_frac: 0.60,
                silicate_frac: 0.35,
                metal_frac: 0.05,
                organics_frac: 0.0,
                gas_frac: 0.0,
            },
            VolcanicState::enceladus(),
            SatelliteOf {
                parent: saturn,
                semi_major_axis_au: 0.0016,
                orbital_period_years: 0.0037,
                true_anomaly: 0.0,
            },
        ))
        .id();

    let total_mass_pre_earth = moon_init_m_earth + ring_init_m_earth;
    app.update();

    let moon_post_earth = app.world().get::<Mass>(enceladus).unwrap().0 / EARTH_MASS_SOLAR;
    let moon_post_comp = app.world().get::<Composition>(enceladus).unwrap();
    let ring_post_earth = app
        .world()
        .get::<PlanetaryRingSystem>(saturn)
        .unwrap()
        .ring_mass_earth;
    let total_mass_post_earth = moon_post_earth + ring_post_earth;

    assert!(
        ring_post_earth > ring_init_m_earth && moon_post_earth < moon_init_m_earth,
        "Cryovolcanic feeding must transfer mass from moon to ring: moon_pre={moon_init_m_earth:.3e}, moon_post={moon_post_earth:.3e}, ring_post={ring_post_earth:.3e}"
    );
    assert!(
        ((total_mass_post_earth - total_mass_pre_earth) / total_mass_pre_earth).abs() < 1e-12,
        "Moon + ring total mass must be strictly conserved: pre={total_mass_pre_earth:.6e}, post={total_mass_post_earth:.6e}"
    );
    assert!(
        moon_post_comp.ice_frac < 0.60,
        "Cryovolcanic mass loss must reduce moon ice fraction: {:.6}",
        moon_post_comp.ice_frac
    );
}
