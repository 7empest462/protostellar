//! Milestone 15 regression tests: Exoplanet Transit Photometry & JWST-Style Transmission
//! Spectroscopy Observatory (`Shift+B`).

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::game::ui::observatory_panel::{
    format_detected_species_badges, format_light_curve_chart, format_transmission_spectrum_chart,
};
use protostellar::simulation::components::{
    BiosphereState, BodyType, CelestialBody, CentralStar, ElementalComposition, PlanetaryClimate,
    Radius, SimPosition, VolatileInventory,
};
use protostellar::simulation::economy::ScienceData;
use protostellar::simulation::observatory::{
    FIRST_BIOSIGNATURE_SCIENCE_BONUS, FIRST_TRANSIT_SCIENCE_BONUS, ObservatoryState,
    award_observatory_discoveries, compute_quadratic_limb_darkening_flux,
    compute_transit_impact_parameter, synthesize_transmission_spectrum, update_observatory_system,
};
use protostellar::utils::constants::{EARTH_RADIUS_AU, SOLAR_RADIUS_AU};

#[test]
fn transit_depth_matches_rp_over_rstar_squared_and_limb_darkening_behaves_physically() {
    let k = 0.10; // Jupiter-sized planet (R_p / R_star = 0.10 -> 1.00% = 10,000 ppm)
    let flux_uniform = compute_quadratic_limb_darkening_flux(0.0, k, 0.0, 0.0);
    let dip_uniform = 1.0 - flux_uniform;
    assert!(
        (dip_uniform - k * k).abs() < 1e-12,
        "central uniform-disk transit dip must equal (R_p/R_star)^2 = {}, got {dip_uniform}",
        k * k
    );

    // Limb darkening makes central transit deeper than grazing near-limb transit
    let flux_center = compute_quadratic_limb_darkening_flux(0.0, k, 0.42, 0.22);
    let flux_limb = compute_quadratic_limb_darkening_flux(0.85, k, 0.42, 0.22);
    assert!(
        flux_center < flux_limb,
        "central transit ({flux_center}) must be deeper than limb transit ({flux_limb})"
    );

    // Outside stellar disk -> no dip
    assert_eq!(
        compute_quadratic_limb_darkening_flux(1.25, k, 0.42, 0.22),
        1.0
    );

    // Impact parameter: in front of star -> Some(0.0), behind star -> None
    let b_front = compute_transit_impact_parameter(
        DVec3::ZERO,
        DVec3::new(0.0, 0.0, 1.0),
        DVec3::Z,
        SOLAR_RADIUS_AU,
    );
    assert_eq!(b_front, Some(0.0));
    let b_behind = compute_transit_impact_parameter(
        DVec3::ZERO,
        DVec3::new(0.0, 0.0, -1.0),
        DVec3::Z,
        SOLAR_RADIUS_AU,
    );
    assert_eq!(b_behind, None);
}

#[test]
fn transmission_spectra_distinguish_earth_and_venus() {
    // 1. Earth: H2O + O2/O3 biosignature
    let earth_elem = ElementalComposition::terrestrial_earth_like();
    let earth_vol = VolatileInventory {
        atmospheric_pressure_bar: 1.0,
        ocean_coverage_frac: 0.71,
        ..Default::default()
    };
    let earth_bio = BiosphereState {
        habitability_score: 0.92,
        biomass_coverage_frac: 0.65,
        ..Default::default()
    };
    let earth_climate = PlanetaryClimate {
        surface_temperature_k: 288.0,
        ..Default::default()
    };
    let earth_spec = synthesize_transmission_spectrum(
        "Earth",
        BodyType::TerrestrialPlanet,
        EARTH_RADIUS_AU,
        SOLAR_RADIUS_AU,
        Some(&earth_elem),
        Some(&earth_vol),
        Some(&earth_bio),
        Some(&earth_climate),
    );
    assert!(
        earth_spec
            .detected_species
            .iter()
            .any(|s| s.formula == "H2O"),
        "Earth spectrum must detect H2O"
    );
    assert!(
        earth_spec
            .detected_species
            .iter()
            .any(|s| s.formula == "O2/O3" && s.is_biosignature),
        "Earth spectrum must detect O2/O3 biosignature"
    );

    // 2. Venus: CO2-dominated greenhouse
    let venus_elem = ElementalComposition {
        carbon_dioxide: 0.015,
        nitrogen: 0.0005,
        water: 0.00001,
        ..ElementalComposition::terrestrial_earth_like()
    }
    .normalized();
    let venus_vol = VolatileInventory {
        atmospheric_pressure_bar: 92.0,
        ocean_coverage_frac: 0.0,
        ..Default::default()
    };
    let venus_spec = synthesize_transmission_spectrum(
        "Venus",
        BodyType::TerrestrialPlanet,
        EARTH_RADIUS_AU * 0.95,
        SOLAR_RADIUS_AU,
        Some(&venus_elem),
        Some(&venus_vol),
        None,
        None,
    );
    assert!(
        venus_spec
            .detected_species
            .iter()
            .any(|s| s.formula == "CO2"),
        "Venus spectrum must detect strong CO2 band"
    );
    assert!(
        !venus_spec
            .detected_species
            .iter()
            .any(|s| s.is_biosignature),
        "Venus must not report a biosignature"
    );
}

