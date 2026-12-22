//! Scenario #5: The Degenerate & Black Hole Era (Deep-Time Cosmology: 10^14 -> 10^100+ yr).
//!
//! Simulates the far future of the universe after all main-sequence star formation has ended:
//! - Cooling White Dwarfs crystallizing into frozen **Black Dwarfs**
//! - Rare rogue **Brown-Dwarf Collisions** igniting late-universe M-dwarf stars
//! - Quantum pycnonuclear tunneling forging cold **Iron Stars**
//! - Accelerated **Hawking Radiation** ($T_H \propto 1/M$, $\tau \propto M^3$) shrinking black holes
//!   until they detonate in blinding gamma-ray evaporation flashes before the **Dark Era**.

use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::game::ui::NotificationToast;
use crate::rendering::effects::supernova::{SupernovaDebrisPool, trigger_supernova_explosion};
use crate::simulation::components::*;
use crate::simulation::relativity::kerr::KerrBlackHole;
use crate::simulation::resources::*;
use crate::simulation::scenarios::{ActiveScenarioState, ScenarioPreset};
use crate::utils::constants::SOLAR_RADIUS_AU;

/// Distinct deep-time far-future cosmic eras ($10^{14}\text{ yr} \to 10^{106}\text{ yr}$).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Reflect, Serialize, Deserialize)]
pub enum DeepTimeEpoch {
    /// $10^{14} \to 10^{32}\text{ yr}$: Cooling white dwarfs, black dwarfs & rare brown-dwarf ignitions.
    #[default]
    DegenerateEra,
    /// $10^{32} \to 10^{40}\text{ yr}$: Quantum pycnonuclear tunneling transmutes remnants into Iron Stars.
    IronStarEpoch,
    /// $10^{40} \to 10^{100}\text{ yr}$: Black holes dominate and evaporate in gamma-ray Hawking flashes.
    BlackHoleEra,
    /// $> 10^{100}\text{ yr}$: Final supermassive black holes gone; cold photons & leptons in darkness.
    DarkEra,
}

impl DeepTimeEpoch {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DegenerateEra => "DEGENERATE ERA (COOLING DWARFS & BD IGNITIONS)",
            Self::IronStarEpoch => "IRON STAR EPOCH (PYCNONUCLEAR TUNNELING)",
            Self::BlackHoleEra => "BLACK HOLE ERA (HAWKING EVAPORATION)",
            Self::DarkEra => "DARK ERA (HEAT DEATH HORIZON)",
        }
    }
}

/// Component attached to every deep-time remnant tracking its cooling, ignition, or Hawking lifetime.
#[derive(Component, Debug, Clone, Copy, Reflect, Serialize, Deserialize)]
#[reflect(Component)]
pub struct DeepTimeRemnant {
    /// Initial mass in solar masses (used for Hawking evaporation $M(t) = M_0 (1 - t/\tau)^{1/3}$).
    pub initial_mass_solar: f64,
    /// $\log_{10}(\tau_{\text{evap}} / \text{yr})$ for black holes; `0.0` for non-BH remnants.
    pub log10_evap_years: f64,
    /// Pairing index for converging brown-dwarf ignition pairs (`Some(pair_id)`).
    pub brown_dwarf_pair_id: Option<u8>,
    /// True once a white dwarf has crystallized into a cold Black Dwarf.
    pub is_black_dwarf: bool,
    /// True once quantum tunneling has transformed the remnant into a cold Iron Star.
    pub is_iron_star: bool,
    /// True once a brown-dwarf pair has merged and ignited into a late-universe red dwarf.
    pub has_ignited: bool,
}

/// Live deep-time cosmology telemetry resource for `ScenarioPreset::DegenerateBlackHoleEra`.
#[derive(Resource, Debug, Clone, Reflect, Serialize, Deserialize)]
#[reflect(Resource)]
pub struct DegenerateEraState {
    pub active: bool,
    pub log10_years: f64,
    pub epoch: DeepTimeEpoch,
    pub white_dwarf_count: u32,
    pub black_dwarf_count: u32,
    pub iron_star_count: u32,
    pub brown_dwarf_ignitions: u32,
    pub active_black_holes: u32,
    pub hawking_evaporations: u32,
    pub hottest_hawking_temp_k: f64,
}

