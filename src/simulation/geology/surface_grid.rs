//! 2D Planetary Surface Grid: Local Heat Diffusion, Impact Magma Scars & Surface Painting (Phase 3).
//!
//! Models a lightweight `32 × 16` (`512`-cell) equirectangular planetary surface per solid world
//! tracking per-cell elevation, temperature, liquid ocean depth, ice sheet thickness, and
//! localized impact/laser magma scars with 4-neighbor spherical thermal diffusion.

use std::fmt::Write as _;

use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::game::ui::NotificationToast;
use crate::simulation::components::{
    BodyType, CelestialBody, CentralStar, Luminosity, PlanetaryClimate, SimPosition, SpinState,
    Temperature, VolatileInventory,
};
use crate::simulation::resources::{PlayerInteractionState, SimTime, TimeWarp};
use crate::simulation::terraforming::SurfaceLaserState;

pub const SURFACE_GRID_LON: usize = 32;
pub const SURFACE_GRID_LAT: usize = 16;
pub const SURFACE_GRID_CELLS: usize = SURFACE_GRID_LON * SURFACE_GRID_LAT;

/// Single cell on a planet's `32 × 16` equirectangular surface grid.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SurfaceCell {
    /// Elevation relative to mean datum in km (`-10.0..=15.0`).
    pub elevation_km: f32,
    /// Local surface temperature in Kelvin (`35.0..=4500.0`).
    pub temperature_k: f32,
    /// Liquid ocean column depth in km (`0.0..=20.0`).
    pub water_depth_km: f32,
    /// Surface ice-sheet thickness in km (`0.0..=15.0`).
    pub ice_thickness_km: f32,
    /// Localized molten crust / impact scar glow (`0.0..=1.0`).
    pub magma_heat: f32,
    /// User-painted overlay blend weight (`0.0` = untouched procedural terrain, `1.0` = painted).
    #[serde(default)]
    pub paint_mask: f32,
}

impl Default for SurfaceCell {
    fn default() -> Self {
        Self {
            elevation_km: 0.0,
            temperature_k: 288.0,
            water_depth_km: 0.0,
            ice_thickness_km: 0.0,
            magma_heat: 0.0,
            paint_mask: 0.0,
        }
    }
}

/// Interactive planetary surface painting brush modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SurfacePaintBrush {
    #[default]
    AddWater,
    RaiseLand,
    LowerBasin,
    HeatMagma,
    FreezeIce,
    Erase,
}

impl SurfacePaintBrush {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::AddWater => "Add Water",
            Self::RaiseLand => "Raise Continent",
            Self::LowerBasin => "Carve Basin",
            Self::HeatMagma => "Scorch Magma",
            Self::FreezeIce => "Freeze Ice",
            Self::Erase => "Erase (Procedural)",
        }
    }

    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::AddWater => Self::RaiseLand,
            Self::RaiseLand => Self::LowerBasin,
            Self::LowerBasin => Self::HeatMagma,
            Self::HeatMagma => Self::FreezeIce,
            Self::FreezeIce => Self::Erase,
            Self::Erase => Self::AddWater,
        }
    }
}

/// Global resource holding the active surface painting brush selection.
#[derive(Resource, Debug, Clone)]
pub struct SurfaceBrushState {
    pub active_brush: SurfacePaintBrush,
    pub brush_radius_cells: usize,
    pub stroke_counter: usize,
}

impl Default for SurfaceBrushState {
    fn default() -> Self {
        Self {
            active_brush: SurfacePaintBrush::AddWater,
            brush_radius_cells: 2,
            stroke_counter: 0,
        }
    }
}

/// Request event to apply a surface paint brush stroke to a target world's 2D grid.
#[derive(Message, Debug, Clone, Copy)]
pub struct ApplySurfaceBrushEvent {
    pub target: Entity,
    pub lat_idx: usize,
    pub lon_idx: usize,
    pub brush: SurfacePaintBrush,
    pub radius_cells: usize,
}

