//! Formatting helpers for celestial body telemetry readouts and HUD inspector metrics.

use std::fmt::Write;

use bevy::math::DVec3;

use crate::simulation::atmosphere_escape::{AtmosphericEscapeRegime, AtmosphericEscapeState};
use crate::simulation::components::*;
use crate::simulation::disk::BeltZone;
use crate::simulation::kozai_lidov::types::KozaiLidovState;
use crate::simulation::neutron_stars::types::{MagnetarCrustStress, PulsarGlitchState};
use crate::simulation::oort::types::OortComet;
use crate::simulation::relativity::types::RelativisticState;
use crate::simulation::resources::*;
use crate::simulation::tides::TidalState;
use crate::utils::constants::*;

pub(crate) struct DisplayUppercase<'a>(pub(crate) &'a str);

impl std::fmt::Display for DisplayUppercase<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for ch in self.0.chars() {
            for up in ch.to_uppercase() {
                std::fmt::Write::write_char(f, up)?;
            }
        }
        Ok(())
    }
}

pub fn format_body_inspector_type(body_type: BodyType, mass_solar: f64) -> &'static str {
    match body_type {
        BodyType::Protostar => "Protostar (Young Stellar Object)",
        BodyType::TTauriStar => "T Tauri Star (Pre-Main Sequence)",
        BodyType::HerbigAeBeStar => "Herbig Ae/Be Star (Pre-Main Sequence)",
        BodyType::MainSequenceStar => "Main Sequence Star",
        BodyType::BrownDwarf => "Brown Dwarf (Sub-Stellar L/T/Y)",
        BodyType::RedDwarf => "Red Dwarf Star (M-Type)",
        BodyType::OrangeDwarf => "Orange Dwarf Star (K-Type Habitable)",
        BodyType::YellowDwarf => "Yellow Dwarf Star (G2V Solar)",
        BodyType::YellowWhiteDwarf => "Yellow-White Dwarf Star (F-Type)",
        BodyType::WhiteMainSequence => "White Main-Sequence Star (A-Type Sirius)",
        BodyType::BlueMainSequence => "Blue Main-Sequence Star (B-Type)",
        BodyType::BlueGiant => "Blue Giant Star (B-Type Evolved)",
        BodyType::BlueSupergiant => "Blue Supergiant Star (O-Type Rigel)",
        BodyType::RedGiant => "Red Giant Star (RGB Branch)",
        BodyType::RedSupergiant => "Red Supergiant Star (Betelgeuse)",
        BodyType::YellowHypergiant => "Yellow Hypergiant (Pulsating Rho Cas)",
        BodyType::Hypergiant => "Luminous Hypergiant (Ia-0)",
        BodyType::CarbonStar => "Carbon Star (AGB Dredged Soot)",
        BodyType::LuminousBlueVariable => "Luminous Blue Variable (LBV Eta Car)",
        BodyType::WolfRayet => "Wolf-Rayet Star (Stripped Core)",
        BodyType::PopulationIIIStar => "Population III Primordial Hypergiant",
        BodyType::BlueStraggler => "Blue Straggler (Rejuvenated Merger)",
        BodyType::WhiteDwarf => "White Dwarf Remnant (Degenerate C-O)",
        BodyType::BlackDwarf => "Black Dwarf (Cooled Degenerate Diamond)",
        BodyType::NeutronStar => "Neutron Star Remnant",
        BodyType::Pulsar => "Relativistic Pulsar Remnant",
        BodyType::Magnetar => {
            if mass_solar >= 1.80 {
                "Quark Magnetar (Strange Quark Matter / 10¹⁵ G)"
            } else {
                "Magnetar Remnant (10¹⁵ Gauss)"
            }
        }
        BodyType::QuarkStar => "Quark Star (Strange Quark Matter)",
        BodyType::DarkStar => "Dark Star (WIMP Dark Matter Powered)",
        BodyType::BosonStar => "Boson Star (Gravitational Soliton)",
        BodyType::IronStar => "Iron Star (Cold-Fusion Fe-56 Degenerate)",
        BodyType::ThorneZytkow => "Thorne-Żytkow Object (NS Core Supergiant)",
        BodyType::BlackHole => {
            if mass_solar >= 100_000.0 {
                "Supermassive Black Hole"
            } else if mass_solar >= 100.0 {
                "Intermediate-Mass Black Hole"
            } else {
                "Stellar-Mass Black Hole"
            }
        }
        BodyType::QuasiStar => "Quasi-Star / Black Hole Star (JWST Little Red Dot)",
        BodyType::GasGiant => "Gas Giant Planet",
        BodyType::IceGiant => "Ice Giant Planet",
        BodyType::SuperEarth => "Super-Earth Planet",
        BodyType::TerrestrialPlanet => "Terrestrial Planet",
        BodyType::Protoplanet => "Protoplanetary Embryo",
        BodyType::Planetesimal => "Planetesimal",
        BodyType::Asteroid => "Asteroid",
        BodyType::Comet => "Comet",
        BodyType::DustGrain => "Dust Grain",
        BodyType::DebrisRing => "Debris Ring",
        BodyType::Moon => "Natural Moon / Satellite",
    }
}

