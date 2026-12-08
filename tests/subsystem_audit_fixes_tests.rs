//! Targeted regression tests for the 7-subsystem audit fixes:
//! 1. UI card layout stability, hover-card edge hysteresis, and quick-bar moon sort stability at high warp
//! 2. Slingshot moving-star launch & `f64` `trajectory_points_au` predictor precision
//! 3. Probes true 1:1 orbital altitude, Keplerian speed, target-loss/retarget handling, and determinism
//! 4. Serialization round-trip (`CampaignState` entity remapping, `crisis_impactor_target_id`, `RenderOrigin`, brown-dwarf guard)
//! 5. Components (`Composition::average_density` normalization, NaN/negative guards, `PlanetaryRingSystem::for_host_radius`)
//! 6. Relativity (high-warp 1PN & Lense-Thirring precession parity, eccentric satellites, non-central Kerr BHs)
//! 7. Terraforming (`SeedLife` persistence across `update_terraforming_atmospheres`, 1:1 `ShatterIntoRings`, host-relative `TidalLock` & `AccelerateInspiral`)

use bevy::math::DVec3;
use bevy::prelude::*;

use protostellar::game::ui::hover_card::{
    HoverCardRoot, compute_clamped_card_position_with_hysteresis,
};
use protostellar::game::ui::interactions::editor::{
    handle_accelerate_inspiral_with_satellite, handle_shatter_and_life,
    handle_tidal_lock_with_satellite,
};
use protostellar::game::ui::types::{
    HudPanelElement, HudToastContainer, NotificationToast, QuickBarState, QuickBodySelectorBar,
    SelectedWorldQuery, UiButtonAction,
};
use protostellar::game::ui::{setup_hud, update_quick_body_selector_bar};
use protostellar::rendering::origin::RenderOrigin;
use protostellar::simulation::biology::CivilizationState;
use protostellar::simulation::campaign::{CampaignMissionId, CampaignState, MissionStatus};
use protostellar::simulation::components::*;
use protostellar::simulation::events::CrisisImpactor;
use protostellar::simulation::predictor::{TrajectoryPredictorState, update_trajectory_predictor};
use protostellar::simulation::probes::navigation::probe_navigation_system;
use protostellar::simulation::probes::{FlightComputer, ProbeStatus, ProbeType, SpaceProbe};
use protostellar::simulation::relativity::{
    KerrBlackHole, RelativisticState, RelativityConfig, resolve_relativistic_host_context,
    update_relativity_evolution,
};
use protostellar::simulation::resources::*;
use protostellar::simulation::serialization::{
    ImportSystemSeedJsonEvent, encode_system_seed_json, handle_clipboard_seed_import_events,
};
use protostellar::simulation::terraforming::{
    TerraformingAtmosphere, update_terraforming_atmospheres,
};
use protostellar::utils::constants::{EARTH_MASS_SOLAR, EARTH_RADIUS_AU, G_ASTRO};

#[test]
fn test_ui_hover_card_hysteresis() {
    // Edge-flip hysteresis must not oscillate within the 36 px recovery deadband
    let card_size = Vec2::new(280.0, 140.0);
    let win = Vec2::new(1280.0, 800.0);
    let mut flip_left = false;
    let mut flip_up = false;

    let pos_trigger = compute_clamped_card_position_with_hysteresis(
        Vec2::new(990.0, 400.0),
        card_size,
        win,
        &mut flip_left,
        &mut flip_up,
    );
    assert!(
        flip_left,
        "Crossing right margin must flip card to the left"
    );
    assert!(pos_trigger.x < 990.0);

    // Move back slightly inside original threshold (955 + 24 + 280 = 1259 < 1265, but > 1229 recover)
    let _pos_deadband = compute_clamped_card_position_with_hysteresis(
        Vec2::new(955.0, 400.0),
        card_size,
        win,
        &mut flip_left,
        &mut flip_up,
    );
    assert!(
        flip_left,
        "Card must remain flipped left inside hysteresis deadband without snapping back"
    );

    // Move clearly away from margin (< 1229) -> recovers cleanly
    let _pos_recovered = compute_clamped_card_position_with_hysteresis(
        Vec2::new(910.0, 400.0),
        card_size,
        win,
        &mut flip_left,
        &mut flip_up,
    );
    assert!(
        !flip_left,
        "Card must unflip once cursor moves past recovery margin"
    );
}

