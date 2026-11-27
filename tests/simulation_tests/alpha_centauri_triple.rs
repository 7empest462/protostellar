//! Milestone 6 tests: Alpha Centauri AB + Proxima Triple (Multi-Star Habitability Sandbox).
//!
//! Verifies:
//! 1. Exact AB eccentric binary kinematics (a = 23.4 AU, e = 0.518, 11.28–35.52 AU, 79.9 yr).
//! 2. Hierarchical outer Proxima Centauri + confirmed exoplanets Proxima d & Proxima b.
//! 3. Multi-decade AB periastron passage, S-type world survival, and multi-star radiative
//!    equilibrium warming at periastron vs apastron.

use bevy::math::DVec3;
use bevy::prelude::*;
use protostellar::game::ui::presets_panel::SCENARIOS;
use protostellar::game::ui::types::UiButtonAction;
use protostellar::simulation::SimulationPlugin;
use protostellar::simulation::components::*;
use protostellar::simulation::events::CosmicEventManager;
use protostellar::simulation::resources::*;
use protostellar::simulation::scenarios::*;
use protostellar::simulation::serialization::{CelestialBodySave, infer_scenario_preset};
use protostellar::utils::math::state_vectors_to_orbital_elements;

fn create_alpha_cen_test_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.init_resource::<protostellar::game::phases::LateHeavyBombardmentState>();
    app.add_plugins(SimulationPlugin);
    app.update();
    app.world_mut()
        .resource_mut::<CosmicEventManager>()
        .auto_hazards_enabled = false;
    app
}

#[test]
fn test_alpha_centauri_triple_spawns_three_stars_s_type_worlds_and_ui_wiring() {
    assert!(
        SCENARIOS
            .iter()
            .any(|(a, ..)| *a == UiButtonAction::LoadScenarioAlphaCentauriTriple),
        "SCENARIOS UI catalog must include LoadScenarioAlphaCentauriTriple"
    );

    let mut app = create_alpha_cen_test_app();
    app.world_mut()
        .resource_mut::<Messages<LoadScenarioEvent>>()
        .write(LoadScenarioEvent(ScenarioPreset::AlphaCentauriTriple));
    app.update();

    assert_eq!(
        app.world().resource::<ActiveScenarioState>().current_preset,
        ScenarioPreset::AlphaCentauriTriple
    );

    let mut star_a = None;
    let mut star_b = None;
    let mut proxima = None;
    let mut has_ab_chiron = false;
    let mut has_bb_haven = false;
    let mut has_proxima_b = false;
    let mut has_proxima_d = false;

    let mut q = app.world_mut().query::<(
        &CelestialBody,
        &SimPosition,
        &SimVelocity,
        &Mass,
        Option<&CentralStar>,
        Option<&SatelliteOf>,
    )>();
    for (body, pos, vel, mass, opt_star, opt_sat) in q.iter(app.world()) {
        if opt_star.is_some() && body.name.contains("Alpha Centauri A") {
            star_a = Some((pos.0, vel.0, mass.0));
        } else if body.name.contains("Alpha Centauri B") {
            star_b = Some((pos.0, vel.0, mass.0));
        } else if body.name.contains("Proxima Centauri") {
            proxima = Some((pos.0, vel.0, mass.0));
        } else if body.name.contains("Alpha Cen Ab (Chiron)") {
            has_ab_chiron = true;
        } else if body.name.contains("Alpha Cen Bb") && opt_sat.is_some() {
            has_bb_haven = true;
        } else if body.name.contains("Proxima b") && opt_sat.is_some() {
            has_proxima_b = true;
        } else if body.name.contains("Proxima d") && opt_sat.is_some() {
            has_proxima_d = true;
        }
    }

    let (a_pos, a_vel, a_m) = star_a.expect("Alpha Centauri A must spawn as CentralStar");
    let (b_pos, b_vel, b_m) = star_b.expect("Alpha Centauri B must spawn");
    let (p_pos, _, p_m) = proxima.expect("Proxima Centauri must spawn");
    assert!((a_m - ALPHA_CEN_A_MASS).abs() < 1e-6);
    assert!((b_m - ALPHA_CEN_B_MASS).abs() < 1e-6);
    assert!((p_m - PROXIMA_MASS).abs() < 1e-6);
    assert!(
        has_ab_chiron && has_bb_haven && has_proxima_b && has_proxima_d,
        "Expected all S-type worlds (chiron={has_ab_chiron}, bb={has_bb_haven}, proxima_b={has_proxima_b}, proxima_d={has_proxima_d})"
    );

    let ab_els = state_vectors_to_orbital_elements(b_pos - a_pos, b_vel - a_vel, a_m, b_m)
        .expect("AB binary orbital elements must be valid");
    assert!(
        (ab_els.semi_major_axis - ALPHA_CEN_AB_A_AU).abs() < 0.15,
        "AB semi-major axis must match 23.4 AU (got {:.3})",
        ab_els.semi_major_axis
    );
    assert!(
        (ab_els.eccentricity - ALPHA_CEN_AB_ECC).abs() < 0.01,
        "AB eccentricity must match 0.518 (got {:.4})",
        ab_els.eccentricity
    );
    assert!(
        (p_pos - a_pos).length() > 250.0,
        "Proxima Centauri must orbit on a wide hierarchical outer orbit"
    );

    let mock_save = CelestialBodySave {
        name: "Alpha Centauri A (G2V)".to_string(),
        body_type: BodyType::YellowWhiteDwarf,
        ..Default::default()
    };
    assert_eq!(
        infer_scenario_preset(&[mock_save]),
        ScenarioPreset::AlphaCentauriTriple
    );
}

