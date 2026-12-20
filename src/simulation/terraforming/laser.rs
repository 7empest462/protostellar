//! Surface Heating / Cooling Laser Tool (Phase 2).
//!
//! Allows the player to aim a high-energy thermal beam (or cryogenic cooling beam) directly
//! at the selected world to melt ice caps, boil oceans into steam, induce magma oceans, or
//! freeze temperate worlds into Snowball states in real time.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::game::ui::surface_painter_panel::{
    ray_sphere_hit_normal, world_normal_to_surface_grid_cell,
};
use crate::rendering::materials::PlanetMaterial;
use crate::rendering::origin::RenderOrigin;
use crate::simulation::components::{
    CelestialBody, ClimateRegime, PlanetaryClimate, Radius, SimPosition, Temperature,
    VolatileInventory,
};
use crate::simulation::resources::{PlayerInteractionState, SimulationConfig};

/// Live state for the interactive Surface Heating / Cooling Laser beam.
#[derive(Resource, Debug, Clone)]
pub struct SurfaceLaserState {
    pub active: bool,
    /// `false` = Heating Laser (amber-red), `true` = Cooling Beam (ice-cyan).
    pub cooling_mode: bool,
    /// Beam power in terawatts (`TW`), controlling heating/cooling rate.
    pub power_tw: f64,
    /// Last targeted `(lat_idx, lon_idx)` on the selected globe when aiming with the mouse cursor.
    pub hit_cell: Option<(usize, usize)>,
}

impl Default for SurfaceLaserState {
    fn default() -> Self {
        Self {
            active: false,
            cooling_mode: false,
            power_tw: 2.5e6,
            hit_cell: None,
        }
    }
}

/// Returns the laser's thermal heating/cooling rate in Kelvin per real-time second.
#[must_use]
pub fn laser_thermal_rate_k_per_s(power_tw: f64) -> f64 {
    ((power_tw.max(1.0) / 1.0e5).ln().max(0.5) * 42.0).clamp(15.0, 450.0)
}

/// Formats a concise live rate and phase-transition ETA readout for the Active Tool Banner
/// (e.g., `215 K (+135 K/s · Melt in 1s)` or `420 K (-135 K/s · Freeze in 1s)`).
#[must_use]
pub fn format_laser_progress_readout(temp_k: f64, power_tw: f64, cooling_mode: bool) -> String {
    let rate = laser_thermal_rate_k_per_s(power_tw);
    let sign = if cooling_mode { "-" } else { "+" };
    let milestone = if cooling_mode {
        if temp_k > 1500.0 {
            let eta = ((temp_k - 1500.0) / rate).ceil() as u64;
            format!("Crust in {eta}s")
        } else if temp_k > 273.15 {
            let eta = ((temp_k - 273.15) / rate).ceil() as u64;
            format!("Freeze in {eta}s")
        } else if temp_k > 100.0 {
            let eta = ((temp_k - 100.0) / rate).ceil() as u64;
            format!("Cryo in {eta}s")
        } else {
            "Deep Freeze".to_string()
        }
    } else if temp_k < 273.15 {
        let eta = ((273.15 - temp_k) / rate).ceil() as u64;
        format!("Melt in {eta}s")
    } else if temp_k < 373.15 {
        let eta = ((373.15 - temp_k) / rate).ceil() as u64;
        format!("Boil in {eta}s")
    } else if temp_k < 1500.0 {
        let eta = ((1500.0 - temp_k) / rate).ceil() as u64;
        format!("Magma in {eta}s")
    } else {
        "Molten!".to_string()
    };
    format!("{temp_k:.0} K ({sign}{rate:.0} K/s · {milestone})")
}

/// Applies one real-time step of the Surface Heating / Cooling Laser to a target body's
/// temperature, climate regime, and volatile ocean inventory.
pub fn apply_laser_thermal_pulse(
    temp: &mut Temperature,
    opt_climate: Option<&mut PlanetaryClimate>,
    opt_volatiles: Option<&mut VolatileInventory>,
    power_tw: f64,
    cooling_mode: bool,
    dt_secs: f32,
) {
    if !dt_secs.is_finite() || dt_secs <= 0.0 {
        return;
    }
    let dt = f64::from(dt_secs.clamp(0.0, 0.25));
    let rate_k_per_s = laser_thermal_rate_k_per_s(power_tw);
    let delta_k = if cooling_mode {
        -rate_k_per_s * dt
    } else {
        rate_k_per_s * dt
    };

    temp.0 = (temp.0 + delta_k).clamp(35.0, 4500.0);

    if let Some(climate) = opt_climate {
        climate.surface_temperature_k =
            (climate.surface_temperature_k + delta_k as f32).clamp(35.0, 4500.0);
        if climate.surface_temperature_k >= 373.0 {
            climate.climate_regime = ClimateRegime::RunawayVenusian;
            climate.polar_ice_cap_latitude_deg = 90.0;
        } else if climate.surface_temperature_k <= 245.0 {
            climate.climate_regime = ClimateRegime::SnowballIceAge;
            climate.polar_ice_cap_latitude_deg =
                (climate.polar_ice_cap_latitude_deg - 18.0 * dt as f32).max(0.0);
        } else {
            climate.climate_regime = ClimateRegime::TemperateHabitable;
            climate.polar_ice_cap_latitude_deg = (climate.polar_ice_cap_latitude_deg
                + if cooling_mode { -8.0 } else { 10.0 } * dt as f32)
                .clamp(10.0, 88.0);
        }
    }

    if let Some(vol) = opt_volatiles
        && !cooling_mode
        && temp.0 > 370.0
    {
        let evap = (0.08 * dt as f32).min(vol.ocean_coverage_frac);
        vol.ocean_coverage_frac = (vol.ocean_coverage_frac - evap).max(0.0);
        vol.delivered_water_m_earth = (vol.delivered_water_m_earth * (1.0 - 0.04 * dt)).max(0.0);
        vol.atmospheric_pressure_bar = (vol.atmospheric_pressure_bar + evap * 2.5).min(120.0);
    }
}

