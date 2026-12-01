//! Stage M2 Planetary Physics Hardening Regression Tests (M#1–M#3, M#5–M#7).

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::simulation::atmosphere_escape::{
    AtmosphericEscapeConfig, AtmosphericEscapeState, AtmosphericStrippedEvent, P_RAM_1AU,
    calculate_erkaev_roche_correction, calculate_magnetopause_radius,
    calculate_photoevaporation_rate, update_atmospheric_escape_evolution,
};
use protostellar::simulation::biology::civilization::habitability_tracking_system;
use protostellar::simulation::components::*;
use protostellar::simulation::geology::{
    EpochTargetPlanet, GeologicalState, TimelineScrubber, sync_geological_evolution_system,
};
use protostellar::simulation::resources::*;
use protostellar::simulation::scenarios::{ActiveScenarioState, ScenarioPreset};
use protostellar::simulation::thermodynamics::{
    StarIgnitionEvent, hydrostatic_pressure_bar, update_thermodynamics,
};
use protostellar::utils::constants::{
    AU_TO_METERS, EARTH_MASS_KG, EARTH_MASS_SOLAR, EARTH_RADIUS_AU, G_SI, SOLAR_MASS_KG,
};
use protostellar::utils::math::OrbitalElements;

/// M#1 & M#2: Hydrostatic pressure scales physically with gravity/area, and a planet orbiting
/// a dark Black Hole still receives full radiative heating from a luminous companion star.
#[test]
fn test_m2_hydrostatic_pressure_scaling_and_black_hole_companion_irradiation() {
    let p_earth = hydrostatic_pressure_bar(1e-6, EARTH_MASS_SOLAR, EARTH_RADIUS_AU);
    let p_mars = hydrostatic_pressure_bar(1e-6, 0.107 * EARTH_MASS_SOLAR, 0.532 * EARTH_RADIUS_AU);
    assert!(
        p_earth > p_mars * 0.7 && p_earth > 0.5 && p_mars > 0.5,
        "Hydrostatic pressure must scale physically with M/R^4: Earth={p_earth:.3} bar, Mars={p_mars:.3} bar"
    );

    let mut app = App::new();
    app.add_message::<StarIgnitionEvent>()
        .add_message::<PlanetaryEngulfmentEvent>()
        .add_message::<SupernovaEvent>();
    app.insert_resource(SimulationConfig::default());
    app.insert_resource(TimeWarp::default());
    app.insert_resource(SimTime {
        elapsed_years: 100.0,
        current_dt_yr: 1.0,
        ..default()
    });
    app.add_systems(Update, update_thermodynamics);

    // Nearest host: dark Black Hole at origin (T = 0 K, L = 0 L_sun)
    app.world_mut().spawn((
        CentralStar,
        SimPosition(DVec3::ZERO),
        Mass(10.0),
        Radius(2.0e-7),
        Temperature(0.0),
        Luminosity(0.0),
        IgnitionState {
            is_ignited: true,
            fusion_fraction: 1.0,
            ..default()
        },
        CelestialBody {
            name: "Central BH".into(),
            body_type: BodyType::BlackHole,
        },
    ));

    // Companion luminous Sun-like star 1.0 AU away from the planet
    app.world_mut().spawn((
        SimPosition(DVec3::new(1.5, 0.0, 0.0)),
        Mass(1.0),
        Radius(0.00465),
        Temperature(5778.0),
        Luminosity(1.0),
        IgnitionState {
            is_ignited: true,
            fusion_fraction: 1.0,
            ..default()
        },
        CelestialBody {
            name: "Companion Star".into(),
            body_type: BodyType::MainSequenceStar,
        },
    ));

    // Planet 0.5 AU from the dark BH, 1.0 AU from the luminous companion star
    let planet = app
        .world_mut()
        .spawn((
            SimPosition(DVec3::new(0.5, 0.0, 0.0)),
            SimVelocity(DVec3::ZERO),
            Mass(EARTH_MASS_SOLAR),
            Radius(EARTH_RADIUS_AU),
            Temperature(250.0),
            Composition::rocky(),
            CelestialBody {
                name: "BH Companion World".into(),
                body_type: BodyType::TerrestrialPlanet,
            },
            VolatileInventory {
                delivered_water_m_earth: 0.0002,
                ocean_coverage_frac: 0.5,
                atmospheric_pressure_bar: 1.0,
                cometary_impact_count: 0,
            },
        ))
        .id();

    for _ in 0..10 {
        app.update();
    }

    let climate = app
        .world()
        .get::<PlanetaryClimate>(planet)
        .expect("planet must have PlanetaryClimate");
    assert!(
        climate.equilibrium_temperature_k > 230.0 && climate.surface_temperature_k > 260.0,
        "Companion star must heat planet even when nearest host is a dark BH: T_eq={:.1} K, T_surf={:.1} K",
        climate.equilibrium_temperature_k,
        climate.surface_temperature_k
    );
}

