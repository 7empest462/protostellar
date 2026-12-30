//! ECS systems driving Big Bang expansion, Pop-III ignition, three-pathway SMBH seeding,
//! super-Eddington JWST Little Red Dot growth, epoch jumps, and LRD system-scale zoom handoff.

use bevy::math::DVec3;
use bevy::prelude::*;

use crate::game::ui::NotificationToast;
use crate::simulation::components::*;
use crate::simulation::relativity::kerr::KerrBlackHole;
use crate::simulation::resources::*;
use crate::simulation::scenarios::{ActiveScenarioState, LoadScenarioEvent, ScenarioPreset};

use super::bbn_recombination::{RecombinationHistory, sync_thermal_history_state};
use super::friedmann::{advance_hybrid_cosmic_clock, sync_friedmann_state_from_clock};
use super::structure_seeds::{
    LYMAN_WERNER_J21_CRIT, evaluate_local_lyman_werner_j21, is_halo_virialized,
    rebuild_cosmology_field,
};
use super::types::{
    COSMOLOGY_BOX_HALF_EXTENT, CosmologicalSeedTelemetry, CosmologyConfig, CosmologyHaloNode,
    CosmologyJumpEpochEvent, CosmologyState, LrdZoomHandoff, ProtogalacticOrbitStar,
    SmhbSeedChannel, ZoomIntoLittleRedDotEvent,
};

/// Main-sequence stellar radius in AU from mass (`R ≈ R☉ · M^0.8`, true physical scale).
fn main_sequence_radius_au(mass_solar: f64) -> f64 {
    0.004_65 * mass_solar.max(0.08).powf(0.8)
}

/// Schwarzschild radius in AU (`2GM/c² ≈ 2.95 km · M/M☉`), true physical scale.
fn schwarzschild_radius_au(mass_solar: f64) -> f64 {
    1.97e-8 * mass_solar.max(1.0)
}

fn halo_render_position(node: &CosmologyHaloNode, universe_visual_radius: f64) -> DVec3 {
    let scale = (universe_visual_radius / COSMOLOGY_BOX_HALF_EXTENT).max(1e-6);
    node.comoving_pos * scale
}

fn protogalactic_star_offset(orbit: &ProtogalacticOrbitStar) -> DVec3 {
    let r = orbit.semi_major_radius;
    let c_p = orbit.phase_rad.cos();
    let s_p = orbit.phase_rad.sin();
    let c_i = orbit.inclination_rad.cos();
    let s_i = orbit.inclination_rad.sin();
    let c_o = orbit.asc_node_rad.cos();
    let s_o = orbit.asc_node_rad.sin();
    // 3D inclined Keplerian ring in XZ galactic plane rotated by ascending node & inclination
    let x_orb = r * c_p;
    let z_orb = r * s_p;
    let y_inc = z_orb * s_i;
    let z_inc = z_orb * c_i;
    DVec3::new(x_orb * c_o - z_inc * s_o, y_inc, x_orb * s_o + z_inc * c_o)
}

