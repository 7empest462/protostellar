//! Persistent Star-Hopping Campaign Map & Interstellar Expedition Logistics (Milestone 23).
//!
//! Maintains a persistent multi-system star graph where each star system stores its latest
//! serialized [`SystemSaveData`] snapshot, colony count, mineral export rate, active research,
//! ship-loss ledger, and recoverable colony archaeology sites.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::game::ui::NotificationToast;
use crate::rendering::effects::megastructures::DysonSwarm;
use crate::simulation::biology::CivilizationState;
use crate::simulation::components::celestial::CentralStar;
use crate::simulation::economy::ScienceData;
use crate::simulation::experiments::deterministic_unit_f64;
use crate::simulation::interstellar::{
    ColonyArchaeologySite, ExpeditionPlan, ExpeditionProfile, compute_expedition_plan,
};
use crate::simulation::resources::{DiskParameters, SimTime, SimulationConfig, TimeWarp};
use crate::simulation::scenarios::{ActiveScenarioState, LoadScenarioEvent, ScenarioPreset};
use crate::simulation::serialization::{
    BodySerializeQuery, ImportSystemSeedJsonEvent, Phase5SerializeQueries, build_campaign_save,
    build_progression_save, build_system_save_data, collect_bodies_save, collect_entity_name_map,
    collect_probes_save, collect_standalone_alfven_save, encode_system_seed_json,
};
use crate::simulation::timeline::{CausalEventCategory, CausalEventGraph, TimelineBranchTree};

/// Current exploration/habitation status of a star system node on the campaign map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StarSystemNodeStatus {
    Unexplored,
    Active,
    Colonized,
    AbandonedRuins,
    Collapsed,
}

impl StarSystemNodeStatus {
    /// Short HUD badge for the campaign map list.
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Unexplored => "UNEXPLORED",
            Self::Active => "ACTIVE",
            Self::Colonized => "COLONIZED",
            Self::AbandonedRuins => "RUINS",
            Self::Collapsed => "COLLAPSED",
        }
    }
}

/// Persistent node representing one star system in the Star-Hopping Campaign Map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StarSystemNode {
    pub id: String,
    pub name: String,
    pub preset: ScenarioPreset,
    pub coords_ly: (f64, f64),
    pub spectral_class: String,
    pub status: StarSystemNodeStatus,
    pub colonies: u32,
    pub mineral_export_rate: f64,
    pub active_research: String,
    /// Encoded `PROTOSTELLAR_SEED_V1:...` snapshot preserving this system's exact state across jumps.
    pub saved_snapshot_json: Option<String>,
    pub archaeology: Option<ColonyArchaeologySite>,
}

/// Result of executing an interstellar star-hop expedition.
#[derive(Debug, Clone, PartialEq)]
pub struct StarHopOutcome {
    pub succeeded: bool,
    pub from_name: String,
    pub to_name: String,
    pub destination_preset: ScenarioPreset,
    pub restored_snapshot: Option<String>,
    pub plan: ExpeditionPlan,
    pub discovered_archaeology: Option<ColonyArchaeologySite>,
}

/// Event requesting a star-hopping campaign jump from the active system to `selected_target_id`.
#[derive(Event, Message, Debug, Clone, Default)]
pub struct LaunchGalaxyExpeditionEvent {
    pub seed_override: Option<u64>,
}

/// Persistent multi-system Star-Hopping Campaign Map resource (Milestone 23).
#[derive(Resource, Debug, Clone, Serialize, Deserialize)]
pub struct GalaxyCampaignMap {
    pub is_open: bool,
    pub nodes: Vec<StarSystemNode>,
    pub active_system_id: String,
    pub selected_target_id: String,
    pub selected_profile: ExpeditionProfile,
    pub shielding_level: f64,
    pub cumulative_ships_launched: u32,
    pub cumulative_ships_lost: u32,
    pub total_archaeology_discoveries: u32,
    #[serde(default)]
    pub pending_archaeology_science: f64,
    #[serde(skip)]
    pub carried_science: Option<ScienceData>,
    #[serde(skip)]
    pub carried_techs: Option<crate::simulation::economy::UnlockedTechs>,
    pub expedition_log: Vec<String>,
}

