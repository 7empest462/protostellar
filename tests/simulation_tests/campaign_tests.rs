//! Integration tests for Campaign Mode, Scenario Challenges, and Objectives Evaluation.

use bevy::prelude::*;
use protostellar::simulation::campaign::*;
use protostellar::simulation::components::celestial::*;
use protostellar::simulation::components::planetary::*;
use protostellar::simulation::economy::ScienceData;
use protostellar::simulation::probes::SpaceProbe;
use protostellar::simulation::resources::*;

#[test]
fn test_campaign_mission_definitions_and_objectives() {
    let missions = [
        CampaignMissionId::TheStellarForge,
        CampaignMissionId::GenesisWorld,
        CampaignMissionId::TheGrandTour,
        CampaignMissionId::Exodus,
    ];

    for m in missions {
        assert_ne!(m.title(), "");
        assert_ne!(m.subtitle(), "");
        assert_ne!(m.briefing(), "");
        assert_ne!(m.difficulty(), "");
        assert!(m.science_reward() > 0);
        assert!(m.reward_science() > 0.0);

        let objectives = create_mission_objectives(m);
        assert!(
            objectives.len() >= 2,
            "Mission {m:?} should have at least 2 objectives"
        );
        for obj in &objectives {
            assert_ne!(obj.id, "");
            assert_ne!(obj.title, "");
            assert_ne!(obj.description, "");
            assert!(obj.target_value > 0.0);
            assert_eq!(obj.progress_fraction(), 0.0);
            assert_ne!(obj.format_progress(), "");
        }
    }
}

#[test]
fn test_stellar_forge_mission_spawning_and_entities() {
    let mut app = App::new();
    let mut disk_params = DiskParameters::default();
    let mut config = SimulationConfig::default();

    let star_entity = spawn_campaign_mission(
        CampaignMissionId::TheStellarForge,
        &mut app.world_mut().commands(),
        &mut disk_params,
        &mut config,
    );
    app.update();

    assert!(star_entity.is_some());

    // Verify central star
    let (body_type, mass_val, is_ignited) = {
        let mut query = app
            .world_mut()
            .query::<(&CelestialBody, &Mass, &IgnitionState)>();
        let (b, m, i) = query
            .iter(app.world())
            .find(|(b, _, _)| b.name.contains("Protostar Forge Alpha"))
            .expect("Protostar Forge Alpha must exist");
        (b.body_type, m.0, i.is_ignited)
    };

    assert_eq!(body_type, BodyType::Protostar);
    assert_eq!(mass_val, 0.050);
    assert!(!is_ignited);

    // Verify 2 rocky embryos
    let embryo_count = {
        let mut query = app.world_mut().query::<(&CelestialBody, &SimPosition)>();
        query
            .iter(app.world())
            .filter(|(b, _)| b.name.contains("Forge Rocky Embryo"))
            .count()
    };
    assert_eq!(embryo_count, 2);

    // Verify accretion clumps
    let clump_count = {
        let mut query = app.world_mut().query::<(&CelestialBody, &SimPosition)>();
        query
            .iter(app.world())
            .filter(|(b, _)| b.name.contains("Accretion Clump"))
            .count()
    };
    assert_eq!(clump_count, 4);
}

#[test]
fn test_genesis_world_mission_spawning() {
    let mut app = App::new();
    let mut disk_params = DiskParameters::default();
    let mut config = SimulationConfig::default();

    let star_entity = spawn_campaign_mission(
        CampaignMissionId::GenesisWorld,
        &mut app.world_mut().commands(),
        &mut disk_params,
        &mut config,
    );
    app.update();

    assert!(star_entity.is_some());

    // Verify Candidate Genesis exists with initial snowball conditions
    let (b_type, temp_k, regime, ocean_frac) = {
        let mut query = app
            .world_mut()
            .query::<(&CelestialBody, &PlanetaryClimate, &VolatileInventory)>();
        let (b, c, v) = query
            .iter(app.world())
            .find(|(b, _, _)| b.name.contains("Candidate Genesis"))
            .expect("Candidate Genesis world must exist");
        (
            b.body_type,
            c.surface_temperature_k,
            c.climate_regime,
            v.ocean_coverage_frac,
        )
    };

    assert_eq!(b_type, BodyType::TerrestrialPlanet);
    assert_eq!(temp_k, 160.0);
    assert_eq!(regime, ClimateRegime::SnowballIceAge);
    assert!(ocean_frac < 0.10);

    // Verify comets spawned
    let comets_count = {
        let mut query = app.world_mut().query::<(&CelestialBody, &Composition)>();
        query
            .iter(app.world())
            .filter(|(b, _)| b.name.contains("Icy Comet"))
            .count()
    };
    assert_eq!(comets_count, 4);
}

