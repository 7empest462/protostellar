//! Integration tests for Milestone 25: Natural-Satellite Dynamics, Cluster Evolution & SETI.
//!
//! Verifies Hill-sphere moon capture, tidal outward/inward migration rates, Laplace resonance
//! detection, mutual eclipse geometry, open-cluster dynamical ejection & mass segregation,
//! and SETI beacon / Dyson mid-IR excess detection through the Observatory platform.

use bevy::math::DVec3;
use bevy::prelude::*;

use protostellar::rendering::effects::megastructures::DysonSwarm;
use protostellar::simulation::biology::CivilizationState;
use protostellar::simulation::components::celestial::{BodyType, CelestialBody};
use protostellar::simulation::observatory::{ObservatoryState, ObserverPlatform};
use protostellar::simulation::resources::SimTime;
use protostellar::simulation::scenarios::{
    ClusterEvolutionState, ClusterStarSample, evaluate_cluster_evolution_step,
    stellar_main_sequence_lifespan_myr,
};
use protostellar::simulation::seti::{
    SetiScanState, TechnosignatureKind, update_seti_technosignature_scan_system,
};
use protostellar::simulation::tides::{
    check_mutual_eclipse_geometry, compute_host_obliquity_stabilization,
    compute_tidal_migration_da_dt, detect_laplace_resonance_ratios, evaluate_moon_capture_criteria,
};
use protostellar::simulation::timeline::{
    CausalEventCategory, CausalEventGraph, TimelineBranchTree,
};
use protostellar::utils::constants::{EARTH_MASS_SOLAR, EARTH_RADIUS_AU};

#[test]
fn moon_capture_tidal_migration_laplace_resonance_and_mutual_eclipses() {
    // 1. Hill-sphere capture with gas/tidal dissipation
    let host_m = EARTH_MASS_SOLAR * 317.8; // Jupiter
    let hill_r = 0.35; // AU
    let rel_pos = DVec3::new(0.05, 0.0, 0.0); // Deep inside 0.5 * R_H
    let rel_vel = DVec3::new(0.0, 0.0, 0.45); // Mildly energetic flyby
    assert!(evaluate_moon_capture_criteria(
        rel_pos, rel_vel, host_m, hill_r, 0.50
    ));
    assert!(!evaluate_moon_capture_criteria(
        DVec3::new(0.30, 0.0, 0.0), // Outside 0.5 * R_H
        rel_vel,
        host_m,
        hill_r,
        0.50
    ));

    // 2. Outward tidal migration (Earth-Moon) vs inward decay (retrograde / Phobos)
    let da_out = compute_tidal_migration_da_dt(
        0.00257,
        EARTH_MASS_SOLAR,
        EARTH_MASS_SOLAR * 0.0123,
        EARTH_RADIUS_AU,
        true,
        0.025,
    );
    let da_in = compute_tidal_migration_da_dt(
        0.00257,
        EARTH_MASS_SOLAR,
        EARTH_MASS_SOLAR * 0.0123,
        EARTH_RADIUS_AU,
        false,
        0.025,
    );
    assert!(
        da_out > 0.0,
        "Prograde super-synchronous moon must migrate outward"
    );
    assert!(
        (da_in + da_out).abs() < 1e-18,
        "Sub-synchronous migration must be equal and opposite"
    );

    // 3. Obliquity stabilization: Earth-Moon analog stabilizes strongly
    let stab =
        compute_host_obliquity_stabilization(EARTH_MASS_SOLAR, EARTH_MASS_SOLAR * 0.0123, 0.00257);
    assert!(
        stab > 0.80,
        "Large Moon must strongly stabilize host obliquity (got {stab:.2})"
    );

    // 4. Laplace 1:2:4 resonance detection (Io 1.77d, Europa 3.55d, Ganymede 7.15d)
    let locks = detect_laplace_resonance_ratios(&[1.769, 3.551, 7.155]);
    assert_eq!(
        locks.len(),
        2,
        "Io-Europa and Europa-Ganymede 2:1 locks must be detected"
    );
    assert_eq!(locks[0].2, "2:1");
    assert_eq!(locks[1].2, "2:1");

    // 5. Mutual eclipse geometry: occulter aligned between star and target produces positive depth
    let depth = check_mutual_eclipse_geometry(
        DVec3::ZERO,
        DVec3::new(1.0, 0.0, 0.0),
        1.2e-5,
        DVec3::new(1.0025, 0.0, 0.0),
        4.26e-5,
    );
    assert!(depth.is_some_and(|d| d > 0.05 && d <= 1.0));
    let miss = check_mutual_eclipse_geometry(
        DVec3::ZERO,
        DVec3::new(1.0, 0.01, 0.0),
        1.2e-5,
        DVec3::new(1.0025, 0.0, 0.0),
        4.26e-5,
    );
    assert!(miss.is_none());
}

