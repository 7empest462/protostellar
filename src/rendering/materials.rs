use bevy::pbr::{
    ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
};
use bevy::prelude::*;
use bevy::render::mesh::MeshVertexBufferLayoutRef;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy_shader::ShaderRef;

/// Pipeline specialization key controlling compile-time WESL shader defs
/// for celestial body classes and internal cutaway mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct PlanetPipelineKey(pub u32);

impl PlanetPipelineKey {
    pub const BODY_CLASS_STAR_REMNANT: u32 = 1 << 0;
    pub const BODY_CLASS_GIANT: u32 = 1 << 1;
    pub const BODY_CLASS_TERRESTRIAL: u32 = 1 << 2;
    pub const BODY_CLASS_MINOR: u32 = 1 << 3;
    pub const CUTAWAY_ENABLED: u32 = 1 << 4;
    pub const SURFACE_PAINT_ENABLED: u32 = 1 << 5;

    #[inline]
    pub fn contains(&self, flag: u32) -> bool {
        (self.0 & flag) != 0
    }
}

impl From<&PlanetMaterialExtension> for PlanetPipelineKey {
    fn from(ext: &PlanetMaterialExtension) -> Self {
        let mut bits = match ext.uniforms.planet_type {
            0 | 5 | 7 => PlanetPipelineKey::BODY_CLASS_STAR_REMNANT,
            1 | 2 => PlanetPipelineKey::BODY_CLASS_GIANT,
            4 | 8 | 9 => PlanetPipelineKey::BODY_CLASS_MINOR,
            _ => PlanetPipelineKey::BODY_CLASS_TERRESTRIAL,
        };
        if ext.uniforms.cutaway_params.x > 0.5 {
            bits |= PlanetPipelineKey::CUTAWAY_ENABLED;
        }
        if ext.surface_paint_texture.is_some() {
            bits |= PlanetPipelineKey::SURFACE_PAINT_ENABLED;
        }
        PlanetPipelineKey(bits)
    }
}

#[derive(Clone, ShaderType, Debug, PartialEq)]
pub struct PlanetUniforms {
    pub planet_type: u32,
    pub temperature: f32,
    pub time: f32,
    pub spin_angle: f32,
    /// x: rock (silicate + organics), y: ice (volatiles/water), z: metal, w: gas (atmosphere)
    pub composition: Vec4,
    pub color_seed: Vec4,
    /// x: ocean_frac, y: ice_frac, z: biomass_frac, w: cloud_density
    pub climate_and_bio: Vec4,
    /// x: surface_pressure_bar, y: scale_height, z: haze_density, w: greenhouse_factor
    pub atmosphere_params: Vec4,
    /// x: magnetic_field_gauss, y: lava_fraction, z: storm_intensity, w: axial_tilt_rad
    pub dynamics_and_mag: Vec4,
    /// x, y, z: unit 3D spin axis in world coordinates, w: reserved
    pub spin_axis: Vec4,
    /// Recent impact basins: xyz = local unit normal, w = angular radius (rad)
    pub impact_basins_pos: [Vec4; 4],
    /// Basin dynamics: x = melt_glow_fraction, y = elongation, z = rim_height, w = active flag
    pub impact_basins_data: [Vec4; 4],
    /// x, y, z: unit direction to central star in world coordinates, w: star luminosity factor
    pub star_dir_and_lum: Vec4,
    /// x, y, z: Rayleigh scattering coefficients beta_R (RGB), w: Mie forward scattering factor
    pub scattering_params: Vec4,
    /// x: inner_radius_ratio, y: outer_radius_ratio, z: optical_depth, w: has_rings (1.0 or 0.0)
    pub ring_shadow_params: Vec4,
    /// xyz: relative moon pos in planet radii, w: moon radius in planet radii
    pub eclipse_moons_pos: [Vec4; 4],
    /// x: active flag (1.0 or 0.0), y: penumbra softness, z: shadow depth, w: reserved
    pub eclipse_moons_data: [Vec4; 4],
    /// x: geological_age_gyr (0.0=Hadean, 4.56=Modern), y: continental_drift_phase, z: ocean_oxidation_progress (0.0=Archean iron-green, 1.0=blue), w: terrestrial_vegetation_fraction (0.0=craton rock, 1.0=lush flora)
    pub geological_params: Vec4,
    /// x: oval_colatitude_rad, y: oval_width_rad, z: auroral_intensity, w: geomagnetic_kp_index
    pub aurora_params: Vec4,
    /// x: hexagon_amplitude, y: hexagon_wavenumber (e.g. 6.0), z: great_spot_size, w: great_spot_lat_rad
    pub storm_features: Vec4,
    /// x: great_spot_lon_rad, y: vortex_spin_rate, z: secondary_oval_count, w: zonal_shear_turbulence
    pub storm_dynamics: Vec4,
    /// xyz: planet center in world coordinates, w: visual radius
    pub planet_center_and_radius: Vec4,
    /// x: technosignature (0.0 to 2.0), y: flora_pigment_type (0..=3), z: bioluminescence_intensity (0..=1), w: surface_gravity_g
    pub civilization_params: Vec4,
    /// xyz: unit 3D direction toward dominant tidal perturber in world space, w: packed (roche_stretch 0.0..0.78 + 2.0 if tidally locked)
    pub tidal_deformation: Vec4,
    /// x: cutaway_active (1.0 or 0.0), y: cut_angle, z: core_ratio, w: mantle_ratio
    pub cutaway_params: Vec4,
}