/// M#3: Normalized Earth core-volume geodynamo yields ~0.31 G and Chapman-Ferraro compressed
/// magnetopause sits at ~10 R_earth for quiet Solar wind.
#[test]
fn test_m2_quiet_earth_geodynamo_and_chapman_ferraro_magnetopause() {
    let mut app = App::new();
    app.add_message::<StarIgnitionEvent>()
        .add_message::<PlanetaryEngulfmentEvent>()
        .add_message::<SupernovaEvent>();
    app.insert_resource(SimulationConfig::default());
    app.insert_resource(TimeWarp::default());
    app.insert_resource(SimTime {
        elapsed_years: 100.0,
        current_dt_yr: 1.0,
        ..default()
    });
    app.add_systems(Update, update_thermodynamics);

    app.world_mut().spawn((
        CentralStar,
        SimPosition(DVec3::ZERO),
        Mass(1.0),
        Radius(0.00465),
        Temperature(5778.0),
        Luminosity(1.0),
        IgnitionState {
            is_ignited: true,
            fusion_fraction: 1.0,
            ..default()
        },
        CelestialBody {
            name: "Sun".into(),
            body_type: BodyType::MainSequenceStar,
        },
    ));

    let mut diff = InternalDifferentiation::default();
    diff.recalculate(EARTH_MASS_SOLAR, EARTH_RADIUS_AU, &Composition::rocky());
    diff.core_temp_k = 5700.0;
    let mut spin = SpinState::default();
    spin.set_period_and_tilt(24.0, 23.4, EARTH_MASS_SOLAR, EARTH_RADIUS_AU);

    let earth = app
        .world_mut()
        .spawn((
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(DVec3::ZERO),
            Mass(EARTH_MASS_SOLAR),
            Radius(EARTH_RADIUS_AU),
            Temperature(288.0),
            Composition::rocky(),
            diff,
            spin,
            CelestialBody {
                name: "Earth".into(),
                body_type: BodyType::TerrestrialPlanet,
            },
        ))
        .id();

    app.update();

    let b_gauss = app
        .world()
        .get::<InternalDifferentiation>(earth)
        .unwrap()
        .magnetic_field_gauss;
    assert!(
        (0.25..=0.40).contains(&b_gauss),
        "Quiet Earth dipole field must sit near 0.31 G, got {b_gauss:.3} G"
    );

    let r_mp = calculate_magnetopause_radius(EARTH_RADIUS_AU, b_gauss, P_RAM_1AU);
    let r_mp_re = r_mp / EARTH_RADIUS_AU;
    assert!(
        (9.5..=11.5).contains(&r_mp_re),
        "Quiet Earth Chapman-Ferraro magnetopause must sit near 10-10.5 R_earth, got {r_mp_re:.2} R_earth"
    );
}