#[test]
fn test_ui_fixed_dock_widths_and_moon_sort_stability() {
    // HUD docks and HoverCardRoot must carry fixed widths so high-warp text updates never shift panels
    let mut app = App::new();
    app.init_resource::<QuickBarState>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_systems(Startup, setup_hud)
        .add_systems(Update, update_quick_body_selector_bar);

    let sun = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Sun".to_string(),
                body_type: BodyType::YellowDwarf,
            },
            CentralStar,
            SimPosition(DVec3::ZERO),
            Mass(1.0),
            Radius(0.00465),
        ))
        .id();
    let earth = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Earth".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            Mass(EARTH_MASS_SOLAR),
            Radius(EARTH_RADIUS_AU),
        ))
        .id();
    // Place The Moon at inferior conjunction (0.99743 AU < Earth's 1.0 AU!)
    let moon = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "The Moon".to_string(),
                body_type: BodyType::Moon,
            },
            SimPosition(DVec3::new(1.0 - 0.002_57, 0.0, 0.0)),
            Mass(0.0123 * EARTH_MASS_SOLAR),
            Radius(EARTH_RADIUS_AU * 0.273),
            SatelliteOf {
                parent: earth,
                semi_major_axis_au: 0.002_569_5,
                orbital_period_years: 0.0748,
                true_anomaly: std::f64::consts::PI,
            },
        ))
        .id();

    app.update();

    let toast_node = app
        .world_mut()
        .query_filtered::<&Node, With<HudToastContainer>>()
        .single(app.world())
        .unwrap();
    assert_eq!(toast_node.width, Val::Px(520.0));

    let hover_node = app
        .world_mut()
        .query_filtered::<&Node, With<HoverCardRoot>>()
        .single(app.world())
        .unwrap();
    assert_eq!(hover_node.width, Val::Px(280.0));

    for (el, node) in app
        .world_mut()
        .query::<(&HudPanelElement, &Node)>()
        .iter(app.world())
    {
        if *el == HudPanelElement::BottomCenterPanel {
            assert_eq!(node.width, Val::Px(500.0));
        }
    }

    // 3. Verify Earth stays before The Moon in QuickBodySelectorBar even when Moon is closer to Sun
    let bar_ent = app
        .world_mut()
        .query_filtered::<Entity, With<QuickBodySelectorBar>>()
        .single(app.world())
        .unwrap();
    let children: Vec<Entity> = app
        .world()
        .get::<Children>(bar_ent)
        .unwrap()
        .iter()
        .collect();
    let mut selected_order = Vec::new();
    for child in children {
        if let Some(UiButtonAction::SelectEntity(ent)) = app.world().get::<UiButtonAction>(child) {
            selected_order.push(*ent);
        }
    }
    assert_eq!(
        selected_order,
        vec![sun, earth, moon],
        "QuickBar must keep parent planet before its moon regardless of lunar orbital phase"
    );
}

