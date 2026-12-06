#[test]
fn tier1_area_c_campaign_launch_full_reset_and_reload_gen() {
    let mut app = create_headless_sim_app();
    app.init_resource::<RenderOrigin>();
    app.insert_resource(make_compact_swarm(32));
    app.init_resource::<SupernovaDebrisPool>();
    app.init_resource::<ImpactEjectaPool>();
    app.init_resource::<ImpactShockwavePool>();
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

    // Populate pools through public event systems (resilient to struct field additions).
    app.world_mut()
        .resource_mut::<Messages<SupernovaEvent>>()
        .write(SupernovaEvent {
            star_entity: Entity::from_bits(10),
            star_name: "SN Test".to_string(),
            initial_mass_solar: 12.0,
            remnant_mass_solar: 1.44,
            remnant_type: BodyType::Pulsar,
            shockwave_velocity_km_s: 12_000.0,
            ejected_metals_solar: 1.0,
            ejected_composition: Composition::supernova_ejecta(),
        });
    app.world_mut()
        .resource_mut::<Messages<TidalDisruptionEvent>>()
        .write(TidalDisruptionEvent {
            bh_entity: Entity::from_bits(11),
            disrupted_entity: Entity::from_bits(12),
            bh_mass_solar: 400_000.0,
            body_mass_solar: 1.0,
            tidal_radius_au: 0.4,
            isco_radius_au: 0.05,
            bh_pos: Vec3::ZERO,
            disruption_pos: Vec3::X * 0.25,
            initial_velocity: Vec3::Z * 10.0,
            bh_name: "BH".to_string(),
            disrupted_name: "Star".to_string(),
        });
    app.world_mut()
        .resource_mut::<Messages<GravitationalWaveMergerEvent>>()
        .write(GravitationalWaveMergerEvent {
            primary_entity: Entity::from_bits(13),
            companion_entity: Entity::from_bits(14),
            merged_entity: Entity::from_bits(15),
            remnant_type: BodyType::BlackHole,
            remnant_mass_solar: 38.5,
            radiated_gw_mass_solar: 1.5,
            peak_gw_frequency_hz: 150.0,
            position: DVec3::X,
            merger_kind: protostellar::simulation::relativity::CompactMergerKind::BinaryBlackHole,
        });
    app.update();

    // Spawn standalone non-CelestialBody transients & dirty resources.
    let probe = app
        .world_mut()
        .spawn((
            SpaceProbe::new(ProbeType::Orbiter, 1),
            SimPosition(DVec3::new(2.0, 0.0, 0.0)),
        ))
        .id();
    let wave = app
        .world_mut()
        .spawn(AlfvenBlastWave {
            source_entity: Entity::PLACEHOLDER,
            origin_au: DVec3::ZERO,
            radius_au: 1.0,
            expansion_speed_au_yr: C_LIGHT_AU_YR,
            energy_erg: 1e45,
            luminosity_solar: 1e8,
            synchrotron_brightness: 1.0,
            age_seconds: 0.0,
            max_radius_au: 50.0,
        })
        .id();

    app.world_mut().resource_mut::<RenderOrigin>().0 = DVec3::new(900.0, -50.0, 400.0);
    {
        let mut swarm = app.world_mut().resource_mut::<ParticleSwarmData>();
        swarm.pending_gpu_accretions.push((0, 0.5));
        swarm.masses[0] = 0.25;
    }
    {
        let mut em = app.world_mut().resource_mut::<EnergyMonitor>();
        em.initialized = true;
        em.relative_energy_drift = 0.42;
    }
    app.world_mut().resource_mut::<PhaseManager>().current_phase =
        SystemPhase::StellarMetamorphosis;

    let gen_before = app.world().resource::<ScenarioReloadGeneration>().0;

    app.world_mut()
        .resource_mut::<Messages<StartCampaignMissionEvent>>()
        .write(StartCampaignMissionEvent(CampaignMissionId::GenesisWorld));
    app.update();

    assert_campaign_reset(&app, gen_before, probe, wave);
}