/// Per-planet `32 × 16` equirectangular surface grid component.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanetarySurfaceGrid {
    pub cells: Vec<SurfaceCell>,
    #[serde(default)]
    pub last_impact_count: u32,
    /// Monotonically incremented whenever user painting or presets modify cells so the GPU
    /// `32 × 16` surface paint texture re-uploads cleanly on demand.
    #[serde(default)]
    pub paint_revision: u64,
}

impl Default for PlanetarySurfaceGrid {
    fn default() -> Self {
        Self {
            cells: vec![SurfaceCell::default(); SURFACE_GRID_CELLS],
            last_impact_count: 0,
            paint_revision: 0,
        }
    }
}

#[inline]
fn cell_index(lat: usize, lon: usize) -> usize {
    lat.min(SURFACE_GRID_LAT - 1) * SURFACE_GRID_LON + (lon % SURFACE_GRID_LON)
}

#[inline]
fn cell_latitude_rad(lat: usize) -> f32 {
    let frac = (lat as f32 + 0.5) / (SURFACE_GRID_LAT as f32);
    (frac - 0.5) * std::f32::consts::PI
}

impl PlanetarySurfaceGrid {
    /// Seeds a deterministic `32 × 16` continental/oceanic grid matching a world's climate & ocean fraction.
    #[must_use]
    pub fn seed_from_world(seed: u64, base_temp_k: f32, ocean_frac: f32) -> Self {
        let mut cells = Vec::with_capacity(SURFACE_GRID_CELLS);
        let phase_a = ((seed & 0xFFFF) as f32 / 65535.0) * std::f32::consts::TAU;
        let phase_b = (((seed >> 16) & 0xFFFF) as f32 / 65535.0) * std::f32::consts::TAU;
        let sea_level = (ocean_frac.clamp(0.0, 1.0) - 0.5) * 8.0;

        for lat in 0..SURFACE_GRID_LAT {
            let phi = cell_latitude_rad(lat);
            let cos_lat = phi.cos().max(0.12);
            let lat_temp = (base_temp_k + (cos_lat - 0.65) * 58.0).clamp(35.0, 3500.0);
            for lon in 0..SURFACE_GRID_LON {
                let theta = (lon as f32 / SURFACE_GRID_LON as f32) * std::f32::consts::TAU;
                let elev = 3.2 * (theta * 2.0 + phase_a).sin() * phi.cos()
                    + 2.0 * (theta * 3.0 - phase_b).cos() * (phi * 2.0).cos()
                    + 1.1 * (theta + phi * 3.0 + phase_a).sin();
                let (water, ice) = if elev < sea_level && ocean_frac > 0.01 {
                    let depth = (sea_level - elev).clamp(0.2, 8.0);
                    if lat_temp < 268.0 {
                        (0.0, depth * 0.7)
                    } else {
                        (depth, 0.0)
                    }
                } else if lat_temp < 262.0 && ocean_frac > 0.05 {
                    (0.0, 0.8)
                } else {
                    (0.0, 0.0)
                };
                cells.push(SurfaceCell {
                    elevation_km: elev.clamp(-10.0, 15.0),
                    temperature_k: lat_temp,
                    water_depth_km: water,
                    ice_thickness_km: ice,
                    magma_heat: if lat_temp > 1100.0 { 0.85 } else { 0.0 },
                    paint_mask: 0.0,
                });
            }
        }
        Self {
            cells,
            last_impact_count: 0,
            paint_revision: 0,
        }
    }

