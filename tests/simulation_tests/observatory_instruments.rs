//! Integration tests for Milestone 20: Constrained Instruments (RV, Astrometry, Noise/SNR)
//! and Publication-Ready CSV / JSON / SVG Export.

use std::fs;
use std::path::PathBuf;

use bevy::math::DVec3;
use protostellar::game::ui::observatory_panel::{
    format_astrometry_readout, format_discovered_candidates_readout, format_rv_chart,
};
use protostellar::simulation::components::BodyType;
use protostellar::simulation::observatory::*;
use protostellar::simulation::serialization::DeterministicRunMetadata;
use protostellar::utils::constants::{
    EARTH_MASS_SOLAR, EARTH_RADIUS_AU, G_ASTRO, JUPITER_MASS_SOLAR, SOLAR_RADIUS_AU,
};

#[test]
fn rv_semi_amplitude_and_instantaneous_reflex_match_keplerian_physics() {
    // 1 M_J planet at 1 AU around 1 M_sun edge-on => K ≈ 28.43 m/s
    let k_jup = compute_rv_semi_amplitude_ms(1.0, JUPITER_MASS_SOLAR, 1.0, 0.0, 1.0);
    assert!(
        (k_jup - 28.43).abs() < 0.5,
        "Expected ~28.43 m/s for 1 M_J at 1 AU, got {k_jup:.3} m/s"
    );

    // Instantaneous reflex RV when Jupiter moves directly toward observer (+Z)
    let v_orb = (G_ASTRO * (1.0 + JUPITER_MASS_SOLAR)).sqrt();
    let rv = compute_instantaneous_rv_ms(
        1.0,
        [(JUPITER_MASS_SOLAR, DVec3::new(0.0, 0.0, v_orb))],
        DVec3::Z,
    );
    assert!(
        (rv - k_jup).abs() < 0.2,
        "Instantaneous reflex RV ({rv:.3}) must match analytical semi-amplitude ({k_jup:.3})"
    );
}

#[test]
fn astrometric_wobble_matches_earth_at_10_pc() {
    // Earth at 1 AU around 1 M_sun observed from 10 pc => α ≈ 0.300 µas
    let (ax, ay, amp) = compute_astrometric_wobble_uas(
        1.0,
        [(EARTH_MASS_SOLAR, DVec3::new(1.0, 0.0, 0.0))],
        DVec3::Z,
        10.0,
    );
    assert!(ax.abs() > 0.25);
    assert!(ay.abs() < 1e-6);
    assert!(
        (amp - 0.3003).abs() < 0.01,
        "Expected ~0.300 µas for Earth at 10 pc, got {amp:.4} µas"
    );
}

