//! Interplanetary Diplomacy, Trade Corridors, Resource Conflicts & Crisis Migration (Milestone 22).
//!
//! Tracks political & economic relationships across all inhabited worlds in the system,
//! executing real mineral/energy transfers, scarcity-driven conflicts, and automated refugee
//! evacuation when a host world suffers climate runaway, impact crisis, or stellar brightening.

use std::fmt::Write as _;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::simulation::components::celestial::{CelestialBody, CentralStar, Luminosity};
use crate::simulation::components::planetary::PlanetaryClimate;
use crate::simulation::resources::{SimTime, TimeWarp};
use crate::simulation::timeline::{CausalEventCategory, CausalEventGraph, TimelineBranchTree};

use super::types::{CivilizationPolicy, CivilizationState};

/// Diplomatic stance between two inhabited worlds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiplomaticRelation {
    Alliance,
    TradePact,
    Neutral,
    Tension,
    ResourceWar,
}

impl DiplomaticRelation {
    /// Short badge for HUD and inspector tables.
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Alliance => "ALLIANCE",
            Self::TradePact => "TRADE PACT",
            Self::Neutral => "NEUTRAL",
            Self::Tension => "TENSION",
            Self::ResourceWar => "RESOURCE WAR",
        }
    }
}

/// Pairwise diplomatic state between two inhabited worlds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiplomaticPair {
    pub world_a: String,
    pub world_b: String,
    pub relation: DiplomaticRelation,
    pub trust: f32,
}

/// Active interplanetary resource corridor between two cooperating worlds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TradeCorridor {
    pub from_world: String,
    pub to_world: String,
    pub mineral_flow_per_yr: f64,
    pub energy_flow_tw: f64,
}

/// Record of an interplanetary refugee evacuation wave.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefugeeMigrationRecord {
    pub epoch_yr: f64,
    pub from_world: String,
    pub to_world: String,
    pub refugees_billions: f64,
    pub cause: String,
}

/// System-wide resource tracking interplanetary diplomacy, trade, wars, and crisis migration.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
pub struct CivilizationNetwork {
    pub relations: Vec<DiplomaticPair>,
    pub trade_corridors: Vec<TradeCorridor>,
    pub recent_migrations: Vec<RefugeeMigrationRecord>,
    pub active_treaties: u32,
    pub active_wars: u32,
    pub total_refugees_relocated_b: f64,
}

impl CivilizationNetwork {
    /// Resets network state when loading a fresh scenario.
    pub fn clear(&mut self) {
        self.relations.clear();
        self.trade_corridors.clear();
        self.recent_migrations.clear();
        self.active_treaties = 0;
        self.active_wars = 0;
        self.total_refugees_relocated_b = 0.0;
    }

    /// Formats a concise Diplomacy & Economy block for the Target Inspector HUD.
    #[must_use]
    pub fn format_inspector_summary(&self, world_name: &str) -> String {
        let mut out = String::from("\n━━━ ⟪ DIPLOMACY, TRADE & MIGRATION ⟫ ━━━");
        let _ = write!(
            out,
            "\n▸ System Network: {} Treaties | {} Wars | {} Trade Routes | {:.2}B Relocated",
            self.active_treaties,
            self.active_wars,
            self.trade_corridors.len(),
            self.total_refugees_relocated_b
        );
        let relevant_rels: Vec<&DiplomaticPair> = self
            .relations
            .iter()
            .filter(|r| r.world_a == world_name || r.world_b == world_name)
            .take(3)
            .collect();
        for rel in relevant_rels {
            let other = if rel.world_a == world_name {
                &rel.world_b
            } else {
                &rel.world_a
            };
            let _ = write!(
                out,
                "\n▸ Relation w/ {other}: {} (Trust {:+.0}%)",
                rel.relation.badge(),
                rel.trust * 100.0
            );
        }
        if let Some(corridor) = self
            .trade_corridors
            .iter()
            .find(|c| c.from_world == world_name || c.to_world == world_name)
        {
            let _ = write!(
                out,
                "\n▸ Trade Corridor: {} → {} ({:.1} Min/yr | {:.1} TW)",
                corridor.from_world,
                corridor.to_world,
                corridor.mineral_flow_per_yr,
                corridor.energy_flow_tw
            );
        }
        if let Some(mig) = self
            .recent_migrations
            .iter()
            .rev()
            .find(|m| m.from_world == world_name || m.to_world == world_name)
        {
            let _ = write!(
                out,
                "\n▸ Migration: {:.2}B {} → {} ({})",
                mig.refugees_billions, mig.from_world, mig.to_world, mig.cause
            );
        }
        out
    }
}

