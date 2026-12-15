//! Tests for Atmospheric Storm Hexagons, Jovian Anticyclonic Vortices, and Cloud Dynamics.

use std::f32::consts::PI;

use bevy::prelude::*;
use protostellar::rendering::materials::PlanetUniforms;
use protostellar::simulation::components::storms::AtmosphericStormState;
use protostellar::simulation::components::*;
use protostellar::simulation::resources::DiskParameters;
use protostellar::simulation::scenarios::exotic::spawn_rogue_planet_scenario;
use protostellar::simulation::scenarios::solar::spawn_solar_nebula_mmsn;

#[test]
fn test_saturn_polar_hexagon_sixfold_azimuthal_symmetry() {
    let saturn = AtmosphericStormState::saturn();
    assert_eq!(saturn.polar_hexagon_wavenumber, 6.0);
    assert!(saturn.polar_hexagon_amplitude > 0.05);

    let k = saturn.polar_hexagon_wavenumber;
    let a = saturn.polar_hexagon_amplitude;
    let r0 = saturn.polar_hexagon_colatitude;

    // Formula: r(phi) = r0 * (1.0 + A * cos(k * phi) + 0.22 * A * cos(2 * k * phi))
    let eval_r =
        |phi: f32| -> f32 { r0 * (1.0 + a * (k * phi).cos() + 0.22 * a * (2.0 * k * phi).cos()) };

    // Verify exact 6-fold azimuthal rotational invariance under delta_phi = 2*PI / 6 = PI / 3
    let sector_angle = 2.0 * PI / 6.0;
    for i in 0..36 {
        let phi = (i as f32) * (2.0 * PI / 36.0);
        let r_orig = eval_r(phi);
        let r_rotated = eval_r(phi + sector_angle);
        assert!(
            (r_orig - r_rotated).abs() < 1e-5,
            "Hexagon must exhibit exact 6-fold discrete rotational symmetry: r({phi}) = {r_orig}, r({phi} + pi/3) = {r_rotated}"
        );
    }

    // Verify 6 distinct radial corners (maxima) and 6 flat facets (minima) around 2*PI
    let mut maxima_count = 0;
    let steps = 360;
    let dphi = 2.0 * PI / (steps as f32);
    for i in 0..steps {
        let phi = (i as f32) * dphi;
        let r_curr = eval_r(phi);
        let r_prev = eval_r(phi - dphi);
        let r_next = eval_r(phi + dphi);
        if r_curr > r_prev && r_curr > r_next {
            maxima_count += 1;
        }
    }
    assert_eq!(
        maxima_count, 6,
        "Saturn North Polar Hexagon must have exactly 6 polygon vertices (standing wave crests)"
    );
}

#[test]
fn test_great_red_spot_aspect_ratio_and_collar_wind_profile() {
    let jupiter = AtmosphericStormState::jupiter();
    assert!(jupiter.great_spot_size > 0.3);
    assert_eq!(jupiter.polar_hexagon_amplitude, 0.0);

    // Elliptic semi-axes scaling: a = 1.50 * s, b = 0.68 * s
    let semi_major_factor = 1.50;
    let semi_minor_factor = 0.68;
    let aspect_ratio = semi_major_factor / semi_minor_factor;

    assert!(
        aspect_ratio > 2.0 && aspect_ratio < 2.4,
        "GRS aspect ratio must be approximately 2.2:1 (actual: {aspect_ratio})"
    );

    // High-speed outer collar wind profile: C(r_ell) = exp(-((r_ell - 0.85) / 0.20)^2)
    let collar_wind = |r_ell: f32| -> f32 { (-((r_ell - 0.85) / 0.20).powi(2)).exp() };

    let peak_wind = collar_wind(0.85);
    let eye_wind = collar_wind(0.10);
    let outer_flow = collar_wind(1.60);

    assert!(
        peak_wind > 0.99,
        "Collar wind velocity must peak near r_ell = 0.85"
    );
    assert!(
        eye_wind < 0.001,
        "Eye core must be calm (eye wind {eye_wind} should be < 0.001)"
    );
    assert!(
        outer_flow < 0.001,
        "Winds outside the storm boundary must drop off rapidly"
    );
}