#[test]
fn constrained_noise_and_snr_thresholds_gate_earth_vs_jupiter_detections() {
    // 1. Earth analog at 1 AU observed from EarthGround: below SNR threshold on all channels
    let (t_earth_g, rv_earth_g, as_earth_g) = evaluate_planet_detection_snrs(
        ObserverPlatform::EarthGround,
        10.0,
        1.0,
        SOLAR_RADIUS_AU,
        EARTH_MASS_SOLAR,
        EARTH_RADIUS_AU,
        1.0,
        true,
    );
    assert!(
        t_earth_g < TRANSIT_DETECTION_SNR_THRESHOLD,
        "Earth transit (~84 ppm) must be below EarthGround 7.1σ limit (got {t_earth_g:.2}σ)"
    );
    assert!(
        rv_earth_g < RV_ASTROMETRY_SNR_THRESHOLD,
        "Earth RV (~0.09 m/s) must be below EarthGround 5σ limit (got {rv_earth_g:.2}σ)"
    );
    assert!(
        as_earth_g < RV_ASTROMETRY_SNR_THRESHOLD,
        "Earth astrometry (~0.3 µas) must be below EarthGround 5σ limit (got {as_earth_g:.2}σ)"
    );

    // 2. Jupiter analog at 1 AU observed from EarthGround: clearly detected!
    let (t_jup_g, rv_jup_g, _) = evaluate_planet_detection_snrs(
        ObserverPlatform::EarthGround,
        10.0,
        1.0,
        SOLAR_RADIUS_AU,
        JUPITER_MASS_SOLAR,
        EARTH_RADIUS_AU * 11.2,
        1.0,
        true,
    );
    assert!(t_jup_g > TRANSIT_DETECTION_SNR_THRESHOLD);
    assert!(rv_jup_g > RV_ASTROMETRY_SNR_THRESHOLD);

    // 3. Earth analog observed from SpaceInterferometer: transit clears 7.1σ!
    let (t_earth_i, _, _) = evaluate_planet_detection_snrs(
        ObserverPlatform::SpaceInterferometer,
        10.0,
        1.0,
        SOLAR_RADIUS_AU,
        EARTH_MASS_SOLAR,
        EARTH_RADIUS_AU,
        1.0,
        true,
    );
    assert!(
        t_earth_i > TRANSIT_DETECTION_SNR_THRESHOLD,
        "Earth transit must be detected by SpaceInterferometer (got {t_earth_i:.2}σ)"
    );

    // Verify candidate recording and UI formatting
    let mut obs = ObservatoryState {
        platform: ObserverPlatform::SpaceInterferometer,
        blind_discovery_mode: true,
        ..Default::default()
    };
    record_candidate_if_detected(
        &mut obs.discovered_candidates,
        "Earth",
        t_earth_i,
        0.0,
        0.0,
        EARTH_RADIUS_AU,
        EARTH_MASS_SOLAR,
        1.0,
        1.0,
        12.5,
    );
    assert_eq!(obs.discovered_candidates.len(), 1);
    let blind_txt = format_discovered_candidates_readout(&obs);
    assert!(blind_txt.contains("Candidate-b"));
    assert!(!blind_txt.contains("Earth"));
}

