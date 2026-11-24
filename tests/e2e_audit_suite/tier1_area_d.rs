#[test]
fn tier1_area_d_all_shaders_naga_compile_and_nan_bloom_safety() {
    let shader_dir = Path::new("assets/shaders");
    let mut wesl_count = 0usize;
    let mut wgsl_count = 0usize;
    let mut entries: Vec<_> = std::fs::read_dir(shader_dir)
        .expect("assets/shaders exists")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    entries.sort();

    for path in entries {
        match path.extension().and_then(|s| s.to_str()) {
            Some("wesl") => {
                compile_and_validate_wesl_file(&path);
                wesl_count += 1;
            }
            Some("wgsl") => {
                let src = std::fs::read_to_string(&path).expect("read wgsl");
                validate_wgsl_str(&src, &path.to_string_lossy());
                wgsl_count += 1;
            }
            _ => {}
        }
    }
    assert!(
        wesl_count >= 18,
        "Expected >= 18 .wesl shaders, found {wesl_count}"
    );
    assert!(
        wgsl_count >= 7,
        "Expected >= 7 .wgsl shaders, found {wgsl_count}"
    );

    // F19 NaN/zero-length normalize & blackbody domain safety guards.
    let guarded_wesls = [
        "assets/shaders/comet_tail.wesl",
        "assets/shaders/relativistic_jet.wesl",
        "assets/shaders/roche_stream.wesl",
        "assets/shaders/planetary_rings.wesl",
        "assets/shaders/planetary_shield.wesl",
    ];
    for p in guarded_wesls {
        let src = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{p}: {e}"));
        let has_zero_len_guard =
            src.contains("length(") || src.contains("dot(") || src.contains("safe_normalize");
        assert!(
            has_zero_len_guard && !src.contains("normalize(comet.anti_solar_and_lag.xyz);"),
            "{p} must guard normalize() calls against zero-length vectors to prevent HDR bloom NaN"
        );
    }

    let blackbody_src = std::fs::read_to_string("src/rendering/shaders/blackbody.wesl")
        .expect("read blackbody.wesl");
    assert!(
        blackbody_src.contains("max(1.0 + beta_los") || blackbody_src.contains("clamp(beta_los"),
        "blackbody.wesl must clamp beta_los > -1.0 before sqrt((1 + beta_los)/(1 - beta_los))"
    );
}

#[test]
fn tier1_area_d_nbody_galaxy_32_body_mass_sort_and_probe_exclusion() {
    let mut bodies = Vec::new();
    // 5 high-mass SpaceProbe decoys that must be excluded.
    for i in 0..5 {
        bodies.push((
            "Decoy Probe",
            BodyType::Asteroid,
            DVec3::new(f64::from(i), 0.0, 0.0),
            DVec3::ZERO,
            1.0e9,
            true,
        ));
    }
    // 40 real bodies with ascending mass from 1.0 to 40.0 (heaviest are 9.0..=40.0).
    for i in 1..=40 {
        bodies.push((
            "Galaxy Body",
            if i >= 39 {
                BodyType::BlackHole
            } else {
                BodyType::YellowDwarf
            },
            DVec3::new(f64::from(i) * 100.0, 0.0, 0.0),
            DVec3::ZERO,
            f64::from(i) * 1.0e5,
            false,
        ));
    }

    let extracted = run_galaxy_extract_with_bodies(bodies);
    assert_eq!(extracted.num_massive_bodies, 32);
    // All 5 decoy probes (mass 1e9) must be excluded, and top 32 masses must include 4.0e6 down to 9.0e5.
    let min_mass = extracted
        .massive_bodies
        .iter()
        .take(32)
        .map(|b| b.pos_mass[3])
        .fold(f32::INFINITY, f32::min);
    let max_mass = extracted
        .massive_bodies
        .iter()
        .take(32)
        .map(|b| b.pos_mass[3])
        .fold(0.0_f32, f32::max);
    assert!(
        max_mass < 1.0e8,
        "SpaceProbe entities must be excluded from galaxy GPU massive_bodies (max_mass={max_mass})"
    );
    assert!(
        min_mass >= 8.5e5,
        "nbody_galaxy must sort bodies descending by mass before take(32) (min_mass={min_mass})"
    );
}