impl Default for GalaxyCampaignMap {
    fn default() -> Self {
        Self {
            is_open: false,
            nodes: default_star_system_nodes(),
            active_system_id: "sol".to_string(),
            selected_target_id: "alpha_cen".to_string(),
            selected_profile: ExpeditionProfile::HibernationArk,
            shielding_level: 0.65,
            cumulative_ships_launched: 0,
            cumulative_ships_lost: 0,
            total_archaeology_discoveries: 0,
            pending_archaeology_science: 0.0,
            carried_science: None,
            carried_techs: None,
            expedition_log: Vec::new(),
        }
    }
}

fn default_star_system_nodes() -> Vec<StarSystemNode> {
    vec![
        StarSystemNode {
            id: "sol".into(),
            name: "Sol System".into(),
            preset: ScenarioPreset::SolarNebulaMmsn,
            coords_ly: (0.0, 0.0),
            spectral_class: "G2V".into(),
            status: StarSystemNodeStatus::Active,
            colonies: 1,
            mineral_export_rate: 12.0,
            active_research: "Orbital Logistics".into(),
            saved_snapshot_json: None,
            archaeology: None,
        },
        StarSystemNode {
            id: "alpha_cen".into(),
            name: "Alpha Centauri".into(),
            preset: ScenarioPreset::AlphaCentauriTriple,
            coords_ly: (4.37, 0.80),
            spectral_class: "G2V+K1V+M5V".into(),
            status: StarSystemNodeStatus::Unexplored,
            colonies: 0,
            mineral_export_rate: 0.0,
            active_research: "Proxima Survey".into(),
            saved_snapshot_json: None,
            archaeology: None,
        },
        StarSystemNode {
            id: "dying_sun".into(),
            name: "Dying Sun Exodus".into(),
            preset: ScenarioPreset::DyingSunExodus,
            coords_ly: (12.4, -14.2),
            spectral_class: "G2V→RGB".into(),
            status: StarSystemNodeStatus::AbandonedRuins,
            colonies: 0,
            mineral_export_rate: 0.0,
            active_research: "Red-Giant Evacuation".into(),
            saved_snapshot_json: None,
            archaeology: Some(ColonyArchaeologySite {
                site_name: "Helios Archive Orbital Vault".into(),
                lore_summary: "Dormant L4 relay satellites preserving pre-exodus star charts"
                    .into(),
                science_bonus: 320.0,
                recovered: false,
            }),
        },
        StarSystemNode {
            id: "trappist_1".into(),
            name: "TRAPPIST-1".into(),
            preset: ScenarioPreset::Trappist1System,
            coords_ly: (-18.5, 36.2),
            spectral_class: "M8V".into(),
            status: StarSystemNodeStatus::Unexplored,
            colonies: 0,
            mineral_export_rate: 0.0,
            active_research: "Resonant Chain Bio".into(),
            saved_snapshot_json: None,
            archaeology: None,
        },
        StarSystemNode {
            id: "binary_wd".into(),
            name: "Binary White Dwarf".into(),
            preset: ScenarioPreset::BinaryWhiteDwarfTypeIa,
            coords_ly: (-42.0, -28.0),
            spectral_class: "CO-WD Pair".into(),
            status: StarSystemNodeStatus::Collapsed,
            colonies: 0,
            mineral_export_rate: 0.0,
            active_research: "Degenerate Physics".into(),
            saved_snapshot_json: None,
            archaeology: Some(ColonyArchaeologySite {
                site_name: "Cinder-Core Relay Ruins".into(),
                lore_summary: "Shattered Dyson-frame struts & encrypted gravimetric telemetry"
                    .into(),
                science_bonus: 450.0,
                recovered: false,
            }),
        },
        StarSystemNode {
            id: "kepler_16".into(),
            name: "Kepler-16 Binary".into(),
            preset: ScenarioPreset::Kepler16Circumbinary,
            coords_ly: (112.0, 165.0),
            spectral_class: "K+M Binary".into(),
            status: StarSystemNodeStatus::Unexplored,
            colonies: 0,
            mineral_export_rate: 0.0,
            active_research: "Circumbinary Hab".into(),
            saved_snapshot_json: None,
            archaeology: None,
        },
    ]
}

