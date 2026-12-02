//! Milestone 11: Scenario 6 ("Dying Sun: Billion-Year Exodus") & 5th Campaign Mission (`SolarTwilight`) tests.

use bevy::prelude::*;
use protostellar::simulation::biology::types::CivilizationState;
use protostellar::simulation::campaign::{
    CampaignMissionCompletedEvent, CampaignMissionFailedEvent, CampaignMissionId, CampaignPlugin,
    CampaignState, MissionStatus, StartCampaignMissionEvent,
};
use protostellar::simulation::components::*;
use protostellar::simulation::economy::ScienceData;
use protostellar::simulation::resources::*;
use protostellar::simulation::scenarios::{
    ActiveScenarioState, DYING_SUN_ASCENT_DURATION_YR, DYING_SUN_INITIAL_LUM_SOLAR,
    DYING_SUN_PEAK_LUM_SOLAR, ScenarioPreset, compute_dying_sun_red_giant_state,
    spawn_dying_sun_exodus, update_dying_sun_scenario_ascent,
};
use protostellar::utils::constants::SOLAR_RADIUS_AU;

#[test]
fn test_dying_sun_exodus_spawns_mature_solar_system_with_k1_earth_and_moons() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<DiskParameters>();

    app.add_systems(
        Startup,
        |mut commands: Commands, mut disk_params: ResMut<DiskParameters>| {
            spawn_dying_sun_exodus(&mut commands, &mut disk_params);
        },
    );
    app.update();

    let (star_body, star_lum, star_rad) = app
        .world_mut()
        .query_filtered::<(&CelestialBody, &Luminosity, &Radius), With<CentralStar>>()
        .single(app.world())
        .expect("Dying Sun central star must spawn");
    assert!(star_body.name.contains("Dying Sun"));
    assert!((star_lum.0 - DYING_SUN_INITIAL_LUM_SOLAR).abs() < 1e-6);
    assert!(star_rad.0 > SOLAR_RADIUS_AU * 1.5);

    let names: Vec<String> = app
        .world_mut()
        .query::<&CelestialBody>()
        .iter(app.world())
        .map(|b| b.name.clone())
        .collect();
    for expected in [
        "Mercury",
        "Venus",
        "Earth",
        "The Moon",
        "Mars",
        "Phobos",
        "Deimos",
        "Jupiter",
        "Io",
        "Europa",
        "Ganymede",
        "Callisto",
        "Saturn",
        "Enceladus",
        "Titan",
        "Uranus",
        "Neptune",
        "Pluto",
    ] {
        assert!(
            names.iter().any(|n| n.contains(expected)),
            "DyingSunExodus must spawn '{expected}', found {names:?}"
        );
    }

    let earth_civ = app
        .world_mut()
        .query::<(&CelestialBody, &CivilizationState, &BiosphereState)>()
        .iter(app.world())
        .find(|(b, ..)| b.name == "Earth")
        .expect("Earth must start with CivilizationState and BiosphereState");
    assert!(
        earth_civ.1.kardashev_level >= 1.1,
        "Earth must start at K1.1+ ready for Colony Ark evacuation"
    );
}

#[test]
fn test_dying_sun_red_giant_ascent_ramps_luminosity_and_thaws_outer_moons() {
    let (l0, t0, r0, rg0) = compute_dying_sun_red_giant_state(0.0);
    let (l_mid, t_mid, r_mid, rg_mid) =
        compute_dying_sun_red_giant_state(DYING_SUN_ASCENT_DURATION_YR * 0.55);
    let (l_end, t_end, r_end, rg_end) =
        compute_dying_sun_red_giant_state(DYING_SUN_ASCENT_DURATION_YR);

    assert!((l0 - DYING_SUN_INITIAL_LUM_SOLAR).abs() < 1e-6);
    assert!(!rg0);
    assert!(l_mid > 15.0 && rg_mid && t_mid < t0 && r_mid > r0 * 2.0);
    assert!((l_end - DYING_SUN_PEAK_LUM_SOLAR).abs() < 1e-6);
    assert!(rg_end && t_end < 3_700.0 && r_end > SOLAR_RADIUS_AU * 20.0);

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<DiskParameters>()
        .init_resource::<TimeWarp>()
        .init_resource::<SimTime>()
        .insert_resource(ActiveScenarioState {
            current_preset: ScenarioPreset::DyingSunExodus,
            scenario_time_years: DYING_SUN_ASCENT_DURATION_YR * 0.65,
            ..default()
        })
        .add_systems(
            Startup,
            |mut commands: Commands, mut disk_params: ResMut<DiskParameters>| {
                spawn_dying_sun_exodus(&mut commands, &mut disk_params);
            },
        )
        .add_systems(Update, update_dying_sun_scenario_ascent);

    app.world_mut().resource_mut::<TimeWarp>().is_paused = false;
    app.world_mut().resource_mut::<SimTime>().current_dt_yr = 25.0;
    app.update();

    // Simulate outward HZ temperatures: Earth boils (> 373 K) while Europa & Titan thaw (~285 K)
    for (body, mut temp) in app
        .world_mut()
        .query::<(&CelestialBody, &mut Temperature)>()
        .iter_mut(app.world_mut())
    {
        if body.name == "Earth" {
            temp.0 = 460.0;
        } else if body.name.contains("Europa") || body.name.contains("Titan") {
            temp.0 = 285.0;
        }
    }
    for (body, mut climate) in app
        .world_mut()
        .query::<(&CelestialBody, &mut PlanetaryClimate)>()
        .iter_mut(app.world_mut())
    {
        if body.name == "Earth" {
            climate.surface_temperature_k = 460.0;
        }
    }

    app.update();

    let (star_body, star_lum, star_evo) = app
        .world_mut()
        .query_filtered::<(&CelestialBody, &Luminosity, &StellarEvolutionState), With<CentralStar>>(
        )
        .single(app.world())
        .unwrap();
    assert_eq!(star_body.body_type, BodyType::RedGiant);
    assert_eq!(star_evo.phase, StellarEvolutionPhase::RedGiantBranch);
    assert!(star_lum.0 > 25.0);

    let europa_ocean = app
        .world_mut()
        .query::<(&CelestialBody, &VolatileInventory)>()
        .iter(app.world())
        .find(|(b, _)| b.name.contains("Europa"))
        .map(|(_, v)| v.ocean_coverage_frac)
        .unwrap();
    assert!(
        europa_ocean > 0.20,
        "Europa must thaw into a temperate ocean world as the HZ reaches 5.2 AU (got {europa_ocean})"
    );

    let earth_climate = app
        .world_mut()
        .query::<(&CelestialBody, &PlanetaryClimate, &VolatileInventory)>()
        .iter(app.world())
        .find(|(b, ..)| b.name == "Earth")
        .unwrap();
    assert_eq!(
        earth_climate.1.climate_regime,
        ClimateRegime::RunawayVenusian
    );
    assert!(
        earth_climate.2.ocean_coverage_frac < 0.70,
        "Earth's oceans must boil away under Red Giant heating"
    );
}

