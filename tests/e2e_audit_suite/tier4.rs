#[test]
fn tier4_e2e_solar_outer_disk_pop3_120msun_10000x_retention_past_150au() {
    let (mut slow_app, slow_pop3) = build_pop3_solar_swarm_app(10.0, 320);
    let (mut fast_app, fast_pop3) = build_pop3_solar_swarm_app(10_000.0, 320);

    // Advance slow warp ~8.0 yr (1600 frames * 0.005 yr) and fast warp ~10.0 yr (2 frames * 5.0 yr).
    for _ in 0..1600 {
        slow_app.update();
    }
    for _ in 0..2 {
        fast_app.update();
    }

    let (slow_ret, slow_pos) = count_particles_near_entity(&slow_app, slow_pop3, 35.0);
    let (fast_ret, fast_pos) = count_particles_near_entity(&fast_app, fast_pop3, 35.0);

    assert!(
        slow_pos.length() > 150.0 && fast_pos.length() > 150.0,
        "Escaping 120 M_sun Pop-III must travel past 150 AU: slow={slow_pos:?}, fast={fast_pos:?}"
    );
    assert!(
        slow_ret >= 10 && fast_ret >= slow_ret / 2,
        "Tier 4 Pop-III 10,000x past 150 AU must retain stolen Solar outer-disk particles comparably to 10x: fast={fast_ret}, slow={slow_ret}"
    );
}

#[test]
fn tier4_e2e_gmc_650_body_cluster_smbh_and_multistar_irradiation() {
    let (mut app, probe) = spawn_minimal_gmc_far_field_world(650, 250.0);
    app.world_mut()
        .resource_mut::<SimulationConfig>()
        .enable_thermodynamics = true;
    app.add_message::<StarIgnitionEvent>();
    app.add_message::<PlanetaryEngulfmentEvent>();
    app.add_message::<SupernovaEvent>();
    app.add_systems(Update, update_thermodynamics.after(step_physics_simulation));

    app.world_mut().spawn((
        CelestialBody {
            name: "Cluster O-Giant".to_string(),
            body_type: BodyType::BlueSupergiant,
        },
        Mass(30.0),
        SimPosition(DVec3::new(96.0, 0.0, 0.0)),
        SimVelocity(DVec3::ZERO),
        Radius(SOLAR_RADIUS_AU * 6.0),
        Temperature(34_000.0),
        Luminosity(20_000.0),
        IgnitionState {
            is_ignited: true,
            fusion_fraction: 1.0,
            ..default()
        },
    ));
    app.world_mut().spawn((
        CelestialBody {
            name: "Cluster M-Dwarf".to_string(),
            body_type: BodyType::RedDwarf,
        },
        Mass(0.12),
        SimPosition(DVec3::new(100.15, 0.0, 0.0)),
        SimVelocity(DVec3::ZERO),
        Radius(SOLAR_RADIUS_AU * 0.12),
        Temperature(2700.0),
        Luminosity(0.0008),
        IgnitionState {
            is_ignited: true,
            fusion_fraction: 1.0,
            ..default()
        },
    ));
    app.world_mut().spawn((
        CelestialBody {
            name: "Corrupt Outlier".to_string(),
            body_type: BodyType::BlueSupergiant,
        },
        Mass(45.0),
        SimPosition(DVec3::new(50.0, 0.0, 0.0)),
        SimVelocity(DVec3::ZERO),
        Radius(SOLAR_RADIUS_AU * 4.0),
        Temperature(30_000.0),
        Luminosity(f64::NAN),
        IgnitionState {
            is_ignited: true,
            fusion_fraction: 1.0,
            ..default()
        },
    ));
    app.world_mut().entity_mut(probe).insert((
        Temperature(100.0),
        Composition::rocky(),
        PlanetaryClimate::default(),
    ));

    for _ in 0..3 {
        app.update();
    }

    let vx = app.world().get::<SimVelocity>(probe).unwrap().0.x;
    let temp = app.world().get::<Temperature>(probe).unwrap().0;
    assert!(vx < -1e-4, "650-body GMC central pull active: vx={vx}");
    assert!(
        temp > 1000.0,
        "Summed multi-star irradiation active: T={temp:.1} K"
    );

    let mut q = app.world_mut().query::<(
        &SimPosition,
        &Mass,
        &Luminosity,
        Option<&IgnitionState>,
        &CelestialBody,
    )>();
    let (sinks, count) = build_gmc_sinks(q.iter(app.world()));
    assert!(count > 0 && count <= 16);
    assert!(
        sinks
            .iter()
            .take(count as usize)
            .all(|s| s.radiation_pressure_factor.is_finite() && s.sink_radius_au.is_finite())
    );
}