impl Default for PlanetUniforms {
    fn default() -> Self {
        Self {
            planet_type: 0,
            temperature: 300.0,
            time: 0.0,
            spin_angle: 0.15,
            composition: Vec4::ZERO,
            color_seed: Vec4::ONE,
            climate_and_bio: Vec4::ZERO,
            atmosphere_params: Vec4::ZERO,
            dynamics_and_mag: Vec4::ZERO,
            spin_axis: Vec4::new(0.0, 1.0, 0.0, 0.0),
            impact_basins_pos: [Vec4::ZERO; 4],
            impact_basins_data: [Vec4::ZERO; 4],
            star_dir_and_lum: Vec4::new(0.0, 1.0, 0.0, 1.0),
            scattering_params: Vec4::new(0.28, 0.65, 1.0, 0.82),
            ring_shadow_params: Vec4::ZERO,
            eclipse_moons_pos: [Vec4::ZERO; 4],
            eclipse_moons_data: [Vec4::ZERO; 4],
            geological_params: Vec4::new(4.56, 0.0, 1.0, 1.0),
            aurora_params: Vec4::ZERO,
            storm_features: Vec4::ZERO,
            storm_dynamics: Vec4::new(0.0, 1.0, 0.0, 0.5),
            planet_center_and_radius: Vec4::new(0.0, 0.0, 0.0, 1.0),
            civilization_params: Vec4::ZERO,
            tidal_deformation: Vec4::ZERO,
            cutaway_params: Vec4::ZERO,
        }
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
#[bind_group_data(PlanetPipelineKey)]
pub struct PlanetMaterialExtension {
    #[uniform(101)]
    pub uniforms: PlanetUniforms,
    /// Optional `32 × 16` equirectangular RGBA8 user-painted surface overlay texture.
    /// RGB holds biome albedo; Alpha holds paint blend mask (`0.0` = untouched procedural terrain).
    #[texture(102)]
    #[sampler(103)]
    pub surface_paint_texture: Option<Handle<Image>>,
}

impl MaterialExtension for PlanetMaterialExtension {
    fn vertex_shader() -> ShaderRef {
        "shaders/planet.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "shaders/planet.wesl".into()
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let flag_name = if key
            .bind_group_data
            .contains(PlanetPipelineKey::BODY_CLASS_STAR_REMNANT)
        {
            "BODY_CLASS_STAR_REMNANT"
        } else if key
            .bind_group_data
            .contains(PlanetPipelineKey::BODY_CLASS_GIANT)
        {
            "BODY_CLASS_GIANT"
        } else if key
            .bind_group_data
            .contains(PlanetPipelineKey::BODY_CLASS_MINOR)
        {
            "BODY_CLASS_MINOR"
        } else {
            "BODY_CLASS_TERRESTRIAL"
        };

        descriptor.vertex.shader_defs.push(flag_name.into());
        if let Some(ref mut frag) = descriptor.fragment {
            frag.shader_defs.push(flag_name.into());
        }

        if key
            .bind_group_data
            .contains(PlanetPipelineKey::CUTAWAY_ENABLED)
        {
            descriptor.vertex.shader_defs.push("CUTAWAY_ENABLED".into());
            if let Some(ref mut frag) = descriptor.fragment {
                frag.shader_defs.push("CUTAWAY_ENABLED".into());
            }
        }

        if key
            .bind_group_data
            .contains(PlanetPipelineKey::SURFACE_PAINT_ENABLED)
        {
            descriptor
                .vertex
                .shader_defs
                .push("SURFACE_PAINT_ENABLED".into());
            if let Some(ref mut frag) = descriptor.fragment {
                frag.shader_defs.push("SURFACE_PAINT_ENABLED".into());
            }
        }

        Ok(())
    }
}

pub type PlanetMaterial = ExtendedMaterial<StandardMaterial, PlanetMaterialExtension>;

#[derive(Clone, ShaderType, Debug, PartialEq)]
pub struct AtmosphereUniforms {
    /// x, y, z: Rayleigh scattering coefficients beta_R (RGB), w: scale height H_R
    pub rayleigh_params: Vec4,
    /// x, y, z: Mie aerosol scattering coefficients beta_M (RGB), w: scale height H_M
    pub mie_params: Vec4,
    /// x: Mie asymmetry parameter g (0.76 - 0.85), y: surface pressure bar (< 0.0 = Stellar Corona Mode), z: inner planet radius, w: outer atmosphere radius
    pub optical_params: Vec4,
    /// x, y, z: unit direction to central star in world coordinates, w: star intensity factor
    pub star_dir_and_intensity: Vec4,
    /// x, y, z: planet world position, w: visual scale factor
    pub planet_center: Vec4,
    /// x: oval_colatitude_rad, y: oval_width_rad, z: auroral_intensity, w: geomagnetic_kp_index (or time in Corona Mode)
    pub aurora_params: Vec4,
    /// x, y, z: unit 3D spin axis in world coordinates, w: rotational oblateness (0.0..0.25)
    pub spin_axis: Vec4,
    /// x: inner_ring_ratio, y: outer_ring_ratio, z: ring_optical_depth, w: packed (1.0 = ozone layer, +2.0 = has rings)
    pub ring_and_ozone_params: Vec4,
    /// xyz: unit 3D direction toward dominant tidal perturber in world space, w: roche_stretch (0.0..0.85)
    pub tidal_deformation: Vec4,
    /// x: cloud_coverage (0.0..1.0), y: visual_time_secs, z: spin_angle, w: color_seed
    pub cloud_and_time_params: Vec4,
    /// xyz: relative occluder pos in planet radii, w: occluder radius in planet radii
    pub eclipse_moons_pos: [Vec4; 4],
    /// x: active flag, y: mode (>=0 eclipse, <0 planetshine), z: shadow depth, w: sin(theta_star)
    pub eclipse_moons_data: [Vec4; 4],
}

impl Default for AtmosphereUniforms {
    fn default() -> Self {
        Self {
            rayleigh_params: Vec4::new(0.28, 0.65, 1.0, 0.08),
            mie_params: Vec4::new(0.85, 0.92, 1.0, 0.03),
            optical_params: Vec4::new(0.82, 1.0, 1.0, 1.05),
            star_dir_and_intensity: Vec4::new(0.0, 1.0, 0.0, 1.0),
            planet_center: Vec4::ZERO,
            aurora_params: Vec4::ZERO,
            spin_axis: Vec4::new(0.0, 1.0, 0.0, 0.0),
            ring_and_ozone_params: Vec4::ZERO,
            tidal_deformation: Vec4::ZERO,
            cloud_and_time_params: Vec4::ZERO,
            eclipse_moons_pos: [Vec4::ZERO; 4],
            eclipse_moons_data: [Vec4::ZERO; 4],
        }
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub struct AtmosphereMaterial {
    #[uniform(0)]
    pub uniforms: AtmosphereUniforms,
}

impl Material for AtmosphereMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/atmosphere.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Clone, ShaderType, Debug, PartialEq)]
pub struct RingUniforms {
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub optical_depth: f32,
    pub ice_fraction: f32,
    pub ring_color: Vec4,
    /// xyz: unit vector towards central star in ring local space, w: planet_radius_ratio (1.0 / ring_ratio)
    pub star_dir_local: Vec4,
    /// x: ambient nightside floor (e.g. 0.03), y: penumbra softness width (e.g. 0.025), z: shadow depth, w: elapsed_secs
    pub shadow_params: Vec4,
    /// xyz: unit vector towards nearest star in world space, w: host rotational oblateness (0.0..0.15)
    pub star_dir_world_and_oblateness: Vec4,
    /// Up to 4 dynamic shepherd-moon / Lindblad resonance gap centers in normalized ring u (0 = unused)
    pub shepherd_gap_radii: Vec4,
    /// Matching normalized half-widths for each active shepherd-moon gap slot
    pub shepherd_gap_widths: Vec4,
    /// Stage 4: Live orbital azimuth (radians in local ring plane) for each shepherd-moon slot (`> 100.0` = static resonance)
    pub shepherd_moon_azimuths: Vec4,
}

impl Default for RingUniforms {
    fn default() -> Self {
        Self {
            inner_radius: 0.0008,
            outer_radius: 0.0028,
            optical_depth: 0.85,
            ice_fraction: 0.95,
            ring_color: Vec4::ONE,
            star_dir_local: Vec4::new(0.0, 1.0, 0.0, 0.35),
            shadow_params: Vec4::new(0.03, 0.025, 0.97, 0.0),
            star_dir_world_and_oblateness: Vec4::new(0.0, 1.0, 0.0, 0.0),
            shepherd_gap_radii: Vec4::ZERO,
            shepherd_gap_widths: Vec4::ZERO,
            shepherd_moon_azimuths: Vec4::splat(999.0),
        }
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub struct RingMaterial {
    #[uniform(0)]
    pub uniforms: RingUniforms,
}

impl Material for RingMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/planetary_rings.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None; // Double-sided rendering
        Ok(())
    }
}

/// GPU uniforms for the relativistic black hole accretion disk and gravitational lensing arc shader.
#[derive(Clone, ShaderType, Debug, PartialEq)]
pub struct BlackHoleDiskUniforms {
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub schwa_radius: f32,
    pub time: f32,
    pub disk_color: Vec4,
    /// xyz: unit spin axis in local space, w: dimensionless Kerr spin a_* in (-1.0, 1.0)
    pub spin_axis: Vec4,
    /// xyz: unit camera direction in local BH space, w: cos(inclination)
    pub cam_dir_local: Vec4,
    /// xyz: screen-up direction (z_screen_col) in local BH space, w: accretion_rate multiplier
    pub cam_up_local: Vec4,
}

impl Default for BlackHoleDiskUniforms {
    fn default() -> Self {
        Self {
            inner_radius: 0.16,
            outer_radius: 1.0,
            schwa_radius: 0.055,
            time: 0.0,
            disk_color: Vec4::new(1.0, 0.90, 0.70, 1.0),
            spin_axis: Vec4::new(0.0, 1.0, 0.0, 0.0),
            cam_dir_local: Vec4::new(0.0, 0.0, 1.0, 0.0),
            cam_up_local: Vec4::new(0.0, 1.0, 0.0, 1.0),
        }
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub struct BlackHoleDiskMaterial {
    #[uniform(0)]
    pub uniforms: BlackHoleDiskUniforms,
}

impl Material for BlackHoleDiskMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/black_hole_disk.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None; // Double-sided rendering so accretion disk is visible from any inclination
        Ok(())
    }
}

#[derive(Clone, Default, ShaderType, Debug, PartialEq)]
pub struct SkyboxUniforms {
    /// x: time (seconds), y: scenario_blend (0.0 = Milky Way, 1.0 = Early Universe), z: exposure, w: star_twinkle
    pub params: Vec4,
    /// x: star_density, y: nebula_intensity, z: cosmic_web_scale, w: filament_brightness
    pub tuning: Vec4,
    /// x, y, z: black hole position relative to camera in AU, w: angular Einstein radius theta_E in radians
    pub lens_pos_and_mass: Vec4,
    /// x: angular shadow radius theta_s (radians), y: photon ring width (radians), z: is_active (1.0 or 0.0), w: relativistic boost factor
    pub lens_params: Vec4,
    /// x: galactic center blend (0.0 = solar neighborhood, 1.0 = galactic center), y, z, w: unused
    pub scenario_params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct SkyboxMaterial {
    #[uniform(0)]
    pub uniforms: SkyboxUniforms,
}

impl Default for SkyboxMaterial {
    fn default() -> Self {
        Self {
            uniforms: SkyboxUniforms {
                params: Vec4::new(0.0, 0.0, 1.25, 1.0),
                tuning: Vec4::new(1.0, 1.0, 1.0, 1.0),
                lens_pos_and_mass: Vec4::ZERO,
                lens_params: Vec4::ZERO,
                scenario_params: Vec4::ZERO,
            },
        }
    }
}

impl Material for SkyboxMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/skybox.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Opaque
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        // Double-sided / inside rendering on celestial sphere; never write depth so
        // distant volumetric objects (e.g. Big Bang universe) are never occluded by skybox facets.
        descriptor.primitive.cull_mode = None;
        if let Some(depth_stencil) = descriptor.depth_stencil.as_mut() {
            depth_stencil.depth_write_enabled = Some(false);
        }
        Ok(())
    }
}

/// GPU uniform parameters for relativistic polar jets, synchrotron light cones, and Doppler beaming.
#[derive(Clone, ShaderType, Debug, PartialEq)]
pub struct RelativisticJetUniforms {
    /// x: elapsed time (s), y: lorentz factor gamma (>= 1.0), z: opening angle (rad), w: jet length (AU)
    pub jet_params: Vec4,
    /// xyz: unit jet pointing direction vector in world space, w: precession cone angle (rad)
    pub jet_dir_and_precession: Vec4,
    /// x: electron power-law index p (e.g. 2.3), y: knot speed (v/c, e.g. 0.95), z: knot frequency, w: helical pitch
    pub synchrotron_params: Vec4,
    /// Base core emission RGBA (incandescent core)
    pub core_color: Vec4,
    /// Outer lobe / sheath emission RGBA (synchrotron cocoon)
    pub lobe_color: Vec4,
    /// xyz: jet origin in world space, w: doppler boost toggle (1.0 = on, 0.0 = off)
    pub jet_origin_and_doppler: Vec4,
}

impl Default for RelativisticJetUniforms {
    fn default() -> Self {
        Self {
            jet_params: Vec4::new(0.0, 8.5, 0.075, 3.2),
            jet_dir_and_precession: Vec4::new(0.0, 1.0, 0.0, 0.12),
            synchrotron_params: Vec4::new(2.35, 0.94, 3.5, 5.0),
            core_color: Vec4::new(0.85, 0.95, 1.0, 1.0),
            lobe_color: Vec4::new(0.30, 0.65, 1.0, 0.85),
            jet_origin_and_doppler: Vec4::new(0.0, 0.0, 0.0, 1.0),
        }
    }
}

/// Custom Bevy material for volumetric relativistic polar jets and synchrotron emission cones.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub struct RelativisticJetMaterial {
    #[uniform(0)]
    pub uniforms: RelativisticJetUniforms,
}