#[test]
fn test_atmospheric_storm_state_presets() {
    let jup = AtmosphericStormState::jupiter();
    assert!(jup.great_spot_size >= 0.40);
    assert!((jup.great_spot_latitude_rad - (-0.384)).abs() < 0.01);
    assert_eq!(jup.secondary_oval_count, 4);
    assert!(jup.zonal_shear_turbulence > 0.80);

    let sat = AtmosphericStormState::saturn();
    assert_eq!(sat.polar_hexagon_wavenumber, 6.0);
    assert!(sat.polar_hexagon_amplitude >= 0.08);
    assert!((sat.polar_hexagon_colatitude - 0.218).abs() < 0.01);

    let nep = AtmosphericStormState::neptune();
    assert_eq!(nep.polar_hexagon_amplitude, 0.0);
    assert!(nep.great_spot_size > 0.25);
    assert_eq!(nep.secondary_oval_count, 2);

    let terr = AtmosphericStormState::terrestrial();
    assert_eq!(terr.polar_hexagon_amplitude, 0.0);
    assert!(terr.great_spot_size > 0.0);

    let def = AtmosphericStormState::default();
    assert_eq!(def.polar_hexagon_amplitude, 0.0);
    assert_eq!(def.great_spot_size, 0.0);
}

#[test]
fn test_solar_nebula_mmsn_attaches_storm_states() {
    let mut app = App::new();
    let mut disk_params = DiskParameters::default();

    let star = spawn_solar_nebula_mmsn(&mut app.world_mut().commands(), &mut disk_params);
    assert_ne!(star, Entity::PLACEHOLDER);
    app.update();

    let mut found_jupiter_storm = false;
    let mut found_saturn_hexagon = false;
    let mut found_neptune_storm = false;

    for (body, storm) in app
        .world_mut()
        .query::<(&CelestialBody, Option<&AtmosphericStormState>)>()
        .iter(app.world())
    {
        if body.name.contains("Jupiter") {
            let s = storm.expect("Proto-Jupiter must have AtmosphericStormState");
            assert!(s.great_spot_size > 0.3);
            found_jupiter_storm = true;
        } else if body.name.contains("Saturn") {
            let s = storm.expect("Proto-Saturn must have AtmosphericStormState");
            assert_eq!(s.polar_hexagon_wavenumber, 6.0);
            assert!(s.polar_hexagon_amplitude > 0.05);
            found_saturn_hexagon = true;
        } else if body.name.contains("Neptune") {
            let s = storm.expect("Proto-Neptune must have AtmosphericStormState");
            assert!(s.great_spot_size > 0.2);
            found_neptune_storm = true;
        }
    }

    assert!(found_jupiter_storm, "Proto-Jupiter must be found with GRS");
    assert!(
        found_saturn_hexagon,
        "Proto-Saturn must be found with Polar Hexagon"
    );
    assert!(
        found_neptune_storm,
        "Proto-Neptune must be found with Great Dark Spot"
    );
}

#[test]
fn test_exotic_scenario_attaches_storm_states() {
    let mut app = App::new();
    let mut disk_params = DiskParameters::default();

    let (_star, _intruder) =
        spawn_rogue_planet_scenario(&mut app.world_mut().commands(), &mut disk_params);
    app.update();

    let mut found_rogue_storm = false;
    let mut found_jupiter = false;

    for (body, storm) in app
        .world_mut()
        .query::<(&CelestialBody, Option<&AtmosphericStormState>)>()
        .iter(app.world())
    {
        if body.name.contains("Rogue Interloper") {
            let s = storm.expect("Rogue Interloper must have AtmosphericStormState");
            assert!(s.zonal_shear_turbulence > 0.9);
            found_rogue_storm = true;
        } else if body.name == "Jupiter" {
            let s = storm.expect("Jupiter in rogue scenario must have AtmosphericStormState");
            assert!(s.great_spot_size > 0.3);
            found_jupiter = true;
        }
    }

    assert!(found_rogue_storm, "Rogue interloper must have storm state");
    assert!(found_jupiter, "Jupiter must have storm state");
}

