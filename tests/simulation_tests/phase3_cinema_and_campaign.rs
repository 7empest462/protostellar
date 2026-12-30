//! Phase 3 (`v1.2.0`) integration tests:
//! 1. Cinema Mode Catmull-Rom Camera Spline continuity, yaw unwrapping, looping & Showcase preset.
//! 2. Three new guided Campaign Missions (Chapters 6–8: Habitable Cosmos, Synestia Forge, Binary Nova Architect).

use std::f32::consts::PI;

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::rendering::camera::PanOrbitCamera;
use protostellar::rendering::camera_spline::{CameraSplineKeyframe, CameraSplineState};
use protostellar::rendering::effects::{
    FracturedCollisionShard, FracturedShardTracker, ImpactFlashLight, SynestiaVeilVisual,
};
use protostellar::simulation::accretion::{
    CataclysmicVariable, MoonFormationEvent, RocheLobeOverflow, TheiaImpactState,
};
use protostellar::simulation::campaign::{
    CAMPAIGN_CHAPTER_ORDER, CampaignChronicle, CampaignMissionCompletedEvent,
    CampaignMissionFailedEvent, CampaignMissionId, CampaignPlugin, CampaignState,
    ChapterBranchOutcome, MissionStatus, StartCampaignMissionEvent,
};
use protostellar::simulation::components::{
    BodyType, CelestialBody, CentralStar, Mass, SatelliteOf, SimPosition, SimVelocity,
};
use protostellar::simulation::cosmology::{CosmologyConfig, CosmologyState, RecombinationHistory};
use protostellar::simulation::economy::{ScienceData, UnlockedTechs};
use protostellar::simulation::resources::{
    DiskParameters, ImpactEjectaPool, ImpactEjectaRing, ImpactShockwave, ImpactShockwavePool,
    PlayerInteractionState, RocheDebrisPool, RocheDebrisStream, SimTime, SimulationConfig,
    TimeWarp,
};
use protostellar::simulation::scenarios::ActiveScenarioState;
use protostellar::utils::constants::G_ASTRO;

#[test]
fn test_camera_spline_catmull_rom_continuity_yaw_unwrap_and_showcase_preset() {
    let mut state = CameraSplineState {
        looping: false,
        ..Default::default()
    };
    state.keyframes = vec![
        CameraSplineKeyframe {
            focus_offset_au: DVec3::new(0.0, 0.0, 0.0),
            yaw: PI - 0.15,
            pitch: 0.20,
            radius: 10.0,
            fov_deg: 45.0,
            segment_duration_secs: 2.0,
        },
        CameraSplineKeyframe {
            focus_offset_au: DVec3::new(2.0, 1.0, -1.0),
            yaw: -PI + 0.15, // Crosses the +/- pi seam by +0.30 rad
            pitch: 0.40,
            radius: 40.0,
            fov_deg: 60.0,
            segment_duration_secs: 2.0,
        },
    ];

    assert!((state.total_duration_secs() - 2.0).abs() < 1e-5);

    let start = state.sample_at(0.0).expect("start sample");
    assert!((start.radius - 10.0).abs() < 1e-4);
    assert!((start.fov_deg - 45.0).abs() < 1e-4);

    let mid = state.sample_at(1.0).expect("midpoint sample");
    // Log-radius midpoint between 10 and 40 is sqrt(400) = 20
    assert!(
        (mid.radius - 20.0).abs() < 0.25,
        "mid radius = {}",
        mid.radius
    );
    // Unwrapped yaw should pass through ~PI (not jump backward through 0)
    assert!(
        mid.yaw.abs() > 2.8,
        "yaw should cross +/-pi smoothly, got {}",
        mid.yaw
    );
    assert!(mid.focus_offset_au.distance(DVec3::new(1.0, 0.5, -0.5)) < 1e-3);

    let end = state.sample_at(2.0).expect("end sample");
    assert!((end.radius - 40.0).abs() < 1e-4);
    assert!((end.fov_deg - 60.0).abs() < 1e-4);

    // Showcase preset generates 4 keyframes (4 x 4.5 s = 18.0 s looping) with valid positive radii
    state.keyframes =
        CameraSplineState::build_showcase_orbit_preset(DVec3::new(1.0, 0.0, 0.0), 12.0, 0.5, 50.0);
    state.looping = true;
    state.is_playing = true;
    assert_eq!(state.keyframes.len(), 4);
    assert!((state.total_duration_secs() - 18.0).abs() < 1e-4);
    for step in 0..=8 {
        let t = (step as f32 / 8.0) * state.total_duration_secs();
        let s = state.sample_at(t).expect("showcase sample");
        assert!(s.radius.is_finite() && s.radius > 0.0);
        assert!(s.fov_deg.is_finite() && (15.0..=110.0).contains(&s.fov_deg));
    }
}

