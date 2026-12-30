//! Scientific accuracy & end-to-end ECS regression tests for `ScenarioPreset::BigBangCosmology`.

use protostellar::simulation::components::{
    BlackHoleStarState, BodyType, CelestialBody, SimPosition,
};
use protostellar::simulation::cosmology::{
    CosmologicalSeedTelemetry, CosmologyConfig, CosmologyEpoch, CosmologyJumpEpochEvent,
    CosmologyState, RecombinationHistory, SmhbSeedChannel, ZoomIntoLittleRedDotEvent,
    closed_universe_turnaround_scale_factor, compute_bao_sound_horizon_cmpc,
    compute_bbn_abundances, compute_starobinsky_inflation, cosmic_age_at_redshift_gyr,
    hubble_km_s_mpc, scale_factor_from_cosmic_seconds,
};
use protostellar::simulation::scenarios::{ActiveScenarioState, LoadScenarioEvent, ScenarioPreset};

#[test]
fn test_planck_2018_friedmann_age_equality_and_big_crunch_turnaround() {
    let planck = CosmologyConfig::planck_2018();
    let z_eq = planck.z_equality();
    assert!(
        (z_eq - 3408.0).abs() < 150.0,
        "Planck 2018 matter-radiation equality z_eq should be ~3408, got {z_eq}"
    );

    let age_gyr = cosmic_age_at_redshift_gyr(0.0, &planck);
    assert!(
        (age_gyr - 13.8).abs() < 0.25,
        "Planck 2018 cosmic age at z=0 should be 13.8 ± 0.25 Gyr, got {age_gyr:.3} Gyr"
    );

    let (efolds_end, eps_end, r_end) = compute_starobinsky_inflation(-32.0);
    assert!((efolds_end - 60.0).abs() < 1e-6 && eps_end >= 0.99);
    assert!((r_end - 12.0 / 3600.0).abs() < 1e-9);
    let (_, eps_before_end, r_before_end) = compute_starobinsky_inflation(-32.000_001);
    assert!((eps_before_end - eps_end).abs() < 1e-5);
    assert!((r_before_end - r_end).abs() < 1e-9);

    // Closed universe with Omega_m = 1.6, Omega_Lambda = 0.0 must turn around and contract (H < 0)
    let closed = CosmologyConfig {
        omega_m: 1.6,
        omega_lambda: 0.0,
        ..planck
    };
    let a_turn = closed_universe_turnaround_scale_factor(&closed)
        .expect("Closed matter-only universe must have a finite turnaround scale factor");
    assert!(
        a_turn > 1.0 && a_turn < 4.0,
        "Expected turnaround a_max in (1.0, 4.0), got {a_turn}"
    );

    let (a_late, is_contracting) = scale_factor_from_cosmic_seconds(3.0e18, &closed);
    assert!(
        is_contracting,
        "Closed universe must enter Big Crunch contraction after turnaround"
    );
    let h_contract = hubble_km_s_mpc(a_late, &closed, is_contracting);
    assert!(
        h_contract < 0.0,
        "Contracting closed universe must have negative Hubble rate, got {h_contract}"
    );
}