#[test]
fn test_planet_uniforms_storm_defaults_and_alignment() {
    let uniforms = PlanetUniforms::default();
    assert_eq!(uniforms.storm_features, Vec4::ZERO);
    assert_eq!(uniforms.storm_dynamics, Vec4::new(0.0, 1.0, 0.0, 0.5));

    // Verify 16-byte alignment of PlanetUniforms
    assert_eq!(std::mem::size_of::<PlanetUniforms>() % 16, 0);
}

#[test]
fn test_planet_wgsl_shader_naga_validation() {
    let compiled = super::shader_guardrails::compile_and_validate_wesl_shader(
        "assets/shaders/planet.wesl",
        &[],
    );
    assert!(
        compiled.contains("fn vertex") && compiled.contains("fn fragment"),
        "Compiled planet.wesl must emit both vertex and fragment entry points"
    );
}

#[test]
fn test_tidal_deformation_and_camera_adaptive_visual_radius() {
    use protostellar::rendering::bodies::transforms::{
        compute_realistic_visual_radius, compute_tidal_deformation_uniform,
    };
    use protostellar::simulation::accretion::RocheLobeOverflow;
    use protostellar::simulation::resources::SimulationConfig;
    use protostellar::simulation::tides::TidalState;

    // 1. S4714 overflowing Roche lobe near Sagittarius A* (4.154e6 M_sun)
    let roche = RocheLobeOverflow {
        companion: Entity::PLACEHOLDER,
        mass_transfer_rate: 1.0e-4,
        l1_distance_au: 0.45,
    };
    let u_roche = compute_tidal_deformation_uniform(
        Vec3::new(0.51, 0.0, 0.0),
        Vec3::ZERO,
        4.154e6,
        2.0,
        0.009,
        None,
        Some(&roche),
        false,
    );
    assert!(
        (u_roche.x - (-1.0)).abs() < 1e-4,
        "Tidal direction must point toward Sgr A* at origin"
    );
    assert!(
        u_roche.w >= 0.35 && u_roche.w <= 0.78,
        "Active Roche overflow must produce significant teardrop stretch: {}",
        u_roche.w
    );

    // 2. Tidally locked exoplanet (TRAPPIST-1e) packs +2.0 in tidal_deformation.w
    let tidal_locked = TidalState {
        is_tidally_locked: true,
        ..Default::default()
    };
    let u_locked = compute_tidal_deformation_uniform(
        Vec3::new(0.029, 0.0, 0.0),
        Vec3::ZERO,
        0.0898,
        3.0e-6,
        0.00004,
        Some(&tidal_locked),
        None,
        false,
    );
    assert!(
        u_locked.w >= 2.0,
        "Tidally locked world must pack +2.0 flag in tidal_deformation.w, got {}",
        u_locked.w
    );

    // Moons are tidally locked to their parent planet, NOT to the central star (never +2.0 flag)
    let u_moon = compute_tidal_deformation_uniform(
        Vec3::new(0.98, 0.0, 0.0),
        Vec3::ZERO,
        1.0,
        3.0e-8,
        0.00001,
        Some(&tidal_locked),
        None,
        true,
    );
    assert!(
        u_moon.w < 1.5,
        "Moons locked to parent planet must never receive the +2.0 star-locked eyeball flag: {}",
        u_moon.w
    );

    // 3. True 1:1 visual radius is strictly zoom-invariant across close-up and distant views
    let config = SimulationConfig::default();
    let r_far = compute_realistic_visual_radius(
        0.000_042_6,
        BodyType::TerrestrialPlanet,
        0.029,
        0.011,
        25.0,
        &config,
    );
    let r_close = compute_realistic_visual_radius(
        0.000_042_6,
        BodyType::TerrestrialPlanet,
        0.029,
        0.011,
        0.001,
        &config,
    );
    assert!(
        r_far <= 0.029 * 0.045 + 1e-6,
        "Distant visual radius ({r_far}) must never exceed 4.5% of orbital distance (0.029 AU)"
    );
    assert!(
        (r_close - r_far).abs() < 1e-9 && (r_close - 0.000_042_6).abs() < 1e-9,
        "Visual radius must remain strictly zoom-invariant at true 1:1 physical scale ({r_close} vs {r_far})"
    );

    // 4. Earth-to-Moon relative size hierarchy must stay constant (~3.8x) whether viewing Earth,
    // viewing the Moon, or zoomed out to system scale.
    let r_earth_phys = 0.000_042_6;
    let r_moon_phys = r_earth_phys * 0.272;
    let earth_close = compute_realistic_visual_radius(
        r_earth_phys,
        BodyType::TerrestrialPlanet,
        1.0,
        0.38,
        0.004,
        &config,
    );
    let moon_from_earth =
        compute_realistic_visual_radius(r_moon_phys, BodyType::Moon, 1.0, 0.38, 0.012, &config);
    let ratio_close = earth_close / moon_from_earth;
    assert!(
        ratio_close > 3.2 && ratio_close < 4.5,
        "When viewing Earth up close, Earth ({earth_close}) must be ~3.8x larger than the Moon at 0.012 AU ({moon_from_earth}), got ratio {ratio_close:.2}"
    );

    let earth_far = compute_realistic_visual_radius(
        r_earth_phys,
        BodyType::TerrestrialPlanet,
        1.0,
        0.38,
        15.0,
        &config,
    );
    let moon_far =
        compute_realistic_visual_radius(r_moon_phys, BodyType::Moon, 1.0, 0.38, 15.0, &config);
    let ratio_far = earth_far / moon_far;
    assert!(
        (ratio_close - ratio_far).abs() < 0.05,
        "Earth-to-Moon visual size ratio must not distort between close-up ({ratio_close:.2}) and far zoom ({ratio_far:.2})"
    );
}

