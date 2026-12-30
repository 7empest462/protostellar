use super::*;

pub(super) struct PhysicsSystemContext {
    pub(super) star_index: Option<usize>,
    pub(super) star_mass: f64,
    pub(super) star_pos: DVec3,
    pub(super) inner_companion_radius: Option<f64>,
    pub(super) is_little_red_dot: bool,
    pub(super) is_compact_system: bool,
    pub(super) is_gmc_cluster: bool,
    pub(super) gmc_central_index: Option<usize>,
    pub(super) is_galaxy_collision: bool,
    pub(super) is_unpinned_inertial: bool,
    pub(super) n_substeps: usize,
    pub(super) sub_dt: f64,
}

fn compute_inner_stellar_companion_radius(
    body_data: &[PhysicsBodyEntry],
    star_pos: DVec3,
    star_mass: f64,
) -> Option<f64> {
    if star_mass <= 1e-6 {
        return None;
    }
    body_data
        .iter()
        .filter(|b| {
            !b.is_central_star && b.body_type.is_star_or_remnant() && b.mass >= 0.05 * star_mass
        })
        .map(|b| (b.pos - star_pos).length())
        .min_by(f64::total_cmp)
}

struct PhysicsSystemRegime {
    star_index: Option<usize>,
    star_mass: f64,
    star_pos: DVec3,
    is_little_red_dot: bool,
    is_compact_system: bool,
    is_first_galaxies: bool,
    is_gmc_cluster: bool,
    gmc_central_index: Option<usize>,
    is_galaxy_collision: bool,
    is_unpinned_inertial: bool,
    is_smbh: bool,
    has_black_hole: bool,
}

fn classify_physics_system(
    body_data: &[PhysicsBodyEntry],
    scenario_state: Option<&ActiveScenarioState>,
    disk_params: &DiskParameters,
    has_shkadov_star: bool,
) -> PhysicsSystemRegime {
    let is_gmc_cluster =
        scenario_state.is_some_and(|s| s.current_preset == ScenarioPreset::MolecularCloudCluster);
    let gmc_central_index = is_gmc_cluster
        .then(|| body_data.iter().position(|b| b.is_central_star))
        .flatten();
    let is_galaxy_collision = scenario_state
        .is_some_and(|s| s.current_preset == ScenarioPreset::GalacticCollision)
        || disk_params.outer_radius_au >= 10_000.0;
    let is_cosmology = scenario_state.is_some_and(|s| {
        matches!(
            s.current_preset,
            ScenarioPreset::BigBangCosmology | ScenarioPreset::DegenerateBlackHoleEra
        )
    });
    let is_globular = scenario_state
        .is_some_and(|s| s.current_preset == ScenarioPreset::GlobularClusterCoreCollapse);
    let is_first_galaxies =
        scenario_state.is_some_and(|s| s.current_preset == ScenarioPreset::FirstGalaxies);
    let is_unpinned_inertial =
        is_galaxy_collision || is_cosmology || is_globular || is_first_galaxies || has_shkadov_star;
    let central_idx = body_data.iter().position(|b| b.is_central_star);
    let star_index = if is_unpinned_inertial || is_gmc_cluster {
        None
    } else {
        central_idx
    };
    let star_prop_idx =
        if is_galaxy_collision || is_gmc_cluster || is_cosmology || is_first_galaxies {
            None
        } else {
            central_idx
        };
    let (star_mass, star_pos, is_central_quasi) = central_star_properties(
        body_data,
        star_prop_idx,
        is_gmc_cluster || is_galaxy_collision || is_cosmology || is_first_galaxies,
    );
    let has_black_hole = body_data.iter().any(|b| b.body_type == BodyType::BlackHole);
    let is_little_red_dot = !is_gmc_cluster
        && !is_galaxy_collision
        && !is_cosmology
        && (scenario_state.is_some_and(|s| s.current_preset == ScenarioPreset::LittleRedDot)
            || is_central_quasi);
    let is_compact_system = (star_mass < 0.25 && disk_params.outer_radius_au < 1.0)
        || scenario_state.is_some_and(|s| s.current_preset == ScenarioPreset::Trappist1System);
    let is_smbh =
        !is_gmc_cluster && !is_galaxy_collision && !is_first_galaxies && star_mass > 100_000.0;
    PhysicsSystemRegime {
        star_index,
        star_mass,
        star_pos,
        is_little_red_dot,
        is_compact_system,
        is_first_galaxies,
        is_gmc_cluster,
        gmc_central_index,
        is_galaxy_collision,
        is_unpinned_inertial,
        is_smbh,
        has_black_hole,
    }
}