#[test]
fn test_bbn_abundances_and_hyrec2_recombination_benchmarks() {
    let planck = CosmologyConfig::planck_2018();
    let abundances = compute_bbn_abundances(planck.omega_b_h2())
        .expect("AlterBBN table must cover the Planck baryon density");
    let x_h = abundances.x_h_mass;
    let y_p = abundances.y_p_he4_mass;
    let d_h = abundances.d_over_h;
    let li7_h = abundances.li7_over_h;
    assert!(
        (y_p - 0.246_829_3).abs() < 1.0e-5,
        "AlterBBN 2.2 Planck-density He-4 reference is 0.2468293, got {y_p}"
    );
    assert!((x_h + y_p - 1.0).abs() < 1e-9);
    assert!(
        (d_h / 2.496_182e-5 - 1.0).abs() < 0.002,
        "AlterBBN 2.2 Planck-density D/H reference is 2.49618e-5, got {d_h:.6e}"
    );
    assert!((li7_h / 1.034_480e-9 - 1.0).abs() < 0.002);
    assert!(abundances.sigma_y_p > 0.0);
    assert!(abundances.sigma_d_over_h > 0.0);
    assert!(abundances.sigma_li7_over_h > 0.0);

    // Higher baryon density must monotonically burn more deuterium (lower D/H)
    let d_h_high_baryon = compute_bbn_abundances(planck.omega_b_h2() * 1.5)
        .unwrap()
        .d_over_h;
    assert!(
        d_h_high_baryon < d_h,
        "Increasing Omega_b must decrease primordial D/H"
    );
    assert!(compute_bbn_abundances(0.0018).is_err());
    assert!(compute_bbn_abundances(0.2).is_err());
    assert!(compute_bbn_abundances(f64::NAN).is_err());

    // Hydrogen recombination and last-scattering opacity around z ~ 1090.
    let mut recombination = RecombinationHistory::default();
    let (xe_pre, tau_pre) = recombination
        .sample(1600.0, &planck)
        .expect("HYREC-2 must calculate the Planck recombination history");
    let (xe_last_scattering, tau_last_scattering) = recombination
        .sample(1090.0, &planck)
        .expect("cached HYREC-2 history must interpolate last scattering");
    let (xe_post, tau_post) = recombination
        .sample(800.0, &planck)
        .expect("cached HYREC-2 history must interpolate post-recombination");
    let (xe_reionized, tau_reionized) = recombination
        .sample(6.5, &planck)
        .expect("cached HYREC-2 history must interpolate reionization");
    let r_s = compute_bao_sound_horizon_cmpc(1.0 / 1090.0, &planck);
    assert!(
        xe_pre > 0.90 && tau_pre > 5.0,
        "Pre-recombination plasma must be ionized & opaque"
    );
    assert!(
        xe_post < 0.01 && tau_post < 0.5,
        "Post-recombination universe must be transparent: xe={xe_post}, tau={tau_post}"
    );
    assert!(
        (0.08..=0.20).contains(&xe_last_scattering),
        "HYREC-2 recombination should be partway through at z=1090, got x_e={xe_last_scattering}"
    );
    assert!(
        (0.8..=1.2).contains(&tau_last_scattering),
        "Integrated Thomson optical depth should be near unity at last scattering, got {tau_last_scattering}"
    );
    assert!(
        xe_reionized > 1.0 && (0.03..=0.08).contains(&tau_reionized),
        "Reionization must restore hydrogen and helium electrons with plausible optical depth; xe={xe_reionized}, tau={tau_reionized}"
    );
    let mut delayed_reionization = planck;
    delayed_reionization.reionization_midpoint_redshift = 9.0;
    let (xe_fiducial_transition, _) = recombination
        .sample(8.5, &planck)
        .expect("Fiducial reionization history must interpolate through its transition");
    let (xe_delayed, _) = recombination
        .sample(8.5, &delayed_reionization)
        .expect("Changed reionization parameters must rebuild the cached history");
    assert!(
        xe_delayed > xe_fiducial_transition,
        "A higher reionization midpoint must increase x_e at fixed z=8.5"
    );
    assert!(
        (130.0..=165.0).contains(&r_s),
        "Comoving BAO sound horizon r_s should be ~144-147 cMpc, got {r_s:.1}"
    );
    let invalid_reionization = CosmologyConfig {
        reionization_width_redshift: 0.0,
        ..planck
    };
    assert!(
        recombination.sample(6.5, &invalid_reionization).is_err(),
        "Invalid reionization widths must be reported instead of silently accepted"
    );
}

