import bevy_pbr::render::{
    mesh_view_bindings::view,
    forward_io::{VertexOutput, FragmentOutput},
};


struct CometTailUniforms {
    // x: elapsed time (s), y: tail length (AU), z: coma radius (AU), w: activity scale
    params: vec4<f32>,
    // xyz: unit anti-solar vector, w: in-plane lag angle (rad)
    anti_solar_and_lag: vec4<f32>,
    // xyz: comet nucleus position in world space, w: tail mode (0.0 = tail, 1.0 = coma)
    nucleus_pos_and_type: vec4<f32>,
    // xyz: unit orbital velocity in-plane lag vector, w: dust_ratio (0.0 = pure ion, 1.0 = pure dust)
    velocity_and_activity: vec4<f32>,
    // RGBA: Type I Ion tail color (electric cyan / fluorescent blue)
    ion_color: vec4<f32>,
    // RGBA: Type II Dust tail color (warm golden-amber)
    dust_color: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> comet: CometTailUniforms;

const PI: f32 = 3.14159265359;
const TWO_PI: f32 = 6.28318530718;

fn safe_normalize(value: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    let magnitude = length(value);
    if (magnitude > 1e-6) {
        return value / magnitude;
    }
    return fallback;
}

@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    var out: FragmentOutput;

    let nuc_pos = comet.nucleus_pos_and_type.xyz;
    let mode = comet.nucleus_pos_and_type.w;
    let d_pos = in.world_position.xyz - nuc_pos;
    let dist_nuc = length(d_pos);

    let anti_solar = safe_normalize(comet.anti_solar_and_lag.xyz, vec3<f32>(1.0, 0.0, 0.0));
    let lag_dir = safe_normalize(comet.velocity_and_activity.xyz, vec3<f32>(0.0, 0.0, 1.0));
    let tail_len = max(comet.params.y, 0.08);
    let coma_r = max(comet.params.z, 0.002);
    let elapsed = comet.params.x;
    let activity = clamp(comet.params.w, 0.1, 5.0);
    let dust_ratio = clamp(comet.velocity_and_activity.w, 0.05, 0.95);

    // MODE 1.0: DIFFUSE COMA ENVELOPE (Spherical Sublimation Halo around Nucleus)
    if (mode > 0.5) {
        let cam_pos = view.world_position;
        let view_dir = safe_normalize(in.world_position.xyz - cam_pos, anti_solar);
        let v_to_nuc = nuc_pos - cam_pos;
        let dist_along_ray = dot(v_to_nuc, view_dir);
        let closest_point = cam_pos + view_dir * dist_along_ray;
        let r_perp = length(closest_point - nuc_pos);
        
        let rho_coma = r_perp / max(coma_r, 0.0001);
        if (rho_coma > 1.0) {
            discard;
        }

        // Volumetric path-length cross section through the sphere
        let volume_thickness = sqrt(max(0.0, 1.0 - rho_coma * rho_coma));

        // Concentric sublimation core glow vs outer gaseous halo
        let core_mask = exp(-rho_coma * rho_coma * 6.5) * volume_thickness;
        let halo_mask = pow(max(0.0, 1.0 - rho_coma), 2.2) * volume_thickness;

        // Sunward Whipple-Eddington fountain compression (fix positional offset)
        var dir_norm = vec3<f32>(0.0);
        if (r_perp > 0.0001) {
            dir_norm = safe_normalize(closest_point - nuc_pos, -anti_solar);
        } else {
            dir_norm = -anti_solar;
        }
        let sunward_dot = dot(dir_norm, -anti_solar);
        let bow_compression = 1.0 + 0.45 * max(0.0, sunward_dot);

// C2 Swan band emerald fluorescence mixed with dust-scattered sunlight
        let swan_emerald = vec3<f32>(0.20, 0.98, 0.72);
        let dust_coma = comet.dust_color.rgb * 1.1;
        
        let base_density = (core_mask + halo_mask * 0.35) * bow_compression * activity;
        // Reduce the massive multipliers so it's a soft glow, not a blown-out solid white sphere.
        let gas_rgb = mix(swan_emerald, vec3<f32>(0.96, 1.0, 0.98), clamp(core_mask * 1.5, 0.0, 1.0)) * (base_density * 0.8 * (1.0 - dust_ratio));
        let dust_rgb = dust_coma * (base_density * 0.6 * dust_ratio);

        // Vastly reduce occlusion alpha. A comet coma is optically thin gas and sparse dust.
        let occlusion_alpha = clamp(base_density * 0.04 * dust_ratio, 0.0, 0.60);
        let premultiplied_dust = dust_rgb * occlusion_alpha;
        let final_rgb = gas_rgb + premultiplied_dust;

        if (occlusion_alpha < 0.005 && base_density < 0.005) {
            discard;
        }

        out.color = vec4<f32>(final_rgb, occlusion_alpha);
        return out;
    }

