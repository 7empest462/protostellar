//! Integration tests for Milestone 2: Stellar Flyby Disk Theft ("Sedna / Young Cluster Encounter").

use bevy::math::DVec3;
use bevy::prelude::*;

use protostellar::game::phases::{
    GlobalTrophies, LateHeavyBombardmentState, PhaseManager, SystemPhase,
};
use protostellar::game::ui::presets_panel::SCENARIOS;
use protostellar::game::ui::types::UiButtonAction;
use protostellar::rendering::particle_swarm::{
    ParticleIntegrationParams, ParticleSwarmData, integrate_particles_and_collect_accretions,
};
use protostellar::simulation::SimulationPlugin;
use protostellar::simulation::components::*;
use protostellar::simulation::resources::*;
use protostellar::simulation::scenarios::{
    ActiveScenarioState, LoadScenarioEvent, ScenarioPreset, compute_hyperbolic_flyby_state,
};
use protostellar::simulation::serialization::{CelestialBodySave, infer_scenario_preset};
use protostellar::utils::constants::G_ASTRO;
use protostellar::utils::math::state_vectors_to_orbital_elements;

fn create_flyby_test_app() -> App {
    let mut app = App::new();
    app.add_plugins(bevy::time::TimePlugin);
    app.add_plugins(bevy::state::app::StatesPlugin);
    app.init_state::<SystemPhase>();
    app.init_resource::<PhaseManager>();
    app.init_resource::<GlobalTrophies>();
    app.init_resource::<LateHeavyBombardmentState>();
    app.add_plugins(SimulationPlugin);
    app
}

#[test]
fn test_hyperbolic_flyby_initial_kinematics_match_q34_e112_i16_r260() {
    let m_total = 1.0 + 4.2;
    let q_au = 34.0;
    let ecc = 1.12;
    let incl_deg = 16.0;
    let r0_au = 260.0;

    let (pos, vel) = compute_hyperbolic_flyby_state(m_total, q_au, ecc, incl_deg, r0_au);
    let mu = G_ASTRO * m_total;

    assert!(
        (pos.length() - r0_au).abs() < 1e-6,
        "Initial separation must equal {r0_au} AU (got {:.6})",
        pos.length()
    );
    assert!(
        pos.dot(vel) < 0.0,
        "Hyperbolic interloper must start inbound (r · v < 0)"
    );

    let h = pos.cross(vel);
    let h_expected = (mu * q_au * (1.0 + ecc)).sqrt();
    assert!(
        (h.length() - h_expected).abs() / h_expected < 1e-6,
        "Angular momentum must match sqrt(mu * q * (1 + e))"
    );

    let energy = 0.5 * vel.length_squared() - mu / pos.length();
    let e_vec = (vel.cross(h) / mu) - pos.normalize();
    assert!(energy > 0.0, "Flyby must be unbound hyperbolic (E > 0)");
    assert!(
        (e_vec.length() - ecc).abs() < 1e-6,
        "Eccentricity must equal {ecc} (got {:.6})",
        e_vec.length()
    );

    let actual_incl_deg = (h.y.abs() / h.length()).acos().to_degrees();
    assert!(
        (actual_incl_deg - incl_deg).abs() < 1e-4,
        "Inclination must equal {incl_deg}° (got {actual_incl_deg:.4}°)"
    );
}