fn spawn_protogalactic_orbit_stars(
    commands: &mut Commands,
    node_id: u32,
    host_pos: DVec3,
    channel: SmhbSeedChannel,
) {
    let star_count: u32 = match channel {
        SmhbSeedChannel::LymanWernerDirectCollapse => 8,
        SmhbSeedChannel::ClusterRunawayMedium => 6,
        SmhbSeedChannel::PrimordialBlackHole => 5,
        SmhbSeedChannel::PopIIILightSeed => 3,
    };
    let galaxy_tilt = ((f64::from(node_id) * 1.37).sin()) * 0.42;
    let galaxy_node = f64::from(node_id) * 2.13;
    for k in 0..star_count {
        let frac = (f64::from(k) + 0.5) / f64::from(star_count);
        let semi_major = 180.0 + frac * frac * 1_850.0;
        let inc = galaxy_tilt + ((f64::from(node_id * 13 + k * 7) * 0.91).sin()) * 0.24;
        let asc = galaxy_node + f64::from(k) * 0.35;
        let phase = f64::from(k) * (std::f64::consts::TAU / f64::from(star_count))
            + f64::from(node_id) * 0.7;
        // Inner stars orbit faster (Keplerian differential rotation ~ r^-1/2)
        let omega = (0.58 * (240.0 / semi_major).sqrt()).clamp(0.10, 0.72);
        let orbit = ProtogalacticOrbitStar {
            host_node_id: node_id,
            semi_major_radius: semi_major,
            inclination_rad: inc,
            asc_node_rad: asc,
            phase_rad: phase,
            angular_speed_rad_per_sec: omega,
        };
        let pos = host_pos + protogalactic_star_offset(&orbit);
        let is_hot_ob = !(k + node_id).is_multiple_of(3);
        let (body_type, temp, mass_s) = if is_hot_ob {
            (
                BodyType::MainSequenceStar,
                22_000.0 + f64::from((k * 5) % 4) * 5_500.0,
                14.0 + f64::from(k) * 2.5,
            )
        } else {
            (
                BodyType::MainSequenceStar,
                6_800.0 + f64::from((k * 3) % 4) * 1_400.0,
                2.2 + f64::from(k) * 0.6,
            )
        };
        commands.spawn((
            CelestialBody {
                name: format!("Protogalactic Star G{}-{}", node_id + 1, k + 1),
                body_type,
            },
            Mass(mass_s),
            SimPosition(pos),
            SimVelocity(DVec3::ZERO),
            SimAcceleration::default(),
            Radius(main_sequence_radius_au(mass_s)),
            Temperature(temp),
            Luminosity(2.5e3 * (mass_s / 5.0)),
            Composition::pure_hydrogen(),
            SpinState::default(),
            IgnitionState {
                core_temperature: 3.5e7,
                fusion_fraction: 1.0,
                is_ignited: true,
                shockwave_radius: 0.0,
            },
            StellarEvolutionState {
                phase: StellarEvolutionPhase::MainSequence,
                ..Default::default()
            },
            orbit,
        ));
    }
}

fn spawn_little_red_dot_node(
    commands: &mut Commands,
    node: &CosmologyHaloNode,
    pos: DVec3,
    vel: DVec3,
    redshift: f64,
) -> Entity {
    let bh_seed = 45_000.0 + f64::from(4 - node.node_id.min(3)) * 18_000.0;
    let cocoon_m = 65_000.0 + f64::from(4 - node.node_id.min(3)) * 15_000.0;
    let total_m = bh_seed + cocoon_m;
    commands
        .spawn((
            CelestialBody {
                name: format!("JWST Little Red Dot #{}", node.node_id + 1),
                body_type: BodyType::QuasiStar,
            },
            Mass(total_m),
            SimPosition(pos),
            SimVelocity(vel),
            SimAcceleration::default(),
            Radius(22.0),
            Temperature(3_850.0),
            Luminosity(8.0e9),
            Composition::pure_hydrogen(),
            SpinState::default(),
            IgnitionState {
                core_temperature: 5.5e7,
                fusion_fraction: 0.0,
                is_ignited: true,
                shockwave_radius: 0.0,
            },
            StellarEvolutionState {
                phase: StellarEvolutionPhase::MainSequence,
                ..Default::default()
            },
            BlackHoleStarState {
                black_hole_mass_solar: bh_seed,
                cocoon_mass_solar: cocoon_m,
                cocoon_radius_au: 22.0,
                eddington_ratio: 4.2,
                blowout_progress: 0.0,
                super_eddington_active: true,
                is_blown_out: false,
                accreted_envelope_mass: 0.0,
                jet_travel_distance_au: 0.0,
            },
            KerrBlackHole::new(bh_seed, 0.86, -DVec3::Y),
            CosmologicalSeedTelemetry {
                node_id: node.node_id,
                seed_channel: SmhbSeedChannel::LymanWernerDirectCollapse,
                birth_redshift: redshift,
                host_halo_mass_solar: node.host_halo_mass_solar,
                lyman_werner_j21: node.lyman_werner_j21,
                hydrogen_column_density_cm2: 6.5e23,
                is_little_red_dot: true,
            },
        ))
        .id()
}

