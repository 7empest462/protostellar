//! Stellar Neighborhoods: Nearby Supernovae, Cosmic-Ray Exposure & Habitability Feedbacks.
//!
//! Models a local galactic neighborhood of nearby stars around the active system, tracking
//! massive-star lifespans, nearby core-collapse supernovae, distance-dependent stratospheric
//! ozone depletion (Gehrels et al. 2003), ambient cosmic-ray flux in dense clusters, and
//! downstream impacts on planetary [`BiosphereEvolutionState`] and habitability.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::game::ui::NotificationToast;
use crate::simulation::biology::{BiosphereEra, BiosphereEvolutionState};
use crate::simulation::components::planetary::BiosphereState;
use crate::simulation::resources::{SimTime, TimeWarp};
use crate::simulation::scenarios::ClusterEvolutionState;
use crate::simulation::scenarios::cluster_evolution::stellar_main_sequence_lifespan_myr;
use crate::simulation::timeline::{CausalEventCategory, CausalEventGraph, TimelineBranchTree};

/// A neighboring star in the local galactic neighborhood (within ~30 pc).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NeighborStar {
    pub name: String,
    /// Distance from the active planetary system in parsecs (`pc`).
    pub distance_pc: f64,
    pub mass_solar: f64,
    pub age_myr: f64,
    pub ms_lifespan_myr: f64,
    pub has_gone_supernova: bool,
    pub supernova_epoch_yr: Option<f64>,
}

/// Global resource tracking the local stellar neighborhood, radiation exposure, and nearby supernovae.
#[derive(Resource, Debug, Clone, Serialize, Deserialize)]
pub struct StellarNeighborhoodState {
    pub neighbors: Vec<NeighborStar>,
    /// Ambient galactic cosmic-ray flux relative to modern Earth (`1.0` = Solar neighborhood).
    pub ambient_cosmic_ray_flux: f32,
    /// Acute ionizing radiation pulse from a recent nearby supernova (`0.0..=10.0`).
    pub active_supernova_radiation_pulse: f32,
    /// Fractional stratospheric ozone depletion on unshielded habitable worlds (`0.0..=0.95`).
    pub ozone_depletion_frac: f32,
    pub nearby_supernovae_count: u32,
    pub last_event_summary: String,
}

impl Default for StellarNeighborhoodState {
    fn default() -> Self {
        Self {
            neighbors: default_stellar_neighborhood(),
            ambient_cosmic_ray_flux: 1.0,
            active_supernova_radiation_pulse: 0.0,
            ozone_depletion_frac: 0.0,
            nearby_supernovae_count: 0,
            last_event_summary: "Quiet local bubble; nominal galactic cosmic-ray flux".to_string(),
        }
    }
}

/// Default 5-star local galactic neighborhood with realistic distances and massive-star progenitors.
#[must_use]
pub fn default_stellar_neighborhood() -> Vec<NeighborStar> {
    let specs = [
        ("Proxima-Class Red Dwarf", 1.3, 0.12, 4800.0),
        ("Cluster B2 Giant", 8.5, 11.5, 14.0),
        ("OB-Association Blue Supergiant", 14.2, 16.0, 9.2),
        ("Wolf-Rayet Progenitor", 19.5, 22.0, 6.0),
        ("Betelgeuse-Class Supergiant", 24.0, 14.0, 11.5),
    ];
    specs
        .into_iter()
        .map(|(name, dist, mass, age)| NeighborStar {
            name: name.to_string(),
            distance_pc: dist,
            mass_solar: mass,
            age_myr: age,
            ms_lifespan_myr: stellar_main_sequence_lifespan_myr(mass),
            has_gone_supernova: false,
            supernova_epoch_yr: None,
        })
        .collect()
}

/// Computes fractional stratospheric ozone depletion (`0.0..=0.95`) from a core-collapse
/// supernova at `distance_pc` parsecs (calibrated to Gehrels et al. 2003: ~50% at 8–10 pc).
#[must_use]
pub fn compute_supernova_ozone_depletion(distance_pc: f64) -> f32 {
    let d = distance_pc.max(1.0);
    // Inverse-square ionizing fluence scaled so 8 pc -> ~0.68, 12 pc -> ~0.38, 25 pc -> ~0.10.
    let fluence = (9.5 / d).powi(2);
    (fluence / (1.0 + fluence) * 0.95).clamp(0.0, 0.95) as f32
}

