#[test]
fn tier2_area_d_surface_terrain_and_vegetation_zero_vis_rad_and_zero_g() {
    let bio = BiosphereState {
        habitability_score: 0.9,
        biomass_coverage_frac: 0.85,
        ..default()
    };

    let terrain_zero = generate_surface_terrain_mesh(
        Vec3::Y,
        0.0,
        &Composition::rocky(),
        290.0,
        BodyType::TerrestrialPlanet,
        Some(&bio),
        0.01,
    );
    assert_mesh_vertices_finite(&terrain_zero, "terrain vis_rad=0");

    let water_zero = generate_surface_water_mesh_at_offset(Vec3::Y, 0.0, 0.001, 0.01);
    assert_mesh_vertices_finite(&water_zero, "water vis_rad=0");

    let veg_zero = generate_surface_vegetation_mesh(
        Vec3::Y,
        0.0,
        &Composition::rocky(),
        290.0,
        BodyType::TerrestrialPlanet,
        Some(&bio),
        0.0,
        0.01,
    );
    assert_mesh_vertices_finite(&veg_zero, "vegetation vis_rad=0, surface_g=0");
}

#[test]
fn tier2_area_d_gmc_fluid_sinks_nan_inf_negative_luminosity_and_over_16_sinks() {
    let ign = IgnitionState {
        is_ignited: true,
        fusion_fraction: 1.0,
        ..default()
    };
    let body = CelestialBody {
        name: "Sink Star".to_string(),
        body_type: BodyType::BlueSupergiant,
    };
    let pos = SimPosition(DVec3::ZERO);

    let mut entries = Vec::new();
    entries.push((pos, Mass(100.0), Luminosity(f64::NAN), ign, &body));
    entries.push((pos, Mass(90.0), Luminosity(f64::INFINITY), ign, &body));
    entries.push((pos, Mass(80.0), Luminosity(-50.0), ign, &body));
    for i in 0..18 {
        entries.push((
            pos,
            Mass(10.0 + f64::from(i)),
            Luminosity(10.0 + f64::from(i)),
            ign,
            &body,
        ));
    }

    let (sinks, count) = build_gmc_sinks(
        entries
            .iter()
            .map(|(p, m, l, ig, b)| (p, m, l, Some(ig), *b)),
    );
    assert!(count <= 16, "GMC fluid sinks capped at 16, got {count}");
    for sink in sinks.iter().take(count as usize) {
        assert!(
            sink.radiation_pressure_factor.is_finite()
                && sink.radiation_pressure_factor >= 0.0
                && sink.radiation_pressure_factor <= 100.0,
            "Invalid radiation_pressure_factor: {sink:?}"
        );
        assert!(sink.sink_radius_au.is_finite() && sink.sink_radius_au > 0.0);
    }
}

#[test]
fn tier2_area_d_nbody_galaxy_over_32_bodies_with_probes_and_smbhs() {
    let mut bodies = vec![
        (
            "Andromeda SMBH",
            BodyType::BlackHole,
            DVec3::new(45_000.0, 0.0, 0.0),
            DVec3::ZERO,
            1.0e8,
            false,
        ),
        (
            "Milky Way SMBH",
            BodyType::BlackHole,
            DVec3::new(-45_000.0, 0.0, 0.0),
            DVec3::ZERO,
            4.3e6,
            false,
        ),
    ];
    for i in 0..8 {
        bodies.push((
            "Decoy Probe",
            BodyType::Asteroid,
            DVec3::new(f64::from(i), 0.0, 0.0),
            DVec3::ZERO,
            1.0e12,
            true,
        ));
    }
    for i in 0..38 {
        bodies.push((
            "Cluster Star",
            BodyType::YellowDwarf,
            DVec3::new(f64::from(i) * 500.0, 0.0, 0.0),
            DVec3::ZERO,
            (f64::from(i) + 1.0) * 1.0e4,
            false,
        ));
    }

    let extracted = run_galaxy_extract_with_bodies(bodies);
    assert_eq!(extracted.num_massive_bodies, 32);
    // Both SMBHs must be included in the top 32!
    let has_andromeda = extracted
        .massive_bodies
        .iter()
        .take(32)
        .any(|b| (b.pos_mass[3] - 1.0e8).abs() < 1.0e4);
    let has_mw = extracted
        .massive_bodies
        .iter()
        .take(32)
        .any(|b| (b.pos_mass[3] - 4.3e6).abs() < 1.0e3);
    assert!(
        has_andromeda && has_mw,
        "Top 32 massive galaxy bodies must include both SMBHs and exclude probes"
    );
    let has_probe_mass = extracted
        .massive_bodies
        .iter()
        .take(32)
        .any(|b| b.pos_mass[3] > 1.0e9);
    assert!(!has_probe_mass, "SpaceProbes must be filtered out");
}