fn spawn_cosmology_node_entity(
    commands: &mut Commands,
    node: &CosmologyHaloNode,
    effective_channel: SmhbSeedChannel,
    redshift: f64,
    universe_visual_radius: f64,
) -> Entity {
    let pos = halo_render_position(node, universe_visual_radius);
    let vel = DVec3::ZERO;

    match effective_channel {
        SmhbSeedChannel::PrimordialBlackHole => {
            let mass_s = 1_200.0 + node.sigma_peak * 450.0;
            commands
                .spawn((
                    CelestialBody {
                        name: format!("Primordial BH #{}", node.node_id + 1),
                        body_type: BodyType::BlackHole,
                    },
                    Mass(mass_s),
                    SimPosition(pos),
                    SimVelocity(vel),
                    SimAcceleration::default(),
                    Radius(schwarzschild_radius_au(mass_s)),
                    Temperature(12_000.0),
                    Luminosity(4.0e4),
                    Composition::pure_hydrogen(),
                    SpinState::default(),
                    KerrBlackHole::new(mass_s, 0.35, -DVec3::Y),
                    CosmologicalSeedTelemetry {
                        node_id: node.node_id,
                        seed_channel: SmhbSeedChannel::PrimordialBlackHole,
                        birth_redshift: redshift,
                        host_halo_mass_solar: node.host_halo_mass_solar,
                        lyman_werner_j21: node.lyman_werner_j21,
                        hydrogen_column_density_cm2: 4.0e22,
                        is_little_red_dot: false,
                    },
                ))
                .id()
        }
        SmhbSeedChannel::PopIIILightSeed => {
            let mass_s = (75.0 + (f64::from(node.node_id) % 5.0) * 48.0).clamp(60.0, 290.0);
            commands
                .spawn((
                    CelestialBody {
                        name: format!("Pop-III Halo #{}", node.node_id + 1),
                        body_type: BodyType::PopulationIIIStar,
                    },
                    Mass(mass_s),
                    SimPosition(pos),
                    SimVelocity(vel),
                    SimAcceleration::default(),
                    Radius(main_sequence_radius_au(mass_s) * 1.8),
                    Temperature(85_000.0),
                    Luminosity(1.2e6 * (mass_s / 100.0)),
                    Composition::pure_hydrogen(),
                    SpinState::default(),
                    IgnitionState {
                        core_temperature: 1.1e8,
                        fusion_fraction: 1.0,
                        is_ignited: true,
                        shockwave_radius: 0.0,
                    },
                    StellarEvolutionState {
                        phase: StellarEvolutionPhase::MainSequence,
                        ..Default::default()
                    },
                    CosmologicalSeedTelemetry {
                        node_id: node.node_id,
                        seed_channel: SmhbSeedChannel::PopIIILightSeed,
                        birth_redshift: redshift,
                        host_halo_mass_solar: node.host_halo_mass_solar,
                        lyman_werner_j21: node.lyman_werner_j21,
                        hydrogen_column_density_cm2: 1.5e21,
                        is_little_red_dot: false,
                    },
                ))
                .id()
        }
        SmhbSeedChannel::ClusterRunawayMedium => {
            let mass_s = 1_800.0 + (f64::from(node.node_id) % 4.0) * 850.0;
            commands
                .spawn((
                    CelestialBody {
                        name: format!("Cluster IMBH Seed #{}", node.node_id + 1),
                        body_type: BodyType::BlackHole,
                    },
                    Mass(mass_s),
                    SimPosition(pos),
                    SimVelocity(vel),
                    SimAcceleration::default(),
                    Radius(schwarzschild_radius_au(mass_s)),
                    Temperature(22_000.0),
                    Luminosity(2.5e5),
                    Composition::pure_hydrogen(),
                    SpinState::default(),
                    KerrBlackHole::new(mass_s, 0.72, -DVec3::Y),
                    CosmologicalSeedTelemetry {
                        node_id: node.node_id,
                        seed_channel: SmhbSeedChannel::ClusterRunawayMedium,
                        birth_redshift: redshift,
                        host_halo_mass_solar: node.host_halo_mass_solar,
                        lyman_werner_j21: node.lyman_werner_j21,
                        hydrogen_column_density_cm2: 8.0e22,
                        is_little_red_dot: false,
                    },
                ))
                .id()
        }
        SmhbSeedChannel::LymanWernerDirectCollapse => {
            spawn_little_red_dot_node(commands, node, pos, vel, redshift)
        }
    }
}