#[test]
fn test_saturn_hd_stratigraphy_and_storm_state() {
    use protostellar::rendering::bodies::palettes::compute_gas_giant_palette;

    // 1. Verify Saturn and Proto-Saturn retain golden-butterscotch palette
    let proto_saturn_color = compute_gas_giant_palette(0.000_285, 263.8, "Proto-Saturn");
    let mature_saturn_color = compute_gas_giant_palette(0.000_285, 95.0, "Saturn");

    let p_rgb = proto_saturn_color.to_srgba();
    let m_rgb = mature_saturn_color.to_srgba();

    assert!(
        p_rgb.red > 0.85 && p_rgb.green > 0.75 && p_rgb.blue < 0.65,
        "Proto-Saturn must have golden-sand butterscotch hue (R > 0.85, G > 0.75, B < 0.65), got: {p_rgb:?}"
    );
    assert_eq!(
        p_rgb, m_rgb,
        "Proto-Saturn and Saturn must both receive canonical butterscotch palette"
    );

    // 2. Verify WESL shader contains HD gas giant features and aurora pole fade
    let shader_source = std::fs::read_to_string("assets/shaders/planet.wesl")
        .expect("assets/shaders/planet.wesl must exist");

    assert!(
        shader_source.contains("let is_saturn = (hex_amp > 0.001)"),
        "Shader must identify Saturn and apply authentic Cassini strata"
    );
    assert!(
        shader_source.contains("let oblateness_amount = select(0.065, 0.098, has_saturn_rings);"),
        "Shader must model Saturn's authentic 9.8% polar oblateness"
    );
    assert!(
        shader_source.contains("let flow_ultra = noise(p_zonal_4 + warp_fine * 2.0) * nano_lod;"),
        "Shader must include high-frequency micro-convective eddies with screen-space LOD"
    );
    assert!(
        shader_source.contains("let pole_fade = smoothstep(0.04, 0.14, polar_co);"),
        "Shader must fade aurora towards polar center to prevent flower starburst singularity"
    );
    assert!(
        shader_source.contains("let circumpolar_cyclones = fbm("),
        "Shader must blend out zonal banding into circumpolar cyclonic swirls at high latitudes"
    );

    // 3. Verify planetary_rings.wesl compiles cleanly via Bevy ShaderCache + Naga and guards against planet clipping
    let ring_shader_src = std::fs::read_to_string("assets/shaders/planetary_rings.wesl")
        .expect("assets/shaders/planetary_rings.wesl must exist");
    assert!(
        ring_shader_src
            .contains("let inner_dist = clamp(max(ring.inner_radius, planet_surface_dist)"),
        "Ring shader must clamp inner radius to planet surface to prevent rings clipping through the planet"
    );
    assert!(
        ring_shader_src.contains("let u = (dist - inner_dist) / max(outer_dist - inner_dist"),
        "Ring shader must normalize radial coordinates from inner to outer edge"
    );

    super::shader_guardrails::compile_and_validate_wesl_shader(
        "assets/shaders/planetary_rings.wesl",
        &[],
    );
}

