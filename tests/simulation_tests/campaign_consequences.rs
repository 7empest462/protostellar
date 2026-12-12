//! Integration tests for Stage 1: Connected Campaign Chronicle & Lasting Consequences.

use bevy::prelude::*;
use protostellar::simulation::biology::{BiosphereEvolutionState, CivilizationState};
use protostellar::simulation::campaign::{
    CampaignChronicle, CampaignMissionId, CampaignState, ChapterBranchOutcome,
    apply_pending_campaign_modifiers_system, classify_chapter_outcome,
};
use protostellar::simulation::components::{CentralStar, Luminosity, VolatileInventory};
use protostellar::simulation::economy::{ScienceData, TechnologyId, UnlockedTechs};
use protostellar::simulation::probes::{
    ProbeCommsState, ProbeGuidanceMode, ProbeMissionPlan, ProbeStatus, ProbeType, SpaceProbe,
    SpacecraftHealthState,
};

#[test]
fn chronicle_classifies_branches_and_accumulates_downstream_modifiers() {
    let mut chronicle = CampaignChronicle::default();
    assert!(chronicle.connected_mode);

    let b1 = classify_chapter_outcome(CampaignMissionId::TheStellarForge, 10.0, 0.14, 0);
    assert_eq!(b1, ChapterBranchOutcome::HighMassIgnition);
    chronicle.record_outcome(CampaignMissionId::TheStellarForge, b1, 10.0, 2);

    let b2 = classify_chapter_outcome(CampaignMissionId::GenesisWorld, 60e6, 0.55, 0);
    assert_eq!(b2, ChapterBranchOutcome::OceanicSanctuary);
    chronicle.record_outcome(CampaignMissionId::GenesisWorld, b2, 60e6, 1);

    let b3 = classify_chapter_outcome(CampaignMissionId::TheGrandTour, 85.0, 0.0, 0);
    assert_eq!(b3, ChapterBranchOutcome::DeepSpaceNavigation);
    chronicle.record_outcome(CampaignMissionId::TheGrandTour, b3, 85.0, 1);

    let b4 = classify_chapter_outcome(CampaignMissionId::Exodus, 1400.0, 0.0, 3);
    assert_eq!(b4, ChapterBranchOutcome::PreservedLineage);
    chronicle.record_outcome(CampaignMissionId::Exodus, b4, 1400.0, 3);

    // Ch. 5 receives cumulative modifiers from Ch. 1–4.
    let mods_ch5 = chronicle.modifiers_for_chapter(CampaignMissionId::SolarTwilight);
    assert!((mods_ch5.star_luminosity_mult - 1.12).abs() < 1e-6);
    assert!((mods_ch5.biosphere_resilience_bonus - 0.15).abs() < 1e-6);
    assert!((mods_ch5.probe_dv_mult - 1.25).abs() < 1e-6);
    assert!((mods_ch5.civ_stability_bonus - 0.20).abs() < 1e-6);
    assert!((mods_ch5.civ_kardashev_bonus - 0.15).abs() < 1e-6);

    // Ch. 2 only receives modifiers from Ch. 1 (not Ch. 2–4).
    let mods_ch2 = chronicle.modifiers_for_chapter(CampaignMissionId::GenesisWorld);
    assert!((mods_ch2.star_luminosity_mult - 1.12).abs() < 1e-6);
    assert!((mods_ch2.probe_dv_mult - 1.0).abs() < 1e-6);

    // Standalone mode disables carry-over modifiers.
    chronicle.connected_mode = false;
    let standalone = chronicle.modifiers_for_chapter(CampaignMissionId::SolarTwilight);
    assert!((standalone.star_luminosity_mult - 1.0).abs() < 1e-6);
    assert_eq!(standalone.civ_kardashev_bonus, 0.0);
}