impl Material for RelativisticJetMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/relativistic_jet.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// GPU uniform parameters for cometary coma fluorescence, solar wind ion streamers, and curved dust fan.
#[derive(Clone, ShaderType, Debug, PartialEq)]
pub struct CometTailUniforms {
    /// x: elapsed time (s), y: tail length (AU), z: coma radius (AU), w: insolation flux factor
    pub params: Vec4,
    /// xyz: unit anti-solar direction in world space, w: in-plane lag angle (rad)
    pub anti_solar_and_lag: Vec4,
    /// xyz: comet nucleus world position, w: tail mode (0.0 = volumetric tail, 1.0 = coma)
    pub nucleus_pos_and_type: Vec4,
    /// xyz: unit orbital velocity in-plane lag vector, w: volatile activity scale
    pub velocity_and_activity: Vec4,
    /// Type I Ion tail color RGBA (electric cyan/blue)
    pub ion_color: Vec4,
    /// Type II Dust tail color RGBA (golden-amber)
    pub dust_color: Vec4,
}

impl Default for CometTailUniforms {
    fn default() -> Self {
        Self {
            params: Vec4::new(0.0, 1.5, 0.04, 1.0),
            anti_solar_and_lag: Vec4::new(0.0, 1.0, 0.0, 0.15),
            nucleus_pos_and_type: Vec4::ZERO,
            velocity_and_activity: Vec4::new(1.0, 0.0, 0.0, 1.0),
            ion_color: Vec4::new(0.20, 0.88, 1.0, 0.95),
            dust_color: Vec4::new(1.0, 0.88, 0.65, 0.75),
        }
    }
}