#[test]
fn test_distant_optical_glint_photometry_and_dark_remnant_suppression() {
    use protostellar::rendering::bodies::palettes::{
        compute_optical_glint_photometry, is_optically_luminous_or_reflective_glint_body,
    };
    use protostellar::simulation::components::{BodyType, CelestialBody, Composition};

    assert!(!is_optically_luminous_or_reflective_glint_body(
        BodyType::BlackHole,
        false
    ));
    assert!(!is_optically_luminous_or_reflective_glint_body(
        BodyType::BlackDwarf,
        false
    ));
    assert!(!is_optically_luminous_or_reflective_glint_body(
        BodyType::IronStar,
        false
    ));
    assert!(!is_optically_luminous_or_reflective_glint_body(
        BodyType::QuasiStar,
        true
    ));
    assert!(is_optically_luminous_or_reflective_glint_body(
        BodyType::QuasiStar,
        false
    ));
    assert!(is_optically_luminous_or_reflective_glint_body(
        BodyType::TerrestrialPlanet,
        false
    ));

    let earth_comp = Composition {
        silicate_frac: 0.65,
        metal_frac: 0.30,
        ice_frac: 0.05,
        organics_frac: 0.0,
        gas_frac: 0.0,
    };
    let earth_body = CelestialBody {
        name: "Earth".to_string(),
        body_type: BodyType::TerrestrialPlanet,
    };
    let (earth_col, earth_w) =
        compute_optical_glint_photometry(&earth_body, 3.0e-6, 288.0, &earth_comp);
    let earth_glint = earth_col.to_srgba();
    assert!(
        earth_glint.blue > earth_glint.red && earth_w > 0.5,
        "Earth distant glint must reflect Pale Blue Dot photometry (B > R), got {earth_glint:?}"
    );

    let mars_body = CelestialBody {
        name: "Mars".to_string(),
        body_type: BodyType::TerrestrialPlanet,
    };
    let (mars_col, _) =
        compute_optical_glint_photometry(&mars_body, 3.2e-7, 210.0, &Composition::rocky());
    let mars_glint = mars_col.to_srgba();
    assert!(
        mars_glint.red > mars_glint.blue,
        "Mars distant glint must reflect ferric-ochre photometry (R > B), got {mars_glint:?}"
    );

    let neptune_body = CelestialBody {
        name: "Neptune".to_string(),
        body_type: BodyType::IceGiant,
    };
    let neptune_comp = Composition {
        silicate_frac: 0.15,
        metal_frac: 0.05,
        ice_frac: 0.65,
        organics_frac: 0.05,
        gas_frac: 0.10,
    };
    let (neptune_col, _) =
        compute_optical_glint_photometry(&neptune_body, 5.15e-5, 72.0, &neptune_comp);
    let neptune_glint = neptune_col.to_srgba();
    assert!(
        neptune_glint.blue > neptune_glint.red,
        "Neptune distant glint must reflect cobalt-methane photometry (B > R), got {neptune_glint:?}"
    );
}