struct WorldSnapshot {
    entity: Entity,
    name: String,
    temp_k: f32,
    population_b: f64,
    stability: f32,
    minerals: f64,
    energy_surplus_tw: f64,
    online_ratio: f32,
    stress: f32,
    policy: CivilizationPolicy,
}

/// Pairwise diplomatic trust drift modifier (per year) arising from planetary policy alignment.
#[must_use]
pub fn compute_policy_trust_modifier(a: CivilizationPolicy, b: CivilizationPolicy) -> f32 {
    match (a, b) {
        (
            CivilizationPolicy::Conservation | CivilizationPolicy::Exploration,
            CivilizationPolicy::Conservation | CivilizationPolicy::Exploration,
        ) => 0.07,
        (CivilizationPolicy::Growth, CivilizationPolicy::Conservation)
        | (CivilizationPolicy::Conservation, CivilizationPolicy::Growth) => -0.06,
        (CivilizationPolicy::Defense, CivilizationPolicy::Defense) => -0.09,
        (CivilizationPolicy::Defense, _) | (_, CivilizationPolicy::Defense) => -0.04,
        (CivilizationPolicy::Conservation | CivilizationPolicy::Exploration, _)
        | (_, CivilizationPolicy::Conservation | CivilizationPolicy::Exploration) => 0.03,
        _ => 0.0,
    }
}

fn evaluate_migration_threat(
    world: &WorldSnapshot,
    star_luminosity_solar: f64,
) -> Option<&'static str> {
    if world.temp_k > 345.0 {
        Some("Runaway Greenhouse")
    } else if star_luminosity_solar > 1.65 && world.temp_k > 318.0 {
        Some("Stellar Brightening")
    } else if world.temp_k < 235.0 && world.stability < 0.70 {
        Some("Snowball Freeze")
    } else if world.stress > 0.68 {
        Some("Great Filter Crisis")
    } else {
        None
    }
}

/// Steps interplanetary diplomacy, trade transfers, resource conflicts, and crisis refugee migration.
pub fn step_civilization_diplomacy_and_migration_system(
    time_warp: Option<Res<TimeWarp>>,
    sim_time: Option<Res<SimTime>>,
    mut network: ResMut<CivilizationNetwork>,
    mut causal: Option<ResMut<CausalEventGraph>>,
    timeline: Option<Res<TimelineBranchTree>>,
    stars: Query<&Luminosity, With<CentralStar>>,
    mut civs: Query<(
        Entity,
        &CelestialBody,
        &mut CivilizationState,
        Option<&PlanetaryClimate>,
    )>,
) {
    if time_warp
        .as_ref()
        .is_some_and(|tw| tw.is_paused && !tw.step_once)
    {
        return;
    }
    let dt_yr = sim_time.as_ref().map_or(0.0, |st| st.current_dt_yr);
    if !dt_yr.is_finite() || dt_yr <= 0.0 {
        return;
    }
    let dt_eff = dt_yr.clamp(0.0, 25.0);
    let epoch_yr = sim_time.as_ref().map_or(0.0, |st| st.elapsed_years);
    let star_lum = stars.iter().map(|l| l.0).fold(1.0_f64, f64::max);

    let snapshots: Vec<WorldSnapshot> = civs
        .iter()
        .map(|(e, body, civ, opt_clim)| WorldSnapshot {
            entity: e,
            name: body.name.clone(),
            temp_k: opt_clim.map_or(288.0, |c| c.surface_temperature_k),
            population_b: civ.population_billions,
            stability: civ.stability,
            minerals: civ.mineral_stockpile,
            energy_surplus_tw: civ.energy_production_tw - civ.energy_demand_tw,
            online_ratio: civ.megastructure_online_ratio,
            stress: civ.great_filter_stress,
            policy: civ.policy,
        })
        .collect();

    if snapshots.len() < 2 {
        network.trade_corridors.clear();
        network.relations.clear();
        network.active_treaties = 0;
        network.active_wars = 0;
        return;
    }

    let mut mineral_deltas = vec![0.0_f64; snapshots.len()];
    let mut stability_deltas = vec![0.0_f32; snapshots.len()];
    let mut pop_deltas = vec![0.0_f64; snapshots.len()];

    evaluate_diplomacy_and_trade(
        &snapshots,
        dt_eff,
        &mut network,
        &mut mineral_deltas,
        &mut stability_deltas,
    );

    evaluate_refugee_migrations(
        &snapshots,
        star_lum,
        dt_eff,
        epoch_yr,
        &mut network,
        causal.as_deref_mut(),
        timeline
            .as_deref()
            .map_or("Main", |t| t.active_branch.as_str()),
        &mut pop_deltas,
    );

    for (idx, snap) in snapshots.iter().enumerate() {
        if let Ok((_, _, mut civ, _)) = civs.get_mut(snap.entity) {
            if let Some(&dm) = mineral_deltas.get(idx) {
                civ.mineral_stockpile = (civ.mineral_stockpile + dm).clamp(0.0, 10_000.0);
            }
            if let Some(&ds) = stability_deltas.get(idx) {
                civ.stability = (civ.stability + ds).clamp(0.05, 1.0);
            }
            if let Some(&dp) = pop_deltas.get(idx) {
                civ.population_billions = (civ.population_billions + dp).clamp(0.02, 900.0);
            }
        }
    }
}

