//! Milestone 8 regression tests: Hohmann transfer solver accuracy, giant-planet
//! gravity-assist energy gain, R_SOI ballistic orbital capture, and TrajectoryPredictorState
//! curved transfer arc rendering for selected ballistic probes.

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::simulation::components::*;
use protostellar::simulation::predictor::{TrajectoryPredictorState, update_trajectory_predictor};
use protostellar::simulation::probes::transfer::{
    BallisticGravitySource, compute_hohmann_transfer, compute_sphere_of_influence_au,
    step_ballistic_probe_nbody,
};
use protostellar::simulation::probes::{
    FlightComputer, LaunchProbeRequest, ProbeGuidanceMode, ProbeStatus, ProbeType, ProbesPlugin,
    SpaceProbe,
};
use protostellar::simulation::resources::{
    PlayerInteractionState, SimTime, SimulationConfig, SlingshotState, TimeWarp,
};
use protostellar::utils::constants::{
    AU_PER_YR_TO_KM_PER_S, EARTH_MASS_SOLAR, EARTH_RADIUS_AU, G_ASTRO, JUPITER_MASS_SOLAR,
};

#[test]
fn test_hohmann_transfer_delta_v_accuracy_mars_and_jupiter_plus_legacy_serde() {
    let star_mass = 1.0_f64;
    let mu = G_ASTRO * star_mass;
    let r_earth = 1.0_f64;
    let v_earth = (mu / r_earth).sqrt();

    // Earth (1.0 AU) -> Mars (1.524 AU)
    let r_mars = 1.524_f64;
    let v_mars = (mu / r_mars).sqrt();
    let mars_sol = compute_hohmann_transfer(
        DVec3::new(r_earth, 0.0, 0.0),
        DVec3::new(0.0, 0.0, v_earth),
        DVec3::new(-r_mars, 0.0, 0.0),
        DVec3::new(0.0, 0.0, -v_mars),
        DVec3::ZERO,
        DVec3::ZERO,
        star_mass,
    );
    assert!(
        (mars_sol.departure_delta_v_kms - 2.94).abs() < 0.12,
        "Earth->Mars departure Δv should be ~2.94 km/s, got {:.3} km/s",
        mars_sol.departure_delta_v_kms
    );
    assert!(
        (mars_sol.arrival_delta_v_kms - 2.65).abs() < 0.12,
        "Earth->Mars arrival Δv should be ~2.65 km/s, got {:.3} km/s",
        mars_sol.arrival_delta_v_kms
    );
    assert!(
        (mars_sol.transfer_time_yr - 0.709).abs() < 0.03,
        "Earth->Mars Hohmann half-period should be ~0.709 yr, got {:.3} yr",
        mars_sol.transfer_time_yr
    );

    // Earth (1.0 AU) -> Jupiter (5.203 AU)
    let r_jup = 5.203_f64;
    let v_jup = (mu / r_jup).sqrt();
    let jup_sol = compute_hohmann_transfer(
        DVec3::new(r_earth, 0.0, 0.0),
        DVec3::new(0.0, 0.0, v_earth),
        DVec3::new(-r_jup, 0.0, 0.0),
        DVec3::new(0.0, 0.0, -v_jup),
        DVec3::ZERO,
        DVec3::ZERO,
        star_mass,
    );
    assert!(
        (jup_sol.departure_delta_v_kms - 8.79).abs() < 0.20,
        "Earth->Jupiter departure Δv should be ~8.79 km/s, got {:.3} km/s",
        jup_sol.departure_delta_v_kms
    );
    assert!(
        (jup_sol.arrival_delta_v_kms - 5.64).abs() < 0.20,
        "Earth->Jupiter arrival Δv should be ~5.64 km/s, got {:.3} km/s",
        jup_sol.arrival_delta_v_kms
    );
    assert!(
        (jup_sol.transfer_time_yr - 2.73).abs() < 0.08,
        "Earth->Jupiter Hohmann half-period should be ~2.73 yr, got {:.3} yr",
        jup_sol.transfer_time_yr
    );

    // Legacy SpaceProbe JSON without Milestone 8 fields must deserialize cleanly to FastKinematic
    let legacy_json = r#"{
        "probe_type": "Orbiter",
        "status": "Transit",
        "id": 7,
        "orientation": [0.0, 0.0, 0.0, 1.0],
        "landed_unspun_pos": null,
        "orbit_axis": null,
        "arrival_time": null,
        "rover_heading_unspun": null,
        "distance_driven_km": 0.0,
        "samples_collected": 0,
        "traverse_trail_unspun": [],
        "latest_assay": "Legacy probe"
    }"#;
    let decoded: SpaceProbe =
        serde_json::from_str(legacy_json).expect("Legacy SpaceProbe JSON must deserialize");
    assert_eq!(decoded.guidance_mode, ProbeGuidanceMode::FastKinematic);
    assert_eq!(decoded.gravity_assist_count, 0);
}