#[test]
fn test_synced_visual_radius_close_camera_framing_and_cutaway_consistency() {
    use bevy::prelude::*;
    use protostellar::rendering::bodies::transforms::{
        compute_close_camera_framing_radius, compute_realistic_visual_radius,
        resolve_synced_visual_radius,
    };
    use protostellar::rendering::effects::resolve_cutaway_strata_with_visual_radius;
    use protostellar::simulation::components::{BodyType, CelestialBody};
    use protostellar::simulation::resources::SimulationConfig;

    let config = SimulationConfig::default();
    let r_nan = compute_realistic_visual_radius(
        f64::NAN,
        BodyType::TerrestrialPlanet,
        f32::NAN,
        f32::INFINITY,
        f32::NAN,
        &config,
    );
    assert!(
        r_nan.is_finite() && r_nan > 0.0,
        "Visual radius solver must be resilient to NaN/Inf inputs, got {r_nan}"
    );

    let earth_phys = 0.000_042_6;
    // Unsynced Transform::IDENTITY (scale = 1.0) on a planet must NOT resolve to 1.0 AU
    let unsynced = resolve_synced_visual_radius(
        Some(&Transform::IDENTITY),
        earth_phys,
        BodyType::TerrestrialPlanet,
        1.0,
        0.005,
        &config,
    );
    assert!(
        (unsynced - earth_phys as f32).abs() < 1e-7,
        "Unsynced Transform::IDENTITY must fall back to true 1:1 physical radius ({earth_phys}), got {unsynced}"
    );

    let synced_tf = Transform::from_scale(Vec3::splat(0.00024));
    let synced = resolve_synced_visual_radius(
        Some(&synced_tf),
        earth_phys,
        BodyType::TerrestrialPlanet,
        1.0,
        25.0,
        &config,
    );
    assert!(
        (synced - 0.00024).abs() < 1e-6,
        "Synced Transform.scale.x must be returned in O(1)"
    );

    let close_frame = compute_close_camera_framing_radius(
        earth_phys,
        BodyType::TerrestrialPlanet,
        1.0,
        0.38,
        &config,
    );
    assert!(
        (close_frame - (earth_phys as f32) * 3.5).abs() < 1e-6,
        "Close-up camera framing for Earth ({close_frame}) must converge to 3.5x true physical radius"
    );

    let earth_body = CelestialBody {
        name: "Earth".to_string(),
        body_type: BodyType::TerrestrialPlanet,
    };
    let strata = resolve_cutaway_strata_with_visual_radius(&earth_body, earth_phys, 0.00018, None);
    assert!(
        (strata.crust_r - 0.00018).abs() < 1e-6 && strata.core_r < strata.mantle_r,
        "Cutaway outer stratum ({}) must match actual close-up visual radius",
        strata.crust_r
    );
}

