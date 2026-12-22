//! Scientific accuracy & end-to-end ECS regression tests for `ScenarioPreset::BigBangCosmology`.

use protostellar::simulation::components::{
    BlackHoleStarState, BodyType, CelestialBody, SimPosition,
};
use protostellar::simulation::cosmology::{
    CosmologicalSeedTelemetry, CosmologyConfig, CosmologyEpoch, CosmologyJumpEpochEvent,
    CosmologyState, SmhbSeedChannel, ZoomIntoLittleRedDotEvent,
    closed_universe_turnaround_scale_factor, compute_bbn_abundances, compute_recombination_state,
    compute_starobinsky_inflation, cosmic_age_at_redshift_gyr, hubble_km_s_mpc,
    scale_factor_from_cosmic_seconds,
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
    assert!((efolds_end - 60.0).abs() < 1e-6 && eps_end >= 0.99 && r_end < 0.01);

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
fn test_bbn_abundances_and_saha_recombination_benchmarks() {
    let planck = CosmologyConfig::planck_2018();
    let (x_h, y_p, d_h, li7_h) = compute_bbn_abundances(planck.omega_b_h2());
    assert!(
        (0.242..=0.252).contains(&y_p),
        "Planck 2018 BBN He-4 mass fraction Y_p should be ~0.247, got {y_p}"
    );
    assert!((x_h + y_p - 1.0).abs() < 1e-9);
    assert!(
        (2.2e-5..=2.9e-5).contains(&d_h),
        "Planck 2018 BBN D/H should be ~2.53e-5, got {d_h:.3e}"
    );
    assert!(li7_h > 1.0e-10);

    // Higher baryon density must monotonically burn more deuterium (lower D/H)
    let (_, _, d_h_high_baryon, _) = compute_bbn_abundances(planck.omega_b_h2() * 1.5);
    assert!(
        d_h_high_baryon < d_h,
        "Increasing Omega_b must decrease primordial D/H"
    );

    // Saha/Peebles recombination transition around z ~ 1090 (T ~ 2970 K)
    let (xe_pre, tau_pre, _) = compute_recombination_state(1600.0, &planck);
    let (xe_post, tau_post, r_s) = compute_recombination_state(800.0, &planck);
    assert!(
        xe_pre > 0.90 && tau_pre > 5.0,
        "Pre-recombination plasma must be ionized & opaque"
    );
    assert!(
        xe_post < 0.01 && tau_post < 0.5,
        "Post-recombination universe must be transparent: xe={xe_post}, tau={tau_post}"
    );
    assert!(
        (130.0..=165.0).contains(&r_s),
        "Comoving BAO sound horizon r_s should be ~144-147 cMpc, got {r_s:.1}"
    );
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