/// Custom Bevy material for volumetric cometary tails, ion plasma ribbons, and diffuse comas.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub struct CometTailMaterial {
    #[uniform(0)]
    pub uniforms: CometTailUniforms,
}

impl Material for CometTailMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/comet_tail.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// GPU uniform parameters for volumetric supernova blast waves, expanding Rayleigh-Taylor shock shells, and prompt core flashes.
#[derive(Clone, ShaderType, Debug, PartialEq)]
pub struct SupernovaUniforms {
    /// x: elapsed time (s), y: max lifespan (s), z: current radius (AU), w: blast speed (AU/s)
    pub params: Vec4,
    /// x: prompt flash intensity (1.0 -> 0.0), y: explosion type (0=Type II, 1=Hypernova, 2=Type Ia, 3=PlanetaryNebula), z: ejecta mass (solar), w: reserved
    pub core_params: Vec4,
    /// xyz: explosion center in world space (AU), w: asphericity / prolate elongation (e.g. 0.35 for Hypernova)
    pub center_and_asphericity: Vec4,
    /// Radioactive core color RGBA (Nickel-56 / Cobalt-56 incandescent glow)
    pub core_color: Vec4,
    /// Intermediate mantle color RGBA (Oxygen/Silicon/Sulfur forbidden line ionization)
    pub mantle_color: Vec4,
    /// Outer forward shock shell color RGBA (Hydrogen-alpha / shock boundary)
    pub envelope_color: Vec4,
    /// Relativistic polar jet color RGBA (for Hypernovas / Collapsars)
    pub jet_color: Vec4,
}

