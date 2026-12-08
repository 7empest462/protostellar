//! Integration tests for Milestone 23: Persistent Star-Hopping Campaign Map & Interstellar Expeditions.
//!
//! Verifies Lorentz time-dilation physics across ship classes, persistent multi-system snapshot
//! round-trips across jumps, ship-loss accounting, colony archaeology discovery, and UI/modal exclusion.

use bevy::math::DVec3;
use bevy::prelude::*;

use protostellar::game::ui::galaxy_map_panel::{
    format_galaxy_map_log_text, format_galaxy_map_nodes_text, format_galaxy_map_plan_text,
};
use protostellar::game::ui::{
    ActiveModalKind, ModalPanelStates, PlanetBuilderState, TelemetryPanelState,
};
use protostellar::simulation::campaign::{
    CampaignPlugin, GalaxyCampaignMap, LaunchGalaxyExpeditionEvent, StarSystemNodeStatus,
};
use protostellar::simulation::components::celestial::{
    BodyType, CelestialBody, CentralStar, Mass, Radius, SimPosition, SimVelocity,
};
use protostellar::simulation::economy::ScienceData;
use protostellar::simulation::interstellar::{ExpeditionProfile, compute_expedition_plan};
use protostellar::simulation::resources::{DiskParameters, SimTime, SimulationConfig, TimeWarp};
use protostellar::simulation::scenarios::LoadScenarioEvent;
use protostellar::simulation::serialization::ImportSystemSeedJsonEvent;
use protostellar::simulation::timeline::{
    CausalEventCategory, CausalEventGraph, TimelineBranchTree,
};

#[test]
fn lorentz_time_dilation_and_ship_class_engineering_math() {
    let dist_ly = 45.0;

    let gen_plan = compute_expedition_plan(ExpeditionProfile::GenerationShip, dist_ly, false, 0.8);
    let hib_plan = compute_expedition_plan(ExpeditionProfile::HibernationArk, dist_ly, false, 0.8);
    let sail_no_beam =
        compute_expedition_plan(ExpeditionProfile::RelativisticSail, dist_ly, false, 0.8);
    let sail_with_beam =
        compute_expedition_plan(ExpeditionProfile::RelativisticSail, dist_ly, true, 0.8);

    // Exact Lorentz gamma check: gamma = 1 / sqrt(1 - beta^2)
    let expected_gamma_sail = 1.0 / (1.0 - 0.45_f64.powi(2)).sqrt();
    assert!((sail_with_beam.lorentz_gamma - expected_gamma_sail).abs() < 1e-12);
    assert!(sail_with_beam.lorentz_gamma > 1.11);

    // Coordinate time = d / beta; Ship proper time = coord / gamma
    assert!((sail_with_beam.coordinate_travel_years - (dist_ly / 0.45)).abs() < 1e-9);
    assert!(
        (sail_with_beam.ship_proper_years - (dist_ly / 0.45) / expected_gamma_sail).abs() < 1e-9
    );
    assert!(sail_with_beam.ship_proper_years < sail_with_beam.coordinate_travel_years);

    // Relativistic sail is fastest; Dyson beam boosts survival probability significantly
    assert!(sail_with_beam.coordinate_travel_years < hib_plan.coordinate_travel_years);
    assert!(hib_plan.coordinate_travel_years < gen_plan.coordinate_travel_years);
    assert!(sail_with_beam.survival_probability > sail_no_beam.survival_probability + 0.15);
}

#[test]
fn persistent_star_hopping_snapshot_roundtrip_ship_losses_and_archaeology() {
    let mut map = GalaxyCampaignMap::default();
    assert_eq!(map.active_system_id, "sol");

    // 1. Record a snapshot of Sol, jump to Dying Sun (AbandonedRuins with unrecovered archaeology)
    map.record_system_snapshot("sol", "PROTOSTELLAR_SEED_V1:sol_state".into(), 2, 18.0);
    map.selected_target_id = "dying_sun".into();
    map.selected_profile = ExpeditionProfile::HibernationArk;
    map.shielding_level = 0.95;

    // Find a deterministic seed that succeeds so we verify archaeology & round-trip cleanly
    let mut outcome = None;
    for seed in 1..200u64 {
        let mut trial = map.clone();
        if let Some(res) = trial.execute_star_hop(seed, true)
            && res.succeeded
        {
            map = trial;
            outcome = Some(res);
            break;
        }
    }
    let res = outcome.expect("High-shielding expedition should succeed");
    assert_eq!(map.active_system_id, "dying_sun");
    assert_eq!(map.total_archaeology_discoveries, 1);
    let arch = res
        .discovered_archaeology
        .expect("Visiting Dying Sun ruins must discover ColonyArchaeologySite");
    assert!(arch.science_bonus > 200.0);
    assert!(arch.recovered);

    // 2. Return to Sol and verify its persistent snapshot is returned for restoration
    map.selected_target_id = "sol".into();
    let mut back_outcome = None;
    for seed in 1..200u64 {
        let mut trial = map.clone();
        if let Some(res) = trial.execute_star_hop(seed, true)
            && res.succeeded
        {
            back_outcome = Some(res);
            break;
        }
    }
    let back = back_outcome.expect("Return hop to Sol should succeed");
    assert_eq!(
        back.restored_snapshot.as_deref(),
        Some("PROTOSTELLAR_SEED_V1:sol_state"),
        "Returning to a previously visited star system must restore its saved snapshot"
    );

    // 3. Ship-loss accounting: run many unshielded long-range relativistic hops without Dyson beam
    let mut loss_map = GalaxyCampaignMap {
        active_system_id: "sol".into(),
        selected_target_id: "kepler_16".into(),
        selected_profile: ExpeditionProfile::RelativisticSail,
        shielding_level: 0.0,
        ..Default::default()
    };
    let mut saw_loss = false;
    for seed in 1..100u64 {
        loss_map.active_system_id = "sol".into();
        loss_map.selected_target_id = "kepler_16".into();
        if let Some(o) = loss_map.execute_star_hop(seed, false)
            && !o.succeeded
        {
            saw_loss = true;
            break;
        }
    }
    assert!(saw_loss && loss_map.cumulative_ships_lost >= 1);
    assert!(loss_map.cumulative_ships_launched >= loss_map.cumulative_ships_lost);
}

