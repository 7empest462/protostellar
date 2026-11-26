//! Granular elemental and molecular inventory (`ElementalComposition`) for celestial bodies.
//!
//! Tracks 12 physical species across three astrophysical reservoirs:
//! - Light & Atmospheric Gases: H2, He, N2, CH4, NH3, CO2
//! - Volatiles & Ices: H2O, Complex Organics
//! - Refractory Rocks & Metals: Silicates (MgSiO3/SiO2), Fe, Ni, Other Abundant Metals (Mg/Al/S/Ca/Ti)

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::celestial::{BodyType, CelestialBody, Composition, SimPosition, Temperature};
use crate::simulation::resources::DiskParameters;

/// Mass-conserving elemental and molecular composition of a celestial body (all fractions sum to 1.0).
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ElementalComposition {
    /// Molecular/atomic hydrogen (H2 / H).
    pub hydrogen: f64,
    /// Helium (He).
    pub helium: f64,
    /// Molecular nitrogen (N2).
    pub nitrogen: f64,
    /// Methane (CH4).
    pub methane: f64,
    /// Ammonia (NH3).
    pub ammonia: f64,
    /// Carbon dioxide (CO2).
    pub carbon_dioxide: f64,
    /// Water / water ice (H2O).
    pub water: f64,
    /// Complex carbonaceous organics / tholins.
    pub organics: f64,
    /// Silicate minerals (MgSiO3, SiO2, olivine, pyroxene).
    pub silicates: f64,
    /// Iron (Fe).
    pub iron: f64,
    /// Nickel (Ni).
    pub nickel: f64,
    /// Other abundant metals & metalloids (Mg, Al, S, Ca, Ti, trace heavy metals).
    pub other_metals: f64,
}

impl Default for ElementalComposition {
    fn default() -> Self {
        Self::terrestrial_earth_like()
    }
}

impl ElementalComposition {
    /// Primordial solar-nebula gas composition (73.5% H2, 24.9% He, ~1.6% heavy elements).
    pub fn solar_nebula() -> Self {
        Self {
            hydrogen: 0.7350,
            helium: 0.2490,
            nitrogen: 0.0010,
            methane: 0.0025,
            ammonia: 0.0010,
            carbon_dioxide: 0.0005,
            water: 0.0060,
            organics: 0.0005,
            silicates: 0.0030,
            iron: 0.0011,
            nickel: 0.0001,
            other_metals: 0.0003,
        }
        .normalized()
    }

    /// Earth-like differentiated rocky world (Fe/Ni core, silicate mantle, hydrosphere, N2/CO2 air).
    pub fn terrestrial_earth_like() -> Self {
        Self {
            hydrogen: 0.00001,
            helium: 0.0,
            nitrogen: 0.00075,
            methane: 0.00001,
            ammonia: 0.0,
            carbon_dioxide: 0.00023,
            water: 0.00250,
            organics: 0.00150,
            silicates: 0.65500,
            iron: 0.29500,
            nickel: 0.02000,
            other_metals: 0.02500,
        }
        .normalized()
    }

    /// Mercury-like iron-rich core-dominated inner rocky world.
    pub fn mercury_metal_rich() -> Self {
        Self {
            hydrogen: 0.0,
            helium: 0.0,
            nitrogen: 0.0,
            methane: 0.0,
            ammonia: 0.0,
            carbon_dioxide: 0.0,
            water: 0.0001,
            organics: 0.0019,
            silicates: 0.3480,
            iron: 0.5600,
            nickel: 0.0480,
            other_metals: 0.0420,
        }
        .normalized()
    }

    /// Jupiter/Saturn-like hydrogen-helium gas giant with heavy-element core and trace CH4/NH3/H2O.
    pub fn gas_giant_jupiter_saturn() -> Self {
        Self {
            hydrogen: 0.7380,
            helium: 0.2360,
            nitrogen: 0.0010,
            methane: 0.0040,
            ammonia: 0.0030,
            carbon_dioxide: 0.0005,
            water: 0.0085,
            organics: 0.0005,
            silicates: 0.0055,
            iron: 0.0022,
            nickel: 0.0003,
            other_metals: 0.0005,
        }
        .normalized()
    }

