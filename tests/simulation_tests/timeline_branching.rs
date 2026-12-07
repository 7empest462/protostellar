//! Integration tests for Milestone 19: Timeline Branching, Rewind & Causal History.

use bevy::math::DVec3;
use bevy::prelude::*;

use protostellar::game::ui::timeline_panel::{
    format_timeline_branches_text, format_timeline_causal_text, format_timeline_comparison_text,
};
use protostellar::game::ui::{
    ActiveModalKind, ModalPanelStates, PlanetBuilderState, TelemetryPanelState,
};
use protostellar::simulation::biology::CivilizationState;
use protostellar::simulation::components::*;
use protostellar::simulation::resources::*;
use protostellar::simulation::serialization::{
    CelestialBodySave, DeterministicRunMetadata, ImportSystemSeedJsonEvent, SystemSaveData,
};
use protostellar::simulation::timeline::*;

fn make_test_save(epoch_yr: f64, include_colony_moon: bool) -> SystemSaveData {
    let mut bodies = vec![
        CelestialBodySave {
            name: "Sol".into(),
            body_type: BodyType::MainSequenceStar,
            mass: 1.0,
            radius: 0.00465,
            is_central_star: true,
            ..Default::default()
        },
        CelestialBodySave {
            name: "Earth".into(),
            body_type: BodyType::TerrestrialPlanet,
            mass: 3.0e-6,
            radius: 4.26e-5,
            position: DVec3::new(1.0, 0.0, 0.0),
            velocity: DVec3::new(0.0, 0.0, std::f64::consts::TAU),
            climate: Some(PlanetaryClimate {
                surface_temperature_k: 288.0,
                climate_regime: ClimateRegime::TemperateHabitable,
                ..default()
            }),
            civilization: Some(CivilizationState {
                kardashev_level: 0.78,
                ..default()
            }),
            ..Default::default()
        },
    ];
    if include_colony_moon {
        bodies.push(CelestialBodySave {
            name: "Luna".into(),
            body_type: BodyType::Moon,
            mass: 3.7e-8,
            radius: 1.16e-5,
            position: DVec3::new(1.0025, 0.0, 0.0),
            velocity: DVec3::new(0.0, 0.0, 6.49),
            civilization: Some(CivilizationState {
                kardashev_level: 0.92,
                ..default()
            }),
            ..Default::default()
        });
    }
    SystemSaveData {
        version: 2,
        timestamp_epoch_yr: epoch_yr,
        bodies,
        run_metadata: DeterministicRunMetadata {
            seed: 42,
            scenario_id: "solar_nebula_mmsn".into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn timeline_snapshot_metrics_and_branch_comparison_deltas() {
    let mut tree = TimelineBranchTree::default();
    let root_id = tree.push_snapshot("Root".into(), make_test_save(10.0, false));
    let second_id = tree.push_snapshot("Post-Colony".into(), make_test_save(150.0, true));

    assert_eq!(tree.nodes.len(), 2);
    assert_eq!(tree.previous_snapshot_id(), Some(root_id));
    let lineage = tree.lineage_to_root(second_id);
    assert_eq!(lineage.len(), 2);
    assert_eq!(lineage[0].id, root_id);
    assert_eq!(lineage[1].id, second_id);

    let (a, b, delta) = tree
        .compare_selected()
        .expect("Two snapshots must yield comparison delta");
    assert_eq!(a.id, root_id);
    assert_eq!(b.id, second_id);
    assert!((delta.epoch_delta_yr - 140.0).abs() < 1e-6);
    assert_eq!(delta.body_delta, 1);
    assert_eq!(delta.moon_delta, 1);
    assert_eq!(delta.civ_delta, 1);
    assert!((delta.max_kardashev_delta - 0.14).abs() < 1e-4);

    // DeterministicRunMetadata round-trip check
    let json = serde_json::to_string(&b.save_data).expect("serialize SystemSaveData");
    let decoded: SystemSaveData = serde_json::from_str(&json).expect("deserialize SystemSaveData");
    assert_eq!(decoded.run_metadata.seed, 42);
    assert_eq!(decoded.run_metadata.branch_name, "Main");
}

#[test]
fn timeline_causal_graph_auto_links_body_history_and_isolates_branches() {
    let mut causal = CausalEventGraph::default();
    let e1 = causal.record_event(
        50.0,
        "Main",
        CausalEventCategory::Impact,
        "Theia Impact on Earth".into(),
        "Oblique giant impact".into(),
        "Earth".into(),
        Some("Theia".into()),
    );
    let e2 = causal.record_event(
        51.0,
        "Main",
        CausalEventCategory::MoonFormation,
        "Moon coalesced around Earth".into(),
        "Formed from impact disk".into(),
        "Earth".into(),
        Some("The Moon".into()),
    );
    let e3 = causal.record_event(
        120.0,
        "Alt-1",
        CausalEventCategory::Civilization,
        "Earth reached K0.85".into(),
        "Alternate branch".into(),
        "Earth".into(),
        None,
    );

    assert_eq!(causal.events[0].cause_ids, Vec::<u64>::new());
    assert_eq!(
        causal.events[1].cause_ids,
        vec![e1],
        "Moon formation on Earth must link back to the Theia impact on Earth"
    );
    assert!(
        causal.events[2].cause_ids.is_empty(),
        "Events on Alt-1 must not falsely link to Main-branch events"
    );

    let chain = causal.trace_causes_for_body("Earth", 5);
    assert_eq!(chain.len(), 3);
    assert_eq!(chain[0].id, e3);
    assert_eq!(chain[1].id, e2);
    assert_eq!(chain[2].id, e1);
}

#[test]
fn timeline_ecs_capture_rewind_and_fork_end_to_end() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<SimTime>()
        .init_resource::<TimeWarp>()
        .init_resource::<DiskParameters>()
        .init_resource::<SimulationConfig>()
        .add_message::<ImportSystemSeedJsonEvent>()
        .add_message::<protostellar::simulation::scenarios::LoadScenarioEvent>()
        .add_plugins(TimelinePlugin);

    app.world_mut().spawn((
        CentralStar,
        CelestialBody {
            name: "Sol".into(),
            body_type: BodyType::MainSequenceStar,
        },
        Mass(1.0),
        Radius(0.00465),
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
    ));

    // 1. Capture Snapshot #1 on Main
    app.world_mut()
        .resource_mut::<Messages<CaptureTimelineSnapshotEvent>>()
        .write(CaptureTimelineSnapshotEvent {
            label: Some("Initial Sol".into()),
        });
    app.update();

    let snap1_id = {
        let tree = app.world().resource::<TimelineBranchTree>();
        assert_eq!(tree.nodes.len(), 1);
        assert_eq!(tree.active_branch, "Main");
        tree.nodes[0].id
    };

    // 2. Rewind & Fork an alternate branch from Snapshot #1
    app.world_mut()
        .resource_mut::<Messages<RewindToTimelineSnapshotEvent>>()
        .write(RewindToTimelineSnapshotEvent {
            node_id: snap1_id,
            fork_new_branch: true,
        });
    app.update();

    let tree = app.world().resource::<TimelineBranchTree>();
    assert_eq!(
        tree.active_branch, "Alt-1",
        "Forking from Snapshot #1 must switch active branch to Alt-1"
    );
    assert_eq!(tree.active_node_id, Some(snap1_id));

    let import_msgs = app
        .world()
        .resource::<Messages<ImportSystemSeedJsonEvent>>();
    assert_eq!(
        import_msgs.len(),
        1,
        "Rewind/fork must emit an ImportSystemSeedJsonEvent payload"
    );

    let causal = app.world().resource::<CausalEventGraph>();
    assert!(
        causal
            .events
            .iter()
            .any(|e| e.category == CausalEventCategory::TimelineBranch
                && e.title.contains("Alt-1")),
        "Forking a branch must record a TimelineBranch node in CausalEventGraph"
    );
}

#[test]
fn timeline_modal_exclusion_and_ui_formatting() {
    let mut builder = PlanetBuilderState {
        is_open: true,
        ..default()
    };
    let mut telemetry = TelemetryPanelState::default();
    let mut timeline = TimelineBranchTree {
        is_open: true,
        ..default()
    };
    {
        let mut states = ModalPanelStates {
            builder: Some(&mut builder),
            telemetry: Some(&mut telemetry),
            timeline: Some(&mut timeline),
            ..Default::default()
        };
        assert!(states.close_conflicting_modals(ActiveModalKind::TimelineBranches));
    }
    assert!(!builder.is_open, "Timeline drawer must close PlanetBuilder");
    assert!(timeline.is_open);

    timeline.push_snapshot("Root".into(), make_test_save(0.0, false));
    timeline.push_snapshot("Later".into(), make_test_save(250.0, true));

    let branches_txt = format_timeline_branches_text(&timeline);
    assert!(branches_txt.contains("ACTIVE BRANCH: Main"));
    assert!(branches_txt.contains("SNAPSHOTS: 2"));

    let cmp_txt = format_timeline_comparison_text(&timeline);
    assert!(cmp_txt.contains("ΔEpoch: +250.0 yr"));
    assert!(cmp_txt.contains("ΔMoons: +1"));

    let mut causal = CausalEventGraph::default();
    causal.record_event(
        10.0,
        "Main",
        CausalEventCategory::Impact,
        "Impact on Earth".into(),
        "Detail".into(),
        "Earth".into(),
        None,
    );
    let causal_txt = format_timeline_causal_text(&causal, Some("Earth"));
    assert!(causal_txt.contains("Selected: Earth"));
    assert!(causal_txt.contains("IMPACT] Impact on Earth"));
}