#[test]
fn test_giant_planet_gravity_assist_increases_heliocentric_energy_and_records_assay() {
    let mut world = World::new();
    let star_ent = world.spawn_empty().id();
    let jupiter_ent = world.spawn_empty().id();
    let saturn_ent = world.spawn_empty().id();

    let star_mass = 1.0_f64;
    let mu = G_ASTRO * star_mass;
    let r_jup = 5.2_f64;
    let v_jup = (mu / r_jup).sqrt(); // ~2.755 AU/yr along +Z
    let jup_pos0 = DVec3::new(r_jup, 0.0, 0.0);
    let jup_vel = DVec3::new(0.0, 0.0, v_jup);
    let jup_soi = compute_sphere_of_influence_au(JUPITER_MASS_SOLAR, r_jup, star_mass);

    // Approach Jupiter from the trailing side (-Z) moving slightly outward (+X) and faster in +Z
    // so Jupiter's gravity bends the trajectory prograde, pumping heliocentric orbital energy!
    let mut probe_pos = jup_pos0 + DVec3::new(-0.08, 0.0, -0.18);
    let mut probe_vel = DVec3::new(1.8, 0.0, v_jup + 0.65);

    let e_before = 0.5 * probe_vel.length_squared() - mu / probe_pos.length();

    let mut probe = SpaceProbe::new(ProbeType::Orbiter, 42);
    probe.guidance_mode = ProbeGuidanceMode::BallisticTransfer;
    probe.mcc_delta_v_remaining_kms = 0.0; // Pure unpowered N-body gravity assist

    let mut computer = FlightComputer {
        target_entity: saturn_ent,
        target_name: "Saturn".to_string(),
        launch_pos: DVec3::new(1.0, 0.0, 0.0),
        distance_to_target: 4.5,
        relative_speed: 2.0,
    };

    let target_pos = DVec3::new(9.5, 0.0, 5.0);
    let target_vel = DVec3::new(0.0, 0.0, (mu / 9.5).sqrt());

    let mut jup_pos = jup_pos0;
    let dt = 0.01_f64;
    for _ in 0..45 {
        let sources = vec![
            BallisticGravitySource {
                entity: star_ent,
                name: "Sun".to_string(),
                pos: DVec3::ZERO,
                vel: DVec3::ZERO,
                mass_solar: star_mass,
                radius_au: 0.00465,
                is_star: true,
                soi_au: 1e6,
            },
            BallisticGravitySource {
                entity: jupiter_ent,
                name: "Jupiter".to_string(),
                pos: jup_pos,
                vel: jup_vel,
                mass_solar: JUPITER_MASS_SOLAR,
                radius_au: EARTH_RADIUS_AU * 11.2,
                is_star: false,
                soi_au: jup_soi,
            },
        ];

        let arrived = step_ballistic_probe_nbody(
            &mut probe_pos,
            &mut probe_vel,
            &mut probe,
            &mut computer,
            target_pos,
            target_vel,
            JUPITER_MASS_SOLAR * 0.3,
            0.005,
            (DVec3::ZERO, DVec3::ZERO, star_mass),
            &sources,
            dt,
        );
        assert!(
            !arrived,
            "Probe should fly past Jupiter without capturing at Saturn"
        );
        jup_pos += jup_vel * dt;
    }

    let e_after = 0.5 * probe_vel.length_squared() - mu / probe_pos.length();
    let delta_e = e_after - e_before;
    assert!(
        delta_e > 0.25,
        "Trailing-side Jupiter flyby must pump heliocentric orbital energy (ΔE = {delta_e:.3} AU²/yr²)"
    );
    assert!(
        probe.gravity_assist_count >= 1,
        "Expected gravity assist counter >= 1, got {}",
        probe.gravity_assist_count
    );
    assert!(
        probe.gravity_assist_dv_kms > 0.5,
        "Expected positive gravity assist Δv > 0.5 km/s, got {:.3} km/s (assay: {})",
        probe.gravity_assist_dv_kms,
        probe.latest_assay
    );
    assert!(
        probe.latest_assay.contains("Jupiter"),
        "Assay must record Jupiter flyby, got: {}",
        probe.latest_assay
    );
}