    /// Uranus/Neptune-like ice giant rich in H2O, NH3, CH4 mantle ices beneath an H2/He envelope.
    pub fn ice_giant_uranus_neptune() -> Self {
        Self {
            hydrogen: 0.1600,
            helium: 0.0450,
            nitrogen: 0.0050,
            methane: 0.0950,
            ammonia: 0.1150,
            carbon_dioxide: 0.0150,
            water: 0.4450,
            organics: 0.0150,
            silicates: 0.0750,
            iron: 0.0220,
            nickel: 0.0030,
            other_metals: 0.0050,
        }
        .normalized()
    }

    /// Titan-like icy moon with dense N2/CH4 atmosphere, tholin organics, and H2O/NH3 ice shell.
    pub fn titan_n2_ch4() -> Self {
        Self {
            hydrogen: 0.0002,
            helium: 0.0,
            nitrogen: 0.0260,
            methane: 0.0140,
            ammonia: 0.0280,
            carbon_dioxide: 0.0048,
            water: 0.4570,
            organics: 0.0600,
            silicates: 0.3400,
            iron: 0.0520,
            nickel: 0.0060,
            other_metals: 0.0120,
        }
        .normalized()
    }

    /// Europa/Enceladus-like ocean moon (silicate/Fe interior, H2O ice/ocean shell, trace CO2/NH3).
    pub fn icy_moon_europa_enceladus() -> Self {
        Self {
            hydrogen: 0.0,
            helium: 0.0,
            nitrogen: 0.0020,
            methane: 0.0050,
            ammonia: 0.0120,
            carbon_dioxide: 0.0110,
            water: 0.4900,
            organics: 0.0300,
            silicates: 0.3600,
            iron: 0.0680,
            nickel: 0.0080,
            other_metals: 0.0140,
        }
        .normalized()
    }

    /// Carbonaceous chondrite / outer asteroid composition.
    pub fn carbonaceous_chondrite() -> Self {
        Self {
            hydrogen: 0.0,
            helium: 0.0,
            nitrogen: 0.0020,
            methane: 0.0030,
            ammonia: 0.0050,
            carbon_dioxide: 0.0100,
            water: 0.1400,
            organics: 0.2400,
            silicates: 0.4950,
            iron: 0.0800,
            nickel: 0.0100,
            other_metals: 0.0150,
        }
        .normalized()
    }

    /// Supernova-enriched metal/silicate ejecta.
    pub fn supernova_ejecta() -> Self {
        Self {
            hydrogen: 0.1200,
            helium: 0.1800,
            nitrogen: 0.0100,
            methane: 0.0050,
            ammonia: 0.0050,
            carbon_dioxide: 0.0200,
            water: 0.0200,
            organics: 0.0400,
            silicates: 0.2400,
            iron: 0.2200,
            nickel: 0.0600,
            other_metals: 0.0800,
        }
        .normalized()
    }

    /// Total sum of all 12 mass fractions.
    #[inline]
    pub fn total_fraction(&self) -> f64 {
        self.hydrogen
            + self.helium
            + self.nitrogen
            + self.methane
            + self.ammonia
            + self.carbon_dioxide
            + self.water
            + self.organics
            + self.silicates
            + self.iron
            + self.nickel
            + self.other_metals
    }

    /// Combined mass fraction of light and atmospheric gases (H2, He, N2, CH4, NH3, CO2).
    #[inline]
    pub fn total_gas_fraction(&self) -> f64 {
        self.hydrogen
            + self.helium
            + self.nitrogen
            + self.methane
            + self.ammonia
            + self.carbon_dioxide
    }

    /// Combined mass fraction of metals (Fe, Ni, Mg/Al/S/Other).
    #[inline]
    pub fn total_metal_fraction(&self) -> f64 {
        self.iron + self.nickel + self.other_metals
    }