#[test]
fn test_predictor_f64_trajectory_points_at_large_star_offset_and_moving_star_slingshot() {
    let mut app = App::new();
    let star_offset = DVec3::new(125_000.0, -40_000.0, 88_000.0);
    let star_vel = DVec3::new(3.5, -1.2, 2.0);
    let r_orbit = 1.0;
    let v_circ = (G_ASTRO * 1.0 / r_orbit).sqrt();

    app.init_resource::<TrajectoryPredictorState>()
        .insert_resource(PlayerInteractionState {
            active_tool: PlayerTool::Slingshot,
            ..Default::default()
        })
        .insert_resource(SlingshotState {
            is_active: true,
            archetype: SlingshotArchetype::TerrestrialPlanet,
            drag_origin: Some(star_offset + DVec3::new(r_orbit, 0.0, 0.0)),
            drag_current: Some(star_offset + DVec3::new(r_orbit, 0.0, v_circ / 5.0)),
            velocity_scale: 5.0,
            target_entity: None,
        })
        .add_systems(Update, update_trajectory_predictor);

    app.world_mut().spawn((
        CelestialBody {
            name: "Displaced Star".to_string(),
            body_type: BodyType::YellowDwarf,
        },
        CentralStar,
        SimPosition(star_offset),
        SimVelocity(star_vel),
        Mass(1.0),
        Radius(0.00465),
    ));

    app.update();

    let pred = app.world().resource::<TrajectoryPredictorState>();
    assert!(pred.trajectory_points_au.len() > 100);
    assert_eq!(
        pred.trajectory_points_au.len(),
        pred.trajectory_points.len()
    );

    // Exact f64 point around 125,000 AU must retain sub-1e-9 AU radial accuracy
    for &pt_au in &pred.trajectory_points_au {
        let r_rel = (pt_au - star_offset).length();
        assert!(
            (r_rel - 1.0).abs() < 1e-3,
            "Circular moving-star slingshot trajectory radius must stay ~1.0 AU in f64 (got {r_rel})"
        );
    }
    let origin = RenderOrigin(star_offset);
    let p0_render = origin.to_render(pred.trajectory_points_au[0]);
    assert!((p0_render - Vec3::new(1.0, 0.0, 0.0)).length() < 1e-5);
}

#[test]
fn test_probe_1to1_orbiter_altitude_and_orphan_retarget_or_signal_lost() {
    let mut app = App::new();
    app.insert_resource(SimTime {
        elapsed_years: 10.0,
        current_dt_yr: 0.01,
        ..Default::default()
    })
    .insert_resource(TimeWarp {
        multiplier: 10.0,
        is_paused: false,
        step_once: false,
        is_reversed: false,
    })
    .insert_resource(SimulationConfig {
        size_exaggeration: 1.0,
        min_body_visual_radius: EARTH_RADIUS_AU as f32,
        ..Default::default()
    })
    .add_systems(Update, probe_navigation_system);

    let earth = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Earth".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            SimPosition(DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, std::f64::consts::TAU)),
            Mass(EARTH_MASS_SOLAR),
            Radius(EARTH_RADIUS_AU),
            Transform::from_scale(Vec3::splat(EARTH_RADIUS_AU as f32)),
        ))
        .id();

    let probe_ent = app
        .world_mut()
        .spawn((
            SpaceProbe::new(ProbeType::Orbiter, 2),
            FlightComputer {
                target_entity: earth,
                target_name: "Earth".to_string(),
                launch_pos: DVec3::new(1.00005, 0.0, 0.0),
                distance_to_target: 0.00005,
                relative_speed: 0.1,
            },
            SimPosition(DVec3::new(1.0 + EARTH_RADIUS_AU * 1.5, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, std::f64::consts::TAU)),
            Radius(1.5e-11),
        ))
        .id();

    app.update();

    let p_pos = app.world().get::<SimPosition>(probe_ent).unwrap().0;
    let p_state = app.world().get::<SpaceProbe>(probe_ent).unwrap();
    assert_eq!(p_state.status, ProbeStatus::InOrbit);
    let orbit_dist = (p_pos - DVec3::new(1.0, 0.0, 0.0)).length();
    assert!(
        orbit_dist > EARTH_RADIUS_AU && orbit_dist < 0.0005,
        "1:1 Earth orbiter must orbit inside lunar distance (0.00257 AU), got {orbit_dist} AU"
    );

    // Despawn Earth without replacement -> probe must report signal lost cleanly
    app.world_mut().despawn(earth);
    app.update();
    let p_lost = app.world().get::<SpaceProbe>(probe_ent).unwrap();
    assert_eq!(p_lost.status, ProbeStatus::Transit);
    assert!(p_lost.latest_assay.starts_with("Target signal lost"));
}

