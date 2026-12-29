//! Big Bang, Cosmic Inflation & Early SMBH / JWST Little Red Dot scenario initializer.

use bevy::prelude::*;

use crate::simulation::cosmology::{
    CosmologyConfig, CosmologyState, RecombinationHistory, rebuild_cosmology_field,
    sync_friedmann_state_from_clock, sync_thermal_history_state,
};
use crate::simulation::resources::DiskParameters;

/// Initializes disk/domain parameters for the 10 cMpc comoving `BigBangCosmology` volume.
/// Cosmological halo nodes (Pop-III stars, BH seeds, and JWST Little Red Dots) spawn
/// dynamically as cosmic time advances through virialization (`step_cosmology_evolution_system`).
pub fn spawn_big_bang_cosmology_scenario(disk_params: &mut DiskParameters) -> Option<Entity> {
    disk_params.central_star_mass = 0.0;
    disk_params.inner_radius_au = 15.0;
    disk_params.outer_radius_au = 75_000.0;
    disk_params.disk_mass = 1.0;
    disk_params.gas_disk_lifetime_yr = 0.0;
    None
}

/// Resets `CosmologyState` to $t = 10^{-36}\text{ s}$ (Slow-Roll Inflation) and regenerates
/// the deterministic 3D inflationary perturbation spectrum & halo peak catalog.
pub fn reset_cosmology_for_big_bang(
    state: &mut CosmologyState,
    config: &CosmologyConfig,
    recombination_history: &mut RecombinationHistory,
) -> Result<(), String> {
    let pending = state.pending_lrd_zoom;
    *state = CosmologyState {
        active: true,
        pending_lrd_zoom: pending,
        ..Default::default()
    };
    rebuild_cosmology_field(state, config);
    sync_friedmann_state_from_clock(state, config);
    sync_thermal_history_state(state, config, recombination_history)
}
