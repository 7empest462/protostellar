//! Regression tests for post-ignition Asteroid Belt / Dwarf Planet coalescence
//! and captured particle -> Asteroid Moon / Baby Moon / Exomoon formation around planets.

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::game::ui::{CosmicEventLog, NotificationToast};
use protostellar::gpu::buffers::GpuNucleationEvent;
use protostellar::gpu::compute_node::GpuSimExtractedParams;
use protostellar::gpu::disk_nucleation::{
    GpuNucleationBatch, GpuNucleationReceiver, build_nucleation_uniforms,
    receive_gpu_nucleation_events,
};
use protostellar::simulation::accretion::{compute_hill_radius_au, is_moon_capturing_planet_host};
use protostellar::simulation::components::*;
use protostellar::simulation::disk::PlanetesimalSpawner;
use protostellar::simulation::resources::*;
use protostellar::simulation::scenarios::{
    ActiveScenarioState, ScenarioPreset, ScenarioReloadGeneration,
};
use protostellar::utils::constants::{EARTH_MASS_SOLAR, EARTH_RADIUS_AU, G_ASTRO};

#[test]
fn test_post_ignition_zero_gas_scale_still_enables_belt_and_moon_nucleation() {
    let base_mass = (0.01 / 200_000.0) as f32;
    let params = GpuSimExtractedParams {
        enable_gpu_compute: true,
        star_mass: 1.0,
        gas_scale: 0.0, // Post-ignition after nebular gas dispersal (e.g. T = 1048 yr)
        inner_radius: 0.10,
        outer_radius: 45.0,
        snow_line_au: 2.7,
        disk_mass: 0.02,
        elapsed_years: 1048.0,
        total_ecs_bodies: 16,
        ..default()
    };

    let mut last_yr = 1000.0;
    let u = build_nucleation_uniforms(&params, 200_000, base_mass, &mut last_yr, 42);
    assert_eq!(
        u.coagulate_enabled, 1,
        "Post-ignition solid pebble belts & circumplanetary streams must keep coagulating when gas_scale == 0"
    );
    assert_eq!(
        u.enable_promotion, 1,
        "Post-ignition solid clumps must still promote into moons, asteroids, and dwarf planets"
    );
    assert_eq!(
        u.max_promotions, 4,
        "Post-ignition coalescence uses 2 open-disk slots + 2 reserved circumplanetary moon slots"
    );
}

