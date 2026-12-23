//! Stage 3 Stellar Photosphere & 3D Volumetric Corona WESL Library:
//! - Physical Eddington-quadratic wavelength-dependent RGB limb darkening
//! - Fast-rotator von Zeipel gravity darkening (hotter poles, cooler equators)
//! - Active-latitude limb-brightened magnetic faculae plages
//! - 3D volumetric raymarched coronal helmet streamers & twisted magnetic prominence arches

const PI_STELLAR: f32 = 3.14159265359;

/// Wavelength-dependent quadratic limb darkening:
///   I_lambda(mu) = 1 - u1_lambda * (1 - mu) - u2_lambda * (1 - mu)^2
/// Blue photons experience higher continuous opacity than red photons, producing
/// warm reddened limbs on solar/cool stars and crisp violet-blue limbs on O/B stars.
fn evaluate_wavelength_limb_darkening(mu_in: f32, temp_k: f32) -> vec3<f32> {
    let mu = clamp(mu_in, 0.0, 1.0);
    let one_m_mu = 1.0 - mu;
    let one_m_mu2 = one_m_mu * one_m_mu;

    // Smoothly interpolate Claret (2011) RGB quadratic coefficients from cool M/K/G to hot A/B/O stars
    let hot_t = clamp((temp_k - 3200.0) / 14000.0, 0.0, 1.0);
    let u1_rgb = mix(
        vec3<f32>(0.42, 0.58, 0.76), // Cool/solar photosphere (strong blue drop -> warm copper limb)
        vec3<f32>(0.16, 0.24, 0.34), // Hot radiative O/B/Pop-III photosphere (flatter, bluer limb)
        hot_t,
    );
    let u2_rgb = mix(
        vec3<f32>(0.24, 0.22, 0.16),
        vec3<f32>(0.18, 0.20, 0.22),
        hot_t,
    );

    let raw_ld = vec3<f32>(1.0) - u1_rgb * one_m_mu - u2_rgb * one_m_mu2;
    // Normalize against scalar limb darkening so we enhance chromaticity without over-darkening centers
    let avg_ld = max((raw_ld.r + raw_ld.g + raw_ld.b) / 3.0, 0.12);
    let chromatic_ratio = clamp(raw_ld / avg_ld, vec3<f32>(0.72), vec3<f32>(1.32));
    return chromatic_ratio * clamp(avg_ld, 0.22, 1.0);
}

/// Physical von Zeipel gravity darkening for rapidly rotating oblate stars:
///   T_eff(lat) / T_pole = (g_eff / g_pole)^beta
///   beta = 0.25 for radiative envelopes (T > 6500 K), 0.08 for convective envelopes.
/// Returns an RGB flux & temperature-shift multiplier (hotter blue-white poles, cooler amber equator).
fn evaluate_von_zeipel_gravity_darkening(sin_lat: f32, oblateness: f32, temp_k: f32) -> vec3<f32> {
    let f = clamp(oblateness, 0.0, 0.24);
    if (f <= 0.004) {
        return vec3<f32>(1.0);
    }

    let cos2_lat = max(1.0 - sin_lat * sin_lat, 0.0);
    // Effective gravity drops near the equator as centrifugal acceleration opposes GM/R^2
    let g_ratio = clamp(1.0 - f * 2.4 * cos2_lat, 0.32, 1.0);
    let beta = select(0.08, 0.25, temp_k > 6500.0);
    let t_ratio = pow(g_ratio, beta);

    // Bolometric flux scales ~ T^4 (softened for HDR viewport legibility)
    let flux_scale = clamp(pow(t_ratio, 2.2) * (1.0 + f * 0.55), 0.45, 1.38);
    // Chromatic shift: hotter poles shift subtly blue-white, cooler equator shifts warm gold-amber
    let cool_shift = clamp((1.0 - t_ratio) * 2.8, 0.0, 1.0);
    let tint = mix(
        vec3<f32>(0.94, 0.98, 1.08),
        vec3<f32>(1.14, 0.88, 0.66),
        cool_shift,
    );
    return tint * flux_scale;
}

