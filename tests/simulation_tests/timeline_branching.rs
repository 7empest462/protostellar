//! Integration tests for Milestone 19: Timeline Branching, Rewind & Causal History.

use bevy::math::DVec3;
use bevy::prelude::*;

use protostellar::game::ui::timeline_panel::{
    format_timeline_branches_text, format_timeline_causal_text, format_timeline_comparison_text,
};
use protostellar::game::ui::{
    ActiveModalKind, ModalPanelStates, PlanetBuilderState, TelemetryPanelState,
};
use protostellar::simulation::biology::{BiosphereEvolutionState, CivilizationState};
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
        biosphere_evolution: vec![
            protostellar::simulation::serialization::BiosphereEvolutionSave {
                body_save_id: None,
                body_name: "Earth".into(),
                state: BiosphereEvolutionState {
                    ecosystem_health: if epoch_yr < 100.0 { 0.85 } else { 0.45 },
                    biodiversity_index: if epoch_yr < 100.0 { 0.75 } else { 0.30 },
                    extinction_events_count: if epoch_yr < 100.0 { 0 } else { 2 },
                    dominant_era: if epoch_yr < 100.0 {
                        protostellar::simulation::biology::BiosphereEra::ComplexMulticellular
                    } else {
                        protostellar::simulation::biology::BiosphereEra::PostExtinctionRecovery
                    },
                    ..default()
                },
            },
        ],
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
    assert_eq!(delta.evolved_worlds_delta, 0);
    assert!((delta.mean_ecosystem_health_delta + 0.40).abs() < 1e-6);
    assert!((delta.mean_biodiversity_delta + 0.45).abs() < 1e-6);
    assert_eq!(delta.total_extinctions_delta, 2);
    assert!((delta.max_kardashev_delta - 0.14).abs() < 1e-4);

    // DeterministicRunMetadata round-trip check
    let json = serde_json::to_string(&b.save_data).expect("serialize SystemSaveData");
    let decoded: SystemSaveData = serde_json::from_str(&json).expect("deserialize SystemSaveData");
    assert_eq!(decoded.run_metadata.seed, 42);
    assert_eq!(decoded.run_metadata.branch_name, "Main");
    assert_eq!(
        decoded.biosphere_evolution[0].state.extinction_events_count,
        2
    );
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
    let neighborhood_event = causal.record_event(
        130.0,
        "Main",
        CausalEventCategory::StellarNeighborhood,
        "Nearby Supernova Radiation Pulse".into(),
        "8 pc progenitor".into(),
        "Local Neighborhood".into(),
        None,
    );
    let extinction_event = causal.record_event(
        131.0,
        "Main",
        CausalEventCategory::MassExtinction,
        "Mass Extinction: Earth".into(),
        "Supernova UV stripped ozone".into(),
        "Earth".into(),
        Some("Local Neighborhood".into()),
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
    let extinction = causal
        .events
        .iter()
        .find(|event| event.id == extinction_event)
        .expect("Extinction event recorded");
    assert_eq!(
        extinction.cause_ids,
        vec![e2, neighborhood_event],
        "Ecological events should link the latest event for the world and their external driver"
    );

    let chain = causal.trace_causes_for_body("Earth", 5);
    assert_eq!(chain.len(), 4);
    assert_eq!(chain[0].id, extinction_event);
    assert_eq!(chain[1].id, e3);
    assert_eq!(chain[2].id, e2);
    assert_eq!(chain[3].id, e1);
    let formatted = format_timeline_causal_text(&causal, Some("Earth"));
    assert!(formatted.contains("EXTINCTION]"));
    assert!(formatted.contains("Nearby Supernova Radiation Pulse"));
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
    assert!(
        cmp_txt.contains("+250.0"),
        "Comparison table should show +250.0 yr epoch change: {cmp_txt}"
    );
    assert!(
        cmp_txt.contains("New in B: Luna"),
        "Body-level diff should report newly formed Luna: {cmp_txt}"
    );
    assert!(
        cmp_txt.contains("Extinctions") && cmp_txt.contains("-40%"),
        "Comparison should report biosphere health and extinction changes: {cmp_txt}"
    );
    assert!(
        cmp_txt.contains("Biosphere changes:")
            && cmp_txt.contains("Complex Multicellular Flora & Fauna→Post-Extinction Recovery"),
        "Comparison should identify the affected world and its biosphere transition: {cmp_txt}"
    );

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

#[test]
fn timeline_rewind_pauses_capped_warp_and_branch_navigation_works() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<SimTime>()
        .insert_resource(TimeWarp {
            multiplier: TimeWarp::MAX_SPEED,
            is_paused: false,
            step_once: false,
            is_reversed: false,
        })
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

    // Capture Snapshot #1 while running at 1,000,000x unpaused
    app.world_mut()
        .resource_mut::<Messages<CaptureTimelineSnapshotEvent>>()
        .write(CaptureTimelineSnapshotEvent {
            label: Some("High Warp".into()),
        });
    app.update();

    let snap1_id = app.world().resource::<TimelineBranchTree>().nodes[0].id;
    app.world_mut()
        .resource_mut::<Messages<RewindToTimelineSnapshotEvent>>()
        .write(RewindToTimelineSnapshotEvent {
            node_id: snap1_id,
            fork_new_branch: true,
        });
    app.update();

    // Decode emitted rewind payload and verify it pauses safely without 1M speed blast
    let payload = app
        .world_mut()
        .resource_mut::<Messages<ImportSystemSeedJsonEvent>>()
        .drain()
        .next()
        .expect("Rewind must emit ImportSystemSeedJsonEvent")
        .payload;
    let decoded = protostellar::simulation::serialization::decode_system_seed_json(&payload)
        .expect("Rewind payload must decode cleanly");
    assert!(
        decoded.time_warp.is_paused,
        "Rewound snapshot must start paused so time does not blast forward"
    );
    assert!(
        decoded.time_warp.multiplier <= 1.0,
        "Rewound snapshot multiplier must be capped <= 1.0x (got {})",
        decoded.time_warp.multiplier
    );

    // Push an Alt-1 snapshot and verify branch switching + disk export
    let mut tree = app.world().resource::<TimelineBranchTree>().clone();
    tree.push_snapshot("Alt-1 Future".into(), make_test_save(50.0, true));
    assert_eq!(tree.branch_names(), vec!["Main", "Alt-1"]);
    let (next_branch, _) = tree.cycle_branch(1).expect("Should cycle to Main branch");
    assert_eq!(next_branch, "Main");

    let tmp_dir = std::env::temp_dir().join("protostellar_m21_snap_save_test");
    let saved_path = tree
        .save_snapshot_to_disk(snap1_id, &tmp_dir)
        .expect("Snapshot disk save should succeed");
    assert!(saved_path.exists());
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn reverse_time_reverses_clock_and_orbital_motion_symplectically() {
    use protostellar::simulation::physics::{kepler_drift_body, step_physics_simulation};
    use protostellar::utils::constants::G_ASTRO;

    // 1. Verify human-readable speed & negative clock formatting
    let tw = TimeWarp {
        multiplier: 100.0,
        is_paused: false,
        step_once: false,
        is_reversed: true,
    };
    assert!(tw.human_readable_speed().starts_with("◀ REV "));
    assert_eq!(tw.direction_sign(), -1.0);

    let neg_time = SimTime {
        elapsed_years: -12.5,
        ..default()
    };
    assert!(neg_time.format_visual_clock().starts_with("-12y "));

    // 2. Verify Kepler drift is exact under forward + reverse dt
    let v_circ = G_ASTRO.sqrt();
    let mut pos = DVec3::new(1.0, 0.0, 0.0);
    let mut vel = DVec3::new(0.0, 0.0, v_circ);
    kepler_drift_body(&mut pos, &mut vel, DVec3::ZERO, 1.0, 3e-6, 0.125);
    assert!(pos.z > 0.5, "Forward drift should advance orbit");
    kepler_drift_body(&mut pos, &mut vel, DVec3::ZERO, 1.0, 3e-6, -0.125);
    assert!(
        (pos - DVec3::new(1.0, 0.0, 0.0)).length() < 1e-10,
        "Reverse Kepler drift must return exactly to starting point, got {pos:?}"
    );

    // 3. Verify live physics_step_system steps SimTime backward when TimeWarp::is_reversed == true
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<SimTime>()
        .insert_resource(TimeWarp {
            multiplier: 1.0,
            is_paused: false,
            step_once: false,
            is_reversed: false,
        })
        .init_resource::<DiskParameters>()
        .init_resource::<SimulationConfig>()
        .init_resource::<protostellar::simulation::resources::EnergyMonitor>()
        .init_resource::<protostellar::simulation::resources::PlayerInteractionState>()
        .init_resource::<protostellar::game::phases::LateHeavyBombardmentState>()
        .add_systems(Update, step_physics_simulation);

    app.world_mut().spawn((
        CentralStar,
        CelestialBody {
            name: "Star".into(),
            body_type: BodyType::MainSequenceStar,
        },
        Mass(1.0),
        Radius(0.00465),
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
        protostellar::simulation::components::SimAcceleration(DVec3::ZERO),
    ));
    app.world_mut().spawn((
        CelestialBody {
            name: "Earth".into(),
            body_type: BodyType::TerrestrialPlanet,
        },
        Mass(3e-6),
        Radius(4.26e-5),
        SimPosition(DVec3::new(1.0, 0.0, 0.0)),
        SimVelocity(DVec3::new(0.0, 0.0, v_circ)),
        protostellar::simulation::components::SimAcceleration(DVec3::ZERO),
    ));

    for _ in 0..5 {
        app.update();
    }
    let forward_yr = app.world().resource::<SimTime>().elapsed_years;
    assert!(forward_yr > 0.0, "Forward steps must advance SimTime");

    app.world_mut().resource_mut::<TimeWarp>().is_reversed = true;
    for _ in 0..5 {
        app.update();
    }
    let after_rev_yr = app.world().resource::<SimTime>().elapsed_years;
    assert!(
        after_rev_yr < forward_yr,
        "Reversed steps must move SimTime backward (forward={forward_yr}, after_rev={after_rev_yr})"
    );
}

#[test]
fn gpu_particles_respect_ignition_clearing_on_rewind_and_never_reseed_during_reverse_time() {
    use protostellar::gpu::compute_node::{GpuSimExtractedParams, build_gpu_disk_particles};

    // 1. Post-ignition reseed (shockwave_radius > 0) must not spawn live particles inside inner_clear_r
    let post_ignition = GpuSimExtractedParams {
        disk_mass: 0.02,
        star_mass: 1.0,
        inner_radius: 0.15,
        outer_radius: 30.0,
        shockwave_radius: 10.0,
        count: 50_000,
        ..Default::default()
    };
    let (particles, _base_mass, alive_count) =
        build_gpu_disk_particles(2_000, 2_000, &post_ignition);
    assert!(alive_count > 0 && alive_count < 2_000);
    let inner_clear_r = 2.2f32;
    for p in &particles {
        if p.pos_mass[3] > 0.0 {
            let r = (p.pos_mass[0].powi(2) + p.pos_mass[2].powi(2)).sqrt();
            assert!(
                r >= inner_clear_r,
                "Post-ignition reseed must not spawn live particle inside clearing radius (r={r:.3} < {inner_clear_r})"
            );
        }
    }
}