/// ECS system firing the active Surface Laser onto the currently selected non-star body.
pub fn update_surface_laser_system(
    time: Res<Time>,
    laser: Option<Res<SurfaceLaserState>>,
    player_state: Option<Res<PlayerInteractionState>>,
    mut targets: Query<(
        &CelestialBody,
        &mut Temperature,
        Option<&mut PlanetaryClimate>,
        Option<&mut VolatileInventory>,
    )>,
) {
    let Some(laser) = laser else {
        return;
    };
    if !laser.active {
        return;
    }
    let Some(target_ent) = player_state.as_deref().and_then(|p| p.selected_entity) else {
        return;
    };
    if let Ok((body, mut temp, opt_clim, opt_vol)) = targets.get_mut(target_ent)
        && !body.body_type.is_star_or_remnant()
    {
        apply_laser_thermal_pulse(
            &mut temp,
            opt_clim.map(Mut::into_inner),
            opt_vol.map(Mut::into_inner),
            laser.power_tw,
            laser.cooling_mode,
            time.delta_secs(),
        );
    }
}

/// Renders the glowing Surface Heating / Cooling Laser beam and hotspot flare onto the selected
/// world, aiming at the exact 3D cursor spot on the planet surface when hovered and recording
/// `(lat_idx, lon_idx)` so the beam carves live magma/ice tracks across the rotating globe.
#[allow(
    clippy::too_many_arguments,
    reason = "Raycasts cursor onto selected planet sphere for aimed laser rendering and surface grid scarring"
)]
pub fn draw_surface_laser_gizmo_system(
    mut gizmos: Gizmos,
    mut laser: Option<ResMut<SurfaceLaserState>>,
    player_state: Option<Res<PlayerInteractionState>>,
    origin: Option<Res<RenderOrigin>>,
    sim_cfg: Res<SimulationConfig>,
    materials: Option<Res<Assets<PlanetMaterial>>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    camera_q: Query<(&Camera, &GlobalTransform, &Transform), With<Camera3d>>,
    targets: Query<(
        &CelestialBody,
        &SimPosition,
        &Radius,
        Option<&MeshMaterial3d<PlanetMaterial>>,
    )>,
) {
    let Some(ref mut laser) = laser else {
        return;
    };
    if !laser.active {
        laser.hit_cell = None;
        return;
    }
    let Some(target_ent) = player_state.as_deref().and_then(|p| p.selected_entity) else {
        laser.hit_cell = None;
        return;
    };
    let (Ok((camera, cam_gtf, cam_tf)), Ok((body, pos, rad, opt_mat))) =
        (camera_q.single(), targets.get(target_ent))
    else {
        return;
    };
    if body.body_type.is_star_or_remnant() {
        laser.hit_cell = None;
        return;
    }
    let render_origin = origin.as_deref().copied().unwrap_or_default();
    let target_pt = render_origin.to_render(pos.0);
    let vis_r = sim_cfg.calc_visual_radius_for_type(rad.0, body.body_type);

    let cursor_hit_norm = windows
        .single()
        .ok()
        .and_then(Window::cursor_position)
        .and_then(|cursor| camera.viewport_to_world(cam_gtf, cursor).ok())
        .and_then(|ray| ray_sphere_hit_normal(ray.origin, *ray.direction, target_pt, vis_r));

    let hit_norm =
        cursor_hit_norm.unwrap_or_else(|| (cam_tf.translation - target_pt).normalize_or_zero());
    let (spin_axis, spin_angle) = opt_mat
        .and_then(|mh| materials.as_deref().and_then(|ms| ms.get(&mh.0)))
        .map_or((Vec3::Y, 0.0_f32), |m| {
            (
                m.extension.uniforms.spin_axis.truncate(),
                m.extension.uniforms.spin_angle,
            )
        });
    laser.hit_cell = Some(world_normal_to_surface_grid_cell(
        hit_norm, spin_axis, spin_angle,
    ));

    let surface_hit = target_pt + hit_norm * vis_r;
    let emitter = cam_tf.translation + cam_tf.right() * 0.25 - cam_tf.up() * 0.18;

    let (core_col, halo_col) = if laser.cooling_mode {
        (
            Color::srgba(0.45, 0.95, 1.0, 0.95),
            Color::srgba(0.15, 0.65, 1.0, 0.45),
        )
    } else {
        (
            Color::srgba(1.0, 0.55, 0.18, 0.95),
            Color::srgba(1.0, 0.22, 0.08, 0.45),
        )
    };
    gizmos.line(emitter, surface_hit, core_col);
    gizmos.sphere(
        Isometry3d::from_translation(surface_hit),
        (vis_r * 0.16).max(0.002),
        halo_col,
    );
}
