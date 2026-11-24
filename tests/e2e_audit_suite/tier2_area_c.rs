#[test]
fn tier2_area_c_zero_mass_bodies_grazing_bounce_both_and_one_zero() {
    type BounceSys<'w, 's> = (
        Commands<'w, 's>,
        AccretionQuery<'w, 's>,
        ResMut<'w, PlayerInteractionState>,
        MessageWriter<'w, AccretionMergeEvent>,
        MessageWriter<'w, MoonFormationEvent>,
        MessageWriter<'w, CollisionBounceEvent>,
        MessageWriter<'w, RocheDisruptionEvent>,
        MessageWriter<'w, TidalDisruptionEvent>,
    );
    for (m1, m2) in [(0.0, 0.0), (0.0, EARTH_MASS_SOLAR), (EARTH_MASS_SOLAR, 0.0)] {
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
                    name: "B1".to_string(),
                    body_type: BodyType::Asteroid,
                },
                Mass(m1),
                SimPosition(DVec3::ZERO),
                SimVelocity(DVec3::new(1.0, 0.0, 0.0)),
                SimAcceleration::default(),
                Radius(1e-5),
                Temperature(250.0),
                Composition::rocky(),
            ))
            .id();
        let e2 = world
            .spawn((
                CelestialBody {
                    name: "B2".to_string(),
                    body_type: BodyType::Asteroid,
                },
                Mass(m2),
                SimPosition(DVec3::new(1e-5, 0.0, 0.0)),
                SimVelocity(DVec3::new(-1.0, 0.0, 0.0)),
                SimAcceleration::default(),
                Radius(1e-5),
                Temperature(250.0),
                Composition::rocky(),
            ))
            .id();

        let mut ss: SystemState<BounceSys> = SystemState::new(&mut world);
        {
            let (mut cmds, mut bq, mut ps, mut m1w, mut m2w, mut bw, mut rw, mut tw) = ss
                .get_mut(&mut world)
                .expect("bounce boundary system state");
            let mut merged_away = rustc_hash::FxHashSet::default();
            let mut moons = rustc_hash::FxHashSet::default();
            let mut despawns = smallvec::SmallVec::new();
            let mut ctx = CollisionContext {
                commands: &mut cmds,
                bodies_query: &mut bq,
                player_state: &mut ps,
                merge_events: &mut m1w,
                moon_events: &mut m2w,
                bounce_events: &mut bw,
                roche_events: &mut rw,
                tde_events: Some(&mut tw),
                merged_away: &mut merged_away,
                newly_formed_moons: &mut moons,
                pending_despawns: &mut despawns,
                star_mass: 1.0,
                sim_time_years: 1.0,
                dt_yr: 0.01,
            };
            handle_grazing_bounce(
                &mut ctx,
                e1,
                e2,
                m1,
                m2,
                false,
                false,
                DVec3::new(1e-5, 0.0, 0.0),
                DVec3::new(-2.0, 0.0, 0.0),
                8.0,
                0.5,
                2e-5,
            );
        }
        ss.apply(&mut world);
        assert!(world.get::<SimVelocity>(e1).unwrap().0.is_finite());
        assert!(world.get::<SimVelocity>(e2).unwrap().0.is_finite());
        assert!(world.get::<Temperature>(e1).unwrap().0.is_finite());
        assert!(world.get::<Temperature>(e2).unwrap().0.is_finite());
    }
}

#[test]
fn tier2_area_c_lrd_boundary_inside_vs_outside_r_tidal_under_050_au() {
    // r_tidal for 400k M_sun BH + 1 M_sun star (R = SOLAR_RADIUS_AU) is ~0.343 AU (< 0.50 AU).
    let (mut app, inside, outside) = spawn_lrd_two_target_app(0.33, 0.36);
    app.update();

    assert!(
        app.world().get_entity(inside).is_err(),
        "Star at 0.33 AU (< r_tidal ~0.343 AU) must disrupt"
    );
    assert_eq!(
        app.world()
            .resource::<Messages<TidalDisruptionEvent>>()
            .len(),
        1
    );
    assert!(
        app.world().get_entity(outside).is_ok(),
        "Star at 0.36 AU (> r_tidal ~0.343 AU, < old 0.50 AU floor) must survive"
    );
}

#[test]
fn tier2_area_c_tidal_boundary_names_dione_hyperion_orion_companion_vs_io() {
    assert_eq!(
        compute_volcanic_state("Io", &Composition::rocky(), 2.0, None).map(|s| s.activity_type),
        Some(VolcanicActivityType::IoSulfurVolcanism)
    );
    for (name, comp, flux) in [
        ("Dione", Composition::icy(), 0.02),
        ("Hyperion", Composition::icy(), 0.01),
        ("Orion", Composition::rocky(), 0.05),
        ("Companion", Composition::rocky(), 0.05),
        ("Callisto", Composition::icy(), 0.02),
        ("Enceladus", Composition::icy(), 0.05),
    ] {
        let res = compute_volcanic_state(name, &comp, flux, None);
        assert_ne!(
            res.map(|s| s.activity_type),
            Some(VolcanicActivityType::IoSulfurVolcanism),
            "Boundary name '{name}' at flux={flux} must not match IoSulfurVolcanism"
        );
    }
}

#[test]
fn tier2_area_c_csv_escaping_commas_quotes_and_newlines() {
    let mut hist = SimulationTelemetryHistory::default();
    for name in ["Earth, Alpha", "Test \"Quote\"", "Line1\nLine2"] {
        hist.push_sample(PlanetaryTelemetrySample {
            sim_time_yr: 1.0,
            body_name: name.to_string(),
            mass_earth: 1.0,
            radius_km: 6371.0,
            semi_major_axis_au: 1.0,
            eccentricity: 0.0,
            surface_temp_k: 288.0,
            atmospheric_pressure_bar: 1.0,
            ocean_coverage_frac: 0.7,
            habitability_score: 0.9,
            biomass_coverage_frac: 0.3,
        });
    }
    let csv = hist.serialize_to_csv();
    let rows = parse_rfc4180_csv(&csv);
    assert_eq!(rows.len(), 4, "Header + 3 RFC-4180 rows");
    for (idx, expected_name) in ["Earth, Alpha", "Test \"Quote\"", "Line1\nLine2"]
        .iter()
        .enumerate()
    {
        assert_eq!(rows[idx + 1].len(), 11);
        assert_eq!(rows[idx + 1][1], *expected_name);
    }
}

#[test]
fn tier2_area_c_non_origin_star_at_1000_au_pebble_gas_telemetry() {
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

    let star_pos = DVec3::new(1000.0, -500.0, 250.0);
    let star_vel = DVec3::new(-3.0, 0.5, 4.0);
    app.world_mut().spawn((
        CelestialBody {
            name: "Far Star".to_string(),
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
                name: "Far Planet".to_string(),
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
    let a_recorded = app
        .world()
        .resource::<SimulationTelemetryHistory>()
        .samples
        .back()
        .unwrap()
        .semi_major_axis_au;
    assert!(
        (a_recorded - 1.0).abs() < 0.05,
        "Telemetry at 1000 AU offset must record relative a=1.0 AU, got {a_recorded}"
    );
}