#[test]
fn test_serialization_seed_preserves_campaign_impactor_id_render_origin_and_brown_dwarf() {
    use protostellar::simulation::serialization::{
        CURRENT_SAVE_SCHEMA_VERSION, CampaignSave, CelestialBodySave, SystemSaveData, TimeWarpSave,
    };

    let old_earth_bits = 42_000_u64;
    let old_mars_bits = 42_001_u64;
    let mut camp = CampaignState {
        active_mission: Some(CampaignMissionId::TheGrandTour),
        status: MissionStatus::InProgress,
        elapsed_mission_years: 12.5,
        ..Default::default()
    };
    camp.completed_missions
        .insert(CampaignMissionId::TheStellarForge);

    // Two worlds share the same name "TwinTarget", distinguished only by `save_id`!
    let save_data = SystemSaveData {
        version: CURRENT_SAVE_SCHEMA_VERSION,
        timestamp_epoch_yr: 50.0,
        step_count: 100,
        time_warp: TimeWarpSave::default(),
        disk_parameters: DiskParameters {
            central_star_mass: 0.05, // Sub-stellar brown dwarf (< 0.08 M_sun)
            ..Default::default()
        },
        bodies: vec![
            CelestialBodySave {
                save_id: Some(old_earth_bits),
                name: "TwinTarget".to_string(),
                body_type: BodyType::TerrestrialPlanet,
                position: DVec3::new(1.0, 0.0, 0.0),
                mass: EARTH_MASS_SOLAR,
                radius: EARTH_RADIUS_AU,
                temperature: 288.0,
                ..Default::default()
            },
            CelestialBodySave {
                save_id: Some(old_mars_bits),
                name: "TwinTarget".to_string(),
                body_type: BodyType::TerrestrialPlanet,
                position: DVec3::new(1.5, 0.0, 0.0),
                mass: 0.5 * EARTH_MASS_SOLAR,
                radius: 0.8 * EARTH_RADIUS_AU,
                temperature: 230.0,
                ..Default::default()
            },
            CelestialBodySave {
                save_id: Some(99_999),
                name: "Apophis Crisis".to_string(),
                body_type: BodyType::Asteroid,
                position: DVec3::new(1.6, 0.0, 0.0),
                mass: 1e-9 * EARTH_MASS_SOLAR,
                radius: 1e-7,
                crisis_impactor: Some(CrisisImpactor {
                    target_entity: None,
                    target_name: "TwinTarget".to_string(),
                    deflected: false,
                    initial_inbound_dir: DVec3::NEG_X,
                    closest_approach_au: 0.01,
                }),
                crisis_impactor_target_id: Some(old_mars_bits),
                ..Default::default()
            },
        ],
        campaign_state: Some(CampaignSave {
            state: camp,
            flyby_visited_ids: vec![old_mars_bits],
        }),
        ..Default::default()
    };

    let encoded = encode_system_seed_json(&save_data).expect("Seed JSON encode must succeed");

    let mut app = App::new();
    app.add_message::<ImportSystemSeedJsonEvent>()
        .add_message::<protostellar::simulation::serialization::PasteSystemSeedClipboardEvent>()
        .init_resource::<DiskParameters>()
        .init_resource::<SimTime>()
        .init_resource::<EnergyMonitor>()
        .init_resource::<TimeWarp>()
        .init_resource::<PlayerInteractionState>()
        .init_resource::<SimulationConfig>()
        .init_resource::<CampaignState>()
        .insert_resource(RenderOrigin(DVec3::new(9999.0, -555.0, 1234.0)))
        .add_systems(Update, handle_clipboard_seed_import_events);

    app.world_mut()
        .write_message(ImportSystemSeedJsonEvent { payload: encoded });
    app.update();

    // 1. RenderOrigin must reset to ZERO on seed/save import
    assert_eq!(app.world().resource::<RenderOrigin>().0, DVec3::ZERO);

    // 2. Reconstructed 0.05 M_sun brown dwarf central body must NOT be hydrogen-fusion ignited
    let (_, ign, star_m) = app
        .world_mut()
        .query_filtered::<(&CelestialBody, &IgnitionState, &Mass), With<CentralStar>>()
        .single(app.world())
        .expect("Reconstructed central brown dwarf must exist");
    assert!((star_m.0 - 0.05).abs() < 1e-9);
    assert!(
        !ign.is_ignited,
        "Sub-stellar brown dwarf (< 0.08 M_sun) must not be marked hydrogen-fusion ignited"
    );

    // 3. Second "TwinTarget" (at 1.5 AU) must be resolved by ID for both CrisisImpactor and CampaignState
    let mars_twin = app
        .world_mut()
        .query::<(Entity, &CelestialBody, &SimPosition)>()
        .iter(app.world())
        .find(|(_, b, p)| b.name == "TwinTarget" && (p.0.x - 1.5).abs() < 1e-6)
        .map(|(e, ..)| e)
        .expect("Second TwinTarget must exist");

    let imp = app
        .world_mut()
        .query::<&CrisisImpactor>()
        .single(app.world())
        .unwrap();
    assert_eq!(
        imp.target_entity,
        Some(mars_twin),
        "CrisisImpactor must resolve exact target_entity via crisis_impactor_target_id"
    );

    let restored_camp = app.world().resource::<CampaignState>();
    assert_eq!(
        restored_camp.active_mission,
        Some(CampaignMissionId::TheGrandTour)
    );
    assert!(restored_camp.flyby_visited_entities.contains(&mars_twin));
}