fn evaluate_diplomacy_and_trade(
    snapshots: &[WorldSnapshot],
    dt_eff: f64,
    network: &mut CivilizationNetwork,
    mineral_deltas: &mut [f64],
    stability_deltas: &mut [f32],
) {
    let mut prev_trust_map: rustc_hash::FxHashMap<(&str, &str), f32> =
        rustc_hash::FxHashMap::with_capacity_and_hasher(
            network.relations.len(),
            rustc_hash::FxBuildHasher,
        );
    for r in &network.relations {
        let key = if r.world_a <= r.world_b {
            (r.world_a.as_str(), r.world_b.as_str())
        } else {
            (r.world_b.as_str(), r.world_a.as_str())
        };
        prev_trust_map.insert(key, r.trust);
    }

    network.trade_corridors.clear();
    let mut next_relations = Vec::new();
    let mut outbound_exports = vec![0.0_f64; snapshots.len()];
    let mut pending_transfers: Vec<(usize, usize, f64)> = Vec::new();
    let mut treaties = 0u32;
    let mut wars = 0u32;

    for (i, wa) in snapshots.iter().enumerate() {
        for (j, wb) in snapshots.iter().enumerate().skip(i + 1) {
            let key = if wa.name <= wb.name {
                (wa.name.as_str(), wb.name.as_str())
            } else {
                (wb.name.as_str(), wa.name.as_str())
            };
            let prev_trust = prev_trust_map.get(&key).copied().unwrap_or(0.25);

            let scarce = wa.minerals < 8.0
                || wb.minerals < 8.0
                || wa.online_ratio < 0.65
                || wb.online_ratio < 0.65;
            let unstable = wa.stability < 0.50 || wb.stability < 0.50;

            let policy_bias = compute_policy_trust_modifier(wa.policy, wb.policy) * (dt_eff as f32);
            let trust_delta = if scarce && unstable {
                -0.18 * (dt_eff as f32)
            } else if scarce {
                -0.06 * (dt_eff as f32)
            } else {
                0.08 * (dt_eff as f32)
            } + policy_bias;
            let trust = (prev_trust + trust_delta).clamp(-1.0, 1.0);

            let relation = if trust >= 0.55 {
                treaties += 1;
                DiplomaticRelation::Alliance
            } else if trust >= 0.15 {
                treaties += 1;
                DiplomaticRelation::TradePact
            } else if trust <= -0.45 {
                wars += 1;
                DiplomaticRelation::ResourceWar
            } else if trust <= -0.15 {
                DiplomaticRelation::Tension
            } else {
                DiplomaticRelation::Neutral
            };

            if matches!(
                relation,
                DiplomaticRelation::Alliance | DiplomaticRelation::TradePact
            ) {
                let (donor, recip, flow) = if wa.minerals >= wb.minerals {
                    (i, j, ((wa.minerals - wb.minerals) * 0.08).clamp(0.0, 6.0))
                } else {
                    (j, i, ((wb.minerals - wa.minerals) * 0.08).clamp(0.0, 6.0))
                };
                let donor_minerals = snapshots.get(donor).map_or(0.0, |w| w.minerals.max(0.0));
                let transferred = (flow * dt_eff).min(donor_minerals * 0.25);
                if transferred > 0.0 {
                    if let Some(exp) = outbound_exports.get_mut(donor) {
                        *exp += transferred;
                    }
                    pending_transfers.push((donor, recip, transferred));
                }
                if let Some(sa) = stability_deltas.get_mut(i) {
                    *sa += 0.005 * (dt_eff as f32);
                }
                if let Some(sb) = stability_deltas.get_mut(j) {
                    *sb += 0.005 * (dt_eff as f32);
                }
                if let (Some(from_w), Some(to_w)) = (snapshots.get(donor), snapshots.get(recip)) {
                    network.trade_corridors.push(TradeCorridor {
                        from_world: from_w.name.clone(),
                        to_world: to_w.name.clone(),
                        mineral_flow_per_yr: flow,
                        energy_flow_tw: (from_w.energy_surplus_tw.max(0.0) * 0.15).min(50.0),
                    });
                }
            } else if relation == DiplomaticRelation::ResourceWar {
                for idx in [i, j] {
                    if let Some(s) = stability_deltas.get_mut(idx) {
                        *s -= 0.025 * (dt_eff as f32);
                    }
                    if let Some(m) = mineral_deltas.get_mut(idx) {
                        *m -= 2.5 * dt_eff;
                    }
                }
            }

            next_relations.push(DiplomaticPair {
                world_a: wa.name.clone(),
                world_b: wb.name.clone(),
                relation,
                trust,
            });
        }
    }

    // Scale outbound mineral transfers per donor so a world with >4 partners never exports >100% of reserves.
    for (donor, recip, amt) in pending_transfers {
        let total_out = outbound_exports.get(donor).copied().unwrap_or(0.0);
        let max_out = snapshots.get(donor).map_or(0.0, |w| w.minerals.max(0.0));
        let scale = if total_out > max_out && total_out > 1e-9 {
            max_out / total_out
        } else {
            1.0
        };
        let actual = amt * scale;
        if let Some(d) = mineral_deltas.get_mut(donor) {
            *d -= actual;
        }
        if let Some(r) = mineral_deltas.get_mut(recip) {
            *r += actual;
        }
    }

    network.relations = next_relations;
    network.active_treaties = treaties;
    network.active_wars = wars;
}

