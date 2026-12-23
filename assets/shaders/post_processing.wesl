import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct PostProcessingSettings {
    exposure: f32,
    bloom_intensity: f32,
    lensing_strength: f32,
    tonemapping_mode: u32,
    black_hole_screen_pos: vec2<f32>,
    hazard_flash_intensity: f32,
    time: f32,
    shockwave_phase: f32,
    shockwave_amplitude: f32,
    shockwave_center: vec2<f32>,
    lens0_pos_and_radii: vec4<f32>,
    lens0_spin_and_strength: vec4<f32>,
    lens1_pos_and_radii: vec4<f32>,
    lens1_spin_and_strength: vec4<f32>,
    optics_params: vec4<f32>,
}

@group(0) @binding(0) var screen_texture: texture_2d<f32>;
@group(0) @binding(1) var screen_sampler: sampler;
@group(0) @binding(2) var<uniform> settings: PostProcessingSettings;

struct GrLensResult {
    uv: vec2<f32>,
    ca_delta: vec2<f32>,
    secondary_uv: vec2<f32>,
    secondary_weight: f32,
    photon_ring_boost: f32,
}

/// Evaluates Schwarzschild + Kerr frame-dragging deflection and secondary Einstein-ring image
/// coordinates for a single compact gravitational lens in aspect-corrected viewport coordinates.
fn evaluate_gr_lens(
    uv: vec2<f32>,
    pos_and_radii: vec4<f32>,
    spin_and_strength: vec4<f32>,
) -> GrLensResult {
    var res: GrLensResult;
    res.uv = uv;
    res.ca_delta = vec2<f32>(0.0);
    res.secondary_uv = uv;
    res.secondary_weight = 0.0;
    res.photon_ring_boost = 0.0;

    let strength = spin_and_strength.z;
    let theta_e = pos_and_radii.z;
    let r_shadow = pos_and_radii.w;
    if (strength <= 0.001 || theta_e <= 0.0015) {
        return res;
    }

    let aspect = max(spin_and_strength.w, 0.25);
    let center = pos_and_radii.xy;
    let d_iso = vec2<f32>((uv.x - center.x) * aspect, uv.y - center.y);
    let r = length(d_iso);

    // Smooth outer window out to 6.5 Einstein radii so far-field pixels remain untouched
    let outer_limit = theta_e * 6.5;
    if (r >= outer_limit) {
        return res;
    }

    let d_dir = d_iso / max(r, 1e-5);
    let tang = vec2<f32>(-d_dir.y, d_dir.x);
    let kerr_spin = spin_and_strength.xy;

    // Asymmetric Kerr frame-dragging shifts the effective photon-sphere impact parameter
    let prograde_align = dot(tang, kerr_spin);
    let r_eff = max(r * (1.0 - prograde_align * 0.14), 1e-5);
    let window = smoothstep(outer_limit, theta_e * 1.35, r);

    // Protect the interior of the event-horizon shadow disk so the 3D accretion disk & horizon stay crisp
    let outside_shadow = smoothstep(r_shadow * 0.88, r_shadow * 1.12, r);
    let defl_raw = (theta_e * theta_e) / (r_eff + theta_e * 0.22);
    let defl = min(defl_raw, r * 0.88) * strength * window * outside_shadow;

    // Subtle azimuthal Kerr frame-dragging swirl near the photon sphere (r < 3.5 theta_E)
    let swirl_env = exp(-r / max(theta_e * 1.55, 0.004)) * outside_shadow * window;
    let kerr_swirl = tang * (length(kerr_spin) * 0.24 * theta_e * swirl_env * strength);

    let shift_iso = d_dir * defl - kerr_swirl;
    let inv_aspect = vec2<f32>(1.0 / aspect, 1.0);
    res.uv = clamp(uv - shift_iso * inv_aspect, vec2<f32>(0.001), vec2<f32>(0.999));

    // Subtle gravitational chromatic dispersion near strong-field photon trajectories
    res.ca_delta = d_dir * (defl * 0.032) * inv_aspect;

    // Secondary inverted Einstein-ring lensed image (theta_- branch) outside the photon shadow
    if (r > r_shadow * 0.90 && r < theta_e * 2.8) {
        let r_sec = clamp((theta_e * theta_e) / max(r, r_shadow * 0.72) - r * 0.35, 0.0, theta_e * 4.0);
        res.secondary_uv = clamp(
            center - (d_dir * r_sec) * inv_aspect,
            vec2<f32>(0.001),
            vec2<f32>(0.999),
        );
        let ring_band = exp(-pow((r - theta_e * 0.92) / max(theta_e * 0.44, 0.004), 2.0));
        res.secondary_weight = ring_band * outside_shadow * strength * 0.48;
    }

    // Razor-thin gravitational magnification boost right along the photon ring (r ~ 1.06 r_shadow)
    let pr_dist = (r - r_shadow * 1.08) / max(r_shadow * 0.16, 0.0022);
    res.photon_ring_boost = exp(-(pr_dist * pr_dist)) * strength * 0.42;

    return res;
}

