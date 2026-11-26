//! Milestone 5 tests: Granular 12-species `ElementalComposition`, condensation fronts,
//! mass-conserving mergers, preferential Jeans/XUV stripping, Inspector/CSV readouts, and save round-trips.

use bevy::prelude::*;
use protostellar::game::ui::inspector_panel::format_elemental_inventory_telemetry;
use protostellar::simulation::components::*;
use protostellar::simulation::serialization::CelestialBodySave;
use protostellar::simulation::telemetry::{PlanetaryTelemetrySample, SimulationTelemetryHistory};
use protostellar::utils::constants::*;

#[test]
fn test_elemental_presets_and_condensation_fronts_conserve_unit_mass() {
    let presets = [
        ElementalComposition::solar_nebula(),
        ElementalComposition::terrestrial_earth_like(),
        ElementalComposition::mercury_metal_rich(),
        ElementalComposition::gas_giant_jupiter_saturn(),
        ElementalComposition::ice_giant_uranus_neptune(),
        ElementalComposition::titan_n2_ch4(),
        ElementalComposition::icy_moon_europa_enceladus(),
        ElementalComposition::carbonaceous_chondrite(),
        ElementalComposition::supernova_ejecta(),
    ];
    for p in presets {
        assert!(
            (p.total_fraction() - 1.0).abs() < 1e-12,
            "Preset fractions must sum to 1.0 (got {})",
            p.total_fraction()
        );
        let bulk = p.to_bulk_composition();
        let bulk_sum = bulk.metal_frac
            + bulk.silicate_frac
            + bulk.ice_frac
            + bulk.organics_frac
            + bulk.gas_frac;
        assert!(
            (bulk_sum - 1.0).abs() < 1e-12,
            "Projected bulk composition must sum to 1.0 (got {bulk_sum})"
        );
    }

    // Protoplanetary condensation fronts: inner refractory vs mid-disk NH3/CO2 vs outer CH4/N2
    let inner = ElementalComposition::from_bulk_and_zone(
        &Composition::metal_rich(),
        700.0,
        0.39,
        2.7,
        BodyType::TerrestrialPlanet,
        "Vulcan",
    );
    let mid_ice = ElementalComposition::from_bulk_and_zone(
        &Composition::icy(),
        120.0,
        7.5,
        2.7,
        BodyType::Protoplanet,
        "Mid-Disk Ice",
    );
    let outer_ice = ElementalComposition::from_bulk_and_zone(
        &Composition::icy(),
        45.0,
        28.0,
        2.7,
        BodyType::Protoplanet,
        "Kuiper Body",
    );
    assert!(inner.iron > 0.50, "Inner refractory world must be Fe-rich");
    assert!(
        outer_ice.methane > mid_ice.methane && outer_ice.nitrogen > mid_ice.nitrogen,
        "Outer ultra-cold disk beyond CH4/N2 ice line must condense more CH4 & N2 than mid-disk"
    );
    assert!(
        (inner.total_fraction() - 1.0).abs() < 1e-12
            && (mid_ice.total_fraction() - 1.0).abs() < 1e-12
            && (outer_ice.total_fraction() - 1.0).abs() < 1e-12
    );

    // Exact mass-weighted blending on planetary merger
    let earth = ElementalComposition::terrestrial_earth_like();
    let titan = ElementalComposition::titan_n2_ch4();
    let m_a = 1.0 * EARTH_MASS_SOLAR;
    let m_b = 0.25 * EARTH_MASS_SOLAR;
    let merged = ElementalComposition::blend(&earth, m_a, &titan, m_b);
    let expected_fe = (earth.iron * m_a + titan.iron * m_b) / (m_a + m_b);
    let expected_ch4 = (earth.methane * m_a + titan.methane * m_b) / (m_a + m_b);
    assert!((merged.iron - expected_fe).abs() < 1e-12);
    assert!((merged.methane - expected_ch4).abs() < 1e-12);
    assert!((merged.total_fraction() - 1.0).abs() < 1e-12);
}

