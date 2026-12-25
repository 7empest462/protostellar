//! 3D Volumetric Raymarching System for Giant Molecular Clouds (GMC) & Ionization Cavities.
//!
//! Spawns and manages the 2200 AU bounding cuboid volume and feeds real-time
//! protostellar radiation pressure cavity radiuses and stellar emission data to the shader.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};

use crate::gpu::gmc_fluid::GMC_GRID_DIM;
use crate::rendering::materials::VolumetricNebulaMaterial;
use crate::simulation::components::*;
use crate::simulation::scenarios::{ActiveScenarioState, ScenarioPreset};

/// Marker component for the 3D volumetric nebula bounding box entity.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct VolumetricNebulaVolume;

/// Persistent handle to the `96x96x96` `Rgba16Float` 3D volume texture populated directly
/// by the GPU GMC fluid compute pass with zero CPU readback.
#[derive(Resource, Debug, Clone)]
pub struct GmcLiveVolumeHandle(pub Handle<Image>);

/// Constructs the persistent `96x96x96` `Rgba16Float` 3D volume [`Image`] with hardware
/// trilinear filtering and `STORAGE_BINDING` usage for direct GPU-to-GPU compute packing.
#[must_use]
pub fn create_gmc_live_volume_image() -> Image {
    let mut img = Image::new_fill(
        Extent3d {
            width: GMC_GRID_DIM,
            height: GMC_GRID_DIM,
            depth_or_array_layers: GMC_GRID_DIM,
        },
        TextureDimension::D3,
        &[0u8; 8],
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING | TextureUsages::COPY_DST;
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        label: Some("GMC Live Volume Linear Sampler".into()),
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        address_mode_w: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Nearest,
        ..default()
    });
    img
}

/// Upper bound on the rendered ionization bubble radius (AU) so the cloud core survives star formation.
pub const MAX_RENDERED_CAVITY_AU: f32 = 70.0;

/// Calculates the radiation pressure / ionization cavity radius around a protostar in AU.
pub fn calculate_ionization_cavity_radius_au(
    luminosity_l_sun: f32,
    ambient_density_solar_au3: f32,
    is_ignited: bool,
) -> f32 {
    if !is_ignited || luminosity_l_sun <= 0.0 {
        return 0.0;
    }
    let rho_ref = 5.0e-11f32;
    let base_radius_au = 25.0f32;
    let density_factor = (rho_ref / ambient_density_solar_au3.max(1e-15)).cbrt();
    let lum_factor = luminosity_l_sun.cbrt();
    base_radius_au * lum_factor * density_factor
}

fn collect_nebula_ionizing_sources(
    star_query: &Query<
        (
            &SimPosition,
            &Luminosity,
            &Temperature,
            Option<&IgnitionState>,
            &CelestialBody,
        ),
        With<CelestialBody>,
    >,
    origin: crate::rendering::origin::RenderOrigin,
    is_cosmo_active: bool,
    cosmo_vis_r: f32,
    q_hii: f32,
) -> ([Vec4; 16], [Vec4; 16], u32) {
    let mut star_positions = [Vec4::ZERO; 16];
    let mut star_colors = [Vec4::ZERO; 16];
    let mut count = 0u32;

    for (pos, lum, temp, opt_ign, body) in star_query.iter() {
        if count >= 16 {
            break;
        }
        if body.body_type.is_star_or_remnant()
            && (body.body_type != BodyType::BlackHole || is_cosmo_active)
        {
            let is_ignited = opt_ign.is_some_and(|ign| ign.is_ignited) || is_cosmo_active;
            let lum_val = (lum.0 as f32).clamp(0.1, 5000.0);
            let cavity_r = if is_cosmo_active {
                let base_r = if body.body_type == BodyType::QuasiStar {
                    cosmo_vis_r * 0.085
                } else {
                    cosmo_vis_r * 0.055
                };
                base_r * (0.45 + 1.15 * q_hii)
            } else {
                calculate_ionization_cavity_radius_au(lum_val, 5.0e-11, is_ignited)
                    .min(MAX_RENDERED_CAVITY_AU)
            };

            let t_k = temp.0 as f32;
            let (r, g, b) = if is_cosmo_active && body.body_type == BodyType::QuasiStar {
                (1.45, 0.22, 0.20)
            } else {
                (
                    (t_k / 4000.0).clamp(0.4, 1.0),
                    (t_k / 5500.0).clamp(0.3, 1.0),
                    (t_k / 7500.0).clamp(0.2, 1.2),
                )
            };

            if let (Some(pos_slot), Some(color_slot)) = (
                star_positions.get_mut(count as usize),
                star_colors.get_mut(count as usize),
            ) {
                let p_render = origin.to_render(pos.0);
                *pos_slot = Vec4::new(p_render.x, p_render.y, p_render.z, cavity_r);
                *color_slot = Vec4::new(r, g, b, lum_val);
                count += 1;
            }
        }
    }
    (star_positions, star_colors, count)
}

