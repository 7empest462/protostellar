use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::game::audio::{
    CosmicAudioHandles, CosmicAudioState, GwChirpSynthState, build_gw_coalescence_ringdown_wav,
    build_gw_inspiral_loop_wav, compute_ringdown_qnm_freq_hz, map_gw_frequency_to_audible_hz,
    update_live_gw_chirp_audio_system,
};
use protostellar::rendering::effects::kilonova::{KilonovaPool, update_kilonova_effects};
use protostellar::rendering::effects::supernova::{
    SupernovaDebrisPool, SupernovaType, update_supernova_explosions,
};
use protostellar::simulation::accretion::RocheLobeOverflow;
use protostellar::simulation::components::*;
use protostellar::simulation::relativity::{
    CompactMergerKind, GravitationalWaveMergerEvent, KerrBlackHole, RelativisticState,
    RelativityConfig, calculate_gw_frequency, calculate_kerr_isco_radius,
    update_relativity_evolution,
};
use protostellar::simulation::resources::{DiskParameters, SimTime, SimulationConfig};
use protostellar::simulation::scenarios::{
    ActiveScenarioState, ScenarioPreset, is_empty_swarm_preset, scenario_preset_camera_pose,
    spawn_binary_white_dwarf_type_ia_scenario, spawn_ns_bh_merger_scenario,
};
use protostellar::utils::constants::CHANDRASEKHAR_LIMIT_SOLAR;

#[test]
fn binary_white_dwarf_type_ia_scenario_spawns_roche_pair_and_detonates_zero_remnant() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<SimTime>()
        .init_resource::<SimulationConfig>()
        .init_resource::<RelativityConfig>()
        .init_resource::<SupernovaDebrisPool>()
        .init_resource::<KilonovaPool>()
        .insert_resource(ActiveScenarioState {
            current_preset: ScenarioPreset::BinaryWhiteDwarfTypeIa,
            ..default()
        })
        .add_message::<GravitationalWaveMergerEvent>()
        .add_message::<SupernovaEvent>()
        .add_systems(
            Update,
            (
                update_relativity_evolution,
                update_supernova_explosions,
                update_kilonova_effects,
            )
                .chain(),
        );

    let mut disk = DiskParameters::default();
    let (primary_ent, donor_ent) = {
        let mut cmds = app.world_mut().commands();
        spawn_binary_white_dwarf_type_ia_scenario(&mut cmds, &mut disk)
    };
    app.world_mut().flush();

    let m1 = app.world().entity(primary_ent).get::<Mass>().unwrap().0;
    let m2 = app.world().entity(donor_ent).get::<Mass>().unwrap().0;
    let r1 = app.world().entity(primary_ent).get::<Radius>().unwrap().0;
    let r2 = app.world().entity(donor_ent).get::<Radius>().unwrap().0;
    assert!(
        m1 + m2 > CHANDRASEKHAR_LIMIT_SOLAR,
        "Double-degenerate WD total mass ({}) must exceed Chandrasekhar limit",
        m1 + m2
    );
    assert!(
        app.world()
            .entity(donor_ent)
            .contains::<RocheLobeOverflow>(),
        "Donor WD must actively overflow its Roche lobe"
    );

    // Move donor WD right inside physical contact radius to trigger dynamical Type Ia detonation
    let contact_pos = DVec3::new((r1 + r2) * 0.88, 0.0, 0.0);
    app.world_mut()
        .entity_mut(donor_ent)
        .get_mut::<SimPosition>()
        .unwrap()
        .0 = contact_pos;
    app.world_mut().resource_mut::<SimTime>().current_dt_yr = 1e-4;

    app.update();

    // Both white dwarfs must be completely unbound (despawned — zero remnant core)
    assert!(
        app.world().get_entity(primary_ent).is_err(),
        "Primary WD must be completely disrupted (zero remnant core)"
    );
    assert!(
        app.world().get_entity(donor_ent).is_err(),
        "Donor WD must be completely disrupted"
    );

    let gw_msgs: Vec<_> = app
        .world()
        .resource::<Messages<GravitationalWaveMergerEvent>>()
        .iter_current_update_messages()
        .cloned()
        .collect();
    assert_eq!(gw_msgs.len(), 1);
    assert_eq!(
        gw_msgs[0].merger_kind,
        CompactMergerKind::BinaryWhiteDwarfTypeIa
    );
    assert_eq!(gw_msgs[0].remnant_mass_solar, 0.0);
    assert!(gw_msgs[0].is_type_ia_detonation());

    let sn_pool = app.world().resource::<SupernovaDebrisPool>();
    assert_eq!(
        sn_pool.explosions.len(),
        1,
        "Type Ia merger must trigger SupernovaDebrisPool explosion"
    );
    assert_eq!(sn_pool.explosions[0].explosion_type, SupernovaType::TypeIa);
    assert!(
        app.world().resource::<KilonovaPool>().instances.is_empty(),
        "Type Ia detonation must render as SupernovaType::TypeIa rather than duplicate Kilonova"
    );
}