/// M#2 & M#5: Energy-limited XUV photoevaporation lacks the spurious 1/4 factor, companion stars
/// with `IgnitionState` drive escape, mature presets apply stellar age offset, and high-warp
/// escape uses exponential reservoir clamping.
#[test]
fn test_m2_multi_star_xuv_escape_factor_of_4_age_offset_and_exponential_clamp() {
    // 1. Exact energy-limited formula without spurious 1/4 factor
    let m_solar = EARTH_MASS_SOLAR;
    let r_au = EARTH_RADIUS_AU;
    let f_xuv = 1.0;
    let eta = 0.15;
    let r_hill = 0.01;
    let rate = calculate_photoevaporation_rate(m_solar, r_au, f_xuv, eta, r_hill);
    let r_m = r_au * AU_TO_METERS;
    let r_xuv_m = r_m * 1.25;
    let k_tide = calculate_erkaev_roche_correction(r_au, r_hill);
    let expected_kg_s = (eta * std::f64::consts::PI * r_m * r_xuv_m * r_xuv_m * f_xuv)
        / (G_SI * m_solar * SOLAR_MASS_KG * k_tide);
    let expected_rate = expected_kg_s * (3.155_76e13 / EARTH_MASS_KG);
    assert!(
        ((rate - expected_rate) / expected_rate).abs() < 1e-6,
        "Photoevaporation rate must match exact Watson/Erkaev formula without 1/4 factor: got {rate:.4e}, expected {expected_rate:.4e}"
    );

    // 2. Compare XUV flux on mature SolarNebulaMmsn (4.5 Gyr) vs young AccretionDiskGenesis (0 Gyr),
    //    using a companion star (IgnitionState without CentralStar) to verify multi-star discovery.
    let run_escape = |preset: ScenarioPreset, dt_yr: f64| -> (f64, f32) {
        let mut app = App::new();
        app.add_message::<AtmosphericStrippedEvent>();
        app.insert_resource(SimulationConfig::default());
        app.insert_resource(TimeWarp::default());
        app.insert_resource(SimTime {
            elapsed_years: 10.0,
            current_dt_yr: dt_yr,
            ..default()
        });
        app.insert_resource(AtmosphericEscapeConfig::default());
        app.insert_resource(ActiveScenarioState {
            current_preset: preset,
            ..default()
        });
        app.add_systems(Update, update_atmospheric_escape_evolution);

        // Companion star (NO CentralStar marker, only IgnitionState)
        app.world_mut().spawn((
            SimPosition(DVec3::ZERO),
            Mass(1.0),
            Radius(0.00465),
            Luminosity(1.0),
            IgnitionState {
                is_ignited: true,
                fusion_fraction: 1.0,
                ..default()
            },
            CelestialBody {
                name: "Companion Sun".into(),
                body_type: BodyType::MainSequenceStar,
            },
        ));

        let planet = app
            .world_mut()
            .spawn((
                SimPosition(DVec3::new(0.10, 0.0, 0.0)),
                Mass(2.0 * EARTH_MASS_SOLAR),
                Radius(1.3 * EARTH_RADIUS_AU),
                Temperature(900.0),
                Composition {
                    gas_frac: 0.05,
                    silicate_frac: 0.65,
                    metal_frac: 0.30,
                    ice_frac: 0.0,
                    organics_frac: 0.0,
                },
                VolatileInventory {
                    delivered_water_m_earth: 0.0001,
                    ocean_coverage_frac: 0.0,
                    atmospheric_pressure_bar: 50.0,
                    cometary_impact_count: 0,
                },
                CelestialBody {
                    name: "Close Sub-Neptune".into(),
                    body_type: BodyType::SuperEarth,
                },
            ))
            .id();

        app.update();
        let state = app
            .world()
            .get::<AtmosphericEscapeState>(planet)
            .expect("companion star with IgnitionState must drive AtmosphericEscapeState");
        let comp = app.world().get::<Composition>(planet).unwrap();
        (state.xuv_flux_w_m2, comp.gas_frac as f32)
    };

    let (xuv_mature, _) = run_escape(ScenarioPreset::SolarNebulaMmsn, 1.0);
    let (xuv_young, gas_after_huge_step) = run_escape(ScenarioPreset::AccretionDiskGenesis, 5.0e6);
    assert!(
        xuv_young > xuv_mature * 50.0,
        "Mature SolarNebulaMmsn (4.5 Gyr) must have far lower XUV flux than young T-Tauri disk: mature={xuv_mature:.3e}, young={xuv_young:.3e}"
    );
    assert!(
        gas_after_huge_step.is_finite() && gas_after_huge_step >= 0.0,
        "Exponential clamping must keep gas fraction finite and non-negative on huge high-warp step: {gas_after_huge_step}"
    );
}