impl Default for DegenerateEraState {
    fn default() -> Self {
        Self {
            active: false,
            log10_years: 14.0,
            epoch: DeepTimeEpoch::DegenerateEra,
            white_dwarf_count: 10,
            black_dwarf_count: 0,
            iron_star_count: 0,
            brown_dwarf_ignitions: 0,
            active_black_holes: 12,
            hawking_evaporations: 0,
            hottest_hawking_temp_k: 0.0,
        }
    }
}

/// Computes Hawking temperature $T_H = 6.17 \times 10^{-8}\text{ K} \, (M_\odot / M)$.
#[must_use]
pub fn hawking_temperature_kelvin(mass_solar: f64) -> f64 {
    6.169e-8 / mass_solar.max(1e-24)
}

/// Computes $\log_{10}(\tau_{\text{evap}} / \text{yr})$ where $\tau \approx 2.09 \times 10^{67} (M/M_\odot)^3\text{ yr}$.
#[must_use]
pub fn hawking_evap_log10_years(mass_solar: f64) -> f64 {
    67.320_1 + 3.0 * mass_solar.max(1e-24).log10()
}

/// Classifies the active [`DeepTimeEpoch`] from `log10_years`.
#[must_use]
pub fn classify_deep_time_epoch(log10_years: f64) -> DeepTimeEpoch {
    if log10_years < 32.0 {
        DeepTimeEpoch::DegenerateEra
    } else if log10_years < 40.0 {
        DeepTimeEpoch::IronStarEpoch
    } else if log10_years < 100.0 {
        DeepTimeEpoch::BlackHoleEra
    } else {
        DeepTimeEpoch::DarkEra
    }
}

/// Spawns the far-future Degenerate & Black Hole Era scenario (`10^14 -> 10^100+ yr`).
pub fn spawn_degenerate_era_scenario(
    commands: &mut Commands,
    disk_params: &mut DiskParameters,
) -> Option<Entity> {
    disk_params.central_star_mass = 0.0;
    disk_params.inner_radius_au = 2.0;
    disk_params.outer_radius_au = 2_400.0;
    disk_params.disk_mass = 0.0;
    disk_params.gas_disk_lifetime_yr = 0.0;

    // 1. 10 Cooling White Dwarfs (crystallizing into Black Dwarfs -> Iron Stars)
    for i in 0..10u32 {
        let angle = f64::from(i) * (std::f64::consts::TAU / 10.0) + 0.25;
        let r = 380.0 + f64::from(i % 3) * 260.0;
        let y = (f64::from(i % 5) - 2.0) * 110.0;
        let mass_s = 0.58 + f64::from(i) * 0.055;
        commands.spawn((
            CelestialBody {
                name: format!("Ancient White Dwarf #{}", i + 1),
                body_type: BodyType::WhiteDwarf,
            },
            Mass(mass_s),
            SimPosition(DVec3::new(r * angle.cos(), y, r * angle.sin())),
            SimVelocity(DVec3::new(-angle.sin() * 0.25, 0.0, angle.cos() * 0.25)),
            SimAcceleration::default(),
            Radius(3.2),
            Temperature(3_400.0 - f64::from(i) * 180.0),
            Luminosity(1.5e-4),
            Composition::metal_rich(),
            SpinState::default(),
            DeepTimeRemnant {
                initial_mass_solar: mass_s,
                log10_evap_years: 0.0,
                brown_dwarf_pair_id: None,
                is_black_dwarf: false,
                is_iron_star: false,
                has_ignited: false,
            },
        ));
    }

    // 2. 6 Rogue Brown Dwarfs arranged as 3 converging pairs (late-universe star ignitions!)
    for pair in 0..3u8 {
        let base_angle = f64::from(pair) * (std::f64::consts::TAU / 3.0) + 0.7;
        let center = DVec3::new(
            base_angle.cos() * 520.0,
            (f64::from(pair) - 1.0) * 160.0,
            base_angle.sin() * 520.0,
        );
        let sep_dir = DVec3::new(-base_angle.sin(), 0.2, base_angle.cos()).normalize();
        for side in [-1.0_f64, 1.0_f64] {
            let pos = center + sep_dir * (side * 65.0);
            let bd_mass = 0.052 + f64::from(pair) * 0.005;
            commands.spawn((
                CelestialBody {
                    name: format!(
                        "Rogue Brown Dwarf {}{}",
                        pair + 1,
                        if side < 0.0 { "A" } else { "B" }
                    ),
                    body_type: BodyType::BrownDwarf,
                },
                Mass(bd_mass),
                SimPosition(pos),
                SimVelocity(-sep_dir * side * 0.15),
                SimAcceleration::default(),
                Radius(3.8),
                Temperature(680.0),
                Luminosity(2.0e-6),
                Composition::pure_hydrogen(),
                SpinState::default(),
                DeepTimeRemnant {
                    initial_mass_solar: bd_mass,
                    log10_evap_years: 0.0,
                    brown_dwarf_pair_id: Some(pair),
                    is_black_dwarf: false,
                    is_iron_star: false,
                    has_ignited: false,
                },
            ));
        }
    }

    spawn_degenerate_bh_ladder(commands)
}