#[test]
fn cluster_evolution_tracks_mass_segregation_hard_binaries_and_ejections() {
    assert!(stellar_main_sequence_lifespan_myr(15.0) < 20.0);
    assert!(stellar_main_sequence_lifespan_myr(1.0) > 9_000.0);

    let stars = vec![
        // Hard close binary in cluster core (massive O/B stars)
        ClusterStarSample {
            name: "Core Binary A".into(),
            mass_solar: 8.0,
            pos_au: DVec3::new(-1.0, 0.0, 0.0),
            vel_au_yr: DVec3::new(0.0, 0.0, -4.0),
            is_remnant: false,
        },
        ClusterStarSample {
            name: "Core Binary B".into(),
            mass_solar: 6.0,
            pos_au: DVec3::new(1.0, 0.0, 0.0),
            vel_au_yr: DVec3::new(0.0, 0.0, 5.0),
            is_remnant: false,
        },
        // Bound outer low-mass star
        ClusterStarSample {
            name: "Halo Dwarf".into(),
            mass_solar: 0.6,
            pos_au: DVec3::new(40.0, 0.0, 0.0),
            vel_au_yr: DVec3::new(0.0, 0.0, 2.0),
            is_remnant: false,
        },
        // High-velocity dynamically ejected runaway star
        ClusterStarSample {
            name: "Runaway Escaper".into(),
            mass_solar: 0.5,
            pos_au: DVec3::new(80.0, 0.0, 0.0),
            vel_au_yr: DVec3::new(25.0, 0.0, 0.0),
            is_remnant: false,
        },
    ];

    let mut state = ClusterEvolutionState::default();
    evaluate_cluster_evolution_step(&stars, 15.0, &mut state);

    assert_eq!(state.initial_star_count, 4);
    assert!(
        state.ejected_star_count >= 1,
        "Runaway star must be flagged ejected"
    );
    assert!(
        state.hardened_binary_pairs >= 1,
        "Tight core binary must be counted"
    );
    assert!(
        state.mass_segregation_index >= 0.5,
        "Massive stars in core must yield high mass segregation index (got {:.2})",
        state.mass_segregation_index
    );
    assert!(state.evaporation_fraction > 0.0);
}

#[test]
fn seti_scanner_detects_dyson_ir_excess_radio_beacon_and_records_first_contact() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<SetiScanState>()
        .init_resource::<SimTime>()
        .init_resource::<CausalEventGraph>()
        .init_resource::<TimelineBranchTree>()
        .insert_resource(ObservatoryState {
            platform: ObserverPlatform::SpaceInterferometer,
            ..Default::default()
        })
        .add_systems(Update, update_seti_technosignature_scan_system);

    app.world_mut().spawn((
        CelestialBody {
            name: "Tabby-Prime".into(),
            body_type: BodyType::MainSequenceStar,
        },
        DysonSwarm {
            completion_fraction: 0.45,
            ..Default::default()
        },
    ));
    app.world_mut().spawn((
        CelestialBody {
            name: "Nova-Terra".into(),
            body_type: BodyType::TerrestrialPlanet,
        },
        CivilizationState {
            kardashev_level: 1.05,
            industrial_pollution_ppm: 260.0,
            force_orbital_ring: true,
            ..Default::default()
        },
    ));

    app.update();

    let seti = app.world().resource::<SetiScanState>();
    assert!(seti.first_contact_achieved);
    assert!(seti.strongest_snr >= 8.0);
    assert!(
        seti.active_signals
            .iter()
            .any(|s| s.kind == TechnosignatureKind::DysonMidIrExcess),
        "Must detect Dyson mid-IR excess"
    );
    assert!(
        seti.active_signals
            .iter()
            .any(|s| s.kind == TechnosignatureKind::NarrowbandRadioBeacon),
        "Must detect narrowband radio beacon"
    );
    assert!(
        seti.active_signals
            .iter()
            .any(|s| s.kind == TechnosignatureKind::IndustrialCfcNo2Spectrum),
        "Must detect industrial CFC/NO2 band"
    );
    assert!(
        seti.format_seti_summary()
            .contains("FIRST CONTACT VERIFIED")
    );

    let causal = app.world().resource::<CausalEventGraph>();
    assert!(
        causal
            .events
            .iter()
            .any(|e| e.category == CausalEventCategory::Civilization
                && e.title.contains("First Contact / SETI"))
    );
}