#[test]
fn test_stellar_flyby_disk_theft_loads_and_roundtrips_preset_inference() {
    assert!(
        SCENARIOS
            .iter()
            .any(|(a, ..)| *a == UiButtonAction::LoadScenarioStellarFlybyTheft),
        "SCENARIOS UI catalog must include LoadScenarioStellarFlybyTheft"
    );

    let mut app = create_flyby_test_app();
    app.world_mut()
        .resource_mut::<Messages<LoadScenarioEvent>>()
        .write(LoadScenarioEvent(ScenarioPreset::StellarFlybyDiskTheft));
    app.update();

    let state = app.world().resource::<ActiveScenarioState>();
    assert_eq!(state.current_preset, ScenarioPreset::StellarFlybyDiskTheft);
    assert!(state.rogue_planet_entity.is_some());

    let disk = app.world().resource::<DiskParameters>();
    assert!((disk.central_star_mass - 1.0).abs() < 1e-6);
    assert!((disk.inner_radius_au - 0.50).abs() < 1e-6);
    assert!((disk.outer_radius_au - 65.0).abs() < 1e-6);
    assert!(disk.disk_mass >= 0.03);
    assert!((app.world().resource::<SimulationConfig>().gas_density_scale - 1.0).abs() < 1e-6);

    let mut names = Vec::new();
    let mut b_star_mass = 0.0;
    {
        let mut q = app.world_mut().query::<(&CelestialBody, &Mass)>();
        for (body, mass) in q.iter(app.world()) {
            names.push(body.name.clone());
            if body.name.contains("Cluster Flyby B-Star") {
                b_star_mass = mass.0;
            }
        }
    }
    assert!(names.iter().any(|n| n.contains("Young Sun")));
    assert!(
        names.iter().any(|n| n.contains("Cluster Flyby B-Star")),
        "Cluster Flyby B-Star must exist; actual bodies: {names:?}"
    );
    assert!(names.iter().any(|n| n.contains("Sedna Progenitor")));
    assert!((b_star_mass - 4.2).abs() < 1e-6);

    let mock_save: CelestialBodySave = serde_json::from_value(serde_json::json!({
        "name": "Cluster Flyby B-Star (HD 19420B)",
        "body_type": BodyType::BlueGiant,
        "position": [0.0, 0.0, 0.0],
        "velocity": [0.0, 0.0, 0.0],
        "mass": 4.2,
        "radius": 0.013,
        "temperature": 15200.0,
        "luminosity": 280.0,
        "composition": Composition::solar_gas(),
        "spin": SpinState::default()
    }))
    .expect("CelestialBodySave JSON must deserialize cleanly");
    assert_eq!(
        infer_scenario_preset(&[mock_save]),
        ScenarioPreset::StellarFlybyDiskTheft
    );
}

fn seed_flyby_test_disk(disk_init: &DiskParameters, count: usize) -> (ParticleSwarmData, usize) {
    let mut positions = Vec::with_capacity(count);
    let mut velocities = Vec::with_capacity(count);
    let masses = vec![1e-8_f32; count];
    let mut compositions = Vec::with_capacity(count);
    let temperatures = vec![45.0_f32; count];
    let colors = vec![[0.6, 0.8, 1.0, 1.0]; count];
    let mut rng = fastrand::Rng::with_seed(42);
    let mut outer_disk_count = 0usize;

    for i in 0..count {
        let (r, comp) = protostellar::simulation::disk::sample_disk_radius(&mut rng, disk_init);
        if r >= 18.0 {
            outer_disk_count += 1;
        }
        let phi = (i as f64) * 2.399_963_229_728_653;
        let v_c = (G_ASTRO * 1.0 / r).sqrt();
        let (sin_p, cos_p) = phi.sin_cos();
        positions.push([(r * cos_p) as f32, 0.0, (r * sin_p) as f32]);
        velocities.push([(-v_c * sin_p) as f32, 0.0, (v_c * cos_p) as f32]);
        compositions.push(comp);
    }

    let swarm = ParticleSwarmData {
        positions,
        velocities,
        masses,
        compositions,
        temperatures,
        colors,
        mesh_positions: Vec::new(),
        mesh_colors: Vec::new(),
        bin_heads: Vec::new(),
        bin_next: Vec::new(),
        mesh_handle: Handle::default(),
        count,
        base_mass: 1e-8,
        is_dirty: false,
        pending_gpu_accretions: Vec::new(),
    };
    (swarm, outer_disk_count)
}

fn count_b_star_bound_particles(
    swarm: &ParticleSwarmData,
    b_pos: DVec3,
    b_vel: DVec3,
    b_mass: f64,
) -> usize {
    let mut captured = 0usize;
    for i in 0..swarm.count {
        let Some(&m) = swarm.masses.get(i) else {
            continue;
        };
        if m <= 0.0 {
            continue;
        }
        let Some(&p) = swarm.positions.get(i) else {
            continue;
        };
        let Some(&v) = swarm.velocities.get(i) else {
            continue;
        };
        let r_rel = DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])) - b_pos;
        let v_rel = DVec3::new(f64::from(v[0]), f64::from(v[1]), f64::from(v[2])) - b_vel;
        let dist_b = r_rel.length();
        if dist_b > 0.5 && dist_b < 55.0 {
            let eps_b = 0.5 * v_rel.length_squared() - G_ASTRO * b_mass / dist_b;
            if eps_b < 0.0 {
                captured += 1;
            }
        }
    }
    captured
}