    fn for_each_disk_cell(
        &mut self,
        lat_idx: usize,
        lon_idx: usize,
        radius: isize,
        mut apply: impl FnMut(&mut SurfaceCell, f32),
    ) {
        let c_lat = lat_idx.min(SURFACE_GRID_LAT - 1);
        let c_lon = lon_idx % SURFACE_GRID_LON;
        let max_d = radius as f32 + 0.25;

        for dlat in -radius..=radius {
            let Some(lat) = c_lat.checked_add_signed(dlat) else {
                continue;
            };
            if lat >= SURFACE_GRID_LAT {
                continue;
            }
            for dlon in -radius..=radius {
                let dist = ((dlat * dlat + dlon * dlon) as f32).sqrt();
                if dist > max_d {
                    continue;
                }
                let lon = (c_lon + SURFACE_GRID_LON)
                    .checked_add_signed(dlon)
                    .map_or(c_lon, |v| v % SURFACE_GRID_LON);
                if let Some(cell) = self.cells.get_mut(cell_index(lat, lon)) {
                    apply(cell, dist);
                }
            }
        }
    }

    /// Carves an impact crater and deposits a localized glowing magma scar at `(lat_idx, lon_idx)`.
    pub fn apply_impact_scar(&mut self, lat_idx: usize, lon_idx: usize, energy_norm: f32) {
        let e = energy_norm.clamp(0.1, 2.0);
        let radius = if e > 1.0 { 3_isize } else { 2_isize };
        let denom = radius as f32 + 0.5;
        self.for_each_disk_cell(lat_idx, lon_idx, radius, |cell, dist| {
            let falloff = (1.0 - dist / denom).clamp(0.0, 1.0);
            if dist <= 1.1 {
                cell.elevation_km = (cell.elevation_km - 3.2 * e * falloff).clamp(-10.0, 15.0);
            } else {
                cell.elevation_km = (cell.elevation_km + 1.1 * e * falloff).clamp(-10.0, 15.0);
            }
            cell.temperature_k = (cell.temperature_k + 1250.0 * e * falloff).clamp(35.0, 4500.0);
            cell.magma_heat = (cell.magma_heat + 0.95 * e * falloff).clamp(0.0, 1.0);
            cell.ice_thickness_km = (cell.ice_thickness_km * (1.0 - falloff)).max(0.0);
            if cell.temperature_k > 390.0 {
                cell.water_depth_km = (cell.water_depth_km * (1.0 - 0.7 * falloff)).max(0.0);
            }
        });
    }

    /// Paints a surface brush stroke centered at `(lat_idx, lon_idx)`.
    pub fn paint_brush(
        &mut self,
        lat_idx: usize,
        lon_idx: usize,
        brush: SurfacePaintBrush,
        radius_cells: usize,
    ) {
        let r = isize::try_from(radius_cells.min(4)).unwrap_or(1);
        let denom = r as f32 + 0.6;
        self.for_each_disk_cell(lat_idx, lon_idx, r, |cell, dist| {
            let w = (1.0 - dist / denom).clamp(0.25, 1.0);
            if brush == SurfacePaintBrush::Erase {
                cell.paint_mask = 0.0;
                return;
            }
            cell.paint_mask = 1.0;
            match brush {
                SurfacePaintBrush::AddWater => {
                    cell.water_depth_km = (cell.water_depth_km + 2.4 * w).min(20.0);
                    cell.elevation_km = (cell.elevation_km - 0.4 * w).max(-10.0);
                    cell.ice_thickness_km = (cell.ice_thickness_km - 1.2 * w).max(0.0);
                    cell.magma_heat = (cell.magma_heat - 0.5 * w).max(0.0);
                }
                SurfacePaintBrush::RaiseLand => {
                    cell.elevation_km = (cell.elevation_km + 2.8 * w).min(15.0);
                    cell.water_depth_km = (cell.water_depth_km - 2.4 * w).max(0.0);
                }
                SurfacePaintBrush::LowerBasin => {
                    cell.elevation_km = (cell.elevation_km - 2.8 * w).max(-10.0);
                }
                SurfacePaintBrush::HeatMagma => {
                    cell.temperature_k = (cell.temperature_k + 650.0 * w).min(4500.0);
                    cell.magma_heat = (cell.magma_heat + 0.85 * w).min(1.0);
                    cell.ice_thickness_km = (cell.ice_thickness_km - 2.0 * w).max(0.0);
                    cell.water_depth_km = (cell.water_depth_km - 1.5 * w).max(0.0);
                }
                SurfacePaintBrush::FreezeIce => {
                    cell.temperature_k = (cell.temperature_k - 140.0 * w).max(40.0);
                    cell.ice_thickness_km = (cell.ice_thickness_km + 1.8 * w).min(15.0);
                    cell.magma_heat = 0.0;
                }
                SurfacePaintBrush::Erase => {}
            }
        });
        self.paint_revision = self.paint_revision.wrapping_add(1).max(1);
    }

