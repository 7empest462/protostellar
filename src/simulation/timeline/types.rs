//! Data structures for Milestone 19: Timeline Branching, Rewind & Causal History.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::simulation::components::{BodyType, ClimateRegime};
use crate::simulation::serialization::SystemSaveData;
use crate::utils::constants::G_ASTRO;

/// Maximum number of full system snapshots retained in memory to bound RAM usage.
pub const MAX_TIMELINE_SNAPSHOTS: usize = 64;

/// Maximum number of causal history nodes retained in memory.
pub const MAX_CAUSAL_EVENTS: usize = 256;

/// Aggregate astrophysical & civilization metrics computed from a `SystemSaveData` snapshot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct TimelineSummaryMetrics {
    pub body_count: usize,
    pub planet_count: usize,
    pub moon_count: usize,
    pub habitable_worlds: usize,
    pub evolved_worlds: usize,
    pub mean_ecosystem_health: f32,
    pub mean_biodiversity: f32,
    pub total_extinctions: u32,
    pub total_civilizations: usize,
    pub max_kardashev: f32,
    pub mean_eccentricity: f64,
    pub total_mass_solar: f64,
}

/// Comparison delta between two timeline snapshots (`b - a`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TimelineComparisonDelta {
    pub epoch_delta_yr: f64,
    pub body_delta: isize,
    pub planet_delta: isize,
    pub moon_delta: isize,
    pub habitable_delta: isize,
    pub evolved_worlds_delta: isize,
    pub mean_ecosystem_health_delta: f32,
    pub mean_biodiversity_delta: f32,
    pub total_extinctions_delta: i64,
    pub civ_delta: isize,
    pub max_kardashev_delta: f32,
    pub mean_eccentricity_delta: f64,
}

impl TimelineSummaryMetrics {
    /// Computes aggregate summary metrics directly from a serialized `SystemSaveData`.
    #[must_use]
    pub fn from_save_data(save: &SystemSaveData) -> Self {
        let mut planet_count = 0usize;
        let mut moon_count = 0usize;
        let mut habitable_worlds = 0usize;
        let mut evolved_worlds = 0usize;
        let mut ecosystem_health_sum = 0.0_f64;
        let mut biodiversity_sum = 0.0_f64;
        let mut total_extinctions = 0_u32;
        let mut total_civilizations = 0usize;
        let mut max_kardashev = 0.0_f32;
        let mut total_mass_solar = 0.0_f64;

        let primary_star = save.bodies.iter().find(|b| b.is_central_star).or_else(|| {
            save.bodies
                .iter()
                .find(|b| b.body_type.is_star_or_remnant())
        });
        let (star_pos, star_vel, star_mass) = primary_star.map_or(
            (bevy::math::DVec3::ZERO, bevy::math::DVec3::ZERO, 1.0),
            |s| (s.position, s.velocity, s.mass.max(1e-6)),
        );

        let mut ecc_sum = 0.0_f64;
        let mut ecc_count = 0usize;

        for b in &save.bodies {
            total_mass_solar += b.mass.max(0.0);
            if b.body_type == BodyType::Moon || b.satellite.is_some() {
                moon_count += 1;
            } else if b.body_type.is_planet() {
                planet_count += 1;
                let r_rel = b.position - star_pos;
                let v_rel = b.velocity - star_vel;
                let r = r_rel.length();
                let mu = G_ASTRO * (star_mass + b.mass.max(0.0));
                if r > 1e-6 && mu > 1e-12 {
                    let h = r_rel.cross(v_rel);
                    let e_vec = v_rel.cross(h) / mu - r_rel / r;
                    let e = e_vec.length();
                    if e.is_finite() && e < 1.5 {
                        ecc_sum += e;
                        ecc_count += 1;
                    }
                }
            }

            let is_habitable = b.climate.as_ref().is_some_and(|c| {
                c.climate_regime == ClimateRegime::TemperateHabitable
                    || (260.0..=325.0).contains(&c.surface_temperature_k)
            });
            if is_habitable && (b.body_type.is_planet() || b.body_type == BodyType::Moon) {
                habitable_worlds += 1;
            }

            if (b.body_type.is_planet() || b.body_type == BodyType::Moon)
                && let Some(evolution) = save.biosphere_evolution_for_body(b)
            {
                evolved_worlds += 1;
                ecosystem_health_sum += f64::from(evolution.ecosystem_health);
                biodiversity_sum += f64::from(evolution.biodiversity_index);
                total_extinctions =
                    total_extinctions.saturating_add(evolution.extinction_events_count);
            }

            if let Some(ref civ) = b.civilization {
                total_civilizations += 1;
                max_kardashev = max_kardashev.max(civ.kardashev_level);
            }
        }

        let mean_eccentricity = if ecc_count > 0 {
            ecc_sum / (ecc_count as f64)
        } else {
            0.0
        };
        let mean_ecosystem_health = if evolved_worlds > 0 {
            (ecosystem_health_sum / evolved_worlds as f64) as f32
        } else {
            0.0
        };
        let mean_biodiversity = if evolved_worlds > 0 {
            (biodiversity_sum / evolved_worlds as f64) as f32
        } else {
            0.0
        };

        Self {
            body_count: save.bodies.len(),
            planet_count,
            moon_count,
            habitable_worlds,
            evolved_worlds,
            mean_ecosystem_health,
            mean_biodiversity,
            total_extinctions,
            total_civilizations,
            max_kardashev,
            mean_eccentricity,
            total_mass_solar,
        }
    }