#[test]
fn galaxy_campaign_ecs_launch_archaeology_credit_and_modal_exclusion() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, CampaignPlugin))
        .init_resource::<SimTime>()
        .init_resource::<TimeWarp>()
        .init_resource::<DiskParameters>()
        .init_resource::<SimulationConfig>()
        .init_resource::<protostellar::simulation::resources::PlayerInteractionState>()
        .init_resource::<ScienceData>()
        .init_resource::<CausalEventGraph>()
        .init_resource::<TimelineBranchTree>()
        .add_message::<LoadScenarioEvent>()
        .add_message::<ImportSystemSeedJsonEvent>();

    app.world_mut().spawn((
        CentralStar,
        CelestialBody {
            name: "Sol".into(),
            body_type: BodyType::MainSequenceStar,
        },
        Mass(1.0),
        Radius(0.00465),
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
    ));

    // Configure jump from Sol -> Dying Sun (ruins) with guaranteed-high shielding
    {
        let mut map = app.world_mut().resource_mut::<GalaxyCampaignMap>();
        map.selected_target_id = "dying_sun".into();
        map.shielding_level = 0.99;
        map.is_open = true;
    }

    // Pick a deterministic seed that succeeds on the ECS system
    let mut winning_seed = 42u64;
    {
        let base = app.world().resource::<GalaxyCampaignMap>().clone();
        for s in 1..100u64 {
            let mut probe = base.clone();
            if probe
                .execute_star_hop(s, false)
                .is_some_and(|o| o.succeeded)
            {
                winning_seed = s;
                break;
            }
        }
    }

    app.world_mut()
        .resource_mut::<Messages<LaunchGalaxyExpeditionEvent>>()
        .write(LaunchGalaxyExpeditionEvent {
            seed_override: Some(winning_seed),
        });
    app.update();

    let map = app.world().resource::<GalaxyCampaignMap>();
    assert_eq!(map.active_system_id, "dying_sun");
    assert!(
        !map.is_open,
        "Launching star-hop should auto-close map drawer"
    );
    assert!(
        map.get_node("sol")
            .and_then(|n| n.saved_snapshot_json.as_ref())
            .is_some(),
        "Departure system Sol must have its serialized snapshot saved"
    );
    assert_eq!(
        map.get_node("dying_sun").map(|n| n.status),
        Some(StarSystemNodeStatus::Active)
    );
    assert!(
        app.world().resource::<ScienceData>().points >= 300.0,
        "Colony archaeology discovery must credit ScienceData"
    );
    assert!(
        app.world()
            .resource::<CausalEventGraph>()
            .events
            .iter()
            .any(|e| e.category == CausalEventCategory::Civilization
                && e.title.contains("Colony Archaeology"))
    );

    // Modal exclusion + UI text formatting
    let mut builder = PlanetBuilderState {
        is_open: true,
        ..Default::default()
    };
    let mut telemetry = TelemetryPanelState::default();
    let mut map_copy = map.clone();
    map_copy.is_open = true;
    {
        let mut states = ModalPanelStates {
            builder: Some(&mut builder),
            telemetry: Some(&mut telemetry),
            galaxy_map: Some(&mut map_copy),
            ..Default::default()
        };
        assert!(states.close_conflicting_modals(ActiveModalKind::CampaignMap));
    }
    assert!(!builder.is_open);
    assert!(format_galaxy_map_nodes_text(&map_copy).contains("STAR-HOPPING CAMPAIGN MAP"));
    assert!(format_galaxy_map_plan_text(&map_copy, true).contains("Lorentz γ"));
    assert!(format_galaxy_map_log_text(&map_copy).contains("EXPEDITION LOG"));
}