#[test]
fn ns_bh_merger_scenario_tidally_disrupts_outside_isco_with_kilonova_and_bh_growth() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<SimTime>()
        .init_resource::<SimulationConfig>()
        .init_resource::<RelativityConfig>()
        .init_resource::<KilonovaPool>()
        .insert_resource(ActiveScenarioState {
            current_preset: ScenarioPreset::NeutronStarBlackHoleMerger,
            ..default()
        })
        .add_message::<GravitationalWaveMergerEvent>()
        .add_systems(
            Update,
            (update_relativity_evolution, update_kilonova_effects).chain(),
        );

    let mut disk = DiskParameters::default();
    let (bh_ent, ns_ent) = {
        let mut cmds = app.world_mut().commands();
        spawn_ns_bh_merger_scenario(&mut cmds, &mut disk)
    };
    app.world_mut().flush();

    let m_bh_init = app.world().entity(bh_ent).get::<Mass>().unwrap().0;
    let m_ns = app.world().entity(ns_ent).get::<Mass>().unwrap().0;
    let r_ns = app.world().entity(ns_ent).get::<Radius>().unwrap().0;
    let kerr = *app.world().entity(bh_ent).get::<KerrBlackHole>().unwrap();
    assert!(kerr.spin_param > 0.80, "Kerr BH must be rapidly spinning");
    assert!(
        app.world().entity(ns_ent).contains::<RocheLobeOverflow>(),
        "NS must stream tidal accretion plasma into the Kerr BH"
    );

    // Verify tidal disruption occurs outside prograde Kerr ISCO
    let r_isco = calculate_kerr_isco_radius(m_bh_init + m_ns, kerr.spin_param);
    let r_tidal = r_ns * (2.0 * m_bh_init / m_ns).cbrt() * 1.45;
    assert!(
        r_tidal > r_isco,
        "Spinning 7.5 M☉ Kerr BH must tidally disrupt 1.45 M☉ NS outside ISCO (r_tidal={r_tidal:.3e} > r_isco={r_isco:.3e})"
    );

    // Move NS just inside tidal disruption radius (still outside ISCO!)
    let disrupt_r = f64::midpoint(r_isco, r_tidal);
    app.world_mut()
        .entity_mut(ns_ent)
        .get_mut::<SimPosition>()
        .unwrap()
        .0 = DVec3::new(disrupt_r, 0.0, 0.0);
    app.world_mut().resource_mut::<SimTime>().current_dt_yr = 1e-6;

    app.update();

    // Companion NS despawned; Kerr BH survives and grows in mass
    assert!(app.world().get_entity(ns_ent).is_err());
    let m_bh_final = app.world().entity(bh_ent).get::<Mass>().unwrap().0;
    assert!(
        m_bh_final > m_bh_init + 0.9 && m_bh_final < m_bh_init + m_ns,
        "Kerr BH must grow via NS accretion while losing GW + tidal ejecta mass (init={m_bh_init}, final={m_bh_final})"
    );

    let gw_msgs: Vec<_> = app
        .world()
        .resource::<Messages<GravitationalWaveMergerEvent>>()
        .iter_current_update_messages()
        .cloned()
        .collect();
    assert_eq!(gw_msgs.len(), 1);
    assert_eq!(
        gw_msgs[0].merger_kind,
        CompactMergerKind::NeutronStarBlackHole
    );
    assert!(gw_msgs[0].produces_kilonova());

    let kn_pool = app.world().resource::<KilonovaPool>();
    assert_eq!(
        kn_pool.instances.len(),
        1,
        "NS-BH tidal disruption must launch a kilonova + short-GRB instance"
    );
    assert!(kn_pool.instances[0].is_ns_merger);
    assert!(!kn_pool.instances[0].is_bbh_merger);
}