#[test]
fn test_massive_neutrino_background_has_correct_limits_and_closes_today() {
    use protostellar::simulation::cosmology::{friedmann_e_squared, massive_neutrino_density};

    let planck = CosmologyConfig::planck_2018();
    let massless = CosmologyConfig {
        sum_neutrino_mass_ev: 0.0,
        ..planck
    };
    let a = 0.01_f64;
    let expected_massless = massless.omega_r / a.powi(4)
        + massless.omega_m / a.powi(3)
        + massless.omega_k() / a.powi(2)
        + massless.omega_lambda;
    assert!(
        (friedmann_e_squared(a, &massless) / expected_massless - 1.0).abs() < 1e-12,
        "Zero-mass neutrinos must recover the massless-radiation Friedmann model"
    );
    assert!((friedmann_e_squared(1.0, &planck) - 1.0).abs() < 1e-12);
    assert!((friedmann_e_squared(1.0, &massless) - 1.0).abs() < 1e-12);
    assert!(planck.omega_k().abs() < 1.0e-5);
    let omega_nu_h2 = massive_neutrino_density(&planck, 1.0) * planck.little_h().powi(2);
    assert!(
        (omega_nu_h2 / (planck.sum_neutrino_mass_ev / 93.14) - 1.0).abs() < 0.02,
        "Thermal neutrino density must approach the standard non-relativistic conversion"
    );

    let relativistic_density = massive_neutrino_density(&planck, 1.0e-3);
    let massless_reference = massive_neutrino_density(&massless, 1.0e-3);
    assert!(
        relativistic_density / massless_reference < 1.01,
        "Neutrinos must approach their massless density well before the non-relativistic transition"
    );
    assert!(
        massive_neutrino_density(&planck, 1.0) > massive_neutrino_density(&massless, 1.0) * 10.0,
        "Massive neutrinos must transition to a larger matter-like density today"
    );
}

#[test]
fn test_hyrec2_history_matches_upstream_reference_output() {
    let h = 0.673_583_7;
    let omega_m = 0.312_420_792_164_780_97;
    let omega_r = 9.24e-5;
    let reference_cosmology = CosmologyConfig {
        h0_km_s_mpc: 100.0 * h,
        omega_b: 0.049_414_279_790_718_8,
        omega_m,
        omega_r,
        omega_lambda: 1.0 - omega_m - omega_r,
        ..CosmologyConfig::default()
    };
    let mut history = RecombinationHistory::default();

    // Reference x_e values from HYREC-2's upstream input.dat/output_xe.dat sample.
    // The reference uses the upstream sample cosmology; the simulator adds a thermal
    // massive-neutrino background and AlterBBN helium yields, so allow for input differences.
    let reference_points: [(f64, f64, f64); 4] = [
        (2_500.0, 1.073_537_667_5, 0.03),
        (1_600.0, 0.994_404_032_01, 0.03),
        (1_090.0, 0.131_549_765_13, 0.05),
        (800.0, 0.003_548_988_689_2, 0.08),
    ];
    for (redshift, reference_xe, relative_tolerance) in reference_points {
        let (xe, _) = history
            .sample(redshift, &reference_cosmology)
            .expect("HYREC-2 must reproduce its upstream reference history");
        let tolerance = (reference_xe * relative_tolerance).max(1.0e-5_f64);
        assert!(
            (xe - reference_xe).abs() <= tolerance,
            "HYREC-2 reference mismatch at z={redshift}: expected {reference_xe}, got {xe}"
        );
    }
}