fn setup_earth_mars_ballistic_app(r_mars: f64, v_mars: f64, phase_rad: f64) -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(ProbesPlugin);
    app.insert_resource(SimulationConfig::default());
    app.insert_resource(SimTime {
        elapsed_years: 0.0,
        current_dt_yr: 0.0,
        step_count: 0,
        ..Default::default()
    });
    app.insert_resource(TimeWarp {
        is_paused: false,
        step_once: false,
        ..Default::default()
    });
    app.insert_resource(PlayerInteractionState::default());
    app.insert_resource(SlingshotState::default());
    app.insert_resource(TrajectoryPredictorState::default());
    app.add_systems(Update, update_trajectory_predictor);

    let v_earth = G_ASTRO.sqrt();
    app.world_mut().spawn((
        CentralStar,
        CelestialBody {
            name: "Sun".to_string(),
            body_type: BodyType::MainSequenceStar,
        },
        Mass(1.0),
        Radius(0.00465),
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
    ));
    app.world_mut().spawn((
        CelestialBody {
            name: "Earth".to_string(),
            body_type: BodyType::TerrestrialPlanet,
        },
        Mass(EARTH_MASS_SOLAR),
        Radius(EARTH_RADIUS_AU),
        SimPosition(DVec3::new(1.0, 0.0, 0.0)),
        SimVelocity(DVec3::new(0.0, 0.0, v_earth)),
        BiosphereState {
            technosignature: 1.0,
            ..Default::default()
        },
    ));

    let mars_pos = DVec3::new(r_mars * phase_rad.cos(), 0.0, r_mars * phase_rad.sin());
    let mars_vel = DVec3::new(-v_mars * phase_rad.sin(), 0.0, v_mars * phase_rad.cos());
    let mars_ent = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Mars".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(EARTH_MASS_SOLAR * 0.107),
            Radius(EARTH_RADIUS_AU * 0.532),
            SimPosition(mars_pos),
            SimVelocity(mars_vel),
        ))
        .id();
    (app, mars_ent)
}

#[test]
fn test_ballistic_probe_launch_predictor_arc_and_soi_capture() {
    let r_mars = 1.524_f64;
    let v_mars = (G_ASTRO / r_mars).sqrt();
    let phase_rad = 44.3_f64.to_radians();
    let (mut app, mars_ent) = setup_earth_mars_ballistic_app(r_mars, v_mars, phase_rad);

    app.world_mut()
        .spawn(LaunchProbeRequest::ballistic(mars_ent));
    app.update();

    // Verify ballistic probe was spawned with Hohmann injection parameters
    let (probe_ent, initial_guidance, planned_dv) = {
        let mut q = app.world_mut().query::<(Entity, &SpaceProbe)>();
        let (ent, probe) = q
            .iter(app.world())
            .next()
            .expect("Ballistic LaunchProbeRequest must spawn a SpaceProbe");
        (ent, probe.guidance_mode, probe.planned_transfer_dv_kms)
    };
    assert_eq!(initial_guidance, ProbeGuidanceMode::BallisticTransfer);
    assert!(
        planned_dv > 4.5 && planned_dv < 7.0,
        "Earth->Mars total Hohmann Δv must be ~5.6 km/s, got {planned_dv:.2} km/s"
    );

    // Select the ballistic probe and verify TrajectoryPredictorState generates a curved transfer arc
    app.world_mut()
        .resource_mut::<PlayerInteractionState>()
        .selected_entity = Some(probe_ent);
    app.update();
    let arc_pts = app
        .world()
        .resource::<TrajectoryPredictorState>()
        .trajectory_points_au
        .len();
    assert!(
        arc_pts >= 30,
        "Selecting a ballistic probe in transit must populate TrajectoryPredictorState curved transfer arc (got {arc_pts} pts)"
    );

    // Advance simulation until R_SOI capture burn succeeds
    let mut captured = false;
    let mut min_dist = f64::MAX;
    for step in 0..160 {
        // Advance Mars along its circular orbit so intercept is genuinely dynamic
        let dt = 0.015_f64;
        {
            let mut st = app.world_mut().resource_mut::<SimTime>();
            st.elapsed_years += dt;
            st.current_dt_yr = dt;
            st.step_count = step as u64 + 1;
        }
        let theta = phase_rad + (v_mars / r_mars) * f64::from(step + 1) * dt;
        if let Some(mut m_pos) = app.world_mut().get_mut::<SimPosition>(mars_ent) {
            m_pos.0 = DVec3::new(r_mars * theta.cos(), 0.0, r_mars * theta.sin());
        }
        if let Some(mut m_vel) = app.world_mut().get_mut::<SimVelocity>(mars_ent) {
            m_vel.0 = DVec3::new(-v_mars * theta.sin(), 0.0, v_mars * theta.cos());
        }
        app.update();

        let p_pos = app.world().get::<SimPosition>(probe_ent).expect("pos").0;
        let m_pos = app.world().get::<SimPosition>(mars_ent).expect("mpos").0;
        min_dist = min_dist.min((p_pos - m_pos).length());

        let status = app
            .world()
            .get::<SpaceProbe>(probe_ent)
            .expect("probe exists")
            .status;
        if status != ProbeStatus::Transit {
            captured = true;
            break;
        }
    }

    let p_final = app.world().get::<SpaceProbe>(probe_ent).expect("probe");
    assert!(
        captured,
        "Ballistic Hohmann probe must achieve R_SOI orbital capture or landing at Mars (min_dist={min_dist:.4} AU, mcc_left={:.2} km/s, assay={})",
        p_final.mcc_delta_v_remaining_kms, p_final.latest_assay
    );
    let vel_after = app
        .world()
        .get::<SimVelocity>(probe_ent)
        .expect("probe vel")
        .0;
    assert!(
        vel_after.is_finite() && vel_after.length() * AU_PER_YR_TO_KM_PER_S < 200.0,
        "Post-capture probe velocity must remain finite and physically bounded"
    );
}