#[test]
fn test_grand_tour_and_exodus_spawning() {
    let mut app = App::new();
    let mut disk_params = DiskParameters::default();
    let mut config = SimulationConfig::default();

    // Grand Tour
    spawn_campaign_mission(
        CampaignMissionId::TheGrandTour,
        &mut app.world_mut().commands(),
        &mut disk_params,
        &mut config,
    );
    app.update();

    let planet_count = {
        let mut query = app.world_mut().query::<(&CelestialBody, &SimPosition)>();
        query
            .iter(app.world())
            .filter(|(b, _)| b.name.starts_with("Planet "))
            .count()
    };
    assert_eq!(planet_count, 4);

    let probe_exists = {
        let mut query = app.world_mut().query::<(&CelestialBody, &SpaceProbe)>();
        query
            .iter(app.world())
            .any(|(b, _)| b.name.contains("Voyager III"))
    };
    assert!(probe_exists);

    // Exodus
    let mut app2 = App::new();
    spawn_campaign_mission(
        CampaignMissionId::Exodus,
        &mut app2.world_mut().commands(),
        &mut disk_params,
        &mut config,
    );
    app2.update();

    let ark_ships = {
        let mut query = app2.world_mut().query::<(&CelestialBody, &SpaceProbe)>();
        query
            .iter(app2.world())
            .filter(|(b, _)| b.name.contains("Ark Colony Ship"))
            .count()
    };
    assert_eq!(ark_ships, 2);
}

#[test]
fn test_stellar_forge_evaluation_and_victory() {
    let mut app = App::new();
    app.add_plugins(CampaignPlugin);
    app.init_resource::<DiskParameters>();
    app.init_resource::<SimulationConfig>();
    app.init_resource::<SimTime>();
    app.init_resource::<TimeWarp>();
    app.init_resource::<PlayerInteractionState>();
    app.init_resource::<ScienceData>();

    // Launch mission via event
    app.world_mut().write_message(StartCampaignMissionEvent(
        CampaignMissionId::TheStellarForge,
    ));
    app.update();

    // Verify mission started
    {
        let state = app.world().resource::<CampaignState>();
        assert_eq!(
            state.active_mission,
            Some(CampaignMissionId::TheStellarForge)
        );
        assert_eq!(state.status, MissionStatus::InProgress);
    }

    // Step physics & campaign: currently unignited and mass = 0.050
    app.update();
    {
        let state = app.world().resource::<CampaignState>();
        assert_eq!(state.status, MissionStatus::InProgress);
        assert!(!state.objectives[0].is_completed); // mass < 0.080
        assert!(!state.objectives[1].is_completed); // not ignited
    }

    // Accrete mass and ignite the central star
    let star_entity = app
        .world()
        .resource::<PlayerInteractionState>()
        .selected_entity
        .expect("Central star should be selected");

    {
        let mut entity_mut = app.world_mut().entity_mut(star_entity);
        entity_mut.get_mut::<Mass>().unwrap().0 = 0.088;
        entity_mut.get_mut::<IgnitionState>().unwrap().is_ignited = true;
    }

    // Evaluate
    app.update();

    let state = app.world().resource::<CampaignState>();
    assert!(
        state.objectives[0].is_completed,
        "Mass objective should be complete"
    );
    assert!(
        state.objectives[1].is_completed,
        "Ignition objective should be complete"
    );
    assert!(
        state.objectives[2].is_completed,
        "Rocky embryos should be preserved"
    );
    assert_eq!(state.status, MissionStatus::Victory);
}

