//! Pure telemetry text formatters for the Target Inspector panel.

use crate::simulation::components::*;

/// Formats the volatile H2O mass component for the bulk composition readout (percentage of total mass),
/// distinguishing liquid water from frozen ice based on temperature.
pub fn format_composition_water_ice(
    comp: &Composition,
    opt_vol: Option<&VolatileInventory>,
    opt_climate: Option<&PlanetaryClimate>,
    temp_k: f64,
    is_star: bool,
) -> String {
    let norm = comp.normalized();
    let ice_pct = (norm.ice_frac * 100.0).round();
    if is_star {
        return format!("{ice_pct:.0}% Ice");
    }

    let surf_temp_k = opt_climate.map_or(temp_k, |c| f64::from(c.surface_temperature_k));
    let is_warm = temp_k >= 273.0 || surf_temp_k >= 273.0;
    let has_water =
        norm.ice_frac > 0.0001 || opt_vol.is_some_and(|v| v.delivered_water_m_earth > 1e-6);

    if is_warm {
        if ice_pct >= 1.0 {
            format!("{ice_pct:.0}% Water")
        } else if has_water {
            "<1% Water".to_string()
        } else {
            "0% Water".to_string()
        }
    } else if ice_pct >= 1.0 {
        format!("{ice_pct:.0}% Ice")
    } else if has_water {
        "<1% Ice".to_string()
    } else {
        "0% Ice".to_string()
    }
}

/// Formats Kozai-Lidov secular resonance telemetry for the Target Inspector panel.
pub fn format_kozai_lidov_telemetry(
    opt_kozai: Option<&crate::simulation::kozai_lidov::KozaiLidovState>,
) -> String {
    let mut out = String::new();
    if let Some(kozai) = opt_kozai
        && (kozai.is_in_resonance || kozai.mutual_inclination_deg > 5.0)
    {
        use std::fmt::Write;
        let status = if kozai.is_in_resonance {
            format!("ACTIVE ({})", kozai.regime.label())
        } else {
            "Subcritical".to_string()
        };
        let _ = write!(
            out,
            "\nKozai-Lidov: {} | Mut Inc: {:.1}° (Crit: {:.1}°)",
            status, kozai.mutual_inclination_deg, kozai.critical_inclination_deg
        );
        if kozai.is_in_resonance {
            let _ = write!(
                out,
                "\ne_max: {:.2} (q_min: {:.3} AU) | τ_KL: {:.1e} yr",
                kozai.max_eccentricity_forecast, kozai.min_periastron_au, kozai.kozai_period_years
            );
            if kozai.is_gr_suppressed {
                let _ = write!(
                    out,
                    " | [GR Suppressed: τ_KL/τ_GR = {:.1}]",
                    kozai.gr_precession_ratio
                );
            }
            if kozai.regime == crate::simulation::kozai_lidov::KozaiRegime::TidalDisruptionRisk {
                out.push_str(" ⚠️ ROCHE DANGER");
            }
        }
    }
    out
}

/// Formats relativistic polar jet and synchrotron emission cone telemetry for the Target Inspector panel.
pub fn append_relativistic_jet_telemetry(out: &mut String, jet: &RelativisticJetState) {
    use std::fmt::Write;
    let beta = crate::simulation::relativity::calculate_relativistic_velocity(jet.lorentz_factor);
    let beam_deg = crate::simulation::relativity::calculate_beaming_half_angle(jet.lorentz_factor)
        .to_degrees();
    let cone_deg = jet.opening_angle_rad.to_degrees();
    let _ = write!(
        out,
        "\n━━━ ⟪ RELATIVISTIC JET & SYNCHROTRON CONE ⟫ ━━━━━━━━\n  • Lorentz Factor (Γ): {:>8.1} (v = {:.4}c)\n  • Beaming Half-Angle: {:>8.1}°\n  • Collimation Cone:   {:>8.1}°\n  • Jet Extent:         {:>8.1} AU\n  • Shock Knots:        {:>8.1}x ({:.2}c)\n  • Synchrotron Lum:    {:>8.1} L☉ (p={:.2})\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━",
        jet.lorentz_factor,
        beta,
        beam_deg,
        cone_deg,
        jet.jet_length_au,
        jet.knot_frequency,
        jet.knot_speed_c,
        jet.synchrotron_luminosity,
        jet.spectral_index,
    );
}