#[test]
fn test_big_bang_ecs_forms_pop3_dcbh_little_red_dots_and_zoom_handoff() {
    let mut app = crate::create_simulation_test_app();
    app.world_mut()
        .write_message(LoadScenarioEvent(ScenarioPreset::BigBangCosmology));
    app.update();

    assert_eq!(
        app.world().resource::<ActiveScenarioState>().current_preset,
        ScenarioPreset::BigBangCosmology
    );
    let init_cosmo = app.world().resource::<CosmologyState>();
    assert!(init_cosmo.active);
    assert!(
        init_cosmo.universe_visual_radius <= 250.0,
        "Big Bang must start near a pinpoint singularity, got R={}",
        init_cosmo.universe_visual_radius
    );

    // Step through Pop-III Dawn (z ~ 18.5) first so Pop-III stars ignite and produce Lyman-Werner J_21
    app.world_mut()
        .write_message(CosmologyJumpEpochEvent(CosmologyEpoch::CosmicDawnPopIII));
    for _ in 0..3 {
        app.update();
    }
    let pop3_count = app.world().resource::<CosmologyState>().pop3_count;
    assert!(
        pop3_count >= 1,
        "Pop-III Dawn must ignite at least one Population III halo, got {pop3_count}"
    );

    // Advance into the JWST Little Red Dot era (z ~ 7.0) and step super-Eddington accretion
    app.world_mut()
        .write_message(CosmologyJumpEpochEvent(CosmologyEpoch::LittleRedDotEra));
    for _ in 0..8 {
        app.update();
    }

    let cosmo = app.world().resource::<CosmologyState>();
    assert!(
        cosmo.universe_visual_radius > 25_000.0,
        "Universe must expand to grand 40,000-unit scale by Little Red Dot era, got R={}",
        cosmo.universe_visual_radius
    );
    assert!(
        cosmo.lrd_count >= 2,
        "Planck 2018 cosmology with Lyman-Werner DCBH must form >= 2 isolated Little Red Dots, got {}",
        cosmo.lrd_count
    );

    let mut found_lrd: Option<(f64, f64, f64, f64)> = None;
    let mut lrd_positions = Vec::new();
    let mut max_lrd_radius = 0.0_f64;
    let orbiting_star_count;
    {
        let world = app.world_mut();
        let mut q = world.query::<(
            &CelestialBody,
            &SimPosition,
            &protostellar::simulation::components::Radius,
            &CosmologicalSeedTelemetry,
            &BlackHoleStarState,
        )>();
        for (body, pos, rad, tele, bhs) in q.iter(world) {
            if body.body_type == BodyType::QuasiStar && tele.is_little_red_dot {
                lrd_positions.push(pos.0);
                max_lrd_radius = max_lrd_radius.max(rad.0);
                found_lrd = Some((
                    bhs.black_hole_mass_solar,
                    bhs.cocoon_mass_solar,
                    tele.birth_redshift,
                    tele.host_halo_mass_solar,
                ));
            }
        }
        let mut star_q =
            world.query::<&protostellar::simulation::cosmology::ProtogalacticOrbitStar>();
        orbiting_star_count = star_q.iter(world).count();
    }
    assert!(
        max_lrd_radius > 0.0 && max_lrd_radius <= 60.0,
        "Little Red Dots must keep compact core radii (<=60 units), got {max_lrd_radius:.1}"
    );
    assert!(
        orbiting_star_count >= 12,
        "Protogalactic stars must spawn orbiting around Little Red Dots & SMBHs, got {orbiting_star_count}"
    );
    let mut octant_mask = 0u8;
    for h in &app.world().resource::<CosmologyState>().halos {
        let oct = u8::from(h.comoving_pos.x >= 0.0)
            | (u8::from(h.comoving_pos.y >= 0.0) << 1)
            | (u8::from(h.comoving_pos.z >= 0.0) << 2);
        octant_mask |= 1u8 << oct;
    }
    assert_eq!(
        octant_mask.count_ones(),
        8,
        "Cosmological halos must populate all 8 3D octants of the Cosmic Web"
    );
    assert!(
        lrd_positions.len() >= 2,
        "Multiple Little Red Dots must remain distinct instead of merging into one black hole"
    );
    for i in 0..lrd_positions.len() {
        for j in (i + 1)..lrd_positions.len() {
            let sep = lrd_positions[i].distance(lrd_positions[j]);
            assert!(
                sep >= 4_000.0,
                "Little Red Dots must keep separate galactic domains (>=4000 units), got {sep:.1}"
            );
        }
    }
    let (bh_m, coc_m, z_birth, halo_m) =
        found_lrd.expect("Must spawn a QuasiStar entity with CosmologicalSeedTelemetry for LRD");
    assert!(
        bh_m >= 4.0e4,
        "Direct-Collapse Little Red Dot BH seed must be >= 4e4 M_sun, got {bh_m}"
    );

    // Verify one-click zoom handoff into 60 AU system-scale LittleRedDot preserves evolved masses
    app.world_mut().write_message(ZoomIntoLittleRedDotEvent {
        bh_mass_solar: bh_m,
        cocoon_mass_solar: coc_m,
        birth_redshift: z_birth,
        host_halo_mass_solar: halo_m,
    });
    app.update();
    app.update();

    assert_eq!(
        app.world().resource::<ActiveScenarioState>().current_preset,
        ScenarioPreset::LittleRedDot
    );
    let world = app.world_mut();
    let mut bhs_q = world.query::<&BlackHoleStarState>();
    let zoomed = bhs_q
        .iter(world)
        .next()
        .expect("Zoomed LittleRedDot scenario must contain a BlackHoleStarState");
    assert!(
        (zoomed.black_hole_mass_solar - bh_m).abs() < 500.0,
        "Zoomed Little Red Dot must carry over BH core mass ({bh_m}), got {}",
        zoomed.black_hole_mass_solar
    );
}