/// Formats a physical radius in AU into human-readable metric units (km or m).
/// For objects >= 50 meters, formats in kilometers (e.g. "6371 km", "15.0 km", "0.15 km").
/// For small objects < 50 meters (probes, rovers, small debris), formats in meters (e.g. "1.50 m", "15.0 m").
pub fn format_body_radius_display(rad_au: f64) -> String {
    let radius_km = rad_au * AU_TO_KM;
    if radius_km >= 100.0 {
        format!("{radius_km:.0} km")
    } else if radius_km >= 10.0 {
        format!("{radius_km:.1} km")
    } else if radius_km >= 0.05 {
        format!("{radius_km:.2} km")
    } else {
        let radius_m = radius_km * 1000.0;
        if radius_m >= 10.0 {
            format!("{radius_m:.1} m")
        } else {
            format!("{radius_m:.2} m")
        }
    }
}

pub fn format_stellar_extra_telemetry(
    opt_ignition: Option<&IgnitionState>,
    opt_evo: Option<&StellarEvolutionState>,
    rad: &Radius,
    temp: &Temperature,
    config: &SimulationConfig,
) -> String {
    let Some(ignition) = opt_ignition else {
        return String::new();
    };

    let core_temp_mk = ignition.core_temperature / 1.0e6;
    let fusion_pct = ignition.fusion_fraction * 100.0;
    let evo_str = if let Some(evo) = opt_evo {
        match evo.phase {
            StellarEvolutionPhase::ProtostarContraction => {
                format!(
                    "Hayashi Track Contraction (Fuel: {:.0}% H)",
                    evo.hydrogen_core_fraction * 100.0
                )
            }
            StellarEvolutionPhase::MainSequence => {
                format!(
                    "Stable Main Sequence (Core Fuel: {:.1}% H)",
                    evo.hydrogen_core_fraction * 100.0
                )
            }
            StellarEvolutionPhase::RedGiantBranch => {
                format!(
                    "RED GIANT BRANCH (R: {:.2} AU | L: {:.0} L☉ | Engulfing Inner Planets)",
                    rad.0,
                    (rad.0 / SOLAR_RADIUS_AU).powi(2) * (temp.0 / 5778.0).powi(4)
                )
            }
            StellarEvolutionPhase::RedSupergiantBranch => {
                format!(
                    "RED SUPERGIANT BRANCH (R: {:.2} AU | Massive Core Burning)",
                    rad.0
                )
            }
            StellarEvolutionPhase::SupernovaExplosion => {
                format!(
                    "💥 SUPERNOVA CORE-COLLAPSE (Blast: {:.1} AU @ 15,000 km/s)",
                    evo.nebula_expansion_radius_au
                )
            }
            StellarEvolutionPhase::HeliumFlashAgb => {
                format!(
                    "AGB SUPERGIANT (Core He Fuel: {:.1}% | R: {:.2} AU)",
                    evo.helium_core_fraction * 100.0,
                    rad.0
                )
            }
            StellarEvolutionPhase::PlanetaryNebulaEjection => {
                format!(
                    "PLANETARY NEBULA EJECTION (Shell: {:.1} AU | Shedding Envelope Mass)",
                    evo.nebula_expansion_radius_au
                )
            }
            StellarEvolutionPhase::WhiteDwarf => {
                format!(
                    "DEGENERATE WHITE DWARF REMNANT (Earth-Sized Core | T: {:.0} K | B: 10^6 G)",
                    temp.0
                )
            }
            StellarEvolutionPhase::NeutronStarPulsar => {
                "⚡ NEUTRON STAR / PULSAR REMNANT (B: 10^12 G | Synchrotron Lighthouse Jets)"
                    .to_string()
            }
            StellarEvolutionPhase::MagnetarRemnant => {
                "🧲 MAGNETAR REMNANT (B: 10^15 G | Extreme Magnetic Reconnection Arcs)".to_string()
            }
            StellarEvolutionPhase::BlackHoleRemnant => {
                if rad.0 > 0.01 {
                    "🕳️ SUPERMASSIVE BLACK HOLE (Event Horizon & Relativistic Accretion Disk)"
                        .to_string()
                } else {
                    "🕳️ STELLAR-MASS BLACK HOLE (Event Horizon & Relativistic Accretion Disk)"
                        .to_string()
                }
            }
        }
    } else {
        "Active Hydrogen Fusion".to_string()
    };

    if opt_evo.is_some_and(|e| e.phase.is_remnant()) {
        return format!("\nStellar State: {evo_str}");
    }

    let status = if ignition.is_ignited {
        format!(
            "{}\nSolar Wind Shockwave: {:.2} AU | Gas Dispersal: {:.0}%",
            evo_str,
            ignition.shockwave_radius,
            (1.0 - config.gas_density_scale) * 100.0
        )
    } else {
        format!(
            "Kelvin-Helmholtz Core Heating (Progress: {fusion_pct:.1}%)\nIgnition Threshold: 10.0 MK [Press 'I' or Click Button Below to Ignite]"
        )
    };

    format!(
        "\nStellar Core Temp: {core_temp_mk:.2} MK | Fusion: {fusion_pct:.1}%\nStellar State: {status}"
    )
}

/// Returns true when a planet retains a thick gas envelope (`gas_frac > 0.12`)
/// atop a massive refractory rock/metal interior (`>= 60%`), producing deep core-envelope
/// thermal outgassing and silicate/alkali upwelling clouds rather than vacuum umbrella plumes.
pub fn has_deep_core_envelope_outgassing(comp: &Composition, body_type: BodyType) -> bool {
    if body_type.is_star_or_remnant() {
        return false;
    }
    let norm = comp.normalized();
    let refractory_frac = norm.silicate_frac + norm.organics_frac + norm.metal_frac;
    norm.gas_frac > 0.12 && refractory_frac >= 0.60
}