/// Evaluates limb-brightened magnetic faculae plages near active latitudes (Wilson depression effect).
fn evaluate_magnetic_faculae_glow(
    p_surf: vec3<f32>,
    sin_lat: f32,
    ndotv: f32,
    mag_gauss: f32,
    temp_k: f32,
) -> vec3<f32> {
    if (temp_k > 9500.0 || temp_k < 2200.0) {
        return vec3<f32>(0.0);
    }
    let mag_activity = clamp(log2(max(mag_gauss, 1.0) + 1.0) / 10.0, 0.08, 1.0);
    // Active butterfly-diagram belts around +/- 12..38 deg latitude
    let abs_lat = abs(sin_lat);
    let active_belt = exp(-pow((abs_lat - 0.34) / 0.22, 2.0));
    // Faculae are brightest near the limb (mu ~ 0.15..0.55) where hot bright walls of flux tubes are exposed
    let limb_window = smoothstep(0.04, 0.22, ndotv) * (1.0 - smoothstep(0.32, 0.68, ndotv));
    let cell_pat = sin(p_surf.x * 29.0 + p_surf.z * 23.0) * cos(p_surf.y * 31.0 - p_surf.x * 17.0);
    let plage = smoothstep(0.42, 0.88, cell_pat * 0.5 + 0.5);
    return vec3<f32>(1.12, 1.04, 0.92) * (active_belt * limb_window * plage * mag_activity * 0.38);
}

fn corona_hash3(p: vec3<f32>) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn corona_noise3(x: vec3<f32>) -> f32 {
    let i = floor(x);
    let f = fract(x);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(
            mix(corona_hash3(i + vec3<f32>(0.0, 0.0, 0.0)), corona_hash3(i + vec3<f32>(1.0, 0.0, 0.0)), u.x),
            mix(corona_hash3(i + vec3<f32>(0.0, 1.0, 0.0)), corona_hash3(i + vec3<f32>(1.0, 1.0, 0.0)), u.x),
            u.y,
        ),
        mix(
            mix(corona_hash3(i + vec3<f32>(0.0, 0.0, 1.0)), corona_hash3(i + vec3<f32>(1.0, 0.0, 1.0)), u.x),
            mix(corona_hash3(i + vec3<f32>(0.0, 1.0, 1.0)), corona_hash3(i + vec3<f32>(1.0, 1.0, 1.0)), u.x),
            u.y,
        ),
        u.z,
    );
}