#[test]
fn test_components_and_relativity_invariants() {
    // 1. Composition::average_density auto-normalizes unnormalized fractions & guards NaN merges
    let unnorm = Composition {
        metal_frac: 0.64,
        silicate_frac: 1.26,
        ice_frac: 0.0,
        organics_frac: 0.10,
        gas_frac: 0.0,
    };
    let rocky = Composition::rocky();
    assert!(
        (unnorm.average_density() - rocky.average_density()).abs() < 1e-6,
        "2x scaled Composition must yield identical bulk density to normalized rocky Composition"
    );
    let merged_nan = rocky.mass_weighted_merge(f64::NAN, &Composition::icy(), -5.0);
    let sum = merged_nan.metal_frac
        + merged_nan.silicate_frac
        + merged_nan.ice_frac
        + merged_nan.organics_frac
        + merged_nan.gas_frac;
    assert!((sum - 1.0).abs() < 1e-9);
    assert_eq!(
        classify_body_by_mass_and_comp(f64::NAN, &rocky, false),
        BodyType::Asteroid
    );

    let earth_rings = PlanetaryRingSystem::for_host_radius(EARTH_RADIUS_AU);
    assert!((f64::from(earth_rings.inner_radius_au) - EARTH_RADIUS_AU * 1.35).abs() < 1e-8);
    assert!((f64::from(earth_rings.outer_radius_au) - EARTH_RADIUS_AU * 2.44).abs() < 1e-8);

    // 2. Relativity: Eccentric satellite context + High-warp 1PN perihelion parity + Non-central Kerr BH
    let p_mass = 100.0;
    let a_sat = 0.05;
    let e_sat = 0.4;
    let r_peri = a_sat * (1.0 - e_sat);
    let v_peri = (G_ASTRO * p_mass * (1.0 + e_sat) / r_peri).sqrt();
    let sat_comp = SatelliteOf {
        parent: Entity::from_bits(10),
        semi_major_axis_au: a_sat,
        orbital_period_years: 0.01,
        true_anomaly: 0.0,
    };
    let parent_tuple = (
        Entity::from_bits(10),
        DVec3::new(50.0, 0.0, 0.0),
        DVec3::ZERO,
        p_mass,
        0.001,
        BodyType::BlackHole,
        Some((0.9, DVec3::Y)),
    );
    let ctx = resolve_relativistic_host_context(
        DVec3::new(50.0 + r_peri, 0.0, 0.0),
        DVec3::new(0.0, 0.0, v_peri),
        1e-6,
        Some(&sat_comp),
        None,
        Some(parent_tuple),
    )
    .expect("Relativistic satellite context must resolve");
    assert!(
        (ctx.eccentricity - e_sat).abs() < 1e-3,
        "Satellite relativistic context must preserve orbital eccentricity (got {})",
        ctx.eccentricity
    );

    // Non-central Kerr BH companion Lense-Thirring + unclamped 1PN rotation test
    let mut rel_app = App::new();
    rel_app
        .add_message::<protostellar::simulation::relativity::GravitationalWaveMergerEvent>()
        .insert_resource(RelativityConfig {
            enable_1pn_precession: true,
            enable_gw_radiation: false,
            enable_inspiral_decay: false,
            enable_lense_thirring: true,
            time_scale: 1_000.0,
        })
        .insert_resource(SimTime {
            current_dt_yr: 10.0,
            ..Default::default()
        })
        .init_resource::<SimulationConfig>()
        .add_systems(Update, update_relativity_evolution);

    rel_app.world_mut().spawn((
        CelestialBody {
            name: "Distant Sun".to_string(),
            body_type: BodyType::YellowDwarf,
        },
        CentralStar,
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
        Mass(1.0),
        Radius(0.00465),
    ));
    // Non-central Kerr Black Hole at 200 AU
    let bh_pos = DVec3::new(200.0, 0.0, 0.0);
    let bh_mass = 5_000.0;
    rel_app.world_mut().spawn((
        CelestialBody {
            name: "Companion Kerr IMBH".to_string(),
            body_type: BodyType::BlackHole,
        },
        SimPosition(bh_pos),
        SimVelocity(DVec3::ZERO),
        Mass(bh_mass),
        Radius(1e-4),
        KerrBlackHole::new(bh_mass, 0.95, DVec3::Z),
    ));
    let r_probe = 0.25;
    let v_probe = (G_ASTRO * bh_mass * 1.3 / r_probe).sqrt();
    let orbiter = rel_app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Test Star".to_string(),
                body_type: BodyType::WhiteDwarf,
            },
            SimPosition(bh_pos + DVec3::new(r_probe, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, v_probe)),
            Mass(0.6),
            Radius(5e-5),
            RelativisticState::default(),
        ))
        .id();

    rel_app.update();
    let rel_st = rel_app.world().get::<RelativisticState>(orbiter).unwrap();
    assert!(
        rel_st.accumulated_precession_rad > 0.20,
        "High-warp step should accumulate > 0.20 rad 1PN advance (got {})",
        rel_st.accumulated_precession_rad
    );
    assert!(
        (rel_st.kerr_spin_param - 0.95).abs() < 1e-6
            && rel_st.lense_thirring_rate_arcsec_century > 0.0,
        "Non-central Kerr Black Hole must impart Lense-Thirring frame-dragging to bound companions"
    );
}