    /// Steps 2D spherical heat diffusion, radiative equilibrium, magma cooling, and water/ice phase changes.
    pub fn step_surface_grid(
        &mut self,
        insolation_earth: f32,
        greenhouse_k: f32,
        obliquity_deg: f32,
        dt_yr: f32,
    ) {
        if !dt_yr.is_finite() || dt_yr <= 0.0 || self.cells.len() != SURFACE_GRID_CELLS {
            return;
        }
        let dt = dt_yr.clamp(1e-6, 10.0);
        let diff_k = (dt * 0.35).clamp(0.0, 0.20);
        let rad_k = (dt * 0.08).clamp(0.0, 0.25);
        let magma_decay = (-dt * 0.18).exp();
        let obliq_smooth = (obliquity_deg.clamp(0.0, 90.0) / 90.0) * 0.25;

        let prev_temps: Vec<f32> = self.cells.iter().map(|c| c.temperature_k).collect();

        for lat in 0..SURFACE_GRID_LAT {
            let phi = cell_latitude_rad(lat);
            let lat_weight = (phi.cos() * (1.0 - obliq_smooth) + obliq_smooth).clamp(0.18, 1.0);
            let lat_n = lat.saturating_sub(1);
            let lat_s = (lat + 1).min(SURFACE_GRID_LAT - 1);

            for lon in 0..SURFACE_GRID_LON {
                let idx = cell_index(lat, lon);
                let lon_w = (lon + SURFACE_GRID_LON - 1) % SURFACE_GRID_LON;
                let lon_e = (lon + 1) % SURFACE_GRID_LON;

                let avg_nbr = 0.25
                    * (prev_temps
                        .get(cell_index(lat_n, lon))
                        .copied()
                        .unwrap_or(288.0)
                        + prev_temps
                            .get(cell_index(lat_s, lon))
                            .copied()
                            .unwrap_or(288.0)
                        + prev_temps
                            .get(cell_index(lat, lon_w))
                            .copied()
                            .unwrap_or(288.0)
                        + prev_temps
                            .get(cell_index(lat, lon_e))
                            .copied()
                            .unwrap_or(288.0));

                let Some(cell) = self.cells.get_mut(idx) else {
                    continue;
                };
                let albedo = if cell.ice_thickness_km > 0.1 {
                    0.62
                } else if cell.water_depth_km > 0.1 {
                    0.12
                } else {
                    0.30
                };
                let local_eq = (278.5
                    * (insolation_earth.max(1e-4) * lat_weight * (1.0 - albedo) / 0.70).powf(0.25)
                    + greenhouse_k)
                    .clamp(35.0, 3500.0);

                let diffused = cell.temperature_k + (avg_nbr - cell.temperature_k) * diff_k;
                cell.temperature_k = (diffused + (local_eq - diffused) * rad_k).clamp(35.0, 4500.0);
                cell.magma_heat = (cell.magma_heat * magma_decay).clamp(0.0, 1.0);

                // Local water <-> ice phase transition
                if cell.temperature_k < 270.0 && cell.water_depth_km > 0.01 {
                    let freeze = (cell.water_depth_km * (dt * 0.25).clamp(0.0, 0.5))
                        .min(cell.water_depth_km);
                    cell.water_depth_km -= freeze;
                    cell.ice_thickness_km = (cell.ice_thickness_km + freeze).min(15.0);
                } else if cell.temperature_k > 276.0 && cell.ice_thickness_km > 0.01 {
                    let melt = (cell.ice_thickness_km * (dt * 0.25).clamp(0.0, 0.5))
                        .min(cell.ice_thickness_km);
                    cell.ice_thickness_km -= melt;
                    cell.water_depth_km = (cell.water_depth_km + melt).min(20.0);
                } else if cell.temperature_k > 378.0 && cell.water_depth_km > 0.01 {
                    cell.water_depth_km =
                        (cell.water_depth_km * (1.0 - (dt * 0.15).min(0.4))).max(0.0);
                }
            }
        }
    }