#[test]
fn test_cosmology_parameter_sensitivity_lw_off_and_high_dark_energy_freezeout() {
    // 1. Disabling Lyman-Werner efficiency prevents Heavy DCBH formation (shifts to Cluster Medium)
    let mut app_no_lw = crate::create_simulation_test_app();
    app_no_lw
        .world_mut()
        .resource_mut::<CosmologyConfig>()
        .lyman_werner_efficiency = 0.0;
    app_no_lw
        .world_mut()
        .write_message(LoadScenarioEvent(ScenarioPreset::BigBangCosmology));
    app_no_lw.update();
    app_no_lw
        .world_mut()
        .write_message(CosmologyJumpEpochEvent(CosmologyEpoch::LittleRedDotEra));
    for _ in 0..4 {
        app_no_lw.update();
    }
    let st_no_lw = app_no_lw.world().resource::<CosmologyState>();
    assert_eq!(
        st_no_lw.lrd_count, 0,
        "Disabling Lyman-Werner H2 suppression must prevent Heavy DCBH Little Red Dots"
    );
    assert!(
        st_no_lw.medium_seed_bh_count > 0,
        "Without Lyman-Werner suppression, major halos should fragment into Cluster Medium seeds"
    );

    // 2. Extreme Dark Energy (Omega_Lambda = 1.7, Omega_m = 0.05) freezes out structure growth
    let mut app_de = crate::create_simulation_test_app();
    {
        let mut cfg = app_de.world_mut().resource_mut::<CosmologyConfig>();
        cfg.omega_m = 0.05;
        cfg.omega_b = 0.01;
        cfg.omega_lambda = 1.70;
    }
    app_de
        .world_mut()
        .write_message(LoadScenarioEvent(ScenarioPreset::BigBangCosmology));
    app_de.update();
    app_de
        .world_mut()
        .write_message(CosmologyJumpEpochEvent(CosmologyEpoch::LittleRedDotEra));
    for _ in 0..4 {
        app_de.update();
    }
    let st_de = app_de.world().resource::<CosmologyState>();
    assert_eq!(
        st_de.lrd_count, 0,
        "Runaway Dark Energy freeze-out must suppress Little Red Dot collapse"
    );
    assert_eq!(
        st_de
            .halos
            .iter()
            .filter(
                |h| h.has_spawned && h.seed_channel == SmhbSeedChannel::LymanWernerDirectCollapse
            )
            .count(),
        0
    );
}