    /// Sanitizes non-finite/negative entries and normalizes all 12 fractions to sum to `1.0`.
    pub fn normalized(self) -> Self {
        let s = |v: f64| if v.is_finite() && v > 0.0 { v } else { 0.0 };
        let raw = Self {
            hydrogen: s(self.hydrogen),
            helium: s(self.helium),
            nitrogen: s(self.nitrogen),
            methane: s(self.methane),
            ammonia: s(self.ammonia),
            carbon_dioxide: s(self.carbon_dioxide),
            water: s(self.water),
            organics: s(self.organics),
            silicates: s(self.silicates),
            iron: s(self.iron),
            nickel: s(self.nickel),
            other_metals: s(self.other_metals),
        };
        let sum = raw.total_fraction();
        if sum > 1e-12 {
            let inv = 1.0 / sum;
            Self {
                hydrogen: raw.hydrogen * inv,
                helium: raw.helium * inv,
                nitrogen: raw.nitrogen * inv,
                methane: raw.methane * inv,
                ammonia: raw.ammonia * inv,
                carbon_dioxide: raw.carbon_dioxide * inv,
                water: raw.water * inv,
                organics: raw.organics * inv,
                silicates: raw.silicates * inv,
                iron: raw.iron * inv,
                nickel: raw.nickel * inv,
                other_metals: raw.other_metals * inv,
            }
        } else {
            Self::terrestrial_earth_like()
        }
    }

    /// Exact mass-weighted mixing of two `ElementalComposition` inventories.
    pub fn blend(a: &Self, mass_a: f64, b: &Self, mass_b: f64) -> Self {
        let w_a = if mass_a.is_finite() && mass_a > 0.0 {
            mass_a
        } else {
            0.0
        };
        let w_b = if mass_b.is_finite() && mass_b > 0.0 {
            mass_b
        } else {
            0.0
        };
        let total = w_a + w_b;
        if total <= 1e-18 {
            return a.normalized();
        }
        let na = a.normalized();
        let nb = b.normalized();
        let inv = 1.0 / total;
        Self {
            hydrogen: (na.hydrogen * w_a + nb.hydrogen * w_b) * inv,
            helium: (na.helium * w_a + nb.helium * w_b) * inv,
            nitrogen: (na.nitrogen * w_a + nb.nitrogen * w_b) * inv,
            methane: (na.methane * w_a + nb.methane * w_b) * inv,
            ammonia: (na.ammonia * w_a + nb.ammonia * w_b) * inv,
            carbon_dioxide: (na.carbon_dioxide * w_a + nb.carbon_dioxide * w_b) * inv,
            water: (na.water * w_a + nb.water * w_b) * inv,
            organics: (na.organics * w_a + nb.organics * w_b) * inv,
            silicates: (na.silicates * w_a + nb.silicates * w_b) * inv,
            iron: (na.iron * w_a + nb.iron * w_b) * inv,
            nickel: (na.nickel * w_a + nb.nickel * w_b) * inv,
            other_metals: (na.other_metals * w_a + nb.other_metals * w_b) * inv,
        }
        .normalized()
    }

    /// Projects this 12-species inventory back into the 5-bucket `Composition` used by shaders & density.
    pub fn to_bulk_composition(&self) -> Composition {
        let n = self.normalized();
        Composition {
            metal_frac: n.total_metal_fraction(),
            silicate_frac: n.silicates,
            ice_frac: n.water,
            organics_frac: n.organics,
            gas_frac: n.total_gas_fraction(),
        }
        .normalized()
    }

