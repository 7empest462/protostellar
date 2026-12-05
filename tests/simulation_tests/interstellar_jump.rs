//! Milestone 17 regression & E2E tests: Interstellar Ark Multi-System Jump (Persistent Lineage).

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::rendering::effects::megastructures::DysonSwarm;
use protostellar::simulation::biology::CivilizationState;
use protostellar::simulation::components::celestial::{
    BodyType, CelestialBody, CentralStar, Radius, SimPosition, SimVelocity,
};
use protostellar::simulation::economy::{ScienceData, TechnologyId, UnlockedTechs};
use protostellar::simulation::interstellar::{
    INTERSTELLAR_JUMP_ESCAPE_RADIUS_AU, InterstellarHopRecord, InterstellarLineage,
    LaunchInterstellarArkEvent, can_launch_interstellar_ark, handle_launch_interstellar_ark_events,
    is_valid_interstellar_destination, monitor_outbound_interstellar_ark_jump,
    process_pending_interstellar_arrival,
};
use protostellar::simulation::probes::navigation::probe_navigation_system;
use protostellar::simulation::probes::{FlightComputer, ProbeStatus, ProbeType, SpaceProbe};
use protostellar::simulation::resources::{DiskParameters, SimTime, SimulationConfig, TimeWarp};
use protostellar::simulation::scenarios::{
    ActiveScenarioState, LoadScenarioEvent, ScenarioPreset,
    alpha_centauri::spawn_alpha_centauri_triple_scenario,
};
use protostellar::simulation::serialization::types::SystemSaveData;

#[test]
fn interstellar_capability_and_destination_gating() {
    assert!(is_valid_interstellar_destination(
        ScenarioPreset::AlphaCentauriTriple
    ));
    assert!(is_valid_interstellar_destination(
        ScenarioPreset::Trappist1System
    ));
    assert!(is_valid_interstellar_destination(
        ScenarioPreset::Kepler16Circumbinary
    ));
    assert!(is_valid_interstellar_destination(
        ScenarioPreset::SolarNebulaMmsn
    ));
    assert!(!is_valid_interstellar_destination(
        ScenarioPreset::GalacticCollision
    ));

    let low_civ = CivilizationState {
        kardashev_level: 0.90,
        ..Default::default()
    };
    let high_civ = CivilizationState {
        kardashev_level: 1.55,
        ..Default::default()
    };
    assert!(!can_launch_interstellar_ark(Some(&low_civ), false));
    assert!(can_launch_interstellar_ark(Some(&low_civ), true));
    assert!(can_launch_interstellar_ark(Some(&high_civ), false));
}

fn setup_dying_sun_departure_app() -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.init_resource::<InterstellarLineage>();
    app.init_resource::<SimulationConfig>();
    app.init_resource::<TimeWarp>();
    app.insert_resource(SimTime {
        elapsed_years: 420.0,
        current_dt_yr: 0.05,
        ..Default::default()
    });
    app.insert_resource(ActiveScenarioState {
        current_preset: ScenarioPreset::DyingSunExodus,
        ..Default::default()
    });
    app.insert_resource(ScienceData {
        points: 12_500.0,
        lifetime_points: 18_000.0,
        ..Default::default()
    });
    let mut techs = UnlockedTechs::default();
    techs.unlocked.insert(TechnologyId::DysonCollectors);
    techs.unlocked.insert(TechnologyId::AntimatterDrive);
    app.insert_resource(techs);
    app.add_message::<LaunchInterstellarArkEvent>();
    app.add_message::<LoadScenarioEvent>();

    app.world_mut().spawn((
        CentralStar,
        CelestialBody {
            name: "Aging Sun".into(),
            body_type: BodyType::RedGiant,
        },
        SimPosition(DVec3::ZERO),
        Radius(0.05),
        DysonSwarm {
            completion_fraction: 0.75,
            mirror_count: 75_000,
        },
    ));
    let earth = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Earth".into(),
                body_type: BodyType::TerrestrialPlanet,
            },
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            Radius(4.26e-5),
            CivilizationState {
                kardashev_level: 1.65,
                ..Default::default()
            },
        ))
        .id();
    (app, earth)
}