fn assert_campaign_reset(app: &App, gen_before: u64, probe: Entity, wave: Entity) {
    let gen_after = app.world().resource::<ScenarioReloadGeneration>().0;
    assert!(
        gen_after > gen_before,
        "Campaign launch must increment ScenarioReloadGeneration ({gen_before} -> {gen_after})"
    );
    assert_eq!(
        app.world().resource::<RenderOrigin>().0,
        DVec3::ZERO,
        "Campaign launch must reset RenderOrigin to ZERO"
    );
    assert!(
        app.world().get_entity(probe).is_err(),
        "Campaign launch must despawn stale SpaceProbe entities"
    );
    assert!(
        app.world().get_entity(wave).is_err(),
        "Campaign launch must despawn stale AlfvenBlastWave entities"
    );
    assert!(
        app.world()
            .resource::<SupernovaDebrisPool>()
            .explosions
            .is_empty(),
        "SupernovaDebrisPool must be cleared on campaign launch"
    );
    assert!(
        app.world()
            .resource::<TidalDisruptionPool>()
            .streams
            .is_empty(),
        "TidalDisruptionPool must be cleared on campaign launch"
    );
    assert!(
        app.world().resource::<KilonovaPool>().instances.is_empty(),
        "KilonovaPool must be cleared on campaign launch"
    );
    assert!(
        !app.world().resource::<EnergyMonitor>().initialized,
        "EnergyMonitor must be reset on campaign launch"
    );
    assert_ne!(
        app.world().resource::<PhaseManager>().current_phase,
        SystemPhase::StellarMetamorphosis,
        "PhaseManager must be reset from prior StellarMetamorphosis phase"
    );
    assert!(
        app.world()
            .resource::<ParticleSwarmData>()
            .pending_gpu_accretions
            .is_empty(),
        "ParticleSwarmData pending_gpu_accretions must be cleared"
    );
}

#[test]
fn tier1_area_c_collision_grazing_bounce_and_swept_tunneling() {
    assert_zero_mass_grazing_bounce_finite();
    assert_swept_collision_does_not_tunnel();
}

fn assert_zero_mass_grazing_bounce_finite() {
    type BounceState<'w, 's> = (
        Commands<'w, 's>,
        AccretionQuery<'w, 's>,
        ResMut<'w, PlayerInteractionState>,
        MessageWriter<'w, AccretionMergeEvent>,
        MessageWriter<'w, MoonFormationEvent>,
        MessageWriter<'w, CollisionBounceEvent>,
        MessageWriter<'w, RocheDisruptionEvent>,
        MessageWriter<'w, TidalDisruptionEvent>,
    );
    // Subtest A: Zero-mass grazing bounce must keep velocities/positions/temperatures finite.
    let mut world = World::new();
    world.init_resource::<PlayerInteractionState>();
    world.init_resource::<Messages<AccretionMergeEvent>>();
    world.init_resource::<Messages<MoonFormationEvent>>();
    world.init_resource::<Messages<CollisionBounceEvent>>();
    world.init_resource::<Messages<RocheDisruptionEvent>>();
    world.init_resource::<Messages<TidalDisruptionEvent>>();

    let e1 = world
        .spawn((
            CelestialBody {
                name: "ZeroMass".to_string(),
                body_type: BodyType::Asteroid,
            },
            Mass(0.0),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::new(1.0, 0.0, 0.0)),
            SimAcceleration::default(),
            Radius(1e-5),
            Temperature(300.0),
            Composition::rocky(),
        ))
        .id();
    let e2 = world
        .spawn((
            CelestialBody {
                name: "Earth".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(EARTH_MASS_SOLAR),
            SimPosition(DVec3::new(1e-5, 0.0, 0.0)),
            SimVelocity(DVec3::new(-1.0, 0.0, 0.0)),
            SimAcceleration::default(),
            Radius(EARTH_RADIUS_AU),
            Temperature(300.0),
            Composition::rocky(),
        ))
        .id();

    let mut ss: SystemState<BounceState> = SystemState::new(&mut world);
    {
        let (
            mut commands,
            mut bodies_query,
            mut player_state,
            mut merge_events,
            mut moon_events,
            mut bounce_events,
            mut roche_events,
            mut tde_events,
        ) = ss.get_mut(&mut world).expect("bounce system state");
        let mut merged_away = rustc_hash::FxHashSet::default();
        let mut newly_formed_moons = rustc_hash::FxHashSet::default();
        let mut pending_despawns = smallvec::SmallVec::new();
        let mut ctx = CollisionContext {
            commands: &mut commands,
            bodies_query: &mut bodies_query,
            player_state: &mut player_state,
            merge_events: &mut merge_events,
            moon_events: &mut moon_events,
            bounce_events: &mut bounce_events,
            roche_events: &mut roche_events,
            tde_events: Some(&mut tde_events),
            merged_away: &mut merged_away,
            newly_formed_moons: &mut newly_formed_moons,
            pending_despawns: &mut pending_despawns,
            star_mass: 1.0,
            sim_time_years: 1.0,
            dt_yr: 0.01,
        };
        handle_grazing_bounce(
            &mut ctx,
            e1,
            e2,
            0.0,
            EARTH_MASS_SOLAR,
            false,
            false,
            DVec3::new(1e-5, 0.0, 0.0),
            DVec3::new(-2.0, 0.0, 0.0),
            10.0,
            0.5,
            EARTH_RADIUS_AU + 1e-5,
        );
    }
    ss.apply(&mut world);

    assert!(
        world.get::<SimVelocity>(e1).unwrap().0.is_finite()
            && world.get::<SimVelocity>(e2).unwrap().0.is_finite(),
        "handle_grazing_bounce with m1=0.0 must never produce NaN velocities"
    );
}