#[test]
fn test_camera_framing_radius_handles_giant_and_tiny_bodies_without_panic() {
    let config = protostellar::simulation::resources::SimulationConfig::default();
    let gas_comp = protostellar::simulation::components::Composition {
        silicate_frac: 0.01,
        ice_frac: 0.0,
        metal_frac: 0.0,
        gas_frac: 0.99,
        organics_frac: 0.0,
    };

    // Giant cosmological Little Red Dot / SMBH (radius > 178.57 AU previously panicked in clamp)
    let giant_frame =
        protostellar::rendering::bodies::scaling::compute_close_view_camera_framing_radius(
            620.0,
            BodyType::QuasiStar,
            1.0e7,
            Some(&gas_comp),
            None,
            true,
            15_000.0,
            8_500.0,
            &config,
        );
    assert!(
        giant_frame.is_finite() && giant_frame >= 620.0 * 1.4,
        "Giant body framing must be finite and outside body radius, got {giant_frame}"
    );

    // Tiny gas-rich body with atmosphere stripping enabled (previously risked min > max clamp)
    let tiny_frame =
        protostellar::rendering::bodies::scaling::compute_close_view_camera_framing_radius(
            1e-8,
            BodyType::GasGiant,
            1e-9,
            Some(&gas_comp),
            None,
            false,
            1.0,
            1.0,
            &config,
        );
    assert!(
        tiny_frame.is_finite() && tiny_frame > 0.0,
        "Tiny stripped body framing must be finite and positive, got {tiny_frame}"
    );
}

#[test]
fn cosmology_ionization_plot_bins_capture_recombination_and_reionization() {
    use protostellar::game::ui::cosmology_diagnostics::{
        IONIZATION_PLOT_BINS, redshift_to_curve_bin, sample_ionization_curve_bins,
    };
    use protostellar::simulation::cosmology::{CosmologyConfig, RecombinationHistory};

    let config = CosmologyConfig::planck_2018();
    let mut history = RecombinationHistory::default();
    let (heights, zs) = sample_ionization_curve_bins(&mut history, &config);

    // Left edge is primordial plasma (z=3000, high x_e -> tall bar)
    assert!(
        heights[0] > 0.90,
        "Primordial bin should be near 1.0, got {}",
        heights[0]
    );
    // Middle Dark Ages bin (z ~ 80..120) must be a deep trough
    let dark_bin = redshift_to_curve_bin(100.0);
    assert!(
        heights[dark_bin] < 0.25,
        "Dark Ages bin (z~{:.0}) should be a low trough, got {}",
        zs[dark_bin],
        heights[dark_bin]
    );
    // Right edge (z=0, after H & He III reionization) must rise back near 1.0
    assert!(
        heights[IONIZATION_PLOT_BINS - 1] > 0.90,
        "Reionized z=0 bin should rise back >0.9, got {}",
        heights[IONIZATION_PLOT_BINS - 1]
    );
    // Cursor mapping must be monotonic from high z (bin 0) to z=0 (last bin)
    assert_eq!(redshift_to_curve_bin(3000.0), 0);
    assert_eq!(redshift_to_curve_bin(0.0), IONIZATION_PLOT_BINS - 1);
    assert!(redshift_to_curve_bin(1090.0) < redshift_to_curve_bin(100.0));
    assert!(redshift_to_curve_bin(100.0) < redshift_to_curve_bin(7.7));
}

