//! Surface Heating / Cooling Laser Tool (Phase 2).
//!
//! Allows the player to aim a high-energy thermal beam (or cryogenic cooling beam) directly
//! at the selected world to melt ice caps, boil oceans into steam, induce magma oceans, or
//! freeze temperate worlds into Snowball states in real time.

use bevy::prelude::*;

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
}

impl Default for SurfaceLaserState {
    fn default() -> Self {
        Self {
            active: false,
            cooling_mode: false,
            power_tw: 2.5e6,
        }
    }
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
    let rate_k_per_s = ((power_tw.max(1.0) / 1.0e5).ln().max(0.5) * 42.0).clamp(15.0, 450.0);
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

/// Renders the glowing Surface Heating / Cooling Laser beam and hotspot flare onto the selected world.
pub fn draw_surface_laser_gizmo_system(
    mut gizmos: Gizmos,
    laser: Option<Res<SurfaceLaserState>>,
    player_state: Option<Res<PlayerInteractionState>>,
    origin: Option<Res<RenderOrigin>>,
    sim_cfg: Res<SimulationConfig>,
    camera_q: Query<&Transform, With<Camera3d>>,
    targets: Query<(&CelestialBody, &SimPosition, &Radius)>,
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
    let (Ok(cam_tf), Ok((body, pos, rad))) = (camera_q.single(), targets.get(target_ent)) else {
        return;
    };
    if body.body_type.is_star_or_remnant() {
        return;
    }
    let render_origin = origin.as_deref().copied().unwrap_or_default();
    let target_pt = render_origin.to_render(pos.0);
    let vis_r = sim_cfg.calc_visual_radius_for_type(rad.0, body.body_type);
    let to_cam = (cam_tf.translation - target_pt).normalize_or_zero();
    let surface_hit = target_pt + to_cam * vis_r;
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