#[test]
fn test_solar_twilight_campaign_mission_victory_and_serialization_roundtrip() {
    // Existing Exodus (Betelgeuse supernova) mission must remain completely intact
    assert_eq!(CampaignMissionId::Exodus.title(), "Exodus: Supernova");
    assert_eq!(
        CampaignMissionId::SolarTwilight.title(),
        "Solar Twilight: Red Giant Exodus"
    );

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<DiskParameters>()
        .init_resource::<SimulationConfig>()
        .init_resource::<SimTime>()
        .init_resource::<TimeWarp>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<ScienceData>()
        .init_resource::<ActiveScenarioState>()
        .add_plugins(CampaignPlugin);

    app.world_mut()
        .resource_mut::<Messages<StartCampaignMissionEvent>>()
        .write(StartCampaignMissionEvent(CampaignMissionId::SolarTwilight));
    app.update();

    assert_eq!(
        app.world().resource::<ActiveScenarioState>().current_preset,
        ScenarioPreset::DyingSunExodus
    );
    assert_eq!(
        app.world().resource::<CampaignState>().active_mission,
        Some(CampaignMissionId::SolarTwilight)
    );
    assert_eq!(app.world().resource::<CampaignState>().objectives.len(), 3);

    // Advance Red Giant luminosity past 50 L_sun and establish a colony on Europa (~5.2 AU)
    for mut lum in app
        .world_mut()
        .query_filtered::<&mut Luminosity, With<CentralStar>>()
        .iter_mut(app.world_mut())
    {
        lum.0 = 65.0;
    }
    let europa_ent = app
        .world_mut()
        .query::<(Entity, &CelestialBody)>()
        .iter(app.world())
        .find(|(_, b)| b.name.contains("Europa"))
        .map(|(e, _)| e)
        .expect("Europa must exist in SolarTwilight mission");
    app.world_mut()
        .entity_mut(europa_ent)
        .insert(CivilizationState {
            kardashev_level: 1.05,
            population_billions: 1.2,
            stability: 0.92,
            is_colony: true,
            is_domed_colony: false,
            ..default()
        });

    app.world_mut().resource_mut::<TimeWarp>().is_paused = false;
    app.world_mut().resource_mut::<SimTime>().current_dt_yr = 1.0;
    app.update();

    let state = app.world().resource::<CampaignState>();
    assert_eq!(state.status, MissionStatus::Victory);
    assert!(
        state
            .completed_missions
            .contains(&CampaignMissionId::SolarTwilight)
    );
    assert!(
        app.world().resource::<ScienceData>().points >= 2500.0,
        "SolarTwilight victory must award 2500 science"
    );
    assert_eq!(
        app.world()
            .resource::<Messages<CampaignMissionCompletedEvent>>()
            .len(),
        1
    );
    assert_eq!(
        app.world()
            .resource::<Messages<CampaignMissionFailedEvent>>()
            .len(),
        0
    );

    // Verify serde round-trip of CampaignState containing SolarTwilight
    let json = serde_json::to_string(state).expect("CampaignState must serialize");
    let decoded: CampaignState =
        serde_json::from_str(&json).expect("CampaignState must deserialize");
    assert_eq!(
        decoded.active_mission,
        Some(CampaignMissionId::SolarTwilight)
    );
    assert!(
        decoded
            .completed_missions
            .contains(&CampaignMissionId::SolarTwilight)
    );
}