/// Formats telemetry describing deep core-envelope thermal outgassing for rocky-core gas giants.
pub fn format_core_envelope_outgassing_telemetry(
    comp: &Composition,
    body_type: BodyType,
    temp_k: f64,
) -> String {
    if !has_deep_core_envelope_outgassing(comp, body_type) {
        return String::new();
    }
    let norm = comp.normalized();
    let refractory_pct = (norm.silicate_frac + norm.organics_frac + norm.metal_frac) * 100.0;
    let regime = if temp_k >= 800.0 {
        "Hot Silicate-Alkali Upwelling Clouds (Convective Envelope)"
    } else {
        "Deep Mantle Outgassing into Primary Envelope (Suppressed Plumes)"
    };
    format!("\n▸ Core-Envelope Volcanism: {regime} ({refractory_pct:.0}% Refractory Interior)")
}

pub fn format_geology_and_volatiles_telemetry(
    opt_diff: Option<&InternalDifferentiation>,
    opt_vol: Option<&VolatileInventory>,
    opt_rings: Option<&PlanetaryRingSystem>,
) -> String {
    let mut out = String::new();

    if let Some(diff) = opt_diff {
        out.push_str("\n━━━ ⟪ GEODYNAMICS & CORE ⟫ ━━━");
        if diff.is_differentiated {
            let core_km = diff.core_radius_au * AU_TO_KM;
            let mantle_km = (diff.mantle_radius_au - diff.core_radius_au).max(0.0) * AU_TO_KM;
            let crust_km = diff.crust_thickness_au * AU_TO_KM;
            let _ = write!(
                out,
                "\n▸ Structure: Differentiated (Core: {:.0} km | Mantle: {:.0} km | Crust: {:.0} km)\n▸ Dynamo: {:.2} G | Core Temp: {:.0} K",
                core_km, mantle_km, crust_km, diff.magnetic_field_gauss, diff.core_temp_k
            );
            if diff.has_theia_llsvp {
                let _ = write!(
                    out,
                    "\n▸ Mantle Blobs (LLSVPs): +{:.1}% denser (Theia basal mantle remnants)",
                    diff.llsvp_density_contrast * 100.0
                );
            }
        } else {
            out.push_str("\n▸ Structure: Undifferentiated Chondritic Mixture");
        }
    }

    if let Some(vol) = opt_vol {
        out.push_str("\n━━━ ⟪ HYDROSPHERE & VOLATILES ⟫ ━━━");
        let bathymetry_state = if vol.ocean_coverage_frac >= 0.85 {
            "Waterworld / Abyssal Submersion"
        } else if vol.ocean_coverage_frac >= 0.60 {
            "Earth Baseline (Continents & Shelves)"
        } else if vol.ocean_coverage_frac >= 0.20 {
            "Receded (Shelves & Ridges Exposed)"
        } else if vol.ocean_coverage_frac > 0.01 {
            "Endorheic Basins & Trench Remnants"
        } else {
            "Desiccated (Dried Basins & Salt Pans)"
        };
        let displayed_water_m_earth =
            if vol.ocean_coverage_frac >= 0.005 || vol.delivered_water_m_earth > 1e-5 {
                vol.delivered_water_m_earth
                    .max(f64::from(vol.ocean_coverage_frac) * 0.0005)
                    .max(0.0001)
            } else {
                vol.delivered_water_m_earth
            };
        let _ = write!(
            out,
            "\n▸ Hydrosphere: {:.4} M_earth H₂O | Sea Level: {:.0}% ({})\n▸ Atmospheric Pressure: {:.2} bar | Icy Bombardment Impacts: {}",
            displayed_water_m_earth,
            vol.ocean_coverage_frac * 100.0,
            bathymetry_state,
            vol.atmospheric_pressure_bar,
            vol.cometary_impact_count
        );
        if vol.delivered_water_m_earth > 1e-5 && vol.ocean_coverage_frac < 0.01 {
            out.push_str("\n▸ [Supercritical Steam Outgassing — Condenses < 647 K]");
        }
    }

    if let Some(ring) = opt_rings {
        let inner_km = f64::from(ring.inner_radius_au) * AU_TO_KM;
        let outer_km = f64::from(ring.outer_radius_au) * AU_TO_KM;
        let _ = write!(
            out,
            "\n▸ Ring System: Active (Span: {:.0} - {:.0} km | Opacity: {:.0}% | {:.0}% Ice)",
            inner_km,
            outer_km,
            ring.optical_depth * 100.0,
            ring.ice_fraction * 100.0
        );
    }

    out
}

pub fn format_atmospheric_escape_telemetry(
    opt_escape: Option<&AtmosphericEscapeState>,
    opt_tail: Option<&AtmosphericEscapeTail>,
) -> String {
    let mut out = String::new();
    if let Some(esc) = opt_escape {
        if esc.total_loss_rate_m_earth_per_myr > 0.0001
            || esc.escape_regime != AtmosphericEscapeRegime::None
        {
            let tail_str = opt_tail.map_or(String::new(), |t| {
                if t.is_active && t.tail_length_au > 0.01 {
                    format!(" | Tail: {:.2} AU", t.tail_length_au)
                } else {
                    String::new()
                }
            });
            let _ = write!(
                out,
                "\n▸ Atmosphere: {} ({:.2} M_earth/Myr{}) | Shielding: {:.0}%",
                esc.escape_regime.label(),
                esc.total_loss_rate_m_earth_per_myr,
                tail_str,
                esc.magnetic_shielding_factor * 100.0,
            );
        }
    } else if let Some(tail) = opt_tail
        && tail.is_active
        && tail.tail_length_au > 0.01
    {
        let _ = write!(
            out,
            "\n▸ Photoevaporation: Active (Loss: {:.2} M_earth/Myr | Tail: {:.2} AU)",
            tail.loss_rate_m_earth_per_myr, tail.tail_length_au
        );
    }
    out
}