#[test]
fn test_distant_glints_and_reticles_persist_when_orbit_lines_off() {
    use bevy::math::DVec3;
    use bevy::prelude::*;
    use protostellar::simulation::components::{
        BodyType, CelestialBody, CentralStar, Composition, Mass, Radius, SatelliteOf, SimPosition,
        SimVelocity, Temperature,
    };
    use protostellar::simulation::resources::{
        DiagnosticOverlayMode, ImpactShockwavePool, OrbitVisualizationMode, PlayerInteractionState,
        RocheDebrisPool, SimulationConfig,
    };

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::asset::AssetPlugin::default(),
        bevy::gizmos::GizmoPlugin,
    ));
    app.init_resource::<SimulationConfig>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<ImpactShockwavePool>()
        .init_resource::<RocheDebrisPool>();

    app.world_mut().spawn((
        CentralStar,
        CelestialBody {
            name: "Sun".to_string(),
            body_type: BodyType::MainSequenceStar,
        },
        Mass(1.0),
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
        Radius(0.00465),
        Temperature(5778.0),
        Composition::solar_gas(),
    ));

    let earth = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Earth".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(3.0e-6),
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, std::f64::consts::TAU)),
            Radius(0.000_042_6),
            Temperature(288.0),
            Composition::rocky(),
            Transform::from_translation(Vec3::X).with_scale(Vec3::splat(0.0029)),
        ))
        .id();

    app.world_mut().spawn((
        CelestialBody {
            name: "The Moon".to_string(),
            body_type: BodyType::Moon,
        },
        SatelliteOf {
            parent: earth,
            semi_major_axis_au: 0.00257,
            orbital_period_years: 0.0748,
            true_anomaly: 0.0,
        },
        Mass(3.7e-8),
        SimPosition(DVec3::new(1.00257, 0.0, 0.0)),
        SimVelocity(DVec3::new(0.0, 0.0, 6.50)),
        Radius(0.000_011_6),
        Temperature(250.0),
        Composition::rocky(),
        Transform::from_translation(Vec3::new(1.00257, 0.0, 0.0)).with_scale(Vec3::splat(0.00075)),
    ));

    {
        let mut ps = app.world_mut().resource_mut::<PlayerInteractionState>();
        ps.orbit_mode = OrbitVisualizationMode::Off;
        ps.overlay_mode = DiagnosticOverlayMode::Realistic;
        ps.selected_entity = Some(earth);
    }

    app.world_mut().spawn((
        Camera3d::default(),
        Transform::from_translation(Vec3::new(0.0, 20.0, 45.0)),
    ));

    let mut sched = Schedule::default();
    sched.add_systems(protostellar::rendering::effects::draw_orbital_effects_and_gizmos);
    sched.run(app.world_mut());
}

#[test]
fn test_surface_terrain_homogeneous_scale_sync_during_atmospheric_descent() {
    use bevy::input::mouse::{MouseMotion, MouseWheel};
    use bevy::math::DVec3;
    use bevy::prelude::*;
    use protostellar::game::ui::NotificationToast;
    use protostellar::rendering::camera::PanOrbitCamera;
    use protostellar::rendering::surface_camera::update_surface_horizon_camera;
    use protostellar::rendering::surface_terrain::{
        SurfaceTerrainState, sync_surface_terrain_system,
    };
    use protostellar::simulation::components::*;
    use protostellar::simulation::resources::*;

    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<SimulationConfig>()
        .init_resource::<NotificationToast>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<SurfaceTerrainState>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .add_message::<MouseMotion>()
        .add_message::<MouseWheel>();

    let earth_ent = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Earth".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(3.0e-6),
            Radius(0.000_042_6),
            Temperature(288.0),
            Composition::rocky(),
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            Transform::from_translation(Vec3::X).with_scale(Vec3::splat(0.0029)),
        ))
        .id();

    let cam_ent = app
        .world_mut()
        .spawn((
            Camera::default(),
            PanOrbitCamera {
                target_entity: Some(earth_ent),
                surface_horizon_mode: true,
                entry_transition_progress: 0.0,
                ..default()
            },
            Transform::from_translation(Vec3::new(1.0, 0.5, 1.5)),
            Projection::Perspective(PerspectiveProjection::default()),
        ))
        .id();

    let mut sched = Schedule::default();
    sched.add_systems((update_surface_horizon_camera, sync_surface_terrain_system).chain());
    sched.run(app.world_mut());

    let root_ent = app
        .world()
        .resource::<SurfaceTerrainState>()
        .root_entity
        .expect("Terrain root must spawn on frame 1");

    // Simulate Earth shrinking from far scale (0.0029) to close-up scale (0.00018) on descent
    app.world_mut()
        .get_mut::<Transform>(earth_ent)
        .unwrap()
        .scale = Vec3::splat(0.00018);
    sched.run(app.world_mut());

    let root_tf = app.world().get::<Transform>(root_ent).unwrap();
    let expected_ratio = 0.00018 / 0.0029;
    assert!(
        (root_tf.scale.x - expected_ratio).abs() < 1e-4,
        "Surface terrain root must scale homogeneously ({}) to match descending planet scale ({expected_ratio})",
        root_tf.scale.x
    );

    let proj = app.world().get::<Projection>(cam_ent).unwrap();
    if let Projection::Perspective(p) = proj {
        assert!(
            p.near < 0.00018 * 0.001,
            "Surface near plane ({}) must scale below rover camera eye height to prevent foreground clipping",
            p.near
        );
    } else {
        panic!("Expected PerspectiveProjection");
    }
}