    /// Computes `other - self` comparison deltas.
    #[must_use]
    pub fn diff(&self, other: &Self, epoch_a: f64, epoch_b: f64) -> TimelineComparisonDelta {
        TimelineComparisonDelta {
            epoch_delta_yr: epoch_b - epoch_a,
            body_delta: other.body_count.cast_signed() - self.body_count.cast_signed(),
            planet_delta: other.planet_count.cast_signed() - self.planet_count.cast_signed(),
            moon_delta: other.moon_count.cast_signed() - self.moon_count.cast_signed(),
            habitable_delta: other.habitable_worlds.cast_signed()
                - self.habitable_worlds.cast_signed(),
            evolved_worlds_delta: other.evolved_worlds.cast_signed()
                - self.evolved_worlds.cast_signed(),
            mean_ecosystem_health_delta: other.mean_ecosystem_health - self.mean_ecosystem_health,
            mean_biodiversity_delta: other.mean_biodiversity - self.mean_biodiversity,
            total_extinctions_delta: i64::from(other.total_extinctions)
                - i64::from(self.total_extinctions),
            civ_delta: other.total_civilizations.cast_signed()
                - self.total_civilizations.cast_signed(),
            max_kardashev_delta: other.max_kardashev - self.max_kardashev,
            mean_eccentricity_delta: other.mean_eccentricity - self.mean_eccentricity,
        }
    }
}

/// A single saved snapshot node in the branching simulation timeline.
#[derive(Debug, Clone)]
pub struct SnapshotNode {
    pub id: u64,
    pub parent_id: Option<u64>,
    pub branch_name: String,
    pub epoch_yr: f64,
    pub label: String,
    pub save_data: SystemSaveData,
    pub summary: TimelineSummaryMetrics,
}

/// Resource storing the branching snapshot tree, active branch, and comparison selection.
#[derive(Resource, Debug, Clone)]
pub struct TimelineBranchTree {
    pub is_open: bool,
    pub nodes: Vec<SnapshotNode>,
    pub active_node_id: Option<u64>,
    pub selected_node_id: Option<u64>,
    pub active_branch: String,
    pub compare_node_a: Option<u64>,
    pub compare_node_b: Option<u64>,
    pub next_node_id: u64,
    pub next_branch_seq: u32,
    pub auto_snapshot_interval_yr: f64,
    pub last_auto_snapshot_yr: f64,
}

impl Default for TimelineBranchTree {
    fn default() -> Self {
        Self {
            is_open: false,
            nodes: Vec::new(),
            active_node_id: None,
            selected_node_id: None,
            active_branch: "Main".to_string(),
            compare_node_a: None,
            compare_node_b: None,
            next_node_id: 1,
            next_branch_seq: 1,
            auto_snapshot_interval_yr: 0.0,
            last_auto_snapshot_yr: 0.0,
        }
    }
}