pub fn format_climate_biosphere_telemetry(
    opt_climate: Option<&PlanetaryClimate>,
    opt_bio: Option<&BiosphereState>,
    opt_tide: Option<&TidalState>,
) -> String {
    let mut out = String::new();

    if opt_climate.is_some() || opt_bio.is_some() || opt_tide.is_some() {
        out.push_str("\n━━━ ⟪ CLIMATE & BIOSPHERE ⟫ ━━━");
    }

    if let Some(climate) = opt_climate {
        let regime_name = match climate.climate_regime {
            ClimateRegime::SnowballIceAge => "Frozen Snowball (Ice Age)",
            ClimateRegime::TemperateHabitable => "Temperate Habitable",
            ClimateRegime::RunawayVenusian => "Runaway Greenhouse (Venusian)",
            ClimateRegime::GasGiantEnvelope => "Gas Giant Envelope",
            ClimateRegime::AirlessVacuum => "Airless Vacuum",
        };
        let ice_cap_str = if climate.polar_ice_cap_latitude_deg < 89.0 {
            format!(" | Ice Cap: {:.0}° lat", climate.polar_ice_cap_latitude_deg)
        } else {
            String::new()
        };
        let _ = write!(
            out,
            "\n▸ Climate: {} (T: {} | Albedo: {:.2}{})",
            regime_name,
            super::settings_panel::format_display_temperature(f64::from(
                climate.surface_temperature_k
            )),
            climate.albedo,
            ice_cap_str
        );
    }

    if let Some(bio) = opt_bio {
        let status = if bio.biomass_coverage_frac >= 0.50 {
            "Thriving Eden"
        } else if bio.biomass_coverage_frac >= 0.05 {
            "Colonizing Biosphere"
        } else if bio.hydrothermal_biomass >= 0.05 {
            "Subsurface Hydrothermal"
        } else if bio.subsurface_ocean_habitability >= 0.35 {
            "Subsurface Ocean Prime"
        } else if bio.habitability_score >= 0.40 {
            "Pre-Biotic Prime"
        } else {
            "Sterile / Hostile"
        };
        let _ = write!(
            out,
            "\n▸ Biosphere: {} (Biomass: {:.0}% | O2: {:.1}% | Habitability: {:.0}%)",
            status,
            bio.biomass_coverage_frac * 100.0,
            bio.oxygen_fraction * 100.0,
            bio.habitability_score * 100.0
        );
        if bio.subsurface_ocean_habitability >= 0.10 || bio.hydrothermal_biomass >= 0.01 {
            let _ = write!(
                out,
                "\n▸ Subsurface Ocean: Liquid Hydrothermal Mantle (Habitability: {:.0}% | Vent Biomass: {:.0}%)",
                bio.subsurface_ocean_habitability * 100.0,
                bio.hydrothermal_biomass * 100.0
            );
        }
        if bio.biomass_coverage_frac >= 0.02 || bio.surface_samples_collected > 0 {
            let biolum_str = if bio.bioluminescence_intensity > 0.02 {
                format!(
                    " | Bioluminescence: {:.0}%",
                    bio.bioluminescence_intensity * 100.0
                )
            } else {
                String::new()
            };
            let samples_str = if bio.surface_samples_collected > 0 {
                format!(" | Samples Assayed: {}", bio.surface_samples_collected)
            } else {
                String::new()
            };
            let _ = write!(
                out,
                "\n▸ Ecosphere: {}{}{}",
                bio.flora_pigment.label(),
                biolum_str,
                samples_str
            );
        }
    }

    if let Some(tide) = opt_tide {
        let lock_label = if tide.is_tidally_locked {
            if (tide.resonance_ratio - 1.0).abs() < 0.05 {
                "Synchronous (1:1)".to_string()
            } else {
                format!("Resonant ({:.1}:1)", tide.resonance_ratio)
            }
        } else {
            format!("Locking ({:.0}%)", tide.locking_progress * 100.0)
        };
        let flux_mw = tide.tidal_heating_flux_w_m2 * 1000.0;
        let _ = write!(
            out,
            "\n▸ Tidal State: {} (Flux: {:.1} mW/m² | de/dt: {:.2e}/Myr)",
            lock_label, flux_mw, tide.circularization_rate_per_myr
        );
    }

    out
}