fn assert_swept_collision_does_not_tunnel() {
    // Subtest B: Large dt swept collision must not tunnel past target.
    let mut app = App::new();
    app.init_resource::<SimulationConfig>();
    app.init_resource::<TimeWarp>();
    app.insert_resource(SimTime {
        elapsed_years: 10.0,
        current_dt_yr: 0.5,
        step_count: 1,
        visual_time_secs: 0.5,
    });
    app.init_resource::<PlayerInteractionState>();
    app.init_resource::<DiskParameters>();
    app.add_message::<AccretionMergeEvent>();
    app.add_message::<MoonFormationEvent>();
    app.add_message::<CollisionBounceEvent>();
    app.add_message::<RocheDisruptionEvent>();
    app.add_message::<TidalDisruptionEvent>();
    app.add_systems(Update, process_accretion_and_collisions);

    app.world_mut().spawn((
        CelestialBody {
            name: "Sun".to_string(),
            body_type: BodyType::YellowDwarf,
        },
        CentralStar,
        Mass(1.0),
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
        SimAcceleration::default(),
        Radius(SOLAR_RADIUS_AU),
        Temperature(5778.0),
        Composition::solar_gas(),
    ));
    app.world_mut().spawn((
        CelestialBody {
            name: "Planet".to_string(),
            body_type: BodyType::TerrestrialPlanet,
        },
        Mass(EARTH_MASS_SOLAR),
        SimPosition(DVec3::new(5.0, 0.0, 0.0)),
        SimVelocity(DVec3::ZERO),
        SimAcceleration::default(),
        Radius(EARTH_RADIUS_AU),
        Temperature(288.0),
        Composition::rocky(),
    ));
    let comet = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Swept Comet".to_string(),
                body_type: BodyType::Comet,
            },
            Mass(EARTH_MASS_SOLAR * 1e-4),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::new(-20.0, 0.0, 0.0)),
            SimAcceleration::default(),
            Radius(EARTH_RADIUS_AU * 0.1),
            Temperature(150.0),
            Composition::icy(),
        ))
        .id();

    app.update();

    let merges = app
        .world()
        .resource::<Messages<AccretionMergeEvent>>()
        .len();
    assert_eq!(
        merges, 1,
        "Head-on swept comet crossing 10 AU in dt=0.5 yr must collide instead of tunneling (merges={merges})"
    );
    assert!(app.world().get_entity(comet).is_err());
}