fn spawn_virialized_halos_and_update_census(
    commands: &mut Commands,
    state: &mut CosmologyState,
    config: &CosmologyConfig,
) {
    if state.halos.iter().all(|h| h.has_spawned) {
        return;
    }
    let z = state.redshift;
    let a = state.scale_factor;

    for node in &mut state.halos {
        if node.has_spawned
            || node.seed_channel == SmhbSeedChannel::LymanWernerDirectCollapse
            || !is_halo_virialized(node, a, z, config)
        {
            continue;
        }

        let ent = spawn_cosmology_node_entity(
            commands,
            node,
            node.seed_channel,
            z,
            state.universe_visual_radius,
        );
        let host_pos = halo_render_position(node, state.universe_visual_radius);
        spawn_protogalactic_orbit_stars(commands, node.node_id, host_pos, node.seed_channel);
        node.entity = Some(ent);
        node.has_spawned = true;

        match node.seed_channel {
            SmhbSeedChannel::PrimordialBlackHole => state.pbh_count += 1,
            SmhbSeedChannel::PopIIILightSeed => state.pop3_count += 1,
            SmhbSeedChannel::ClusterRunawayMedium => state.medium_seed_bh_count += 1,
            SmhbSeedChannel::LymanWernerDirectCollapse => {}
        }
    }

    let j21_values: Vec<f64> = state
        .halos
        .iter()
        .map(|h| evaluate_local_lyman_werner_j21(h.node_id, h.comoving_pos, &state.halos, config))
        .collect();

    for (i, node) in state.halos.iter_mut().enumerate() {
        node.lyman_werner_j21 = j21_values.get(i).copied().unwrap_or(0.0);
        if node.has_spawned || !is_halo_virialized(node, a, z, config) {
            continue;
        }

        let effective_channel = if node.seed_channel == SmhbSeedChannel::LymanWernerDirectCollapse
            && node.lyman_werner_j21 < LYMAN_WERNER_J21_CRIT
        {
            SmhbSeedChannel::ClusterRunawayMedium
        } else {
            node.seed_channel
        };

        let ent = spawn_cosmology_node_entity(
            commands,
            node,
            effective_channel,
            z,
            state.universe_visual_radius,
        );
        let host_pos = halo_render_position(node, state.universe_visual_radius);
        spawn_protogalactic_orbit_stars(commands, node.node_id, host_pos, effective_channel);
        node.entity = Some(ent);
        node.has_spawned = true;
        node.seed_channel = effective_channel;

        match effective_channel {
            SmhbSeedChannel::PrimordialBlackHole => state.pbh_count += 1,
            SmhbSeedChannel::PopIIILightSeed => state.pop3_count += 1,
            SmhbSeedChannel::ClusterRunawayMedium => state.medium_seed_bh_count += 1,
            SmhbSeedChannel::LymanWernerDirectCollapse => state.lrd_count += 1,
        }
    }
}

type CosmologySeedsQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut CelestialBody,
        &'static mut SimPosition,
        &'static mut Mass,
        &'static mut Radius,
        &'static mut CosmologicalSeedTelemetry,
        Option<&'static mut BlackHoleStarState>,
        Option<&'static mut KerrBlackHole>,
    ),
>;

