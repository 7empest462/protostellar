//! Phase 2 integration tests:
//! - Observatory native 36-bin graphical bar charts (Transit, RV, Astrometry, Discoveries, Spectrum)
//! - Binary Roche-lobe mass transfer, Classical Nova flashes, Chandrasekhar Type Ia detonation,
//!   and X-Ray Binary luminosity / jet coupling
//! - *First Galaxies (z = 6 -> 1)* scenario lifecycle & preset inference

use bevy::math::DVec3;
use bevy::prelude::*;

use protostellar::game::ui::observatory_panel::{
    OBSERVATORY_CHART_BINS, sample_observatory_primary_bars, sample_observatory_spectrum_bars,
};
use protostellar::simulation::accretion::{
    CataclysmicVariable, XRayBinaryAccretion, compute_xray_binary_luminosity_solar,
    process_classical_novae, process_roche_lobe_overflow,
};
use protostellar::simulation::components::{
    BlackHoleStarState, BodyType, CelestialBody, Luminosity, Mass, Radius, RelativisticJetState,
    SimPosition, SimVelocity, SupernovaEvent, Temperature,
};
use protostellar::simulation::observatory::{
    ObservatorySample, ObservatoryState, ObservatoryViewMode, TransmissionSpectrum,
    spectrum_wavelength_grid,
};
use protostellar::simulation::resources::{SimTime, SimulationConfig};
use protostellar::simulation::scenarios::{ActiveScenarioState, LoadScenarioEvent, ScenarioPreset};
use protostellar::simulation::serialization::{CelestialBodySave, infer_scenario_preset};

#[test]
fn test_observatory_native_graphical_bars_for_transit_rv_astrometry_and_spectrum() {
    let mut obs = ObservatoryState {
        noise_enabled: false,
        ..Default::default()
    };
    // Inject a clear transit dip in the middle of the rolling light curve
    obs.light_curve_flux.clear();
    for i in 0..96 {
        let flux = if (40..56).contains(&i) { 0.985 } else { 1.0 };
        obs.light_curve_flux.push_back(flux);
    }
    obs.view_mode = ObservatoryViewMode::TransitAndSpectrum;
    let (h_tr, _c_tr) = sample_observatory_primary_bars(&obs);
    assert_eq!(h_tr.len(), OBSERVATORY_CHART_BINS);
    assert!(
        h_tr[18] < h_tr[0] * 0.5,
        "Transit dip in the center of the light curve must produce visibly shorter bars"
    );

    // Populate RV and astrometry samples
    for i in 0..48 {
        let phase = f64::from(i) * 0.25;
        obs.samples.push_back(ObservatorySample {
            time_yr: f64::from(i) * 0.01,
            flux_true: 1.0,
            flux_noisy: 1.0,
            rv_true_ms: 15.0 * phase.sin(),
            rv_noisy_ms: 15.0 * phase.sin(),
            astrom_x_uas: 12.0 * phase.cos(),
            astrom_y_uas: 12.0 * phase.sin(),
        });
    }
    obs.view_mode = ObservatoryViewMode::RadialVelocity;
    let (h_rv, _c_rv) = sample_observatory_primary_bars(&obs);
    assert!(
        h_rv.iter().copied().fold(0.0_f32, f32::max) > 0.80
            && h_rv.iter().copied().fold(1.0_f32, f32::min) < 0.20,
        "RV sinusoidal wobble must span both positive and negative bar heights"
    );

    // Attach a 48-bin spectrum and verify 36-bin spectral bar resampling
    let mut abs = [0.10_f32; 48];
    abs[24] = 0.95;
    obs.view_mode = ObservatoryViewMode::TransitAndSpectrum;
    obs.inspected_spectrum = Some(TransmissionSpectrum {
        target_name: "Earth-Analog".to_string(),
        wavelengths_um: spectrum_wavelength_grid(),
        absorption_norm: abs,
        transit_depth_ppm: 84.0,
        detected_species: Vec::new(),
    });
    let (h_sp, _c_sp) = sample_observatory_spectrum_bars(&obs);
    assert!(
        h_sp[18] > 0.85 && h_sp[0] < 0.25,
        "Transmission spectrum peak must map cleanly into the 36-bin graphical bars"
    );
}