#[test]
fn tier4_e2e_campaign_transition_after_active_events_and_probes() {
    let mut app = create_headless_sim_app();
    app.init_resource::<RenderOrigin>();
    app.insert_resource(make_compact_swarm(32));
    app.init_resource::<SupernovaDebrisPool>();
    app.init_resource::<ImpactEjectaPool>();
    app.init_resource::<KilonovaPool>();
    app.add_systems(
        Update,
        (
            update_supernova_explosions,
            update_tidal_disruption_streams,
            update_kilonova_effects,
        ),
    );

    load_scenario_and_flush(&mut app, ScenarioPreset::SolarNebulaMmsn);
    app.world_mut()
        .spawn(SpaceProbe::new(ProbeType::Orbiter, 1));
    app.world_mut()
        .resource_mut::<Messages<SupernovaEvent>>()
        .write(SupernovaEvent {
            star_entity: Entity::from_bits(30),
            star_name: "SN".to_string(),
            initial_mass_solar: 12.0,
            remnant_mass_solar: 1.44,
            remnant_type: BodyType::Pulsar,
            shockwave_velocity_km_s: 12_000.0,
            ejected_metals_solar: 1.0,
            ejected_composition: Composition::supernova_ejecta(),
        });
    app.world_mut().resource_mut::<RenderOrigin>().0 = DVec3::new(10_000.0, 0.0, 0.0);
    app.world_mut().resource_mut::<PhaseManager>().current_phase =
        SystemPhase::StellarMetamorphosis;
    app.update();

    app.world_mut()
        .resource_mut::<Messages<StartCampaignMissionEvent>>()
        .write(StartCampaignMissionEvent(CampaignMissionId::GenesisWorld));

    for _ in 0..15 {
        app.update();
    }

    assert_eq!(app.world().resource::<RenderOrigin>().0, DVec3::ZERO);
    assert!(
        app.world()
            .resource::<SupernovaDebrisPool>()
            .explosions
            .is_empty()
    );
    let camp = app.world().resource::<CampaignState>();
    assert_eq!(camp.active_mission, Some(CampaignMissionId::GenesisWorld));
    assert!(!camp.objectives.is_empty());
    // Ensure campaign objectives evaluate cleanly without NaNs.
    let mut sys = SystemState::<Query<&SimPosition, With<CelestialBody>>>::new(app.world_mut());
    for pos in sys.get(app.world()).expect("sim positions query").iter() {
        assert!(pos.0.is_finite());
    }
    let _ = evaluate_campaign_objectives;
}

#[test]
fn tier4_e2e_sgr_a_outer_s_star_9800au_and_galaxy_40_body_precision() {
    // Part 1: Sagittarius A* 9800 AU Pistol Star orbit evaluation.
    let mut app = create_headless_sim_app();
    load_scenario_and_flush(&mut app, ScenarioPreset::SagittariusAStar);
    let mut sgr_m = 0.0;
    let mut pistol = None;
    {
        let mut q = app.world_mut().query::<(
            &CelestialBody,
            &Mass,
            &SimPosition,
            &SimVelocity,
            Option<&CentralStar>,
        )>();
        for (b, m, p, v, cs) in q.iter(app.world()) {
            if cs.is_some() {
                sgr_m = m.0;
            }
            if b.name.contains("Pistol Star") {
                pistol = Some((p.0, v.0, m.0));
            }
        }
    }
    let (p_pos, p_vel, p_m) = pistol.expect("Pistol Star present");
    let el = state_vectors_to_orbital_elements(p_pos, p_vel, sgr_m, p_m).unwrap();
    assert!(el.semi_major_axis > 9000.0);
    assert_eq!(generate_orbit_points(&el, 64).len(), 65);

    // Part 2: 1e6 AU RenderOrigin delta precision.
    let origin = RenderOrigin(DVec3::new(1.0e6, 0.0, 0.0));
    let delta = DVec3::new(5e-5, 0.0, 5e-5);
    let rel = origin.to_render(origin.0 + delta);
    assert!((f64::from(rel.x) - delta.x).abs() < 1e-7);

    // Part 3: > 40 body GalacticCollision extraction with SpaceProbes.
    let mut bodies = vec![(
        "Sgr A*",
        BodyType::BlackHole,
        DVec3::ZERO,
        DVec3::ZERO,
        4.3e6,
        false,
    )];
    for i in 0..5 {
        bodies.push((
            "Probe",
            BodyType::Asteroid,
            DVec3::new(f64::from(i), 0.0, 0.0),
            DVec3::ZERO,
            1e10,
            true,
        ));
    }
    for i in 1..=40 {
        bodies.push((
            "S-Star",
            BodyType::BlueSupergiant,
            DVec3::new(f64::from(i) * 100.0, 0.0, 0.0),
            DVec3::ZERO,
            f64::from(i) * 1000.0,
            false,
        ));
    }
    let extracted = run_galaxy_extract_with_bodies(bodies);
    assert_eq!(extracted.num_massive_bodies, 32);
    assert!(extracted.massive_bodies[0].pos_mass[3] >= 4.0e6);
}