#[test]
fn e2e_interstellar_ark_jump_dying_sun_to_alpha_centauri_preserves_lineage_and_founds_colony() {
    let (mut app, earth) = setup_dying_sun_departure_app();

    // 2. Launch Interstellar Ark toward Alpha Centauri Triple
    app.world_mut().write_message(LaunchInterstellarArkEvent {
        origin_world: earth,
        destination: ScenarioPreset::AlphaCentauriTriple,
        lineage_name: Some("Sol-Alpha Exodus".into()),
    });

    let mut departure_sched = Schedule::default();
    departure_sched.add_systems((
        handle_launch_interstellar_ark_events,
        monitor_outbound_interstellar_ark_jump.after(handle_launch_interstellar_ark_events),
    ));
    departure_sched.run(app.world_mut());

    // Advance the outbound Ark past heliopause escape radius
    let mut ark_q = app.world_mut().query::<(&SpaceProbe, &mut SimPosition)>();
    let mut found_outbound = false;
    for (probe, mut pos) in ark_q.iter_mut(app.world_mut()) {
        if probe.probe_type == ProbeType::InterstellarArk && probe.deep_space_escape {
            pos.0 = DVec3::new(INTERSTELLAR_JUMP_ESCAPE_RADIUS_AU + 2.0, 0.0, 0.0);
            found_outbound = true;
        }
    }
    assert!(found_outbound, "outbound InterstellarArk must have spawned");

    departure_sched.run(app.world_mut());

    // Verify lineage recorded the hop and staged pending arrival
    {
        let lineage = app.world().resource::<InterstellarLineage>();
        assert_eq!(lineage.lineage_name, "Sol-Alpha Exodus");
        assert!(
            lineage
                .visited_systems
                .contains(&ScenarioPreset::DyingSunExodus)
        );
        assert!(
            lineage
                .visited_systems
                .contains(&ScenarioPreset::AlphaCentauriTriple)
        );
        assert_eq!(lineage.hop_history.len(), 1);
        assert!(lineage.pending_arrival.is_some());
    }

    // 3. Simulate scenario transition to AlphaCentauriTriple (clearing old entities & resetting economy)
    let all_ents: Vec<Entity> = app
        .world_mut()
        .query_filtered::<Entity, Or<(With<CelestialBody>, With<SpaceProbe>)>>()
        .iter(app.world())
        .collect();
    for e in all_ents {
        app.world_mut().despawn(e);
    }
    app.insert_resource(ScienceData::default());
    app.insert_resource(UnlockedTechs::default());
    app.insert_resource(ActiveScenarioState {
        current_preset: ScenarioPreset::AlphaCentauriTriple,
        ..Default::default()
    });
    app.init_resource::<DiskParameters>();
    let mut spawn_sched = Schedule::default();
    spawn_sched.add_systems(|mut commands: Commands, mut disk: ResMut<DiskParameters>| {
        spawn_alpha_centauri_triple_scenario(&mut commands, &mut disk);
    });
    spawn_sched.run(app.world_mut());

    // 4. Process pending interstellar arrival
    let mut arrival_sched = Schedule::default();
    arrival_sched.add_systems(process_pending_interstellar_arrival);
    arrival_sched.run(app.world_mut());

    // Verify ScienceData and UnlockedTechs survived the star-system jump
    let restored_sci = app.world().resource::<ScienceData>();
    assert!(
        restored_sci.points >= 12_500.0,
        "carried science points must be preserved, got {}",
        restored_sci.points
    );
    let restored_techs = app.world().resource::<UnlockedTechs>();
    assert!(restored_techs.has(TechnologyId::DysonCollectors));
    assert!(restored_techs.has(TechnologyId::AntimatterDrive));

    // Verify inbound InterstellarArk spawned targeting Proxima Centauri b
    let mut inbound_target = None;
    let mut probe_q = app.world_mut().query::<(&SpaceProbe, &FlightComputer)>();
    for (probe, fc) in probe_q.iter(app.world()) {
        if probe.probe_type == ProbeType::InterstellarArk && probe.status == ProbeStatus::Transit {
            inbound_target = Some((fc.target_entity, fc.target_name.clone()));
        }
    }
    let (target_ent, target_name) =
        inbound_target.expect("inbound decelerating InterstellarArk must spawn on arrival");
    assert!(
        target_name.to_lowercase().contains("proxima"),
        "expected Alpha Centauri jump to target Proxima Centauri b, got {target_name}"
    );

    // This focused E2E harness steps navigation without celestial physics, so keep its target
    // stationary rather than asking guidance to compensate for an unadvanced orbital velocity.
    app.world_mut()
        .entity_mut(target_ent)
        .insert(SimVelocity(DVec3::ZERO));
    app.world_mut().resource_mut::<SimTime>().current_dt_yr = 0.05;

    if let Some(mut warp) = app.world_mut().get_resource_mut::<TimeWarp>() {
        warp.is_paused = false;
        warp.step_once = false;
    } else {
        // insert TimeWarp with is_paused: false if the harness doesn't add it
    }

    // 5. Step probe navigation so the inbound Ark captures and founds the first interstellar colony
    let mut nav_sched = Schedule::default();
    nav_sched.add_systems(probe_navigation_system);
    for _ in 0..30 {
        nav_sched.run(app.world_mut());
    }

    let civ = app
        .world()
        .get::<CivilizationState>(target_ent)
        .expect("arriving InterstellarArk must establish the first interstellar colony");
    assert!(
        civ.is_colony,
        "new interstellar settlement must be flagged as a colony"
    );
}