#[test]
fn observatory_publication_export_writes_valid_csv_json_and_svg() {
    let mut obs = ObservatoryState {
        host_star_name: "Sol".into(),
        platform: ObserverPlatform::SpaceTelescope,
        noise_enabled: true,
        ..Default::default()
    };
    for i in 0..12 {
        let t = f64::from(i) * 0.05;
        let rv = 28.4 * (t * std::f64::consts::TAU).sin();
        obs.samples.push_back(ObservatorySample {
            time_yr: t,
            flux_true: if i == 5 { 0.99 } else { 1.0 },
            flux_noisy: if i == 5 { 0.9901 } else { 1.0001 },
            rv_true_ms: rv,
            rv_noisy_ms: rv + 0.08,
            astrom_x_uas: 12.0 * (t * std::f64::consts::TAU).cos(),
            astrom_y_uas: 12.0 * (t * std::f64::consts::TAU).sin(),
        });
    }
    obs.inspected_spectrum = Some(synthesize_transmission_spectrum(
        "Earth",
        BodyType::TerrestrialPlanet,
        EARTH_RADIUS_AU,
        SOLAR_RADIUS_AU,
        None,
        None,
        None,
        None,
    ));

    assert!(format_rv_chart(&obs).contains("RADIAL VELOCITY"));
    assert!(format_astrometry_readout(&obs).contains("ASTROMETRIC REFLEX"));

    let out_dir = PathBuf::from(format!(
        "/tmp/protostellar_m20_export_test_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&out_dir);

    let meta = DeterministicRunMetadata {
        seed: 777,
        scenario_id: "test_sol".into(),
        ..Default::default()
    };
    let result = export_observatory_bundle(&obs, &out_dir, &meta)
        .expect("Observatory export bundle must succeed");
    assert_eq!(result.files_written.len(), 6);

    let ts_csv = fs::read_to_string(out_dir.join("timeseries.csv")).unwrap();
    assert!(ts_csv.starts_with("time_yr,flux_true,flux_noisy"));
    assert_eq!(ts_csv.lines().count(), 13);

    let lc_svg = fs::read_to_string(out_dir.join("light_curve.svg")).unwrap();
    assert!(lc_svg.starts_with("<svg ") && lc_svg.contains("<polyline "));

    let rv_svg = fs::read_to_string(out_dir.join("radial_velocity.svg")).unwrap();
    assert!(rv_svg.contains("Radial Velocity Curve"));

    let summary_json = fs::read_to_string(out_dir.join("observatory_summary.json")).unwrap();
    assert!(summary_json.contains("\"seed\": 777"));

    let _ = fs::remove_dir_all(&out_dir);
}

#[test]
fn science_agenda_spends_telescope_time_reduces_uncertainty_and_overturns_false_positives() {
    use protostellar::simulation::observatory::{
        AgendaEntry, CandidateHypothesis, DiscoveredCandidate, FollowUpInstrument,
        ObserverPlatform, ScienceAgendaState, TargetPhysicalTruth, advance_science_agenda,
        start_followup_observation, sync_agenda_from_candidates,
    };

    // 1. Syncing candidates populates the agenda with initial hypotheses & uncertainty.
    let mut agenda = ScienceAgendaState::default();
    let cand = DiscoveredCandidate {
        name: "Kepler-FalsePos b".into(),
        detected_via_transit: true,
        detected_via_rv: false,
        detected_via_astrometry: false,
        best_snr: 7.5,
        est_radius_earth: Some(1.6),
        est_m_sin_i_earth: None,
        est_period_yr: Some(0.25),
        discovery_epoch_yr: 12.0,
    };
    sync_agenda_from_candidates(&mut agenda, &[cand], 42);
    assert_eq!(agenda.entries.len(), 1);
    assert!(agenda.entries[0].uncertainty_pct >= 25.0);

    // 2. Force an AmbiguousBiosignature initial hypothesis on an abiotic volcanic world to test overturn.
    agenda.entries[0] = AgendaEntry {
        target_name: "Kepler-FalsePos b".into(),
        initial_hypothesis: CandidateHypothesis::AmbiguousBiosignature,
        current_hypothesis: CandidateHypothesis::AmbiguousBiosignature,
        uncertainty_pct: 64.0,
        follow_ups_completed: 0,
        was_overturned: false,
        resolution_note: String::new(),
    };
    agenda.available_hours = 35.0;
    agenda.selected_instrument = FollowUpInstrument::TransmissionSpec;

    let started = start_followup_observation(&mut agenda);
    assert!(
        started.is_ok(),
        "35h budget must afford 30h TransmissionSpec"
    );
    assert!(agenda.available_hours < 10.0);
    // Starting a second campaign while one is active must be rejected.
    assert!(start_followup_observation(&mut agenda).is_err());

    // 3. Advance until completion — uncertainty drops and false positive is overturned.
    let mut outcome = None;
    for _ in 0..10 {
        if let Some(res) =
            advance_science_agenda(&mut agenda, ObserverPlatform::SpaceTelescope, 1.0, |_| {
                TargetPhysicalTruth {
                    is_gas_or_ice_giant: false,
                    has_liquid_ocean: false,
                    has_living_biosphere: false,
                    has_strong_volcanism: true,
                }
            })
        {
            outcome = Some(res);
            break;
        }
    }
    let res = outcome.expect("Follow-up campaign must finish within 10s");
    assert!(res.was_overturned);
    assert_eq!(
        res.new_hypothesis,
        CandidateHypothesis::OverturnedFalsePositive
    );
    assert!(res.science_reward >= 90.0);
    assert_eq!(agenda.total_overturns, 1);
    assert!(agenda.entries[0].uncertainty_pct < 35.0);
    assert!(agenda.format_readout().contains("[OVERTURNED]"));
}