pub fn format_relativistic_telemetry(opt_rel: Option<&RelativisticState>) -> String {
    let mut out = String::new();

    if let Some(rel) = opt_rel
        && (rel.precession_rate_arcsec_century > 0.01 || rel.gw_luminosity_watts > 1.0)
    {
        out.push_str("\n━━━ ⟪ GENERAL RELATIVITY & FIELDS ⟫ ━━━");
        let advance_deg = rel.precession_advance_per_orbit_rad.to_degrees();
        let prec_str = if advance_deg >= 0.01 {
            format!("+{advance_deg:.2}°/orb")
        } else {
            format!("+{:.1}″/cy", rel.precession_rate_arcsec_century)
        };
        let status = if rel.is_coalescing {
            "COALESCING"
        } else {
            "Stable"
        };
        let _ = write!(
            out,
            "\n▸ 1PN Precession: {} (+{:.3}° total) | Status: {}",
            prec_str,
            rel.accumulated_precession_rad.to_degrees(),
            status
        );
        if rel.total_redshift_z > 1e-7 || rel.beta_v_over_c > 0.001 {
            let _ = write!(
                out,
                "\n▸ Relativity: z = {:.4e} | β = {:.2}% c",
                rel.total_redshift_z,
                rel.beta_v_over_c * 100.0
            );
        }
        if rel.gw_luminosity_watts > 10.0 {
            let _ = write!(
                out,
                "\n▸ Gravitational Waves: {:.2e} W (f_GW: {:.2e} Hz | h: {:.1e}) | Inspiral: {:.2e} yr",
                rel.gw_luminosity_watts,
                rel.gw_frequency_hz,
                rel.gw_strain,
                rel.inspiral_timescale_yr
            );
        }
    }

    out
}

#[allow(
    clippy::too_many_arguments,
    reason = "Formatted telemetry display incorporates all astrophysical state components into a cohesive readout"
)]
pub fn format_body_environment_telemetry(
    opt_diff: Option<&InternalDifferentiation>,
    opt_vol: Option<&VolatileInventory>,
    opt_rings: Option<&PlanetaryRingSystem>,
    opt_tail: Option<&AtmosphericEscapeTail>,
    opt_climate: Option<&PlanetaryClimate>,
    opt_bio: Option<&BiosphereState>,
    opt_ignition: Option<&IgnitionState>,
    opt_evo: Option<&StellarEvolutionState>,
    opt_tide: Option<&TidalState>,
    opt_rel: Option<&RelativisticState>,
    opt_escape: Option<&AtmosphericEscapeState>,
    opt_kozai: Option<&KozaiLidovState>,
    rad: &Radius,
    temp: &Temperature,
    comp: &Composition,
    body_type: BodyType,
    config: &SimulationConfig,
) -> String {
    let mut out = String::new();
    out.push_str(&format_geology_and_volatiles_telemetry(
        opt_diff, opt_vol, opt_rings,
    ));
    out.push_str(&format_core_envelope_outgassing_telemetry(
        comp, body_type, temp.0,
    ));
    out.push_str(&format_climate_biosphere_telemetry(
        opt_climate,
        opt_bio,
        opt_tide,
    ));
    out.push_str(&format_relativistic_telemetry(opt_rel));
    out.push_str(&format_atmospheric_escape_telemetry(opt_escape, opt_tail));
    out.push_str(&crate::game::ui::inspector_panel::format_kozai_lidov_telemetry(opt_kozai));
    out.push_str(&format_stellar_extra_telemetry(
        opt_ignition,
        opt_evo,
        rad,
        temp,
        config,
    ));
    out
}

pub fn format_composition_line(
    comp: &Composition,
    opt_vol: Option<&VolatileInventory>,
    opt_climate: Option<&PlanetaryClimate>,
    temp_k: f64,
    is_star: bool,
) -> String {
    let norm = comp.normalized();
    let rock_pct = ((norm.silicate_frac + norm.organics_frac) * 100.0).round();
    let ice_pct = (norm.ice_frac * 100.0).round();
    let metal_pct = (norm.metal_frac * 100.0).round();
    let gas_pct = (100.0f64 - rock_pct - ice_pct - metal_pct).max(0.0);
    let water_ice_str = crate::game::ui::inspector_panel::format_composition_water_ice(
        comp,
        opt_vol,
        opt_climate,
        temp_k,
        is_star,
    );
    format!("{rock_pct:.0}% Rock | {water_ice_str} | {metal_pct:.0}% Metal | {gas_pct:.0}% Gas")
}

pub fn format_mass_string(mass_val: f64) -> String {
    let m_earth = mass_val / EARTH_MASS_SOLAR;
    if mass_val >= 10_000.0 {
        format!("{mass_val:.0} M☉ (Supermassive Seed)")
    } else if mass_val >= 0.01 {
        format!(
            "{mass_val:.3} M_sun ({:.1} M_J)",
            mass_val / JUPITER_MASS_SOLAR
        )
    } else if m_earth >= 0.01 {
        format!("{m_earth:.2} M_earth ({mass_val:.4} M_sun)")
    } else if m_earth >= 1e-4 {
        format!("{m_earth:.4} M_earth ({mass_val:.2e} M_sun)")
    } else {
        format!("{m_earth:.2e} M_earth ({mass_val:.2e} M_sun)")
    }
}

pub fn format_orbital_period_string(
    dist_au: f64,
    body_type: BodyType,
    primary_mass: f64,
) -> String {
    if dist_au > 1e-5 && !body_type.is_star_or_remnant() {
        let p_yr = dist_au.powf(1.5) / primary_mass.max(1e-8).sqrt();
        if p_yr >= 1.0 {
            format!(" | Period: {p_yr:.2} yr")
        } else {
            let days = p_yr * 365.25;
            if days >= 1.0 {
                format!(" | Period: {days:.1} days")
            } else {
                format!(" | Period: {:.1} hrs", days * 24.0)
            }
        }
    } else {
        String::new()
    }
}