impl Default for SupernovaUniforms {
    fn default() -> Self {
        Self {
            params: Vec4::new(0.0, 7.5, 1.0, 45.0),
            core_params: Vec4::new(1.0, 0.0, 5.0, 0.0),
            center_and_asphericity: Vec4::new(0.0, 0.0, 0.0, 0.15),
            core_color: Vec4::new(1.0, 0.75, 0.20, 1.0),
            mantle_color: Vec4::new(0.15, 0.95, 0.85, 0.85),
            envelope_color: Vec4::new(0.95, 0.25, 0.30, 0.80),
            jet_color: Vec4::new(0.65, 0.35, 1.0, 0.95),
        }
    }
}

/// Custom Bevy material for volumetric expanding supernova shockwaves, ejecta filaments, and core breakout.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub struct SupernovaMaterial {
    #[uniform(0)]
    pub uniforms: SupernovaUniforms,
}

impl Material for SupernovaMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/supernova.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Clone, ShaderType, Debug, PartialEq)]
pub struct VolumetricNebulaUniforms {
    pub box_min: Vec3,
    pub step_count: u32,
    pub box_max: Vec3,
    pub absorption_coefficient: f32,
    pub scattering_albedo: f32,
    pub phase_g: f32,
    pub num_stars: u32,
    pub elapsed_years: f32,
    pub star_positions_and_cavities: [Vec4; 16],
    pub star_colors_and_lum: [Vec4; 16],
    /// Cosmology mode parameters: `(is_cosmology, ionization_xe, cmb_temp_k, bao_phase)`.
    pub cosmology_params: Vec4,
}