#[test]
fn test_proto_jupiter_with_four_galilean_moons_nucleates_outer_captured_moonlets() {
    let (tx, rx) = flume::bounded::<GpuNucleationBatch>(4);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(SimTime {
            elapsed_years: 1048.0,
            ..default()
        })
        .insert_resource(SimulationConfig {
            enable_gpu_compute: true,
            gpu_compute_active: true,
            active_particles: 250_000,
            gas_density_scale: 0.0,
            ..default()
        })
        .insert_resource(DiskParameters {
            central_star_mass: 1.0,
            inner_radius_au: 0.10,
            outer_radius_au: 45.0,
            snow_line_au: 2.7,
            disk_mass: 0.02,
            reference_temp_1au: 280.0,
            ..default()
        })
        .insert_resource(ActiveScenarioState {
            current_preset: ScenarioPreset::SolarNebulaMmsn,
            scenario_time_years: 1048.0,
            ..default()
        })
        .insert_resource(ScenarioReloadGeneration(1))
        .init_resource::<PlanetesimalSpawner>()
        .init_resource::<NotificationToast>()
        .init_resource::<CosmicEventLog>()
        .insert_resource(GpuNucleationReceiver { rx })
        .add_systems(Update, receive_gpu_nucleation_events);

    // Spawn 476.74 M_earth Proto-Jupiter at 3.35 AU (matching the user's screenshot)
    let j_mass = 476.74 * EARTH_MASS_SOLAR;
    let j_rad = 11.57 * EARTH_RADIUS_AU;
    let j_pos = DVec3::new(3.35, 0.0, 0.0);
    let j_vel = DVec3::new(0.0, 0.0, (G_ASTRO / 3.35).sqrt());
    let jupiter = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Proto-Jupiter".into(),
                body_type: BodyType::GasGiant,
            },
            Mass(j_mass),
            Radius(j_rad),
            SimPosition(j_pos),
            SimVelocity(j_vel),
        ))
        .id();

    // Spawn the 4 starter Galilean moons so existing_moons == 4
    for (name, sma) in [
        ("Io (Volcanic Moon)", 0.002_819),
        ("Europa (Cryotectonic Moon)", 0.004_486),
        ("Ganymede (Magnetic Moon)", 0.007_155),
        ("Callisto (Cratered Moon)", 0.012_585),
    ] {
        app.world_mut().spawn((
            CelestialBody {
                name: name.into(),
                body_type: BodyType::Moon,
            },
            Mass(0.01 * EARTH_MASS_SOLAR),
            Radius(0.25 * EARTH_RADIUS_AU),
            SimPosition(j_pos + DVec3::new(sma, 0.0, 0.0)),
            SimVelocity(j_vel),
            SatelliteOf {
                parent: jupiter,
                semi_major_axis_au: sma,
                orbital_period_years: 0.02,
                true_anomaly: 0.0,
            },
        ));
    }

    let hill_r = compute_hill_radius_au(3.35, j_mass, 1.0);
    // Clump 1 in outer Hill capture stream (0.65 R_Hill) with asteroid-moon mass
    // Clump 2 in mid Hill stream (0.30 R_Hill) with baby-moon mass
    let c1 = j_pos + DVec3::new(hill_r * 0.65, 0.0, 0.0);
    let c2 = j_pos + DVec3::new(0.0, 0.0, hill_r * 0.30);
    tx.try_send(GpuNucleationBatch {
        generation: 1,
        events: vec![
            GpuNucleationEvent {
                pos_mass: [
                    c1.x as f32,
                    0.0,
                    c1.z as f32,
                    (1.2e-5 * EARTH_MASS_SOLAR) as f32,
                ],
                vel_temp: [0.0, 0.0, j_vel.z as f32, 150.0],
                composition: [0.55, 0.35, 0.10, 0.0],
                meta: [10, 8, 3, 0],
            },
            GpuNucleationEvent {
                pos_mass: [
                    c2.x as f32,
                    0.0,
                    c2.z as f32,
                    (2.5e-4 * EARTH_MASS_SOLAR) as f32,
                ],
                vel_temp: [0.0, 0.0, j_vel.z as f32, 150.0],
                composition: [0.50, 0.40, 0.10, 0.0],
                meta: [11, 14, 3, 0],
            },
        ],
    })
    .unwrap();

    app.update();

    let mut q = app.world_mut().query::<(&CelestialBody, &SatelliteOf)>();
    let jupiter_moons: Vec<(String, f64)> = q
        .iter(app.world())
        .filter(|(_, sat)| sat.parent == jupiter)
        .map(|(b, sat)| (b.name.clone(), sat.semi_major_axis_au))
        .collect();

    assert_eq!(
        jupiter_moons.len(),
        6,
        "Proto-Jupiter with 4 Galilean moons must nucleate outer captured moonlets up to 10 moons: {jupiter_moons:?}"
    );
    assert!(
        jupiter_moons
            .iter()
            .any(|(n, sma)| n.contains("Asteroid Moon") && *sma > 0.012_585),
        "Small captured clump must form an outer Asteroid Moon beyond Callisto: {jupiter_moons:?}"
    );
    assert!(
        jupiter_moons
            .iter()
            .any(|(n, sma)| n.contains("Baby Moon") && *sma > 0.012_585),
        "Intermediate captured clump must form a Baby Moon beyond Callisto: {jupiter_moons:?}"
    );
}