pub fn append_quasi_star_telemetry(out: &mut String, qs: &BlackHoleStarState) {
    let acc_mode = if qs.super_eddington_active {
        "SUPER-EDDINGTON (4.5x)"
    } else {
        "SUB-EDDINGTON (0.9x)"
    };
    let status = if qs.is_blown_out {
        format!(
            "QUASAR TRANSITION (Progress: {:.0}%)",
            qs.blowout_progress * 100.0
        )
    } else {
        format!("HYDROGEN COCOON INTACT ({:.0} AU)", qs.cocoon_radius_au)
    };
    let _ = write!(
        out,
        "\n━━━ ⟪ JWST LITTLE RED DOT / QUASI-STAR ⟫ ━━━━━━━━━━\n  • BH Seed Mass:     {:>10.0} M☉\n  • Cocoon Mass:      {:>10.0} M☉\n  • Inflow Rate:      {:>10.1}x ({})\n  • Cocoon Status:    {}\n  • Redshift Epoch:   z ≈ 8.5 (Cosmic Dawn, 660 Myr)\n  • Controls:         [X] Accrete | [B] Blowout | [T] Pop-III TDE\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━",
        qs.black_hole_mass_solar, qs.cocoon_mass_solar, qs.eddington_ratio, acc_mode, status,
    );
}

pub fn append_pulsar_glitch_telemetry(out: &mut String, glitch: &PulsarGlitchState) {
    let char_age_kyr = (glitch.spin_frequency_hz
        / (2.0 * -glitch.spin_down_rate_hz_s.min(-1e-20))
        / (TimeWarp::SECONDS_PER_YEAR * 1000.0))
        .max(0.0);
    let _ = write!(
        out,
        "\n━━━ ⟪ RELATIVISTIC PULSAR DYNAMICS ⟫ ━━━━━━━━━━━━━━\n  • Spin Frequency:   {:>10.3} Hz (P = {:.4} ms)\n  • Spin-Down Rate:   {:>10.2e} Hz/s\n  • Characteristic Age: {:>8.1} kyr\n  • Glitches Occurred: {:>9}\n  • Vortex Pinning Lag: {:>8.2e} Hz (Threshold: {:.1e})\n  • Hotkey:           [Shift+G] Trigger Vortex Unpinning\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━",
        glitch.spin_frequency_hz,
        1000.0 / glitch.spin_frequency_hz.max(1e-4),
        glitch.spin_down_rate_hz_s,
        char_age_kyr,
        glitch.total_glitches_occurred,
        glitch.vortex_pinning_lag_hz,
        glitch.unpinning_threshold_hz,
    );
}

pub fn append_magnetar_stress_telemetry(out: &mut String, stress: &MagnetarCrustStress) {
    let status = if stress.burst_active {
        "GIANT BURST FLARE ACTIVE"
    } else if stress.accumulated_magnetic_strain >= stress.crust_yield_strain {
        "CRUST CRITICAL / STARQUAKE IMMINENT"
    } else {
        "ELASTIC STRAIN ACCUMULATING"
    };
    let _ = write!(
        out,
        "\n━━━ ⟪ ULTRA-STRONG MAGNETAR CRUST & ALFVÉN ⟫ ━━━━━━\n  • Magnetic Field:   {:>10.2e} G\n  • Shear Strain:     {:>9.1}% (Yield: {:.1}%)\n  • Starquake Count:  {:>10}\n  • Crust State:      {}\n  • Hotkey:           [Shift+G] Trigger Magnetar Starquake\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━",
        stress.magnetic_field_gauss,
        stress.accumulated_magnetic_strain * 100.0,
        stress.crust_yield_strain * 100.0,
        stress.total_starquakes_count,
        status,
    );
}

pub fn append_oort_comet_telemetry(out: &mut String, comet: &OortComet) {
    let infall_str = if comet.is_sungrazer {
        "SUN-GRAZING INFALL (q < 0.15 AU)"
    } else if comet.is_infall_trajectory {
        "INNER INFALL PLUNGE (q < 3.0 AU)"
    } else {
        "STABLE OORT RESERVOIR"
    };
    let subl_str = if comet.is_active_sublimating {
        "ACTIVE COMA & TAIL"
    } else {
        "QUIESCENT ICE"
    };
    let _ = write!(
        out,
        "\n━━━ ⟪ OORT CLOUD ICY PLANETESIMAL ⟫ ━━━━━━━━━━━━━━━\n  • Semi-Major Axis:  {:>10.0} AU\n  • Eccentricity:     {:>10.4}\n  • Perihelion (q):   {:>10.2} AU\n  • Inclination:      {:>10.1}°\n  • Dynamic State:    {}\n  • Volatile Ice:     {:>9.1}% ({})\n  • Volatiles Lost:   {:>10.2e} kg\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━",
        comet.semi_major_axis_au,
        comet.eccentricity,
        comet.current_perihelion_au,
        comet.inclination_rad.to_degrees(),
        infall_str,
        comet.volatile_ice_fraction * 100.0,
        subl_str,
        comet.cumulative_volatile_loss_kg,
    );
}