#[test]
fn test_stellar_forge_failure_on_embryo_ejection() {
    let mut app = App::new();
    app.add_plugins(CampaignPlugin);
    app.init_resource::<DiskParameters>();
    app.init_resource::<SimulationConfig>();
    app.init_resource::<SimTime>();
    app.init_resource::<TimeWarp>();
    app.init_resource::<PlayerInteractionState>();
    app.init_resource::<ScienceData>();

    app.world_mut().write_message(StartCampaignMissionEvent(
        CampaignMissionId::TheStellarForge,
    ));
    app.update();

    // Find and eject an embryo past 25 AU
    let embryo_entity = {
        let mut query = app.world_mut().query::<(Entity, &CelestialBody)>();
        query
            .iter(app.world())
            .find(|(_, b)| b.name.contains("Forge Rocky Embryo I"))
            .map(|(e, _)| e)
            .expect("Embryo I must exist")
    };

    app.world_mut()
        .entity_mut(embryo_entity)
        .get_mut::<SimPosition>()
        .unwrap()
        .0 = bevy::math::DVec3::new(50.0, 0.0, 0.0);

    app.update();

    let state = app.world().resource::<CampaignState>();
    assert_eq!(state.status, MissionStatus::Defeat);
    assert!(state.objectives[2].is_failed);
    assert!(state.failure_reason.is_some());
}

#[test]
fn test_genesis_world_evaluation_and_sustained_biosphere() {
    let mut app = App::new();
    app.add_plugins(CampaignPlugin);
    app.init_resource::<DiskParameters>();
    app.init_resource::<SimulationConfig>();
    app.init_resource::<SimTime>();
    app.init_resource::<TimeWarp>();
    app.init_resource::<PlayerInteractionState>();
    app.init_resource::<ScienceData>();

    app.world_mut()
        .write_message(StartCampaignMissionEvent(CampaignMissionId::GenesisWorld));
    app.update();

    let genesis_entity = {
        let mut query = app.world_mut().query::<(Entity, &CelestialBody)>();
        query
            .iter(app.world())
            .find(|(_, b)| b.name.contains("Candidate Genesis"))
            .map(|(e, _)| e)
            .expect("Candidate Genesis must exist")
    };

    // Warm climate into habitable range (295 K) and deliver water oceans (35%)
    {
        let mut entity_mut = app.world_mut().entity_mut(genesis_entity);
        let mut climate = entity_mut.get_mut::<PlanetaryClimate>().unwrap();
        climate.surface_temperature_k = 295.0;
        climate.ice_coverage_frac = 0.20;

        let mut volatiles = entity_mut.get_mut::<VolatileInventory>().unwrap();
        volatiles.ocean_coverage_frac = 0.40;
    }

    // Step time forward past 50 Myr (dt = 55 Myr)
    {
        let mut sim_time = app.world_mut().resource_mut::<SimTime>();
        sim_time.current_dt_yr = 5.5e7;
    }

    app.update();

    let state = app.world().resource::<CampaignState>();
    assert!(
        state.objectives[0].is_completed,
        "Temperature should be complete"
    );
    assert!(
        state.objectives[1].is_completed,
        "Oceans should be complete"
    );
    assert!(
        state.objectives[2].is_completed,
        "Biosphere duration should be complete"
    );
    assert_eq!(state.status, MissionStatus::Victory);
}