#[test]
fn test_terrestrial_planets_form_captured_asteroid_moons_and_belt_forms_asteroids_and_dwarfs() {
    assert!(is_moon_capturing_planet_host(
        EARTH_MASS_SOLAR,
        BodyType::TerrestrialPlanet,
        false
    ));
    assert!(!is_moon_capturing_planet_host(
        EARTH_MASS_SOLAR,
        BodyType::Moon,
        true
    ));

    let (tx, rx) = flume::bounded::<GpuNucleationBatch>(4);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(SimTime {
            elapsed_years: 600.0,
            ..default()
        })
        .insert_resource(SimulationConfig {
            enable_gpu_compute: true,
            gpu_compute_active: true,
            active_particles: 250_000,
            gas_density_scale: 0.0,
            ..default()
        })
        .insert_resource(DiskParameters {
            central_star_mass: 1.0,
            inner_radius_au: 0.10,
            outer_radius_au: 45.0,
            snow_line_au: 2.7,
            disk_mass: 0.02,
            reference_temp_1au: 280.0,
            ..default()
        })
        .insert_resource(ActiveScenarioState {
            current_preset: ScenarioPreset::SolarNebulaMmsn,
            scenario_time_years: 600.0,
            ..default()
        })
        .insert_resource(ScenarioReloadGeneration(1))
        .init_resource::<PlanetesimalSpawner>()
        .init_resource::<NotificationToast>()
        .init_resource::<CosmicEventLog>()
        .insert_resource(GpuNucleationReceiver { rx })
        .add_systems(Update, receive_gpu_nucleation_events);

    // Spawn a 1.5 M_earth rocky planet at 1.52 AU to verify non-giant planets capture asteroid-moons
    let rocky_mass = 1.5 * EARTH_MASS_SOLAR;
    let rocky_pos = DVec3::new(1.52, 0.0, 0.0);
    let rocky_vel = DVec3::new(0.0, 0.0, (G_ASTRO / 1.52).sqrt());
    let rocky_host = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Ares".into(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(rocky_mass),
            Radius(EARTH_RADIUS_AU * 1.1),
            SimPosition(rocky_pos),
            SimVelocity(rocky_vel),
        ))
        .id();
    let rocky_hill = compute_hill_radius_au(1.52, rocky_mass, 1.0);
    let moon_clump = rocky_pos + DVec3::new(rocky_hill * 0.25, 0.0, 0.0);

    // Also send two closely spaced Main Asteroid Belt clumps (2.35 AU and 2.39 AU -> 0.04 AU apart):
    // one Asteroid (~6e-5 M_earth) and one Ceres-class Dwarf Planet (~8e-4 M_earth).
    tx.try_send(GpuNucleationBatch {
        generation: 1,
        events: vec![
            GpuNucleationEvent {
                pos_mass: [
                    moon_clump.x as f32,
                    0.0,
                    0.0,
                    (5.0e-6 * EARTH_MASS_SOLAR) as f32,
                ],
                vel_temp: [0.0, 0.0, rocky_vel.z as f32, 220.0],
                composition: [0.75, 0.05, 0.20, 0.0],
                meta: [1, 5, 0, 0],
            },
            GpuNucleationEvent {
                pos_mass: [2.35, 0.0, 0.0, (6.0e-5 * EARTH_MASS_SOLAR) as f32],
                vel_temp: [0.0, 0.0, 4.1, 180.0],
                composition: [0.70, 0.10, 0.20, 0.0],
                meta: [2, 6, 3, 0],
            },
            GpuNucleationEvent {
                pos_mass: [2.39, 0.0, 0.0, (8.0e-4 * EARTH_MASS_SOLAR) as f32],
                vel_temp: [0.0, 0.0, 4.05, 178.0],
                composition: [0.55, 0.35, 0.10, 0.0],
                meta: [3, 18, 3, 0],
            },
        ],
    })
    .unwrap();

    app.update();

    let mut q = app
        .world_mut()
        .query::<(&CelestialBody, &SimPosition, Option<&SatelliteOf>)>();
    let bodies: Vec<(String, BodyType, f64, Option<Entity>)> = q
        .iter(app.world())
        .map(|(b, p, s)| {
            (
                b.name.clone(),
                b.body_type,
                p.0.xz().length(),
                s.map(|sat| sat.parent),
            )
        })
        .collect();

    assert!(
        bodies.iter().any(|(n, t, _, parent)| *t == BodyType::Moon
            && *parent == Some(rocky_host)
            && n.contains("Ares I")),
        "Terrestrial planet capturing particles must nucleate a bound moonlet: {bodies:?}"
    );
    assert!(
        bodies.iter().any(|(n, t, r, _)| *t == BodyType::Asteroid
            && (*r - 2.35).abs() < 0.02
            && n.contains("Asteroid")),
        "Post-ignition belt must coalesce Asteroid minor bodies around 2.35 AU: {bodies:?}"
    );
    assert!(
        bodies
            .iter()
            .any(|(n, t, r, _)| *t == BodyType::Planetesimal
                && (*r - 2.39).abs() < 0.02
                && n.contains("Dwarf Planet")),
        "Larger post-ignition belt clumps must coalesce Ceres-class Dwarf Planets alongside nearby asteroids: {bodies:?}"
    );
}

