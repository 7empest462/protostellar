#[test]
fn tier3_pop3_escaping_solar_plus_gas_dissipation_plus_star_mass_drift_high_warp() {
    let (mut app, pop3) = build_pop3_solar_swarm_app(10_000.0, 240);
    app.world_mut().insert_resource(TimeWarp {
        multiplier: 10_000.0,
        is_paused: false,
        step_once: false,
     is_reversed: false, });
    {
        let mut sim_time = app.world_mut().resource_mut::<SimTime>();
        sim_time.elapsed_years = 50_000.0;
    }
    // Mutate central star mass drift > 0.05 (F4) and low gas scale.
    let mut star_q = app
        .world_mut()
        .query_filtered::<&mut Mass, With<CentralStar>>();
    for mut m in star_q.iter_mut(app.world_mut()) {
        m.0 = 1.12;
    }

    for _ in 0..2 {
        app.update();
    }

    let (retained, pop3_pos) = count_particles_near_entity(&app, pop3, 35.0);
    let cfg = app.world().resource::<SimulationConfig>();
    assert!(
        cfg.active_particles > 0,
        "Active particle count must remain > 0 across gas dissipation"
    );
    assert!(
        pop3_pos.length() > 140.0 && retained >= 6,
        "Escaping Pop-III past 140 AU at 10,000x with gas dissipation + star_mass drift must retain particles: pos={pop3_pos:?}, retained={retained}"
    );
}

