//! Scenario #4: Globular Cluster Core Collapse (3D Gravothermal Catastrophe).
//!
//! Spawns a dense 64-body Plummer-sphere star cluster containing stellar-mass black holes,
//! neutron stars, massive O/B/A stars, solar-type stars, and red dwarfs. As the cluster
//! evolves, Chandrasekhar dynamical friction drives heavy stars & compact remnants into the
//! collapsing core (mass segregation), 2-body relaxation evaporates light red dwarfs into the
//! halo, close encounters kick out hypervelocity runaway stars, and core mergers forge
//! blue stragglers and an Intermediate-Mass Black Hole (IMBH).

use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::game::ui::NotificationToast;
use crate::simulation::components::*;
use crate::simulation::relativity::kerr::KerrBlackHole;
use crate::simulation::resources::*;
use crate::simulation::scenarios::{ActiveScenarioState, ScenarioPreset};
use crate::utils::constants::{G_ASTRO, SOLAR_RADIUS_AU};

/// Marker & pedigree component for stars and compact remnants in `GlobularClusterCoreCollapse`.
#[derive(Component, Debug, Clone, Copy, Reflect, Serialize, Deserialize)]
#[reflect(Component)]
pub struct GlobularClusterMember {
    pub initial_mass_solar: f64,
    pub is_runaway: bool,
    pub is_blue_straggler: bool,
}

/// Live gravothermal core-collapse telemetry resource for `ScenarioPreset::GlobularClusterCoreCollapse`.
#[derive(Resource, Debug, Clone, Reflect, Serialize, Deserialize)]
#[reflect(Resource)]
pub struct GlobularClusterState {
    pub active: bool,
    pub initial_core_radius_au: f64,
    pub current_core_radius_au: f64,
    pub half_mass_radius_au: f64,
    pub core_collapse_progress: f64,
    pub velocity_dispersion_km_s: f64,
    pub mass_segregation_ratio: f64,
    pub blue_straggler_count: u32,
    pub runaway_ejection_count: u32,
    pub central_imbh_mass_solar: f64,
    pub merger_count: u32,
}

impl Default for GlobularClusterState {
    fn default() -> Self {
        Self {
            active: false,
            initial_core_radius_au: 180.0,
            current_core_radius_au: 180.0,
            half_mass_radius_au: 280.0,
            core_collapse_progress: 0.0,
            velocity_dispersion_km_s: 12.0,
            mass_segregation_ratio: 1.0,
            blue_straggler_count: 0,
            runaway_ejection_count: 0,
            central_imbh_mass_solar: 45.0,
            merger_count: 0,
        }
    }
}

/// Deterministic splitmix64 PRNG for reproducible 3D Plummer-sphere initial conditions.
fn next_unit_f64(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *seed;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 11) as f64) / ((1u64 << 53) as f64)
}

fn sample_unit_sphere(seed: &mut u64) -> DVec3 {
    let cos_theta = 2.0 * next_unit_f64(seed) - 1.0;
    let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
    let phi = next_unit_f64(seed) * std::f64::consts::TAU;
    DVec3::new(sin_theta * phi.cos(), cos_theta, sin_theta * phi.sin())
}

fn classify_cluster_member(idx: usize) -> (String, BodyType, f64, f64, f64, f64) {
    if idx < 5 {
        let m = 12.0 + (idx as f64) * 3.2;
        (
            format!("Cluster BH #{}", idx + 1),
            BodyType::BlackHole,
            m,
            1.4,
            18_000.0,
            2.5e3,
        )
    } else if idx < 11 {
        let m = 1.45 + ((idx - 5) as f64) * 0.11;
        (
            format!("Millisecond Pulsar #{}", idx - 4),
            BodyType::NeutronStar,
            m,
            0.85,
            65_000.0,
            1.8e2,
        )
    } else if idx < 21 {
        let m = 2.6 + ((idx - 11) as f64) * 0.55;
        (
            format!("Cluster O/B Giant #{}", idx - 10),
            BodyType::MainSequenceStar,
            m,
            SOLAR_RADIUS_AU * (180.0 + m * 28.0),
            12_500.0 + m * 1_600.0,
            m.powf(3.2),
        )
    } else if idx < 35 {
        let m = 0.85 + ((idx - 21) as f64) * 0.05;
        (
            format!("Cluster G-Star #{}", idx - 20),
            BodyType::MainSequenceStar,
            m,
            SOLAR_RADIUS_AU * 165.0,
            5_600.0 + (m - 0.85) * 1_200.0,
            m.powf(3.5),
        )
    } else {
        let m = 0.24 + ((idx - 35) as f64 % 8.0) * 0.055;
        (
            format!("Cluster Red Dwarf #{}", idx - 34),
            BodyType::RedDwarf,
            m,
            SOLAR_RADIUS_AU * 120.0,
            3_250.0 + m * 900.0,
            0.04 + m * 0.08,
        )
    }
}