fn spawn_degenerate_bh_ladder(commands: &mut Commands) -> Option<Entity> {
    // 3. 12 Black Holes spanning a Hawking evaporation ladder from 10^44 yr -> 10^96 yr
    let bh_ladder: [(f64, &str); 12] = [
        (1.0e-8, "Primordial Micro-BH #1"),
        (8.0e-7, "Primordial Micro-BH #2"),
        (5.0e-5, "Lunar-Mass PBH #3"),
        (4.0e-3, "Planetary-Mass PBH #4"),
        (0.25, "Sub-Solar BH #5"),
        (1.8, "Stellar Remnant BH #6"),
        (6.5, "Stellar Remnant BH #7"),
        (18.0, "Heavy Stellar BH #8"),
        (65.0, "Pair-Instability BH #9"),
        (850.0, "Cluster IMBH #10"),
        (4.5e4, "Galactic Core SMBH #11"),
        (1.2e9, "Ultramassive Relic BH #12"),
    ];

    let mut primary_bh: Option<Entity> = None;
    for (idx, &(mass_s, name)) in bh_ladder.iter().enumerate() {
        let angle = (idx as f64 / 12.0) * std::f64::consts::TAU;
        let r = if idx == 11 {
            0.0
        } else {
            240.0 + (idx as f64) * 95.0
        };
        let y = if idx == 11 {
            0.0
        } else {
            (((idx % 5) as f64) - 2.0) * 140.0
        };
        let vis_r = if idx == 11 {
            16.0
        } else {
            (4.0 + (idx as f64) * 0.7).clamp(4.0, 12.0)
        };
        let ent = commands
            .spawn((
                CelestialBody {
                    name: name.to_string(),
                    body_type: BodyType::BlackHole,
                },
                Mass(mass_s),
                SimPosition(DVec3::new(r * angle.cos(), y, r * angle.sin())),
                SimVelocity(DVec3::ZERO),
                SimAcceleration::default(),
                Radius(vis_r),
                Temperature(hawking_temperature_kelvin(mass_s).max(2.7)),
                Luminosity(1.0e-12),
                Composition::pure_hydrogen(),
                SpinState::default(),
                KerrBlackHole::new(mass_s.max(1e-6), 0.45, -DVec3::Y),
                DeepTimeRemnant {
                    initial_mass_solar: mass_s,
                    log10_evap_years: hawking_evap_log10_years(mass_s),
                    brown_dwarf_pair_id: None,
                    is_black_dwarf: false,
                    is_iron_star: false,
                    has_ignited: false,
                },
            ))
            .id();
        if idx == 11 {
            primary_bh = Some(ent);
        }
    }

    primary_bh
}

/// Resets `DegenerateEraState` when loading `ScenarioPreset::DegenerateBlackHoleEra`.
pub fn reset_degenerate_era_state(state: &mut DegenerateEraState) {
    *state = DegenerateEraState {
        active: true,
        ..Default::default()
    };
}

type DeepTimeRemnantsQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut CelestialBody,
        &'static mut Mass,
        &'static mut SimPosition,
        &'static mut Radius,
        &'static mut Temperature,
        &'static mut Luminosity,
        &'static mut DeepTimeRemnant,
    ),
>;