#[test]
fn test_combined_cinema_camera_schedule_is_acyclic() {
    use protostellar::game::ui::handle_ui_button_interactions;
    use protostellar::game::ui::photo_mode::sync_photo_mode_camera_and_bar_system;
    use protostellar::rendering::camera::update_pan_orbit_camera;
    use protostellar::rendering::camera_spline::update_camera_spline_playback_system;
    use protostellar::rendering::post_processing::update_adaptive_exposure_and_bloom;

    let mut schedule = Schedule::new(Update);
    schedule.add_systems((
        handle_ui_button_interactions
            .before(update_camera_spline_playback_system)
            .before(update_pan_orbit_camera),
        update_camera_spline_playback_system
            .after(handle_ui_button_interactions)
            .before(update_pan_orbit_camera),
        sync_photo_mode_camera_and_bar_system
            .after(update_camera_spline_playback_system)
            .before(update_pan_orbit_camera),
        update_pan_orbit_camera.after(sync_photo_mode_camera_and_bar_system),
        update_adaptive_exposure_and_bloom.after(update_pan_orbit_camera),
    ));

    let result = schedule.initialize(&mut World::new());
    assert!(
        result.is_ok(),
        "Game and Rendering camera systems must build without a dependency cycle"
    );
}

#[test]
fn test_habitable_cosmos_lrd_objective_unlatches_when_count_falls() {
    let mut app = build_campaign_v12_app();
    app.world_mut().write_message(StartCampaignMissionEvent(
        CampaignMissionId::HabitableCosmos,
    ));
    app.update();
    app.world_mut().resource_mut::<CosmologyConfig>().omega_b = 0.02;
    app.world_mut().resource_mut::<CosmologyState>().lrd_count = 4;
    app.update();

    let lrd_objective = app
        .world()
        .resource::<CampaignState>()
        .objectives
        .iter()
        .find(|objective| objective.id == "cosmos_lrd")
        .expect("LRD objective");
    assert!(lrd_objective.is_completed);
    assert_eq!(
        app.world().resource::<CampaignState>().status,
        MissionStatus::InProgress
    );

    app.world_mut().resource_mut::<CosmologyState>().lrd_count = 0;
    app.update();
    let lrd_objective = app
        .world()
        .resource::<CampaignState>()
        .objectives
        .iter()
        .find(|objective| objective.id == "cosmos_lrd")
        .expect("LRD objective");
    assert!(!lrd_objective.is_completed);
}

#[test]
fn test_synestia_campaign_fails_if_proto_earth_is_lost() {
    let mut app = build_campaign_v12_app();
    app.world_mut()
        .write_message(StartCampaignMissionEvent(CampaignMissionId::SynestiaForge));
    app.update();
    let proto_earth = {
        let mut bodies = app.world_mut().query::<(Entity, &CelestialBody)>();
        bodies
            .iter(app.world())
            .find(|(_, body)| body.name == "Proto-Earth")
            .map(|(entity, _)| entity)
            .expect("mission Proto-Earth")
    };
    app.world_mut().despawn(proto_earth);
    app.world_mut().resource_mut::<SimTime>().current_dt_yr = 2.0;
    app.update();

    assert_eq!(
        app.world().resource::<CampaignState>().status,
        MissionStatus::Defeat
    );
}

