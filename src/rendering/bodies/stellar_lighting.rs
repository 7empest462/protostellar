//! Stage 3 Stellar Lighting, Dynamic Flare/Supernova Pulses & Rapid-Rotator Oblateness.
//!
//! Extracted from `materials_sync.rs` to keep body synchronization modular and under
//! `rust-doctor` file-size budgets while coupling `StellarFlareState`, `SupernovaDebrisPool`,
//! and `SpinState` into physical scene `PointLight` illuminance and Maclaurin oblateness.

use bevy::prelude::*;

use crate::simulation::components::{BodyType, SpinState};
use crate::simulation::space_weather::StellarFlareState;
use crate::utils::constants::AU_TO_KM;

/// Base scene `PointLight` color & HDR lumen intensity for each stellar/remnant class.
#[must_use]
pub fn resolve_star_point_light(
    body_type: BodyType,
    is_blown_out: bool,
    elapsed_secs: f32,
) -> (Color, f32) {
    match body_type {
        BodyType::BlackHole | BodyType::BlackDwarf | BodyType::IronStar => (Color::BLACK, 0.0),
        BodyType::QuasiStar => (
            Color::srgb(1.0, 0.10, 0.02),
            if is_blown_out {
                2_000_000.0
            } else {
                60_000_000.0
            },
        ),
        BodyType::Pulsar => {
            let strobe = (elapsed_secs * 24.0).sin().abs().powi(4);
            (
                Color::srgb(0.70, 0.90, 1.0),
                8_000_000.0 + strobe * 80_000_000.0,
            )
        }
        BodyType::Magnetar => {
            let flare = ((elapsed_secs * 5.0).sin() * (elapsed_secs * 13.0).cos())
                .abs()
                .powf(1.8);
            (
                Color::srgb(0.85, 0.60, 1.0),
                12_000_000.0 + flare * 120_000_000.0,
            )
        }
        BodyType::QuarkStar => {
            let arc = (elapsed_secs * 16.0).sin().abs().powi(3);
            (
                Color::srgb(0.85, 0.72, 1.0),
                28_000_000.0 + arc * 35_000_000.0,
            )
        }
        BodyType::ThorneZytkow => {
            let pulse = (elapsed_secs * 6.5).sin().abs().powi(3);
            (
                Color::srgb(0.95, 0.30, 0.38),
                22_000_000.0 + pulse * 18_000_000.0,
            )
        }
        BodyType::BosonStar => (Color::srgb(0.45, 0.90, 1.0), 4_500_000.0),
        BodyType::DarkStar => (Color::srgb(1.0, 0.68, 0.25), 32_000_000.0),
        BodyType::PopulationIIIStar | BodyType::LuminousBlueVariable => {
            (Color::srgb(0.68, 0.84, 1.0), 55_000_000.0)
        }
        BodyType::WolfRayet | BodyType::BlueSupergiant | BodyType::Hypergiant => {
            (Color::srgb(0.75, 0.85, 1.0), 40_000_000.0)
        }
        BodyType::YellowHypergiant => (Color::srgb(1.0, 0.85, 0.45), 36_000_000.0),
        BodyType::NeutronStar => (Color::srgb(0.65, 0.82, 1.0), 30_000_000.0),
        BodyType::BlueGiant
        | BodyType::BlueMainSequence
        | BodyType::BlueStraggler
        | BodyType::HerbigAeBeStar => (Color::srgb(0.78, 0.88, 1.0), 28_000_000.0),
        BodyType::RedGiant | BodyType::RedSupergiant | BodyType::CarbonStar => {
            (Color::srgb(1.0, 0.38, 0.14), 26_000_000.0)
        }
        BodyType::WhiteDwarf => (Color::srgb(0.85, 0.92, 1.0), 25_000_000.0),
        BodyType::WhiteMainSequence => (Color::srgb(0.94, 0.97, 1.0), 24_000_000.0),
        BodyType::YellowWhiteDwarf => (Color::srgb(1.0, 0.97, 0.88), 21_000_000.0),
        BodyType::OrangeDwarf | BodyType::TTauriStar | BodyType::Protostar => {
            (Color::srgb(1.0, 0.72, 0.38), 14_000_000.0)
        }
        BodyType::RedDwarf => (Color::srgb(1.0, 0.48, 0.20), 9_000_000.0),
        BodyType::BrownDwarf => (Color::srgb(0.75, 0.22, 0.42), 2_500_000.0),
        _ => (Color::srgb(1.0, 0.95, 0.86), 18_000_000.0),
    }
}