#[test]
fn test_grand_tour_flyby_accumulation_and_victory() {
    let mut app = App::new();
    app.add_plugins(CampaignPlugin);
    app.init_resource::<DiskParameters>();
    app.init_resource::<SimulationConfig>();
    app.init_resource::<SimTime>();
    app.init_resource::<TimeWarp>();
    app.init_resource::<PlayerInteractionState>();
    app.init_resource::<ScienceData>();

    app.world_mut()
        .write_message(StartCampaignMissionEvent(CampaignMissionId::TheGrandTour));
    app.update();

    // Get Voyager probe and the 4 planets
    let voyager_entity = {
        let mut query = app
            .world_mut()
            .query::<(Entity, &CelestialBody, &SpaceProbe)>();
        query
            .iter(app.world())
            .find(|(_, b, _)| b.name.contains("Voyager"))
            .map(|(e, _, _)| e)
            .expect("Voyager must exist")
    };

    let planet_positions: Vec<bevy::math::DVec3> = {
        let mut query = app.world_mut().query::<(&CelestialBody, &SimPosition)>();
        query
            .iter(app.world())
            .filter(|(b, _)| b.name.starts_with("Planet "))
            .map(|(_, p)| p.0)
            .collect()
    };
    assert_eq!(planet_positions.len(), 4);

    // Simulate Voyager flying past each planet one by one
    for pos in planet_positions {
        app.world_mut()
            .entity_mut(voyager_entity)
            .get_mut::<SimPosition>()
            .unwrap()
            .0 = pos + bevy::math::DVec3::new(0.10, 0.0, 0.0); // Within 0.50 AU flyby window
        app.update();
    }

    let state = app.world().resource::<CampaignState>();
    assert_eq!(state.flyby_visited_entities.len(), 4);
    assert!(
        state.objectives[0].is_completed,
        "Flybys objective should be complete"
    );
    assert!(
        state.objectives[1].is_completed,
        "Probe survival should be complete"
    );
    assert_eq!(state.status, MissionStatus::Victory);
}

#[test]
fn test_exodus_evacuation_and_supernova_collapse() {
    let mut app = App::new();
    app.add_plugins(CampaignPlugin);
    app.init_resource::<DiskParameters>();
    app.init_resource::<SimulationConfig>();
    app.init_resource::<SimTime>();
    app.init_resource::<TimeWarp>();
    app.init_resource::<PlayerInteractionState>();
    app.init_resource::<ScienceData>();

    app.world_mut()
        .write_message(StartCampaignMissionEvent(CampaignMissionId::Exodus));
    app.update();

    let ark_ships: Vec<Entity> = {
        let mut query = app
            .world_mut()
            .query::<(Entity, &CelestialBody, &SpaceProbe)>();
        query
            .iter(app.world())
            .filter(|(_, b, _)| b.name.contains("Ark Colony Ship"))
            .map(|(e, _, _)| e)
            .collect()
    };
    assert_eq!(ark_ships.len(), 2);

    // Move ships beyond 200 AU
    for ship in ark_ships {
        app.world_mut()
            .entity_mut(ship)
            .get_mut::<SimPosition>()
            .unwrap()
            .0 = bevy::math::DVec3::new(220.0, 0.0, 0.0);
    }

    app.update();

    let state = app.world().resource::<CampaignState>();
    assert_eq!(state.evacuated_probe_count, 2);
    assert!(
        state.objectives[0].is_completed,
        "Evacuation should be complete"
    );
    assert!(
        state.objectives[1].is_completed,
        "Outrun supernova should be complete"
    );
    assert_eq!(state.status, MissionStatus::Victory);
}

