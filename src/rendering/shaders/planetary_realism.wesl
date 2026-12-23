//! Stage 2 Planetary Realism WESL Library:
//! - Physical Schlick-Fresnel + GGX microfacet ocean sunglint (water & hydrocarbon seas)
//! - Chappuis-band (500-700 nm) stratospheric ozone twilight scattering
//! - Rayleigh-attenuated cloud sunset under-lighting
//! - Heightfield horizon self-shadowing helpers for close-up craters & mountains

const PI_REALISM: f32 = 3.14159265359;

/// GGX / Trowbridge-Reitz normal distribution function D(NdotH, alpha).
fn ggx_distribution(ndoth: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let denom_term = ndoth * ndoth * (a2 - 1.0) + 1.0;
    return a2 / max(PI_REALISM * denom_term * denom_term, 1e-5);
}

/// Schlick-GGX geometry term for microfacet masking/shadowing.
fn smith_geometry_schlick_ggx(ndotx: f32, k: f32) -> f32 {
    return ndotx / max(ndotx * (1.0 - k) + k, 1e-4);
}

/// Physical Schlick-Fresnel + two-scale GGX sea-state ocean sunglint for liquid H2O
/// and cryogenic hydrocarbon (CH4/C2H6) seas, modulated by wind/storm roughness.
fn evaluate_physical_ocean_sunglint(
    n_world: vec3<f32>,
    v_world: vec3<f32>,
    l_world: vec3<f32>,
    surface_dir: vec3<f32>,
    water_mask: f32,
    cloud_cover_alpha: f32,
    temp_k: f32,
    wind_roughness: f32,
    total_shadow: f32,
    cloud_shadow_transmittance: f32,
) -> vec3<f32> {
    if (water_mask <= 0.01 || cloud_cover_alpha >= 0.94) {
        return vec3<f32>(0.0);
    }

    let h_raw = l_world + v_world;
    let h_vec = select(n_world, normalize(h_raw), dot(h_raw, h_raw) > 1e-8);
    let ndoth = clamp(dot(n_world, h_vec), 0.0, 1.0);
    let ndotv = clamp(dot(n_world, v_world), 0.001, 1.0);
    let ndotl = clamp(dot(n_world, l_world), 0.0, 1.0);
    let vdoth = clamp(dot(v_world, h_vec), 0.0, 1.0);

    // Physical dielectric F0: liquid H2O (n=1.333 -> 0.020) vs cryogenic CH4/C2H6 (n~1.44 -> 0.033)
    let is_hydrocarbon = temp_k < 210.0;
    let f0 = select(0.020, 0.033, is_hydrocarbon);
    let fresnel = f0 + (1.0 - f0) * pow(max(1.0 - vdoth, 0.0), 5.0);

    // Two-scale sea state: sharp capillary sparkle + broader wind-driven swell corridor
    let wind_t = clamp(wind_roughness, 0.0, 1.0);
    let alpha_cap = mix(0.032, 0.125, wind_t);
    let alpha_swell = mix(0.135, 0.340, wind_t);

    let d_cap = ggx_distribution(ndoth, alpha_cap);
    let d_swell = ggx_distribution(ndoth, alpha_swell);

    let k_cap = ((alpha_cap + 1.0) * (alpha_cap + 1.0)) * 0.125;
    let g_cap = smith_geometry_schlick_ggx(ndotv, k_cap) * smith_geometry_schlick_ggx(max(ndotl, 0.001), k_cap);
    let spec_denom = max(4.0 * ndotv * max(ndotl, 0.02), 0.08);

    // Soft-clamped physical BRDF energy so sunglint blazes naturally in HDR without NaN spikes
    let brdf_core = min((d_cap * g_cap * fresnel) / spec_denom, 3.2);
    let brdf_corridor = min((d_swell * fresnel) * 0.42, 0.95);

    let sun_zenith = dot(surface_dir, l_world);
    let sun_elev_pos = smoothstep(-0.04, 0.14, sun_zenith);

    // Rayleigh-reddened solar disk tint at low solar elevation -> warm white-gold at high sun
    let glint_tint = select(
        mix(vec3<f32>(1.05, 0.44, 0.14), vec3<f32>(1.00, 0.97, 0.90), clamp(sun_zenith * 2.5, 0.0, 1.0)),
        mix(vec3<f32>(1.00, 0.56, 0.22), vec3<f32>(0.96, 0.84, 0.62), clamp(sun_zenith * 2.2, 0.0, 1.0)),
        is_hydrocarbon,
    );

    // Subtle grazing horizon Fresnel sky sheen across open ocean
    let horizon_fresnel = pow(max(1.0 - ndotv, 0.0), 4.0) * smoothstep(-0.08, 0.28, sun_zenith) * 0.14;
    let sky_sheen_tint = select(vec3<f32>(0.42, 0.68, 1.02), vec3<f32>(0.82, 0.64, 0.36), is_hydrocarbon);

    let open_sea_vis = water_mask * (1.0 - cloud_cover_alpha * 0.92) * total_shadow * cloud_shadow_transmittance;
    return (glint_tint * (brdf_core * 0.85 + brdf_corridor * 0.55) * sun_elev_pos + sky_sheen_tint * horizon_fresnel)
        * open_sea_vis;
}