#[test]
fn tier3_gmc_650_bodies_plus_multi_star_thermo_plus_far_field_plus_fluid_sinks() {
    let (mut app, probe) = spawn_minimal_gmc_far_field_world(650, 100.0);
    app.world_mut()
        .resource_mut::<SimulationConfig>()
        .enable_thermodynamics = true;
    app.add_message::<StarIgnitionEvent>();
    app.add_message::<PlanetaryEngulfmentEvent>();
    app.add_message::<SupernovaEvent>();
    app.add_systems(Update, update_thermodynamics.after(step_physics_simulation));

    // Add luminous O/B star + dim M-dwarf + irradiated probe planet + NaN luminosity outlier.
    app.world_mut().spawn((
        CelestialBody {
            name: "GMC O-Star".to_string(),
            body_type: BodyType::BlueSupergiant,
        },
        Mass(25.0),
        SimPosition(DVec3::new(97.0, 0.0, 0.0)),
        SimVelocity(DVec3::ZERO),
        Radius(SOLAR_RADIUS_AU * 5.0),
        Temperature(32_000.0),
        Luminosity(10_000.0),
        IgnitionState {
            is_ignited: true,
            fusion_fraction: 1.0,
            ..default()
        },
    ));
    app.world_mut().spawn((
        CelestialBody {
            name: "GMC Dim M-Dwarf".to_string(),
            body_type: BodyType::RedDwarf,
        },
        Mass(0.15),
        SimPosition(DVec3::new(100.2, 0.0, 0.0)),
        SimVelocity(DVec3::ZERO),
        Radius(SOLAR_RADIUS_AU * 0.15),
        Temperature(2800.0),
        Luminosity(0.001),
        IgnitionState {
            is_ignited: true,
            fusion_fraction: 1.0,
            ..default()
        },
    ));
    app.world_mut().spawn((
        CelestialBody {
            name: "NaN Star".to_string(),
            body_type: BodyType::BlueSupergiant,
        },
        Mass(50.0),
        SimPosition(DVec3::new(-50.0, 0.0, 0.0)),
        SimVelocity(DVec3::ZERO),
        Radius(SOLAR_RADIUS_AU),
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

    app.update();

    let vx = app.world().get::<SimVelocity>(probe).unwrap().0.x;
    let temp = app.world().get::<Temperature>(probe).unwrap().0;
    assert!(
        vx < -1e-4,
        "650-body GMC central star pull must act on probe: vx={vx}"
    );
    assert!(
        temp > 1000.0,
        "Probe near dim M-dwarf + O-star must heat from summed flux: T={temp:.1} K"
    );

    let mut q = app.world_mut().query::<(
        &SimPosition,
        &Mass,
        &Luminosity,
        Option<&IgnitionState>,
        &CelestialBody,
    )>();
    let (sinks, sink_count) = build_gmc_sinks(q.iter(app.world()));
    assert!(sink_count <= 16 && sink_count > 0);
    for s in sinks.iter().take(sink_count as usize) {
        assert!(s.radiation_pressure_factor.is_finite());
    }
}

#[test]
fn tier3_campaign_switch_after_supernova_tde_probes_origin_and_swarm() {
    let mut app = create_headless_sim_app();
    app.init_resource::<RenderOrigin>();
    app.insert_resource(make_compact_swarm(24));
    app.init_resource::<SupernovaDebrisPool>();
    app.init_resource::<ImpactEjectaPool>();
    app.init_resource::<KilonovaPool>();
    app.add_systems(
        Update,
        (
            update_supernova_explosions,
            update_tidal_disruption_streams,
            update_kilonova_effects,
            update_impact_shockwaves,
        ),
    );
    app.init_resource::<ImpactShockwavePool>();

    load_scenario_and_flush(&mut app, ScenarioPreset::LittleRedDot);
    app.world_mut()
        .resource_mut::<Messages<SupernovaEvent>>()
        .write(SupernovaEvent {
            star_entity: Entity::from_bits(20),
            star_name: "SN".to_string(),
            initial_mass_solar: 15.0,
            remnant_mass_solar: 1.44,
            remnant_type: BodyType::Pulsar,
            shockwave_velocity_km_s: 12_000.0,
            ejected_metals_solar: 1.0,
            ejected_composition: Composition::supernova_ejecta(),
        });
    app.world_mut()
        .resource_mut::<Messages<TidalDisruptionEvent>>()
        .write(TidalDisruptionEvent {
            bh_entity: Entity::from_bits(21),
            disrupted_entity: Entity::from_bits(22),
            bh_mass_solar: 400_000.0,
            body_mass_solar: 1.0,
            tidal_radius_au: 0.4,
            isco_radius_au: 0.05,
            bh_pos: Vec3::ZERO,
            disruption_pos: Vec3::X * 0.2,
            initial_velocity: Vec3::Z * 10.0,
            bh_name: "Quasi".to_string(),
            disrupted_name: "Star".to_string(),
        });
    app.world_mut().spawn(SpaceProbe::new(ProbeType::Rover, 5));
    app.world_mut().resource_mut::<RenderOrigin>().0 = DVec3::new(12_000.0, 0.0, -4000.0);
    app.update();

    let gen0 = app.world().resource::<ScenarioReloadGeneration>().0;
    app.world_mut()
        .resource_mut::<Messages<StartCampaignMissionEvent>>()
        .write(StartCampaignMissionEvent(CampaignMissionId::TheGrandTour));
    app.update();

    assert!(app.world().resource::<ScenarioReloadGeneration>().0 > gen0);
    assert_eq!(app.world().resource::<RenderOrigin>().0, DVec3::ZERO);
    assert!(
        app.world()
            .resource::<SupernovaDebrisPool>()
            .explosions
            .is_empty()
    );
    assert!(
        app.world()
            .resource::<TidalDisruptionPool>()
            .streams
            .is_empty()
    );
    let mut probe_q = app.world_mut().query::<(&CelestialBody, &SpaceProbe)>();
    let remaining_probes: Vec<_> = probe_q
        .iter(app.world())
        .map(|(body, probe)| (body.name.as_str(), probe.id))
        .collect();
    assert_eq!(
        remaining_probes,
        vec![("Voyager III (Grand Tourer)", 101)],
        "The stale probe must be cleared, while The Grand Tour's mission probe must remain"
    );
}

#[test]
fn tier3_non_origin_moving_star_plus_pebble_gas_cascade_telemetry_csv() {
    let mut app = App::new();
    app.init_resource::<SimulationConfig>();
    app.init_resource::<DiskParameters>();
    app.init_resource::<TimeWarp>();
    app.insert_resource(SimTime {
        elapsed_years: 25.0,
        current_dt_yr: 0.05,
        step_count: 50,
        visual_time_secs: 0.5,
    });
    app.init_resource::<SimulationTelemetryHistory>();
    app.init_resource::<PlayerInteractionState>();
    app.insert_resource(LateHeavyBombardmentState {
        is_active: true,
        manual_trigger_requested: true,
        ..default()
    });
    app.add_systems(
        Update,
        (
            apply_pebble_accretion,
            direct_nebular_gas_accretion,
            update_late_heavy_bombardment_cascade,
            record_planetary_telemetry,
        )
            .chain(),
    );

    let star_pos = DVec3::new(250.0, -40.0, 80.0);
    let star_vel = DVec3::new(1.5, 0.0, -2.5);
    app.world_mut().spawn((
        CelestialBody {
            name: "Drifting Sun".to_string(),
            body_type: BodyType::YellowDwarf,
        },
        CentralStar,
        Mass(1.0),
        SimPosition(star_pos),
        SimVelocity(star_vel),
        SimAcceleration::default(),
        Radius(SOLAR_RADIUS_AU),
        Temperature(5778.0),
        Luminosity(1.0),
        IgnitionState {
            is_ignited: true,
            fusion_fraction: 1.0,
            ..default()
        },
    ));

    let v_earth = (G_ASTRO / 1.0).sqrt();
    let m0 = 2.0 * EARTH_MASS_SOLAR;
    let planet = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "TestWorld, \"Beta\"".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(m0),
            SimPosition(star_pos + DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(star_vel + DVec3::new(0.0, 0.0, v_earth)),
            SimAcceleration::default(),
            Radius(EARTH_RADIUS_AU),
            Temperature(288.0),
            Composition::rocky(),
            VolatileInventory::default(),
            PlanetaryClimate::default(),
            BiosphereState::default(),
        ))
        .id();
    app.world_mut()
        .resource_mut::<PlayerInteractionState>()
        .selected_entity = Some(planet);

    app.update();

    assert!(app.world().get::<Mass>(planet).unwrap().0 > m0);
    let hist = app.world().resource::<SimulationTelemetryHistory>();
    let sample = hist.samples.back().expect("telemetry captured");
    assert!(
        (sample.semi_major_axis_au - 1.0).abs() < 0.05,
        "Offset moving star telemetry a must be ~1.0 AU, got {}",
        sample.semi_major_axis_au
    );
    let csv = hist.serialize_to_csv();
    let parsed = parse_rfc4180_csv(&csv);
    assert_eq!(parsed[1].len(), 11);
    assert_eq!(parsed[1][1], "TestWorld, \"Beta\"");
}

#[test]
fn tier3_oort_20000_au_orbit_eval_plus_galactic_tide_high_warp_subcycle() {
    let a = 14_000.0;
    let ecc = 0.35;
    let (pos, vel) = keplerian_elements_to_cartesian(
        a,
        ecc,
        70.0_f64.to_radians(),
        40.0_f64.to_radians(),
        0.0,
        0.0,
        1.0,
    );
    let el = state_vectors_to_orbital_elements(pos, vel, 1.0, 1e-15).unwrap();
    assert!(position_at_true_anomaly_dvec(&el, 0.0).is_some());
    assert!(position_at_true_anomaly_dvec(&el, PI).is_some());

    let run_tide = |steps: usize, dt_yr: f64| {
        let mut app = App::new();
        app.init_resource::<TimeWarp>();
        app.insert_resource(SimTime {
            current_dt_yr: dt_yr,
            ..default()
        });
        app.add_plugins(OortPlugin);
        app.insert_resource(OortCloudConfig {
            secular_accel_factor: 500.0,
            ..default()
        });
        app.world_mut().spawn((
            CelestialBody {
                name: "Sun".to_string(),
                body_type: BodyType::YellowDwarf,
            },
            CentralStar,
            Mass(1.0),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
        ));
        let c = app
            .world_mut()
            .spawn((
                CelestialBody {
                    name: "Outer Comet".to_string(),
                    body_type: BodyType::Comet,
                },
                Mass(1e-15),
                SimPosition(pos),
                SimVelocity(vel),
                Radius(1e-7),
                Temperature(20.0),
                OortComet {
                    semi_major_axis_au: a,
                    eccentricity: ecc,
                    inclination_rad: 70.0_f64.to_radians(),
                    argument_of_periapsis_rad: 40.0_f64.to_radians(),
                    original_perihelion_au: a * (1.0 - ecc),
                    current_perihelion_au: a * (1.0 - ecc),
                    volatile_ice_fraction: 0.9,
                    outgassing_rate: 0.0,
                    is_infall_trajectory: false,
                    is_sungrazer: false,
                    is_active_sublimating: false,
                    cumulative_volatile_loss_kg: 0.0,
                },
            ))
            .id();
        for _ in 0..steps {
            app.update();
        }
        app.world().get::<OortComet>(c).unwrap().eccentricity
    };

    let e_single = run_tide(1, 200.0);
    let e_sub = run_tide(200, 1.0);
    assert!(
        (e_single - e_sub).abs() < 0.02,
        "20,000 AU Oort subcycling: 1x200yr ({e_single:.5}) vs 200x1yr ({e_sub:.5})"
    );
}

#[test]
fn tier3_pulsar_binary_and_wd_collapse_plus_alfven_wave_and_glitch_state() {
    let mut app = App::new();
    app.init_resource::<TimeWarp>();
    app.insert_resource(SimTime {
        elapsed_years: 100.0,
        current_dt_yr: 2.0,
        step_count: 10,
        visual_time_secs: 1.0,
    });
    app.init_resource::<SimulationConfig>();
    app.add_plugins(NeutronStarPlugin);
    app.add_message::<StarIgnitionEvent>();
    app.add_message::<PlanetaryEngulfmentEvent>();
    app.add_message::<SupernovaEvent>();
    app.add_systems(Update, update_thermodynamics);

    let mut disk = DiskParameters::default();
    let mut cmds = app.world_mut().commands();
    let (rb_pulsar, _) = spawn_relativistic_binary_scenario(&mut cmds, &mut disk);
    let overmass_wd = cmds
        .spawn((
            CelestialBody {
                name: "Overmass WD".to_string(),
                body_type: BodyType::WhiteDwarf,
            },
            Mass(1.50),
            SimPosition(DVec3::new(50.0, 0.0, 0.0)),
            SimVelocity(DVec3::ZERO),
            Radius(0.0001),
            Temperature(30_000.0),
            Luminosity(0.1),
            IgnitionState::default(),
            StellarEvolutionState {
                phase: StellarEvolutionPhase::WhiteDwarf,
                ..default()
            },
        ))
        .id();
    app.world_mut().flush();

    let wave = app
        .world_mut()
        .spawn(AlfvenBlastWave {
            source_entity: rb_pulsar,
            origin_au: DVec3::ZERO,
            radius_au: 0.1,
            expansion_speed_au_yr: C_LIGHT_AU_YR * 0.99,
            energy_erg: 1e45,
            luminosity_solar: 1e8,
            synchrotron_brightness: 1.0,
            age_seconds: 0.0,
            max_radius_au: 500.0,
        })
        .id();

    app.update();

    assert!(
        app.world().get::<PulsarGlitchState>(rb_pulsar).is_some(),
        "RelativisticBinary Pulsar must have PulsarGlitchState"
    );
    assert_eq!(
        app.world()
            .get::<CelestialBody>(overmass_wd)
            .unwrap()
            .body_type,
        BodyType::Pulsar
    );
    assert!(
        app.world().get::<PulsarGlitchState>(overmass_wd).is_some(),
        "Chandrasekhar-collapsed WD -> Pulsar must gain PulsarGlitchState"
    );

    let w = app.world().get::<AlfvenBlastWave>(wave).unwrap();
    let implied = (w.radius_au - 0.1) / (w.age_seconds / YEAR_SECONDS);
    assert!(
        (implied - w.expansion_speed_au_yr).abs() / w.expansion_speed_au_yr < 1e-3,
        "Alfvén kinematics & age_seconds must remain synchronized at dt=2.0 yr"
    );
}

#[test]
fn tier3_kepler16_circumbinary_exomoon_1to1_plus_multi_star_irradiance() {
    let mut app = create_headless_sim_app();
    load_scenario_and_flush(&mut app, ScenarioPreset::Kepler16Circumbinary);

    // Find Kepler-16B and Kepler-16b I moon.
    let mut star_b_pos = None;
    let mut moon_a = None;
    {
        let mut q = app
            .world_mut()
            .query::<(&CelestialBody, &SimPosition, Option<&SatelliteOf>)>();
        for (body, pos, sat) in q.iter(app.world()) {
            if body.name.contains("Kepler-16B") {
                star_b_pos = Some(pos.0);
            }
            if body.name.starts_with("Kepler-16b I") {
                moon_a = sat.map(|s| s.semi_major_axis_au);
            }
        }
    }
    assert!(
        (moon_a.expect("Kepler-16b I moon") - 0.0045).abs() < 1e-4,
        "Kepler-16b I must sit at 1:1 physical 0.0045 AU"
    );

    // Spawn a test world at 0.15 AU from Kepler-16B so both stars contribute flux.
    let pos_b = star_b_pos.expect("Kepler-16B present");
    let test_world = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Kepler Probe World".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(EARTH_MASS_SOLAR),
            SimPosition(pos_b + DVec3::new(0.15, 0.0, 0.0)),
            SimVelocity(DVec3::ZERO),
            Radius(EARTH_RADIUS_AU),
            Temperature(100.0),
            Composition::rocky(),
            PlanetaryClimate::default(),
        ))
        .id();

    app.update();

    let t_eq = f64::from(
        app.world()
            .get::<PlanetaryClimate>(test_world)
            .unwrap()
            .equilibrium_temperature_k,
    );
    // Single-star Kepler-16B (L=0.005) alone at 0.15 AU gives T_eq ~ 170 K;
    // adding Kepler-16A (L=0.148 at ~0.37 AU) raises summed flux > 6x -> T_eq > 260 K!
    assert!(
        t_eq > 250.0,
        "Kepler-16 circumbinary planet near B must sum irradiance from both A and B (expected > 250 K, got {t_eq:.1} K)"
    );
}

// ============================================================================
// TIER 4 — Real-World Multi-Feature Application Scenarios (5 Scenarios)
// ============================================================================
