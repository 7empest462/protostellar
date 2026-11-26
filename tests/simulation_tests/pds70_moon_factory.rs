//! Milestone 4 integration tests: PDS 70 — Protoplanets & Circumplanetary Moon-Forming Disks.

use bevy::math::DVec3;
use bevy::prelude::*;

use protostellar::game::phases::{
    GlobalTrophies, LateHeavyBombardmentState, PhaseManager, SystemPhase,
};
use protostellar::game::ui::presets_panel::SCENARIOS;
use protostellar::game::ui::types::UiButtonAction;
use protostellar::rendering::particle_swarm::ParticleSwarmData;
use protostellar::simulation::SimulationPlugin;
use protostellar::simulation::accretion::{
    GiantHostInfo, compute_hill_radius_au, nucleate_circumplanetary_moons_from_swarm,
};
use protostellar::simulation::components::*;
use protostellar::simulation::resources::*;
use protostellar::simulation::scenarios::{
    ActiveScenarioState, LoadScenarioEvent, PDS70_STAR_MASS, PDS70B_A_AU, PDS70C_A_AU,
    PDS70C_MASS_SOLAR, ScenarioPreset, sculpt_pds70_particle_swarm,
};
use protostellar::simulation::serialization::{CelestialBodySave, infer_scenario_preset};
use protostellar::utils::constants::EARTH_MASS_SOLAR;
use protostellar::utils::math::state_vectors_to_orbital_elements;