    #[must_use]
    pub fn mean_temperature_k(&self) -> f32 {
        if self.cells.is_empty() {
            return 288.0;
        }
        self.cells.iter().map(|c| c.temperature_k).sum::<f32>() / (self.cells.len() as f32)
    }

    fn cell_fraction_matching(&self, pred: impl Fn(&SurfaceCell) -> bool) -> f32 {
        if self.cells.is_empty() {
            return 0.0;
        }
        let matched = self.cells.iter().filter(|c| pred(c)).count();
        matched as f32 / self.cells.len() as f32
    }

    #[must_use]
    pub fn ocean_coverage_frac(&self) -> f32 {
        self.cell_fraction_matching(|c| c.water_depth_km > 0.08)
    }

    #[must_use]
    pub fn ice_coverage_frac(&self) -> f32 {
        self.cell_fraction_matching(|c| c.ice_thickness_km > 0.08)
    }

    #[must_use]
    pub fn max_magma_heat(&self) -> f32 {
        self.cells
            .iter()
            .map(|c| c.magma_heat)
            .fold(0.0_f32, f32::max)
    }

    /// Formats a compact 2D surface grid telemetry block for the Target Inspector.
    #[must_use]
    pub fn format_telemetry(&self) -> String {
        let mut out = String::with_capacity(220);
        let _ = write!(
            out,
            "\n━━━ ⟪ 2D SURFACE GRID (32×16) ⟫ ━━━\n\
             ▸ Mean Temp: {:.0} K | Liquid Ocean: {:.0}% | Ice Cover: {:.0}% | Peak Magma Scar: {:.0}%",
            self.mean_temperature_k(),
            self.ocean_coverage_frac() * 100.0,
            self.ice_coverage_frac() * 100.0,
            self.max_magma_heat() * 100.0,
        );
        out
    }
}