#[test]
fn gw_chirp_frequency_monotonicity_and_live_synth_schedule() {
    // 1. Strict monotonicity of audible GW chirp pitch as orbital separation shrinks
    let separations_au = [5.0e-3, 1.0e-3, 2.0e-4, 5.0e-5, 1.0e-5, 1.0e-6, 3.0e-7];
    let mut prev_audible = 0.0_f32;
    let mut prev_f_gw = 0.0_f64;
    for a_au in separations_au {
        let (_, f_gw) = calculate_gw_frequency(8.95, a_au);
        let audible = map_gw_frequency_to_audible_hz(f_gw);
        assert!(
            f_gw > prev_f_gw,
            "GW frequency must increase monotonically as separation shrinks"
        );
        assert!(
            audible > prev_audible,
            "Audible GW chirp pitch must sweep monotonically upward ({audible} > {prev_audible})"
        );
        prev_f_gw = f_gw;
        prev_audible = audible;
    }

    // 2. Valid RIFF/WAVE stereo synthesis for live loop and coalescence ringdown
    let loop_wav = build_gw_inspiral_loop_wav(22_050);
    assert_eq!(&loop_wav[0..4], b"RIFF");
    assert_eq!(&loop_wav[8..12], b"WAVE");
    assert!(loop_wav.len() > 44_000);

    let qnm_hz = compute_ringdown_qnm_freq_hz(8.6, 0.88);
    assert!((180.0..=760.0).contains(&qnm_hz));
    let chirp_wav = build_gw_coalescence_ringdown_wav(22_050, 120.0, 560.0, qnm_hz, false);
    assert_eq!(&chirp_wav[0..4], b"RIFF");
    assert!(chirp_wav.len() > 44_000);
    let type_ia_wav = build_gw_coalescence_ringdown_wav(22_050, 95.0, 320.0, 320.0, true);
    assert_eq!(&type_ia_wav[0..4], b"RIFF");

    // 3. Real Bevy ECS schedule check (catches any B0001 query conflicts)
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<CosmicAudioState>()
        .init_resource::<CosmicAudioHandles>()
        .init_resource::<GwChirpSynthState>()
        .add_message::<GravitationalWaveMergerEvent>()
        .add_systems(Update, update_live_gw_chirp_audio_system);

    let binary_ent = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Inspiral Binary".to_string(),
                body_type: BodyType::NeutronStar,
            },
            Mass(1.45),
            RelativisticState::compact_binary(7.5, 1.45, 4.0e-5, 0.1),
        ))
        .id();

    app.update();
    let f1 = app.world().resource::<GwChirpSynthState>().audible_freq_hz;
    assert!(app.world().resource::<GwChirpSynthState>().active);

    // Tighten orbit -> live synth pitch must sweep upward
    *app.world_mut()
        .entity_mut(binary_ent)
        .get_mut::<RelativisticState>()
        .unwrap() = RelativisticState::compact_binary(7.5, 1.45, 5.0e-6, 0.04);
    app.update();
    let f2 = app.world().resource::<GwChirpSynthState>().audible_freq_hz;
    assert!(f2 > f1, "Live GW synth must sweep upward ({f2} > {f1})");

    // Emit merger event -> ringdown timer activates
    app.world_mut().write_message(GravitationalWaveMergerEvent {
        primary_entity: binary_ent,
        companion_entity: Entity::PLACEHOLDER,
        merged_entity: binary_ent,
        position: DVec3::ZERO,
        remnant_mass_solar: 8.6,
        radiated_gw_mass_solar: 0.24,
        peak_gw_frequency_hz: 920.0,
        remnant_type: BodyType::BlackHole,
        merger_kind: CompactMergerKind::NeutronStarBlackHole,
    });
    app.update();
    let synth = app.world().resource::<GwChirpSynthState>();
    assert!(synth.ringdown_timer > 0.0);
    assert_eq!(
        synth.last_merger_kind,
        Some(CompactMergerKind::NeutronStarBlackHole)
    );
}