#[test]
fn test_exodus_betelgeuse_survives_startup_and_evacuates_with_live_thermodynamics_and_probes() {
    use protostellar::simulation::probes::{LaunchProbeRequest, ProbesPlugin};
    use protostellar::simulation::thermodynamics::{StarIgnitionEvent, update_thermodynamics};

    let mut app = App::new();
    app.add_plugins((CampaignPlugin, ProbesPlugin))
        .add_message::<StarIgnitionEvent>()
        .add_message::<SupernovaEvent>()
        .add_message::<PlanetaryEngulfmentEvent>()
        .init_resource::<DiskParameters>()
        .init_resource::<SimulationConfig>()
        .init_resource::<SimTime>()
        .init_resource::<TimeWarp>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<ScienceData>()
        .init_resource::<protostellar::game::ui::NotificationToast>()
        .add_systems(Update, update_thermodynamics);

    // Simulate player launching Exodus while previously at extreme 1,000,000x warp!
    {
        let mut tw = app.world_mut().resource_mut::<TimeWarp>();
        tw.multiplier = 1_000_000.0;
        tw.is_paused = false;
    }

    app.world_mut()
        .write_message(StartCampaignMissionEvent(CampaignMissionId::Exodus));
    app.update();

    // 1. TimeWarp must reset to 1x and Betelgeuse Secundus must NOT explode on mission launch!
    assert!(
        (app.world().resource::<TimeWarp>().multiplier - 1.0).abs() < 1e-6,
        "Launching a campaign mission must reset extreme TimeWarp back to 1.0x"
    );
    assert_eq!(
        app.world().resource::<CampaignState>().status,
        MissionStatus::InProgress,
        "Exodus must not immediately fail on launch"
    );
    assert_eq!(
        app.world().resource::<Messages<SupernovaEvent>>().len(),
        0,
        "Betelgeuse Secundus must not detonate on tick 1"
    );

    // 2. Step 10 years with live thermodynamics & probe navigation: Betelgeuse remains a RedSupergiant
    // and Ark Colony Ship Alpha moves outward toward Sedna Sanctuary (NOT backward into the star!).
    {
        let mut st = app.world_mut().resource_mut::<SimTime>();
        st.current_dt_yr = 2.0;
        st.elapsed_years = 2.0;
    }
    for step in 1..=5 {
        app.world_mut().resource_mut::<SimTime>().elapsed_years = f64::from(step) * 2.0;
        app.update();
    }

    let alpha_r = {
        let mut q = app.world_mut().query::<(&CelestialBody, &SimPosition)>();
        q.iter(app.world())
            .find(|(b, _)| b.name == "Ark Colony Ship Alpha")
            .expect("Ark Alpha must exist")
            .1
            .0
            .length()
    };
    assert!(
        alpha_r > 25.0,
        "Ark Colony Ship Alpha must fly outward away from Betelgeuse (got r = {alpha_r:.2} AU)"
    );
    assert_eq!(
        app.world().resource::<CampaignState>().status,
        MissionStatus::InProgress
    );

    // 3. Player selects Oort Haven (> 200 AU) and clicks Launch Probe to evacuate Haven IV
    let oort_haven = {
        let mut q = app.world_mut().query::<(Entity, &CelestialBody)>();
        q.iter(app.world())
            .find(|(_, b)| b.name == "Oort Haven")
            .expect("Oort Haven outer sanctuary (> 200 AU) must exist")
            .0
    };
    app.world_mut().spawn(LaunchProbeRequest::fast(oort_haven));

    // Advance 60 years (well inside the 2,000-year core-collapse countdown):
    // both Ark Alpha and the player-launched evacuation craft cross 200 AU -> Victory!
    for step in 1..=30 {
        let mut st = app.world_mut().resource_mut::<SimTime>();
        st.current_dt_yr = 2.0;
        st.elapsed_years = 10.0 + f64::from(step) * 2.0;
        app.update();
    }

    let state = app.world().resource::<CampaignState>();
    assert_eq!(
        state.status,
        MissionStatus::Victory,
        "Exodus must achieve Victory once Ark Alpha + player probe cross 200 AU before 2,000 yr"
    );
}