/// Spawns the 64-body 3D Globular Cluster Core Collapse scenario (Plummer sphere).
pub fn spawn_globular_cluster_scenario(
    commands: &mut Commands,
    disk_params: &mut DiskParameters,
) -> Entity {
    disk_params.central_star_mass = 45.0;
    disk_params.inner_radius_au = 2.0;
    disk_params.outer_radius_au = 1_200.0;
    disk_params.disk_mass = 0.0;
    disk_params.gas_disk_lifetime_yr = 0.0;

    let seed_bh_mass = 45.0;
    let central_entity = commands
        .spawn((
            CelestialBody {
                name: "Cluster Core IMBH Seed".to_string(),
                body_type: BodyType::BlackHole,
            },
            CentralStar,
            Mass(seed_bh_mass),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
            SimAcceleration::default(),
            Radius(2.4),
            Temperature(28_000.0),
            Luminosity(1.5e4),
            Composition::pure_hydrogen(),
            SpinState::default(),
            KerrBlackHole::new(seed_bh_mass, 0.72, -DVec3::Y),
            GlobularClusterMember {
                initial_mass_solar: seed_bh_mass,
                is_runaway: false,
                is_blue_straggler: false,
            },
        ))
        .id();

    let mut rng: u64 = 0xC105_7E4B_2026_0004;
    let plummer_a = 180.0_f64;
    let total_cluster_mass = 215.0_f64;

    for idx in 0..63usize {
        let (name, body_type, mass_s, radius_au, temp_k, lum_s) = classify_cluster_member(idx);
        let u = next_unit_f64(&mut rng).clamp(0.03, 0.94);
        let r = (plummer_a / (u.powf(-2.0 / 3.0) - 1.0).max(0.05).sqrt()).clamp(18.0, 920.0);
        let dir = sample_unit_sphere(&mut rng);
        let pos = dir * r;

        // Slightly sub-virial 3D isotropic velocity (Q = 0.42) to initiate gravothermal collapse
        let phi_mag = G_ASTRO * total_cluster_mass / (r * r + plummer_a * plummer_a).sqrt();
        let v_mag = (0.42 * phi_mag).sqrt() * (0.65 + 0.65 * next_unit_f64(&mut rng));
        let mut vel_dir = sample_unit_sphere(&mut rng);
        // Bias slightly tangential so orbits swirl dynamically around the core
        let tangent = dir.cross(vel_dir).normalize_or_zero();
        if tangent.length_squared() > 0.1 {
            vel_dir = (tangent * 0.72 + vel_dir * 0.28).normalize_or_zero();
        }
        let vel = vel_dir * v_mag;

        let mut ecmd = commands.spawn((
            CelestialBody { body_type, name },
            Mass(mass_s),
            SimPosition(pos),
            SimVelocity(vel),
            SimAcceleration::default(),
            Radius(radius_au),
            Temperature(temp_k),
            Luminosity(lum_s),
            Composition::pure_hydrogen(),
            SpinState::default(),
            GlobularClusterMember {
                initial_mass_solar: mass_s,
                is_runaway: false,
                is_blue_straggler: false,
            },
        ));
        if body_type == BodyType::BlackHole {
            ecmd.insert(KerrBlackHole::new(mass_s, 0.55, -DVec3::Y));
        } else if matches!(body_type, BodyType::MainSequenceStar | BodyType::RedDwarf) {
            ecmd.insert((
                IgnitionState {
                    core_temperature: 2.0e7,
                    fusion_fraction: 1.0,
                    is_ignited: true,
                    shockwave_radius: 0.0,
                },
                StellarEvolutionState {
                    phase: StellarEvolutionPhase::MainSequence,
                    ..Default::default()
                },
            ));
        }
    }

    central_entity
}

/// Resets `GlobularClusterState` when loading `ScenarioPreset::GlobularClusterCoreCollapse`.
pub fn reset_globular_cluster_state(state: &mut GlobularClusterState) {
    *state = GlobularClusterState {
        active: true,
        ..Default::default()
    };
}

type GlobularMembersQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut CelestialBody,
        &'static mut Mass,
        &'static SimPosition,
        &'static mut SimVelocity,
        &'static mut Temperature,
        &'static mut GlobularClusterMember,
        Option<&'static CentralStar>,
        Option<&'static mut KerrBlackHole>,
    ),