#[test]
fn test_habitable_cosmos_launch_frames_the_universe_at_cosmological_scale() {
    let mut app = build_campaign_v12_app();
    app.world_mut().spawn(PanOrbitCamera::default());
    app.world_mut().write_message(StartCampaignMissionEvent(
        CampaignMissionId::HabitableCosmos,
    ));
    app.update();

    let mut cameras = app.world_mut().query::<&PanOrbitCamera>();
    let camera = cameras.iter(app.world()).next().expect("campaign camera");
    assert!(camera.target_radius >= 1_000.0);
}

fn build_campaign_v12_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<DiskParameters>()
        .init_resource::<SimulationConfig>()
        .init_resource::<SimTime>()
        .init_resource::<TimeWarp>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<ScienceData>()
        .init_resource::<UnlockedTechs>()
        .init_resource::<ActiveScenarioState>()
        .init_resource::<CosmologyConfig>()
        .init_resource::<CosmologyState>()
        .init_resource::<RecombinationHistory>()
        .init_resource::<TheiaImpactState>()
        .add_plugins(CampaignPlugin);
    app.world_mut().resource_mut::<TimeWarp>().is_paused = false;
    app.world_mut().resource_mut::<SimTime>().current_dt_yr = 1.0;
    app
}

#[test]
fn test_campaign_v12_has_eight_chapters_and_serde_round_trip() {
    assert_eq!(CAMPAIGN_CHAPTER_ORDER.len(), 8);
    assert_eq!(
        CampaignChronicle::chapter_number(CampaignMissionId::HabitableCosmos),
        6
    );
    assert_eq!(
        CampaignChronicle::chapter_number(CampaignMissionId::SynestiaForge),
        7
    );
    assert_eq!(
        CampaignChronicle::chapter_number(CampaignMissionId::BinaryNovaArchitect),
        8
    );
    assert_eq!(
        CampaignChronicle::next_chapter(CampaignMissionId::SolarTwilight),
        Some(CampaignMissionId::HabitableCosmos)
    );
    assert_eq!(
        CampaignChronicle::next_chapter(CampaignMissionId::BinaryNovaArchitect),
        None
    );

    for mission in [
        CampaignMissionId::HabitableCosmos,
        CampaignMissionId::SynestiaForge,
        CampaignMissionId::BinaryNovaArchitect,
    ] {
        let json = serde_json::to_string(&mission).expect("serialize mission");
        let parsed: CampaignMissionId = serde_json::from_str(&json).expect("deserialize mission");
        assert_eq!(parsed, mission);
    }
}

#[test]
fn test_binary_nova_launch_resets_disk_and_starts_bound_binary() {
    let mut app = build_campaign_v12_app();
    app.world_mut()
        .resource_mut::<DiskParameters>()
        .outer_radius_au = 75_000.0;
    app.world_mut().write_message(StartCampaignMissionEvent(
        CampaignMissionId::BinaryNovaArchitect,
    ));
    app.update();

    assert_eq!(
        app.world().resource::<DiskParameters>().outer_radius_au,
        DiskParameters::default().outer_radius_au,
        "mission launch must not inherit the previous cosmology disk radius"
    );

    let (wd_pos, wd_vel, wd_mass) = {
        let mut stars = app.world_mut().query_filtered::<
            (&CelestialBody, &SimPosition, &SimVelocity, &Mass),
            With<CentralStar>,
        >();
        stars
            .iter(app.world())
            .find(|(body, _, _, _)| body.name.contains("White Dwarf"))
            .map(|(_, position, velocity, mass)| (position.0, velocity.0, mass.0))
            .expect("Binary Nova mission white dwarf")
    };
    assert_eq!(wd_pos, DVec3::ZERO);
    assert_eq!(wd_vel, DVec3::ZERO);

    let mut bodies = app
        .world_mut()
        .query::<(&CelestialBody, &SimPosition, &SimVelocity, &Mass)>();
    let (donor_pos, donor_vel, donor_mass) = bodies
        .iter(app.world())
        .find(|(body, _, _, _)| body.name.contains("Red Giant"))
        .map(|(_, position, velocity, mass)| (position.0, velocity.0, mass.0))
        .expect("Binary Nova mission red giant donor");
    let separation = 0.28;
    let relative_speed = (G_ASTRO * (wd_mass + donor_mass) / separation).sqrt();
    assert!((donor_pos.length() - separation).abs() < 1e-12);
    assert!(donor_vel.distance(DVec3::new(0.0, 0.0, relative_speed)) < 1e-12);
}