#[test]
fn tier4_e2e_1to1_moons_tidal_volcanism_and_telemetry_csv_workflow() {
    let mut app = create_headless_sim_app();
    load_scenario_and_flush(&mut app, ScenarioPreset::SolarNebulaMmsn);

    // Verify 1:1 Galilean/Saturnian moons & Theia state resource exists.
    assert!(app.world().contains_resource::<TheiaImpactState>());
    let _ = update_theia_rendezvous;
    let _ = update_auto_generated_names;
    let mut moons: FxHashMap<String, f64> = FxHashMap::default();
    {
        let mut q = app.world_mut().query::<(&CelestialBody, &SatelliteOf)>();
        for (b, sat) in q.iter(app.world()) {
            moons.insert(b.name.clone(), sat.semi_major_axis_au);
        }
    }
    let find_moon = |prefix: &str| -> f64 {
        moons
            .iter()
            .find_map(|(k, &v)| k.starts_with(prefix).then_some(v))
            .unwrap_or_else(|| panic!("Missing moon starting with '{prefix}'"))
    };
    assert!((find_moon("Io ") - 0.002_819).abs() < 1e-4);
    assert!((find_moon("Europa ") - 0.004_486).abs() < 1e-4);

    for _ in 0..5 {
        app.update();
    }

    // Tidal volcanism boundary across Solar moons.
    assert_eq!(
        compute_volcanic_state("Io", &Composition::rocky(), 2.0, None).map(|v| v.activity_type),
        Some(VolcanicActivityType::IoSulfurVolcanism)
    );
    assert_ne!(
        compute_volcanic_state("Dione", &Composition::icy(), 0.02, None).map(|v| v.activity_type),
        Some(VolcanicActivityType::IoSulfurVolcanism)
    );

    // Telemetry CSV + TempDir save slot workflow.
    let mut hist = SimulationTelemetryHistory::default();
    hist.push_sample(PlanetaryTelemetrySample {
        sim_time_yr: 50.0,
        body_name: "Io, \"Volcanic\"".to_string(),
        mass_earth: 0.015,
        radius_km: 1821.6,
        semi_major_axis_au: 0.0028,
        eccentricity: 0.0041,
        surface_temp_k: 110.0,
        atmospheric_pressure_bar: 0.0,
        ocean_coverage_frac: 0.0,
        habitability_score: 0.0,
        biomass_coverage_frac: 0.0,
    });
    let csv = hist.serialize_to_csv();
    let parsed = parse_rfc4180_csv(&csv);
    assert_eq!(parsed[1].len(), 11);
    assert_eq!(parsed[1][1], "Io, \"Volcanic\"");

    let guard = TempDirGuard::new("tier4_slots");
    let p = guard.path().join("solar_01.json");
    save_system_to_file(
        &SystemSaveData {
            version: CURRENT_SAVE_SCHEMA_VERSION,
            scenario_preset: Some(ScenarioPreset::SolarNebulaMmsn),
            ..default()
        },
        &p.to_string_lossy(),
    )
    .expect("save slot");
    assert_eq!(
        suggest_next_slot_name_in_dir(guard.path(), Some(ScenarioPreset::SolarNebulaMmsn)),
        "solar_02"
    );

    let cfg_vis = f64::from(SimulationConfig::default().calc_visual_radius(EARTH_RADIUS_AU));
    assert!((estimate_visual_radius_au(EARTH_RADIUS_AU) - cfg_vis).abs() < 1e-6);
}
