//! Ecological Succession & Interacting Biosphere Guilds (Stage 2).
//!
//! Tracks four interacting functional guilds — `microbes`, `marine_producers`, `land_plants`,
//! and `consumers` — so climate shifts, ocean loss, flood-basalt volcanism, impact winters,
//! and supernova ozone depletion reshape *which* ecosystems persist and how they recolonize.

use serde::{Deserialize, Serialize};

use super::biosphere_evolution::{BiosphereEnvironmentInput, BiosphereEra};

/// Four interacting ecological guilds spanning trophic levels from extremophile microbes to fauna.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct EcologicalGuilds {
    /// Hardy chemotrophic / extremophile microbial base (`0.0..=1.0`).
    pub microbes: f32,
    /// Oxygenic marine phytoplankton, stromatolites, and reef producers (`0.0..=1.0`).
    pub marine_producers: f32,
    /// Continental vascular flora driving the NIR vegetation red-edge (`0.0..=1.0`).
    pub land_plants: f32,
    /// Complex multicellular heterotrophs / fauna dependent on primary producers & O₂ (`0.0..=1.0`).
    pub consumers: f32,
}

impl EcologicalGuilds {
    /// Seeds realistic initial guild abundances for a given [`BiosphereEra`].
    #[must_use]
    pub fn seed_for_era(era: BiosphereEra) -> Self {
        match era {
            BiosphereEra::Abiotic => Self::default(),
            BiosphereEra::ChemotrophicMicrobes => Self {
                microbes: 0.45,
                marine_producers: 0.04,
                land_plants: 0.0,
                consumers: 0.0,
            },
            BiosphereEra::PhotosyntheticOceans => Self {
                microbes: 0.55,
                marine_producers: 0.62,
                land_plants: 0.06,
                consumers: 0.04,
            },
            BiosphereEra::ComplexMulticellular => Self {
                microbes: 0.62,
                marine_producers: 0.78,
                land_plants: 0.72,
                consumers: 0.58,
            },
            BiosphereEra::PostExtinctionRecovery => Self {
                microbes: 0.52,
                marine_producers: 0.24,
                land_plants: 0.12,
                consumers: 0.06,
            },
        }
    }

    /// Composite biodiversity proxy derived from guild richness and trophic balance (`0.0..=1.0`).
    #[must_use]
    pub fn composite_diversity(&self) -> f32 {
        (self.microbes * 0.14
            + self.marine_producers * 0.28
            + self.land_plants * 0.30
            + self.consumers * 0.28)
            .clamp(0.0, 1.0)
    }

    /// Short ecological regime label reflecting which guilds currently dominate.
    #[must_use]
    pub fn dominant_regime_label(&self) -> &'static str {
        let total = self.microbes + self.marine_producers + self.land_plants + self.consumers;
        if total < 0.04 {
            "Sterile"
        } else if self.consumers >= 0.35 && self.land_plants >= 0.35 {
            "Complex Food Web"
        } else if self.land_plants >= 0.30 {
            "Forested Biosphere"
        } else if self.marine_producers >= 0.30 {
            "Marine Producer World"
        } else if self.microbes >= 0.20 {
            "Microbial Bloom"
        } else {
            "Marginal Refugia"
        }
    }

    /// Compact single-line breakdown for the Target Inspector HUD.
    #[must_use]
    pub fn format_compact(&self) -> String {
        format!(
            "Microbes {:.0}% | Marine {:.0}% | Flora {:.0}% | Fauna {:.0}% [{}]",
            self.microbes * 100.0,
            self.marine_producers * 100.0,
            self.land_plants * 100.0,
            self.consumers * 100.0,
            self.dominant_regime_label(),
        )
    }
}

/// Applies guild-differentiated shock during a mass extinction event.
///
/// Impact winters and UV/ozone shocks devastate `land_plants` and `consumers` while `microbes`
/// and deep `marine_producers` act as evolutionary refugia; flood-basalt volcanism and ocean loss
/// hit `marine_producers` and `consumers` hardest.
pub fn apply_guild_extinction_shock(guilds: &mut EcologicalGuilds, loss_frac: f32, cause: &str) {
    let lf = loss_frac.clamp(0.10, 0.95);
    let (m_mult, mar_mult, flora_mult, fauna_mult) = match cause {
        "Impact Winter" => (0.22, 0.72, 1.25, 1.45),
        "Flood-Basalt Volcanism" | "Ocean Loss" => (0.35, 1.30, 0.90, 1.35),
        "Supernova UV / Ozone Loss" => (0.18, 0.50, 1.35, 1.25),
        _ => (0.30, 0.85, 1.15, 1.30),
    };

    guilds.microbes = (guilds.microbes * (1.0 - (lf * m_mult).min(0.85))).max(0.08);
    guilds.marine_producers =
        (guilds.marine_producers * (1.0 - (lf * mar_mult).min(0.92))).max(0.0);
    guilds.land_plants = (guilds.land_plants * (1.0 - (lf * flora_mult).min(0.96))).max(0.0);
    guilds.consumers = (guilds.consumers * (1.0 - (lf * fauna_mult).min(0.98))).max(0.0);
}