/// Evaluates 3D volumetric raymarched coronal streamers, polar coronal holes, and
/// twisted dipole magnetic prominence arches glowing in H-alpha / He-II chromospheric plasma.
fn evaluate_3d_volumetric_corona(
    ray_origin: vec3<f32>,
    ray_dir: vec3<f32>,
    center: vec3<f32>,
    r_star: f32,
    r_outer: f32,
    s_axis: vec3<f32>,
    corona_rgb: vec3<f32>,
    chromo_rgb: vec3<f32>,
    flare_boost: f32,
    sim_time: f32,
) -> vec4<f32> {
    // Ray-sphere intersection with outer coronal volume
    let oc = ray_origin - center;
    let b = dot(oc, ray_dir);
    let c_outer = dot(oc, oc) - r_outer * r_outer;
    let disc_outer = b * b - c_outer;
    if (disc_outer <= 0.0) {
        return vec4<f32>(0.0);
    }
    let sqrt_outer = sqrt(disc_outer);
    let t_start = max(-b - sqrt_outer, 0.0);
    var t_end = -b + sqrt_outer;
    if (t_end <= t_start) {
        return vec4<f32>(0.0);
    }

    // Stop march cleanly at the stellar photosphere when looking across the disk
    let c_star = dot(oc, oc) - r_star * r_star;
    let disc_star = b * b - c_star;
    var hits_star = false;
    if (disc_star > 0.0) {
        let t_star_near = -b - sqrt(disc_star);
        if (t_star_near > t_start) {
            t_end = min(t_end, t_star_near);
            hits_star = true;
        }
    }

    let path_len = t_end - t_start;
    if (path_len <= 1e-6) {
        return vec4<f32>(0.0);
    }

    let s_ref = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(0.0, 1.0, 0.0), abs(s_axis.z) > 0.92);
    let tan_u = normalize(cross(s_axis, s_ref));
    let tan_v = cross(s_axis, tan_u);

    let corona_thick = max(r_outer - r_star, 1e-6);
    let steps: i32 = 8;
    let dt = path_len / f32(steps);
    let step_norm = dt / max(r_outer, 1e-6);

    var accum_rgb = vec3<f32>(0.0);
    var accum_alpha = 0.0;

    for (var i: i32 = 0; i < steps; i = i + 1) {
        let t_s = t_start + (f32(i) + 0.5) * dt;
        let p_rel = (ray_origin + ray_dir * t_s) - center;
        let r = length(p_rel);
        let rho = clamp((r - r_star) / corona_thick, 0.0, 1.0);
        if (rho >= 0.98) {
            continue;
        }

        let dir = p_rel / max(r, 1e-6);
        let sin_lat = dot(dir, s_axis);
        let cos2_lat = max(1.0 - sin_lat * sin_lat, 0.0);
        let az = atan2(dot(dir, tan_v), dot(dir, tan_u));

        // Smooth radial boundary fade strictly inside r_outer (eliminates any spherical rim outline)
        let boundary_fade = smoothstep(0.98, 0.58, rho);

        // 1. 3D K-corona helmet streamers (equatorial closed-field cusps) + polar fast-wind plumes
        let swirl_az = az - sim_time * 0.14 - rho * 1.15;
        let turb = corona_noise3(vec3<f32>(cos(swirl_az) * 2.2, sin_lat * 3.4, sin(swirl_az) * 2.2 + rho * 3.0 - sim_time * 0.22));
        let helmet_cusp = pow(cos2_lat, 1.45) * exp(-3.6 * rho) * (0.55 + turb * 0.85);
        let polar_plume = pow(abs(sin_lat), 2.4) * exp(-4.8 * rho) * (0.45 + 0.55 * sin(az * 11.0 + sim_time * 0.4)) * 0.35;
        let streamer_dens = (helmet_cusp + polar_plume) * boundary_fade;

        // 2. 3D Twisted Magnetic Prominence Arches (dipole flux-rope loops r = r_apex * cos^2(lat_local))
        var prom_dens = 0.0;
        if (rho < 0.62) {
            let loop_count = 6.0;
            let loop_az = az - sim_time * 0.09;
            let sector_idx = floor((loop_az + PI_STELLAR) / (2.0 * PI_STELLAR) * loop_count);
            let sector_center = (sector_idx + 0.5) * (2.0 * PI_STELLAR / loop_count) - PI_STELLAR;
            let d_az = loop_az - sector_center;
            // Alternate northern & southern active-latitude footpoints (+/- 18..34 deg)
            let hemi = select(-1.0, 1.0, (i32(sector_idx) & 1) == 0);
            let lat_center = hemi * (0.28 + 0.10 * sin(sector_idx * 2.7));
            let d_lat = sin_lat - lat_center;

            // Arch apex height expands dynamically during active superflares / CMEs
            let arch_span = 0.24 + 0.08 * sin(sector_idx * 1.9 + sim_time * 0.18);
            let arch_coord = clamp(d_az / max(arch_span, 0.08), -1.25, 1.25);
            let arch_profile = max(1.0 - arch_coord * arch_coord, 0.0);
            let apex_rho = (0.16 + 0.12 * fract(sector_idx * 0.61803)) * (1.0 + flare_boost * 0.52);
            let target_rho = apex_rho * pow(arch_profile, 0.72);

            // Helical flux-rope braiding along the arch
            let twist_lat = 0.032 * sin(arch_coord * 7.5 + sim_time * 1.6 + sector_idx);
            let tube_r = sqrt(pow((rho - target_rho) / 0.042, 2.0) + pow((d_lat - twist_lat) / 0.046, 2.0));
            let arch_mask = smoothstep(1.0, 0.18, abs(arch_coord)) * exp(-tube_r * tube_r * 1.6);
            let plasma_knot = 0.65 + 0.35 * sin(arch_coord * 12.0 - sim_time * 2.4 + sector_idx * 3.1);
            prom_dens = arch_mask * plasma_knot * (0.85 + flare_boost * 0.95) * boundary_fade;
        }

        // Accumulate volumetric emission
        let slice_corona = corona_rgb * streamer_dens * (1.15 + flare_boost * 0.45);
        let slice_prom = chromo_rgb * prom_dens * 2.45;
        let slice_rgb = (slice_corona + slice_prom) * step_norm * 2.6;
        let slice_a = clamp((streamer_dens * 0.9 + prom_dens * 1.4) * step_norm * 2.2, 0.0, 0.65);

        accum_rgb += slice_rgb * (1.0 - accum_alpha * 0.45);
        accum_alpha = clamp(accum_alpha + slice_a * (1.0 - accum_alpha), 0.0, 0.92);
    }

    // Keep foreground disk subtle so convective granulation & sunspots remain crisp on the photosphere
    let disk_scale = select(1.0, 0.32, hits_star);
    return vec4<f32>(accum_rgb * disk_scale, accum_alpha * disk_scale);
}