#[test]
fn test_cislunar_ballistic_probe_lands_on_moon_instead_of_escaping() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(ProbesPlugin);
    app.insert_resource(SimulationConfig::default());
    app.insert_resource(SimTime {
        elapsed_years: 0.0,
        current_dt_yr: 0.0,
        step_count: 0,
        ..Default::default()
    });
    app.insert_resource(TimeWarp {
        is_paused: false,
        step_once: false,
        ..Default::default()
    });

    let v_earth = G_ASTRO.sqrt();
    let earth_pos = DVec3::new(1.0, 0.0, 0.0);
    let earth_vel = DVec3::new(0.0, 0.0, v_earth);
    let moon_r = 0.00257_f64;
    let moon_v_rel = (G_ASTRO * EARTH_MASS_SOLAR / moon_r).sqrt();

    app.world_mut().spawn((
        CentralStar,
        CelestialBody {
            name: "Sun".to_string(),
            body_type: BodyType::MainSequenceStar,
        },
        Mass(1.0),
        Radius(0.00465),
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
    ));
    let earth_ent = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Earth".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(EARTH_MASS_SOLAR),
            Radius(EARTH_RADIUS_AU),
            SimPosition(earth_pos),
            SimVelocity(earth_vel),
            BiosphereState {
                technosignature: 1.0,
                ..Default::default()
            },
        ))
        .id();
    let moon_ent = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "The Moon".to_string(),
                body_type: BodyType::Moon,
            },
            Mass(EARTH_MASS_SOLAR * 0.0123),
            Radius(EARTH_RADIUS_AU * 0.273),
            SimPosition(earth_pos + DVec3::new(moon_r, 0.0, 0.0)),
            SimVelocity(earth_vel + DVec3::new(0.0, 0.0, moon_v_rel)),
        ))
        .id();

    app.world_mut()
        .spawn(LaunchProbeRequest::ballistic(moon_ent));
    app.update();

    let probe_ent = {
        let mut q = app.world_mut().query::<(Entity, &SpaceProbe)>();
        q.iter(app.world()).next().expect("ballistic moon probe").0
    };

    let mut landed = false;
    let moon_omega = moon_v_rel / moon_r;
    for step in 0..120 {
        let dt = 0.0005_f64;
        let t = f64::from(step + 1) * dt;
        {
            let mut st = app.world_mut().resource_mut::<SimTime>();
            st.elapsed_years = t;
            st.current_dt_yr = dt;
            st.step_count = step as u64 + 1;
        }
        // Advance Earth & Moon smoothly along their heliocentric + cislunar orbits
        let e_theta = v_earth * t;
        let e_pos = DVec3::new(e_theta.cos(), 0.0, e_theta.sin());
        let e_vel = DVec3::new(-v_earth * e_theta.sin(), 0.0, v_earth * e_theta.cos());
        let m_theta = moon_omega * t;
        let m_pos = e_pos + DVec3::new(moon_r * m_theta.cos(), 0.0, moon_r * m_theta.sin());
        let m_vel =
            e_vel + DVec3::new(-moon_v_rel * m_theta.sin(), 0.0, moon_v_rel * m_theta.cos());
        if let Some(mut ep) = app.world_mut().get_mut::<SimPosition>(earth_ent) {
            ep.0 = e_pos;
        }
        if let Some(mut ev) = app.world_mut().get_mut::<SimVelocity>(earth_ent) {
            ev.0 = e_vel;
        }
        if let Some(mut mp) = app.world_mut().get_mut::<SimPosition>(moon_ent) {
            mp.0 = m_pos;
        }
        if let Some(mut mv) = app.world_mut().get_mut::<SimVelocity>(moon_ent) {
            mv.0 = m_vel;
        }
        app.update();
        let p = app.world().get::<SpaceProbe>(probe_ent).expect("probe");
        if p.status != ProbeStatus::Transit {
            landed = true;
            break;
        }
    }
    assert!(
        landed,
        "Ballistic probe launched from Earth to The Moon must achieve capture/landing instead of escaping"
    );
}
