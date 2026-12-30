//! Integration test suite for Protostellar simulation, physics, accretion, thermodynamics, scenarios, and rendering.

#[path = "simulation_tests/accretion.rs"]
mod accretion;
#[path = "simulation_tests/accretion_collisions.rs"]
mod accretion_collisions;
#[path = "simulation_tests/alpha_centauri_triple.rs"]
mod alpha_centauri_triple;
#[path = "simulation_tests/astrobiology_and_carbon_cycle.rs"]
mod astrobiology_and_carbon_cycle;
#[path = "simulation_tests/atmosphere_escape.rs"]
mod atmosphere_escape;
#[path = "simulation_tests/atmospheres.rs"]
mod atmospheres;
#[path = "simulation_tests/audio.rs"]
mod audio;
#[path = "simulation_tests/ballistic_probe_transfers.rs"]
mod ballistic_probe_transfers;
#[path = "simulation_tests/belt_and_captured_moons.rs"]
mod belt_and_captured_moons;
#[path = "simulation_tests/benchmarks_and_capture.rs"]
mod benchmarks_and_capture;
#[path = "simulation_tests/big_bang_cosmology.rs"]
mod big_bang_cosmology;
#[path = "simulation_tests/black_hole_kerr.rs"]
mod black_hole_kerr;
#[path = "simulation_tests/black_hole_relativity.rs"]
mod black_hole_relativity;
#[path = "simulation_tests/body_visuals.rs"]
mod body_visuals;
#[path = "simulation_tests/bug_audit_regressions.rs"]
mod bug_audit_regressions;
#[path = "simulation_tests/camera.rs"]
mod camera;
#[path = "simulation_tests/camera_monotonicity.rs"]
mod camera_monotonicity;
#[path = "simulation_tests/campaign_consequences.rs"]
mod campaign_consequences;
#[path = "simulation_tests/campaign_tests.rs"]
mod campaign_tests;
#[path = "simulation_tests/catalog_and_comparison.rs"]
mod catalog_and_comparison;
#[path = "simulation_tests/circumplanetary_moons.rs"]
mod circumplanetary_moons;
#[path = "simulation_tests/civilization_consequences.rs"]
mod civilization_consequences;
#[path = "simulation_tests/colony_expansion.rs"]
mod colony_expansion;
#[path = "simulation_tests/comets.rs"]
mod comets;
#[path = "simulation_tests/cosmic_hazards_tests.rs"]
mod cosmic_hazards_tests;
#[path = "simulation_tests/cross_scenario_smoke.rs"]
mod cross_scenario_smoke;
#[path = "simulation_tests/dying_sun_exodus.rs"]
mod dying_sun_exodus;
#[path = "simulation_tests/economy_tests.rs"]
mod economy_tests;
#[path = "simulation_tests/elemental_chemistry.rs"]
mod elemental_chemistry;
#[path = "simulation_tests/engulfment.rs"]
mod engulfment;
#[path = "simulation_tests/ephemeris_and_constellations.rs"]
mod ephemeris_and_constellations;
#[path = "simulation_tests/experiments_and_batch.rs"]
mod experiments_and_batch;
#[path = "simulation_tests/flyby_disk_theft.rs"]
mod flyby_disk_theft;
#[path = "simulation_tests/galaxy_campaign_map.rs"]
mod galaxy_campaign_map;
#[path = "simulation_tests/genesis_scenario.rs"]
mod genesis_scenario;
#[path = "simulation_tests/geological_epochs.rs"]
mod geological_epochs;
#[path = "simulation_tests/geological_epochs_stability.rs"]
mod geological_epochs_stability;
#[path = "simulation_tests/globular_and_degenerate.rs"]
mod globular_and_degenerate;
#[path = "simulation_tests/gmc_black_hole_sinking.rs"]
mod gmc_black_hole_sinking;
#[path = "simulation_tests/gmc_far_field.rs"]
mod gmc_far_field;
#[path = "simulation_tests/gmc_promotion.rs"]
mod gmc_promotion;
#[path = "simulation_tests/gpu_and_particles.rs"]
mod gpu_and_particles;
#[path = "simulation_tests/gpu_swarm_tiers.rs"]
mod gpu_swarm_tiers;
#[path = "simulation_tests/graphics_and_builder.rs"]
mod graphics_and_builder;
#[path = "simulation_tests/habitable_biosphere.rs"]
mod habitable_biosphere;
#[path = "simulation_tests/habitable_zone_and_lagrange.rs"]
mod habitable_zone_and_lagrange;
#[path = "simulation_tests/impact_debris.rs"]
mod impact_debris;
#[path = "simulation_tests/inspector_and_minimization.rs"]
mod inspector_and_minimization;
#[path = "simulation_tests/interstellar_jump.rs"]
mod interstellar_jump;
#[path = "simulation_tests/kozai_lidov.rs"]
mod kozai_lidov;
#[path = "simulation_tests/late_heavy_bombardment.rs"]
mod late_heavy_bombardment;
#[path = "simulation_tests/launcher_and_crash_reports.rs"]
mod launcher_and_crash_reports;
#[path = "simulation_tests/lifecycle_and_visuals.rs"]
mod lifecycle_and_visuals;
#[path = "simulation_tests/magma_and_crust.rs"]
mod magma_and_crust;
#[path = "simulation_tests/magnetospheres.rs"]
mod magnetospheres;
#[path = "simulation_tests/mechanics.rs"]
mod mechanics;
#[path = "simulation_tests/megastructure_upgrades.rs"]
mod megastructure_upgrades;
#[path = "simulation_tests/molecular_cloud.rs"]
mod molecular_cloud;
#[path = "simulation_tests/molecular_cloud_adversarial.rs"]
mod molecular_cloud_adversarial;
#[path = "simulation_tests/moon_probes.rs"]
mod moon_probes;
#[path = "simulation_tests/moons_clusters_and_seti.rs"]
mod moons_clusters_and_seti;
#[path = "simulation_tests/neutron_stars.rs"]
mod neutron_stars;
#[path = "simulation_tests/observatory.rs"]
mod observatory;
#[path = "simulation_tests/observatory_instruments.rs"]
mod observatory_instruments;
#[path = "simulation_tests/oort_cloud.rs"]
mod oort_cloud;
#[path = "simulation_tests/orbits_and_effects.rs"]
mod orbits_and_effects;
#[path = "simulation_tests/pds70_moon_factory.rs"]
mod pds70_moon_factory;
#[path = "simulation_tests/pebble_accretion.rs"]
mod pebble_accretion;
#[path = "simulation_tests/phase2_astrophysics.rs"]
mod phase2_astrophysics;
#[path = "simulation_tests/phase3_cinema_and_campaign.rs"]
mod phase3_cinema_and_campaign;
#[path = "simulation_tests/physics.rs"]
mod physics;
#[path = "simulation_tests/physics_dynamics.rs"]
mod physics_dynamics;
#[path = "simulation_tests/physics_hardening_c1.rs"]
mod physics_hardening_c1;
#[path = "simulation_tests/physics_hardening_c2.rs"]
mod physics_hardening_c2;
#[path = "simulation_tests/physics_hardening_c3.rs"]
mod physics_hardening_c3;
#[path = "simulation_tests/physics_hardening_l1.rs"]
mod physics_hardening_l1;
#[path = "simulation_tests/physics_hardening_m1.rs"]
mod physics_hardening_m1;
#[path = "simulation_tests/physics_hardening_m2.rs"]
mod physics_hardening_m2;
#[path = "simulation_tests/precision_events.rs"]
mod precision_events;
#[path = "simulation_tests/predictor.rs"]
mod predictor;
#[path = "simulation_tests/probe_missions_and_observations.rs"]
mod probe_missions_and_observations;
#[path = "simulation_tests/pulsar_magnetar.rs"]
mod pulsar_magnetar;
#[path = "simulation_tests/qol_tutorial_bookmarks_filters.rs"]
mod qol_tutorial_bookmarks_filters;
#[path = "simulation_tests/relativistic_jets.rs"]
mod relativistic_jets;
#[path = "simulation_tests/relativistic_mergers_m18.rs"]
mod relativistic_mergers_m18;
#[path = "simulation_tests/relativity.rs"]
mod relativity;
#[path = "simulation_tests/ring_shepherding.rs"]
mod ring_shepherding;
#[path = "simulation_tests/sandbox_overlays.rs"]
mod sandbox_overlays;
#[path = "simulation_tests/sandbox_tools.rs"]
mod sandbox_tools;
#[path = "simulation_tests/save_load.rs"]
mod save_load;
#[path = "simulation_tests/save_load_phase5.rs"]
mod save_load_phase5;
#[path = "simulation_tests/scenarios.rs"]
mod scenarios;
#[path = "simulation_tests/scenarios_circumbinary.rs"]
mod scenarios_circumbinary;
#[path = "simulation_tests/scenarios_phase5.rs"]
mod scenarios_phase5;
#[path = "simulation_tests/scenarios_stability.rs"]
mod scenarios_stability;
#[path = "simulation_tests/scientific_validation_suite.rs"]
mod scientific_validation_suite;
#[path = "simulation_tests/shader_guardrails.rs"]
mod shader_guardrails;
#[path = "simulation_tests/shadows_and_eclipses.rs"]
mod shadows_and_eclipses;
#[path = "simulation_tests/shkadov_thruster.rs"]
mod shkadov_thruster;
#[path = "simulation_tests/slingshot.rs"]
mod slingshot;
#[path = "simulation_tests/space_weather.rs"]
mod space_weather;
#[path = "simulation_tests/stage1_hardening.rs"]
mod stage1_hardening;
#[path = "simulation_tests/stage1_ux_polish.rs"]
mod stage1_ux_polish;
#[path = "simulation_tests/stage2_desktop_app.rs"]
mod stage2_desktop_app;
#[path = "simulation_tests/stage2_hardening.rs"]
mod stage2_hardening;
#[path = "simulation_tests/stage2_shaders.rs"]
mod stage2_shaders;
#[path = "simulation_tests/stage3_gpu_shaders.rs"]
mod stage3_gpu_shaders;
#[path = "simulation_tests/stage3_sandbox_polish.rs"]
mod stage3_sandbox_polish;
#[path = "simulation_tests/star_aging_and_engulfment.rs"]
mod star_aging_and_engulfment;
#[path = "simulation_tests/storms.rs"]
mod storms;
#[path = "simulation_tests/subsurface_ocean_biospheres.rs"]
mod subsurface_ocean_biospheres;
#[path = "simulation_tests/supernova_enrichment.rs"]
mod supernova_enrichment;
#[path = "simulation_tests/supernova_explosion.rs"]
mod supernova_explosion;
#[path = "simulation_tests/surface_camera.rs"]
mod surface_camera;
#[path = "simulation_tests/surface_colony_reentry.rs"]
mod surface_colony_reentry;
#[path = "simulation_tests/surface_grid.rs"]
mod surface_grid;
#[path = "simulation_tests/telemetry.rs"]
mod telemetry;
#[path = "simulation_tests/terraforming.rs"]
mod terraforming;
#[path = "simulation_tests/theia_moon.rs"]
mod theia_moon;
#[path = "simulation_tests/thermodynamics.rs"]
mod thermodynamics;
#[path = "simulation_tests/thermodynamics_climate.rs"]
mod thermodynamics_climate;
#[path = "simulation_tests/tides.rs"]
mod tides;
#[path = "simulation_tests/time_warp.rs"]
mod time_warp;
#[path = "simulation_tests/timeline_branching.rs"]
mod timeline_branching;
#[path = "simulation_tests/track1_visual_spectacle.rs"]
mod track1_visual_spectacle;
#[path = "simulation_tests/track2_gpu_nucleation.rs"]
mod track2_gpu_nucleation;
#[path = "simulation_tests/track3_hud_ux_and_events.rs"]
mod track3_hud_ux_and_events;
#[path = "simulation_tests/track4_soundscape_expansion.rs"]
mod track4_soundscape_expansion;
#[path = "simulation_tests/track5_surface_mode.rs"]
mod track5_surface_mode;
#[path = "simulation_tests/track6_crises_and_civilizations.rs"]
mod track6_crises_and_civilizations;
#[path = "simulation_tests/track6_progression_and_civs.rs"]
mod track6_progression_and_civs;
#[path = "simulation_tests/ui.rs"]
mod ui;
#[path = "simulation_tests/ui_contextual.rs"]
mod ui_contextual;
#[path = "simulation_tests/ui_hud_panels.rs"]
mod ui_hud_panels;
#[path = "simulation_tests/ui_modals_and_tabs.rs"]
mod ui_modals_and_tabs;
#[path = "simulation_tests/ui_widgets_v020.rs"]
mod ui_widgets_v020;
#[path = "simulation_tests/universal_stars.rs"]
mod universal_stars;
#[path = "simulation_tests/visuals_and_ui_phase6.rs"]
mod visuals_and_ui_phase6;
#[path = "simulation_tests/volcanism.rs"]
mod volcanism;

pub(crate) fn create_simulation_test_app() -> bevy::prelude::App {
    use bevy::prelude::AppExtStates;
    use protostellar::game::phases::{
        GlobalTrophies, LateHeavyBombardmentState, PhaseManager, SystemPhase,
    };
    use protostellar::simulation::SimulationPlugin;

    let mut app = bevy::prelude::App::new();
    app.add_plugins(bevy::time::TimePlugin);
    app.add_plugins(bevy::state::app::StatesPlugin);
    app.init_state::<SystemPhase>();
    app.init_resource::<PhaseManager>();
    app.init_resource::<GlobalTrophies>();
    app.init_resource::<LateHeavyBombardmentState>();
    app.add_plugins(SimulationPlugin);
    app
}