#[test]
fn test_campaign_launch_clears_previous_impact_effects_and_visuals() {
    let mut app = build_campaign_v12_app();
    app.init_resource::<ImpactEjectaPool>()
        .init_resource::<ImpactShockwavePool>()
        .init_resource::<RocheDebrisPool>()
        .init_resource::<FracturedShardTracker>();

    let owner = app.world_mut().spawn_empty().id();
    app.world_mut()
        .resource_mut::<ImpactEjectaPool>()
        .rings
        .push(ImpactEjectaRing {
            primary_entity: owner,
            primary_pos: Vec3::ZERO,
            impact_pos: Vec3::ZERO,
            timer: 1.0,
            max_timer: 2.0,
            ring_mass: 1.0,
            color: Color::WHITE,
            fragments: vec![],
        });
    app.world_mut()
        .resource_mut::<ImpactShockwavePool>()
        .shockwaves
        .push(ImpactShockwave {
            position: Vec3::ZERO,
            radius: 1.0,
            max_radius: 2.0,
            timer: 1.0,
            max_timer: 2.0,
            color: Color::WHITE,
            primary_entity: Some(owner),
            local_position: Vec3::ZERO,
        });
    app.world_mut()
        .resource_mut::<RocheDebrisPool>()
        .streams
        .push(RocheDebrisStream {
            primary_entity: owner,
            primary_pos: Vec3::ZERO,
            disruption_pos: Vec3::ZERO,
            inner_radius: 1.0,
            outer_radius: 2.0,
            timer: 1.0,
            max_timer: 2.0,
            ice_fraction: 0.0,
            debris_mass_earth: 1.0,
            fragments: vec![],
        });
    app.world_mut()
        .resource_mut::<FracturedShardTracker>()
        .spawned_impacts
        .insert(owner);

    let flash = app
        .world_mut()
        .spawn(ImpactFlashLight {
            primary_entity: owner,
        })
        .id();
    let veil = app
        .world_mut()
        .spawn(SynestiaVeilVisual {
            primary_entity: owner,
        })
        .id();
    let shard = app
        .world_mut()
        .spawn(FracturedCollisionShard {
            primary_entity: owner,
            local_offset: Vec3::ZERO,
            local_velocity: Vec3::ZERO,
            spin_axis: Vec3::Y,
            spin_rate: 0.0,
            age: 0.0,
            lifetime: 1.0,
            initial_temp_k: 0.0,
            cooling_tau_s: 1.0,
            base_scale: 1.0,
        })
        .id();

    app.world_mut()
        .write_message(StartCampaignMissionEvent(CampaignMissionId::SynestiaForge));
    app.update();

    assert!(app.world().resource::<ImpactEjectaPool>().rings.is_empty());
    assert!(
        app.world()
            .resource::<ImpactShockwavePool>()
            .shockwaves
            .is_empty()
    );
    assert!(app.world().resource::<RocheDebrisPool>().streams.is_empty());
    assert!(
        app.world()
            .resource::<FracturedShardTracker>()
            .spawned_impacts
            .is_empty()
    );
    assert!(app.world().get_entity(flash).is_err());
    assert!(app.world().get_entity(veil).is_err());
    assert!(app.world().get_entity(shard).is_err());
}

