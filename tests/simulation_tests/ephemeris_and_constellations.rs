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
    assert!(BRIGHT_STAR_CATALOG.len() >= 28);
    assert!(CONSTELLATION_SEGMENTS.len() >= 20);
    for &(a, b) in CONSTELLATION_SEGMENTS {
        assert!(a < BRIGHT_STAR_CATALOG.len() && b < BRIGHT_STAR_CATALOG.len());
        assert_ne!(a, b);
    }
    for star in BRIGHT_STAR_CATALOG {
        let dir = equatorial_ra_dec_to_unit_dir(star.ra_deg, star.dec_deg);
        assert!(
            (dir.length() - 1.0).abs() < 1e-4,
            "{} direction must be unit-length",
            star.name
        );
    }
}