#[test]
fn tier2_area_d_blackbody_doppler_beta_los_le_minus_one_safety() {
    let wesl = r"
import protostellar::rendering::shaders::blackbody::doppler_shift_temperature;

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    let t1 = doppler_shift_temperature(5778.0, -1.0);
    let t2 = doppler_shift_temperature(5778.0, -1.5);
    return vec4<f32>(t1 * 0.0001, t2 * 0.0001, 0.0, 1.0);
}
";
    let compiled = compile_and_validate_wesl_source(wesl.to_string(), "test_doppler.wesl", &[]);
    assert!(
        compiled.contains("doppler_shift_temperature") || !compiled.is_empty(),
        "blackbody doppler test shader compiled"
    );
    let bb = std::fs::read_to_string("src/rendering/shaders/blackbody.wesl")
        .expect("read blackbody.wesl");
    assert!(
        bb.contains("max(1.0 + beta_los") || bb.contains("clamp(beta_los"),
        "blackbody.wesl doppler_shift_temperature must clamp 1.0 + beta_los > 0.0 when beta_los <= -1.0"
    );
}

#[test]
fn tier2_area_d_large_coordinate_1e6_au_camera_and_render_origin_delta() {
    let far = DVec3::new(1_000_000.0, -250_000.0, 750_000.0);
    let delta = DVec3::new(1e-4, 0.0, -2e-4);

    let mut app = App::new();
    app.insert_resource(RenderOrigin::default());
    app.insert_resource(PlayerInteractionState::default());
    app.init_resource::<TimeWarp>();
    app.init_resource::<SimTime>();
    app.init_resource::<SimulationConfig>();
    app.init_resource::<Assets<Mesh>>();
    app.add_systems(Update, update_render_origin);

    let body = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Remote Exoplanet".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            SimPosition(far + delta),
            Radius(EARTH_RADIUS_AU),
        ))
        .id();
    app.world_mut().spawn(PanOrbitCamera {
        focus_au: far,
        target_focus_au: far,
        target_entity: Some(body),
        ..default()
    });
    app.world_mut()
        .resource_mut::<PlayerInteractionState>()
        .selected_entity = Some(body);

    app.update();

    let origin = *app.world().resource::<RenderOrigin>();
    let render_pos = origin.to_render(far + delta);
    assert!(
        render_pos.length() < 1e-2 && render_pos.is_finite(),
        "RenderOrigin must preserve sub-AU precision at 1e6 AU: render_pos={render_pos:?}"
    );
    let origin_only = RenderOrigin(far);
    let rel_f32 = origin_only.to_render(far + delta);
    assert!(
        (f64::from(rel_f32.x) - delta.x).abs() < 1e-7
            && (f64::from(rel_f32.z) - delta.z).abs() < 1e-7,
        "to_render at 1e6 AU must recover 1e-4 AU delta to < 1e-7 AU, got {rel_f32:?}"
    );
}

// ============================================================================
// TIER 3 — Cross-Feature Combinations (7 Pairwise Tests)
// ============================================================================