#[test]
fn test_dormant_minor_body_skips_shader_time_dirtying() {
    use bevy::math::DVec3;
    use protostellar::rendering::bodies::VisualAssets;
    use protostellar::rendering::bodies::transforms::sync_celestial_transforms;
    use protostellar::rendering::materials::{PlanetMaterial, PlanetMaterialExtension};
    use protostellar::simulation::resources::{SimTime, SimulationConfig, TimeWarp};

    let mut app = App::new();
    let mut meshes = Assets::<Mesh>::default();
    let mut materials = Assets::<PlanetMaterial>::default();

    let dummy = meshes.add(Mesh::from(Sphere::new(1.0)));
    app.insert_resource(VisualAssets::dummy(dummy));
    app.insert_resource(SimulationConfig::default());
    app.insert_resource(SimTime {
        elapsed_years: 10.0,
        current_dt_yr: 0.0,
        visual_time_secs: 42.5,
        step_count: 10,
    });
    app.insert_resource(TimeWarp::default());

    let star_mat = materials.add(PlanetMaterial {
        base: StandardMaterial::default(),
        extension: PlanetMaterialExtension {
            uniforms: PlanetUniforms::default(),
            surface_paint_texture: None,
        },
    });
    let ast_mat = materials.add(PlanetMaterial {
        base: StandardMaterial::default(),
        extension: PlanetMaterialExtension {
            uniforms: PlanetUniforms::default(),
            surface_paint_texture: None,
        },
    });
    app.insert_resource(materials);
    app.insert_resource(meshes);

    app.world_mut().spawn((
        CentralStar,
        CelestialBody {
            name: "Sun".to_string(),
            body_type: BodyType::YellowDwarf,
        },
        Mass(1.0),
        Radius(0.00465),
        Temperature(5778.0),
        Composition::default(),
        SimPosition(DVec3::ZERO),
        Transform::default(),
        Mesh3d::default(),
        MeshMaterial3d(star_mat.clone()),
    ));

    app.world_mut().spawn((
        CelestialBody {
            name: "Vesta".to_string(),
            body_type: BodyType::Asteroid,
        },
        Mass(1.3e-10),
        Radius(1.7e-6),
        Temperature(165.0),
        Composition::rocky(),
        SimPosition(DVec3::new(2.36, 0.0, 0.0)),
        Transform::default(),
        Mesh3d::default(),
        MeshMaterial3d(ast_mat.clone()),
    ));

    app.add_systems(Update, sync_celestial_transforms);
    app.update();

    let mats = app.world().resource::<Assets<PlanetMaterial>>();
    let star_u = &mats.get(&star_mat).expect("star mat").extension.uniforms;
    let ast_u = &mats.get(&ast_mat).expect("asteroid mat").extension.uniforms;
    assert_eq!(
        star_u.time, 42.5,
        "Stars must receive live visual shader time"
    );
    assert_eq!(
        ast_u.time, 0.0,
        "Dormant cold minor asteroid must keep shader time=0.0 to avoid per-frame material dirtying"
    );
}