#[test]
fn test_canonical_jupiter_saturn_moons_include_titan_and_survive_host_gas_growth() {
    use protostellar::simulation::physics::step_physics_simulation;
    use protostellar::simulation::scenarios::spawn_solar_nebula_mmsn;
    use protostellar::utils::math::state_vectors_to_orbital_elements;

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(SimulationConfig::default())
        .insert_resource(TimeWarp::default())
        .insert_resource(SimTime {
            elapsed_years: 10.0,
            current_dt_yr: 0.002,
            ..default()
        })
        .insert_resource(DiskParameters::default())
        .init_resource::<EnergyMonitor>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<protostellar::game::phases::LateHeavyBombardmentState>()
        .add_systems(Update, step_physics_simulation);

    let mut disk_params = DiskParameters::default();
    spawn_solar_nebula_mmsn(&mut app.world_mut().commands(), &mut disk_params);
    app.insert_resource(disk_params);
    app.update();

    // 1. Verify Io, Europa, Ganymede, Callisto, Enceladus, and Titan all spawn as bound moons
    let names: Vec<String> = app
        .world_mut()
        .query::<(&CelestialBody, &SatelliteOf)>()
        .iter(app.world())
        .map(|(b, _)| b.name.clone())
        .collect();
    for expected in ["Io", "Europa", "Ganymede", "Callisto", "Enceladus", "Titan"] {
        assert!(
            names.iter().any(|n| n.contains(expected)),
            "SolarNebulaMmsn must spawn canonical moon '{expected}': found {names:?}"
        );
    }

    // 2. Grow Proto-Jupiter 136x (3.5 -> 476.74 M_earth) via tiny realistic per-frame micro-steps
    //    (each step < 0.01% mass growth, matching live 11d/100x gas accretion) and verify Io,
    //    Europa, Ganymede, and Callisto all stay at their exact semi-major axes instead of spiraling
    //    into Jupiter's Roche limit.
    let jupiter_ent = app
        .world_mut()
        .query::<(Entity, &CelestialBody)>()
        .iter(app.world())
        .find(|(_, b)| b.name.contains("Jupiter"))
        .map(|(e, _)| e)
        .expect("Proto-Jupiter must exist");

    // 500 tiny steps of +0.015% each (1.00015 < old 1.0002 threshold!) plus final growth to 476.74 M_earth
    let mut cur_m = 3.5 * EARTH_MASS_SOLAR;
    for _ in 0..500 {
        cur_m *= 1.00015;
        app.world_mut().get_mut::<Mass>(jupiter_ent).unwrap().0 = cur_m;
        app.update();
    }
    for step in 1..=20 {
        let target_m = cur_m + ((476.74 * EARTH_MASS_SOLAR - cur_m) * f64::from(step) / 20.0);
        app.world_mut().get_mut::<Mass>(jupiter_ent).unwrap().0 = target_m;
        app.update();
    }

    let j_pos = app.world().get::<SimPosition>(jupiter_ent).unwrap().0;
    let j_vel = app.world().get::<SimVelocity>(jupiter_ent).unwrap().0;
    let j_mass = app.world().get::<Mass>(jupiter_ent).unwrap().0;

    let mut checked_io = false;
    let mut checked_europa = false;
    for (body, pos, vel, mass, sat) in app
        .world_mut()
        .query::<(
            &CelestialBody,
            &SimPosition,
            &SimVelocity,
            &Mass,
            &SatelliteOf,
        )>()
        .iter(app.world())
    {
        if sat.parent == jupiter_ent && (body.name.contains("Io") || body.name.contains("Europa")) {
            let el =
                state_vectors_to_orbital_elements(pos.0 - j_pos, vel.0 - j_vel, j_mass, mass.0)
                    .expect("moon must remain bound");
            assert!(
                el.eccentricity < 0.05,
                "{} must stay circular during 136x Jupiter gas growth (got e={:.4})",
                body.name,
                el.eccentricity
            );
            if body.name.contains("Io") {
                assert!((el.semi_major_axis - 0.002_819).abs() < 0.0003);
                checked_io = true;
            } else {
                assert!((el.semi_major_axis - 0.004_486).abs() < 0.0005);
                checked_europa = true;
            }
        }
    }
    assert!(
        checked_io && checked_europa,
        "Io and Europa must survive Jupiter gas growth"
    );

    // 3. Also verify the default startup path (`spawn_protoplanetary_disk`) spawns all 6 canonical moons
    let mut boot_app = App::new();
    let boot_disk = DiskParameters::default();
    let boot_cfg = SimulationConfig::default();
    protostellar::simulation::disk::spawn_protoplanetary_disk(
        &mut boot_app.world_mut().commands(),
        &boot_disk,
        &boot_cfg,
    );
    boot_app.update();
    let boot_moons: Vec<String> = boot_app
        .world_mut()
        .query::<(&CelestialBody, &SatelliteOf)>()
        .iter(boot_app.world())
        .map(|(b, _)| b.name.clone())
        .collect();
    for expected in [
        "Phobos",
        "Deimos",
        "Io",
        "Europa",
        "Ganymede",
        "Callisto",
        "Enceladus",
        "Titan",
    ] {
        assert!(
            boot_moons.iter().any(|n| n.contains(expected)),
            "Default startup spawn_protoplanetary_disk must spawn '{expected}': found {boot_moons:?}"
        );
    }
}