/// Applies real-time `StellarFlareState` superflare illuminance surges and UV/blue-white
/// continuum color shifts to a star's scene `PointLight`.
#[must_use]
pub fn compute_dynamic_star_light_with_flares(
    body_type: BodyType,
    is_blown_out: bool,
    elapsed_secs: f32,
    opt_flare: Option<&StellarFlareState>,
) -> (Color, f32) {
    let (base_color, base_intensity) =
        resolve_star_point_light(body_type, is_blown_out, elapsed_secs);
    if base_intensity <= 0.0 {
        return (base_color, 0.0);
    }

    let flare = opt_flare.map_or(0.0_f32, |f| f.current_flare_intensity.clamp(0.0, 2.5));
    if flare <= 0.01 {
        return (base_color, base_intensity);
    }

    // Superflare UV/blue-white continuum flash illuminates day-sides of all orbiting planets
    let pulse_mult = 1.0 + flare * 1.35;
    let blue_shift = (flare * 0.45).clamp(0.0, 0.72);
    let base_lin = LinearRgba::from(base_color);
    let flare_lin = LinearRgba::rgb(0.74, 0.90, 1.0);
    let blended = LinearRgba::rgb(
        base_lin.red + (flare_lin.red - base_lin.red) * blue_shift,
        base_lin.green + (flare_lin.green - base_lin.green) * blue_shift,
        base_lin.blue + (flare_lin.blue - base_lin.blue) * blue_shift,
    );
    (Color::from(blended), base_intensity * pulse_mult)
}

/// Synchronizes child `PointLight` color and dynamic flare/strobe intensity for a star.
pub(crate) fn update_star_lights_and_strobes(
    opt_children: Option<&Children>,
    light_query: &mut Query<&mut PointLight>,
    (body_type, is_blown_out, elapsed_secs, opt_flare): (
        BodyType,
        bool,
        f32,
        Option<&StellarFlareState>,
    ),
) {
    let Some(children) = opt_children else {
        return;
    };
    let (color, intensity) =
        compute_dynamic_star_light_with_flares(body_type, is_blown_out, elapsed_secs, opt_flare);
    for child in children.iter() {
        if let Ok(mut light) = light_query.get_mut(child) {
            if intensity > 0.0 {
                light.color = color;
            }
            light.intensity = intensity;
        }
    }
}

/// Computes physical Maclaurin rotational oblateness `f = (Omega^2 * R^3) / (2 * G * M)`
/// clamped to `[0.0, 0.24]` for rapidly rotating stars (e.g. A/B stars like Vega/Achernar,
/// Blue Stragglers, and fast main-sequence rotators).
#[must_use]
pub fn compute_stellar_maclaurin_oblateness(
    body_type: BodyType,
    mass_solar: f64,
    radius_au: f64,
    opt_spin: Option<&SpinState>,
) -> f32 {
    // Physical constant G * M_sun in km^3 / s^2
    const GM_SUN_KM3_S2: f64 = 1.327_124_4e11;

    if !body_type.is_star_or_remnant()
        || matches!(
            body_type,
            BodyType::BlackHole
                | BodyType::QuasiStar
                | BodyType::NeutronStar
                | BodyType::Pulsar
                | BodyType::Magnetar
                | BodyType::QuarkStar
                | BodyType::WhiteDwarf
                | BodyType::BlackDwarf
                | BodyType::IronStar
        )
    {
        return 0.0;
    }

    let period_hours = opt_spin.map_or_else(
        || match body_type {
            // Canonical rapid rotators (Achernar / Vega / Altair / Blue Stragglers)
            BodyType::BlueMainSequence
            | BodyType::BlueGiant
            | BodyType::BlueStraggler
            | BodyType::WhiteMainSequence
            | BodyType::HerbigAeBeStar => 11.5,
            _ => 600.0, // Slow solar-like rotation (~25 days -> negligible oblateness)
        },
        |s| s.rotation_period_hours.abs(),
    );
    if !period_hours.is_finite() || period_hours <= 0.1 || mass_solar <= 1e-6 || radius_au <= 1e-9 {
        return 0.0;
    }

    let period_secs = period_hours * 3600.0;
    let omega = std::f64::consts::TAU / period_secs;
    let r_km = radius_au * AU_TO_KM;
    let gm = GM_SUN_KM3_S2 * mass_solar;
    let raw_f = (omega * omega * r_km * r_km * r_km) / (2.0 * gm);

    if !raw_f.is_finite() || raw_f < 0.005 {
        return 0.0;
    }
    (raw_f as f32).clamp(0.0, 0.24)
}