/// Formats space weather telemetry (stellar CME flares and planetary auroral ovals) for the Target Inspector panel.
pub fn append_space_weather_telemetry(
    out: &mut String,
    opt_aurora: Option<&crate::simulation::space_weather::AuroralOvalState>,
    opt_flare: Option<&crate::simulation::space_weather::StellarFlareState>,
    is_gas_giant: bool,
) {
    use std::fmt::Write;
    if let Some(flare) = opt_flare {
        let flare_status = if flare.current_flare_intensity > 0.1 {
            let class_str = if flare.current_flare_intensity >= 5.0 {
                format!("SUPERFLARE ({:.1}x)", flare.current_flare_intensity)
            } else if flare.current_flare_intensity >= 2.0 {
                format!("X-CLASS ({:.1})", flare.current_flare_intensity * 2.0)
            } else {
                format!("M-CLASS ({:.1})", flare.current_flare_intensity * 5.0)
            };
            format!(
                "ACTIVE [{class_str}] (Decay: {:.2} yr)",
                flare.flare_decay_timer_years
            )
        } else {
            "Quiescent / Solar Minimum".to_string()
        };

        let cme_str = if flare.cme_active {
            let speed_km_s =
                flare.cme_speed_au_day * (crate::utils::constants::AU_TO_KM as f32) / 86400.0;
            format!(
                "PROPAGATING | Front: {:.2} AU | Speed: {:.0} km/s ({:.2} AU/day) | Shock: {:.0}x",
                flare.cme_front_radius_au,
                speed_km_s,
                flare.cme_speed_au_day,
                flare.cme_density_multiplier
            )
        } else {
            "No active CME shock front".to_string()
        };

        let _ = write!(
            out,
            "\n━━━ ⟪ STELLAR CORONA & SPACE WEATHER ⟫ ━━━━━━━━━━━━\n  • Coronal Activity: {}\n  • CME Shockwave:    {}\n  • Flare Frequency:  {:.1} / year\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━",
            flare_status, cme_str, flare.flare_frequency
        );
    }

    if let Some(aurora) = opt_aurora {
        let lat_deg = 90.0 - aurora.oval_colatitude_rad.to_degrees();
        let width_deg = aurora.oval_width_rad.to_degrees();
        let emission_str = if is_gas_giant {
            "H-α 656.3nm / H₃⁺ IR (FUV)"
        } else {
            "O 557.7nm / N₂⁺ 391.4nm"
        };
        let _ = write!(
            out,
            "\n━━━ ⟪ MAGNETOSPHERE & AURORAL OVAL ⟫ ━━━━━━━━━━━━━━\n  • Space Weather:     {} (Kp {:1.1})\n  • Magnetopause:      {:.1} Rp (Subsolar Standoff)\n  • Auroral Footprint: ±{:.1}° Lat (θ_A = {:.1}°) | Width: {:.1}°\n  • Auroral Emission:  {:.0}% [{emission_str}]\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━",
            aurora.storm_level.label(),
            aurora.geomagnetic_kp_index,
            aurora.magnetopause_standoff_rp,
            lat_deg,
            aurora.oval_colatitude_rad.to_degrees(),
            width_deg,
            aurora.auroral_intensity * 100.0
        );
    }
}

