//! Milestone 16 regression tests: Space Elevators, Ringworld Segments, and Dyson Power Beaming
//! (physics, thermodynamics, ECS updates, 3D gizmo disjointness, and serialization round-trip).

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::rendering::effects::megastructure_upgrades::{
    SpaceElevatorVisualRoot, sync_megastructure_upgrades_visuals,
};
use protostellar::rendering::effects::megastructures::DysonSwarm;
use protostellar::simulation::biology::CivilizationState;
use protostellar::simulation::components::celestial::{
    BodyType, CelestialBody, CentralStar, Luminosity, Radius, SimPosition, Temperature,
};
use protostellar::simulation::components::planetary::{
    ClimateRegime, PlanetaryClimate, VolatileInventory,
};
use protostellar::simulation::economy::{
    DysonPowerBeam, RingworldSegments, SpaceElevator, apply_dyson_beam_climate_warming,
    compute_ringworld_habitable_area_earths, space_elevator_colony_growth_multiplier,
    space_elevator_launch_cooldown_multiplier, update_orbital_megastructures_system,
};
use protostellar::simulation::resources::{
    PlayerInteractionState, SimTime, SimulationConfig, TimeWarp,
};
use protostellar::simulation::serialization::types::CelestialBodySave;

#[test]
fn space_elevator_launch_and_colony_growth_bonus_math() {
    assert!((space_elevator_launch_cooldown_multiplier(0.0) - 1.0).abs() < 1e-6);
    assert!((space_elevator_launch_cooldown_multiplier(1.0) - 0.40).abs() < 1e-6);
    assert!((space_elevator_colony_growth_multiplier(0.0) - 1.0).abs() < 1e-6);
    assert!((space_elevator_colony_growth_multiplier(1.0) - 1.75).abs() < 1e-6);

    let full_ring_earths = compute_ringworld_habitable_area_earths(12, 1.0);
    assert!(
        full_ring_earths > 2_500_000.0,
        "1 AU full Ringworld must exceed 2.5M Earth surface areas, got {full_ring_earths}"
    );
    assert_eq!(compute_ringworld_habitable_area_earths(0, 1.0), 0.0);
}

#[test]
fn dyson_power_beam_warms_frozen_world_into_temperate_habitable_and_thaws_oceans() {
    let mut europa_climate = PlanetaryClimate {
        surface_temperature_k: 102.0,
        equilibrium_temperature_k: 102.0,
        ice_coverage_frac: 0.99,
        climate_regime: ClimateRegime::SnowballIceAge,
        ..Default::default()
    };
    let mut europa_temp = Temperature(102.0);
    let mut europa_vol = VolatileInventory {
        delivered_water_m_earth: 0.015,
        ocean_coverage_frac: 0.0,
        atmospheric_pressure_bar: 0.01,
        cometary_impact_count: 0,
    };

    // Beam power for 40 simulated years
    for _ in 0..40 {
        apply_dyson_beam_climate_warming(
            &mut europa_climate,
            Some(&mut europa_temp),
            Some(&mut europa_vol),
            0.04,
            1.0,
            1.0,
        );
    }

    assert!(
        (265.0..=305.0).contains(&europa_climate.surface_temperature_k),
        "Dyson beam must warm Europa into habitable range, got {} K",
        europa_climate.surface_temperature_k
    );
    assert_eq!(
        europa_climate.climate_regime,
        ClimateRegime::TemperateHabitable
    );
    assert!(
        europa_climate.ice_coverage_frac < 0.50,
        "Dyson beam must melt snowball ice cover, got {}",
        europa_climate.ice_coverage_frac
    );
    assert!(
        europa_vol.ocean_coverage_frac > 0.20,
        "Dyson beam must thaw liquid surface ocean, got {}",
        europa_vol.ocean_coverage_frac
    );
}