/// Evaluates von Zeipel gravity-darkening temperature ratio `T(lat) / T_pole`
/// for unit testing and telemetry consistency with `stellar_photosphere.wesl`.
#[must_use]
pub fn von_zeipel_temp_ratio(oblateness: f32, is_radiative: bool, sin_lat: f32) -> f32 {
    let f = oblateness.clamp(0.0, 0.24);
    let cos2_lat = (1.0 - sin_lat * sin_lat).max(0.0);
    let g_ratio = (1.0 - f * 2.4 * cos2_lat).clamp(0.32, 1.0);
    let beta = if is_radiative { 0.25 } else { 0.08 };
    g_ratio.powf(beta)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::constants::SOLAR_RADIUS_AU;

    #[test]
    fn test_maclaurin_oblateness_for_slow_sun_vs_rapid_rotator() {
        let slow_spin = SpinState {
            rotation_period_hours: 600.0,
            ..default()
        };
        let sun_f = compute_stellar_maclaurin_oblateness(
            BodyType::YellowDwarf,
            1.0,
            SOLAR_RADIUS_AU,
            Some(&slow_spin),
        );
        assert_eq!(
            sun_f, 0.0,
            "Slowly rotating Sun should have negligible oblateness"
        );

        let fast_spin = SpinState {
            rotation_period_hours: 9.0,
            ..default()
        };
        let vega_f = compute_stellar_maclaurin_oblateness(
            BodyType::WhiteMainSequence,
            2.1,
            SOLAR_RADIUS_AU * 2.4,
            Some(&fast_spin),
        );
        assert!(
            vega_f > 0.05 && vega_f <= 0.24,
            "Rapidly rotating A-type star should show substantial Maclaurin oblateness, got {vega_f}"
        );
    }

    #[test]
    fn test_von_zeipel_poles_hotter_than_equator() {
        let pole = von_zeipel_temp_ratio(0.18, true, 1.0);
        let eq = von_zeipel_temp_ratio(0.18, true, 0.0);
        assert!((pole - 1.0).abs() < 1e-6);
        assert!(
            eq < pole,
            "Fast-rotator equator must be cooler than poles via von Zeipel theorem"
        );
    }

    #[test]
    fn test_dynamic_flare_light_pulse_amplifies_and_blueshifts() {
        let quiet = compute_dynamic_star_light_with_flares(BodyType::RedDwarf, false, 1.0, None);
        let flaring = StellarFlareState {
            current_flare_intensity: 1.5,
            ..default()
        };
        let active =
            compute_dynamic_star_light_with_flares(BodyType::RedDwarf, false, 1.0, Some(&flaring));
        assert!(
            active.1 > quiet.1 * 2.5,
            "Superflare must boost scene PointLight intensity"
        );
        let q_lin = LinearRgba::from(quiet.0);
        let a_lin = LinearRgba::from(active.0);
        assert!(
            a_lin.blue > q_lin.blue,
            "Superflare must shift PointLight toward blue-white continuum"
        );
    }
}