/// Formats circumstellar accretion disk telemetry (age, mass budget, active full disk state) for the Target Inspector panel.
pub fn append_circumstellar_disk_telemetry(out: &mut String, disk: &CircumstellarDisk) {
    use std::fmt::Write;
    let status_str = if disk.is_active_full_disk {
        "ACTIVE (Full 3D Accretion)"
    } else {
        "CLEARED / DISSIPATED"
    };
    let age_str = if disk.age_years >= 1_000_000.0 {
        format!("{:.2} Myr", disk.age_years / 1_000_000.0)
    } else if disk.age_years >= 1_000.0 {
        format!("{:.1} kyr", disk.age_years / 1_000.0)
    } else {
        format!("{:.0} yr", disk.age_years)
    };
    let lifetime_str = if disk.lifetime_years >= 1_000_000.0 {
        format!("{:.2} Myr", disk.lifetime_years / 1_000_000.0)
    } else {
        format!("{:.0} kyr", disk.lifetime_years / 1_000.0)
    };
    let mass_str = if disk.disk_mass_solar >= 0.001 {
        format!(
            "{:.4} M☉ ({:.1} M_J)",
            disk.disk_mass_solar,
            disk.disk_mass_solar / crate::utils::constants::JUPITER_MASS_SOLAR
        )
    } else {
        format!(
            "{:.2} M_earth",
            disk.disk_mass_solar / crate::utils::constants::EARTH_MASS_SOLAR
        )
    };
    let _ = write!(
        out,
        "\n━━━ ⟪ CIRCUMSTELLAR ACCRETION DISK ⟫ ━━━━━━━━━━━━━━\n  • Status:     {status_str}\n  • Disk Age:   {age_str} / {lifetime_str}\n  • Disk Mass:  {mass_str}\n  • Extent:     {:.1} - {:.1} AU\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━",
        disk.inner_radius_au, disk.outer_radius_au
    );
}

fn format_species_mass(species_mass_solar: f64, use_solar_units: bool) -> String {
    if use_solar_units {
        if species_mass_solar >= 0.001 {
            format!("{species_mass_solar:.3} M☉")
        } else {
            format!("{species_mass_solar:.2e} M☉")
        }
    } else {
        let m_earth = species_mass_solar / crate::utils::constants::EARTH_MASS_SOLAR;
        if m_earth >= 10.0 {
            format!("{m_earth:.1} M⊕")
        } else if m_earth >= 0.01 {
            format!("{m_earth:.3} M⊕")
        } else {
            format!("{m_earth:.2e} M⊕")
        }
    }
}

fn format_species_group(
    entries: &[(&str, f64)],
    mass_solar: f64,
    use_solar_units: bool,
) -> Option<String> {
    let mut parts = Vec::new();
    for &(label, frac) in entries {
        if frac >= 5.0e-5 {
            let pct = frac * 100.0;
            let m_str = format_species_mass(mass_solar * frac, use_solar_units);
            parts.push(format!("{label} {pct:.2}% ({m_str})"));
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" | "))
    }
}

/// Formats the granular 12-species elemental & molecular inventory with exact `%` and mass (`M⊕`/`M☉`).
pub fn format_elemental_inventory_telemetry(
    elem: &ElementalComposition,
    mass_solar: f64,
) -> String {
    use std::fmt::Write;
    let n = elem.normalized();
    let use_solar = mass_solar >= 0.05;
    let gases = format_species_group(
        &[
            ("H2", n.hydrogen),
            ("He", n.helium),
            ("N2", n.nitrogen),
            ("CH4", n.methane),
            ("NH3", n.ammonia),
            ("CO2", n.carbon_dioxide),
        ],
        mass_solar,
        use_solar,
    );
    let volatiles = format_species_group(
        &[("H2O", n.water), ("Organics", n.organics)],
        mass_solar,
        use_solar,
    );
    let refractories = format_species_group(
        &[
            ("Silicates", n.silicates),
            ("Fe", n.iron),
            ("Ni", n.nickel),
            ("Other Metals", n.other_metals),
        ],
        mass_solar,
        use_solar,
    );

    let mut out = String::from("\n━━━ ⟪ ELEMENTAL & MOLECULAR INVENTORY ⟫ ━━━━━━━━━━");
    if let Some(g) = gases {
        let _ = write!(out, "\n  • Gases:     {g}");
    }
    if let Some(v) = volatiles {
        let _ = write!(out, "\n  • Volatiles: {v}");
    }
    if let Some(r) = refractories {
        let _ = write!(out, "\n  • Rock/Met:  {r}");
    }
    out
}

