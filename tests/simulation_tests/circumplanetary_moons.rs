//! Milestone 3 integration tests: Circumplanetary Sub-Disks & Organic Exomoon Formation.

use bevy::math::DVec3;
use bevy::prelude::*;
use std::f64::consts::PI;

use protostellar::rendering::particle_swarm::{
    ParticleIntegrationParams, ParticleSwarmData, integrate_particles_and_collect_accretions,
};
use protostellar::simulation::accretion::{
    GiantHostInfo, compute_hill_radius_au, find_circumplanetary_host_for_clump, is_giant_cpd_host,
    nucleate_circumplanetary_moons_from_swarm,
};
use protostellar::simulation::components::*;
use protostellar::simulation::resources::DiskParameters;
use protostellar::utils::constants::{
    EARTH_MASS_SOLAR, EARTH_RADIUS_AU, G_ASTRO, JUPITER_MASS_SOLAR,
};

#[test]
fn test_circumplanetary_subdisk_circularizes_inside_hill_sphere_without_swallowing() {
    let mut world = World::new();
    let giant_mass = 3.0 * JUPITER_MASS_SOLAR;
    let giant_r_au = 20.0_f64;
    let giant_pos = DVec3::new(giant_r_au, 0.0, 0.0);
    let giant_vel = DVec3::new(0.0, 0.0, (G_ASTRO * 1.0 / giant_r_au).sqrt());
    let giant_ent = world
        .spawn((
            CelestialBody {
                name: "Proto-Jupiter".to_string(),
                body_type: BodyType::GasGiant,
            },
            Mass(giant_mass),
            SimPosition(giant_pos),
            SimVelocity(giant_vel),
            Radius(EARTH_RADIUS_AU * 11.2),
        ))
        .id();

    let hill_r = compute_hill_radius_au(giant_r_au, giant_mass, 1.0);
    assert!(
        hill_r > 1.5,
        "3 M_Jup giant at 20 AU must have R_Hill ~ 2.0 AU (got {hill_r:.3} AU)"
    );

    // Seed 64 slightly eccentric / inclined circumplanetary dust particles inside 0.08..0.35 R_Hill
    let count = 64usize;
    let mut positions = Vec::with_capacity(count);
    let mut velocities = Vec::with_capacity(count);
    for i in 0..count {
        let phi = (i as f64 / count as f64) * 2.0 * PI;
        let d = hill_r * (0.08 + 0.25 * (i as f64 / count as f64));
        let v_circ = (G_ASTRO * giant_mass / d).sqrt();
        let (sin_p, cos_p) = phi.sin_cos();
        let pos = giant_pos + DVec3::new(d * cos_p, 0.04 * d * (i as f64).sin(), d * sin_p);
        // Perturb velocity with 25% radial eccentricity so viscous circularization has real work to do
        let v_rel = DVec3::new(-v_circ * sin_p + 0.25 * v_circ * cos_p, 0.0, v_circ * cos_p);
        let vel = giant_vel + v_rel;
        positions.push([pos.x as f32, pos.y as f32, pos.z as f32]);
        velocities.push([vel.x as f32, vel.y as f32, vel.z as f32]);
    }

    let mut swarm = ParticleSwarmData {
        positions,
        velocities,
        masses: vec![1e-8_f32; count],
        compositions: vec![Composition::icy(); count],
        temperatures: vec![70.0_f32; count],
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

    let disk_params = DiskParameters {
        central_star_mass: 1.0,
        inner_radius_au: 0.4,
        outer_radius_au: 50.0,
        disk_mass: 0.02,
        ..Default::default()
    };

    // Integrate 12 steps while holding giant at its instantaneous orbital arc
    let dt = 0.05_f32;
    let mut cur_giant_pos = giant_pos;
    for _ in 0..12 {
        let massive_bodies = [(giant_ent, cur_giant_pos, giant_mass, BodyType::GasGiant)];
        let params = ParticleIntegrationParams {
            star_pos_f32: [0.0, 0.0, 0.0],
            star_m: 1.0,
            g_const: G_ASTRO as f32,
            shockwave_r: 0.0,
            enable_gas_drag: true,
            gas_scale: 1.0,
            star_is_ignited: true,
            quasar_blown_out: false,
            tractor_pos_mass: [0.0; 4],
            speed_mult: 10.0,
            visual_flow_dt: dt,
            gpu_active: false,
            lhb_active: false,
            lhb_resonance: false,
            disk_params: &disk_params,
            massive_bodies: &massive_bodies,
            base_mass: 1e-8,
        };
        let _ = integrate_particles_and_collect_accretions(&mut swarm, &params);
        cur_giant_pos += giant_vel * f64::from(dt);
    }

    let mut surviving_prograde = 0usize;
    for i in 0..count {
        if swarm.masses[i] <= 0.0 {
            continue;
        }
        let p = DVec3::new(
            f64::from(swarm.positions[i][0]),
            f64::from(swarm.positions[i][1]),
            f64::from(swarm.positions[i][2]),
        );
        let v = DVec3::new(
            f64::from(swarm.velocities[i][0]),
            f64::from(swarm.velocities[i][1]),
            f64::from(swarm.velocities[i][2]),
        );
        let r_rel = p - cur_giant_pos;
        let v_rel = v - giant_vel;
        let d = r_rel.length();
        // Cross product Y-component < 0 corresponds to prograde CCW in XZ (`x=cos, z=sin, vx=-sin, vz=cos`)
        let lz = r_rel.x * v_rel.z - r_rel.z * v_rel.x;
        if d > EARTH_RADIUS_AU * 11.2 * 2.6 && d < hill_r * 0.55 && lz > 0.0 {
            surviving_prograde += 1;
        }
    }

    assert!(
        surviving_prograde >= 40,
        "Giant planet must retain a prograde circumplanetary sub-disk outside 2.6 R_p instead of swallowing all Hill-sphere dust (got {surviving_prograde}/{count})"
    );
}

#[test]
fn test_organic_exomoon_nucleation_spawns_satellite_of_outside_roche_limit() {
    let mut app = App::new();
    let giant_mass = 5.0 * JUPITER_MASS_SOLAR;
    let giant_rad = EARTH_RADIUS_AU * 12.0;
    let giant_pos = DVec3::new(34.0, 0.0, 0.0);
    let giant_vel = DVec3::new(0.0, 0.0, (G_ASTRO * 0.8 / 34.0).sqrt());
    let giant_ent = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "PDS 70c (Protoplanet)".to_string(),
                body_type: BodyType::GasGiant,
            },
            Mass(giant_mass),
            Radius(giant_rad),
            SimPosition(giant_pos),
            SimVelocity(giant_vel),
        ))
        .id();

    assert!(is_giant_cpd_host(giant_mass, BodyType::GasGiant));
    assert!(!is_giant_cpd_host(
        EARTH_MASS_SOLAR,
        BodyType::TerrestrialPlanet
    ));

    let hill_r = compute_hill_radius_au(34.0, giant_mass, 0.8);
    let mut hosts = vec![GiantHostInfo {
        entity: giant_ent,
        name: "PDS 70c (Protoplanet)".to_string(),
        pos: giant_pos,
        vel: giant_vel,
        mass: giant_mass,
        radius: giant_rad,
        hill_radius_au: hill_r,
        existing_moons: 0,
        existing_moon_radii: Vec::new(),
    }];

    // Verify Roche exclusion rejects clumps inside 2.6 R_planet and accepts clumps in 2.6 R_p .. 0.40 R_Hill
    let too_close = giant_pos + DVec3::new(giant_rad * 1.8, 0.0, 0.0);
    assert!(find_circumplanetary_host_for_clump(too_close, &hosts).is_none());
    let safe_annulus = giant_pos + DVec3::new(hill_r * 0.15, 0.0, 0.0);
    assert!(find_circumplanetary_host_for_clump(safe_annulus, &hosts).is_some());

    // Seed a dense circumplanetary ring of 24 particles at 0.15 R_Hill around PDS 70c
    let count = 24usize;
    let mut positions = Vec::with_capacity(count);
    let mut velocities = Vec::with_capacity(count);
    for i in 0..count {
        let phi = (i as f64 / count as f64) * 0.35; // concentrated overdensity clump
        let d = hill_r * 0.15;
        let v_c = (G_ASTRO * giant_mass / d).sqrt();
        let (sin_p, cos_p) = phi.sin_cos();
        let p = giant_pos + DVec3::new(d * cos_p, 0.0, d * sin_p);
        let v = giant_vel + DVec3::new(-v_c * sin_p, 0.0, v_c * cos_p);
        positions.push([p.x as f32, p.y as f32, p.z as f32]);
        velocities.push([v.x as f32, v.y as f32, v.z as f32]);
    }
    let mut swarm = ParticleSwarmData {
        positions,
        velocities,
        masses: vec![(0.0006 * EARTH_MASS_SOLAR) as f32; count],
        compositions: vec![Composition::icy(); count],
        temperatures: vec![55.0_f32; count],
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

    let disk_params = DiskParameters {
        central_star_mass: 0.8,
        inner_radius_au: 0.4,
        outer_radius_au: 85.0,
        disk_mass: 0.02,
        ..Default::default()
    };

    let spawned = {
        let mut commands = app.world_mut().commands();
        nucleate_circumplanetary_moons_from_swarm(
            &mut commands,
            &mut swarm,
            &mut hosts,
            &disk_params,
            50.0,
        )
    };
    app.update();

    assert_eq!(
        spawned.len(),
        1,
        "Dense circumplanetary sub-disk overdensity must nucleate an organic exomoon"
    );
    let (moon_ent, ref moon_name) = spawned[0];
    assert!(moon_name.contains("PDS 70c I (Exomoon)"));

    let moon_body = app.world().get::<CelestialBody>(moon_ent).unwrap();
    let moon_sat = app.world().get::<SatelliteOf>(moon_ent).unwrap();
    let moon_pos = app.world().get::<SimPosition>(moon_ent).unwrap().0;
    let moon_vel = app.world().get::<SimVelocity>(moon_ent).unwrap().0;

    assert_eq!(moon_body.body_type, BodyType::Moon);
    assert_eq!(moon_sat.parent, giant_ent);
    assert!(moon_sat.semi_major_axis_au > giant_rad * 2.6);
    assert!(moon_sat.semi_major_axis_au < hill_r * 0.40);

    // Verify 1:1 prograde Keplerian velocity around PDS 70c
    let rel_p = moon_pos - giant_pos;
    let rel_v = moon_vel - giant_vel;
    let expected_v = (G_ASTRO * giant_mass / rel_p.length()).sqrt();
    assert!(
        (rel_v.length() - expected_v).abs() / expected_v < 1e-4,
        "Nucleated exomoon must have exact 1:1 Keplerian circular velocity around its host giant"
    );
    assert!(
        rel_p.x * rel_v.z - rel_p.z * rel_v.x > 0.0,
        "Nucleated exomoon orbit must be prograde"
    );
}