#[test]
fn pending_campaign_modifiers_apply_to_spawned_entities_and_techs() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<CampaignState>()
        .init_resource::<ScienceData>()
        .init_resource::<UnlockedTechs>()
        .add_systems(Update, apply_pending_campaign_modifiers_system);

    {
        let mut camp = app.world_mut().resource_mut::<CampaignState>();
        camp.chronicle.record_outcome(
            CampaignMissionId::TheStellarForge,
            ChapterBranchOutcome::ConservativeIgnition,
            12.0,
            2,
        );
        camp.chronicle.record_outcome(
            CampaignMissionId::GenesisWorld,
            ChapterBranchOutcome::IndustrialCradle,
            55e6,
            1,
        );
        camp.chronicle.record_outcome(
            CampaignMissionId::TheGrandTour,
            ChapterBranchOutcome::PlanetarySurveyArchive,
            240.0,
            1,
        );
        camp.chronicle.record_outcome(
            CampaignMissionId::Exodus,
            ChapterBranchOutcome::PreservedLineage,
            1200.0,
            3,
        );
        let mods = camp
            .chronicle
            .modifiers_for_chapter(CampaignMissionId::SolarTwilight);
        camp.pending_chapter_modifiers = Some(mods);
    }

    let star = app.world_mut().spawn((CentralStar, Luminosity(1.0))).id();
    let planet = app
        .world_mut()
        .spawn((
            VolatileInventory {
                delivered_water_m_earth: 1.0,
                ocean_coverage_frac: 0.50,
                ..Default::default()
            },
            CivilizationState {
                mineral_stockpile: 100.0,
                stability: 0.70,
                kardashev_level: 1.0,
                ..Default::default()
            },
            BiosphereEvolutionState::default(),
        ))
        .id();
    let probe = app
        .world_mut()
        .spawn(SpaceProbe {
            probe_type: ProbeType::Orbiter,
            status: ProbeStatus::Transit,
            id: 1,
            orientation: bevy::math::DQuat::IDENTITY,
            landed_unspun_pos: None,
            orbit_axis: None,
            arrival_time: None,
            rover_heading_unspun: None,
            distance_driven_km: 0.0,
            samples_collected: 0,
            traverse_trail_unspun: Vec::new(),
            latest_assay: String::new(),
            deep_space_escape: false,
            station_hold: false,
            manual_speed_boost: 0.0,
            guidance_mode: ProbeGuidanceMode::default(),
            planned_transfer_dv_kms: 8.0,
            mcc_delta_v_remaining_kms: 8.0,
            gravity_assist_dv_kms: 0.0,
            gravity_assist_count: 0,
            last_assist_body: None,
            landing_altitude_frac: 0.0,
            mission_plan: ProbeMissionPlan::default(),
            observations: Vec::new(),
            comms: ProbeCommsState::default(),
            health: SpacecraftHealthState::default(),
        })
        .id();

    let start_sci = app.world().resource::<ScienceData>().points;
    app.update();

    // Verify modifiers were consumed and applied.
    assert!(
        app.world()
            .resource::<CampaignState>()
            .pending_chapter_modifiers
            .is_none()
    );
    assert!(app.world().resource::<ScienceData>().points >= start_sci + 350.0);

    let techs = app.world().resource::<UnlockedTechs>();
    assert!(techs.has(TechnologyId::AtmosphericInjection));
    assert!(techs.has(TechnologyId::CometRedirection));
    assert!(techs.has(TechnologyId::GravitationalLensArray));
    assert!(techs.has(TechnologyId::AntimatterDrive));

    let vol = app.world().get::<VolatileInventory>(planet).expect("vol");
    assert!((vol.delivered_water_m_earth - 1.20).abs() < 1e-5);
    assert!((vol.ocean_coverage_frac - 0.60).abs() < 1e-5);

    let civ = app.world().get::<CivilizationState>(planet).expect("civ");
    assert!((civ.mineral_stockpile - 135.0).abs() < 1e-5);
    assert!((civ.stability - 0.82).abs() < 1e-5);
    assert!((civ.kardashev_level - 1.15).abs() < 1e-5);

    let _ = (star, probe);
}