impl GalaxyCampaignMap {
    /// Looks up a node by ID.
    #[must_use]
    pub fn get_node(&self, id: &str) -> Option<&StarSystemNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// Looks up a mutable node by ID.
    pub fn get_node_mut(&mut self, id: &str) -> Option<&mut StarSystemNode> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    /// Euclidean interstellar distance in light-years between two system nodes.
    #[must_use]
    pub fn distance_between_ly(&self, from_id: &str, to_id: &str) -> f64 {
        let Some((a, b)) = self.get_node(from_id).zip(self.get_node(to_id)) else {
            return 4.37;
        };
        let dx = b.coords_ly.0 - a.coords_ly.0;
        let dy = b.coords_ly.1 - a.coords_ly.1;
        (dx * dx + dy * dy).sqrt().max(0.1)
    }

    /// Cycles `selected_target_id` across all non-active destination nodes.
    pub fn cycle_target(&mut self, delta: isize) -> Option<&StarSystemNode> {
        let candidates: Vec<usize> = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.id != self.active_system_id)
            .map(|(i, _)| i)
            .collect();
        if candidates.is_empty() {
            return None;
        }
        let cur_pos = candidates
            .iter()
            .position(|&idx| {
                self.nodes
                    .get(idx)
                    .is_some_and(|n| n.id == self.selected_target_id)
            })
            .unwrap_or(0);
        let len = candidates.len().cast_signed();
        let next_pos = ((cur_pos.cast_signed() + delta).rem_euclid(len)).cast_unsigned();
        let target_idx = *candidates.get(next_pos)?;
        if let Some(node) = self.nodes.get(target_idx) {
            self.selected_target_id.clone_from(&node.id);
        }
        self.nodes.get(target_idx)
    }

    /// Computes an engineering & Lorentz transit preview for jumping from active to selected target.
    #[must_use]
    pub fn plan_selected_expedition(&self, has_dyson_beam: bool) -> Option<ExpeditionPlan> {
        if self.active_system_id == self.selected_target_id {
            return None;
        }
        let dist = self.distance_between_ly(&self.active_system_id, &self.selected_target_id);
        Some(compute_expedition_plan(
            self.selected_profile,
            dist,
            has_dyson_beam,
            self.shielding_level,
        ))
    }

    /// Persists a serialized system snapshot & economy summary onto `system_id`.
    pub fn record_system_snapshot(
        &mut self,
        system_id: &str,
        snapshot_json: String,
        colonies: u32,
        mineral_export_rate: f64,
    ) {
        if let Some(node) = self.get_node_mut(system_id) {
            node.saved_snapshot_json = Some(snapshot_json);
            node.colonies = colonies.max(node.colonies);
            node.mineral_export_rate = mineral_export_rate;
            if node.status == StarSystemNodeStatus::Active {
                node.status = if node.colonies > 0 {
                    StarSystemNodeStatus::Colonized
                } else {
                    StarSystemNodeStatus::AbandonedRuins
                };
            }
        }
    }

    /// Executes a deterministic star-hop from `active_system_id` to `selected_target_id`.
    pub fn execute_star_hop(&mut self, seed: u64, has_dyson_beam: bool) -> Option<StarHopOutcome> {
        let plan = self.plan_selected_expedition(has_dyson_beam)?;
        let from_id = self.active_system_id.clone();
        let to_id = self.selected_target_id.clone();
        let from_name = self.get_node(&from_id)?.name.clone();
        let to_name = self.get_node(&to_id)?.name.clone();
        let destination_preset = self.get_node(&to_id)?.preset;

        self.cumulative_ships_launched = self.cumulative_ships_launched.saturating_add(1);
        let roll = deterministic_unit_f64(seed, u64::from(self.cumulative_ships_launched));
        let succeeded = roll <= plan.survival_probability;

        if !succeeded {
            self.cumulative_ships_lost = self.cumulative_ships_lost.saturating_add(1);
            let msg = format!(
                "✖ {} lost en route {} → {} ({:.1} ly, surv {:.0}%)",
                plan.profile.label(),
                from_name,
                to_name,
                plan.distance_ly,
                plan.survival_probability * 100.0
            );
            self.push_log(msg);
            return Some(StarHopOutcome {
                succeeded: false,
                from_name,
                to_name,
                destination_preset,
                restored_snapshot: None,
                plan,
                discovered_archaeology: None,
            });
        }

        let mut discovered_archaeology = None;
        let mut restored_snapshot = None;
        if let Some(dst) = self.get_node_mut(&to_id) {
            restored_snapshot.clone_from(&dst.saved_snapshot_json);
            if let Some(ref mut site) = dst.archaeology
                && !site.recovered
            {
                site.recovered = true;
                discovered_archaeology = Some(site.clone());
            }
            dst.status = StarSystemNodeStatus::Active;
            dst.colonies = dst.colonies.max(1);
        }
        if discovered_archaeology.is_some() {
            self.total_archaeology_discoveries =
                self.total_archaeology_discoveries.saturating_add(1);
        }
        self.active_system_id = to_id;
        let _ = self.cycle_target(1);

        let arch_tag = discovered_archaeology
            .as_ref()
            .map_or(String::new(), |a| format!(" | 🏛️ Found {}", a.site_name));
        let msg = format!(
            "🚀 {} arrived {} → {} ({:.1} yr ship / {:.1} yr coord, γ={:.3}){arch_tag}",
            plan.profile.label(),
            from_name,
            to_name,
            plan.ship_proper_years,
            plan.coordinate_travel_years,
            plan.lorentz_gamma
        );
        self.push_log(msg);

        Some(StarHopOutcome {
            succeeded: true,
            from_name,
            to_name,
            destination_preset,
            restored_snapshot,
            plan,
            discovered_archaeology,
        })
    }

    fn push_log(&mut self, entry: String) {
        self.expedition_log.push(entry);
        if self.expedition_log.len() > 8 {
            self.expedition_log.remove(0);
        }
    }
}

