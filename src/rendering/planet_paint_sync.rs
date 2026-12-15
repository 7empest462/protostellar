//! GPU Texture Synchronizer for User-Painted `32 × 16` Planetary Surface Grids.
//!
//! Packs each painted planet's [`PlanetarySurfaceGrid`] into a seamless `32 × 16` bilinear
//! `Rgba8UnormSrgb` equirectangular texture (RGB = biome albedo, Alpha = user paint mask)
//! and binds it directly to the planet's [`PlanetMaterial`] (`surface_paint_texture`), so
//! every brush stroke and sculpt preset renders live on the 3D rotating sphere.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::game::ui::surface_painter_panel::surface_cell_biome_color_for_world;
use crate::rendering::materials::PlanetMaterial;
use crate::simulation::components::VolatileInventory;
use crate::simulation::geology::{PlanetarySurfaceGrid, SURFACE_GRID_LAT, SURFACE_GRID_LON};

/// Tracks the uploaded GPU texture handle and last synced [`PlanetarySurfaceGrid::paint_revision`].
#[derive(Component, Debug, Clone)]
pub struct PaintedSurfaceTextureHandle {
    pub handle: Handle<Image>,
    pub uploaded_revision: u64,
}

/// Packs a [`PlanetarySurfaceGrid`] into `32 × 16 × 4` RGBA8 sRGB bytes where RGB is the exact
/// biome color shown in the Surface Painter Studio and Alpha is `cell.paint_mask` (`0..=255`).
#[must_use]
pub fn pack_surface_grid_rgba8(grid: &PlanetarySurfaceGrid) -> Vec<u8> {
    pack_surface_grid_rgba8_for_world(grid, true)
}

/// Packs a [`PlanetarySurfaceGrid`] into `32 × 16 × 4` RGBA8 sRGB bytes with airless regolith vs
/// habitable biome palette matching the Surface Painter Studio.
#[must_use]
pub fn pack_surface_grid_rgba8_for_world(
    grid: &PlanetarySurfaceGrid,
    has_atmosphere_or_ocean: bool,
) -> Vec<u8> {
    let mut data = vec![0_u8; SURFACE_GRID_LON * SURFACE_GRID_LAT * 4];
    for (idx, cell) in grid
        .cells
        .iter()
        .take(SURFACE_GRID_LON * SURFACE_GRID_LAT)
        .enumerate()
    {
        let srgba = surface_cell_biome_color_for_world(cell, has_atmosphere_or_ocean).to_srgba();
        let base = idx * 4;
        if let Some(px) = data.get_mut(base..base + 4) {
            px.copy_from_slice(&[
                (srgba.red.clamp(0.0, 1.0) * 255.0).round() as u8,
                (srgba.green.clamp(0.0, 1.0) * 255.0).round() as u8,
                (srgba.blue.clamp(0.0, 1.0) * 255.0).round() as u8,
                (cell.paint_mask.clamp(0.0, 1.0) * 255.0).round() as u8,
            ]);
        }
    }
    data
}

fn create_paint_image(rgba: Vec<u8>) -> Image {
    let mut img = Image::new(
        Extent3d {
            width: SURFACE_GRID_LON as u32,
            height: SURFACE_GRID_LAT as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    img
}

/// Uploads updated `PlanetarySurfaceGrid` paint data to each painted planet's `PlanetMaterial`.
pub fn sync_painted_surface_textures_system(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<PlanetMaterial>>,
    mut query: Query<(
        Entity,
        &PlanetarySurfaceGrid,
        &MeshMaterial3d<PlanetMaterial>,
        Option<&VolatileInventory>,
        Option<&mut PaintedSurfaceTextureHandle>,
    )>,
) {
    for (entity, grid, mat_handle, opt_vol, opt_tex) in &mut query {
        if grid.paint_revision == 0 {
            continue;
        }
        let has_atmo_or_ocean = opt_vol
            .is_some_and(|v| v.atmospheric_pressure_bar >= 0.05 || v.ocean_coverage_frac >= 0.01)
            || grid.ocean_coverage_frac() >= 0.01;
        if let Some(mut tex) = opt_tex {
            if tex.uploaded_revision == grid.paint_revision {
                continue;
            }
            let rgba = pack_surface_grid_rgba8_for_world(grid, has_atmo_or_ocean);
            if let Some(mut img) = images.get_mut(&tex.handle) {
                img.data = Some(rgba);
            }
            if let Some(mut mat) = materials.get_mut(&mat_handle.0)
                && mat.extension.surface_paint_texture.is_none()
            {
                mat.extension.surface_paint_texture = Some(tex.handle.clone());
            }
            tex.uploaded_revision = grid.paint_revision;
        } else {
            let rgba = pack_surface_grid_rgba8_for_world(grid, has_atmo_or_ocean);
            let img_handle = images.add(create_paint_image(rgba));
            if let Some(mut mat) = materials.get_mut(&mat_handle.0) {
                mat.extension.surface_paint_texture = Some(img_handle.clone());
            }
            if let Ok(mut ec) = commands.get_entity(entity) {
                ec.try_insert(PaintedSurfaceTextureHandle {
                    handle: img_handle,
                    uploaded_revision: grid.paint_revision,
                });
            }
        }
    }
}
