//! Circumstellar Habitable Zone (HZ) and Volatile Frost Line rendering.
//!
//! Evaluates the host star's effective bolometric luminosity and dynamically computes:
//! - Conservative Habitable Zone (Runaway Greenhouse to Maximum Greenhouse: 0.95 - 1.67 sqrt(L) AU)
//! - Optimistic Habitable Zone (Recent Venus to Early Mars: 0.75 - 1.77 sqrt(L) AU)
//! - Water Ice Snow Line / Frost Line (~170 K volatile condensation boundary: 2.70 sqrt(L) AU)
//! - Volatile Sublimation / Soot Line (0.20 sqrt(L) AU)

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

use bevy::prelude::*;

use crate::simulation::components::{
    CentralStar, Luminosity, Mass, Radius, SimPosition, Temperature,
};
use crate::simulation::resources::{
    DiagnosticOverlayMode, HabitableZoneConfig, OrbitVisualizationMode, PlayerInteractionState,
};
use crate::utils::constants::SOLAR_RADIUS_AU;

pub type StarHabitableZoneQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimPosition,
        &'static Mass,
        Option<&'static Luminosity>,
        Option<&'static Temperature>,
        Option<&'static Radius>,
    ),
    With<CentralStar>,
>;

/// Calculates the stellar bolometric luminosity relative to the Sun ($L / L_\odot$).
pub fn compute_effective_luminosity(
    star_mass_solar: f64,
    opt_lum: Option<&Luminosity>,
    opt_temp: Option<&Temperature>,
    opt_rad: Option<&Radius>,
) -> f32 {
    if let Some(lum) = opt_lum {
        return (lum.0 as f32).max(1e-5);
    }

    if let (Some(temp), Some(rad)) = (opt_temp, opt_rad) {
        let t_ratio = (temp.0 / 5778.0) as f32;
        let r_solar = (rad.0 / SOLAR_RADIUS_AU) as f32;
        return (r_solar * r_solar * t_ratio.powi(4)).clamp(1e-5, 1e7);
    }

    // Standard main-sequence mass-luminosity fallback: L ~ M^3.5
    (star_mass_solar as f32)
        .max(0.01)
        .powf(3.5)
        .clamp(1e-5, 1e7)
}

/// Renders the circumstellar habitable zone and volatile snow line guides around the host star.
pub fn draw_circumstellar_habitable_zone_and_frost_lines(
    gizmos: &mut Gizmos,
    star_pos: Vec3,
    star_mass_solar: f64,
    opt_lum: Option<&Luminosity>,
    opt_temp: Option<&Temperature>,
    opt_rad: Option<&Radius>,
    hz_config: &HabitableZoneConfig,
    overlay_mode: DiagnosticOverlayMode,
) {
    if !hz_config.is_enabled || overlay_mode == DiagnosticOverlayMode::Hidden {
        return;
    }

    let lum = compute_effective_luminosity(star_mass_solar, opt_lum, opt_temp, opt_rad);
    // Kopparapu et al. (2013) spectral-type correction: cooler M-dwarf IR shifts HZ outward
    // relative to pure sqrt(L); hotter F-star UV/blue shifts HZ slightly inward.
    let t_eff = opt_temp.map_or(5778.0_f32, |t| (t.0 as f32).clamp(2600.0, 7200.0));
    let t_diff = t_eff - 5780.0;
    let s_eff_runaway = (1.107 + 1.332e-4 * t_diff + 1.580e-8 * t_diff * t_diff).clamp(0.45, 2.2);
    let spectral_scale = (1.107 / s_eff_runaway).sqrt().clamp(0.75, 1.45);
    let scale = lum.sqrt() * spectral_scale;

    let ring_rot = Quat::from_rotation_x(FRAC_PI_2);

    // 1. Conservative Habitable Zone Band (0.95 to 1.67 sqrt(L) AU)
    draw_conservative_habitable_zone(gizmos, star_pos, ring_rot, scale);

    // 2. Optimistic Habitable Zone Shelves (0.75-0.95 and 1.67-1.77 sqrt(L) AU)
    draw_optimistic_habitable_shelves(gizmos, star_pos, ring_rot, scale);

    // 3. Water Ice Snow Line / Frost Line (2.70 sqrt(L) AU)
    draw_water_ice_snow_line(gizmos, star_pos, ring_rot, scale);

    // 4. Inner Scorching / Volatile Sublimation Line (0.20 sqrt(L) AU)
    let r_soot = 0.20 * scale;
    let cb_safe = crate::game::ui::settings_panel::is_colorblind_safe_overlays_enabled();
    let soot_color = if cb_safe {
        Color::srgba(0.90, 0.62, 0.00, 0.28)
    } else {
        Color::srgba(1.00, 0.40, 0.15, 0.22)
    };
    gizmos
        .circle(Isometry3d::new(star_pos, ring_rot), r_soot, soot_color)
        .resolution(128);
}