impl Default for VolumetricNebulaUniforms {
    fn default() -> Self {
        Self {
            box_min: Vec3::splat(-1100.0),
            step_count: 96,
            box_max: Vec3::splat(1100.0),
            absorption_coefficient: 0.025,
            scattering_albedo: 0.85,
            phase_g: 0.65,
            num_stars: 0,
            elapsed_years: 0.0,
            star_positions_and_cavities: [Vec4::ZERO; 16],
            star_colors_and_lum: [Vec4::ZERO; 16],
            cosmology_params: Vec4::ZERO,
        }
    }
}

/// Custom Bevy material for 3D raymarched Giant Molecular Clouds with dynamic ionization cavities
/// and live `96^3` GPU fluid density volume sampling.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub struct VolumetricNebulaMaterial {
    #[uniform(0)]
    pub uniforms: VolumetricNebulaUniforms,
    #[texture(1, dimension = "3d")]
    #[sampler(2)]
    pub density_volume: Option<Handle<Image>>,
}

impl Material for VolumetricNebulaMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/volumetric_nebula.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = Some(bevy::render::render_resource::Face::Front);
        Ok(())
    }
}

/// GPU uniform parameters for 3D volumetric circumstellar environments (LBV Homunculus bipolar
/// nebulae, Wolf-Rayet colliding-wind pinwheel spirals, AGB Carbon/Hypergiant detached shells,
/// Boson/Quark star relativistic lensing rings, and Herbig Ae/Be flared accretion envelopes).
#[derive(Clone, ShaderType, Debug, PartialEq)]
pub struct CircumstellarUniforms {
    /// xyz: star world position (AU), w: outer envelope radius (AU)
    pub center_and_outer_r: Vec4,
    /// x: inner star visual radius (AU), y: env_type (0..=5), z: sub_mode (0..=2), w: elapsed time (s)
    pub mode_and_time: Vec4,
    /// xyz: unit 3D spin / bipolar symmetry axis in world space, w: asymmetry / bipolarity factor
    pub spin_axis_and_asymmetry: Vec4,
    /// Primary emission / scattering color RGBA (inner ionized / reflection zone)
    pub primary_color: Vec4,
    /// Secondary emission / dust absorption color RGBA (outer shock / soot shell)
    pub secondary_color: Vec4,
    /// x: wind spiral pitch / shell frequency, y: clumping turbulence, z: optical density, w: pulse rate
    pub kinematics: Vec4,
}

impl Default for CircumstellarUniforms {
    fn default() -> Self {
        Self {
            center_and_outer_r: Vec4::new(0.0, 0.0, 0.0, 1.0),
            mode_and_time: Vec4::new(0.25, 0.0, 0.0, 0.0),
            spin_axis_and_asymmetry: Vec4::new(0.0, 1.0, 0.0, 1.0),
            primary_color: Vec4::new(0.45, 0.95, 1.65, 1.0),
            secondary_color: Vec4::new(1.35, 0.45, 0.22, 1.0),
            kinematics: Vec4::new(12.0, 1.0, 1.2, 1.0),
        }
    }
}

/// Custom Bevy material for 3D volumetric circumstellar nebulae, wind pinwheels, and relativistic lensing shells.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub struct CircumstellarMaterial {
    #[uniform(0)]
    pub uniforms: CircumstellarUniforms,
}

impl Material for CircumstellarMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/circumstellar.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}