fn advance_flyby_swarm_across_periapsis(
    app: &mut App,
    swarm: &mut ParticleSwarmData,
    steps: usize,
) -> f64 {
    let mut min_star_sep = f64::MAX;
    for _ in 0..steps {
        app.update();
        let dt_actual = app.world().resource::<SimTime>().current_dt_yr.max(1e-6);

        let disk_params = app.world().resource::<DiskParameters>().clone();
        let mut star_pos = DVec3::ZERO;
        let mut star_m = 1.0_f64;
        let mut b_pos = DVec3::ZERO;
        let mut massive_bodies: Vec<(Entity, DVec3, f64, BodyType)> = Vec::new();
        {
            let mut q = app.world_mut().query::<(
                Entity,
                &CelestialBody,
                &SimPosition,
                &Mass,
                Option<&CentralStar>,
            )>();
            for (ent, body, pos, mass, opt_star) in q.iter(app.world()) {
                if opt_star.is_some() {
                    star_pos = pos.0;
                    star_m = mass.0;
                } else {
                    if body.name.contains("Cluster Flyby B-Star") {
                        b_pos = pos.0;
                    }
                    if mass.0 >= 1e-5 {
                        massive_bodies.push((ent, pos.0, mass.0, body.body_type));
                    }
                }
            }
        }
        let sep = (b_pos - star_pos).length();
        if sep > 0.0 && sep < min_star_sep {
            min_star_sep = sep;
        }

        let params = ParticleIntegrationParams {
            star_pos_f32: [star_pos.x as f32, star_pos.y as f32, star_pos.z as f32],
            star_m: star_m as f32,
            g_const: G_ASTRO as f32,
            shockwave_r: 0.0,
            enable_gas_drag: true,
            gas_scale: 1.0,
            star_is_ignited: true,
            quasar_blown_out: false,
            tractor_pos_mass: [0.0; 4],
            speed_mult: 500.0,
            visual_flow_dt: dt_actual as f32,
            gpu_active: false,
            lhb_active: false,
            lhb_resonance: false,
            disk_params: &disk_params,
            massive_bodies: &massive_bodies,
            base_mass: 1e-8,
        };
        let _ = integrate_particles_and_collect_accretions(swarm, &params);
    }
    min_star_sep
}

fn query_flyby_star_kinematics(app: &mut App) -> (DVec3, DVec3, DVec3, DVec3, f64) {
    let mut q = app.world_mut().query::<(
        &CelestialBody,
        &SimPosition,
        &SimVelocity,
        &Mass,
        Option<&CentralStar>,
    )>();
    let mut sp = DVec3::ZERO;
    let mut sv = DVec3::ZERO;
    let mut bp = DVec3::ZERO;
    let mut bv = DVec3::ZERO;
    let mut bm = 4.2;
    for (body, pos, vel, mass, opt_star) in q.iter(app.world()) {
        if opt_star.is_some() {
            sp = pos.0;
            sv = vel.0;
        } else if body.name.contains("Cluster Flyby B-Star") {
            bp = pos.0;
            bv = vel.0;
            bm = mass.0;
        }
    }
    (sp, sv, bp, bv, bm)
}