#[test]
fn test_exodus_manual_ark_beta_escape_burn_and_tab_cycling_not_trapped_on_supergiant() {
    use bevy::ecs::system::RunSystemOnce;
    use protostellar::game::interaction::handle_tab_selection;
    use protostellar::game::ui::interactions::probe_controls::handle_probe_flight_action;
    use protostellar::game::ui::types::{SelectedWorldQuery, UiButtonAction};
    use protostellar::rendering::camera::PanOrbitCamera;
    use protostellar::simulation::probes::{FlightComputer, ProbesPlugin};

    let mut app = App::new();
    app.add_plugins((CampaignPlugin, ProbesPlugin))
        .init_resource::<DiskParameters>()
        .init_resource::<SimulationConfig>()
        .init_resource::<SimTime>()
        .init_resource::<TimeWarp>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<ScienceData>()
        .init_resource::<protostellar::game::ui::NotificationToast>();
    app.world_mut()
        .spawn((Transform::default(), PanOrbitCamera::default()));

    app.world_mut()
        .write_message(StartCampaignMissionEvent(CampaignMissionId::Exodus));
    app.update();

    let star_ent = app
        .world()
        .resource::<PlayerInteractionState>()
        .selected_entity
        .expect("Betelgeuse Secundus must be initially selected");

    // 1. Verify pressing Tab from Betelgeuse Secundus cycles smoothly through ALL planets AND
    // both Ark Colony Ships, then wraps back to Betelgeuse without ever getting stuck!
    let mut visited = Vec::new();
    for _ in 0..6 {
        app.world_mut()
            .run_system_once(
                |config: Res<SimulationConfig>,
                 mut player_state: ResMut<PlayerInteractionState>,
                 mut toast: ResMut<protostellar::game::ui::NotificationToast>,
                 mut cam_q: Query<(&Transform, &mut PanOrbitCamera)>,
                 sel_q: protostellar::game::interaction::SelectedBodyQuery,
                 probes_q: protostellar::game::interaction::ProbeNavQuery| {
                    let mut kb = ButtonInput::<KeyCode>::default();
                    kb.press(KeyCode::Tab);
                    handle_tab_selection(
                        &kb,
                        &config,
                        &mut player_state,
                        &mut toast,
                        &mut cam_q,
                        &sel_q,
                        &probes_q,
                    );
                },
            )
            .unwrap();
        let curr = app
            .world()
            .resource::<PlayerInteractionState>()
            .selected_entity
            .unwrap();
        visited.push(curr);
    }
    assert_ne!(
        visited[0], star_ent,
        "First Tab press MUST leave Betelgeuse Secundus and select Haven IV"
    );
    assert_eq!(
        visited[5], star_ent,
        "6th Tab press (after 3 worlds + 2 Ark ships) must wrap cleanly back to Betelgeuse Secundus"
    );

    // 2. Select Ark Colony Ship Beta and fire manual ProbeEscapeBurn!
    let beta_ent = {
        let mut q = app
            .world_mut()
            .query::<(Entity, &CelestialBody, &SpaceProbe)>();
        q.iter(app.world())
            .find(|(_, b, _)| b.name == "Ark Colony Ship Beta")
            .expect("Ark Colony Ship Beta must exist")
            .0
    };
    app.world_mut()
        .resource_mut::<PlayerInteractionState>()
        .selected_entity = Some(beta_ent);

    app.world_mut()
        .run_system_once(
            |ps: Res<PlayerInteractionState>,
             mut sel_q: SelectedWorldQuery,
             mut probes_q: Query<(&mut SpaceProbe, &mut FlightComputer)>,
             mut toast: ResMut<protostellar::game::ui::NotificationToast>| {
                let handled = handle_probe_flight_action(
                    &UiButtonAction::ProbeEscapeBurn,
                    &ps,
                    &mut sel_q,
                    &mut probes_q,
                    &mut toast,
                );
                assert!(handled);
            },
        )
        .unwrap();

    assert!(
        app.world()
            .get::<SpaceProbe>(beta_ent)
            .unwrap()
            .deep_space_escape,
        "Ark Colony Ship Beta must enter deep_space_escape mode after clicking Escape Burn"
    );

    // Advance 45 years: BOTH Ark Alpha and manually commanded Ark Beta escape beyond 200 AU -> Victory!
    app.world_mut().resource_mut::<TimeWarp>().is_paused = false;
    for step in 1..=25 {
        let mut st = app.world_mut().resource_mut::<SimTime>();
        st.current_dt_yr = 2.0;
        st.elapsed_years = f64::from(step) * 2.0;
        app.update();
    }

    let beta_r = app.world().get::<SimPosition>(beta_ent).unwrap().0.length();
    assert!(
        beta_r >= 200.0,
        "Ark Colony Ship Beta must escape beyond 200 AU under manual Escape Burn (got {beta_r:.1} AU)"
    );
    assert_eq!(
        app.world().resource::<CampaignState>().status,
        MissionStatus::Victory
    );
}