/// M#6 & M#7: Earth GOE/oxygen/vegetation curves stay gated to Earth only (never Mars/Venus),
/// and technosignature requires a mature biosphere + evolutionary dwell time.
#[test]
fn test_m2_geology_earth_only_goe_and_mature_biosphere_technosignature() {
    // 1. Geology archetype gating
    let mut geo_app = App::new();
    geo_app.insert_resource(SimTime {
        elapsed_years: 4.5e9,
        current_dt_yr: 1.0e6,
        ..default()
    });
    geo_app.insert_resource(TimeWarp::default());
    geo_app.insert_resource(TimelineScrubber {
        auto_advance: true,
        target_planet: EpochTargetPlanet::Earth,
        ..default()
    });
    geo_app.add_systems(Update, sync_geological_evolution_system);

    let earth = geo_app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Earth".into(),
                body_type: BodyType::TerrestrialPlanet,
            },
            GeologicalState {
                geological_age_gyr: 4.45,
                ..GeologicalState::default_for_planet(EpochTargetPlanet::Earth)
            },
        ))
        .id();
    let mars = geo_app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Mars".into(),
                body_type: BodyType::TerrestrialPlanet,
            },
            GeologicalState {
                geological_age_gyr: 4.45,
                ..GeologicalState::default_for_planet(EpochTargetPlanet::Mars)
            },
        ))
        .id();
    let venus = geo_app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Venus".into(),
                body_type: BodyType::TerrestrialPlanet,
            },
            GeologicalState {
                geological_age_gyr: 4.45,
                ..GeologicalState::default_for_planet(EpochTargetPlanet::Venus)
            },
        ))
        .id();

    geo_app.update();

    let earth_geo = geo_app.world().get::<GeologicalState>(earth).unwrap();
    let mars_geo = geo_app.world().get::<GeologicalState>(mars).unwrap();
    let venus_geo = geo_app.world().get::<GeologicalState>(venus).unwrap();

    assert!(
        earth_geo.oxygen_level_pal > 0.8 && earth_geo.terrestrial_vegetation_fraction > 0.8,
        "Earth at 4.45 Gyr must express GOE oxygen and vegetation: O2={}, veg={}",
        earth_geo.oxygen_level_pal,
        earth_geo.terrestrial_vegetation_fraction
    );
    assert_eq!(
        mars_geo.oxygen_level_pal, 0.0,
        "Mars must not inherit Earth's GOE oxygen curve"
    );
    assert_eq!(
        mars_geo.terrestrial_vegetation_fraction, 0.0,
        "Mars must not inherit Earth's terrestrial vegetation curve"
    );
    assert_eq!(
        venus_geo.oxygen_level_pal, 0.0,
        "Venus must not inherit Earth's GOE oxygen curve"
    );
    assert_eq!(
        venus_geo.ocean_oxidation_progress, 0.0,
        "Venus must not inherit Earth's ocean oxidation curve"
    );

    // 2. Mature biosphere + evolutionary dwell gating for technosignature
    let mut bio_app = App::new();
    bio_app.insert_resource(SimTime {
        elapsed_years: 2_000_000.0,
        current_dt_yr: 10.0,
        ..default()
    });
    bio_app.insert_resource(TimeWarp::default());
    bio_app.add_systems(Update, habitability_tracking_system);

    bio_app.world_mut().spawn((
        CentralStar,
        CelestialBody {
            name: "Sun".into(),
            body_type: BodyType::MainSequenceStar,
        },
        Temperature(5778.0),
        SimPosition(DVec3::ZERO),
    ));

    let temperate = PlanetaryClimate {
        surface_temperature_k: 288.0,
        equilibrium_temperature_k: 255.0,
        greenhouse_delta_k: 33.0,
        albedo: 0.30,
        ice_coverage_frac: 0.10,
        cloud_coverage_frac: 0.45,
        climate_regime: ClimateRegime::TemperateHabitable,
        polar_ice_cap_latitude_deg: 72.0,
    };
    let stable_orbit = TrackedOrbit {
        central_entity: None,
        elements: OrbitalElements {
            semi_major_axis: 1.0,
            eccentricity: 0.02,
            ..default()
        },
        last_updated_yr: 0.0,
    };

    let microbial = bio_app
        .world_mut()
        .spawn((
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            temperate,
            stable_orbit.clone(),
            BiosphereState {
                habitability_score: 0.8,
                biomass_coverage_frac: 0.05,
                emergence_year: Some(1_999_990.0), // only 10 yr since abiogenesis
                technosignature: 0.0,
                ..default()
            },
        ))
        .id();

    let mature = bio_app
        .world_mut()
        .spawn((
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            temperate,
            stable_orbit,
            BiosphereState {
                habitability_score: 0.85,
                biomass_coverage_frac: 0.60,
                emergence_year: Some(1_500_000.0), // 500 kyr since abiogenesis
                technosignature: 0.0,
                ..default()
            },
        ))
        .id();

    bio_app.update();

    let microbial_tech = bio_app
        .world()
        .get::<BiosphereState>(microbial)
        .unwrap()
        .technosignature;
    let mature_tech = bio_app
        .world()
        .get::<BiosphereState>(mature)
        .unwrap()
        .technosignature;
    assert_eq!(
        microbial_tech, 0.0,
        "Freshly emerged microbial world must not jump to technosignature in 10 years"
    );
    assert!(
        mature_tech > 0.0,
        "Mature biosphere past evolutionary dwell time must advance technosignature"
    );
}