#[test]
fn test_solar_nebula_full_simulation_preserves_all_canonical_moons_for_150_years() {
    use protostellar::game::phases::{
        GlobalTrophies, LateHeavyBombardmentState, PhaseManager, SystemPhase,
    };
    use protostellar::simulation::SimulationPlugin;
    use protostellar::simulation::scenarios::LoadScenarioEvent;

    let mut app = App::new();
    app.add_plugins(bevy::time::TimePlugin)
        .add_plugins(bevy::state::app::StatesPlugin)
        .init_state::<SystemPhase>()
        .init_resource::<PhaseManager>()
        .init_resource::<GlobalTrophies>()
        .init_resource::<LateHeavyBombardmentState>()
        .add_plugins(SimulationPlugin);

    app.world_mut()
        .resource_mut::<Messages<LoadScenarioEvent>>()
        .write(LoadScenarioEvent(ScenarioPreset::SolarNebulaMmsn));
    app.update();

    {
        let mut tw = app.world_mut().resource_mut::<TimeWarp>();
        tw.is_paused = false;
        tw.multiplier = 100.0;
    }

    for _ in 0..3200 {
        app.world_mut()
            .resource_mut::<Time<()>>()
            .advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
        app.update();
        if app.world().resource::<SimTime>().elapsed_years >= 150.0 {
            break;
        }
    }

    let elapsed = app.world().resource::<SimTime>().elapsed_years;
    assert!(
        elapsed >= 150.0,
        "Full SolarNebulaMmsn simulation must reach 150 yr at 100x warp (reached {elapsed:.2} yr)"
    );

    let expected = [
        ("Phobos", 0.000_26),
        ("Deimos", 0.000_62),
        ("Io", 0.002_819),
        ("Europa", 0.004_486),
        ("Ganymede", 0.007_155),
        ("Callisto", 0.012_585),
        ("Enceladus", 0.001_591),
        ("Titan", 0.008_168),
    ];
    let final_moons: Vec<(String, f64)> = app
        .world_mut()
        .query::<(&CelestialBody, &SatelliteOf)>()
        .iter(app.world())
        .map(|(b, sat)| (b.name.clone(), sat.semi_major_axis_au))
        .collect();
    for (exp, init_a) in expected {
        let found = final_moons.iter().find(|(n, _)| n.contains(exp));
        let Some((_, final_a)) = found else {
            panic!(
                "Canonical moon '{exp}' must survive 150 yr in full SolarNebulaMmsn simulation! Survivors: {final_moons:?}"
            );
        };
        assert!(
            (*final_a - init_a).abs() / init_a < 0.15,
            "Canonical moon '{exp}' semi-major axis drifted too far from {init_a:.6} AU (now {final_a:.6} AU)"
        );
    }
}