#[test]
fn test_synestia_mission_resolves_theia_and_emits_moon_formation_event() {
    use protostellar::simulation::accretion::update_theia_rendezvous;

    let mut app = build_campaign_v12_app();
    app.add_message::<MoonFormationEvent>()
        .add_systems(Update, update_theia_rendezvous);
    app.world_mut()
        .write_message(StartCampaignMissionEvent(CampaignMissionId::SynestiaForge));
    app.update();
    app.update();

    let (earth_entity, theia_entity) = {
        let mut bodies = app
            .world_mut()
            .query::<(Entity, &CelestialBody, &SimPosition)>();
        let mut earth = None;
        let mut theia = None;
        for (entity, body, _) in bodies.iter(app.world()) {
            if body.name == "Proto-Earth" {
                earth = Some(entity);
            } else if body.name == "Theia" {
                theia = Some(entity);
            }
        }
        (earth.expect("Proto-Earth"), theia.expect("Theia"))
    };
    app.world_mut()
        .get_mut::<SimPosition>(earth_entity)
        .unwrap()
        .0 = DVec3::new(1.0, 0.0, 0.0);
    app.world_mut()
        .get_mut::<SimPosition>(theia_entity)
        .unwrap()
        .0 = DVec3::new(1.001, 0.0, 0.0);
    app.world_mut()
        .resource_mut::<TheiaImpactState>()
        .manual_trigger_requested = true;
    app.update();

    assert!(app.world().resource::<TheiaImpactState>().moon_formed);
    assert_eq!(
        app.world().resource::<Messages<MoonFormationEvent>>().len(),
        1,
        "the impact path must publish the event consumed by the ejecta renderer"
    );
}

#[test]
fn test_synestia_campaign_automatically_starts_theia_intercept() {
    use protostellar::simulation::accretion::update_theia_rendezvous;

    let mut app = build_campaign_v12_app();
    app.add_message::<MoonFormationEvent>()
        .add_systems(Update, update_theia_rendezvous);
    app.world_mut()
        .write_message(StartCampaignMissionEvent(CampaignMissionId::SynestiaForge));
    app.update();
    app.world_mut().resource_mut::<SimTime>().elapsed_years = 50.0;
    app.update();

    assert!(
        app.world().resource::<TheiaImpactState>().intercept_active,
        "the Synestia campaign must allow its automatic Chapter 7 rendezvous"
    );
}

#[test]
fn test_habitable_cosmos_mission_launch_and_victory() {
    let mut app = build_campaign_v12_app();
    let start_sci = app.world().resource::<ScienceData>().points;

    app.world_mut().write_message(StartCampaignMissionEvent(
        CampaignMissionId::HabitableCosmos,
    ));
    app.update();

    assert_eq!(
        app.world().resource::<CampaignState>().active_mission,
        Some(CampaignMissionId::HabitableCosmos)
    );
    assert!(app.world().resource::<CosmologyState>().active);

    app.world_mut().resource_mut::<CosmologyConfig>().omega_r = 0.04;
    app.world_mut().resource_mut::<CosmologyState>().lrd_count = 4;
    app.update();

    let flatness_objective = app
        .world()
        .resource::<CampaignState>()
        .objectives
        .iter()
        .find(|objective| objective.id == "cosmos_flatness")
        .expect("flatness objective");
    assert!(!flatness_objective.is_completed);
    assert_eq!(
        app.world().resource::<CampaignState>().status,
        MissionStatus::InProgress,
        "the helper's radiation/neutrino curvature must not be replaced by omega_r"
    );
    app.world_mut().resource_mut::<CosmologyConfig>().omega_r = 9.24e-5;
    app.update();

    let camp = app.world().resource::<CampaignState>();
    assert_eq!(camp.status, MissionStatus::Victory);
    assert!(
        camp.completed_missions
            .contains(&CampaignMissionId::HabitableCosmos)
    );
    assert_eq!(
        camp.chronicle
            .records
            .get(&CampaignMissionId::HabitableCosmos)
            .map(|r| r.branch),
        Some(ChapterBranchOutcome::PrecisionCosmology)
    );
    assert!(
        app.world().resource::<ScienceData>().points
            >= start_sci + CampaignMissionId::HabitableCosmos.reward_science()
    );
}

