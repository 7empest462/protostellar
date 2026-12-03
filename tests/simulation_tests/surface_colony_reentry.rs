//! Milestone 14 regression tests: 3D modular surface colony bases (`SurfaceColonyBaseRoot`),
//! Kardashev module scaling, and incandescent atmospheric reentry plasma trails.

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::rendering::camera::PanOrbitCamera;
use protostellar::rendering::effects::reentry::{
    REENTRY_MIN_PRESSURE_BAR, compute_reentry_plasma_intensity, draw_atmospheric_reentry_trails,
};
use protostellar::rendering::surface_bases::{
    SurfaceColonyBaseRoot, SurfaceColonyBaseState, compute_base_tangent_rotation,
    compute_colony_base_layout, sync_surface_colony_bases,
};
use protostellar::rendering::surface_terrain::SurfaceTerrainState;
use protostellar::simulation::biology::CivilizationState;
use protostellar::simulation::components::{
    BodyType, CelestialBody, Radius, SimPosition, SimVelocity, VolatileInventory,
};
use protostellar::simulation::probes::{FlightComputer, ProbeStatus, ProbeType, SpaceProbe};
use protostellar::simulation::resources::{PlayerInteractionState, SimulationConfig};

#[test]
fn colony_base_layout_scales_monotonically_with_kardashev_level() {
    let outpost = compute_colony_base_layout(0.65);
    let frontier = compute_colony_base_layout(0.85);
    let type_i = compute_colony_base_layout(1.05);
    let interplanetary = compute_colony_base_layout(1.50);

    assert_eq!(outpost.dome_count, 1);
    assert!(!outpost.has_fusion_spire);
    assert!(frontier.dome_count > outpost.dome_count);
    assert!(type_i.dome_count > frontier.dome_count);
    assert!(type_i.has_fusion_spire);
    assert!(interplanetary.dome_count > type_i.dome_count);
    assert!(interplanetary.solar_wing_count > type_i.solar_wing_count);
    assert!(outpost.has_landing_pad && outpost.has_comm_tower);

    // Tangent rotation aligns local +Y with world_up
    let up = Vec3::new(0.4, 0.7, -0.5).normalize();
    let rot = compute_base_tangent_rotation(up);
    assert!(((rot * Vec3::Y) - up).length() < 1e-4);
}

#[test]
fn surface_colony_base_spawns_upgrades_and_despawns_cleanly() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(bevy::asset::AssetPlugin::default());
    app.init_asset::<Mesh>();
    app.init_asset::<StandardMaterial>();
    app.init_resource::<SimulationConfig>();
    app.init_resource::<SurfaceTerrainState>();
    app.init_resource::<SurfaceColonyBaseState>();
    app.add_systems(Update, sync_surface_colony_bases);

    let planet = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Nova Terra".into(),
                body_type: BodyType::TerrestrialPlanet,
            },
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            Radius(4.26e-5),
            Transform::from_scale(Vec3::splat(0.15)),
            CivilizationState {
                kardashev_level: 0.70,
                is_domed_colony: true,
                ..Default::default()
            },
        ))
        .id();

    let cam = app
        .world_mut()
        .spawn((
            Camera3d::default(),
            PanOrbitCamera {
                surface_horizon_mode: true,
                ..Default::default()
            },
        ))
        .id();

    {
        let mut terrain = app.world_mut().resource_mut::<SurfaceTerrainState>();
        terrain.active_host = Some(planet);
        terrain.last_unspun_center = Vec3::Y;
    }

    // 1. Entering Surface Mode on a civilized world spawns tier-0 colony base
    app.update();
    let root_tier0 = app
        .world()
        .resource::<SurfaceColonyBaseState>()
        .root_entity
        .expect("surface colony base must spawn on civilized host");
    assert_eq!(
        app.world()
            .resource::<SurfaceColonyBaseState>()
            .spawned_tier,
        0
    );
    assert!(
        app.world()
            .get::<SurfaceColonyBaseRoot>(root_tier0)
            .is_some()
    );

    // 2. Advancing to Kardashev Type I rebuilds the base at tier 2
    app.world_mut()
        .get_mut::<CivilizationState>(planet)
        .unwrap()
        .kardashev_level = 1.15;
    app.update();
    assert_eq!(
        app.world()
            .resource::<SurfaceColonyBaseState>()
            .spawned_tier,
        2
    );
    assert!(
        app.world()
            .resource::<SurfaceColonyBaseState>()
            .root_entity
            .is_some()
    );

    // 3. Exiting Surface Horizon Mode despawns the colony base cleanly
    app.world_mut()
        .get_mut::<PanOrbitCamera>(cam)
        .unwrap()
        .surface_horizon_mode = false;
    app.update();
    assert!(
        app.world()
            .resource::<SurfaceColonyBaseState>()
            .root_entity
            .is_none()
    );
    let mut roots = app.world_mut().query::<&SurfaceColonyBaseRoot>();
    assert_eq!(roots.iter(app.world()).count(), 0);
}