#[test]
fn tier1_area_d_gmc_fluid_sink_nan_clamp_and_particle_pipeline_precision() {
    let p_pos = SimPosition(DVec3::new(10.0, 0.0, 0.0));
    let p_mass = Mass(10.0);
    let p_lum_nan = Luminosity(f64::NAN);
    let p_lum_ok = Luminosity(25.0);
    let p_ign = IgnitionState {
        is_ignited: true,
        fusion_fraction: 1.0,
        ..default()
    };
    let star_body = CelestialBody {
        name: "Protostar".to_string(),
        body_type: BodyType::BlueSupergiant,
    };

    let (sinks, count) = build_gmc_sinks([
        (&p_pos, &p_mass, &p_lum_nan, Some(&p_ign), &star_body),
        (&p_pos, &p_mass, &p_lum_ok, Some(&p_ign), &star_body),
    ]);
    assert_eq!(count, 2);
    for sink in sinks.iter().take(2) {
        assert!(
            sink.radiation_pressure_factor.is_finite()
                && sink.radiation_pressure_factor >= 0.0
                && sink.sink_radius_au.is_finite(),
            "build_gmc_sinks must clamp NaN luminosity instead of propagating NaN: {sink:?}"
        );
    }

    let r_pull = compute_gpu_pull_base_radius(false, 500_000, 35.0);
    assert!(r_pull.is_finite() && r_pull > 0.0);

    let pipeline_src =
        std::fs::read_to_string("src/gpu/particle_pipeline.rs").expect("read particle_pipeline.rs");
    assert!(
        pipeline_src.contains("DMat4"),
        "particle_pipeline.rs must compute clip_from_sim in DMat4 double precision"
    );
}

#[test]
fn tier1_area_d_sub_roche_moon_orthogonal_tangent_velocity() {
    type BuilderSys<'w, 's> = (
        Commands<'w, 's>,
        ResMut<'w, NotificationToast>,
        ResMut<'w, PlayerInteractionState>,
        Query<'w, 's, &'static mut PanOrbitCamera>,
        SelectedWorldQuery<'w, 's>,
    );
    let mut world = World::new();
    world.init_resource::<NotificationToast>();
    world.init_resource::<PlayerInteractionState>();

    let p_pos = DVec3::new(5.2, 0.0, 0.0);
    let p_vel = DVec3::new(1.5, 0.0, 2.75);
    let p_mass = JUPITER_MASS_SOLAR;
    let parent = world
        .spawn((
            CelestialBody {
                name: "Jupiter".to_string(),
                body_type: BodyType::GasGiant,
            },
            Mass(p_mass),
            Radius(0.000_477),
            SimPosition(p_pos),
            SimVelocity(p_vel),
            Composition::solar_gas(),
        ))
        .id();
    world
        .resource_mut::<PlayerInteractionState>()
        .selected_entity = Some(parent);

    let mut builder_state = PlanetBuilderState::default();
    let mut ss: SystemState<BuilderSys> = SystemState::new(&mut world);
    {
        let (mut commands, mut toast, mut player_state, mut cam_q, sel_q) =
            ss.get_mut(&mut world).expect("builder system state");
        let handled = handle_builder_action(
            &UiButtonAction::SpawnSubRocheMoon,
            &mut builder_state,
            &mut toast,
            1.0,
            &mut player_state,
            &mut cam_q,
            &sel_q,
            &mut commands,
        );
        assert!(handled);
    }
    ss.apply(&mut world);

    let mut q = world.query::<(&CelestialBody, &SimPosition, &SimVelocity, &SatelliteOf)>();
    let moon = q
        .iter(&world)
        .find(|(b, ..)| b.body_type == BodyType::Moon)
        .expect("Sub-Roche moon spawned");
    let rel_pos = moon.1.0 - p_pos;
    let rel_vel = moon.2.0 - p_vel;
    let dot_norm = rel_pos.normalize().dot(rel_vel.normalize()).abs();
    let v_circ = (G_ASTRO * p_mass / rel_pos.length()).sqrt();
    assert!(
        dot_norm < 1e-6,
        "Sub-Roche moon velocity must be orthogonal to radial offset (dot={dot_norm})"
    );
    assert!(
        (rel_vel.length() - v_circ).abs() / v_circ < 1e-3,
        "Sub-Roche moon speed ({}) must match circular speed ({v_circ})",
        rel_vel.length()
    );
}