#[test]
fn test_alpha_centauri_ab_periastron_passage_s_type_stability_and_multi_star_heating() {
    let mut app = create_alpha_cen_test_app();
    app.world_mut()
        .resource_mut::<Messages<LoadScenarioEvent>>()
        .write(LoadScenarioEvent(ScenarioPreset::AlphaCentauriTriple));
    app.update();

    {
        let mut cfg = app.world_mut().resource_mut::<SimulationConfig>();
        cfg.base_dt_yr = 0.0005;
    }
    {
        let mut tw = app.world_mut().resource_mut::<TimeWarp>();
        tw.is_paused = false;
        tw.multiplier = 400.0;
    }

    // Advance ~45 years from apastron (35.52 AU) through periastron (11.28 AU)
    let mut min_ab_sep = f64::MAX;
    let mut max_ab_sep = 0.0_f64;
    let mut apastron_bb_eq_temp = None;
    let mut periastron_bb_eq_temp = 0.0_f32;

    for step in 0..240 {
        app.update();
        let mut a_pos = DVec3::ZERO;
        let mut b_pos = DVec3::ZERO;
        let mut bb_eq_t = 0.0_f32;

        let mut q = app.world_mut().query::<(
            &CelestialBody,
            &SimPosition,
            Option<&PlanetaryClimate>,
            Option<&CentralStar>,
        )>();
        for (body, pos, opt_clim, opt_star) in q.iter(app.world()) {
            if opt_star.is_some() {
                a_pos = pos.0;
            } else if body.name.contains("Alpha Centauri B") {
                b_pos = pos.0;
            } else if body.name.contains("Alpha Cen Bb")
                && let Some(clim) = opt_clim
            {
                bb_eq_t = clim.equilibrium_temperature_k;
            }
        }

        let sep = (b_pos - a_pos).length();
        min_ab_sep = min_ab_sep.min(sep);
        max_ab_sep = max_ab_sep.max(sep);
        if step == 4 && bb_eq_t > 0.0 {
            apastron_bb_eq_temp = Some(bb_eq_t);
        }
        if sep < 13.5 && bb_eq_t > periastron_bb_eq_temp {
            periastron_bb_eq_temp = bb_eq_t;
        }
    }

    assert!(
        (10.5..=12.5).contains(&min_ab_sep),
        "Alpha Cen AB must swing through ~11.28 AU periastron (got {min_ab_sep:.2} AU)"
    );
    assert!(
        max_ab_sep > 34.0,
        "Alpha Cen AB must span out to ~35.5 AU apastron (got {max_ab_sep:.2} AU)"
    );

    let ap_t = apastron_bb_eq_temp.expect("Alpha Cen Bb equilibrium temp must be recorded");
    assert!(
        periastron_bb_eq_temp > ap_t + 0.35,
        "Multi-star radiative equilibrium must warm Alpha Cen Bb at AB periastron (apastron={ap_t:.2} K, periastron={periastron_bb_eq_temp:.2} K)"
    );

    // Verify S-type worlds around A, B, and Proxima all survive stably bound
    let mut a_pos = DVec3::ZERO;
    let mut a_vel = DVec3::ZERO;
    let mut chiron_info = None;
    let mut bb_exists = false;
    let mut proxima_b_temp = 0.0_f64;
    let mut q = app.world_mut().query::<(
        &CelestialBody,
        &SimPosition,
        &SimVelocity,
        &Mass,
        &Temperature,
        Option<&CentralStar>,
        Option<&SatelliteOf>,
    )>();
    for (body, pos, vel, mass, temp, opt_star, opt_sat) in q.iter(app.world()) {
        if opt_star.is_some() {
            a_pos = pos.0;
            a_vel = vel.0;
        } else if body.name.contains("Alpha Cen Ab (Chiron)") {
            chiron_info = Some((pos.0, vel.0, mass.0));
        } else if body.name.contains("Alpha Cen Bb") && opt_sat.is_some() {
            bb_exists = true;
        } else if body.name.contains("Proxima b") && opt_sat.is_some() {
            proxima_b_temp = temp.0;
        }
    }
    let (c_pos, c_vel, c_m) = chiron_info.expect("Alpha Cen Ab (Chiron) must survive periastron");
    let c_els =
        state_vectors_to_orbital_elements(c_pos - a_pos, c_vel - a_vel, ALPHA_CEN_A_MASS, c_m)
            .expect("Chiron orbital elements must remain valid");
    assert!(
        c_els.eccentricity < 0.12 && (1.10..=1.40).contains(&c_els.semi_major_axis),
        "Chiron S-type orbit must stay stably bound through AB periastron (a={:.3} AU, e={:.3})",
        c_els.semi_major_axis,
        c_els.eccentricity
    );
    assert!(bb_exists, "Alpha Cen Bb must remain stably bound to Star B");
    assert!(
        proxima_b_temp > 180.0,
        "Proxima b must remain warmed by Proxima Centauri's flux even at >300 AU from AB (got {proxima_b_temp:.1} K)"
    );
}