fn step_brown_dwarf_ignitions(
    commands: &mut Commands,
    state: &mut DegenerateEraState,
    remnants: &mut DeepTimeRemnantsQuery<'_, '_>,
    toast: &mut Option<ResMut<NotificationToast>>,
) {
    let mut pairs_to_ignite: Vec<(u8, Entity, Entity, DVec3)> = Vec::new();
    for pair_id in 0..3u8 {
        let trigger_log = 17.5 + f64::from(pair_id) * 3.5;
        if state.log10_years < trigger_log {
            continue;
        }
        let pair_ents: Vec<(Entity, DVec3, bool)> = remnants
            .iter()
            .filter(|(_, _, _, _, _, _, _, r)| r.brown_dwarf_pair_id == Some(pair_id))
            .map(|(e, _, _, p, _, _, _, r)| (e, p.0, r.has_ignited))
            .collect();
        if let (Some(&(e0, p0, ig0)), Some(&(e1, p1, ig1))) = (pair_ents.first(), pair_ents.get(1))
            && !ig0
            && !ig1
        {
            pairs_to_ignite.push((pair_id, e0, e1, p0.midpoint(p1)));
        }
    }

    for (pair_id, keeper, victim, mid) in pairs_to_ignite {
        if let Ok((_, mut body, mut mass, mut pos, mut rad, mut temp, mut lum, mut rem)) =
            remnants.get_mut(keeper)
        {
            body.body_type = BodyType::RedDwarf;
            body.name = format!("Late-Era M-Dwarf Ignition #{}", pair_id + 1);
            mass.0 = 0.095 + f64::from(pair_id) * 0.012;
            pos.0 = mid;
            rad.0 = SOLAR_RADIUS_AU * 900.0;
            temp.0 = 2_950.0;
            lum.0 = 0.004;
            rem.has_ignited = true;
            state.brown_dwarf_ignitions += 1;
            if let Some(t) = toast.as_deref_mut() {
                t.message = format!(
                    "🔥 Brown-Dwarf Collision ignited {} at 10^{:.1} yr!",
                    body.name, state.log10_years
                );
                t.timer = 4.5;
            }
        }
        if let Ok(mut cmd) = commands.get_entity(victim) {
            cmd.try_despawn();
        }
    }
}

/// ECS system stepping the Degenerate, Iron Star & Black Hole Eras ($10^{14} \to 10^{106}\text{ yr}$):
/// cools white dwarfs into black dwarfs & iron stars, triggers brown-dwarf collision ignitions,
/// and drives accelerated Hawking radiation heating + gamma-ray evaporation flashes.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Coordinates deep-time clock, remnant cooling, brown-dwarf ignition, and Hawking flashes"
)]
pub fn step_degenerate_era_system(
    mut commands: Commands,
    time: Res<Time>,
    time_warp: Res<TimeWarp>,
    mut sim_time: ResMut<SimTime>,
    scenario_state: Option<Res<ActiveScenarioState>>,
    mut state: ResMut<DegenerateEraState>,
    mut remnants: DeepTimeRemnantsQuery<'_, '_>,
    mut supernova_pool: Option<ResMut<SupernovaDebrisPool>>,
    mut toast: Option<ResMut<NotificationToast>>,
) {
    let is_active = scenario_state
        .as_deref()
        .is_some_and(|s| s.current_preset == ScenarioPreset::DegenerateBlackHoleEra);
    state.active = is_active;
    if !is_active {
        return;
    }

    if !time_warp.is_paused || time_warp.step_once {
        let real_dt = f64::from(time.delta_secs()).clamp(1.0 / 120.0, 0.05);
        let warp_mult = if time_warp.multiplier <= 1.0e-3 {
            0.25
        } else if time_warp.multiplier <= 1.0 {
            0.4 + 0.6 * time_warp.multiplier
        } else {
            (1.0 + time_warp.multiplier.log10() * 0.85).clamp(1.0, 8.0)
        };
        let decades_per_sec = if state.log10_years < 24.0 {
            1.4
        } else if state.log10_years < 40.0 {
            2.2
        } else if state.log10_years < 100.0 {
            1.65
        } else {
            0.35
        };
        state.log10_years = (state.log10_years
            + time_warp.direction_sign() * decades_per_sec * real_dt * warp_mult)
            .clamp(14.0, 108.0);
    }

    state.epoch = classify_deep_time_epoch(state.log10_years);
    sim_time.elapsed_years = 10.0_f64.powf(state.log10_years.min(300.0));

    step_brown_dwarf_ignitions(&mut commands, &mut state, &mut remnants, &mut toast);
    step_degenerate_cooling_and_hawking(
        &mut commands,
        &mut state,
        &mut remnants,
        &mut supernova_pool,
        &mut toast,
    );
}