/// Advances the local stellar neighborhood by `dt_myr` million years, aging massive neighbors,
/// detonating end-of-life supernovae (`M >= 8 M_sun`), and decaying active radiation pulses.
pub fn step_stellar_neighborhood(
    state: &mut StellarNeighborhoodState,
    dt_myr: f64,
    epoch_yr: f64,
    cluster_density_factor: f32,
) -> Option<String> {
    if !dt_myr.is_finite() || dt_myr <= 0.0 {
        return None;
    }

    // Decay active supernova pulse and ozone depletion over ~0.15-0.4 Myr.
    let decay = (-dt_myr * 4.5).exp() as f32;
    state.active_supernova_radiation_pulse *= decay;
    state.ozone_depletion_frac *= (-dt_myr * 2.5).exp() as f32;

    let mut triggered_event: Option<String> = None;

    for star in &mut state.neighbors {
        if star.has_gone_supernova {
            continue;
        }
        star.age_myr += dt_myr;
        if star.mass_solar >= 8.0 && star.age_myr >= star.ms_lifespan_myr {
            star.has_gone_supernova = true;
            star.supernova_epoch_yr = Some(epoch_yr);
            let depletion = compute_supernova_ozone_depletion(star.distance_pc);
            let pulse = ((12.0 / star.distance_pc.max(1.0)).powi(2) * 2.5).clamp(0.2, 10.0) as f32;

            state.active_supernova_radiation_pulse =
                (state.active_supernova_radiation_pulse + pulse).min(10.0);
            state.ozone_depletion_frac = (state.ozone_depletion_frac + depletion).min(0.95);
            state.nearby_supernovae_count = state.nearby_supernovae_count.saturating_add(1);

            let msg = format!(
                "Nearby Supernova: {} ({:.1} M☉ at {:.1} pc) — {:.0}% ozone depletion!",
                star.name,
                star.mass_solar,
                star.distance_pc,
                depletion * 100.0
            );
            state.last_event_summary.clone_from(&msg);
            triggered_event = Some(msg);
        }
    }

    state.ambient_cosmic_ray_flux = (1.0
        + cluster_density_factor.clamp(0.0, 5.0) * 0.65
        + state.active_supernova_radiation_pulse * 1.4)
        .clamp(0.5, 20.0);

    triggered_event
}

/// Immediately triggers a nearby core-collapse supernova at `distance_pc` (for tests or events).
pub fn trigger_nearby_supernova(
    state: &mut StellarNeighborhoodState,
    distance_pc: f64,
    epoch_yr: f64,
) -> String {
    let d = distance_pc.max(1.0);
    let depletion = compute_supernova_ozone_depletion(d);
    let pulse = ((12.0 / d).powi(2) * 2.5).clamp(0.2, 10.0) as f32;
    state.active_supernova_radiation_pulse =
        (state.active_supernova_radiation_pulse + pulse).min(10.0);
    state.ozone_depletion_frac = (state.ozone_depletion_frac + depletion).min(0.95);
    state.ambient_cosmic_ray_flux = (1.0 + state.active_supernova_radiation_pulse * 1.4).min(20.0);
    state.nearby_supernovae_count = state.nearby_supernovae_count.saturating_add(1);
    let msg = format!(
        "Nearby Supernova at {d:.1} pc (T+{epoch_yr:.0} yr) — {:.0}% ozone depletion!",
        depletion * 100.0
    );
    state.last_event_summary.clone_from(&msg);
    msg
}

impl StellarNeighborhoodState {
    /// Concise summary line for the Simulation Metrics HUD panel.
    #[must_use]
    pub fn format_hud_summary(&self) -> String {
        format!(
            "Neighborhood: Cosmic Rays {:.1}× | Ozone Loss {:.0}% | Nearby SNe: {}",
            self.ambient_cosmic_ray_flux,
            self.ozone_depletion_frac * 100.0,
            self.nearby_supernovae_count,
        )
    }
}