    /// Synthesizes a physically grounded 12-species inventory from a bulk 5-bucket `Composition`
    /// using protoplanetary condensation fronts (refractory, H2O snow line, CO2/NH3 & CH4/N2 ice lines).
    pub fn from_bulk_and_zone(
        comp: &Composition,
        temp_k: f64,
        r_au: f64,
        snow_line_au: f64,
        body_type: BodyType,
        body_name: &str,
    ) -> Self {
        let lower = body_name.to_ascii_lowercase();
        if lower.contains("titan") && !lower.contains("titania") {
            return Self::titan_n2_ch4();
        }
        if body_type.is_star_or_remnant() || body_type == BodyType::BrownDwarf {
            return Self::solar_nebula();
        }

        let norm = comp.normalized();
        let snow = snow_line_au.max(0.5);
        let r = r_au.max(0.01);

        // 1. Refractory metals: Fe/Ni enriched inside refractory zone, Mg/Al/S richer beyond snow line
        let (fe_w, ni_w, other_m_w) = if r < 0.65 {
            (0.86, 0.08, 0.06)
        } else if r < snow {
            (0.83, 0.07, 0.10)
        } else {
            (0.76, 0.09, 0.15)
        };
        let iron = norm.metal_frac * fe_w;
        let nickel = norm.metal_frac * ni_w;
        let other_metals = norm.metal_frac * other_m_w;

        // 2. Silicates & Organics
        let silicates = norm.silicate_frac;
        let organics = norm.organics_frac;

        // 3. Ice reservoir partitioned across H2O, NH3, CH4, CO2, N2 condensation fronts
        let (h2o_i, nh3_i, ch4_i, co2_i, n2_i) = if r < snow * 1.8 {
            (0.95, 0.01, 0.00, 0.04, 0.00)
        } else if r < snow * 4.5 {
            (0.76, 0.11, 0.04, 0.08, 0.01)
        } else {
            (0.62, 0.12, 0.15, 0.05, 0.06)
        };

        // 4. Gas reservoir partitioned by planetary mass regime & temperature
        let (h2_g, he_g, n2_g, ch4_g, nh3_g, co2_g) = if body_type == BodyType::GasGiant
            || norm.gas_frac >= 0.45
        {
            (0.752, 0.236, 0.001, 0.005, 0.004, 0.002)
        } else if body_type == BodyType::IceGiant || (norm.gas_frac >= 0.10 && r >= snow * 2.5) {
            (0.640, 0.180, 0.015, 0.090, 0.060, 0.015)
        } else if lower.contains("venus") || (temp_k > 420.0 && norm.gas_frac < 0.10) {
            (0.001, 0.001, 0.035, 0.001, 0.000, 0.962)
        } else if lower.contains("mars") {
            (0.000, 0.000, 0.030, 0.001, 0.000, 0.969)
        } else if temp_k < 175.0 && r > snow {
            (0.020, 0.005, 0.540, 0.265, 0.105, 0.065)
        } else {
            // Temperate secondary atmosphere (N2-dominated with CO2, trace CH4/H2)
            (0.015, 0.005, 0.720, 0.025, 0.005, 0.230)
        };

        Self {
            hydrogen: norm.gas_frac * h2_g,
            helium: norm.gas_frac * he_g,
            nitrogen: norm.gas_frac * n2_g + norm.ice_frac * n2_i,
            methane: norm.gas_frac * ch4_g + norm.ice_frac * ch4_i,
            ammonia: norm.gas_frac * nh3_g + norm.ice_frac * nh3_i,
            carbon_dioxide: norm.gas_frac * co2_g + norm.ice_frac * co2_i,
            water: norm.ice_frac * h2o_i,
            organics,
            silicates,
            iron,
            nickel,
            other_metals,
        }
        .normalized()
    }

    /// Preferentially strips lightest atmospheric gases first under Jeans / XUV photoevaporation:
    /// H2 (2 u) -> He (4 u) -> CH4 (16 u) -> NH3 (17 u) -> N2 (28 u) -> CO2 (44 u).
    /// Returns the actual solar mass stripped while conserving all heavier species.
    pub fn strip_preferential_gas(&mut self, old_mass_solar: f64, stripped_mass_solar: f64) -> f64 {
        if old_mass_solar <= 1e-15 || stripped_mass_solar <= 0.0 {
            return 0.0;
        }
        let n = self.normalized();
        let mut m_h2 = old_mass_solar * n.hydrogen;
        let mut m_he = old_mass_solar * n.helium;
        let mut m_ch4 = old_mass_solar * n.methane;
        let mut m_nh3 = old_mass_solar * n.ammonia;
        let mut m_n2 = old_mass_solar * n.nitrogen;
        let mut m_co2 = old_mass_solar * n.carbon_dioxide;
        let m_h2o = old_mass_solar * n.water;
        let m_org = old_mass_solar * n.organics;
        let m_sil = old_mass_solar * n.silicates;
        let m_fe = old_mass_solar * n.iron;
        let m_ni = old_mass_solar * n.nickel;
        let m_om = old_mass_solar * n.other_metals;

        let mut remaining = stripped_mass_solar;
        let mut take = |pool: &mut f64| {
            let lost = remaining.min(*pool);
            *pool = (*pool - lost).max(0.0);
            remaining -= lost;
        };
        // Strip strictly lightest -> heaviest molecular weight
        take(&mut m_h2);
        take(&mut m_he);
        take(&mut m_ch4);
        take(&mut m_nh3);
        take(&mut m_n2);
        take(&mut m_co2);

        let actual_lost = (stripped_mass_solar - remaining).max(0.0);
        let new_total = (m_h2
            + m_he
            + m_n2
            + m_ch4
            + m_nh3
            + m_co2
            + m_h2o
            + m_org
            + m_sil
            + m_fe
            + m_ni
            + m_om)
            .max(1e-15);
        let inv = 1.0 / new_total;
        *self = Self {
            hydrogen: m_h2 * inv,
            helium: m_he * inv,
            nitrogen: m_n2 * inv,
            methane: m_ch4 * inv,
            ammonia: m_nh3 * inv,
            carbon_dioxide: m_co2 * inv,
            water: m_h2o * inv,
            organics: m_org * inv,
            silicates: m_sil * inv,
            iron: m_fe * inv,
            nickel: m_ni * inv,
            other_metals: m_om * inv,
        }
        .normalized();
        actual_lost
    }