/// Appends active planetary terraforming / colonization directive telemetry to the Inspector HUD.
pub fn append_expansion_directive_telemetry(
    text: &mut String,
    dir: &crate::simulation::biology::PlanetaryExpansionDirective,
) {
    use std::fmt::Write;
    let _ = write!(
        text,
        "\n━━━ ⟪ EXPANSION DIRECTIVE ⟫ ━━━\n\
         • Directive: {} | Archetype: {}\n\
         • Strategy: {}",
        dir.directive.label(),
        dir.archetype.label(),
        dir.strategy.label()
    );
    if dir.directive == crate::simulation::biology::WorldExpansionDirective::TerraformThenColonize {
        let _ = write!(
            text,
            " | Terraforming: {:.0}%{}",
            dir.terraforming_progress * 100.0,
            if dir.ark_dispatched {
                " (Colony Ark Dispatched)"
            } else if dir.terraformer_dispatched {
                " (Terraformer On-Station)"
            } else {
                ""
            }
        );
    }
}

/// Formats the trajectory predictor encounter forecast banner string.
pub fn format_encounter_forecast_text(
    opt_predictor: Option<&crate::simulation::predictor::TrajectoryPredictorState>,
    has_selection: bool,
) -> String {
    let Some(predictor) = opt_predictor else {
        return "🎯 FORECAST: Initializing...".to_string();
    };
    if !predictor.is_enabled {
        return "🎯 FORECAST: Disabled [N] to enable trajectory & encounter prediction."
            .to_string();
    }
    if let Some(enc) = &predictor.active_encounter {
        format!(
            "🎯 FORECAST: {} with {}\nETA: {:.1} yr | Closest: {:.4} AU ({:.0} km)\nRel Speed: {:.2} km/s (v_inf)",
            enc.encounter_type.display_label(),
            enc.target_name,
            enc.time_to_encounter_yr,
            enc.min_distance_au,
            enc.min_distance_km,
            enc.relative_velocity_kms,
        )
    } else if has_selection {
        "🎯 FORECAST: Safe trajectory. No close encounters detected (Horizon: 30 yr).".to_string()
    } else {
        "🎯 FORECAST [N]: Select a body or drag Slingshot to preview encounters.".to_string()
    }
}

pub(super) fn hud_extra_block(
    bench: Option<&crate::game::diagnostics::LivePerformanceBenchmark>,
    hood: Option<&crate::simulation::scenarios::StellarNeighborhoodState>,
) -> String {
    let b = bench.map_or_default(|b| format!("\n{}", b.format_hud_summary()));
    b + &hood.map_or_default(|n| format!("\n{}", n.format_hud_summary()))
}

pub(super) fn format_bottom_timer_text(
    is_compact_pill: bool,
    sim_time: &crate::simulation::resources::SimTime,
    time_warp: &crate::simulation::resources::TimeWarp,
) -> String {
    let clock_str = sim_time.format_visual_clock();
    let speed_str = time_warp.human_readable_speed();
    if is_compact_pill {
        return format!("⏱️ {clock_str}  [{speed_str}]  ▲");
    }

    let yr = sim_time.elapsed_years;
    let abs_yr = yr.abs();
    let sign = if yr < -1e-9 { "-" } else { "" };
    let time_formatted = if abs_yr >= 1_000_000.0 {
        format!(
            "{sign}{:.3} Million Years ({sign}{:.4} Myr)",
            abs_yr / 1_000_000.0,
            abs_yr / 1_000_000.0
        )
    } else if abs_yr >= 1_000.0 {
        format!(
            "{sign}{:.1} Thousand Years ({sign}{:.2} kyr)",
            abs_yr / 1_000.0,
            abs_yr / 1_000.0
        )
    } else if abs_yr < 0.01 {
        let total_sec = abs_yr * crate::simulation::resources::TimeWarp::SECONDS_PER_YEAR;
        if total_sec < 60.0 {
            format!("{sign}{total_sec:.1} Seconds")
        } else if total_sec < 3600.0 {
            format!(
                "{sign}{:.1} Minutes ({sign}{total_sec:.0}s)",
                total_sec / 60.0
            )
        } else if total_sec < 86400.0 * 3.5 {
            let hours = total_sec / 3600.0;
            format!("{sign}{hours:.1} Hours ({sign}{hours:.1}h)")
        } else {
            let days = abs_yr * 365.25;
            format!("{sign}{days:.2} Days ({sign}{abs_yr:.4} yr)")
        }
    } else {
        format!("{sign}{abs_yr:.2} Years")
    };

    let status_str = if time_warp.is_paused {
        "PAUSED [Space to Resume]"
    } else if time_warp.is_reversed {
        "◀ REVERSING"
    } else {
        "▶ FLOWING"
    };

    format!("⏱️ CLOCK: {clock_str}  ({time_formatted})\nSPEED: {speed_str} | STATUS: {status_str}")
}