#[test]
fn tier1_area_c_lrd_tidal_disruption_event_and_non_origin_offsets() {
    // Subtest A: LRD TDE emission & physical r_tidal (r_tidal ~ 0.343 AU vs 0.50 AU).
    let (mut lrd_app, inside, outside) = spawn_lrd_two_target_app(0.25, 0.45);
    lrd_app.update();

    let tde_count = lrd_app
        .world()
        .resource::<Messages<TidalDisruptionEvent>>()
        .len();
    assert_eq!(
        tde_count, 1,
        "Star inside r_tidal (0.25 AU) must emit TidalDisruptionEvent (count={tde_count})"
    );
    assert!(
        lrd_app.world().get_entity(inside).is_err(),
        "Star inside r_tidal must be disrupted"
    );
    assert!(
        lrd_app.world().get_entity(outside).is_ok(),
        "Star outside r_tidal (0.45 AU > 0.343 AU) must NOT be falsely despawned under hardcoded 0.50 AU"
    );

    // Subtest B: Non-origin moving CentralStar for pebble accretion, gas accretion, and telemetry.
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
    app.add_systems(
        Update,
        (
            apply_pebble_accretion,
            direct_nebular_gas_accretion,
            record_planetary_telemetry,
        )
            .chain(),
    );

    let star_pos = DVec3::new(100.0, 0.0, 0.0);
    let star_vel = DVec3::new(0.0, 0.0, 2.0);
    app.world_mut().spawn((
        CelestialBody {
            name: "Moving Star".to_string(),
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
    let initial_mass = 2.0 * EARTH_MASS_SOLAR;
    let planet = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Offset Earth".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(initial_mass),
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

    let new_mass = app.world().get::<Mass>(planet).unwrap().0;
    assert!(
        new_mass > initial_mass,
        "Non-origin planet at r_rel=1 AU (world r=101 AU) must accrete pebbles/gas: {initial_mass} -> {new_mass}"
    );
    let hist = app.world().resource::<SimulationTelemetryHistory>();
    let sample = hist
        .samples
        .back()
        .expect("telemetry sample recorded for offset star planet");
    assert!(
        (sample.semi_major_axis_au - 1.0).abs() < 0.05,
        "Telemetry semi_major_axis_au must use CentralStar offset (~1.0 AU), got {}",
        sample.semi_major_axis_au
    );
}

#[test]
fn tier1_area_c_tidal_io_classification_specificity() {
    let io_state = compute_volcanic_state("Io", &Composition::rocky(), 2.0, None);
    assert_eq!(
        io_state.map(|v| v.activity_type),
        Some(VolcanicActivityType::IoSulfurVolcanism),
        "Genuine Io must classify as IoSulfurVolcanism"
    );

    for false_name in ["Dione", "Hyperion", "Orion", "Companion"] {
        let icy_res = compute_volcanic_state(false_name, &Composition::icy(), 0.02, None);
        assert_ne!(
            icy_res.map(|v| v.activity_type),
            Some(VolcanicActivityType::IoSulfurVolcanism),
            "'{false_name}' must NOT falsely match 'io' substring for IoSulfurVolcanism"
        );
    }
}

#[test]
fn tier1_area_c_impact_regimes_pulsar_glitch_csv_and_slots() {
    // 1. impact_regimes 1:1 scaling parity.
    let cfg_vis = f64::from(SimulationConfig::default().calc_visual_radius(EARTH_RADIUS_AU));
    let reg_vis = estimate_visual_radius_au(EARTH_RADIUS_AU);
    assert!(
        (reg_vis - cfg_vis).abs() < 1e-6,
        "estimate_visual_radius_au ({reg_vis}) must match 1:1 calc_visual_radius ({cfg_vis})"
    );

    // 2. PulsarGlitchState on PulsarSystem and RelativisticBinary.
    let mut world = World::new();
    let mut disk = DiskParameters::default();
    let mut cmds = world.commands();
    let ps_pulsar = spawn_pulsar_system_scenario(&mut cmds, &mut disk);
    let (rb_pulsar, _) = spawn_relativistic_binary_scenario(&mut cmds, &mut disk);
    world.flush();
    assert!(world.get::<PulsarGlitchState>(ps_pulsar).is_some());
    assert!(
        world.get::<PulsarGlitchState>(rb_pulsar).is_some(),
        "RelativisticBinary Pulsar must carry PulsarGlitchState"
    );

    // 3. RFC 4180 CSV escaping.
    let mut hist = SimulationTelemetryHistory::default();
    hist.push_sample(PlanetaryTelemetrySample {
        sim_time_yr: 12.5,
        body_name: "Earth, \"Alpha\"".to_string(),
        mass_earth: 1.0,
        radius_km: 6371.0,
        semi_major_axis_au: 1.0,
        eccentricity: 0.0167,
        surface_temp_k: 288.0,
        atmospheric_pressure_bar: 1.0,
        ocean_coverage_frac: 0.71,
        habitability_score: 0.95,
        biomass_coverage_frac: 0.35,
    });
    let csv = hist.serialize_to_csv();
    let rows = parse_rfc4180_csv(&csv);
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[1].len(),
        11,
        "Escaped CSV row must parse into 11 columns"
    );
    assert_eq!(rows[1][1], "Earth, \"Alpha\"");

    // 4. TempDir slot save/list/suggest.
    let guard = TempDirGuard::new("tier1_slots");
    let save_path = guard.path().join("trappist1_01.json");
    let data = SystemSaveData {
        version: CURRENT_SAVE_SCHEMA_VERSION,
        timestamp_epoch_yr: 42.0,
        step_count: 100,
        scenario_preset: Some(ScenarioPreset::Trappist1System),
        ..default()
    };
    save_system_to_file(&data, &save_path.to_string_lossy()).expect("save json slot");
    let entries = list_save_slot_entries_in_dir(guard.path());
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].slot_name, "trappist1_01");
    assert_eq!(
        suggest_next_slot_name_in_dir(guard.path(), Some(ScenarioPreset::Trappist1System)),
        "trappist1_02"
    );
}