fn compute_cosmology_nebula_params(
    is_cosmo_active: bool,
    cosmology_config: Option<&crate::simulation::cosmology::CosmologyConfig>,
    cosmology_state: Option<&crate::simulation::cosmology::CosmologyState>,
    sim_time: Option<&crate::simulation::resources::SimTime>,
) -> (f32, f32, Vec4) {
    if !is_cosmo_active {
        let elapsed = sim_time.map_or(0.0, |t| t.elapsed_years as f32);
        return (1100.0, elapsed, Vec4::ZERO);
    }
    let (vis_r, flash) = cosmology_state.map_or((15.0, 1.0), |c| {
        (
            c.universe_visual_radius as f32,
            c.explosion_intensity as f32,
        )
    });
    let half_box = (vis_r * (1.12 + 1.25 * flash.clamp(0.0, 1.0))).max(0.8);
    let vis_t = sim_time.map_or(0.0, |t| t.visual_time_secs);
    let mode_flag = if cosmology_config.is_some_and(|c| c.highlight_cosmic_web) {
        2.0
    } else {
        1.0
    };
    let cosmo_params = cosmology_state.map_or(Vec4::new(mode_flag, 1.0, 1.0e5, vis_t), |c| {
        Vec4::new(
            mode_flag,
            c.ionization_xe as f32,
            c.cmb_temp_k.min(1.0e8) as f32,
            (c.sound_horizon_cmpc as f32) * 0.08 + vis_t * 0.65,
        )
    });
    (half_box, flash, cosmo_params)
}

/// Spawns, updates, and tears down the 3D raymarching nebula bounding volume.
#[allow(clippy::too_many_arguments, reason = "Volumetric nebula sync queries")]
pub fn sync_volumetric_nebula(
    mut commands: Commands,
    scenario_state: Option<Res<ActiveScenarioState>>,
    cosmology_config: Option<Res<crate::simulation::cosmology::CosmologyConfig>>,
    cosmology_state: Option<Res<crate::simulation::cosmology::CosmologyState>>,
    sim_time: Option<Res<crate::simulation::resources::SimTime>>,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<VolumetricNebulaMaterial>>,
    mut images: Option<ResMut<Assets<Image>>>,
    live_volume: Option<Res<GmcLiveVolumeHandle>>,
    mut nebula_query: Query<
        (
            Entity,
            &MeshMaterial3d<VolumetricNebulaMaterial>,
            &mut Transform,
        ),
        With<VolumetricNebulaVolume>,
    >,
    star_query: Query<
        (
            &SimPosition,
            &Luminosity,
            &Temperature,
            Option<&IgnitionState>,
            &CelestialBody,
        ),
        With<CelestialBody>,
    >,
) {
    let preset = scenario_state.as_ref().map(|s| s.current_preset);
    let is_gmc_active = preset == Some(ScenarioPreset::MolecularCloudCluster);
    let is_cosmo_active = preset == Some(ScenarioPreset::BigBangCosmology);

    if !is_gmc_active && !is_cosmo_active {
        // Tear down nebula volume if present
        for (entity, _, _) in nebula_query.iter() {
            commands.entity(entity).despawn();
        }
        return;
    }

    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let origin_v = origin.0.as_vec3();

    // Ensure persistent 96^3 3D volume texture exists for GPU-to-GPU density binding
    let volume_handle = if let Some(existing) = live_volume {
        Some(existing.0.clone())
    } else if let Some(ref mut img_assets) = images {
        let handle = img_assets.add(create_gmc_live_volume_image());
        commands.insert_resource(GmcLiveVolumeHandle(handle.clone()));
        Some(handle)
    } else {
        None
    };

    let (cosmo_half_box, elapsed, cosmo_params) = compute_cosmology_nebula_params(
        is_cosmo_active,
        cosmology_config.as_deref(),
        cosmology_state.as_deref(),
        sim_time.as_deref(),
    );
    let target_scale = Vec3::splat(cosmo_half_box / 1100.0);

    // Ensure volume exists and dynamically scales with the expanding observable universe!
    let material_handle = if let Some((_, mat_handle, mut tf)) = nebula_query.iter_mut().next() {
        let target_t = -origin_v;
        if tf.translation != target_t {
            tf.translation = target_t;
        }
        if tf.scale != target_scale {
            tf.scale = target_scale;
        }
        mat_handle.0.clone()
    } else {
        let mat = materials.add(VolumetricNebulaMaterial {
            density_volume: volume_handle.clone(),
            ..default()
        });
        let mesh = meshes.add(Cuboid::new(2200.0, 2200.0, 2200.0));

        commands.spawn((
            VolumetricNebulaVolume,
            Mesh3d(mesh),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(-origin_v).with_scale(target_scale),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ));

        mat
    };

    let q_hii = cosmology_state
        .as_deref()
        .map_or(0.0, |c| c.reionized_fraction as f32);
    let cosmo_vis_r = cosmology_state
        .as_deref()
        .map_or(100.0, |c| c.universe_visual_radius as f32);
    let (star_positions, star_colors, count) =
        collect_nebula_ionizing_sources(&star_query, origin, is_cosmo_active, cosmo_vis_r, q_hii);
    let box_min = Vec3::splat(-cosmo_half_box) - origin_v;
    let box_max = Vec3::splat(cosmo_half_box) - origin_v;

    if let Some(mat) = materials.get(&material_handle)
        && (mat.uniforms.num_stars != count
            || (mat.uniforms.elapsed_years - elapsed).abs() > 1e-4
            || mat.uniforms.box_min != box_min
            || mat.uniforms.box_max != box_max
            || mat.uniforms.cosmology_params != cosmo_params
            || mat.uniforms.star_positions_and_cavities != star_positions
            || mat.uniforms.star_colors_and_lum != star_colors)
        && let Some(mut mat_mut) = materials.get_mut(&material_handle)
    {
        mat_mut.uniforms.box_min = box_min;
        mat_mut.uniforms.box_max = box_max;
        mat_mut.uniforms.num_stars = count;
        mat_mut.uniforms.elapsed_years = elapsed;
        mat_mut.uniforms.cosmology_params = cosmo_params;
        mat_mut.uniforms.star_positions_and_cavities = star_positions;
        mat_mut.uniforms.star_colors_and_lum = star_colors;
    }
}