/// Samples a single directional diffraction spike axis with wavelength-dependent spectral fringing.
fn sample_diffraction_axis(
    uv: vec2<f32>,
    axis_dir: vec2<f32>,
    inv_aspect: vec2<f32>,
    threshold: f32,
    axis_weight: f32,
) -> vec3<f32> {
    var accum = vec3<f32>(0.0);
    // 7 logarithmically spaced bidirectional taps (0.004 -> 0.088 of viewport height)
    let offsets = array<f32, 7>(0.004, 0.009, 0.017, 0.029, 0.045, 0.065, 0.088);
    let weights = array<f32, 7>(0.34, 0.26, 0.19, 0.13, 0.085, 0.052, 0.028);

    for (var i: i32 = 0; i < 7; i = i + 1) {
        let d = offsets[i];
        let w = weights[i] * axis_weight;

        // Chromatic grating dispersion: red diffracts wider (1.07x), blue tighter (0.92x)
        let step_r = axis_dir * (d * 1.07) * inv_aspect;
        let step_g = axis_dir * d * inv_aspect;
        let step_b = axis_dir * (d * 0.92) * inv_aspect;

        let rp = textureSampleLevel(screen_texture, screen_sampler, clamp(uv + step_r, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).r;
        let rn = textureSampleLevel(screen_texture, screen_sampler, clamp(uv - step_r, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).r;
        let gp = textureSampleLevel(screen_texture, screen_sampler, clamp(uv + step_g, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).g;
        let gn = textureSampleLevel(screen_texture, screen_sampler, clamp(uv - step_g, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).g;
        let bp = textureSampleLevel(screen_texture, screen_sampler, clamp(uv + step_b, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).b;
        let bn = textureSampleLevel(screen_texture, screen_sampler, clamp(uv - step_b, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).b;

        let pos_ex = clamp(vec3<f32>(rp, gp, bp) - vec3<f32>(threshold), vec3<f32>(0.0), vec3<f32>(6.0));
        let neg_ex = clamp(vec3<f32>(rn, gn, bn) - vec3<f32>(threshold), vec3<f32>(0.0), vec3<f32>(6.0));
        accum += (pos_ex + neg_ex) * w;
    }

    return accum;
}

/// Evaluates physical Hubble (4-spike) or JWST (6-spike + 2 weak horizontal) aperture diffraction PSF.
fn evaluate_telescope_diffraction(uv: vec2<f32>, optics: vec4<f32>) -> vec3<f32> {
    let mode = optics.x;
    let intensity = optics.y;
    if (mode < 0.5 || intensity <= 0.001) {
        return vec3<f32>(0.0);
    }

    let threshold = max(optics.z, 0.5);
    let inv_aspect = vec2<f32>(1.0 / max(optics.w, 0.25), 1.0);
    var psf = vec3<f32>(0.0);

    if (mode < 1.5) {
        // Hubble Space Telescope: 4-spike orthogonal secondary-spider diffraction (45 deg & 135 deg)
        let diag1 = vec2<f32>(0.70710678, 0.70710678);
        let diag2 = vec2<f32>(-0.70710678, 0.70710678);
        psf += sample_diffraction_axis(uv, diag1, inv_aspect, threshold, 0.55);
        psf += sample_diffraction_axis(uv, diag2, inv_aspect, threshold, 0.55);
    } else {
        // JWST NIRCam: 6 primary hexagonal-segment spikes (30, 90, 150 deg) + 2 weak horizontal strut spikes (0 deg)
        let ax_vert = vec2<f32>(0.0, 1.0);
        let ax_30 = vec2<f32>(0.8660254, 0.5);
        let ax_150 = vec2<f32>(-0.8660254, 0.5);
        let ax_horiz = vec2<f32>(1.0, 0.0);
        psf += sample_diffraction_axis(uv, ax_vert, inv_aspect, threshold, 0.44);
        psf += sample_diffraction_axis(uv, ax_30, inv_aspect, threshold, 0.44);
        psf += sample_diffraction_axis(uv, ax_150, inv_aspect, threshold, 0.44);
        psf += sample_diffraction_axis(uv, ax_horiz, inv_aspect, threshold, 0.16);
    }

    return psf * intensity;
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    var uv = in.uv;
    var ca_shift = vec2<f32>(0.0);

    // 1. Relativistic Gravitational-Wave Ripples & Metric Perturbations (h+ / hx strain waves)
    if (settings.shockwave_amplitude > 0.001) {
        let to_shock = uv - settings.shockwave_center;
        let shock_dist = length(to_shock);
        let wave_phase = shock_dist * 38.0 - settings.shockwave_phase * 12.0;
        let ripple_falloff = exp(-shock_dist * 3.5);
        let ripple = sin(wave_phase) * ripple_falloff * settings.shockwave_amplitude * 0.035;
        let shock_dir = normalize(to_shock + vec2<f32>(1e-5));
        uv = uv + shock_dir * ripple;
        ca_shift += shock_dir * (abs(ripple) * 1.8);
    }

    // 2. Full-Scene General Relativistic Gravitational Lensing (up to 2 dominant compact lenses)
    let lens0 = evaluate_gr_lens(uv, settings.lens0_pos_and_radii, settings.lens0_spin_and_strength);
    uv = lens0.uv;
    ca_shift += lens0.ca_delta;

    let lens1 = evaluate_gr_lens(uv, settings.lens1_pos_and_radii, settings.lens1_spin_and_strength);
    uv = lens1.uv;
    ca_shift += lens1.ca_delta;

    // 3. Chromatic Aberration Sampling on HDR Scene (textureSampleLevel avoids non-uniform control flow UB)
    var hdr_color: vec3<f32>;
    if (dot(ca_shift, ca_shift) > 1e-7) {
        let r_ch = textureSampleLevel(screen_texture, screen_sampler, clamp(uv + ca_shift, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).r;
        let g_ch = textureSampleLevel(screen_texture, screen_sampler, uv, 0.0).g;
        let b_ch = textureSampleLevel(screen_texture, screen_sampler, clamp(uv - ca_shift, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).b;
        hdr_color = vec3<f32>(r_ch, g_ch, b_ch);
    } else {
        hdr_color = textureSampleLevel(screen_texture, screen_sampler, uv, 0.0).rgb;
    }

    // 4. Secondary Inverted Einstein-Ring Lensed Arcs & Photon-Ring Gravitational Magnification
    if (lens0.secondary_weight > 0.002) {
        let sec0 = textureSampleLevel(screen_texture, screen_sampler, lens0.secondary_uv, 0.0).rgb;
        let sec_lum0 = max(sec0.r, max(sec0.g, sec0.b));
        hdr_color += sec0 * lens0.secondary_weight * smoothstep(0.04, 0.55, sec_lum0);
    }
    if (lens1.secondary_weight > 0.002) {
        let sec1 = textureSampleLevel(screen_texture, screen_sampler, lens1.secondary_uv, 0.0).rgb;
        let sec_lum1 = max(sec1.r, max(sec1.g, sec1.b));
        hdr_color += sec1 * lens1.secondary_weight * smoothstep(0.04, 0.55, sec_lum1);
    }
    let pr_boost = lens0.photon_ring_boost + lens1.photon_ring_boost;
    if (pr_boost > 0.002) {
        // Amplify existing lensed photon-sphere light with subtle gravitational blueshift tint
        hdr_color += hdr_color * vec3<f32>(0.92, 0.98, 1.12) * pr_boost;
    }

    // 5. Physical Telescope Aperture Diffraction PSF (Hubble 4-spike / JWST 6+2-spike)
    hdr_color += evaluate_telescope_diffraction(uv, settings.optics_params);

    // 6. Cosmic Hazard Shockwave Flash (Ionizing radiation burst overlay)
    if (settings.hazard_flash_intensity > 0.001) {
        let flash_glow = vec3<f32>(1.4, 2.1, 3.2); // Blinding Cherenkov / ionizing cyan-violet
        hdr_color = mix(hdr_color, flash_glow, clamp(settings.hazard_flash_intensity * 0.75, 0.0, 0.95));
    }

    return vec4<f32>(hdr_color, 1.0);
}