fn count_flyby_surviving_and_excited_bodies(
    app: &mut App,
    star_pos: DVec3,
    star_vel: DVec3,
    b_pos: DVec3,
    b_vel: DVec3,
    b_mass: f64,
) -> (usize, usize) {
    let mut inner_survived = 0usize;
    let mut excited_outer_orbits = 0usize;
    let mut q = app
        .world_mut()
        .query::<(&CelestialBody, &SimPosition, &SimVelocity, &Mass)>();
    for (body, pos, vel, mass) in q.iter(app.world()) {
        if body.name.contains("Inner Embryo") {
            if let Some(els) =
                state_vectors_to_orbital_elements(pos.0 - star_pos, vel.0 - star_vel, 1.0, mass.0)
                && els.semi_major_axis > 0.0
                && els.semi_major_axis < 3.0
                && els.eccentricity < 0.25
            {
                inner_survived += 1;
            }
        } else if body.name.contains("Sedna")
            || body.name.contains("Kuiper")
            || body.name.contains("Dwarf")
        {
            let els_a =
                state_vectors_to_orbital_elements(pos.0 - star_pos, vel.0 - star_vel, 1.0, mass.0);
            let els_b =
                state_vectors_to_orbital_elements(pos.0 - b_pos, vel.0 - b_vel, b_mass, mass.0);
            let excited_a = els_a.is_some_and(|e| e.eccentricity > 0.25);
            let bound_b = els_b.is_some_and(|e| e.semi_major_axis > 0.0 && e.eccentricity < 1.0);
            if excited_a || bound_b {
                excited_outer_orbits += 1;
            }
        }
    }
    (inner_survived, excited_outer_orbits)
}

#[test]
fn test_stellar_flyby_periapsis_excites_sedna_orbits_and_captures_disk_around_b_star() {
    let mut app = create_flyby_test_app();
    app.world_mut()
        .resource_mut::<Messages<LoadScenarioEvent>>()
        .write(LoadScenarioEvent(ScenarioPreset::StellarFlybyDiskTheft));
    app.update();

    let disk_init = app.world().resource::<DiskParameters>().clone();
    let count = 1600usize;
    let (mut swarm, outer_disk_count) = seed_flyby_test_disk(&disk_init, count);
    assert!(
        outer_disk_count >= (count * 60) / 100,
        "Extended 65 AU disk must place >= 60% of particles in the 18–65 AU outer disk (got {outer_disk_count}/{count})"
    );

    // Unpause at high warp (500x) and advance across delayed periapsis (~350 yr total).
    // Disable unseeded random hazards and auto-spawned planetesimals for deterministic disk capture.
    app.world_mut()
        .resource_mut::<protostellar::simulation::events::CosmicEventManager>()
        .auto_hazards_enabled = false;
    app.world_mut()
        .resource_mut::<protostellar::simulation::disk::planetesimals::PlanetesimalSpawner>()
        .max_ecs_bodies = 0;
    {
        let mut cfg = app.world_mut().resource_mut::<SimulationConfig>();
        cfg.base_dt_yr = 0.0005;
    }
    {
        let mut tw = app.world_mut().resource_mut::<TimeWarp>();
        tw.is_paused = false;
        tw.multiplier = 500.0;
    }

    let min_star_sep = advance_flyby_swarm_across_periapsis(&mut app, &mut swarm, 1400);

    // 1. Verify B-star swept close to analytical 34 AU periapsis and continued outbound
    let (star_pos, star_vel, b_pos, b_vel, b_mass) = query_flyby_star_kinematics(&mut app);
    let final_sep = (b_pos - star_pos).length();
    assert!(
        (28.0..=40.0).contains(&min_star_sep),
        "Hyperbolic B-star periapsis must fall near 34 AU (got {min_star_sep:.2} AU)"
    );
    assert!(
        final_sep > 95.0,
        "Hyperbolic B-star must continue outbound past periapsis (got {final_sep:.2} AU)"
    );

    // 2. Verify inner embryo survival and outer Sedna/Kuiper eccentricity excitation around Star A
    let (inner_survived, excited_outer_orbits) = count_flyby_surviving_and_excited_bodies(
        &mut app, star_pos, star_vel, b_pos, b_vel, b_mass,
    );
    assert_eq!(
        inner_survived, 2,
        "Both inner rocky embryos must survive on low-eccentricity orbits inside Star A's inner disk"
    );
    assert!(
        excited_outer_orbits >= 2,
        "At least 2 outer Kuiper/Sedna progenitors must be excited onto eccentric/detached or captured orbits (got {excited_outer_orbits})"
    );

    // 3. Verify stolen circumstellar disk particles are gravitationally bound around departing Star B!
    let captured_by_b_star = count_b_star_bound_particles(&swarm, b_pos, b_vel, b_mass);
    assert!(
        captured_by_b_star >= 5,
        "Departing 4.2 M☉ B-star must retain a gravitationally bound stolen disk at high warp (got {captured_by_b_star} bound particles)"
    );
}