fn create_pds70_test_app() -> App {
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
fn test_pds70_spawns_resonant_giants_protomoon_and_alma_gap_subdisks() {
    assert!(
        SCENARIOS
            .iter()
            .any(|(a, ..)| *a == UiButtonAction::LoadScenarioPds70MoonFactory),
        "SCENARIOS UI catalog must include LoadScenarioPds70MoonFactory"
    );

    let mut app = create_pds70_test_app();
    app.world_mut()
        .resource_mut::<Messages<LoadScenarioEvent>>()
        .write(LoadScenarioEvent(ScenarioPreset::Pds70MoonFactory));
    app.update();

    assert_eq!(
        app.world().resource::<ActiveScenarioState>().current_preset,
        ScenarioPreset::Pds70MoonFactory
    );
    let disk = app.world().resource::<DiskParameters>();
    assert!((disk.central_star_mass - PDS70_STAR_MASS).abs() < 1e-6);
    assert!((disk.outer_radius_au - 85.0).abs() < 1e-6);

    let mut pds70b_r = 0.0;
    let mut pds70c_ent = None;
    let mut pds70c_r = 0.0;
    let mut protomoon_parent = None;
    {
        let mut q = app
            .world_mut()
            .query::<(Entity, &CelestialBody, &SimPosition, Option<&SatelliteOf>)>();
        for (ent, body, pos, opt_sat) in q.iter(app.world()) {
            if body.name.contains("PDS 70b") {
                pds70b_r = pos.0.length();
            } else if body.name.contains("PDS 70c (Moon-Forming") {
                pds70c_ent = Some(ent);
                pds70c_r = pos.0.length();
            } else if body.name.contains("PDS 70c I") {
                protomoon_parent = opt_sat.map(|s| s.parent);
            }
        }
    }
    assert!((pds70b_r - PDS70B_A_AU).abs() < 0.25);
    assert!((pds70c_r - PDS70C_A_AU).abs() < 0.25);
    assert!(
        pds70c_ent.is_some() && protomoon_parent == pds70c_ent,
        "PDS 70c I (Protomoon) must be a SatelliteOf PDS 70c"
    );

    // Near 2:1 period ratio
    let period_ratio = (pds70c_r / pds70b_r).powf(1.5);
    assert!(
        (1.95..=2.20).contains(&period_ratio),
        "PDS 70b and 70c must be near 2:1 resonance (got {period_ratio:.3})"
    );

    // Verify ALMA double-ring gap & circumplanetary sub-disk particle sculpting
    let count = 2000usize;
    let mut swarm = ParticleSwarmData {
        positions: vec![[0.0; 3]; count],
        velocities: vec![[0.0; 3]; count],
        masses: vec![(0.0005 * EARTH_MASS_SOLAR) as f32; count],
        compositions: vec![Composition::icy(); count],
        temperatures: vec![50.0; count],
        colors: vec![[0.6, 0.85, 1.0, 1.0]; count],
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
    sculpt_pds70_particle_swarm(&mut swarm);

    let c_pos = app
        .world()
        .get::<SimPosition>(pds70c_ent.unwrap())
        .unwrap()
        .0;
    let hill_c = compute_hill_radius_au(PDS70C_A_AU, PDS70C_MASS_SOLAR, PDS70_STAR_MASS);
    let mut inner_ring = 0usize;
    let mut outer_ring = 0usize;
    let mut cpd_c = 0usize;
    for p in &swarm.positions {
        let v = DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
        let r = v.xz().length();
        if (v - c_pos).length() < hill_c * 0.40 {
            cpd_c += 1;
        } else if r <= 17.5 {
            inner_ring += 1;
        } else if r >= 43.5 {
            outer_ring += 1;
        }
    }
    assert!(
        inner_ring >= 250,
        "Inner ring must be populated ({inner_ring})"
    );
    assert!(
        outer_ring >= 1000,
        "Outer 44–85 AU ring must be populated ({outer_ring})"
    );
    assert!(
        cpd_c >= 180,
        "PDS 70c Hill sphere must host a resolved circumplanetary sub-disk ({cpd_c})"
    );

    // Preset inference check
    let mock_save: CelestialBodySave = serde_json::from_value(serde_json::json!({
        "name": "PDS 70c (Moon-Forming Giant)",
        "body_type": BodyType::GasGiant,
        "position": [34.3, 0.0, 0.0],
        "velocity": [0.0, 0.0, 1.0],
        "mass": PDS70C_MASS_SOLAR,
        "radius": 0.0006,
        "temperature": 950.0,
        "luminosity": 0.0,
        "composition": Composition::solar_gas(),
        "spin": SpinState::default()
    }))
    .expect("PDS 70 save JSON must deserialize");
    assert_eq!(
        infer_scenario_preset(&[mock_save]),
        ScenarioPreset::Pds70MoonFactory
    );
}

#[test]
fn test_pds70_multi_century_resonant_stability_and_organic_exomoon_nucleation() {
    let mut app = create_pds70_test_app();
    app.world_mut()
        .resource_mut::<Messages<LoadScenarioEvent>>()
        .write(LoadScenarioEvent(ScenarioPreset::Pds70MoonFactory));
    app.update();

    {
        let mut cfg = app.world_mut().resource_mut::<SimulationConfig>();
        cfg.base_dt_yr = 0.0005;
    }
    {
        let mut tw = app.world_mut().resource_mut::<TimeWarp>();
        tw.is_paused = false;
        tw.multiplier = 500.0;
    }

    // Advance ~150 years (~1 full orbit of PDS 70b and >0.6 orbits of PDS 70c)
    for _ in 0..600 {
        app.update();
    }

    let (star_pos, star_vel, pds70b_info, pds70c_info, moon_exists) = {
        let mut q = app.world_mut().query::<(
            Entity,
            &CelestialBody,
            &SimPosition,
            &SimVelocity,
            &Mass,
            &Radius,
            Option<&CentralStar>,
            Option<&SatelliteOf>,
        )>();
        let mut sp = DVec3::ZERO;
        let mut sv = DVec3::ZERO;
        let mut b_info = None;
        let mut c_info = None;
        let mut has_moon = false;
        for (ent, body, pos, vel, mass, rad, opt_star, opt_sat) in q.iter(app.world()) {
            if opt_star.is_some() {
                sp = pos.0;
                sv = vel.0;
            } else if body.name.contains("PDS 70b") {
                b_info = Some((pos.0, vel.0, mass.0));
            } else if body.name.contains("PDS 70c (Moon-Forming") {
                c_info = Some((ent, body.name.clone(), pos.0, vel.0, mass.0, rad.0));
            } else if body.name.contains("PDS 70c I") && opt_sat.is_some() {
                has_moon = true;
            }
        }
        (sp, sv, b_info, c_info, has_moon)
    };
    let (b_pos, b_vel, b_mass) = pds70b_info.expect("PDS 70b must survive");
    let b_els = state_vectors_to_orbital_elements(
        b_pos - star_pos,
        b_vel - star_vel,
        PDS70_STAR_MASS,
        b_mass,
    )
    .expect("PDS 70b orbital elements must be valid");
    let pds70b_e = b_els.eccentricity;
    let (c_ent, c_name, c_pos, c_vel, c_mass, c_rad) = pds70c_info.expect("PDS 70c must survive");
    let c_els = state_vectors_to_orbital_elements(
        c_pos - star_pos,
        c_vel - star_vel,
        PDS70_STAR_MASS,
        c_mass,
    )
    .expect("PDS 70c orbital elements must be valid");

    assert!(
        pds70b_e < 0.15 && c_els.eccentricity < 0.15,
        "PDS 70b (e={pds70b_e:.3}) and 70c (e={:.3}) must remain stably resonant",
        c_els.eccentricity
    );
    assert!(
        moon_exists,
        "PDS 70c I protomoon must remain bound to PDS 70c"
    );

    // Verify PDS 70c's sculpted circumplanetary sub-disk nucleates a new organic SatelliteOf exomoon
    let count = 600usize;
    let mut swarm = ParticleSwarmData {
        positions: vec![[0.0; 3]; count],
        velocities: vec![[0.0; 3]; count],
        masses: vec![(0.0005 * EARTH_MASS_SOLAR) as f32; count],
        compositions: vec![Composition::icy(); count],
        temperatures: vec![90.0; count],
        colors: vec![[0.6, 0.85, 1.0, 1.0]; count],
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
    sculpt_pds70_particle_swarm(&mut swarm);
    // Shift sub-disk particles to PDS 70c's current post-orbit position
    let orig_c = DVec3::new(
        PDS70C_A_AU * protostellar::simulation::scenarios::PDS70C_PHI.cos(),
        0.0,
        PDS70C_A_AU * protostellar::simulation::scenarios::PDS70C_PHI.sin(),
    );
    let delta_c = c_pos - orig_c;
    for p in &mut swarm.positions {
        let v = DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
        if (v - orig_c).length() < 2.0 {
            let shifted = v + delta_c;
            *p = [shifted.x as f32, shifted.y as f32, shifted.z as f32];
        }
    }

    let hill_c = compute_hill_radius_au((c_pos - star_pos).length(), c_mass, PDS70_STAR_MASS);
    let mut hosts = vec![GiantHostInfo {
        entity: c_ent,
        name: c_name,
        pos: c_pos,
        vel: c_vel,
        mass: c_mass,
        radius: c_rad,
        hill_radius_au: hill_c,
        existing_moons: 1,
        existing_moon_radii: vec![0.012],
    }];
    let disk_params = app.world().resource::<DiskParameters>().clone();
    let newly_spawned = {
        let mut commands = app.world_mut().commands();
        nucleate_circumplanetary_moons_from_swarm(
            &mut commands,
            &mut swarm,
            &mut hosts,
            &disk_params,
            150.0,
        )
    };
    app.update();
    assert!(
        !newly_spawned.is_empty(),
        "PDS 70c's circumplanetary sub-disk must organically nucleate a new SatelliteOf exomoon"
    );
}