/// Lazily initializes and steps `PlanetarySurfaceGrid` on inspected or impacted solid worlds.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Couples 2D surface grids with stellar insolation, impacts, surface laser, and volatiles"
)]
pub fn update_planetary_surface_grids_system(
    mut commands: Commands,
    time_warp: Option<Res<TimeWarp>>,
    sim_time: Option<Res<SimTime>>,
    player_state: Option<Res<PlayerInteractionState>>,
    laser: Option<Res<SurfaceLaserState>>,
    stars: Query<(&SimPosition, &Luminosity), With<CentralStar>>,
    mut worlds: Query<(
        Entity,
        &CelestialBody,
        &SimPosition,
        Option<&PlanetaryClimate>,
        Option<&mut VolatileInventory>,
        Option<&SpinState>,
        Option<&mut PlanetarySurfaceGrid>,
    )>,
) {
    let selected = player_state.as_deref().and_then(|p| p.selected_entity);
    let is_paused = time_warp
        .as_ref()
        .is_some_and(|tw| tw.is_paused && !tw.step_once);
    let dt_yr = if is_paused {
        0.0
    } else {
        sim_time.as_deref().map_or(0.0, |st| st.current_dt_yr) as f32
    };
    let (star_pos, star_lum) = stars
        .iter()
        .next()
        .map_or((DVec3::ZERO, 1.0), |(p, l)| (p.0, l.0.max(1e-4)));

    for (ent, body, pos, opt_clim, mut opt_vol, opt_spin, opt_grid) in &mut worlds {
        if matches!(body.body_type, BodyType::GasGiant | BodyType::IceGiant)
            || body.body_type.is_star_or_remnant()
        {
            continue;
        }
        let Some(mut grid) = opt_grid else {
            if Some(ent) == selected {
                let base_t = opt_clim.map_or(288.0, |c| c.surface_temperature_k);
                let ocean = opt_vol.as_deref().map_or(0.0, |v| v.ocean_coverage_frac);
                let mut seeded =
                    PlanetarySurfaceGrid::seed_from_world(ent.to_bits(), base_t, ocean);
                seeded.last_impact_count =
                    opt_vol.as_deref().map_or(0, |v| v.cometary_impact_count);
                if let Ok(mut ec) = commands.get_entity(ent) {
                    ec.try_insert(seeded);
                }
            }
            continue;
        };

        // Carve fresh impact magma scars whenever cometary_impact_count rises
        if let Some(ref vol) = opt_vol
            && vol.cometary_impact_count > grid.last_impact_count
        {
            let delta = (vol.cometary_impact_count - grid.last_impact_count).min(4);
            grid.last_impact_count = vol.cometary_impact_count;
            for k in 0..delta {
                let h = ent
                    .to_bits()
                    .wrapping_add(u64::from(vol.cometary_impact_count + k) * 97);
                let lat = ((h >> 4) as usize) % SURFACE_GRID_LAT;
                let lon = ((h >> 12) as usize) % SURFACE_GRID_LON;
                grid.apply_impact_scar(lat, lon, 1.0);
            }
        }

        // Apply active laser beam directly onto aimed cursor cell (or sub-observer equator)
        if Some(ent) == selected
            && let Some(ref l) = laser
            && l.active
        {
            let brush = if l.cooling_mode {
                SurfacePaintBrush::FreezeIce
            } else {
                SurfacePaintBrush::HeatMagma
            };
            let (lat, lon) = l
                .hit_cell
                .unwrap_or((SURFACE_GRID_LAT / 2, SURFACE_GRID_LON / 2));
            grid.paint_brush(lat, lon, brush, 1);
        }

        if dt_yr > 0.0 {
            let dist_au = (pos.0 - star_pos).length().max(0.05);
            let insol = (star_lum / (dist_au * dist_au)) as f32;
            let gh_k = opt_vol.as_deref().map_or(0.0, |v| {
                (v.atmospheric_pressure_bar.max(0.0).powf(0.28)) * 32.0
            });
            let obliq = opt_spin.map_or(23.4, |s| s.axial_tilt_degrees as f32);
            grid.step_surface_grid(insol, gh_k, obliq, dt_yr);
        }

        if grid.paint_revision > 0
            && let Some(ref mut vol) = opt_vol
        {
            vol.ocean_coverage_frac = grid.ocean_coverage_frac();
        }
    }
}