/// Bundled simulation & serialization parameters for snapshotting the active star system on jump.
#[derive(bevy::ecs::system::SystemParam)]
pub struct GalaxyExpeditionSnapshotParams<'w, 's> {
    pub sim_time: Res<'w, SimTime>,
    pub time_warp: Res<'w, TimeWarp>,
    pub disk_params: Res<'w, DiskParameters>,
    pub config: Res<'w, SimulationConfig>,
    pub theia_state: Option<Res<'w, crate::simulation::accretion::TheiaImpactState>>,
    pub lhb_state: Option<Res<'w, crate::game::phases::LateHeavyBombardmentState>>,
    pub scenario_state: Option<Res<'w, ActiveScenarioState>>,
    pub dyson_query: Query<'w, 's, &'static DysonSwarm, With<CentralStar>>,
    pub civ_query: Query<'w, 's, &'static CivilizationState>,
    pub bodies_query: BodySerializeQuery<'w, 's>,
    pub phase5_queries: Phase5SerializeQueries<'w, 's>,
}

/// ECS system executing star-hopping jumps, persisting departure snapshots, restoring visited systems,
/// and crediting colony archaeology discoveries.
#[allow(
    clippy::too_many_arguments,
    reason = "Star-hop execution snapshots current world, updates campaign map, and triggers transition"
)]
pub fn handle_launch_galaxy_expedition_system(
    mut events: MessageReader<LaunchGalaxyExpeditionEvent>,
    mut map: ResMut<GalaxyCampaignMap>,
    mut causal: Option<ResMut<CausalEventGraph>>,
    timeline: Option<Res<TimelineBranchTree>>,
    snap: GalaxyExpeditionSnapshotParams,
    mut load_writer: Option<MessageWriter<LoadScenarioEvent>>,
    mut import_writer: Option<MessageWriter<ImportSystemSeedJsonEvent>>,
    mut toast: Option<ResMut<NotificationToast>>,
) {
    let Some(ev) = events.read().last().cloned() else {
        return;
    };

    // 1. Snapshot the current departure system before jumping
    let entity_to_name = collect_entity_name_map(&snap.bodies_query);
    let (bodies, biosphere_evolution) = collect_bodies_save(
        &snap.bodies_query,
        &entity_to_name,
        &snap.phase5_queries.bodies_extra,
    );
    let probes = collect_probes_save(&snap.phase5_queries.probes);
    let alfven = collect_standalone_alfven_save(&entity_to_name, &snap.phase5_queries.alfven_waves);
    let mut save_data = build_system_save_data(
        &snap.sim_time,
        &snap.time_warp,
        &snap.disk_params,
        &snap.config,
        snap.theia_state.as_deref(),
        snap.lhb_state.as_deref(),
        snap.scenario_state.as_deref(),
        bodies,
        probes,
        alfven,
    );
    save_data.biosphere_evolution = biosphere_evolution;
    save_data.progression = build_progression_save(&snap.phase5_queries);
    save_data.campaign_state = build_campaign_save(&snap.phase5_queries);
    save_data.interstellar_lineage = snap.phase5_queries.progression.5.as_deref().cloned();

    let colonies = snap.civ_query.iter().count() as u32;
    let mineral_export: f64 = snap
        .civ_query
        .iter()
        .map(|c| (c.mineral_stockpile * 0.05).min(25.0))
        .sum();
    let encoded_snapshot = encode_system_seed_json(&save_data).ok();
    let departure_id = map.active_system_id.clone();

    let has_dyson = snap
        .dyson_query
        .iter()
        .any(|d| d.completion_fraction >= 0.20);
    let seed = ev
        .seed_override
        .unwrap_or_else(|| snap.sim_time.step_count.wrapping_add(0x23_0001));
    let Some(outcome) = map.execute_star_hop(seed, has_dyson) else {
        return;
    };

    if !outcome.succeeded {
        if let Some(ref mut t) = toast {
            t.message = format!(
                "✖ Expedition Lost en route {} → {}! (Ships lost: {})",
                outcome.from_name, outcome.to_name, map.cumulative_ships_lost
            );
            t.timer = 5.0;
        }
        return;
    }

    // Only mark the departure node as Colonized/Ruins once the expedition succeeds!
    if let Some(encoded) = encoded_snapshot {
        map.record_system_snapshot(&departure_id, encoded, colonies, mineral_export);
    }

    // Preserve player Science & UnlockedTechs across the star-hop load/import boundary.
    map.carried_science = snap.phase5_queries.progression.1.as_deref().cloned();
    map.carried_techs = snap.phase5_queries.progression.2.as_deref().cloned();

    if let Some(ref arch) = outcome.discovered_archaeology {
        map.pending_archaeology_science += arch.science_bonus;
        if let Some(ref mut cg) = causal {
            let branch = timeline
                .as_deref()
                .map_or("Main", |t| t.active_branch.as_str());
            cg.record_event(
                snap.sim_time.elapsed_years,
                branch,
                CausalEventCategory::Civilization,
                format!("Colony Archaeology: {}", arch.site_name),
                format!("{} (+{:.0} Science)", arch.lore_summary, arch.science_bonus),
                outcome.to_name.clone(),
                None,
            );
        }
    }

    map.is_open = false;
    if let Some(ref mut t) = toast {
        let arch_msg = outcome
            .discovered_archaeology
            .as_ref()
            .map_or(String::new(), |a| {
                format!(" | 🏛️ {} (+{:.0} Sci)", a.site_name, a.science_bonus)
            });
        t.message = format!(
            "🌌 Star-Hop Arrived: {} → {} ({:.1} yr ship / {:.1} yr coord, γ={:.2}){arch_msg}",
            outcome.from_name,
            outcome.to_name,
            outcome.plan.ship_proper_years,
            outcome.plan.coordinate_travel_years,
            outcome.plan.lorentz_gamma
        );
        t.timer = 5.5;
    }

    if let Some(payload) = outcome.restored_snapshot {
        if let Some(ref mut w) = import_writer {
            w.write(ImportSystemSeedJsonEvent { payload });
        }
    } else if let Some(ref mut w) = load_writer {
        w.write(LoadScenarioEvent(outcome.destination_preset));
    }
}