>;

fn update_cluster_metrics_and_segregation(
    state: &mut GlobularClusterState,
    dt_yr: f64,
    members: &mut GlobularMembersQuery<'_, '_>,
    toast: &mut Option<ResMut<NotificationToast>>,
) {
    let mut total_m = 0.0_f64;
    let mut com = DVec3::ZERO;
    for (_, _, m, pos, ..) in members.iter() {
        total_m += m.0;
        com += pos.0 * m.0;
    }
    if total_m <= 1e-6 {
        return;
    }
    com /= total_m;

    let mut radii: Vec<f64> = Vec::with_capacity(64);
    let mut heavy_r_sum = 0.0_f64;
    let mut heavy_cnt = 0u32;
    let mut light_r_sum = 0.0_f64;
    let mut light_cnt = 0u32;
    let mut v2_sum = 0.0_f64;
    let mut count = 0u32;
    let mut max_bh = 0.0_f64;

    for (_, body, m, pos, vel, _, _, _, _) in members.iter() {
        let r = pos.0.distance(com);
        radii.push(r);
        v2_sum += vel.0.length_squared();
        count += 1;
        if body.body_type == BodyType::BlackHole {
            max_bh = max_bh.max(m.0);
        }
        if m.0 >= 2.0 {
            heavy_r_sum += r;
            heavy_cnt += 1;
        } else if m.0 < 0.75 {
            light_r_sum += r;
            light_cnt += 1;
        }
    }

    radii.sort_by(f64::total_cmp);
    if !radii.is_empty() {
        let q25 = radii.get(radii.len() / 4).copied().unwrap_or(180.0);
        let q50 = radii.get(radii.len() / 2).copied().unwrap_or(280.0);
        state.current_core_radius_au = q25.max(5.0);
        state.half_mass_radius_au = q50.max(20.0);
        state.core_collapse_progress = (1.0
            - (state.current_core_radius_au / state.initial_core_radius_au.max(1.0)))
        .clamp(0.0, 1.0);
    }
    if count > 0 {
        // 1 AU/yr = 4.74047 km/s
        state.velocity_dispersion_km_s = (v2_sum / f64::from(count)).sqrt() * 4.740_47;
    }
    if heavy_cnt > 0 && light_cnt > 0 {
        let heavy_avg = heavy_r_sum / f64::from(heavy_cnt);
        let light_avg = (light_r_sum / f64::from(light_cnt)).max(1.0);
        state.mass_segregation_ratio = (heavy_avg / light_avg).clamp(0.05, 2.0);
    }
    state.central_imbh_mass_solar = max_bh;

    if dt_yr <= 0.0 {
        return;
    }

    let df_rate = (dt_yr * 6.0e-5).clamp(0.0, 0.008);
    let esc_r = (state.half_mass_radius_au * 2.8).max(650.0);
    let mut new_runaway_name: Option<String> = None;

    for (_, body, m, pos, mut vel, _, mut member, opt_central, _) in members.iter_mut() {
        if opt_central.is_some() {
            // Keep the central IMBH anchored near the cluster's gravitational center of mass
            let to_com = com - pos.0;
            vel.0 = vel.0 * 0.85 + to_com * (df_rate * 0.4).min(0.01);
            continue;
        }
        let rel = pos.0 - com;
        let r = rel.length().max(1.0);
        let v_esc_sq = 2.0 * G_ASTRO * total_m / r;
        let v_sq = vel.0.length_squared();

        if m.0 >= 2.0 {
            // Dynamical friction gently drags heavy stars & BHs into the collapsing core
            let drag = (df_rate * (m.0 / 4.0).clamp(0.4, 2.5)).min(0.018);
            vel.0 *= 1.0 - drag;
        } else if m.0 < 0.75
            && r > state.current_core_radius_au * 0.6
            && r < state.half_mass_radius_au * 1.4
            && v_sq < v_esc_sq * 0.48
        {
            // Gentle 2-body equipartition lifts light red dwarfs into the outer halo without ejecting the cluster
            let kick = (df_rate * 0.12).min(0.003);
            vel.0 *= 1.0 + kick;
        }

        // Prevent numerical high-warp overshoot from unbinding the whole cluster
        if !member.is_runaway && r > esc_r && v_sq > v_esc_sq * 1.35 {
            if state.runaway_ejection_count < 6 {
                member.is_runaway = true;
                state.runaway_ejection_count += 1;
                new_runaway_name = Some(body.name.clone());
            } else {
                // Softly damp extreme high-warp numerical scatter back into the bound halo
                let v_cap = (v_esc_sq * 0.55).sqrt();
                vel.0 = vel.0.normalize_or_zero() * v_cap;
            }
        }
    }

    if let Some(name) = new_runaway_name
        && let Some(t) = toast.as_deref_mut()
    {
        t.message = format!(
            "💨 Runaway Star Ejected! {name} slingshotted out of the collapsing globular core!"
        );
        t.timer = 4.5;
    }
}