#[test]
fn test_cmb_cl_acoustic_peaks_respond_to_baryons_curvature_and_reionization() {
    use protostellar::simulation::cosmology::{
        cmb_multipole_to_bin, compute_cmb_acoustic_summary, compute_cmb_tt_dl_uk2,
        sample_cmb_cl_bins,
    };

    let planck = CosmologyConfig::planck_2018();
    let (heights, ells, summary) = sample_cmb_cl_bins(&planck);

    assert!(
        (1080.0..=1100.0).contains(&summary.z_star),
        "Planck z_* should be ~1090, got {:.2}",
        summary.z_star
    );
    assert!(
        (285.0..=320.0).contains(&summary.ell_acoustic),
        "Planck acoustic scale l_A should be ~301.5, got {:.1}",
        summary.ell_acoustic
    );
    assert!(
        (205.0..=238.0).contains(&summary.ell_first_peak),
        "Planck first acoustic peak l_1 should be ~220, got {:.1}",
        summary.ell_first_peak
    );

    let peak1_bin = cmb_multipole_to_bin(summary.ell_first_peak);
    let trough1_bin = cmb_multipole_to_bin(summary.ell_first_peak + 0.5 * summary.ell_acoustic);
    let silk_tail_bin = heights.len() - 1;
    assert!(
        heights[peak1_bin] > heights[0] * 2.2 && heights[peak1_bin] > heights[trough1_bin] * 1.8,
        "First acoustic peak (bin {peak1_bin}, l={:.0}) must tower over Sachs-Wolfe plateau and 1st trough",
        ells[peak1_bin]
    );
    assert!(
        heights[silk_tail_bin] < heights[peak1_bin] * 0.25,
        "Silk damping must strongly suppress the high-l tail (l=2200)"
    );

    // 1. Increasing baryon density Omega_b must boost odd-to-even peak ratio (D_l1 / D_l2)
    let low_baryon = CosmologyConfig {
        omega_b: 0.025,
        ..planck
    };
    let high_baryon = CosmologyConfig {
        omega_b: 0.085,
        ..planck
    };
    let sum_lo = compute_cmb_acoustic_summary(&low_baryon);
    let sum_hi = compute_cmb_acoustic_summary(&high_baryon);
    let ratio_lo = compute_cmb_tt_dl_uk2(sum_lo.ell_first_peak, &low_baryon, &sum_lo)
        / compute_cmb_tt_dl_uk2(
            sum_lo.ell_first_peak + sum_lo.ell_acoustic,
            &low_baryon,
            &sum_lo,
        );
    let ratio_hi = compute_cmb_tt_dl_uk2(sum_hi.ell_first_peak, &high_baryon, &sum_hi)
        / compute_cmb_tt_dl_uk2(
            sum_hi.ell_first_peak + sum_hi.ell_acoustic,
            &high_baryon,
            &sum_hi,
        );
    assert!(
        ratio_hi > ratio_lo * 1.25,
        "Higher Omega_b must raise the 1st-to-2nd acoustic peak ratio: low={ratio_lo:.2}, high={ratio_hi:.2}"
    );

    // 2. Spatial curvature shifts acoustic peak multipoles (open -> higher l_1; closed -> lower l_1)
    let open_universe = CosmologyConfig {
        omega_m: 0.20,
        omega_lambda: 0.30,
        ..planck
    };
    let closed_universe = CosmologyConfig {
        omega_m: 0.55,
        omega_lambda: 0.75,
        ..planck
    };
    let sum_open = compute_cmb_acoustic_summary(&open_universe);
    let sum_closed = compute_cmb_acoustic_summary(&closed_universe);
    assert!(
        sum_open.ell_first_peak > summary.ell_first_peak
            && sum_closed.ell_first_peak < summary.ell_first_peak,
        "Open curvature must shift l_1 to higher multipole ({:.1}) and closed to lower ({:.1}) vs flat ({:.1})",
        sum_open.ell_first_peak,
        sum_closed.ell_first_peak,
        summary.ell_first_peak
    );

    // 3. Earlier reionization increases optical depth tau and damps sub-horizon acoustic peak D_l1
    let early_reion = CosmologyConfig {
        reionization_midpoint_redshift: 14.0,
        ..planck
    };
    let sum_early = compute_cmb_acoustic_summary(&early_reion);
    assert!(sum_early.tau_reion > summary.tau_reion);
    let dl1_planck = compute_cmb_tt_dl_uk2(summary.ell_first_peak, &planck, &summary);
    let dl1_early = compute_cmb_tt_dl_uk2(sum_early.ell_first_peak, &early_reion, &sum_early);
    assert!(
        dl1_early < dl1_planck,
        "Higher reionization optical depth must damp sub-horizon CMB peak power ({dl1_early:.1} < {dl1_planck:.1})"
    );
}