impl TimelineBranchTree {
    /// Appends a new snapshot node under `active_node_id` on `active_branch` and returns its ID.
    pub fn push_snapshot(&mut self, label: String, mut save_data: SystemSaveData) -> u64 {
        let id = self.next_node_id;
        self.next_node_id = self.next_node_id.saturating_add(1);
        save_data
            .run_metadata
            .branch_name
            .clone_from(&self.active_branch);
        let summary = TimelineSummaryMetrics::from_save_data(&save_data);
        let epoch_yr = save_data.timestamp_epoch_yr;
        let node = SnapshotNode {
            id,
            parent_id: self.active_node_id,
            branch_name: self.active_branch.clone(),
            epoch_yr,
            label,
            save_data,
            summary,
        };
        self.nodes.push(node);
        if self.nodes.len() > MAX_TIMELINE_SNAPSHOTS {
            self.nodes.remove(0);
        }
        self.active_node_id = Some(id);
        self.selected_node_id = Some(id);
        if self.compare_node_a.is_none() {
            self.compare_node_a = Some(id);
        } else {
            self.compare_node_b = Some(id);
        }
        id
    }

    /// Returns all unique branch names in stable creation order (`"Main"` first, then `"Alt-1"`, etc.).
    #[must_use]
    pub fn branch_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for node in &self.nodes {
            if !names.iter().any(|n| n == &node.branch_name) {
                names.push(node.branch_name.clone());
            }
        }
        if !names.iter().any(|n| n == &self.active_branch) {
            names.push(self.active_branch.clone());
        }
        names
    }

    /// Returns the currently highlighted target snapshot ID for Jump/Fork/Save actions.
    #[must_use]
    pub fn effective_selected_id(&self) -> Option<u64> {
        self.selected_node_id
            .filter(|id| self.get_node(*id).is_some())
            .or(self.active_node_id)
            .or_else(|| self.nodes.last().map(|n| n.id))
    }

    /// Cycles the highlighted snapshot (`selected_node_id`) forward or backward through all snapshots.
    pub fn cycle_selected_snapshot(&mut self, delta: isize) -> Option<u64> {
        let next = self.step_node_id(self.effective_selected_id(), delta)?;
        self.selected_node_id = Some(next);
        Some(next)
    }

    /// Cycles across distinct branches and selects the latest snapshot on that branch.
    pub fn cycle_branch(&mut self, delta: isize) -> Option<(String, u64)> {
        let branches: Vec<String> = self
            .branch_names()
            .into_iter()
            .filter(|b| self.nodes.iter().any(|n| &n.branch_name == b))
            .collect();
        if branches.is_empty() {
            return None;
        }
        let cur_branch = self
            .effective_selected_id()
            .and_then(|id| self.get_node(id))
            .map_or_else(|| self.active_branch.clone(), |n| n.branch_name.clone());
        let cur_idx = branches.iter().position(|b| b == &cur_branch).unwrap_or(0);
        let len = branches.len().cast_signed();
        let next_idx = ((cur_idx.cast_signed() + delta).rem_euclid(len)).cast_unsigned();
        let target_branch = branches.get(next_idx)?.clone();
        let target_node = self
            .nodes
            .iter()
            .rev()
            .find(|n| n.branch_name == target_branch)?;
        self.selected_node_id = Some(target_node.id);
        Some((target_branch, target_node.id))
    }

    /// Cycles Compare Slot A (`is_slot_b == false`) or Compare Slot B (`is_slot_b == true`) across all captured snapshots.
    pub fn cycle_compare_slot(&mut self, is_slot_b: bool, delta: isize) -> Option<u64> {
        let current = if is_slot_b {
            self.compare_node_b
        } else {
            self.compare_node_a
        };
        let next = self.step_node_id(current, delta)?;
        if is_slot_b {
            self.compare_node_b = Some(next);
        } else {
            self.compare_node_a = Some(next);
        }
        Some(next)
    }

    fn step_node_id(&self, current: Option<u64>, delta: isize) -> Option<u64> {
        if self.nodes.is_empty() {
            return None;
        }
        let len = self.nodes.len().cast_signed();
        let cur_idx = current
            .and_then(|id| self.nodes.iter().position(|n| n.id == id))
            .unwrap_or(self.nodes.len().saturating_sub(1));
        let next_idx = ((cur_idx.cast_signed() + delta).rem_euclid(len)).cast_unsigned();
        self.nodes.get(next_idx).map(|n| n.id)
    }

    /// Writes a captured snapshot's full [`SystemSaveData`] to disk as a standard loadable JSON save file.
    pub fn save_snapshot_to_disk(
        &self,
        node_id: u64,
        dir: &std::path::Path,
    ) -> Result<std::path::PathBuf, String> {
        let node = self
            .get_node(node_id)
            .ok_or_else(|| format!("Snapshot #{node_id} not found"))?;
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Failed creating {}: {e}", dir.display()))?;
        let safe_branch: String = node
            .branch_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let path = dir.join(format!("timeline_snap_{}_{}.json", node.id, safe_branch));
        let json = serde_json::to_string_pretty(&node.save_data)
            .map_err(|e| format!("Serialization failed: {e}"))?;
        std::fs::write(&path, json).map_err(|e| format!("Write failed: {e}"))?;
        Ok(path)
    }

    /// Looks up a snapshot node by ID.
    #[must_use]
    pub fn get_node(&self, id: u64) -> Option<&SnapshotNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// Allocates a fresh alternate branch name (e.g. `"Alt-1"`, `"Alt-2"`).
    pub fn allocate_fork_branch_name(&mut self) -> String {
        let name = format!("Alt-{}", self.next_branch_seq);
        self.next_branch_seq = self.next_branch_seq.saturating_add(1);
        name
    }

    /// Selects the previous snapshot node before `active_node_id` (parent or preceding entry).
    #[must_use]
    pub fn previous_snapshot_id(&self) -> Option<u64> {
        let active_id = self.active_node_id?;
        if let Some(node) = self.get_node(active_id)
            && let Some(parent_id) = node.parent_id
            && self.get_node(parent_id).is_some()
        {
            return Some(parent_id);
        }
        let idx = self.nodes.iter().position(|n| n.id == active_id)?;
        idx.checked_sub(1)
            .and_then(|prev| self.nodes.get(prev))
            .map(|n| n.id)
    }

    /// Returns the lineage chain from root down to `node_id`.
    #[must_use]
    pub fn lineage_to_root(&self, node_id: u64) -> Vec<&SnapshotNode> {
        let mut chain = Vec::new();
        let mut cur = Some(node_id);
        let mut guard = 0usize;
        while let Some(id) = cur {
            if guard >= MAX_TIMELINE_SNAPSHOTS {
                break;
            }
            guard += 1;
            let Some(node) = self.get_node(id) else {
                break;
            };
            chain.push(node);
            cur = node.parent_id;
        }
        chain.reverse();
        chain
    }

    /// Computes comparison metrics between `compare_node_a` and `compare_node_b`.
    #[must_use]
    pub fn compare_selected(
        &self,
    ) -> Option<(&SnapshotNode, &SnapshotNode, TimelineComparisonDelta)> {
        let a = self.compare_node_a.and_then(|id| self.get_node(id))?;
        let b = self.compare_node_b.and_then(|id| self.get_node(id))?;
        let delta = a.summary.diff(&b.summary, a.epoch_yr, b.epoch_yr);
        Some((a, b, delta))
    }

    /// Resets the branch tree cleanly when the user loads a brand-new scenario preset.
    pub fn reset_for_new_scenario(&mut self) {
        self.nodes.clear();
        self.active_node_id = None;
        self.selected_node_id = None;
        self.active_branch = "Main".to_string();
        self.compare_node_a = None;
        self.compare_node_b = None;
        self.next_node_id = 1;
        self.next_branch_seq = 1;
        self.last_auto_snapshot_yr = 0.0;
    }
}