fn step_degenerate_cooling_and_hawking(
    commands: &mut Commands,
    state: &mut DegenerateEraState,
    remnants: &mut DeepTimeRemnantsQuery<'_, '_>,
    supernova_pool: &mut Option<ResMut<SupernovaDebrisPool>>,
    toast: &mut Option<ResMut<NotificationToast>>,
) {
    // 2. Step White Dwarf cooling -> Black Dwarfs -> Iron Stars & Black Hole Hawking Evaporation
    let mut wd_cnt = 0u32;
    let mut bd_cnt = 0u32;
    let mut iron_cnt = 0u32;
    let mut bh_cnt = 0u32;
    let mut hottest_th = 0.0_f64;
    let mut evaporated: Vec<(Entity, String, DVec3, f64)> = Vec::new();

    for (ent, mut body, mut mass, pos, mut rad, mut temp, mut lum, mut rem) in remnants.iter_mut() {
        match body.body_type {
            BodyType::WhiteDwarf => {
                // Mestel cooling: T ~ T_0 * (10^(14 - log_t))^(2/5)
                let cool = 10.0_f64.powf(((14.0 - state.log10_years) * 0.4).min(0.0));
                temp.0 = (3_200.0 * cool).clamp(3.0, 4_000.0);
                if state.log10_years >= 32.0 {
                    rem.is_iron_star = true;
                    rem.is_black_dwarf = true;
                    if !body.name.starts_with("Iron Star") {
                        body.name = body.name.replace("Ancient White Dwarf", "Iron Star");
                    }
                    iron_cnt += 1;
                } else if temp.0 < 350.0 {
                    rem.is_black_dwarf = true;
                    if body.name.starts_with("Ancient White Dwarf") {
                        body.name = body
                            .name
                            .replace("Ancient White Dwarf", "Frozen Black Dwarf");
                    }
                    bd_cnt += 1;
                } else {
                    wd_cnt += 1;
                }
            }
            BodyType::RedDwarf if rem.has_ignited && state.log10_years >= 28.0 => {
                // Late-era ignited red dwarfs eventually burn out into cold helium white dwarfs
                body.body_type = BodyType::WhiteDwarf;
                temp.0 = 420.0;
                lum.0 = 1e-5;
                wd_cnt += 1;
            }
            BodyType::BlackHole => {
                let d_log = rem.log10_evap_years - state.log10_years;
                if d_log <= 0.0 {
                    evaporated.push((ent, body.name.clone(), pos.0, rem.initial_mass_solar));
                    continue;
                }
                bh_cnt += 1;
                // Remaining mass fraction M/M_0 = (1 - 10^(-d_log))^(1/3)
                let frac_remaining = (1.0 - 10.0_f64.powf(-d_log.min(12.0))).max(1e-9).cbrt();
                mass.0 = (rem.initial_mass_solar * frac_remaining).max(1e-18);
                let th = hawking_temperature_kelvin(mass.0);
                hottest_th = hottest_th.max(th);
                // Glow visibly bright blue-white as it enters its final decade of evaporation!
                let finale_heat = (1.0 - (d_log / 4.5).clamp(0.0, 1.0)).powi(2);
                temp.0 = th.max(3.0 + finale_heat * 120_000.0).min(1.0e12);
                lum.0 = 1e-10 + finale_heat * 5.0e6;
                rad.0 = (rad.0 * (0.45 + 0.55 * frac_remaining)).max(1.5);
            }
            _ => {}
        }
    }

    for (ent, name, pos, m0) in evaporated {
        state.hawking_evaporations += 1;
        if let Some(pool) = supernova_pool.as_deref_mut() {
            trigger_supernova_explosion(
                pool,
                ent,
                pos.as_vec3(),
                m0.clamp(28.0, 45.0),
                0.0,
                BodyType::BlackHole,
                0.0,
            );
        }
        if let Some(t) = toast.as_deref_mut() {
            t.message = format!(
                "⚡ Hawking Evaporation Flash! {name} vanished in a gamma-ray burst at 10^{:.1} yr!",
                state.log10_years
            );
            t.timer = 4.5;
        }
        if let Ok(mut cmd) = commands.get_entity(ent) {
            cmd.try_despawn();
        }
    }

    state.white_dwarf_count = wd_cnt;
    state.black_dwarf_count = bd_cnt;
    state.iron_star_count = iron_cnt;
    state.active_black_holes = bh_cnt;
    state.hottest_hawking_temp_k = hottest_th;
}