#[test]
fn reentry_plasma_activates_for_descending_rover_and_aerobraking_ark_only_in_atmosphere() {
    let mut rover = SpaceProbe::new(ProbeType::Rover, 1);
    rover.status = ProbeStatus::Landed;
    rover.landing_altitude_frac = 0.14;

    // Airless world (Moon) -> zero reentry plasma
    assert_eq!(
        compute_reentry_plasma_intensity(&rover, 0.0, 0.01, 0.01),
        0.0
    );
    assert_eq!(
        compute_reentry_plasma_intensity(&rover, REENTRY_MIN_PRESSURE_BAR, 0.01, 0.01),
        0.0
    );

    // Earth-like atmosphere -> strong plasma glow; Venus-like -> even stronger
    let earth_glow = compute_reentry_plasma_intensity(&rover, 1.0, 0.01, 0.01);
    let venus_glow = compute_reentry_plasma_intensity(&rover, 90.0, 0.01, 0.01);
    assert!(
        earth_glow > 0.5,
        "expected bright Earth reentry plasma, got {earth_glow}"
    );
    assert!(
        venus_glow >= earth_glow,
        "thicker atmosphere should not dim reentry plasma"
    );

    // Once wheels touch down -> zero reentry plasma
    rover.landing_altitude_frac = 0.0;
    assert_eq!(
        compute_reentry_plasma_intensity(&rover, 1.0, 0.01, 0.01),
        0.0
    );

    // ColonyArk aerobraking close to target atmosphere -> glowing plasma
    let mut ark = SpaceProbe::new(ProbeType::ColonyArk, 2);
    ark.status = ProbeStatus::Transit;
    let ark_glow = compute_reentry_plasma_intensity(&ark, 1.2, 0.02, 0.01);
    assert!(
        ark_glow > 0.2,
        "expected aerobraking ColonyArk plasma, got {ark_glow}"
    );

    // Pure Orbiter -> no reentry plasma
    let orbiter = SpaceProbe::new(ProbeType::Orbiter, 3);
    assert_eq!(
        compute_reentry_plasma_intensity(&orbiter, 1.0, 0.02, 0.01),
        0.0
    );
}

#[test]
fn reentry_system_runs_cleanly_without_bevy_query_conflicts() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(bevy::asset::AssetPlugin::default());
    app.add_plugins(bevy::gizmos::GizmoPlugin);
    app.init_resource::<SimulationConfig>();
    app.init_resource::<PlayerInteractionState>();

    let host = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Titan".into(),
                body_type: BodyType::Moon,
            },
            SimPosition(DVec3::new(9.5, 0.0, 0.0)),
            Radius(1.72e-5),
            VolatileInventory {
                atmospheric_pressure_bar: 1.45,
                ..Default::default()
            },
        ))
        .id();

    let mut rover = SpaceProbe::new(ProbeType::Rover, 99);
    rover.status = ProbeStatus::Landed;
    rover.landing_altitude_frac = 0.15;
    app.world_mut().spawn((
        rover,
        FlightComputer {
            target_entity: host,
            target_name: "Titan".into(),
            launch_pos: DVec3::ZERO,
            distance_to_target: 0.001,
            relative_speed: 0.1,
        },
        SimPosition(DVec3::new(9.501, 0.0, 0.0)),
        SimVelocity(DVec3::new(-0.05, 0.0, 0.0)),
    ));

    let mut sched = Schedule::default();
    sched.add_systems(draw_atmospheric_reentry_trails);
    sched.run(app.world_mut());
}