/// High-level category for a causal history event node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CausalEventCategory {
    Impact,
    MoonFormation,
    StellarEvolution,
    StellarNeighborhood,
    RelativisticMerger,
    RocheDisruption,
    AtmosphereStripped,
    BiosphereTransition,
    MassExtinction,
    BiosphereSterilization,
    Crisis,
    Civilization,
    ColonyFounded,
    TimelineBranch,
}

impl CausalEventCategory {
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Impact => "IMPACT",
            Self::MoonFormation => "MOON",
            Self::StellarEvolution => "STELLAR",
            Self::StellarNeighborhood => "NEIGHBORHOOD",
            Self::RelativisticMerger => "GW-MERGER",
            Self::RocheDisruption => "ROCHE",
            Self::AtmosphereStripped => "ATMO",
            Self::BiosphereTransition => "BIOSPHERE",
            Self::MassExtinction => "EXTINCTION",
            Self::BiosphereSterilization => "STERILIZATION",
            Self::Crisis => "CRISIS",
            Self::Civilization => "CIV",
            Self::ColonyFounded => "COLONY",
            Self::TimelineBranch => "BRANCH",
        }
    }
}

/// A single causal history event node linked to prior events affecting the same bodies.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CausalEventNode {
    pub id: u64,
    pub epoch_yr: f64,
    pub branch_name: String,
    pub category: CausalEventCategory,
    pub title: String,
    pub detail: String,
    pub primary_body: String,
    pub secondary_body: Option<String>,
    pub cause_ids: Vec<u64>,
}