/// Appends real-time astrophysical sonification frequency and 16-bar oscilloscope readout.
pub fn append_sonification_telemetry(
    out: &mut String,
    audio: &crate::game::audio::CosmicAudioState,
) {
    use std::fmt::Write;
    const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let mut wave = String::with_capacity(16);
    for &level in &audio.waveform_bars {
        let ch = BARS
            .get(usize::from(level).min(BARS.len().saturating_sub(1)))
            .copied()
            .unwrap_or('▁');
        wave.push(ch);
    }
    let mute_str = if audio.enabled {
        "LIVE [M: Mute]"
    } else {
        "MUTED [M: Unmute]"
    };
    let warp_suffix = if (audio.time_warp_pitch - 1.0).abs() > 0.01 {
        format!(" | Warp {:.2}x", audio.time_warp_pitch)
    } else {
        String::new()
    };
    let _ = write!(
        out,
        "\n━━━ ⟪ COSMIC SONIFICATION AUDIO ⟫ ━━━━━━━━━━━━━━━━\n  • Status:     {mute_str} ({})\n  • Carrier:    {:.1} Hz | LFO: {:.2} Hz{warp_suffix}\n  • Spatial:    Prox {:.0}% | Pan {:+.2}\n  • Oscillosc.: [{wave}]\n  • Signal:     {}\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━",
        audio.mode.label(),
        audio.carrier_freq_hz,
        audio.modulation_hz,
        audio.proximity_boost * 100.0,
        audio.stereo_pan,
        audio.status_line
    );
}

/// Appends the stripped solid/icy core diameter note when `Atmo: OFF` hides a gas envelope.
pub fn append_stripped_core_view_note(
    out: &mut String,
    mass_solar: f64,
    radius_au: f64,
    body_type: BodyType,
    comp: &Composition,
    opt_diff: Option<&InternalDifferentiation>,
    show_atmospheres: bool,
) {
    use std::fmt::Write;
    if show_atmospheres || body_type.is_star_or_remnant() {
        return;
    }
    let stripped_r = crate::rendering::bodies::view_overrides::stripped_interior_radius_au(
        mass_solar, radius_au, body_type, comp, opt_diff,
    );
    if radius_au > 1e-12 && stripped_r < radius_au * 0.999 {
        let core_disp = format_body_radius_display(stripped_r);
        let pct = (stripped_r / radius_au) * 100.0;
        let _ = write!(
            out,
            "\n▸ Stripped Core View (Atmo OFF): {core_disp} ({pct:.0}% of envelope radius)"
        );
    }
}