fn grow_early_smbhs_and_collapse_pop3(
    state: &mut CosmologyState,
    dt_myr: f64,
    seeds_q: &mut CosmologySeedsQuery<'_, '_>,
) {
    let mut max_bh = 0.0_f64;
    let mut active_ionizers = 0u32;

    for (ent, mut body, mut sim_pos, mut mass, mut rad, mut tele, opt_bhs, opt_kerr) in
        seeds_q.iter_mut()
    {
        if let Some(node) = state.halos.iter().find(|h| h.entity == Some(ent)) {
            sim_pos.0 = halo_render_position(node, state.universe_visual_radius);
        }
        active_ionizers += 1;
        // Short-lived Pop-III stars (~3 Myr lifetime) collapse into Light-Seed BHs once z drops by ~2.5
        if tele.seed_channel == SmhbSeedChannel::PopIIILightSeed
            && body.body_type == BodyType::PopulationIIIStar
            && state.redshift < (tele.birth_redshift - 2.4).max(8.0)
        {
            body.body_type = BodyType::BlackHole;
            body.name = format!("Pop-III Light BH Seed #{}", tele.node_id + 1);
            mass.0 = (mass.0 * 0.72).max(95.0);
            rad.0 = schwarzschild_radius_au(mass.0);
            state.light_seed_bh_count += 1;
            if let Some(node) = state.halos.iter_mut().find(|h| h.entity == Some(ent)) {
                node.has_collapsed_to_bh = true;
            }
        }

        if dt_myr > 0.0 {
            if let Some(mut bhs) = opt_bhs {
                // Super-Eddington cold filamentary inflow feeding JWST Little Red Dots (Salpeter time ~45 Myr)
                let growth_rate = (bhs.eddington_ratio * dt_myr / 45.0).clamp(0.0, 0.35);
                let dm_bh = (bhs.black_hole_mass_solar * growth_rate).min(3.5e6);
                bhs.black_hole_mass_solar = (bhs.black_hole_mass_solar + dm_bh).min(1.5e7);
                // Cold cosmic-web filaments replenish the dense crimson hydrogen cocoon
                bhs.cocoon_mass_solar = (bhs.cocoon_mass_solar + dm_bh * 0.35).clamp(2.5e4, 4.5e6);
                bhs.accreted_envelope_mass += dm_bh;
                bhs.cocoon_radius_au =
                    (22.0 + (bhs.black_hole_mass_solar / 1.0e5).cbrt() * 4.5).clamp(22.0, 44.0);
                rad.0 = bhs.cocoon_radius_au;
                mass.0 = bhs.total_mass_solar();
                tele.hydrogen_column_density_cm2 =
                    (3.5e23 * (bhs.cocoon_mass_solar / 8.0e4).powf(0.35)).clamp(1.0e23, 2.5e24);
                if let Some(mut kerr) = opt_kerr {
                    kerr.recalculate(bhs.black_hole_mass_solar);
                }
                max_bh = max_bh.max(bhs.black_hole_mass_solar);
            } else if body.body_type == BodyType::BlackHole {
                // Eddington-limited Bondi/filament growth for Light/Medium/PBH seeds
                let edd_factor = match tele.seed_channel {
                    SmhbSeedChannel::ClusterRunawayMedium => 1.6,
                    SmhbSeedChannel::PrimordialBlackHole => 1.8,
                    _ => 0.85,
                };
                let growth_rate = (edd_factor * dt_myr / 45.0).clamp(0.0, 0.25);
                mass.0 = (mass.0 * (1.0 + growth_rate)).min(2.5e6);
                if let Some(mut kerr) = opt_kerr {
                    kerr.recalculate(mass.0);
                }
                max_bh = max_bh.max(mass.0);
            }
        } else if let Some(bhs) = opt_bhs {
            max_bh = max_bh.max(bhs.black_hole_mass_solar);
        } else if body.body_type == BodyType::BlackHole {
            max_bh = max_bh.max(mass.0);
        }
    }

    state.max_smbh_mass_solar = max_bh;

    // Volume-filling Cosmic Reionization Q_HII (z = 22 -> 5.8) driven by Pop-III + LRD ionizing photons
    state.reionized_fraction = if state.redshift > 26.0 || active_ionizers == 0 {
        0.0
    } else {
        let z_prog = ((20.0 - state.redshift) / 14.0).clamp(0.0, 1.0);
        let source_boost = ((f64::from(active_ionizers) / 12.0).min(1.3))
            * (1.0 + 0.25 * f64::from(state.lrd_count));
        (z_prog * z_prog * source_boost).clamp(0.0, 1.0)
    };
}