#[test]
fn test_roche_mass_transfer_chandrasekhar_type_ia_and_xray_binary() {
    let (lx_low, edd_low) = compute_xray_binary_luminosity_solar(1.0e-8, 10.0);
    let (lx_high, edd_high) = compute_xray_binary_luminosity_solar(1.0e-4, 10.0);
    assert!(lx_high > lx_low && edd_high > edd_low);
    assert!(
        edd_high <= 5.0 + 1e-9,
        "Super-Eddington slim-disk saturation must cap at 5 L_Edd, got {edd_high}"
    );

    // 1. White dwarf crossing 1.44 M_sun Chandrasekhar limit triggers zero-remnant Type Ia supernova
    let mut app = App::new();
    app.insert_resource(SimulationConfig {
        enable_accretion: true,
        base_dt_yr: 30_000.0,
        ..Default::default()
    });
    app.insert_resource(SimTime {
        current_dt_yr: 30_000.0,
        ..Default::default()
    });
    app.add_message::<SupernovaEvent>();
    app.add_systems(Update, process_roche_lobe_overflow);

    let _donor = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Red Giant Donor".to_string(),
                body_type: BodyType::RedGiant,
            },
            Mass(1.2),
            Radius(0.40),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
            Temperature(3800.0),
            Luminosity(100.0),
        ))
        .id();
    let wd_accretor = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "CO White Dwarf".to_string(),
                body_type: BodyType::WhiteDwarf,
            },
            Mass(1.435),
            Radius(5.0e-5),
            SimPosition(DVec3::new(0.75, 0.0, 0.0)),
            SimVelocity(DVec3::ZERO),
            Temperature(18_000.0),
            Luminosity(0.01),
        ))
        .id();

    app.update();

    let events: Vec<SupernovaEvent> = app
        .world()
        .resource::<Messages<SupernovaEvent>>()
        .iter_current_update_messages()
        .cloned()
        .collect();
    assert_eq!(
        events.len(),
        1,
        "Crossing Chandrasekhar limit must emit a Type Ia SupernovaEvent"
    );
    assert_eq!(
        events[0].remnant_mass_solar, 0.0,
        "Type Ia thermonuclear detonation must leave zero remnant mass"
    );
    assert!(
        app.world().get_entity(wd_accretor).is_err(),
        "Completely disrupted Type Ia white dwarf must despawn"
    );
}

#[test]
fn test_classical_nova_flash_and_xray_binary_jet_accretion() {
    // 1. Classical Nova flashes temperature & luminosity
    let mut nova_app = App::new();
    nova_app.add_message::<SupernovaEvent>();
    nova_app.add_systems(Update, process_classical_novae);
    let cv_wd = nova_app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Nova WD".to_string(),
                body_type: BodyType::WhiteDwarf,
            },
            SimPosition(DVec3::ZERO),
            Mass(1.0),
            Temperature(15_000.0),
            Luminosity(0.01),
            CataclysmicVariable {
                accreted_hydrogen_mass: 1.2e-4,
                nova_count: 0,
            },
        ))
        .id();
    nova_app.update();
    assert!(nova_app.world().get::<Temperature>(cv_wd).unwrap().0 >= 120_000.0);
    assert!(nova_app.world().get::<Luminosity>(cv_wd).unwrap().0 >= 5.0e4);

    // 3. Accreting Black Hole gains XRayBinaryAccretion and boosts jet luminosity
    let mut xrb_app = App::new();
    xrb_app.insert_resource(SimulationConfig {
        enable_accretion: true,
        base_dt_yr: 10.0,
        ..Default::default()
    });
    xrb_app.insert_resource(SimTime {
        current_dt_yr: 10.0,
        ..Default::default()
    });
    xrb_app.add_message::<SupernovaEvent>();
    xrb_app.add_systems(Update, process_roche_lobe_overflow);
    let giant = xrb_app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Supergiant Donor".to_string(),
                body_type: BodyType::BlueSupergiant,
            },
            Mass(15.0),
            Radius(0.55),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
            Temperature(28_000.0),
            Luminosity(5.0e4),
        ))
        .id();
    let bh = xrb_app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Cygnus X-1 Analog".to_string(),
                body_type: BodyType::BlackHole,
            },
            Mass(12.0),
            Radius(2.4e-7),
            SimPosition(DVec3::new(0.85, 0.0, 0.0)),
            SimVelocity(DVec3::ZERO),
            Temperature(10.0),
            Luminosity(0.0),
            RelativisticJetState::black_hole(12.0),
        ))
        .id();
    xrb_app.update();
    let xrb = xrb_app
        .world()
        .get::<XRayBinaryAccretion>(bh)
        .expect("Accreting Black Hole must receive XRayBinaryAccretion");
    assert!(xrb.xray_luminosity_solar > 1.0e4 && xrb.m_dot_solar_per_yr > 0.0);
    assert!(xrb_app.world().get::<Luminosity>(bh).unwrap().0 >= xrb.xray_luminosity_solar);

    xrb_app.world_mut().get_mut::<SimPosition>(giant).unwrap().0 = DVec3::new(20.0, 0.0, 0.0);
    xrb_app.update();
    assert!(xrb_app.world().get::<XRayBinaryAccretion>(bh).is_none());
    assert_eq!(xrb_app.world().get::<Luminosity>(bh).unwrap().0, 0.0);
    let jet = xrb_app.world().get::<RelativisticJetState>(bh).unwrap();
    assert!(!jet.is_accreting);
    assert_eq!(jet.synchrotron_luminosity, 0.0);
}