fn central_star_properties(
    body_data: &[PhysicsBodyEntry],
    star_index: Option<usize>,
    has_no_central_star: bool,
) -> (f64, DVec3, bool) {
    if let Some(body) = star_index.and_then(|idx| body_data.get(idx)) {
        (body.mass, body.pos, body.body_type == BodyType::QuasiStar)
    } else if has_no_central_star {
        (0.0, DVec3::ZERO, false)
    } else {
        (1.0, DVec3::ZERO, false)
    }
}

struct PhysicsStepBudget {
    max_substeps: usize,
    effective_dt: f64,
}

fn physics_step_budget(
    body_data: &[PhysicsBodyEntry],
    regime: &PhysicsSystemRegime,
    config: &SimulationConfig,
    dt: f64,
) -> PhysicsStepBudget {
    let max_substeps = if regime.is_galaxy_collision || regime.is_first_galaxies {
        64
    } else if regime.is_gmc_cluster {
        config.max_substeps_per_frame.clamp(1, 64)
    } else if regime.is_smbh
        || regime.is_little_red_dot
        || regime.is_compact_system
        || (regime.has_black_hole && !regime.is_gmc_cluster)
    {
        config.max_substeps_per_frame.max(128)
    } else if body_data.len() > 300 {
        config.max_substeps_per_frame.clamp(1, 16)
    } else {
        config.max_substeps_per_frame
    };
    let effective_dt = if regime.is_galaxy_collision || regime.is_first_galaxies {
        0.25
    } else if regime.is_gmc_cluster {
        0.08
    } else if regime.is_smbh {
        dt.min(0.000_005)
    } else if regime.is_little_red_dot || regime.is_compact_system || regime.has_black_hole {
        dt.min(0.00004)
    } else if body_data.len() > 300 {
        (dt * 2.5).max(0.002)
    } else {
        dt
    };
    PhysicsStepBudget {
        max_substeps,
        effective_dt,
    }
}

fn safe_physics_target_dt(
    body_count: usize,
    regime: &PhysicsSystemRegime,
    budget: &PhysicsStepBudget,
    target_dt: f64,
    time_warp_multiplier: f64,
    dyn_limit: Option<f64>,
) -> f64 {
    if regime.is_galaxy_collision || regime.is_first_galaxies {
        target_dt.min(10.0)
    } else if regime.is_gmc_cluster {
        target_dt.min(budget.max_substeps as f64 * budget.effective_dt)
    } else if body_count > 300 && time_warp_multiplier > 100_000.0 {
        target_dt
            .min(budget.max_substeps as f64 * budget.effective_dt)
            .min(dyn_limit.map_or(f64::INFINITY, |cap| budget.max_substeps as f64 * cap))
    } else if let Some(cap) = dyn_limit {
        target_dt.min(budget.max_substeps as f64 * cap)
    } else {
        target_dt
    }
}

fn physics_substep_parameters(
    target_dt: f64,
    dyn_limit: Option<f64>,
    regime: &PhysicsSystemRegime,
    budget: &PhysicsStepBudget,
) -> (usize, f64) {
    let step_dt =
        if regime.is_galaxy_collision || regime.is_first_galaxies || regime.is_gmc_cluster {
            budget.effective_dt
        } else {
            dyn_limit.map_or(budget.effective_dt, |cap| budget.effective_dt.min(cap))
        }
        .max(1e-12);
    let n_substeps = ((target_dt / step_dt).ceil() as usize).clamp(1, budget.max_substeps);
    (n_substeps, target_dt / n_substeps as f64)
}