    /// Sublimates water ice (H2O) by exact mass conservation and renormalizes remaining species.
    pub fn strip_water_sublimation(
        &mut self,
        old_mass_solar: f64,
        sublimated_mass_solar: f64,
    ) -> f64 {
        if old_mass_solar <= 1e-15 || sublimated_mass_solar <= 0.0 {
            return 0.0;
        }
        let n = self.normalized();
        let m_h2o_old = old_mass_solar * n.water;
        let lost = sublimated_mass_solar.min(m_h2o_old);
        let m_h2o = (m_h2o_old - lost).max(0.0);
        let new_total = (old_mass_solar - lost).max(1e-15);
        let scale = old_mass_solar / new_total;
        *self = Self {
            hydrogen: n.hydrogen * scale,
            helium: n.helium * scale,
            nitrogen: n.nitrogen * scale,
            methane: n.methane * scale,
            ammonia: n.ammonia * scale,
            carbon_dioxide: n.carbon_dioxide * scale,
            water: m_h2o / new_total,
            organics: n.organics * scale,
            silicates: n.silicates * scale,
            iron: n.iron * scale,
            nickel: n.nickel * scale,
            other_metals: n.other_metals * scale,
        }
        .normalized();
        lost
    }

    /// Returns all 12 species as `(chemical_formula, display_name, mass_fraction)`.
    pub fn species_entries(&self) -> [(&'static str, &'static str, f64); 12] {
        let n = self.normalized();
        [
            ("H2", "Hydrogen", n.hydrogen),
            ("He", "Helium", n.helium),
            ("N2", "Nitrogen", n.nitrogen),
            ("CH4", "Methane", n.methane),
            ("NH3", "Ammonia", n.ammonia),
            ("CO2", "Carbon Dioxide", n.carbon_dioxide),
            ("H2O", "Water / Ice", n.water),
            ("Org", "Organics", n.organics),
            ("SiO", "Silicates", n.silicates),
            ("Fe", "Iron", n.iron),
            ("Ni", "Nickel", n.nickel),
            ("M+", "Other Metals (Mg/Al/S)", n.other_metals),
        ]
    }
}

/// Automatically attaches a zone-calibrated `ElementalComposition` to any body spawned
/// without one (covering all scenarios, procedural nucleation, builder spawns, and old saves).
#[allow(
    clippy::type_complexity,
    reason = "Matches Bevy ECS query for bodies missing ElementalComposition"
)]
pub fn sync_missing_elemental_compositions(
    mut commands: Commands,
    disk_params: Res<DiskParameters>,
    query: Query<
        (
            Entity,
            &CelestialBody,
            &Composition,
            &SimPosition,
            &Temperature,
        ),
        Without<ElementalComposition>,
    >,
) {
    let snow_line = disk_params.snow_line_au.max(0.5);
    for (entity, body, comp, pos, temp) in query.iter() {
        let r_au = pos.0.length().max(0.01);
        let elem = ElementalComposition::from_bulk_and_zone(
            comp,
            temp.0,
            r_au,
            snow_line,
            body.body_type,
            &body.name,
        );
        commands.entity(entity).insert(elem);
    }
}