/// Restores carried Science/Tech progression after a star-hop load/import and credits pending
/// colony archaeology science bonuses into [`ScienceData`] without conflicting with
/// [`Phase5SerializeQueries`]'s read-only `ScienceData` access during snapshot capture.
pub fn apply_pending_archaeology_science_system(
    mut map: ResMut<GalaxyCampaignMap>,
    mut science: Option<ResMut<ScienceData>>,
    mut techs: Option<ResMut<crate::simulation::economy::UnlockedTechs>>,
) {
    if let (Some(carried_sci), Some(ref mut sci)) = (map.carried_science.take(), science.as_mut()) {
        sci.points = sci.points.max(carried_sci.points);
        sci.lifetime_points = sci.lifetime_points.max(carried_sci.lifetime_points);
    }
    if let (Some(carried_tech), Some(ref mut tech_res)) = (map.carried_techs.take(), techs.as_mut())
    {
        for id in carried_tech.unlocked {
            tech_res.unlocked.insert(id);
        }
    }
    if map.pending_archaeology_science <= 0.0 {
        return;
    }
    if let Some(ref mut sci) = science {
        sci.points += map.pending_archaeology_science;
        sci.lifetime_points += map.pending_archaeology_science;
        map.pending_archaeology_science = 0.0;
    }
}