#[test]
fn orbital_megastructures_ecs_system_and_gizmo_run_cleanly() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(bevy::asset::AssetPlugin::default());
    app.init_asset::<Mesh>();
    app.init_asset::<StandardMaterial>();
    app.init_resource::<SimulationConfig>();
    app.init_resource::<PlayerInteractionState>();
    app.insert_resource(SimTime {
        elapsed_years: 100.0,
        current_dt_yr: 10.0,
        ..Default::default()
    });
    app.init_resource::<TimeWarp>();

    let europa = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Europa".into(),
                body_type: BodyType::Moon,
            },
            SimPosition(DVec3::new(5.2, 0.0, 0.0)),
            Radius(1.04e-5),
            Temperature(100.0),
            PlanetaryClimate {
                surface_temperature_k: 100.0,
                equilibrium_temperature_k: 100.0,
                ice_coverage_frac: 0.98,
                climate_regime: ClimateRegime::SnowballIceAge,
                ..Default::default()
            },
            VolatileInventory {
                delivered_water_m_earth: 0.02,
                ocean_coverage_frac: 0.0,
                atmospheric_pressure_bar: 0.02,
                cometary_impact_count: 0,
            },
        ))
        .id();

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
                kardashev_level: 1.05,
                colony_cooldown_years: 100.0,
                ..Default::default()
            },
        ))
        .id();

    let star = app
        .world_mut()
        .spawn((
            CentralStar,
            CelestialBody {
                name: "Sun".into(),
                body_type: BodyType::MainSequenceStar,
            },
            SimPosition(DVec3::ZERO),
            Radius(0.00465),
            Luminosity(1.0),
            DysonSwarm {
                completion_fraction: 0.60,
                mirror_count: 60_000,
            },
            DysonPowerBeam {
                target_entity: None,
                target_name: "Europa".into(),
                beam_power_fraction: 0.08,
                is_active: true,
            },
        ))
        .id();

    let mut sched = Schedule::default();
    sched.add_systems((
        update_orbital_megastructures_system,
        sync_megastructure_upgrades_visuals.after(update_orbital_megastructures_system),
    ));
    sched.run(app.world_mut());
    sched.run(app.world_mut());

    // Earth auto-constructed a Space Elevator + 3D PBR visual tower; Sun auto-started Ringworld & Europa beam
    assert!(app.world().get::<SpaceElevator>(earth).is_some());
    let mut elev_vis = app.world_mut().query::<&SpaceElevatorVisualRoot>();
    assert_eq!(elev_vis.iter(app.world()).count(), 1);
    assert!(app.world().get::<RingworldSegments>(star).is_some());
    let beam = app.world().get::<DysonPowerBeam>(star).unwrap();
    assert_eq!(beam.target_entity, Some(europa));
    let europa_temp = app
        .world()
        .get::<PlanetaryClimate>(europa)
        .unwrap()
        .surface_temperature_k;
    assert!(
        europa_temp > 120.0,
        "Europa must warm under active Dyson beam, got {europa_temp} K"
    );
}

#[test]
fn megastructure_upgrades_serialization_round_trip() {
    let save = CelestialBodySave {
        name: "Terra".into(),
        space_elevator: Some(SpaceElevator {
            completion_fraction: 0.85,
            anchor_longitude_rad: 1.2,
            geostationary_ratio: 6.6,
        }),
        ringworld_segments: Some(RingworldSegments {
            segment_count: 4,
            orbital_radius_au: 1.05,
            completion_fraction: 0.42,
        }),
        dyson_power_beam: Some(DysonPowerBeam {
            target_entity: None,
            target_name: "Europa".into(),
            beam_power_fraction: 0.05,
            is_active: true,
        }),
        ..Default::default()
    };

    let json = serde_json::to_string(&save).expect("serialize CelestialBodySave");
    let restored: CelestialBodySave =
        serde_json::from_str(&json).expect("deserialize CelestialBodySave");
    assert_eq!(restored.space_elevator, save.space_elevator);
    assert_eq!(restored.ringworld_segments, save.ringworld_segments);
    assert_eq!(restored.dyson_power_beam, save.dyson_power_beam);
}

#[test]
fn spherical_elevator_shadow_hugs_dayside_sphere_and_hides_on_nightside() {
    use protostellar::rendering::effects::megastructure_upgrades::{
        ELEVATOR_SHADOW_GEO_CORE_IDX, ELEVATOR_SHADOW_GEO_RING_IDX, ELEVATOR_SHADOW_GEO_SOLAR_IDX,
        ELEVATOR_SHADOW_SEGMENTS, compute_spherical_elevator_shadow_transforms,
        project_elevator_point_onto_unit_sphere,
    };

    let star_dir = Vec3::X;
    // Dayside elevator at +52 deg N facing solar noon
    let tether_day = Vec3::new(0.908_f32.cos(), 0.908_f32.sin(), 0.0).normalize();
    let q_base = project_elevator_point_onto_unit_sphere(tether_day, star_dir, 0.0)
        .expect("base on dayside must project to itself");
    assert!((q_base - tether_day).length() < 1e-4);

    let tfs =
        compute_spherical_elevator_shadow_transforms(Vec3::ZERO, 1.0, tether_day, star_dir, 0.69);
    let mut visible_segs = 0;
    for seg in tfs.iter().take(ELEVATOR_SHADOW_SEGMENTS) {
        if seg.scale.length_squared() > 0.0 {
            visible_segs += 1;
            // Every visible shadow segment must lie strictly on the sunlit hemisphere and hug r ~ 1.022
            assert!(seg.translation.dot(star_dir) > 0.0);
            assert!((seg.translation.length() - 1.022).abs() < 0.01);
            // Rotation quaternion must be a valid right-handed unit rotation with local +Y pointing radially outward
            assert!(seg.rotation.is_normalized());
            let outward = seg.translation.normalize();
            assert!((seg.rotation * Vec3::Y).dot(outward) > 0.99);
        }
    }
    assert_eq!(visible_segs, ELEVATOR_SHADOW_SEGMENTS);

    // Top GEO counterweight wheel ring, hub core, and solar-array wings must all project onto dayside
    for top_idx in [
        ELEVATOR_SHADOW_GEO_RING_IDX,
        ELEVATOR_SHADOW_GEO_CORE_IDX,
        ELEVATOR_SHADOW_GEO_SOLAR_IDX,
    ] {
        let top = tfs[top_idx];
        assert!(top.scale.length_squared() > 0.0);
        assert!(top.translation.dot(star_dir) > 0.0);
        assert!((top.translation.length() - 1.022).abs() < 0.01);
        assert!(top.rotation.is_normalized());
        let outward = top.translation.normalize();
        assert!((top.rotation * Vec3::Y).dot(outward) > 0.99);
    }

    // Nightside elevator -> all shadow pieces hidden (scale = ZERO)
    let tether_night = Vec3::new(-1.0, 1.0, 0.0).normalize();
    let night_tfs =
        compute_spherical_elevator_shadow_transforms(Vec3::ZERO, 1.0, tether_night, star_dir, 0.69);
    for seg in &night_tfs {
        assert_eq!(seg.scale, Vec3::ZERO);
    }
}