#[test]
fn tier1_area_d_ui_presets_completeness_and_scenario_pulsar_spin() {
    type ScenSys<'w, 's> = (
        Commands<'w, 's>,
        MessageWriter<'w, LoadScenarioEvent>,
        ResMut<'w, NotificationToast>,
        Query<'w, 's, &'static mut BlackHoleStarState>,
        ResMut<'w, PlayerInteractionState>,
        Query<'w, 's, &'static mut PanOrbitCamera>,
    );
    assert!(
        SCENARIOS.len() >= 15,
        "UI presets_panel::SCENARIOS must cover all 15 ScenarioPreset variants, got {}",
        SCENARIOS.len()
    );
    assert!(
        SCENARIOS
            .iter()
            .any(|(a, ..)| *a == UiButtonAction::LoadScenarioRelativisticBinary),
        "SCENARIOS must include RelativisticBinary"
    );
    assert!(
        SCENARIOS.iter().any(|(_, title, desc, ..)| {
            title.to_ascii_lowercase().contains("tidal")
                || desc.to_ascii_lowercase().contains("tidal")
        }),
        "SCENARIOS must include TidalDisruptionEvent"
    );

    let mut world = World::new();
    world.init_resource::<NotificationToast>();
    world.init_resource::<PlayerInteractionState>();
    world.init_resource::<Messages<LoadScenarioEvent>>();

    let mut ss: SystemState<ScenSys> = SystemState::new(&mut world);
    {
        let (mut commands, mut load_ev, mut toast, mut q_bhs, mut player_state, mut cam_q) =
            ss.get_mut(&mut world).expect("scenario system state");
        let handled = handle_scenario_action(
            &UiButtonAction::TriggerGmcSupernovaShock,
            &mut load_ev,
            &mut toast,
            &mut q_bhs,
            &mut commands,
            &mut player_state,
            &mut cam_q,
        );
        assert!(handled);
    }
    ss.apply(&mut world);

    let mut q = world.query::<(
        Entity,
        &CelestialBody,
        &SpinState,
        Option<&PulsarGlitchState>,
    )>();
    let pulsar = q
        .iter(&world)
        .find(|(_, b, ..)| b.body_type == BodyType::Pulsar)
        .expect("TriggerGmcSupernovaShock must spawn Pulsar");
    assert!(
        pulsar.3.is_some(),
        "Spawned Pulsar from TriggerGmcSupernovaShock must have PulsarGlitchState"
    );
    // SpinState spin_vector should match axial tilt (not hardcoded unit Y ignoring 15 deg tilt).
    let tilt_cos = pulsar.2.spin_vector.normalize().y;
    let expected_cos = pulsar.2.axial_tilt_degrees.to_radians().cos();
    assert!(
        (tilt_cos - expected_cos).abs() < 0.02,
        "Pulsar SpinState spin_vector must match axial_tilt_degrees ({expected_cos:.4}), got cos={tilt_cos:.4}"
    );
}

// ============================================================================
// TIER 2 — Boundary & Corner Cases (20 Tests across Areas A–D)
// ============================================================================