#[test]
fn test_roche_accretion_sums_multiple_donors() {
    let mut app = App::new();
    app.insert_resource(SimulationConfig {
        enable_accretion: true,
        base_dt_yr: 10.0,
        ..Default::default()
    });
    app.insert_resource(SimTime {
        current_dt_yr: 10.0,
        ..Default::default()
    });
    app.add_message::<SupernovaEvent>();
    app.add_systems(Update, process_roche_lobe_overflow);

    let bh = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Central Black Hole".into(),
                body_type: BodyType::BlackHole,
            },
            Mass(12.0),
            Radius(2.4e-7),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
            Luminosity(0.0),
            RelativisticJetState::black_hole(12.0),
        ))
        .id();
    for x in [-1.0, 1.0] {
        app.world_mut().spawn((
            CelestialBody {
                name: format!("Donor {x}"),
                body_type: BodyType::BlueSupergiant,
            },
            Mass(15.0),
            Radius(0.55),
            SimPosition(DVec3::new(x, 0.0, 0.0)),
            SimVelocity(DVec3::ZERO),
            Temperature(28_000.0),
            Luminosity(5.0e4),
        ));
    }

    app.update();

    let xrb = app
        .world()
        .get::<XRayBinaryAccretion>(bh)
        .expect("the accretor must retain the aggregate binary accretion state");
    let q = 15.0_f64 / 12.0;
    let q_cbrt = q.cbrt();
    let q_23 = q_cbrt * q_cbrt;
    let roche_radius = (0.49 * q_23 / (0.6 * q_23 + (1.0 + q_cbrt).ln())) * 1.0;
    let expected_single_rate =
        ((0.55 * 1.15 - roche_radius) / roche_radius * 1.0e-4).clamp(1.0e-9, 1.0e-3);
    // Donors are processed sequentially, so the second pair sees the accretor mass already
    // increased by the first transfer (~1e-3 M_sun on 12 M_sun). That shifts q and the Eggleton
    // rate at the ~1e-6 relative level, so compare with a relative tolerance. A missing or
    // double-counted donor would be off by ~50-100%.
    let expected_total = 2.0 * expected_single_rate;
    assert!(
        (xrb.m_dot_solar_per_yr - expected_total).abs() < expected_total * 1.0e-4,
        "both donor rates should contribute: got {}, expected {}",
        xrb.m_dot_solar_per_yr,
        2.0 * expected_single_rate
    );
    let (expected_luminosity, _) =
        compute_xray_binary_luminosity_solar(xrb.m_dot_solar_per_yr, 12.0);
    // The system evaluates L_X with the accretor mass after transfer (~12.002 M_sun), so allow a
    // small relative tolerance instead of an absolute one on a ~1e5 L_sun quantity.
    assert!(
        (xrb.xray_luminosity_solar - expected_luminosity).abs() < expected_luminosity * 1.0e-3,
        "L_X {} vs expected {}",
        xrb.xray_luminosity_solar,
        expected_luminosity
    );
}

#[test]
fn test_roche_transfer_conserves_linear_momentum() {
    let mut app = App::new();
    app.insert_resource(SimulationConfig {
        enable_accretion: true,
        base_dt_yr: 1.0,
        ..Default::default()
    });
    app.insert_resource(SimTime {
        current_dt_yr: 1.0,
        ..Default::default()
    });
    app.add_message::<SupernovaEvent>();
    app.add_systems(Update, process_roche_lobe_overflow);

    let donor = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Overflowing Donor".into(),
                body_type: BodyType::RedGiant,
            },
            Mass(1.2),
            Radius(0.4),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::X),
        ))
        .id();
    let accretor = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "White Dwarf Accretor".into(),
                body_type: BodyType::WhiteDwarf,
            },
            Mass(0.6),
            Radius(5.0e-5),
            SimPosition(DVec3::new(0.75, 0.0, 0.0)),
            SimVelocity(DVec3::Y),
        ))
        .id();
    let momentum_before = DVec3::X * 1.2 + DVec3::Y * 0.6;

    app.update();

    let donor_mass = app.world().get::<Mass>(donor).unwrap().0;
    let accretor_mass = app.world().get::<Mass>(accretor).unwrap().0;
    let donor_velocity = app.world().get::<SimVelocity>(donor).unwrap().0;
    let accretor_velocity = app.world().get::<SimVelocity>(accretor).unwrap().0;
    let momentum_after = donor_velocity * donor_mass + accretor_velocity * accretor_mass;
    assert!(momentum_after.distance(momentum_before) < 1.0e-12);
}