/// Main ECS system stepping the Big Bang → Inflation → Recombination → Cosmic Web → LRD simulation.
#[allow(
    clippy::too_many_arguments,
    reason = "Coordinates cosmology clock, thermal history, halo spawning, and SMBH/LRD growth"
)]
pub fn step_cosmology_evolution_system(
    mut commands: Commands,
    time: Res<Time>,
    time_warp: Res<TimeWarp>,
    mut sim_time: ResMut<SimTime>,
    scenario_state: Option<Res<ActiveScenarioState>>,
    config: Res<CosmologyConfig>,
    mut recombination_history: ResMut<RecombinationHistory>,
    mut state: ResMut<CosmologyState>,
    mut seeds_q: CosmologySeedsQuery<'_, '_>,
    mut orbit_stars_q: Query<
        (&mut ProtogalacticOrbitStar, &mut SimPosition),
        Without<CosmologicalSeedTelemetry>,
    >,
) {
    let is_active = scenario_state
        .as_deref()
        .is_some_and(|s| s.current_preset == ScenarioPreset::BigBangCosmology);
    state.active = is_active;
    if !is_active {
        return;
    }

    if state.modes.is_empty() {
        rebuild_cosmology_field(&mut state, &config);
    }

    let prev_years = state.cosmic_time_years;
    let is_advancing = !time_warp.is_paused || time_warp.step_once;
    let real_dt = f64::from(time.delta_secs()).clamp(1.0 / 120.0, 0.05);
    if is_advancing {
        // Map Protostellar's TimeWarp multiplier cleanly to a smooth visual cosmology pace:
        // Real-Time (multiplier << 1) -> ultra-gentle sandbox pace; 11d/s (1.0) -> standard pace;
        // higher warps -> faster cosmic evolution & expansion.
        let warp_factor = if time_warp.multiplier <= 1.0e-3 {
            0.12
        } else if time_warp.multiplier <= 1.0 {
            0.18 + 0.82 * time_warp.multiplier.max(0.05)
        } else {
            (1.0 + time_warp.multiplier.log10() * 0.75).clamp(1.0, 8.0)
        };
        advance_hybrid_cosmic_clock(
            &mut state,
            &config,
            real_dt,
            warp_factor,
            time_warp.direction_sign(),
        );
    } else {
        sync_friedmann_state_from_clock(&mut state, &config);
    }

    if let Err(error) = sync_thermal_history_state(&mut state, &config, &mut recombination_history)
    {
        bevy::log::error!("Failed to update HYREC-2 cosmology history: {error}");
    }
    sim_time.elapsed_years = state.cosmic_time_years;

    let dt_myr = ((state.cosmic_time_years - prev_years) / 1.0e6).max(0.0);
    spawn_virialized_halos_and_update_census(&mut commands, &mut state, &config);
    grow_early_smbhs_and_collapse_pop3(&mut state, dt_myr, &mut seeds_q);

    // Advance protogalactic stars orbiting each expanding Little Red Dot / SMBH host
    let orbit_dt = if is_advancing {
        real_dt * time_warp.direction_sign()
    } else {
        0.0
    };
    for (mut orbit, mut pos) in &mut orbit_stars_q {
        orbit.phase_rad = (orbit.phase_rad + orbit.angular_speed_rad_per_sec * orbit_dt)
            .rem_euclid(std::f64::consts::TAU);
        if let Some(node) = state.halos.iter().find(|h| h.node_id == orbit.host_node_id) {
            let host_pos = halo_render_position(node, state.universe_visual_radius);
            pos.0 = host_pos + protogalactic_star_offset(&orbit);
        }
    }
}

/// Handles one-click epoch jumps from the Cosmology Lab UI drawer, cleanly despawning future
/// halo entities when jumping backward in cosmic time.
#[allow(
    clippy::too_many_arguments,
    reason = "Synchronizes epoch jump with cosmology clock, halo entity cleanup, and toast"
)]
pub fn handle_cosmology_epoch_jump_system(
    mut commands: Commands,
    mut events: MessageReader<CosmologyJumpEpochEvent>,
    config: Res<CosmologyConfig>,
    mut recombination_history: ResMut<RecombinationHistory>,
    mut state: ResMut<CosmologyState>,
    mut sim_time: ResMut<SimTime>,
    mut toast: Option<ResMut<NotificationToast>>,
    existing_seeds: Query<
        Entity,
        Or<(
            With<CosmologicalSeedTelemetry>,
            With<ProtogalacticOrbitStar>,
        )>,
    >,
) {
    let Some(target_epoch) = events.read().last().map(|e| e.0) else {
        return;
    };
    if !state.active {
        return;
    }

    let target_log_sec = target_epoch.jump_log10_seconds();
    if target_log_sec < state.log10_cosmic_seconds {
        for ent in existing_seeds.iter() {
            if let Ok(mut cmd) = commands.get_entity(ent) {
                cmd.try_despawn();
            }
        }
        rebuild_cosmology_field(&mut state, &config);
    }

    state.log10_cosmic_seconds = target_log_sec;
    sync_friedmann_state_from_clock(&mut state, &config);
    if let Err(error) = sync_thermal_history_state(&mut state, &config, &mut recombination_history)
    {
        bevy::log::error!("Failed to update HYREC-2 cosmology history after epoch jump: {error}");
    }
    sim_time.elapsed_years = state.cosmic_time_years;

    if let Some(ref mut t) = toast {
        t.message = format!(
            "🌌 Jumped to {} (z = {:.1})",
            target_epoch.label(),
            state.redshift
        );
        t.timer = 3.5;
    }
}