/// Applies player surface paint brush strokes to the target world's 2D surface grid,
/// lazily initializing the grid if needed and pushing ocean/ice/temperature feedback to
/// `VolatileInventory`, `PlanetaryClimate`, and `Temperature` for immediate 3D visual response.
#[allow(
    clippy::type_complexity,
    reason = "Applies brush strokes to optional surface grids and syncs climate/volatile/temperature feedback"
)]
pub fn handle_surface_brush_events_system(
    mut commands: Commands,
    mut events: MessageReader<ApplySurfaceBrushEvent>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    mut undo_history: Option<ResMut<crate::simulation::undo_history::SandboxUndoHistory>>,
    mut toast: Option<ResMut<NotificationToast>>,
    mut worlds: Query<(
        &CelestialBody,
        Option<&mut PlanetarySurfaceGrid>,
        Option<&mut PlanetaryClimate>,
        Option<&mut VolatileInventory>,
        Option<&mut Temperature>,
    )>,
) {
    let mut painted_target: Option<Entity> = None;
    for ev in events.read() {
        let Ok((body, opt_grid, mut opt_clim, mut opt_vol, mut opt_temp)) =
            worlds.get_mut(ev.target)
        else {
            continue;
        };
        if matches!(body.body_type, BodyType::GasGiant | BodyType::IceGiant)
            || body.body_type.is_star_or_remnant()
        {
            if let Some(ref mut t) = toast {
                t.message = format!(
                    "🎨 {} is gaseous/stellar — select a rocky planet or moon to paint",
                    body.name
                );
                t.timer = 2.6;
            }
            continue;
        }

        let (ocean_frac, ice_frac, mean_t) = if let Some(mut grid) = opt_grid {
            if let Some(ref mut undo) = undo_history {
                undo.begin_paint_stroke(
                    body.name.clone(),
                    format!("Paint {} on {}", ev.brush.label(), body.name),
                    &grid,
                );
            }
            grid.paint_brush(ev.lat_idx, ev.lon_idx, ev.brush, ev.radius_cells);
            painted_target = Some(ev.target);
            (
                grid.ocean_coverage_frac(),
                grid.ice_coverage_frac(),
                grid.mean_temperature_k(),
            )
        } else {
            let base_t = opt_clim.as_deref().map_or_else(
                || opt_temp.as_deref().map_or(288.0, |t| t.0 as f32),
                |c| c.surface_temperature_k,
            );
            let ocean = opt_vol.as_deref().map_or(0.0, |v| v.ocean_coverage_frac);
            let mut seeded =
                PlanetarySurfaceGrid::seed_from_world(ev.target.to_bits(), base_t, ocean);
            if let Some(ref mut undo) = undo_history {
                undo.begin_paint_stroke(
                    body.name.clone(),
                    format!("Paint {} on {}", ev.brush.label(), body.name),
                    &seeded,
                );
            }
            seeded.paint_brush(ev.lat_idx, ev.lon_idx, ev.brush, ev.radius_cells);
            let stats = (
                seeded.ocean_coverage_frac(),
                seeded.ice_coverage_frac(),
                seeded.mean_temperature_k(),
            );
            if !mouse
                .as_deref()
                .is_some_and(|m| m.pressed(MouseButton::Left))
                && let Some(ref mut undo) = undo_history
            {
                undo.commit_paint_stroke(&seeded);
            }
            if let Ok(mut ec) = commands.get_entity(ev.target) {
                ec.try_insert(seeded);
            }
            stats
        };

        if let Some(ref mut vol) = opt_vol {
            vol.ocean_coverage_frac = ocean_frac;
            if ev.brush == SurfacePaintBrush::AddWater {
                vol.delivered_water_m_earth = (vol.delivered_water_m_earth + 0.0005).min(0.15);
            }
        }
        if let Some(ref mut clim) = opt_clim {
            clim.surface_temperature_k = mean_t;
            clim.polar_ice_cap_latitude_deg = (90.0 * (1.0 - ice_frac)).clamp(0.0, 90.0);
        }
        if let Some(ref mut temp) = opt_temp {
            temp.0 = f64::from(mean_t);
        }
        if let Some(ref mut t) = toast {
            t.message = format!(
                "🎨 Painted {} on {} (Ocean {:.0}% | Ice {:.0}% | {:.0} K)",
                ev.brush.label(),
                body.name,
                ocean_frac * 100.0,
                ice_frac * 100.0,
                mean_t,
            );
            t.timer = 2.8;
        }
    }

    if !mouse
        .as_deref()
        .is_some_and(|m| m.pressed(MouseButton::Left))
        && let Some(ref mut undo) = undo_history
        && let Some(stroke_body) = undo
            .active_paint_stroke
            .as_ref()
            .map(|s| s.body_name.clone())
    {
        if let Some(target) = painted_target
            && let Ok((_, Some(grid), ..)) = worlds.get(target)
        {
            undo.commit_paint_stroke(grid);
        } else {
            for (body, opt_grid, ..) in worlds.iter() {
                if body.name == stroke_body
                    && let Some(grid) = opt_grid
                {
                    undo.commit_paint_stroke(grid);
                    break;
                }
            }
        }
    }
}