#[test]
fn test_preferential_photoevaporation_strips_light_h2_he_before_n2_co2_and_metals() {
    let mut sub_neptune = ElementalComposition::ice_giant_uranus_neptune();
    let initial_mass = 8.0 * EARTH_MASS_SOLAR;
    let initial_h2 = sub_neptune.hydrogen;
    let initial_fe_mass = initial_mass * sub_neptune.iron;
    let initial_co2_mass = initial_mass * sub_neptune.carbon_dioxide;

    // Strip 1.5 M_earth of gas (more than the ~1.28 M_earth H2 envelope, so H2 is fully gone and He is partially stripped)
    let stripped = sub_neptune.strip_preferential_gas(initial_mass, 1.5 * EARTH_MASS_SOLAR);
    let new_mass = initial_mass - stripped;

    assert!(
        sub_neptune.hydrogen < 1e-9 && initial_h2 > 0.10,
        "Lightest H2 must be stripped first before heavier gases"
    );
    assert!(
        sub_neptune.helium < ElementalComposition::ice_giant_uranus_neptune().helium,
        "He must be partially stripped once H2 is exhausted"
    );
    // Heavier CO2 and Fe absolute masses must be strictly conserved!
    let new_fe_mass = new_mass * sub_neptune.iron;
    let new_co2_mass = new_mass * sub_neptune.carbon_dioxide;
    assert!(
        (new_fe_mass - initial_fe_mass).abs() / initial_fe_mass < 1e-9,
        "Refractory iron mass must be strictly conserved during atmospheric stripping"
    );
    assert!(
        (new_co2_mass - initial_co2_mass).abs() / initial_co2_mass < 1e-9,
        "Heavy CO2 mass must be preserved while lighter H2/He are stripped"
    );
    assert!((sub_neptune.total_fraction() - 1.0).abs() < 1e-12);
}

#[test]
fn test_inspector_elemental_readout_and_csv_export_columns() {
    let earth_txt = format_elemental_inventory_telemetry(
        &ElementalComposition::terrestrial_earth_like(),
        EARTH_MASS_SOLAR,
    );
    assert!(earth_txt.contains("ELEMENTAL & MOLECULAR INVENTORY"));
    assert!(earth_txt.contains("Silicates"));
    assert!(earth_txt.contains("Fe "));
    assert!(earth_txt.contains("Ni "));
    assert!(earth_txt.contains("Other Metals"));
    assert!(earth_txt.contains("N2 "));
    assert!(earth_txt.contains("M⊕"));

    let jup_txt = format_elemental_inventory_telemetry(
        &ElementalComposition::gas_giant_jupiter_saturn(),
        JUPITER_MASS_SOLAR,
    );
    assert!(jup_txt.contains("H2 ") && jup_txt.contains("He ") && jup_txt.contains("CH4 "));
    assert!(jup_txt.contains("NH3 "));

    let sun_txt = format_elemental_inventory_telemetry(&ElementalComposition::solar_nebula(), 1.0);
    assert!(sun_txt.contains("M☉"));

    // CSV export emits all 12 elemental species columns when tracked_elemental is populated
    let mut history = SimulationTelemetryHistory {
        tracked_elemental: Some(ElementalComposition::titan_n2_ch4()),
        ..Default::default()
    };
    history.push_sample(PlanetaryTelemetrySample {
        sim_time_yr: 100.0,
        body_name: "Titan".to_string(),
        mass_earth: 0.0225,
        radius_km: 2575.0,
        semi_major_axis_au: 9.54,
        eccentricity: 0.028,
        surface_temp_k: 94.0,
        atmospheric_pressure_bar: 1.45,
        ocean_coverage_frac: 0.0,
        habitability_score: 0.0,
        biomass_coverage_frac: 0.0,
    });
    let csv = history.serialize_to_csv();
    assert!(csv.contains(
        ",H2_pct,He_pct,N2_pct,CH4_pct,NH3_pct,CO2_pct,H2O_pct,Organics_pct,Silicates_pct,Fe_pct,Ni_pct,OtherMetals_pct"
    ));
    assert!(csv.contains("100.00,Titan,"));
}

#[test]
fn test_elemental_composition_save_roundtrip_and_sync_system() {
    let titan_elem = ElementalComposition::titan_n2_ch4();
    let save = CelestialBodySave {
        name: "Titan".to_string(),
        body_type: BodyType::Moon,
        composition: titan_elem.to_bulk_composition(),
        elemental_composition: Some(titan_elem),
        ..Default::default()
    };
    let json = serde_json::to_string(&save).expect("serialize CelestialBodySave");
    let decoded: CelestialBodySave = serde_json::from_str(&json).expect("deserialize save");
    assert_eq!(decoded.elemental_composition, Some(titan_elem));

    // Verify ECS auto-sync attaches ElementalComposition to newly spawned bodies
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.init_resource::<protostellar::simulation::resources::DiskParameters>();
    app.add_systems(Update, sync_missing_elemental_compositions);
    let ent = app
        .world_mut()
        .spawn((
            CelestialBody {
                body_type: BodyType::IceGiant,
                name: "Neptune".to_string(),
            },
            Composition {
                metal_frac: 0.03,
                silicate_frac: 0.08,
                ice_frac: 0.67,
                organics_frac: 0.02,
                gas_frac: 0.20,
            },
            SimPosition(bevy::math::DVec3::new(30.0, 0.0, 0.0)),
            Temperature(72.0),
        ))
        .id();
    app.update();
    let synced = app
        .world()
        .get::<ElementalComposition>(ent)
        .expect("sync_missing_elemental_compositions must attach ElementalComposition");
    assert!(synced.hydrogen > 0.05 && synced.methane > 0.02 && synced.water > 0.25);
    assert!((synced.total_fraction() - 1.0).abs() < 1e-12);
}