#[test]
fn test_circumplanetary_subdisk_is_shielded_from_stellar_ignition_shockwave() {
    let mut world = World::new();
    let giant_mass = 4.0 * JUPITER_MASS_SOLAR;
    let giant_r_au = 20.0_f64;
    let giant_pos = DVec3::new(giant_r_au, 0.0, 0.0);
    let giant_vel = DVec3::new(0.0, 0.0, (G_ASTRO * 1.0 / giant_r_au).sqrt());
    let giant_ent = world
        .spawn((
            CelestialBody {
                name: "Shielded Gas Giant".to_string(),
                body_type: BodyType::GasGiant,
            },
            Mass(giant_mass),
            SimPosition(giant_pos),
            SimVelocity(giant_vel),
            Radius(EARTH_RADIUS_AU * 12.0),
        ))
        .id();

    let hill_r = compute_hill_radius_au(giant_r_au, giant_mass, 1.0);
    let count = 48usize;
    let mut positions = Vec::with_capacity(count);
    let mut velocities = Vec::with_capacity(count);
    for i in 0..count {
        let phi = (i as f64 / count as f64) * 2.0 * PI;
        let d = hill_r * (0.12 + 0.45 * (i as f64 / count as f64)); // spans 0.12..0.57 R_Hill
        let v_c = (G_ASTRO * giant_mass / d).sqrt();
        let (sp, cp) = phi.sin_cos();
        let p = giant_pos + DVec3::new(d * cp, 0.0, d * sp);
        let v = giant_vel + DVec3::new(-v_c * sp, 0.0, v_c * cp);
        positions.push([p.x as f32, p.y as f32, p.z as f32]);
        velocities.push([v.x as f32, v.y as f32, v.z as f32]);
    }
    let mut swarm = ParticleSwarmData {
        positions,
        velocities,
        masses: vec![1e-8_f32; count],
        compositions: vec![Composition::icy(); count],
        temperatures: vec![75.0_f32; count],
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
    let disk_params = DiskParameters {
        central_star_mass: 1.0,
        inner_radius_au: 0.4,
        outer_radius_au: 60.0,
        disk_mass: 0.02,
        ..Default::default()
    };

    // Sweep a strong stellar ignition shockwave (shockwave_r = 40 AU) directly across the giant at 20 AU!
    let dt = 0.05_f32;
    let mut cur_pos = giant_pos;
    for _ in 0..10 {
        let massive_bodies = [(giant_ent, cur_pos, giant_mass, BodyType::GasGiant)];
        let params = ParticleIntegrationParams {
            star_pos_f32: [0.0, 0.0, 0.0],
            star_m: 1.0,
            g_const: G_ASTRO as f32,
            shockwave_r: 40.0,
            enable_gas_drag: true,
            gas_scale: 1.0,
            star_is_ignited: true,
            quasar_blown_out: false,
            tractor_pos_mass: [0.0; 4],
            speed_mult: 10.0,
            visual_flow_dt: dt,
            gpu_active: false,
            lhb_active: false,
            lhb_resonance: false,
            disk_params: &disk_params,
            massive_bodies: &massive_bodies,
            base_mass: 1e-8,
        };
        let _ = integrate_particles_and_collect_accretions(&mut swarm, &params);
        cur_pos += giant_vel * f64::from(dt);
    }

    let retained = (0..count)
        .filter(|&i| {
            swarm.masses[i] > 0.0
                && (DVec3::new(
                    f64::from(swarm.positions[i][0]),
                    f64::from(swarm.positions[i][1]),
                    f64::from(swarm.positions[i][2]),
                ) - cur_pos)
                    .length()
                    < hill_r * 0.85
        })
        .count();
    assert!(
        retained >= 38,
        "Captured circumplanetary sub-disk dust must stay shielded inside the giant's Hill sphere even when a stellar shockwave sweeps past (retained {retained}/{count})"
    );
}