    // MODE 0.0: DUAL VOLUMETRIC TAIL (Type I Ion Ribbon + Type II Curved Dust Fan)
    let z = dot(d_pos, anti_solar);
    if (z < 0.0 || z > tail_len) {
        discard;
    }

    let tau = clamp(z / tail_len, 0.0, 1.0);

    // Lateral position perpendicular to anti-solar axis
    let r_perp_vec = d_pos - z * anti_solar;
    let r_perp = length(r_perp_vec);

    // Expected local envelope radius from flared cone geometry
    let envelope_r = tail_len * (0.12 + 0.20 * dust_ratio) * pow(max(tau, 0.001), 0.75) + coma_r * 0.85 * (1.0 - tau);
    let rho = clamp(r_perp / max(envelope_r, 0.0001), 0.0, 1.0);

    // Volumetric path-length cross section & transverse silhouette edge fade (zero opacity at boundary)
    let volume_thickness = sqrt(max(0.0, 1.0 - rho * rho));
    let edge_fade = smoothstep(1.0, 0.35, rho) * volume_thickness;

    // Longitudinal base fade (starts inside coma) & tip fade (dissolves into space)
    let base_fade = smoothstep(0.0, 0.08, tau);
    let tip_fade = pow(1.0 - tau, 1.3);

    // A. TYPE I ION TAIL (Straight, narrow plasma ribbon along anti-solar line)
    let ion_width = envelope_r * 0.30;
    let rho_ion = r_perp / max(ion_width, 0.0001);
    let ion_radial = exp(-rho_ion * rho_ion * 3.8);

    // Braided helical Alfvén wave streamers
    let v_norm = lag_dir;
    let w_norm = safe_normalize(cross(anti_solar, v_norm), vec3<f32>(0.0, 1.0, 0.0));
    let phi = atan2(dot(r_perp_vec, w_norm), dot(r_perp_vec, v_norm));
    let wave_phase = 6.0 * phi - z * 18.0 + elapsed * 5.5;
    let cos_wp = cos(wave_phase);
    let streamer_mod = 0.75 + 0.25 * (cos_wp * cos_wp);

    // High-density ion knots travelling down the plasma column
    let knot_phase = (tau - elapsed * 0.35) * 4.0;
    let knot_pulse = pow(max(0.0, cos(TWO_PI * knot_phase)), 8.0) * 1.5;

    let ion_intensity = ion_radial * pow(1.0 - tau, 1.25) * streamer_mod * (1.0 + knot_pulse) * (1.0 - dust_ratio);

    // B. TYPE II DUST TAIL (Curved Keplerian fan lagging in the orbital plane)
    let lag_displacement = lag_dir * (z * 0.28 * pow(tau, 0.65));
    let d_dust_vec = r_perp_vec - lag_displacement;
    let r_dust = length(d_dust_vec);
    let dust_w = envelope_r * 0.85;
    let rho_dust = r_dust / max(dust_w, 0.0001);
    let dust_radial = smoothstep(1.15, 0.0, rho_dust);

    // Subtle syndyne dust release striations
    let syndyne_ripple = 0.88 + 0.12 * cos(z * 32.0 - tau * 8.0);

    // Forward sunlight scattering boost (Mie scattering on micron-sized dust grains)
    let cam_pos = view.world_position;
    let view_dir = safe_normalize(cam_pos - in.world_position.xyz, anti_solar);
    let cos_phase = dot(view_dir, -anti_solar);
    let mie_boost = 1.0 + 0.45 * pow(max(0.0, cos_phase), 3.0);

    let dust_intensity = dust_radial * pow(1.0 - tau, 1.1) * syndyne_ripple * mie_boost * dust_ratio;

    // C. COMBINED LUMINANCE & ALPHA
    let ion_rgb = comet.ion_color.rgb * (ion_intensity * 2.8 * activity);
    let dust_rgb = comet.dust_color.rgb * (dust_intensity * 1.8 * activity);
    
    // Calculate final alpha for background occlusion (dust occludes, ion is mostly transparent emission)
    let final_alpha = clamp((dust_intensity * 0.85) * edge_fade * base_fade * tip_fade * activity, 0.0, 0.95);

    if (final_alpha < 0.005 && ion_intensity < 0.005) {
        discard;
    }

    // Now uses AlphaMode::Premultiplied in Bevy.
    // Dust scatters and occludes (so we multiply by alpha).
    // Ion plasma is purely emissive additive light (so we DO NOT multiply by alpha, letting it add to the background).
    let premultiplied_dust = dust_rgb * final_alpha;
    let final_rgb = ion_rgb + premultiplied_dust;

    out.color = vec4<f32>(final_rgb, final_alpha);
    return out;
}