#[test]
fn dyson_beam_warms_frozen_world_with_thermodynamics_and_decommission_blocks_autobuild() {
    use protostellar::rendering::effects::DysonSwarm;
    use protostellar::simulation::biology::CivilizationState;
    use protostellar::simulation::components::{
        Composition, IgnitionState, Mass, PlanetaryEngulfmentEvent, SimVelocity, SupernovaEvent,
    };
    use protostellar::simulation::economy::{
        SpaceElevatorDecommissioned, update_orbital_megastructures_system,
    };
    use protostellar::simulation::resources::{
        DiskParameters, SimTime, SimulationConfig, TimeWarp,
    };
    use protostellar::simulation::thermodynamics::{StarIgnitionEvent, update_thermodynamics};

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(SimTime {
            elapsed_years: 10.0,
            current_dt_yr: 1.0,
            ..default()
        })
        .insert_resource(TimeWarp {
            multiplier: 1.0,
            is_paused: false,
            step_once: false,
            is_reversed: false,
        })
        .init_resource::<SimulationConfig>()
        .init_resource::<DiskParameters>()
        .add_message::<StarIgnitionEvent>()
        .add_message::<PlanetaryEngulfmentEvent>()
        .add_message::<SupernovaEvent>()
        .add_systems(
            Update,
            (
                update_thermodynamics,
                update_orbital_megastructures_system.after(update_thermodynamics),
            ),
        );

    let frozen_world = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Europa".into(),
                body_type: BodyType::TerrestrialPlanet,
            },
            SimPosition(DVec3::new(5.2, 0.0, 0.0)),
            SimVelocity(DVec3::ZERO),
            Mass(3.0e-6),
            Radius(4.2e-5),
            Temperature(110.0),
            Composition::rocky(),
            PlanetaryClimate {
                surface_temperature_k: 110.0,
                equilibrium_temperature_k: 110.0,
                ice_coverage_frac: 0.95,
                climate_regime: ClimateRegime::SnowballIceAge,
                ..default()
            },
            VolatileInventory {
                delivered_water_m_earth: 0.02,
                ocean_coverage_frac: 0.0,
                atmospheric_pressure_bar: 0.1,
                ..default()
            },
            CivilizationState {
                kardashev_level: 1.05,
                ..default()
            },
            SpaceElevatorDecommissioned,
        ))
        .id();

    app.world_mut().spawn((
        CentralStar,
        CelestialBody {
            name: "Sol".into(),
            body_type: BodyType::MainSequenceStar,
        },
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
        Mass(1.0),
        Radius(0.00465),
        Temperature(5778.0),
        Luminosity(1.0),
        IgnitionState {
            is_ignited: true,
            ..default()
        },
        Composition::default(),
        DysonSwarm {
            completion_fraction: 0.80,
            ..default()
        },
        DysonPowerBeam {
            target_entity: Some(frozen_world),
            target_name: "Europa".into(),
            beam_power_fraction: 0.08,
            is_active: true,
        },
    ));

    for _ in 0..12 {
        app.update();
    }

    let climate = app.world().get::<PlanetaryClimate>(frozen_world).unwrap();
    assert!(
        climate.surface_temperature_k > 220.0,
        "Dyson Power Beam must warm frozen world without update_thermodynamics clobbering it (got {:.1} K)",
        climate.surface_temperature_k
    );
    assert!(
        app.world().get::<SpaceElevator>(frozen_world).is_none(),
        "SpaceElevatorDecommissioned must prevent K1.05 world from auto-rebuilding SpaceElevator"
    );
}