/// Handles zooming from a selected cosmological JWST Little Red Dot into the 60 AU
/// system-scale `ScenarioPreset::LittleRedDot` simulation with its evolved BH + cocoon masses.
pub fn handle_zoom_into_lrd_system(
    mut events: MessageReader<ZoomIntoLittleRedDotEvent>,
    mut state: ResMut<CosmologyState>,
    mut scenario_events: MessageWriter<LoadScenarioEvent>,
    mut toast: Option<ResMut<NotificationToast>>,
) {
    let Some(ev) = events.read().last().copied() else {
        return;
    };
    state.pending_lrd_zoom = Some(LrdZoomHandoff {
        bh_mass_solar: ev.bh_mass_solar.clamp(1.0e4, 2.0e7),
        cocoon_mass_solar: ev.cocoon_mass_solar.clamp(1.0e4, 5.0e6),
        birth_redshift: ev.birth_redshift,
        host_halo_mass_solar: ev.host_halo_mass_solar,
    });
    scenario_events.write(LoadScenarioEvent(ScenarioPreset::LittleRedDot));
    if let Some(ref mut t) = toast {
        t.message = format!(
            "🔭 Zooming into JWST Little Red Dot (z = {:.1}, BH = {:.2e} M☉)!",
            ev.birth_redshift, ev.bh_mass_solar
        );
        t.timer = 4.5;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spawn_test_halos(
        mut commands: Commands,
        mut state: ResMut<CosmologyState>,
        config: Res<CosmologyConfig>,
    ) {
        spawn_virialized_halos_and_update_census(&mut commands, &mut state, &config);
    }

    #[test]
    fn virialized_pop_iii_source_illuminates_same_epoch_direct_collapse_halo() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<CosmologyState>()
            .init_resource::<CosmologyConfig>()
            .add_systems(Update, spawn_test_halos);

        let mut config = app.world_mut().resource_mut::<CosmologyConfig>();
        config.lyman_werner_efficiency = 5.0;

        let mut state = app.world_mut().resource_mut::<CosmologyState>();
        state.scale_factor = 1.0;
        state.redshift = 0.0;
        state.halos = vec![
            CosmologyHaloNode {
                node_id: 0,
                comoving_pos: DVec3::ZERO,
                sigma_peak: 5.0,
                collapse_redshift: 0.0,
                host_halo_mass_solar: 1.0e8,
                seed_channel: SmhbSeedChannel::PopIIILightSeed,
                lyman_werner_j21: 0.0,
                has_spawned: false,
                has_collapsed_to_bh: false,
                entity: None,
            },
            CosmologyHaloNode {
                node_id: 1,
                comoving_pos: DVec3::ZERO,
                sigma_peak: 5.0,
                collapse_redshift: 0.0,
                host_halo_mass_solar: 1.0e8,
                seed_channel: SmhbSeedChannel::LymanWernerDirectCollapse,
                lyman_werner_j21: 0.0,
                has_spawned: false,
                has_collapsed_to_bh: false,
                entity: None,
            },
        ];

        app.update();

        let state = app.world().resource::<CosmologyState>();
        assert_eq!(state.lrd_count, 1);
        assert!(state.halos[1].lyman_werner_j21 >= LYMAN_WERNER_J21_CRIT);
        assert_eq!(
            state.halos[1].seed_channel,
            SmhbSeedChannel::LymanWernerDirectCollapse
        );
    }
}