/// ECS system stepping the local stellar neighborhood and applying supernova radiation / ozone
/// depletion stresses to planetary biospheres and habitability.
#[allow(
    clippy::too_many_arguments,
    reason = "Coordinates neighborhood radiation physics with cluster state, biospheres, timeline, and toasts"
)]
pub fn update_stellar_neighborhood_system(
    time_warp: Option<Res<TimeWarp>>,
    sim_time: Option<Res<SimTime>>,
    cluster: Option<Res<ClusterEvolutionState>>,
    mut neighborhood: ResMut<StellarNeighborhoodState>,
    mut biospheres: Query<(
        &crate::simulation::components::CelestialBody,
        &mut BiosphereState,
        Option<&mut BiosphereEvolutionState>,
    )>,
    mut causal: Option<ResMut<CausalEventGraph>>,
    timeline: Option<Res<TimelineBranchTree>>,
    mut toast: Option<ResMut<NotificationToast>>,
    scenario_state: Option<Res<super::ActiveScenarioState>>,
) {
    if scenario_state.as_deref().is_some_and(|s| {
        matches!(
            s.current_preset,
            super::ScenarioPreset::BigBangCosmology
                | super::ScenarioPreset::FirstGalaxies
                | super::ScenarioPreset::GalacticCollision
                | super::ScenarioPreset::GlobularClusterCoreCollapse
                | super::ScenarioPreset::DegenerateBlackHoleEra
        )
    }) {
        return;
    }
    if time_warp
        .as_ref()
        .is_some_and(|tw| tw.is_paused && !tw.step_once)
    {
        return;
    }
    let (dt_yr, epoch_yr) = sim_time
        .as_ref()
        .map_or((0.0, 0.0), |st| (st.current_dt_yr, st.elapsed_years));
    if !dt_yr.is_finite() || dt_yr <= 0.0 {
        return;
    }
    let dt_myr = dt_yr / 1_000_000.0;
    let cluster_density = cluster
        .as_deref()
        .map_or(0.0, |c| (c.bound_star_count as f32 / 12.0).clamp(0.0, 4.0));

    if let Some(msg) =
        step_stellar_neighborhood(&mut neighborhood, dt_myr, epoch_yr, cluster_density)
    {
        if let Some(ref mut t) = toast {
            t.message = format!("💥 {msg}");
            t.timer = 5.5;
        }
        if let Some(ref mut cg) = causal {
            let branch = timeline
                .as_deref()
                .map_or("Main", |tl| tl.active_branch.as_str());
            cg.record_event(
                epoch_yr,
                branch,
                CausalEventCategory::StellarNeighborhood,
                "Nearby Supernova Radiation Pulse".to_string(),
                msg,
                "Local Neighborhood".to_string(),
                None,
            );
        }
    }

    // Apply ozone-depletion & ionizing UV stress to living biospheres during active pulses.
    if neighborhood.ozone_depletion_frac > 0.15 && dt_myr > 0.0 {
        let uv_stress =
            (neighborhood.ozone_depletion_frac * (dt_myr as f32) * 1.8).clamp(0.0, 0.45);
        for (body, mut bio, opt_evo) in &mut biospheres {
            if bio.biomass_coverage_frac > 0.01 {
                bio.biomass_coverage_frac =
                    (bio.biomass_coverage_frac * (1.0 - uv_stress * 0.5)).max(0.005);
            }
            if let Some(mut evo) = opt_evo
                && evo.dominant_era != BiosphereEra::Abiotic
            {
                let biodiversity_before = evo.biodiversity_index;
                evo.ecosystem_health = (evo.ecosystem_health - uv_stress * 0.65).max(0.05);
                evo.biodiversity_index = (evo.biodiversity_index - uv_stress * 0.55).max(0.05);
                if neighborhood.ozone_depletion_frac >= 0.55
                    && evo.dominant_era != BiosphereEra::PostExtinctionRecovery
                {
                    evo.dominant_era = BiosphereEra::PostExtinctionRecovery;
                    evo.extinction_events_count = evo.extinction_events_count.saturating_add(1);
                    evo.recovery_timer_myr = 6.0;
                    crate::simulation::biology::apply_guild_extinction_shock(
                        &mut evo.guilds,
                        neighborhood.ozone_depletion_frac * 0.75,
                        "Supernova UV / Ozone Loss",
                    );
                    evo.last_extinction_severity = if biodiversity_before > 1e-6 {
                        ((biodiversity_before - evo.biodiversity_index) / biodiversity_before)
                            .clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    evo.last_extinction_cause = "Nearby Supernova UV / Ozone Depletion".to_string();
                    evo.last_transition_note = format!(
                        "Supernova UV Extinction: {:.0}% ozone layer stripped!",
                        neighborhood.ozone_depletion_frac * 100.0
                    );
                    if let Some(ref mut cg) = causal {
                        let branch = timeline
                            .as_deref()
                            .map_or("Main", |tl| tl.active_branch.as_str());
                        crate::simulation::biology::biosphere_evolution::record_biosphere_timeline_event(
                            cg,
                            epoch_yr,
                            branch,
                            &body.name,
                            &evo,
                            &evo.last_transition_note,
                            Some("Local Neighborhood"),
                        );
                    }
                }
            }
        }
    }
}