#[test]
fn interstellar_lineage_serialization_round_trip() {
    let lineage = InterstellarLineage {
        lineage_name: "Centauri Pioneers".into(),
        visited_systems: vec![
            ScenarioPreset::DyingSunExodus,
            ScenarioPreset::AlphaCentauriTriple,
        ],
        hop_history: vec![InterstellarHopRecord {
            from_system: ScenarioPreset::DyingSunExodus,
            to_system: ScenarioPreset::AlphaCentauriTriple,
            departure_year: 512.0,
            lineage_generation: 1,
        }],
        colonies_founded_interstellar: 1,
        pending_arrival: None,
        active_outbound_destination: None,
    };
    let save = SystemSaveData {
        interstellar_lineage: Some(lineage.clone()),
        ..Default::default()
    };
    let json = serde_json::to_string(&save).expect("serialize SystemSaveData");
    let restored: SystemSaveData = serde_json::from_str(&json).expect("deserialize SystemSaveData");
    assert_eq!(restored.interstellar_lineage, Some(lineage));
}

#[test]
fn inspector_ui_buttons_trigger_megastructures_and_interstellar_ark_launch() {
    use protostellar::game::ui::interstellar_controls::handle_megastructure_and_interstellar_buttons;
    use protostellar::game::ui::types::{NotificationToast, UiButtonAction};
    use protostellar::game::ui::widgets::ActivatedHudButtons;
    use protostellar::simulation::economy::{
        DysonPowerBeam, GameMode, ProgressionState, RingworldSegments, SpaceElevator,
    };
    use protostellar::simulation::resources::PlayerInteractionState;

    let (mut app, earth) = setup_dying_sun_departure_app();
    app.init_resource::<NotificationToast>();
    app.init_resource::<ActivatedHudButtons>();
    app.insert_resource(ProgressionState {
        mode: GameMode::Sandbox,
        ..Default::default()
    });
    app.insert_resource(PlayerInteractionState {
        selected_entity: Some(earth),
        ..Default::default()
    });

    let btn_elev = app
        .world_mut()
        .spawn(UiButtonAction::ToggleSpaceElevator)
        .id();
    let btn_rw = app
        .world_mut()
        .spawn(UiButtonAction::BuildRingworldSegment)
        .id();
    let btn_beam = app
        .world_mut()
        .spawn(UiButtonAction::ToggleDysonPowerBeam)
        .id();
    let btn_jump = app
        .world_mut()
        .spawn(UiButtonAction::LaunchInterstellarArk(
            ScenarioPreset::AlphaCentauriTriple,
        ))
        .id();

    app.world_mut()
        .resource_mut::<ActivatedHudButtons>()
        .0
        .extend([btn_elev, btn_rw, btn_beam, btn_jump]);

    let mut sched = Schedule::default();
    sched.add_systems((
        handle_megastructure_and_interstellar_buttons,
        handle_launch_interstellar_ark_events.after(handle_megastructure_and_interstellar_buttons),
    ));
    sched.run(app.world_mut());

    assert!(app.world().get::<SpaceElevator>(earth).is_some());
    assert_eq!(app.world().resource::<ActivatedHudButtons>().0.len(), 0);

    let mut rw_q = app.world_mut().query::<&RingworldSegments>();
    assert_eq!(rw_q.iter(app.world()).count(), 1);

    let mut beam_q = app.world_mut().query::<&DysonPowerBeam>();
    let beam = beam_q
        .iter(app.world())
        .next()
        .expect("DysonPowerBeam must activate");
    assert!(beam.is_active && beam.target_entity == Some(earth));

    assert_eq!(
        app.world()
            .resource::<InterstellarLineage>()
            .active_outbound_destination,
        Some(ScenarioPreset::AlphaCentauriTriple)
    );
}