/// Evaluates Rayleigh + Chappuis-band (500-700 nm) stratospheric ozone twilight scatter
/// along the planetary terminator. Healthy O2/O3 atmospheres show a deep cobalt-blue
/// "blue hour" band transitioning to warm amber-coral; depleted ozone pales the band.
fn evaluate_chappuis_twilight_scatter(
    base_col: vec3<f32>,
    geom_ndotl: f32,
    wrapped_ndotl: f32,
    has_atmo_wrap: bool,
    is_gas_giant: bool,
    ozone_health: f32,
    total_shadow: f32,
) -> vec3<f32> {
    let band_width = select(0.10, select(0.17, 0.12, is_gas_giant), has_atmo_wrap);
    let band_dist = (geom_ndotl + 0.02) / band_width;
    let twilight_band = exp(-(band_dist * band_dist));

    // Chappuis ozone absorption suppresses green/orange (500-700 nm) at grazing twilight,
    // deepening the post-sunset cobalt-indigo blue hour relative to bare Rayleigh air.
    let o3 = clamp(ozone_health, 0.0, 1.0);
    let bare_blue_hour = vec3<f32>(0.54, 0.68, 0.88);
    let chappuis_blue_hour = vec3<f32>(0.24, 0.54, 1.18);
    let post_sunset_tint = mix(bare_blue_hour, chappuis_blue_hour, o3);
    let solar_edge_tint = mix(vec3<f32>(1.06, 0.58, 0.32), vec3<f32>(1.14, 0.52, 0.28), o3 * 0.65);

    let terrestrial_twilight = mix(
        solar_edge_tint,
        post_sunset_tint,
        smoothstep(0.06, -0.17, geom_ndotl),
    );
    let giant_twilight = mix(
        vec3<f32>(0.94, 0.74, 0.36),
        vec3<f32>(0.34, 0.28, 0.18),
        smoothstep(0.05, -0.14, geom_ndotl),
    );

    let atmo_tint = select(terrestrial_twilight, giant_twilight, is_gas_giant);
    let twilight_tint = select(vec3<f32>(0.95, 0.88, 0.80), atmo_tint, has_atmo_wrap);
    let base_strength = select(0.08, select(0.24 + o3 * 0.08, 0.09, is_gas_giant), has_atmo_wrap);

    return base_col * twilight_tint * twilight_band * max(wrapped_ndotl, 0.18) * base_strength * total_shadow;
}

/// Evaluates cloud illumination with Rayleigh-reddened sunset under-lighting and
/// anvil-top vs cloud-base contrast near the twilight terminator.
fn evaluate_cloud_sunset_lighting(
    ndotl: f32,
    total_alpha: f32,
    alpha_high: f32,
    self_shadow: f32,
    sunlit_ridge: f32,
    powder_effect: f32,
    silver_lining: f32,
    boil_steam_factor: f32,
) -> vec3<f32> {
    let twilight_cloud_zone = smoothstep(0.30, -0.05, ndotl) * smoothstep(-0.26, -0.02, ndotl);
    let underlit_zone = smoothstep(0.16, -0.04, ndotl) * smoothstep(-0.22, -0.06, ndotl);

    let cloud_base_tint = mix(
        vec3<f32>(0.76, 0.83, 0.93),
        vec3<f32>(0.99, 0.995, 1.00),
        clamp(self_shadow * sunlit_ridge * (0.52 + 0.48 * powder_effect), 0.0, 1.0),
    );

    // Warm Rayleigh coral on upper decks + deeper crimson-amber grazing under-lighting on thin edges
    let sunset_coral = vec3<f32>(1.10, 0.60, 0.36);
    let underlit_crimson = vec3<f32>(1.18, 0.42, 0.22);
    var lit_col = mix(cloud_base_tint, cloud_base_tint * sunset_coral, twilight_cloud_zone * 0.72);
    let underlit_weight = underlit_zone * (0.35 + alpha_high * 0.55) * (1.0 - total_alpha * 0.32);
    lit_col = mix(lit_col, lit_col * underlit_crimson, clamp(underlit_weight, 0.0, 0.65));
    lit_col += vec3<f32>(1.0, 0.95, 0.86) * silver_lining;
    return mix(lit_col, vec3<f32>(0.99, 1.0, 1.0), boil_steam_factor * 0.65);
}

/// Evaluates horizon occlusion contribution for a single heightfield raymarch step
/// toward a low-angle star across craters and mountain ridges.
fn horizon_ray_step_occlusion(
    sample_height: f32,
    base_height: f32,
    angular_dist: f32,
    sun_elev_tan: f32,
) -> f32 {
    let ray_height = base_height + angular_dist * sun_elev_tan;
    let excess = sample_height - ray_height;
    return smoothstep(0.0, max(angular_dist * 0.22, 0.0004), excess);
}