#[test]
fn m18_scenarios_survive_real_time_orbits_without_instant_collision_merger() {
    use protostellar::simulation::accretion::{
        CollisionBounceEvent, MoonFormationEvent, RocheDisruptionEvent, TidalDisruptionEvent,
        events::AccretionMergeEvent, process_accretion_and_collisions,
    };
    use protostellar::simulation::resources::{PlayerInteractionState, TimeWarp};

    for is_ns_bh in [false, true] {
        let mut app = App::new();
        let tw = TimeWarp {
            multiplier: TimeWarp::SPEED_REAL_TIME,
            ..default()
        };
        let st = SimTime {
            current_dt_yr: 1.0 / (60.0 * TimeWarp::SECONDS_PER_YEAR),
            ..default()
        };

        app.add_plugins(MinimalPlugins)
            .insert_resource(st)
            .insert_resource(tw)
            .init_resource::<SimulationConfig>()
            .init_resource::<RelativityConfig>()
            .init_resource::<PlayerInteractionState>()
            .add_message::<AccretionMergeEvent>()
            .add_message::<MoonFormationEvent>()
            .add_message::<CollisionBounceEvent>()
            .add_message::<RocheDisruptionEvent>()
            .add_message::<TidalDisruptionEvent>()
            .add_message::<GravitationalWaveMergerEvent>()
            .add_message::<SupernovaEvent>()
            .add_systems(
                Update,
                (
                    process_accretion_and_collisions,
                    update_relativity_evolution,
                )
                    .chain(),
            );

        let mut disk = DiskParameters::default();
        let (primary_ent, companion_ent) = {
            let mut cmds = app.world_mut().commands();
            if is_ns_bh {
                spawn_ns_bh_merger_scenario(&mut cmds, &mut disk)
            } else {
                spawn_binary_white_dwarf_type_ia_scenario(&mut cmds, &mut disk)
            }
        };
        app.world_mut().flush();

        // Advance 60 frames (~1 real-time second): neither binary may merge instantaneously!
        for _ in 0..60 {
            app.update();
        }

        assert!(
            app.world().get_entity(primary_ent).is_ok(),
            "Primary compact body must remain alive after 60 real-time frames"
        );
        assert!(
            app.world().get_entity(companion_ent).is_ok(),
            "Companion compact body must remain alive and orbiting after 60 real-time frames"
        );
    }
}

#[test]
fn m18_scenario_presets_expose_metadata_and_camera_poses() {
    for preset in [
        ScenarioPreset::BinaryWhiteDwarfTypeIa,
        ScenarioPreset::NeutronStarBlackHoleMerger,
    ] {
        assert_ne!(preset.display_name(), "");
        assert_ne!(preset.description(), "");
        assert_ne!(preset.save_slot_slug(), "");
        assert_ne!(preset.short_label(), "");
        assert!(is_empty_swarm_preset(preset, 0.0));
        let (dist, _, _) = scenario_preset_camera_pose(preset);
        assert!(dist > 0.0 && dist < 0.01);
    }
}

#[test]
fn m18_compact_kepler_orbit_stays_bound_below_1e5_au() {
    use protostellar::simulation::physics::kepler_drift_body;
    use protostellar::utils::constants::G_ASTRO;

    let m_bh = 9.0;
    let m_ns = 1.4;
    let r0 = 5.0e-6; // Below the old 1e-5 AU bailout floor!
    let v_circ = (G_ASTRO * (m_bh + m_ns) / r0).sqrt();
    let mut pos = DVec3::new(r0, 0.0, 0.0);
    let mut vel = DVec3::new(0.0, 0.0, v_circ);
    let dt_yr = 1.0e-10;

    for _ in 0..50 {
        kepler_drift_body(&mut pos, &mut vel, DVec3::ZERO, m_bh, m_ns, dt_yr);
    }

    let r_final = pos.length();
    assert!(
        (r_final - r0).abs() / r0 < 1e-4,
        "Compact NS-BH orbit at 5e-6 AU must stay circular & bound under Kepler drift (r0={r0}, r_final={r_final})"
    );
}

#[test]
fn m18_post_merger_lone_star_zeroes_gw_chirp_strain() {
    use protostellar::simulation::resources::TimeWarp;

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(SimTime {
            current_dt_yr: 1.0e-6,
            ..default()
        })
        .insert_resource(TimeWarp::default())
        .init_resource::<SimulationConfig>()
        .init_resource::<RelativityConfig>()
        .add_message::<GravitationalWaveMergerEvent>()
        .add_message::<SupernovaEvent>()
        .add_systems(Update, update_relativity_evolution);

    let survivor = app
        .world_mut()
        .spawn((
            CentralStar,
            CelestialBody {
                name: "Remnant BH".into(),
                body_type: BodyType::BlackHole,
            },
            Mass(10.0),
            Radius(2.0e-7),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
            SimAcceleration(DVec3::ZERO),
            Temperature(10.0),
            Luminosity(0.0),
            Composition::metal_rich(),
            RelativisticState {
                gw_frequency_hz: 420.0,
                gw_strain: 1.0e-18,
                gw_luminosity_watts: 1.0e48,
                ..default()
            },
        ))
        .id();

    app.update();

    let rel = app.world().get::<RelativisticState>(survivor).unwrap();
    assert_eq!(
        rel.gw_frequency_hz, 0.0,
        "Surviving lone remnant must zero GW chirp frequency post-merger"
    );
    assert_eq!(
        rel.gw_strain, 0.0,
        "Surviving lone remnant must zero GW strain amplitude post-merger"
    );
}