#[allow(
    clippy::too_many_arguments,
    reason = "Internal refugee migration solver"
)]
fn evaluate_refugee_migrations(
    snapshots: &[WorldSnapshot],
    star_lum: f64,
    dt_eff: f64,
    epoch_yr: f64,
    network: &mut CivilizationNetwork,
    mut causal: Option<&mut CausalEventGraph>,
    active_branch: &str,
    pop_deltas: &mut [f64],
) {
    for (i, source) in snapshots.iter().enumerate() {
        let Some(cause) = evaluate_migration_threat(source, star_lum) else {
            continue;
        };
        if source.population_b <= 0.10 {
            continue;
        }
        // Pick safest available destination world
        let best_dest = snapshots
            .iter()
            .enumerate()
            .filter(|(j, dst)| *j != i && evaluate_migration_threat(dst, star_lum).is_none())
            .max_by(|(_, a), (_, b)| {
                let score_a = a.stability - (a.temp_k - 288.0).abs() * 0.005;
                let score_b = b.stability - (b.temp_k - 288.0).abs() * 0.005;
                score_a
                    .partial_cmp(&score_b)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });

        let Some((dest_idx, dest)) = best_dest else {
            continue;
        };
        let evacuated =
            (source.population_b * 0.06 * dt_eff).clamp(0.01, source.population_b * 0.40);
        if let Some(ps) = pop_deltas.get_mut(i) {
            *ps -= evacuated;
        }
        if let Some(pd) = pop_deltas.get_mut(dest_idx) {
            *pd += evacuated;
        }
        network.total_refugees_relocated_b += evacuated;
        let should_log = network.recent_migrations.last().is_none_or(|m| {
            m.from_world != source.name
                || m.to_world != dest.name
                || (epoch_yr - m.epoch_yr).abs() >= 10.0
        });
        if should_log {
            network.recent_migrations.push(RefugeeMigrationRecord {
                epoch_yr,
                from_world: source.name.clone(),
                to_world: dest.name.clone(),
                refugees_billions: evacuated,
                cause: cause.to_string(),
            });
            if network.recent_migrations.len() > 8 {
                network.recent_migrations.remove(0);
            }
            if let Some(ref mut cg) = causal {
                cg.record_event(
                    epoch_yr,
                    active_branch,
                    CausalEventCategory::Civilization,
                    format!("Refugee Exodus: {} → {}", source.name, dest.name),
                    format!("{evacuated:.2}B relocated due to {cause}"),
                    source.name.clone(),
                    Some(dest.name.clone()),
                );
            }
        }
    }
}