fn draw_conservative_habitable_zone(
    gizmos: &mut Gizmos,
    star_pos: Vec3,
    ring_rot: Quat,
    scale: f32,
) {
    let cb_safe = crate::game::ui::settings_panel::is_colorblind_safe_overlays_enabled();
    // Stepped concentric high-res rings forming a translucent observatory annular band.
    // In Colorblind-Safe mode, swaps red/green pairs to Okabe-Ito sky-blue (#56B4E9).
    let steps = if cb_safe {
        [
            (0.95, Color::srgba(0.34, 0.71, 0.91, 0.28)),
            (1.07, Color::srgba(0.34, 0.74, 0.94, 0.24)),
            (1.20, Color::srgba(0.38, 0.78, 0.96, 0.28)),
            (1.35, Color::srgba(0.32, 0.72, 0.92, 0.24)),
            (1.50, Color::srgba(0.26, 0.66, 0.88, 0.22)),
            (1.67, Color::srgba(0.20, 0.60, 0.85, 0.26)),
        ]
    } else {
        [
            (0.95, Color::srgba(0.20, 0.90, 0.45, 0.26)),
            (1.07, Color::srgba(0.22, 0.94, 0.50, 0.22)),
            (1.20, Color::srgba(0.25, 0.98, 0.55, 0.26)),
            (1.35, Color::srgba(0.20, 0.92, 0.52, 0.22)),
            (1.50, Color::srgba(0.15, 0.86, 0.58, 0.20)),
            (1.67, Color::srgba(0.10, 0.80, 0.62, 0.24)),
        ]
    };

    for (fraction, color) in steps {
        let r = fraction * scale;
        gizmos
            .circle(Isometry3d::new(star_pos, ring_rot), r, color)
            .resolution(128);
    }
}

fn draw_optimistic_habitable_shelves(
    gizmos: &mut Gizmos,
    star_pos: Vec3,
    ring_rot: Quat,
    scale: f32,
) {
    // Recent Venus inner optimistic boundary (0.75 - 0.95)
    let r_opt_in = 0.75 * scale;
    gizmos
        .circle(
            Isometry3d::new(star_pos, ring_rot),
            r_opt_in,
            Color::srgba(0.85, 0.90, 0.25, 0.18),
        )
        .resolution(128);

    // Early Mars outer optimistic boundary (1.67 - 1.77)
    let r_opt_out = 1.77 * scale;
    gizmos
        .circle(
            Isometry3d::new(star_pos, ring_rot),
            r_opt_out,
            Color::srgba(0.20, 0.75, 0.92, 0.18),
        )
        .resolution(128);
}

fn draw_water_ice_snow_line(gizmos: &mut Gizmos, star_pos: Vec3, ring_rot: Quat, scale: f32) {
    let r_snow = 2.70 * scale;

    // Double concentric high-res frosty cyan hairline ring
    gizmos
        .circle(
            Isometry3d::new(star_pos, ring_rot),
            r_snow,
            Color::srgba(0.42, 0.86, 1.00, 0.42),
        )
        .resolution(128);
    gizmos
        .circle(
            Isometry3d::new(star_pos, ring_rot),
            r_snow * 1.012,
            Color::srgba(0.55, 0.90, 1.00, 0.22),
        )
        .resolution(128);

    // Fine radial vernier ticks along the frost line
    let tick_length = (0.045 * scale).clamp(0.025, 0.55);
    for k in 0..8 {
        let angle = (k as f32) * FRAC_PI_4;
        let dir_x = angle.cos();
        let dir_z = angle.sin();

        let pt_inner = star_pos + Vec3::new(dir_x * r_snow, 0.0, dir_z * r_snow);
        let pt_outer = star_pos
            + Vec3::new(
                dir_x * (r_snow + tick_length),
                0.0,
                dir_z * (r_snow + tick_length),
            );

        gizmos.line(pt_inner, pt_outer, Color::srgba(0.65, 0.92, 1.00, 0.48));
    }
}

/// Dedicated Bevy render system for circumstellar habitable zones and snow lines.
pub fn draw_habitable_zone_gizmos(
    mut gizmos: Gizmos,
    hz_config: Res<HabitableZoneConfig>,
    player_state: Res<PlayerInteractionState>,
    camera_query: Query<&crate::rendering::camera::PanOrbitCamera>,
    star_query: StarHabitableZoneQuery<'_, '_>,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
    scenario_state: Option<Res<crate::simulation::scenarios::ActiveScenarioState>>,
) {
    if !hz_config.is_enabled
        || player_state.overlay_mode == DiagnosticOverlayMode::Hidden
        || player_state.orbit_mode == OrbitVisualizationMode::Off
        || camera_query.iter().any(|c| c.surface_horizon_mode)
        || scenario_state.as_deref().is_some_and(|s| {
            matches!(
                s.current_preset,
                crate::simulation::scenarios::ScenarioPreset::BigBangCosmology
                    | crate::simulation::scenarios::ScenarioPreset::FirstGalaxies
                    | crate::simulation::scenarios::ScenarioPreset::GlobularClusterCoreCollapse
                    | crate::simulation::scenarios::ScenarioPreset::DegenerateBlackHoleEra
            )
        })
    {
        return;
    }

    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    for (s_pos, s_mass, opt_lum, opt_temp, opt_rad) in star_query.iter() {
        let star_pos = origin.to_render(s_pos.0);
        draw_circumstellar_habitable_zone_and_frost_lines(
            &mut gizmos,
            star_pos,
            s_mass.0,
            opt_lum,
            opt_temp,
            opt_rad,
            &hz_config,
            player_state.overlay_mode,
        );
    }
}