#[test]
fn test_synestia_forge_and_binary_nova_architect_missions_complete() {
    // 1. Synestia Forge
    let mut app = build_campaign_v12_app();
    app.world_mut()
        .write_message(StartCampaignMissionEvent(CampaignMissionId::SynestiaForge));
    app.update();
    assert_eq!(
        app.world().resource::<CampaignState>().active_mission,
        Some(CampaignMissionId::SynestiaForge)
    );

    // An unrelated moon must not satisfy the bound lunar satellite objective.
    app.world_mut()
        .resource_mut::<TheiaImpactState>()
        .moon_formed = true;
    let unrelated_parent = app
        .world_mut()
        .spawn(CelestialBody {
            name: "Unrelated Planet".to_string(),
            body_type: BodyType::TerrestrialPlanet,
        })
        .id();
    app.world_mut().spawn((
        CelestialBody {
            name: "Unrelated Moon".to_string(),
            body_type: BodyType::Moon,
        },
        SatelliteOf {
            parent: unrelated_parent,
            semi_major_axis_au: 0.00257,
            orbital_period_years: 0.0748,
            true_anomaly: 0.0,
        },
    ));
    app.update();
    assert_eq!(
        app.world().resource::<CampaignState>().status,
        MissionStatus::InProgress
    );

    let proto_earth = {
        let mut bodies = app.world_mut().query::<(Entity, &CelestialBody)>();
        bodies
            .iter(app.world())
            .find(|(_, body)| body.name == "Proto-Earth")
            .map(|(entity, _)| entity)
            .expect("mission Proto-Earth")
    };
    app.world_mut().spawn((
        CelestialBody {
            name: "The Moon".to_string(),
            body_type: BodyType::Moon,
        },
        SatelliteOf {
            parent: proto_earth,
            semi_major_axis_au: 0.00257,
            orbital_period_years: 0.0748,
            true_anomaly: 0.0,
        },
    ));
    app.update();
    assert_eq!(
        app.world().resource::<CampaignState>().status,
        MissionStatus::Victory
    );

    // 2. Binary Nova Architect
    let mut app2 = build_campaign_v12_app();
    app2.world_mut().write_message(StartCampaignMissionEvent(
        CampaignMissionId::BinaryNovaArchitect,
    ));
    app2.update();
    assert_eq!(
        app2.world().resource::<CampaignState>().active_mission,
        Some(CampaignMissionId::BinaryNovaArchitect)
    );

    // Activate Roche-lobe overflow and a Classical Nova flash on the spawned White Dwarf
    let mut q = app2
        .world_mut()
        .query::<(Entity, &mut CataclysmicVariable)>();
    let wd_ent = q.iter_mut(app2.world_mut()).next().map(|(e, mut cv)| {
        cv.nova_count = 1;
        e
    });
    let wd = wd_ent.expect("spawned White Dwarf with CataclysmicVariable");
    app2.world_mut().spawn(RocheLobeOverflow {
        companion: wd,
        mass_transfer_rate: 1.0e-5,
        l1_distance_au: 0.14,
    });
    app2.update();

    let camp2 = app2.world().resource::<CampaignState>();
    assert_eq!(camp2.status, MissionStatus::Victory);
    assert!(
        camp2
            .completed_missions
            .contains(&CampaignMissionId::BinaryNovaArchitect)
    );
    let _ = (
        std::any::type_name::<CampaignMissionCompletedEvent>(),
        std::any::type_name::<CampaignMissionFailedEvent>(),
    );
}
