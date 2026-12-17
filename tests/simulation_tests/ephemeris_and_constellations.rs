//! Integration tests for Phase 6: Real-Date JPL Ephemeris & Constellation Skybox.

use protostellar::rendering::effects::{
    BRIGHT_STAR_CATALOG, CONSTELLATION_SEGMENTS, equatorial_ra_dec_to_unit_dir,
};
use protostellar::simulation::scenarios::{
    HistoricalEphemerisPreset, JD_J2000, JPL_SOLAR_SYSTEM_ELEMENTS, compute_jpl_ephemeris_state,
    gregorian_to_julian_date,
};

#[test]
fn jpl_ephemeris_matches_j2000_distances_and_2020_great_conjunction() {
    // 1. Exact J2000 Julian Date
    let jd_j2000 = gregorian_to_julian_date(2000, 1, 1, 12.0);
    assert!((jd_j2000 - JD_J2000).abs() < 1e-9);

    // 2. J2000 heliocentric distances match Solar System reference
    let find_el = |name: &str| {
        JPL_SOLAR_SYSTEM_ELEMENTS
            .iter()
            .find(|e| e.name == name)
            .expect("planet")
    };
    let (earth_p, _) = compute_jpl_ephemeris_state(find_el("Earth"), JD_J2000, 1.0);
    let (jup_p, _) = compute_jpl_ephemeris_state(find_el("Jupiter"), JD_J2000, 1.0);
    let (nep_p, _) = compute_jpl_ephemeris_state(find_el("Neptune"), JD_J2000, 1.0);

    assert!((earth_p.length() - 1.0).abs() < 0.03);
    assert!((jup_p.length() - 5.2).abs() < 0.35);
    assert!((nep_p.length() - 30.1).abs() < 0.45);

    // 3. Dec 21, 2020 Great Conjunction: geocentric Jupiter-Saturn separation < 0.8 deg!
    let jd_conj = HistoricalEphemerisPreset::GreatConjunction2020.julian_date();
    let (e_2020, _) = compute_jpl_ephemeris_state(find_el("Earth"), jd_conj, 1.0);
    let (j_2020, _) = compute_jpl_ephemeris_state(find_el("Jupiter"), jd_conj, 1.0);
    let (s_2020, _) = compute_jpl_ephemeris_state(find_el("Saturn"), jd_conj, 1.0);

    let dir_j = (j_2020 - e_2020).normalize();
    let dir_s = (s_2020 - e_2020).normalize();
    let sep_deg = dir_j.dot(dir_s).clamp(-1.0, 1.0).acos().to_degrees();
    assert!(
        sep_deg < 0.8,
        "2020 Great Conjunction geocentric Jupiter-Saturn separation must be < 0.8° (got {sep_deg:.3}°)"
    );
}

#[test]
fn constellation_catalog_segments_and_unit_directions_are_valid() {
    assert!(BRIGHT_STAR_CATALOG.len() >= 60);
    assert!(CONSTELLATION_SEGMENTS.len() >= 50);
    assert_eq!(
        protostellar::simulation::scenarios::unix_secs_to_gregorian(0),
        (1970, 1, 1)
    );
    for &(a, b) in CONSTELLATION_SEGMENTS {
        assert!(a < BRIGHT_STAR_CATALOG.len() && b < BRIGHT_STAR_CATALOG.len());
        assert_ne!(a, b);
    }
    for star in BRIGHT_STAR_CATALOG {
        assert!(star.mag_v.is_finite());
        let dir = equatorial_ra_dec_to_unit_dir(star.ra_deg, star.dec_deg);
        assert!(
            (dir.length() - 1.0).abs() < 1e-4,
            "{} direction must be unit-length",
            star.name
        );
    }
}

#[test]
fn solar_almanac_preset_carries_bound_moons_with_host_planet() {
    use bevy::math::DVec3;
    use bevy::prelude::*;
    use protostellar::simulation::components::{
        BodyType, CelestialBody, CentralStar, Mass, SatelliteOf, SimPosition, SimVelocity,
    };
    use protostellar::simulation::scenarios::{
        ApplyEphemerisPresetEvent, SolarAlmanacState, handle_apply_ephemeris_preset_events_system,
    };

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<SolarAlmanacState>()
        .add_message::<ApplyEphemerisPresetEvent>()
        .add_systems(Update, handle_apply_ephemeris_preset_events_system);

    app.world_mut().spawn((
        CentralStar,
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
        Mass(1.0),
    ));
    let earth = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Earth".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, std::f64::consts::TAU)),
        ))
        .id();
    let moon = app
        .world_mut()
        .spawn((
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
            SimPosition(DVec3::new(1.00257, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, 6.50)),
        ))
        .id();

    app.world_mut().write_message(ApplyEphemerisPresetEvent(
        HistoricalEphemerisPreset::GreatConjunction2020,
    ));
    app.update();

    let e_pos = app.world().get::<SimPosition>(earth).unwrap().0;
    let m_pos = app.world().get::<SimPosition>(moon).unwrap().0;
    let sep = (m_pos - e_pos).length();
    assert!(
        (sep - 0.00257).abs() < 1e-6,
        "Moon must stay 0.00257 AU from Earth after Almanac jump (got {sep:.6} AU)"
    );

    // Planet Nine "(Super-Earth / Ice Giant)" must NEVER match "Earth"
    assert!(
        protostellar::simulation::scenarios::match_jpl_planet_elements(
            "Planet Nine (Super-Earth / Ice Giant)"
        )
        .is_none()
    );
    assert_eq!(
        protostellar::simulation::scenarios::match_jpl_planet_elements("Proto-Earth")
            .map(|e| e.name),
        Some("Earth")
    );
    assert_eq!(
        protostellar::simulation::scenarios::match_jpl_planet_elements("Pluto (Dwarf Planet)")
            .map(|e| e.name),
        Some("Pluto")
    );
}

#[test]
fn skybox_shader_contains_every_constellation_star_at_exact_ra_dec() {
    let skybox = std::fs::read_to_string("assets/shaders/skybox.wesl")
        .expect("assets/shaders/skybox.wesl must be readable");
    for star in BRIGHT_STAR_CATALOG {
        let ra_str = format!("{:.2}", star.ra_deg);
        let dec_str = format!("{:.2}", star.dec_deg);
        let matched = skybox.lines().any(|line| {
            line.contains("eval_ra_dec_star(") && line.contains(&ra_str) && line.contains(&dec_str)
        });
        assert!(
            matched,
            "Constellation star '{}' (RA={ra_str}, Dec={dec_str}) must exist at exact J2000 coordinates in skybox.wesl",
            star.name
        );
    }
}