/// Steps ecological succession across all 4 guilds over `dt_myr` million years.
///
/// Enforces sequential colonization (`microbes` -> `marine_producers` -> `land_plants` ->
/// `consumers`) and trophic caps so fauna cannot outstrip primary producer biomass.
pub fn step_ecological_succession(
    guilds: &mut EcologicalGuilds,
    env: &BiosphereEnvironmentInput,
    biogenic_o2_bar: f32,
    ozone_depletion_frac: f32,
    dt_myr: f32,
) {
    if !dt_myr.is_finite() || dt_myr <= 0.0 {
        return;
    }
    let dt = dt_myr.min(25.0);
    let relax_fast = (dt * 0.28).clamp(0.004, 0.45);
    let relax_med = (dt * 0.18).clamp(0.002, 0.32);
    let relax_slow = (dt * 0.12).clamp(0.001, 0.24);

    let uv_penalty = (ozone_depletion_frac.clamp(0.0, 0.95) * 0.75).clamp(0.0, 0.85);
    let impact_penalty = env.impact_shock.clamp(0.0, 1.0);
    let pollution_pen = (env.industrial_pollution_ppm / 3000.0).clamp(0.0, 0.65);

    // 1. Microbes: wide thermal tolerance (210-370 K), hydrothermal/sub-ice persistence.
    let micro_thermal =
        (1.0 - ((env.surface_temp_k - 285.0).abs() / 115.0).powf(1.8)).clamp(0.0, 1.0);
    let micro_water = (env.ocean_coverage_frac / 0.08).clamp(0.0, 1.0);
    let micro_target = (micro_thermal * 0.55 + micro_water * 0.45)
        * (0.75 + 0.25 * env.volcanic_activity.clamp(0.0, 1.2))
        * (1.0 - impact_penalty * 0.20);
    guilds.microbes += (micro_target.clamp(0.0, 1.0) - guilds.microbes) * relax_fast;

    // 2. Marine producers: need liquid ocean (>= 5% cover) and non-acidic volcanism.
    let marine_thermal =
        (1.0 - ((env.surface_temp_k - 288.0).abs() / 62.0).powf(1.6)).clamp(0.0, 1.0);
    let marine_ocean = ((env.ocean_coverage_frac - 0.04) / 0.30).clamp(0.0, 1.0);
    let marine_acid = if env.volcanic_activity > 1.35 {
        (1.0 - (env.volcanic_activity - 1.35) * 0.75).clamp(0.10, 1.0)
    } else {
        1.0
    };
    let marine_base = if guilds.microbes >= 0.12 { 1.0 } else { 0.15 };
    let marine_target = marine_thermal
        * marine_ocean
        * marine_acid
        * marine_base
        * (1.0 - uv_penalty * 0.25)
        * (1.0 - impact_penalty * 0.45)
        * (1.0 - pollution_pen * 0.40);
    guilds.marine_producers +=
        (marine_target.clamp(0.0, 1.0) - guilds.marine_producers) * relax_med;

    // 3. Land plants: require O2 >= 0.025 bar, temperate climate, exposed continents & ozone shield.
    let land_frac = (1.0 - env.ocean_coverage_frac).clamp(0.0, 1.0);
    let land_niche =
        (land_frac / 0.20).clamp(0.0, 1.0) * (env.ocean_coverage_frac / 0.15).clamp(0.0, 1.0);
    let flora_thermal =
        (1.0 - ((env.surface_temp_k - 288.0).abs() / 42.0).powf(1.6)).clamp(0.0, 1.0);
    let o2_gate = ((biogenic_o2_bar - 0.02) / 0.08).clamp(0.0, 1.0);
    let flora_seed = if guilds.marine_producers >= 0.18 || guilds.land_plants >= 0.05 {
        1.0
    } else {
        0.0
    };
    let flora_target = flora_thermal
        * land_niche
        * o2_gate
        * flora_seed
        * (1.0 - uv_penalty * 0.85)
        * (1.0 - impact_penalty * 0.75)
        * (1.0 - pollution_pen * 0.55);
    guilds.land_plants += (flora_target.clamp(0.0, 1.0) - guilds.land_plants) * relax_med;

    // 4. Consumers: trophic cap tied to primary producers (marine + land) and high O2 (>= 0.07 bar).
    let trophic_cap =
        (guilds.marine_producers * 0.55 + guilds.land_plants * 0.75).clamp(0.0, 1.0) * 0.92;
    let fauna_o2 = ((biogenic_o2_bar - 0.06) / 0.12).clamp(0.0, 1.0);
    let fauna_target = trophic_cap
        * fauna_o2
        * (1.0 - uv_penalty * 0.65)
        * (1.0 - impact_penalty * 0.85)
        * (1.0 - pollution_pen * 0.60);
    guilds.consumers += (fauna_target.clamp(0.0, trophic_cap) - guilds.consumers) * relax_slow;
    guilds.consumers = guilds.consumers.min(trophic_cap.max(0.0));
}