#[allow(
    clippy::too_many_arguments,
    reason = "Analyzes physics regime, substeps, and inertial frame state"
)]
pub(super) fn analyze_physics_system(
    body_data: &mut [PhysicsBodyEntry],
    scenario_state: Option<&ActiveScenarioState>,
    disk_params: &DiskParameters,
    config: &SimulationConfig,
    dt: f64,
    target_dt: f64,
    time_warp_multiplier: f64,
    softening_sq: f64,
    has_shkadov_star: bool,
    massive_indices: &mut Vec<usize>,
) -> PhysicsSystemContext {
    let regime = classify_physics_system(body_data, scenario_state, disk_params, has_shkadov_star);
    let budget = physics_step_budget(body_data, &regime, config, dt);
    massive_indices.clear();
    massive_indices.extend(
        body_data
            .iter()
            .enumerate()
            .filter(|(_, b)| is_massive_gravity_source(b.mass, b.body_type, b.is_central_star))
            .map(|(i, _)| i),
    );
    let dyn_limit = compute_dynamical_dt_limit(
        body_data,
        massive_indices,
        regime.star_index,
        regime.star_pos,
        regime.star_mass,
    );
    let safe_target_dt = safe_physics_target_dt(
        body_data.len(),
        &regime,
        &budget,
        target_dt,
        time_warp_multiplier,
        dyn_limit,
    );
    let (n_substeps, sub_dt) =
        physics_substep_parameters(safe_target_dt, dyn_limit, &regime, &budget);
    let inner_companion_radius =
        compute_inner_stellar_companion_radius(body_data, regime.star_pos, regime.star_mass);
    initialize_zero_body_accelerations(
        body_data,
        regime.star_pos,
        regime.star_mass,
        softening_sq,
        regime.is_gmc_cluster || regime.is_unpinned_inertial,
        inner_companion_radius,
    );
    PhysicsSystemContext {
        star_index: regime.star_index,
        star_mass: regime.star_mass,
        star_pos: regime.star_pos,
        inner_companion_radius,
        is_little_red_dot: regime.is_little_red_dot,
        is_compact_system: regime.is_compact_system,
        is_gmc_cluster: regime.is_gmc_cluster,
        gmc_central_index: regime.gmc_central_index,
        is_galaxy_collision: regime.is_galaxy_collision,
        is_unpinned_inertial: regime.is_unpinned_inertial,
        n_substeps,
        sub_dt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_galaxies_uses_an_unpinned_protogalactic_physics_regime() {
        let body = PhysicsBodyEntry {
            entity: Entity::PLACEHOLDER,
            mass: 6.5e6,
            pos: DVec3::ZERO,
            vel: DVec3::ZERO,
            acc: DVec3::ZERO,
            radius: 36.0,
            body_type: BodyType::QuasiStar,
            satellite: None,
            is_central_star: true,
            role_flags: 0,
        };
        let scenario = ActiveScenarioState {
            current_preset: ScenarioPreset::FirstGalaxies,
            ..default()
        };
        let regime = classify_physics_system(
            std::slice::from_ref(&body),
            Some(&scenario),
            &DiskParameters {
                outer_radius_au: 6_000.0,
                ..default()
            },
            false,
        );

        assert!(regime.is_unpinned_inertial);
        assert!(!regime.is_smbh);
        assert!(regime.is_first_galaxies);
        let budget = physics_step_budget(
            std::slice::from_ref(&body),
            &regime,
            &SimulationConfig::default(),
            1.0,
        );
        assert_eq!(budget.max_substeps, 64);
        assert_eq!(budget.effective_dt, 0.25);
    }

    #[test]
    fn first_galaxies_uses_protogalactic_softening() {
        let scenario = ActiveScenarioState {
            current_preset: ScenarioPreset::FirstGalaxies,
            ..default()
        };
        let softening = super::super::compute_effective_softening_au(
            Some(&scenario),
            &DiskParameters {
                outer_radius_au: 6_000.0,
                ..default()
            },
            &SimulationConfig::default(),
        );

        assert!(softening >= 20.0);
    }
}