#[test]
fn test_matter_power_spectrum_pk_turnover_tilt_and_neutrino_suppression() {
    use protostellar::simulation::cosmology::{
        comoving_horizon_wavenumber_k_h_mpc, compute_matter_power_pk, matter_wavenumber_k_to_bin,
        sample_matter_pk_bins,
    };

    let planck = CosmologyConfig::planck_2018();
    let (heights, _ks, k_peak) = sample_matter_pk_bins(&planck);
    assert!(
        (0.010..=0.030).contains(&k_peak),
        "Planck matter-radiation equality turnover peak k_eq should be ~0.016 h/Mpc, got {k_peak:.4}"
    );
    let peak_bin = matter_wavenumber_k_to_bin(k_peak);
    assert!(
        heights[peak_bin] > heights[0] && heights[peak_bin] > heights[heights.len() - 1],
        "Matter P(k) must rise to k_eq and fall off on small scales"
    );

    // Massive neutrino free-streaming suppresses small-scale P(k=2 h/Mpc) while sparing k=1e-3 h/Mpc
    let massless_nu = CosmologyConfig {
        sum_neutrino_mass_ev: 0.0,
        ..planck
    };
    let heavy_nu = CosmologyConfig {
        sum_neutrino_mass_ev: 0.60,
        ..planck
    };
    let large_scale_ratio =
        compute_matter_power_pk(1.0e-3, &heavy_nu) / compute_matter_power_pk(1.0e-3, &massless_nu);
    let small_scale_ratio =
        compute_matter_power_pk(2.0, &heavy_nu) / compute_matter_power_pk(2.0, &massless_nu);
    assert!(
        (large_scale_ratio - 1.0).abs() < 0.03,
        "Super-free-streaming scale P(1e-3) should be nearly unaffected by neutrino mass, ratio={large_scale_ratio:.4}"
    );
    assert!(
        small_scale_ratio < 0.72,
        "0.60 eV neutrinos must strongly suppress small-scale P(2.0), got ratio={small_scale_ratio:.4}"
    );

    // Blue primordial spectral tilt n_s increases small-to-large scale power ratio
    let red_tilt = CosmologyConfig {
        spectral_index_ns: 0.90,
        ..planck
    };
    let blue_tilt = CosmologyConfig {
        spectral_index_ns: 1.10,
        ..planck
    };
    let ratio_red =
        compute_matter_power_pk(1.0, &red_tilt) / compute_matter_power_pk(0.002, &red_tilt);
    let ratio_blue =
        compute_matter_power_pk(1.0, &blue_tilt) / compute_matter_power_pk(0.002, &blue_tilt);
    assert!(
        ratio_blue > ratio_red * 2.5,
        "Blue spectral tilt must boost high-k to low-k P(k) ratio"
    );

    // Horizon wavenumber shrinks monotonically as the universe expands from recombination to z=0
    let k_h_recomb = comoving_horizon_wavenumber_k_h_mpc(1090.0, &planck);
    let k_h_dawn = comoving_horizon_wavenumber_k_h_mpc(15.0, &planck);
    let k_h_today = comoving_horizon_wavenumber_k_h_mpc(0.0, &planck);
    assert!(k_h_recomb > k_h_dawn && k_h_dawn > k_h_today);
}