#[test]
fn test_first_galaxies_scenario_loads_steps_and_infers_preset() {
    let mut app = crate::create_simulation_test_app();
    app.world_mut()
        .write_message(LoadScenarioEvent(ScenarioPreset::FirstGalaxies));
    app.update();

    assert_eq!(
        app.world().resource::<ActiveScenarioState>().current_preset,
        ScenarioPreset::FirstGalaxies
    );

    let mut total_bodies = 0usize;
    let mut quasar_lrd_count = 0usize;
    let mut smbh_count = 0usize;
    {
        let world = app.world_mut();
        let mut q = world.query::<(
            &CelestialBody,
            &SimPosition,
            &SimVelocity,
            Option<&BlackHoleStarState>,
        )>();
        for (body, pos, vel, opt_bhs) in q.iter(world) {
            assert!(
                pos.0.is_finite() && vel.0.is_finite(),
                "FirstGalaxies body {} has non-finite kinematics",
                body.name
            );
            total_bodies += 1;
            if opt_bhs.is_some() {
                quasar_lrd_count += 1;
            }
            if body.body_type == BodyType::BlackHole {
                smbh_count += 1;
            }
        }
    }
    assert_eq!(
        total_bodies, 39,
        "FirstGalaxies should spawn 3 nuclei + 36 starburst disk stars"
    );
    assert_eq!(quasar_lrd_count, 2);
    assert_eq!(smbh_count, 1);

    // Step simulation and verify zero NaNs
    for _ in 0..5 {
        app.update();
    }
    {
        let world = app.world_mut();
        let mut q = world.query::<&SimPosition>();
        for pos in q.iter(world) {
            assert!(pos.0.is_finite());
        }
    }

    // Verify preset inference from saved body names
    let inferred = infer_scenario_preset(&[CelestialBodySave {
        name: "GN-z11 Quasar Core".to_string(),
        body_type: BodyType::QuasiStar,
        ..Default::default()
    }]);
    assert_eq!(inferred, ScenarioPreset::FirstGalaxies);
}

#[test]
fn test_first_galaxies_companions_start_on_non_radial_inspiral_orbits() {
    let mut app = crate::create_simulation_test_app();
    app.world_mut()
        .write_message(LoadScenarioEvent(ScenarioPreset::FirstGalaxies));
    app.update();

    let (core_pos, core_vel, companions) = {
        let world = app.world_mut();
        let mut query = world.query::<(&CelestialBody, &SimPosition, &SimVelocity)>();
        let rows = query
            .iter(world)
            .map(|(body, position, velocity)| (body.name.clone(), position.0, velocity.0))
            .collect::<Vec<_>>();
        let (core_name, core_pos, core_vel) = rows
            .iter()
            .find(|(name, _, _)| name == "GN-z11 Quasar Core")
            .expect("central quasar core");
        let companions = rows
            .iter()
            .filter(|(name, _, _)| {
                name == "JADES-z6 Starburst Core" || name == "LRD-Gamma Dwarf Halo"
            })
            .map(|(name, pos, vel)| (name.clone(), *pos, *vel))
            .collect::<Vec<_>>();
        assert_eq!(core_name, "GN-z11 Quasar Core");
        (*core_pos, *core_vel, companions)
    };

    assert_eq!(companions.len(), 2);
    for (name, position, velocity) in companions {
        let relative_position = position - core_pos;
        let relative_velocity = velocity - core_vel;
        let tangential_fraction = relative_position.cross(relative_velocity).length()
            / (relative_position.length() * relative_velocity.length());
        assert!(
            tangential_fraction > 0.75,
            "{name} begins on a nearly radial trajectory (tangential fraction {tangential_fraction:.3})"
        );
    }

    app.update();
    let mut core = app
        .world_mut()
        .query_filtered::<&SimVelocity, With<protostellar::simulation::components::CentralStar>>();
    let central_velocity = core
        .iter(app.world())
        .next()
        .expect("FirstGalaxies central quasar velocity")
        .0;
    assert!(
        central_velocity.length() > 1e-8,
        "the central quasar must not be pinned to the origin"
    );
}