/// Formats a live transit ETA string for an en-route spacecraft from range (AU) and speed (AU/yr).
#[must_use]
pub fn format_probe_transit_eta(distance_au: f64, rel_speed_au_yr: f64) -> String {
    if !distance_au.is_finite() || distance_au < 0.002 {
        return "Arriving".to_string();
    }
    if !rel_speed_au_yr.is_finite() || rel_speed_au_yr <= 1e-6 {
        return "Coasting".to_string();
    }
    let eta_yr = distance_au / rel_speed_au_yr;
    if eta_yr < 1.0 / 365.25 {
        format!("~{:.0} hr", (eta_yr * 8766.0).max(1.0))
    } else if eta_yr < 1.0 {
        format!("~{:.0} d", (eta_yr * 365.25).max(1.0))
    } else if eta_yr < 1000.0 {
        format!("~{eta_yr:.1} yr")
    } else {
        format!("~{:.1} kyr", eta_yr / 1000.0)
    }
}

/// Appends circumplanetary dust accumulation & moon nucleation progress for a selected planet.
pub fn append_circumplanetary_nucleation_telemetry(
    text: &mut String,
    readout: &crate::simulation::accretion::CircumplanetaryNucleationReadout,
) {
    use std::fmt::Write;
    let pct = readout.progress_pct();
    let status = if readout.existing_moons >= readout.max_moons {
        format!(
            "Moon Cap Reached ({}/{})",
            readout.existing_moons, readout.max_moons
        )
    } else {
        format!(
            "{pct}% ({}/{} clump particles · {} captured · {}/{} moons)",
            readout.peak_bin_particles,
            readout.threshold_particles,
            readout.captured_particles,
            readout.existing_moons,
            readout.max_moons,
        )
    };
    let _ = write!(text, "\n• Moon Nucleation: {status}");
}

/// Computes Keplerian orbital period from the vis-viva semi-major axis `a`
/// (`1/a = 2/r - v^2/mu`) so eccentric orbits report a constant physical period.
#[must_use]
pub fn format_vis_viva_orbital_period_string(
    rel_pos: bevy::math::DVec3,
    rel_vel: bevy::math::DVec3,
    body_type: crate::simulation::components::BodyType,
    primary_mass: f64,
) -> String {
    if body_type.is_star_or_remnant() || !rel_pos.is_finite() || !rel_vel.is_finite() {
        return String::new();
    }
    let r = rel_pos.length();
    if r <= 1e-5 {
        return String::new();
    }
    let mu = crate::utils::constants::G_ASTRO * primary_mass.max(1e-8);
    let specific_energy = 0.5 * rel_vel.length_squared() - mu / r;
    if specific_energy >= -1e-9 {
        return " | Orbit: Unbound".to_string();
    }
    let a = (-mu / (2.0 * specific_energy)).clamp(1e-5, 1e6);
    let p_yr = a.powf(1.5) / primary_mass.max(1e-8).sqrt();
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
}
