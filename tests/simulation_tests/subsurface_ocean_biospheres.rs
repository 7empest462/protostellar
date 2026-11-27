//! Milestone 7 tests: Procedural Exomoon & Subsurface Ocean Biospheres (Tidal Habitability).
//!
//! Verifies:
//! 1. An eccentric icy moon orbiting a gas giant at 5.2 AU (T_surf ~ 105 K) with tidal heating
//!    inside the liquid-mantle window (0.04–5.0 W/m²) develops a subsurface ocean biosphere
//!    and hydrothermal seafloor biomass.
//! 2. A zero-eccentricity frozen control moon (0 W/m² tidal flux) stays sterile.
//! 3. An Io-like hyper-volcanic runaway moon (> 5.0 W/m² or dry rock) does not develop an ocean.
//! 4. Inspector telemetry formats subsurface ocean habitability & vent biomass, and legacy
//!    `BiosphereState` JSON without the new fields deserializes cleanly via `#[serde(default)]`.

use bevy::prelude::*;
use protostellar::game::ui::telemetry_format::format_climate_biosphere_telemetry;
use protostellar::simulation::biology::systems::{
    evaluate_subsurface_ocean_habitability, update_subsurface_ocean_biospheres,
};
use protostellar::simulation::components::*;
use protostellar::simulation::resources::{SimTime, TimeWarp};
use protostellar::simulation::tides::TidalState;

#[test]
fn test_subsurface_ocean_habitability_window_and_legacy_serde_defaults() {
    // Europa/Enceladus sweet spot: icy crust (ice_frac >= 0.12), frozen surface (< 255 K), 0.15 W/m²
    let europa_hab = evaluate_subsurface_ocean_habitability(0.35, 105.0, 0.15);
    assert!(
        europa_hab >= 0.65,
        "Europa-like icy moon at 0.15 W/m² must have high subsurface ocean habitability (got {europa_hab:.2})"
    );

    // Zero-eccentricity frozen control moon (0.0 W/m²): frozen solid -> sterile
    let frozen_hab = evaluate_subsurface_ocean_habitability(0.35, 105.0, 0.0);
    assert_eq!(
        frozen_hab, 0.0,
        "Frozen moon without tidal heating must have 0.0 subsurface habitability"
    );

    // Io-like dry silicate moon or extreme volcanic runaway (> 5.0 W/m²): sterile
    assert_eq!(
        evaluate_subsurface_ocean_habitability(0.02, 110.0, 2.5),
        0.0
    );
    assert_eq!(
        evaluate_subsurface_ocean_habitability(0.35, 110.0, 8.0),
        0.0
    );

    // Legacy JSON without subsurface fields deserializes cleanly with 0.0 defaults
    let legacy_json = r#"{
        "habitability_score": 0.5,
        "biomass_coverage_frac": 0.1,
        "oxygen_fraction": 0.02,
        "emergence_year": null
    }"#;
    let decoded: BiosphereState =
        serde_json::from_str(legacy_json).expect("legacy BiosphereState JSON must deserialize");
    assert_eq!(decoded.subsurface_ocean_habitability, 0.0);
    assert_eq!(decoded.hydrothermal_biomass, 0.0);
}

#[test]
fn test_eccentric_icy_moon_at_5_2_au_evolves_hydrothermal_biosphere_while_frozen_control_stays_sterile()
 {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.init_resource::<TimeWarp>();
    app.init_resource::<SimTime>();
    app.add_systems(Update, update_subsurface_ocean_biospheres);

    app.world_mut().resource_mut::<TimeWarp>().is_paused = false;
    app.world_mut().resource_mut::<SimTime>().current_dt_yr = 250_000.0;

    // 1. Eccentric Europa-class icy moon at 5.2 AU (T_surf = 105 K, tidal flux = 0.22 W/m²)
    let europa_ent = app
        .world_mut()
        .spawn((
            CelestialBody {
                body_type: BodyType::Moon,
                name: "Europa-Like Exomoon".to_string(),
            },
            Composition {
                metal_frac: 0.08,
                silicate_frac: 0.52,
                ice_frac: 0.38,
                organics_frac: 0.02,
                gas_frac: 0.0,
            },
            Temperature(105.0),
            TidalState {
                tidal_heating_flux_w_m2: 0.22,
                ..default()
            },
        ))
        .id();

    // 2. Zero-eccentricity frozen control moon at 5.2 AU (T_surf = 105 K, tidal flux = 0.0 W/m²)
    let frozen_ent = app
        .world_mut()
        .spawn((
            CelestialBody {
                body_type: BodyType::Moon,
                name: "Frozen Control Moon".to_string(),
            },
            Composition {
                metal_frac: 0.08,
                silicate_frac: 0.52,
                ice_frac: 0.38,
                organics_frac: 0.02,
                gas_frac: 0.0,
            },
            Temperature(105.0),
            TidalState {
                tidal_heating_flux_w_m2: 0.0,
                ..default()
            },
        ))
        .id();

    for step in 1..=20 {
        app.world_mut().resource_mut::<SimTime>().elapsed_years = f64::from(step) * 250_000.0;
        app.update();
    }

    let europa_bio = app
        .world()
        .get::<BiosphereState>(europa_ent)
        .expect("Tidally heated icy moon must gain a subsurface BiosphereState");
    assert!(
        europa_bio.subsurface_ocean_habitability >= 0.70,
        "Expected high subsurface ocean habitability (got {:.2})",
        europa_bio.subsurface_ocean_habitability
    );
    assert!(
        europa_bio.hydrothermal_biomass >= 0.20,
        "Expected hydrothermal biomass to evolve over Myr timescales (got {:.2})",
        europa_bio.hydrothermal_biomass
    );
    assert!(
        europa_bio.emergence_year.is_some(),
        "Hydrothermal biosphere must record emergence_year"
    );

    // Frozen control moon must NOT gain a biosphere
    assert!(
        app.world().get::<BiosphereState>(frozen_ent).is_none(),
        "Zero-eccentricity frozen control moon must remain sterile"
    );

    // Inspector readout must display Subsurface Ocean & Vent Biomass
    let hud_str = format_climate_biosphere_telemetry(None, Some(europa_bio), None);
    assert!(
        hud_str.contains("Subsurface Hydrothermal") && hud_str.contains("Subsurface Ocean"),
        "Inspector telemetry must report subsurface hydrothermal biosphere (got: {hud_str})"
    );
}