#[test]
fn test_hold_orbit_after_escape_burn_keeps_deep_space_position_without_snapping_back() {
    use bevy::ecs::system::RunSystemOnce;
    use protostellar::game::ui::interactions::probe_controls::handle_probe_flight_action;
    use protostellar::game::ui::types::{SelectedWorldQuery, UiButtonAction};
    use protostellar::simulation::accretion::{
        MoonFormationEvent, TheiaImpactState, update_theia_rendezvous,
    };
    use protostellar::simulation::probes::{FlightComputer, ProbeStatus, ProbesPlugin};
    use protostellar::simulation::scenarios::{ActiveScenarioState, ScenarioPreset};

    let mut app = App::new();
    app.add_plugins((CampaignPlugin, ProbesPlugin))
        .init_resource::<DiskParameters>()
        .init_resource::<SimulationConfig>()
        .init_resource::<SimTime>()
        .init_resource::<TimeWarp>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<ScienceData>()
        .init_resource::<TheiaImpactState>()
        .add_message::<MoonFormationEvent>()
        .insert_resource(ActiveScenarioState {
            current_preset: ScenarioPreset::SolarNebulaMmsn,
            ..Default::default()
        })
        .init_resource::<protostellar::game::ui::NotificationToast>()
        .add_systems(Update, update_theia_rendezvous);

    app.world_mut()
        .write_message(StartCampaignMissionEvent(CampaignMissionId::Exodus));
    app.update();

    let beta_ent = {
        let mut q = app
            .world_mut()
            .query::<(Entity, &CelestialBody, &SpaceProbe)>();
        q.iter(app.world())
            .find(|(_, b, _)| b.name == "Ark Colony Ship Beta")
            .expect("Ark Colony Ship Beta must exist")
            .0
    };
    app.world_mut()
        .resource_mut::<PlayerInteractionState>()
        .selected_entity = Some(beta_ent);

    // 1. Fire Escape Burn from Haven IV (8.5 AU) and cruise past 210 AU (> 50 yr elapsed)
    app.world_mut()
        .run_system_once(
            |ps: Res<PlayerInteractionState>,
             mut sel_q: SelectedWorldQuery,
             mut probes_q: Query<(&mut SpaceProbe, &mut FlightComputer)>,
             mut toast: ResMut<protostellar::game::ui::NotificationToast>| {
                assert!(handle_probe_flight_action(
                    &UiButtonAction::ProbeEscapeBurn,
                    &ps,
                    &mut sel_q,
                    &mut probes_q,
                    &mut toast,
                ));
            },
        )
        .unwrap();

    app.world_mut().resource_mut::<TimeWarp>().is_paused = false;
    for step in 1..=14 {
        let mut st = app.world_mut().resource_mut::<SimTime>();
        st.current_dt_yr = 4.0;
        st.elapsed_years = f64::from(step) * 4.0;
        app.update();
    }

    // Verify Theia never spawned phantom Earth / The Moon inside Betelgeuse even after > 50 yr!
    {
        let mut q = app.world_mut().query::<&CelestialBody>();
        let has_earth_or_moon = q
            .iter(app.world())
            .any(|b| b.name.contains("Earth") || b.name.contains("The Moon"));
        assert!(
            !has_earth_or_moon,
            "Theia rendezvous must NEVER spawn Earth or The Moon inside an active campaign mission"
        );
    }

    let r_before_hold = app.world().get::<SimPosition>(beta_ent).unwrap().0.length();
    assert!(
        r_before_hold > 205.0,
        "Ship must be beyond 205 AU before clicking Hold Orbit (got {r_before_hold:.1} AU)"
    );

    // 2. Click Hold Orbit at > 205 AU and step 20 more years: ship MUST stay at ~r_before_hold!
    app.world_mut()
        .run_system_once(
            |ps: Res<PlayerInteractionState>,
             mut sel_q: SelectedWorldQuery,
             mut probes_q: Query<(&mut SpaceProbe, &mut FlightComputer)>,
             mut toast: ResMut<protostellar::game::ui::NotificationToast>| {
                assert!(handle_probe_flight_action(
                    &UiButtonAction::ProbeHoldPosition,
                    &ps,
                    &mut sel_q,
                    &mut probes_q,
                    &mut toast,
                ));
            },
        )
        .unwrap();

    for step in 15..=20 {
        let mut st = app.world_mut().resource_mut::<SimTime>();
        st.current_dt_yr = 4.0;
        st.elapsed_years = f64::from(step) * 4.0;
        app.update();
    }

    let r_after_hold = app.world().get::<SimPosition>(beta_ent).unwrap().0.length();
    let probe_after = app.world().get::<SpaceProbe>(beta_ent).unwrap();
    assert_eq!(probe_after.status, ProbeStatus::InOrbit);
    assert!(probe_after.station_hold);
    assert!(
        (r_after_hold - r_before_hold).abs() < 1.0 && r_after_hold > 205.0,
        "Hold Orbit in deep space must hold heliocentric radius (~{r_before_hold:.1} AU), NOT snap back to origin planet (got {r_after_hold:.2} AU)"
    );
}