/// ECS system stepping Globular Cluster gravothermal core collapse, dynamical mass segregation,
/// blue-straggler formation, central IMBH growth, and hypervelocity runaway ejections.
#[allow(
    clippy::type_complexity,
    reason = "Queries cluster members for gravothermal collapse, mass segregation, and core mergers"
)]
pub fn step_globular_cluster_dynamics_system(
    mut commands: Commands,
    time_warp: Res<TimeWarp>,
    sim_time: Res<SimTime>,
    scenario_state: Option<Res<ActiveScenarioState>>,
    mut state: ResMut<GlobularClusterState>,
    mut members: GlobularMembersQuery<'_, '_>,
    mut toast: Option<ResMut<NotificationToast>>,
) {
    let is_active = scenario_state
        .as_deref()
        .is_some_and(|s| s.current_preset == ScenarioPreset::GlobularClusterCoreCollapse);
    state.active = is_active;
    if !is_active {
        return;
    }

    let dt_yr = if time_warp.is_paused && !time_warp.step_once {
        0.0
    } else {
        sim_time.current_dt_yr.abs()
    };

    update_cluster_metrics_and_segregation(&mut state, dt_yr, &mut members, &mut toast);
    if dt_yr <= 0.0 {
        return;
    }

    // Core collision / merger detection: IMBH accretion & Blue Straggler stellar mergers
    let snapshots: Vec<(Entity, BodyType, f64, DVec3, bool)> = members
        .iter()
        .map(|(e, b, m, p, _, _, _, c, _)| (e, b.body_type, m.0, p.0, c.is_some()))
        .collect();

    let mut absorbed: Vec<(Entity, Entity, f64, bool)> = Vec::new();
    for i in 0..snapshots.len() {
        let Some(&(e1, t1, m1, p1, c1)) = snapshots.get(i) else {
            continue;
        };
        for j in (i + 1)..snapshots.len() {
            let Some(&(e2, t2, m2, p2, c2)) = snapshots.get(j) else {
                continue;
            };
            let dist = p1.distance(p2);
            let merge_r = if c1 || c2 || t1 == BodyType::BlackHole || t2 == BodyType::BlackHole {
                12.0
            } else {
                5.5
            };
            if dist < merge_r {
                let (keeper, victim, dm, is_straggler) = if c1 || (!c2 && m1 >= m2) {
                    let bs = t1 != BodyType::BlackHole && t2 != BodyType::BlackHole;
                    (e1, e2, m2, bs)
                } else {
                    let bs = t1 != BodyType::BlackHole && t2 != BodyType::BlackHole;
                    (e2, e1, m1, bs)
                };
                absorbed.push((keeper, victim, dm, is_straggler));
                break;
            }
        }
    }

    for (keeper, victim, dm, is_straggler) in absorbed {
        if let Ok((_, mut body, mut mass, _, _, mut temp, mut member, _, opt_kerr)) =
            members.get_mut(keeper)
        {
            mass.0 += dm * 0.92;
            state.merger_count += 1;
            if let Some(mut kerr) = opt_kerr {
                kerr.recalculate(mass.0);
                state.central_imbh_mass_solar = state.central_imbh_mass_solar.max(mass.0);
                if let Some(t) = toast.as_deref_mut() {
                    t.message = format!(
                        "🕳️ Core Merger! {} accreted {:.1} M☉ → {:.1} M☉ IMBH!",
                        body.name, dm, mass.0
                    );
                    t.timer = 4.0;
                }
            } else if is_straggler && !member.is_blue_straggler {
                member.is_blue_straggler = true;
                state.blue_straggler_count += 1;
                body.body_type = BodyType::MainSequenceStar;
                body.name = format!("Blue Straggler #{}", state.blue_straggler_count);
                temp.0 = temp.0.max(14_500.0);
                if let Some(t) = toast.as_deref_mut() {
                    t.message = format!(
                        "💙 Stellar Merger forged {} ({:.1} M☉) in the dense cluster core!",
                        body.name, mass.0
                    );
                    t.timer = 4.0;
                }
            }
            if let Ok(mut cmd) = commands.get_entity(victim) {
                cmd.try_despawn();
            }
        }
    }
}