/// Resource storing the bounded causal history graph for "What caused this?" diagnostics.
#[derive(Resource, Debug, Clone)]
pub struct CausalEventGraph {
    pub events: Vec<CausalEventNode>,
    pub next_event_id: u64,
}

impl Default for CausalEventGraph {
    fn default() -> Self {
        Self {
            events: Vec::new(),
            next_event_id: 1,
        }
    }
}

impl CausalEventGraph {
    /// Records a causal event and links the latest prior event for each involved body
    /// on the same branch.
    pub fn record_event(
        &mut self,
        epoch_yr: f64,
        branch_name: &str,
        category: CausalEventCategory,
        title: String,
        detail: String,
        primary_body: String,
        secondary_body: Option<String>,
    ) -> u64 {
        let mut cause_ids = Vec::new();
        for subject in [Some(primary_body.as_str()), secondary_body.as_deref()]
            .into_iter()
            .flatten()
            .filter(|subject| !subject.is_empty())
        {
            if let Some(previous) = self.events.iter().rev().find(|prev| {
                prev.branch_name == branch_name
                    && (prev.primary_body == subject
                        || prev.secondary_body.as_deref() == Some(subject))
            }) && !cause_ids.contains(&previous.id)
            {
                cause_ids.push(previous.id);
            }
        }

        let id = self.next_event_id;
        self.next_event_id = self.next_event_id.saturating_add(1);
        self.events.push(CausalEventNode {
            id,
            epoch_yr,
            branch_name: branch_name.to_string(),
            category,
            title,
            detail,
            primary_body,
            secondary_body,
            cause_ids,
        });
        if self.events.len() > MAX_CAUSAL_EVENTS {
            self.events.remove(0);
        }
        id
    }

    /// Returns the causal history chain affecting `body_name` (most recent first, up to `limit`).
    #[must_use]
    pub fn trace_causes_for_body(&self, body_name: &str, limit: usize) -> Vec<&CausalEventNode> {
        self.events
            .iter()
            .rev()
            .filter(|ev| {
                ev.primary_body == body_name
                    || ev.secondary_body.as_deref() == Some(body_name)
                    || ev.category == CausalEventCategory::TimelineBranch
            })
            .take(limit)
            .collect()
    }

    /// Returns the most recent `limit` causal events system-wide (newest first).
    #[must_use]
    pub fn recent_events(&self, limit: usize) -> Vec<&CausalEventNode> {
        self.events.iter().rev().take(limit).collect()
    }

    /// Clears all causal history nodes on scenario switch.
    pub fn clear(&mut self) {
        self.events.clear();
        self.next_event_id = 1;
    }
}

/// Message requesting an immediate snapshot of the live system into `TimelineBranchTree`.
#[derive(Event, Message, Debug, Clone, Default)]
pub struct CaptureTimelineSnapshotEvent {
    pub label: Option<String>,
}

/// Message requesting a rewind (and optional alternate-history branch fork) to a saved snapshot.
#[derive(Event, Message, Debug, Clone)]
pub struct RewindToTimelineSnapshotEvent {
    pub node_id: u64,
    pub fork_new_branch: bool,
}