#[test]
fn test_tab_cycling_never_traps_on_engulfed_earth_and_orbiting_moon() {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::math::DVec3;
    use protostellar::game::interaction::handle_tab_selection;
    use protostellar::rendering::camera::PanOrbitCamera;
    use protostellar::utils::constants::{EARTH_MASS_SOLAR, EARTH_RADIUS_AU};

    let mut app = App::new();
    app.init_resource::<SimulationConfig>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<protostellar::game::ui::NotificationToast>();
    app.world_mut()
        .spawn((Transform::default(), PanOrbitCamera::default()));

    let star = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Swollen Red Giant".to_string(),
                body_type: BodyType::RedGiant,
            },
            CentralStar,
            Mass(1.0),
            Radius(1.30),
            Temperature(3300.0),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
            Composition::solar_gas(),
        ))
        .id();

    let earth = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Earth".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(EARTH_MASS_SOLAR),
            Radius(EARTH_RADIUS_AU),
            Temperature(1400.0),
            SimPosition(DVec3::new(1.000, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, std::f64::consts::TAU)),
            Composition::rocky(),
        ))
        .id();

    // Place The Moon slightly closer to the star than Earth (0.9974 AU < 1.000 AU) to test
    // lunar half-orbit radius inversion inside the engulfed 1.30 AU Red Giant envelope!
    let moon = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "The Moon".to_string(),
                body_type: BodyType::Moon,
            },
            Mass(0.0123 * EARTH_MASS_SOLAR),
            Radius(EARTH_RADIUS_AU * 0.272),
            Temperature(1400.0),
            SimPosition(DVec3::new(0.9974, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, 6.50)),
            Composition::rocky(),
            SatelliteOf {
                parent: earth,
                semi_major_axis_au: 0.002_57,
                orbital_period_years: 0.0748,
                true_anomaly: std::f64::consts::PI,
            },
        ))
        .id();

    let mars = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Mars".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(0.107 * EARTH_MASS_SOLAR),
            Radius(EARTH_RADIUS_AU * 0.53),
            Temperature(420.0),
            SimPosition(DVec3::new(1.524, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, 5.08)),
            Composition::rocky(),
        ))
        .id();

    app.world_mut()
        .resource_mut::<PlayerInteractionState>()
        .selected_entity = Some(star);

    let mut sequence = Vec::new();
    for step in 0..4 {
        // Flip The Moon between inner (0.9974 AU) and outer (1.0026 AU) lunar phases mid-tabbing!
        let moon_x = if step % 2 == 0 { 0.9974 } else { 1.0026 };
        app.world_mut()
            .entity_mut(moon)
            .get_mut::<SimPosition>()
            .unwrap()
            .0
            .x = moon_x;

        app.world_mut()
            .run_system_once(
                |config: Res<SimulationConfig>,
                 mut player_state: ResMut<PlayerInteractionState>,
                 mut toast: ResMut<protostellar::game::ui::NotificationToast>,
                 mut cam_q: Query<(&Transform, &mut PanOrbitCamera)>,
                 sel_q: protostellar::game::interaction::SelectedBodyQuery,
                 probes_q: protostellar::game::interaction::ProbeNavQuery| {
                    let mut kb = ButtonInput::<KeyCode>::default();
                    kb.press(KeyCode::Tab);
                    handle_tab_selection(
                        &kb,
                        &config,
                        &mut player_state,
                        &mut toast,
                        &mut cam_q,
                        &sel_q,
                        &probes_q,
                    );
                },
            )
            .unwrap();
        sequence.push(
            app.world()
                .resource::<PlayerInteractionState>()
                .selected_entity
                .unwrap(),
        );
    }

    assert_eq!(
        sequence,
        vec![earth, moon, mars, star],
        "Tab must advance deterministically Star -> Earth -> The Moon -> Mars -> Star even when engulfed and across lunar phase inversions"
    );
}