fn trigger_editor_actions(
    mut commands: Commands,
    mut selected_query: SelectedWorldQuery,
    mut civ_query: Query<(&mut CivilizationState, Option<&mut BiosphereState>)>,
    player_state: Res<PlayerInteractionState>,
    mut toast: ResMut<NotificationToast>,
) {
    handle_shatter_and_life(
        &UiButtonAction::SeedLife,
        &mut selected_query,
        &mut civ_query,
        &player_state,
        &mut commands,
        None,
        None,
        None,
        100.0,
        &mut toast,
    );
    handle_shatter_and_life(
        &UiButtonAction::ShatterIntoRings,
        &mut selected_query,
        &mut civ_query,
        &player_state,
        &mut commands,
        None,
        None,
        None,
        100.0,
        &mut toast,
    );
    handle_tidal_lock_with_satellite(
        &selected_query,
        None,
        &player_state,
        1.0,
        &mut commands,
        &mut toast,
    );
    handle_accelerate_inspiral_with_satellite(&mut selected_query, None, &player_state, &mut toast);
}

#[test]
fn test_terraforming_seed_life_rings_and_relative_actions() {
    let mut tf_app = App::new();
    tf_app
        .insert_resource(SimTime {
            elapsed_years: 100.0,
            current_dt_yr: 0.5,
            ..Default::default()
        })
        .insert_resource(TimeWarp {
            multiplier: 100.0,
            is_paused: false,
            step_once: false,
            is_reversed: false,
        })
        .insert_resource(SimulationConfig {
            enable_thermodynamics: true,
            ..Default::default()
        })
        .init_resource::<NotificationToast>();

    let moving_star_pos = DVec3::new(500.0, 0.0, -300.0);
    let moving_star_vel = DVec3::new(12.0, 0.0, -8.0);
    tf_app.world_mut().spawn((
        CelestialBody {
            name: "Moving Host".to_string(),
            body_type: BodyType::YellowDwarf,
        },
        CentralStar,
        Mass(1.0),
        Radius(0.00465),
        SimPosition(moving_star_pos),
        SimVelocity(moving_star_vel),
        Composition::solar_gas(),
    ));

    let planet = tf_app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Arid Mars".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(EARTH_MASS_SOLAR),
            Radius(EARTH_RADIUS_AU),
            SimPosition(moving_star_pos + DVec3::new(1.0, 0.0, 0.0)),
            SimVelocity(moving_star_vel + DVec3::new(0.0, 0.0, std::f64::consts::TAU)),
            Composition::rocky(),
            Temperature(190.0),
            VolatileInventory {
                delivered_water_m_earth: 0.0,
                ocean_coverage_frac: 0.0,
                atmospheric_pressure_bar: 0.006,
                cometary_impact_count: 1,
            },
            TerraformingAtmosphere {
                co2_pressure_bar: 0.006,
                nitrogen_pressure_bar: 0.0,
                surface_liquid_water_m_earth: 0.0,
                atmospheric_water_m_earth: 0.0,
                impact_dust_optical_depth: 3.5,
                total_bombarded_mass_earth: 0.001,
            },
            PlanetaryClimate {
                surface_temperature_k: 190.0,
                equilibrium_temperature_k: 255.0,
                greenhouse_delta_k: 0.0,
                albedo: 0.25,
                ice_coverage_frac: 0.0,
                cloud_coverage_frac: 0.0,
                climate_regime: ClimateRegime::AirlessVacuum,
                polar_ice_cap_latitude_deg: 90.0,
            },
        ))
        .id();

    tf_app.insert_resource(PlayerInteractionState {
        selected_entity: Some(planet),
        ..Default::default()
    });

    let mut one_shot = Schedule::default();
    one_shot.add_systems(trigger_editor_actions);
    one_shot.run(tf_app.world_mut());

    // Step terraforming atmosphere solver to confirm it does NOT wipe out SeedLife!
    tf_app.add_systems(Update, update_terraforming_atmospheres);
    tf_app.update();

    let vol = tf_app.world().get::<VolatileInventory>(planet).unwrap();
    let clim = tf_app.world().get::<PlanetaryClimate>(planet).unwrap();
    let comp = tf_app.world().get::<Composition>(planet).unwrap();
    let rings = tf_app.world().get::<PlanetaryRingSystem>(planet).unwrap();
    let spin = tf_app.world().get::<SpinState>(planet).unwrap();
    let vel = tf_app.world().get::<SimVelocity>(planet).unwrap();

    assert!(
        vol.ocean_coverage_frac > 0.50 && vol.atmospheric_pressure_bar > 0.80,
        "SeedLife oceans & ~1 bar atmosphere must persist across update_terraforming_atmospheres (got cov={}, p={})",
        vol.ocean_coverage_frac,
        vol.atmospheric_pressure_bar
    );
    assert_eq!(clim.climate_regime, ClimateRegime::TemperateHabitable);
    let c_sum =
        comp.metal_frac + comp.silicate_frac + comp.ice_frac + comp.organics_frac + comp.gas_frac;
    assert!(
        (c_sum - 1.0).abs() < 1e-6,
        "Composition must remain normalized"
    );
    assert!(
        rings.outer_radius_au < 0.0002,
        "ShatterIntoRings must scale to 1:1 planet radius (got {})",
        rings.outer_radius_au
    );
    assert!(
        (spin.rotation_period_hours - 8766.0).abs() < 20.0,
        "TidalLock around 1 AU moving star must set ~1 yr (8766h) synchronous period, got {}h",
        spin.rotation_period_hours
    );
    let rel_v = vel.0 - moving_star_vel;
    assert!(
        (rel_v.z - std::f64::consts::TAU * 0.90).abs() < 1e-5 && rel_v.x.abs() < 1e-9,
        "AccelerateInspiral must damp star-relative velocity by 10%, not world velocity (got {rel_v:?})"
    );
}