#[test]
fn transmission_spectra_distinguish_titan_jupiter_and_airless_moon() {
    // 3. Titan: N2 + CH4 hazy atmosphere
    let titan_elem = ElementalComposition {
        nitrogen: 0.045,
        methane: 0.018,
        water: 0.42,
        silicates: 0.45,
        ..ElementalComposition::terrestrial_earth_like()
    }
    .normalized();
    let titan_vol = VolatileInventory {
        atmospheric_pressure_bar: 1.45,
        ocean_coverage_frac: 0.05,
        ..Default::default()
    };
    let titan_spec = synthesize_transmission_spectrum(
        "Titan",
        BodyType::Moon,
        EARTH_RADIUS_AU * 0.40,
        SOLAR_RADIUS_AU,
        Some(&titan_elem),
        Some(&titan_vol),
        None,
        None,
    );
    assert!(
        titan_spec
            .detected_species
            .iter()
            .any(|s| s.formula == "CH4"),
        "Titan spectrum must detect CH4"
    );

    // 4. Jupiter: H2/He gas giant + NH3
    let jup_elem = ElementalComposition::gas_giant_jupiter_saturn();
    let jup_spec = synthesize_transmission_spectrum(
        "Jupiter",
        BodyType::GasGiant,
        EARTH_RADIUS_AU * 11.2,
        SOLAR_RADIUS_AU,
        Some(&jup_elem),
        None,
        None,
        None,
    );
    assert!(
        jup_spec
            .detected_species
            .iter()
            .any(|s| s.formula == "H2/He"),
        "Jupiter spectrum must detect H2/He"
    );
    assert!(
        jup_spec.detected_species.iter().any(|s| s.formula == "NH3"),
        "Jupiter spectrum must detect NH3"
    );

    // 5. Airless Moon: flat continuum with zero detected atmospheric species
    let moon_vol = VolatileInventory {
        atmospheric_pressure_bar: 0.0,
        ocean_coverage_frac: 0.0,
        ..Default::default()
    };
    let moon_spec = synthesize_transmission_spectrum(
        "Moon",
        BodyType::Moon,
        EARTH_RADIUS_AU * 0.27,
        SOLAR_RADIUS_AU,
        Some(&ElementalComposition::mercury_metal_rich()),
        Some(&moon_vol),
        None,
        None,
    );
    assert_eq!(moon_spec.detected_species.len(), 0);
}

#[test]
fn observatory_science_data_rewards_are_deduplicated() {
    let mut obs = ObservatoryState::default();
    let mut sci = ScienceData::default();
    let start_pts = sci.points;

    let first = award_observatory_discoveries(&mut obs, &mut sci, "Earth", true, 100.0);
    assert_eq!(
        first,
        FIRST_TRANSIT_SCIENCE_BONUS + FIRST_BIOSIGNATURE_SCIENCE_BONUS
    );
    assert_eq!(
        sci.points,
        start_pts + FIRST_TRANSIT_SCIENCE_BONUS + FIRST_BIOSIGNATURE_SCIENCE_BONUS
    );

    // Repeated transit of the same world awards zero additional Science Data
    let second = award_observatory_discoveries(&mut obs, &mut sci, "Earth", true, 101.0);
    assert_eq!(second, 0.0);
    assert_eq!(
        sci.points,
        start_pts + FIRST_TRANSIT_SCIENCE_BONUS + FIRST_BIOSIGNATURE_SCIENCE_BONUS
    );
}

#[test]
fn observatory_ecs_system_and_panel_formatters_run_cleanly() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.init_resource::<ObservatoryState>();
    app.init_resource::<ScienceData>();
    app.add_systems(Update, update_observatory_system);

    app.world_mut().spawn((
        CentralStar,
        CelestialBody {
            name: "Sun".into(),
            body_type: BodyType::MainSequenceStar,
        },
        SimPosition(DVec3::ZERO),
        Radius(SOLAR_RADIUS_AU),
    ));

    // Place Earth directly on the +Z observer line of sight in front of the Sun
    app.world_mut().spawn((
        CelestialBody {
            name: "Earth".into(),
            body_type: BodyType::TerrestrialPlanet,
        },
        SimPosition(DVec3::new(0.0, 0.0, 1.0)),
        Radius(EARTH_RADIUS_AU),
        ElementalComposition::terrestrial_earth_like(),
        VolatileInventory {
            atmospheric_pressure_bar: 1.0,
            ocean_coverage_frac: 0.71,
            ..Default::default()
        },
        BiosphereState {
            habitability_score: 0.90,
            biomass_coverage_frac: 0.60,
            ..Default::default()
        },
    ));

    app.update();

    let obs = app.world().resource::<ObservatoryState>();
    assert_eq!(obs.active_transiting_body.as_deref(), Some("Earth"));
    assert!(
        obs.current_dip_ppm > 70.0,
        "expected Earth transit dip ~84–100 ppm, got {}",
        obs.current_dip_ppm
    );
    assert!(obs.detected_transits.contains("Earth"));
    assert!(obs.detected_biosignatures.contains("Earth"));

    let lc = format_light_curve_chart(obs);
    assert!(lc.contains("Earth"));
    let spec = obs
        .inspected_spectrum
        .as_ref()
        .expect("spectrum must be populated");
    let chart = format_transmission_spectrum_chart(spec);
    let badges = format_detected_species_badges(spec);
    assert!(chart.contains("Earth"));
    assert!(badges.contains("BIOSIGNATURE"));
}