/// Appends autonomous space probe mission status and ground assay telemetry.
pub fn append_probe_telemetry(
    text: &mut String,
    probe: &crate::simulation::probes::SpaceProbe,
    comp: &crate::simulation::probes::FlightComputer,
) {
    use std::fmt::Write;
    let type_label = match probe.probe_type {
        crate::simulation::probes::ProbeType::Orbiter => "ORBITAL SURVEY PROBE",
        crate::simulation::probes::ProbeType::Rover => "SURFACE EXPLORATION ROVER",
        crate::simulation::probes::ProbeType::ColonyArk => "INTERPLANETARY COLONY ARK",
        crate::simulation::probes::ProbeType::TerraformerShip => "TERRAFORMER VANGUARD",
        crate::simulation::probes::ProbeType::InterstellarArk => "INTERSTELLAR LASER-SAIL ARK",
    };
    let guidance_label = match probe.guidance_mode {
        crate::simulation::probes::ProbeGuidanceMode::FastKinematic => "FAST KINEMATIC ION",
        crate::simulation::probes::ProbeGuidanceMode::BallisticTransfer => {
            "BALLISTIC HOHMANN N-BODY"
        }
    };
    let status_label = match probe.status {
        crate::simulation::probes::ProbeStatus::Transit => match probe.guidance_mode {
            crate::simulation::probes::ProbeGuidanceMode::FastKinematic => {
                "EN ROUTE // AUTONOMOUS ION PROPULSION ACTIVE"
            }
            crate::simulation::probes::ProbeGuidanceMode::BallisticTransfer => {
                "EN ROUTE // BALLISTIC TRANSFER COAST & GRAVITY-ASSIST"
            }
        },
        crate::simulation::probes::ProbeStatus::InOrbit => {
            "STABLE ORBIT INSERTION // REMOTE SPECTROMETRY ACTIVE"
        }
        crate::simulation::probes::ProbeStatus::Landed => {
            if probe.landing_altitude_frac > 0.001 {
                "POWERED DESCENT // RETRO-THRUSTER LANDING SEQUENCE"
            } else {
                "SURFACE TOUCHDOWN // AUTONOMOUS GEODESIC TRAVERSE & CORE DRILLING"
            }
        }
    };
    let _ = write!(
        text,
        "\n\n>> AUTONOMOUS MISSION TELEMETRY <<\n\
         Mission Type: {type_label}\n\
         Guidance Mode: {guidance_label}\n\
         Destination World: {}\n\
         Flight Status: {status_label}\n\
         Range to Target: {:.3} AU ({:.0} km)\n\
         Relative Speed: {:.1} km/s",
        comp.target_name,
        comp.distance_to_target,
        comp.distance_to_target * AU_TO_KM,
        comp.relative_speed * AU_PER_YR_TO_KM_PER_S
    );

    if probe.status == crate::simulation::probes::ProbeStatus::Transit {
        let eta = super::inspector_telemetry::format_probe_transit_eta(
            comp.distance_to_target,
            comp.relative_speed,
        );
        let _ = write!(text, "\nTransit ETA: {eta}");
    } else if probe.status == crate::simulation::probes::ProbeStatus::Landed
        && probe.landing_altitude_frac > 0.001
    {
        let descent_pct = ((1.0 - probe.landing_altitude_frac).clamp(0.0, 1.0)) * 100.0;
        let _ = write!(text, "\nDescent Progress: {descent_pct:.0}%");
    }

    if probe.guidance_mode == crate::simulation::probes::ProbeGuidanceMode::BallisticTransfer {
        let _ = write!(
            text,
            "\nTransfer Budget: Planned Δv {:.2} km/s | MCC Left {:.2} km/s | Assists: {} ({:+.2} km/s)",
            probe.planned_transfer_dv_kms,
            probe.mcc_delta_v_remaining_kms,
            probe.gravity_assist_count,
            probe.gravity_assist_dv_kms,
        );
    }

    if probe.status == crate::simulation::probes::ProbeStatus::Landed {
        if let Some((lat, lon)) = probe.surface_lat_lon_deg() {
            let lat_hem = if lat >= 0.0 { 'N' } else { 'S' };
            let lon_hem = if lon >= 0.0 { 'E' } else { 'W' };
            let _ = write!(
                text,
                "\nSurface Coordinates: {:.2}° {lat_hem}, {:.2}° {lon_hem}\n\
                 Traverse Distance: {:.1} km ({} Waypoints) | Core Samples: {}\n\
                 Raman Assay: {}",
                lat.abs(),
                lon.abs(),
                probe.distance_driven_km,
                probe.traverse_trail_unspun.len(),
                probe.samples_collected,
                probe.latest_assay
            );
        }
    } else if probe.status == crate::simulation::probes::ProbeStatus::InOrbit {
        let _ = write!(
            text,
            "\nOrbital Surveys: {} Passes Completed\n\
             Spectrometry: {}",
            probe.samples_collected, probe.latest_assay
        );
    }

    let _ = write!(
        text,
        "\n{}\n{}\n{}",
        crate::simulation::probes::format_probe_mission_telemetry(probe),
        crate::simulation::probes::format_probe_comms_telemetry(probe),
        crate::simulation::probes::format_probe_health_telemetry(
            probe,
            crate::simulation::probes::SpacecraftFailureMode::Realistic,
        ),
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Formatting requires numerous component properties and configuration states"
)]
pub fn format_primary_telemetry(
    pos: DVec3,
    vel: DVec3,
    mass: f64,
    rad: f64,
    temp: f64,
    comp: &Composition,
    body: &CelestialBody,
    opt_spin: Option<&SpinState>,
    primary_mass: f64,
    env_str: &str,
    comp_str: &str,
) -> String {
    let dist_au = if pos.is_finite() { pos.length() } else { 0.0 };
    let dist_str = if dist_au > 0.0 && dist_au < 0.05 {
        format!("{dist_au:.4} AU")
    } else {
        format!("{dist_au:.2} AU")
    };
    let speed_au_yr = if vel.is_finite() { vel.length() } else { 0.0 };
    let speed_km_s = speed_au_yr * AU_PER_YR_TO_KM_PER_S;

    let mass_str = format_mass_string(mass);
    let rad_disp = format_body_radius_display(rad);
    let volume_au3 = (4.0 / 3.0) * std::f64::consts::PI * rad.powi(3);
    let density_g_cm3 = if volume_au3 > 1e-35 && mass > 0.0 {
        let conversion_factor = SOLAR_MASS_KG / (AU_TO_METERS.powi(3) * 1000.0);
        (mass / volume_au3) * conversion_factor
    } else {
        (comp.average_density() * SOLAR_MASS_KG / (AU_TO_METERS.powi(3) * 1000.0)).clamp(0.01, 20.0)
    };
    let density_str = if !density_g_cm3.is_finite() || density_g_cm3 <= 0.0 {
        "0.00 g/cm3".to_string()
    } else if density_g_cm3 < 0.01 || density_g_cm3 >= 10_000.0 {
        format!("{density_g_cm3:.2e} g/cm3")
    } else {
        format!("{density_g_cm3:.2} g/cm3")
    };
    let period_str = super::inspector_telemetry::format_vis_viva_orbital_period_string(
        pos,
        vel,
        body.body_type,
        primary_mass,
    );

    let spin_str = if let Some(spin) = opt_spin {
        format!(
            " | Day: {:.1}h | Tilt: {:.1} deg",
            spin.rotation_period_hours, spin.axial_tilt_degrees
        )
    } else {
        String::new()
    };

    let zone = BeltZone::from_distance_au(dist_au);
    let belt_suffix = if matches!(
        body.body_type,
        BodyType::Asteroid | BodyType::Comet | BodyType::Planetesimal | BodyType::DustGrain
    ) {
        format!(" | Belt: {} {}", zone.icon(), zone.short_name())
    } else {
        String::new()
    };

    format!(
        ">> {} [{}]\n▸ Mass: {}\n▸ Radius: {} ({:.4} AU)\n▸ Density: {} | Temp: {}{}{}\n▸ Distance: {}{} | Speed: {:.1} km/s\n▸ Composition: {}{}",
        DisplayUppercase(&body.name),
        DisplayUppercase(format_body_inspector_type(body.body_type, mass)),
        mass_str,
        rad_disp,
        rad,
        density_str,
        super::settings_panel::format_display_temperature(temp),
        spin_str,
        period_str,
        dist_str,
        belt_suffix,
        speed_km_s,
        comp_str,
        env_str,
    )
}
