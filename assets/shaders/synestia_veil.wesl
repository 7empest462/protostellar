import bevy_pbr::render::{
    mesh_view_bindings::view,
    forward_io::VertexOutput,
};

struct SynestiaVeilUniforms {
    /// xyz = host planet world center, w = outer bounding radius in render units
    center_and_radius: vec4<f32>,
    /// x = normalized impact age (0..1), y = inner magma temp (K), z = visual time (s), w = opacity scale
    state_params: vec4<f32>,
    /// xyz = unit star direction in world space, w = host planet inner radius fraction (0.15..0.55)
    star_dir_and_inner: vec4<f32>,
    /// xyz = host spin / angular momentum axis in world space, w = torus flattening (0.25..0.65)
    spin_axis_and_flat: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> synestia: SynestiaVeilUniforms;

fn syn_hash3(p: vec3<f32>) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn syn_noise3(x: vec3<f32>) -> f32 {
    let i = floor(x);
    let f = fract(x);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(
            mix(syn_hash3(i + vec3<f32>(0.0, 0.0, 0.0)), syn_hash3(i + vec3<f32>(1.0, 0.0, 0.0)), u.x),
            mix(syn_hash3(i + vec3<f32>(0.0, 1.0, 0.0)), syn_hash3(i + vec3<f32>(1.0, 1.0, 0.0)), u.x),
            u.y,
        ),
        mix(
            mix(syn_hash3(i + vec3<f32>(0.0, 0.0, 1.0)), syn_hash3(i + vec3<f32>(1.0, 0.0, 1.0)), u.x),
            mix(syn_hash3(i + vec3<f32>(0.0, 1.0, 1.0)), syn_hash3(i + vec3<f32>(1.0, 1.0, 1.0)), u.x),
            u.y,
        ),
        u.z,
    );
}

fn syn_fbm(p_in: vec3<f32>) -> f32 {
    var p = p_in;
    var v = 0.0;
    var a = 0.52;
    for (var i: i32 = 0; i < 3; i = i + 1) {
        v += a * syn_noise3(p);
        p = p * 2.06 + vec3<f32>(3.1, 7.4, 5.2);
        a *= 0.48;
    }
    return v;
}

/// Maps incandescent silicate-vapor / magma temperature (K) to physical HDR thermal RGB.
fn magma_vapor_rgb(temp_k: f32) -> vec3<f32> {
    let t = clamp((temp_k - 900.0) / 3100.0, 0.0, 1.0);
    let cool_ember = vec3<f32>(0.42, 0.06, 0.015);
    let molten_orange = vec3<f32>(1.35, 0.36, 0.06);
    let hot_gold = vec3<f32>(2.40, 1.55, 0.65);
    let white_vapor = vec3<f32>(3.20, 2.85, 2.35);
    if (t < 0.35) {
        return mix(cool_ember, molten_orange, t / 0.35);
    } else if (t < 0.72) {
        return mix(molten_orange, hot_gold, (t - 0.35) / 0.37);
    }
    return mix(hot_gold, white_vapor, (t - 0.72) / 0.28);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let center = synestia.center_and_radius.xyz - view.world_position;
    let r_outer = max(synestia.center_and_radius.w, 1e-6);
    let ray_dir = normalize(in.world_position.xyz - view.world_position);

    // Ray-sphere intersection with bounding volume in camera-relative coordinates
    let oc = -center;
    let b = dot(oc, ray_dir);
    let c = dot(oc, oc) - r_outer * r_outer;
    let disc = b * b - c;
    if (disc <= 0.0) {
        discard;
    }
    let sqrt_d = sqrt(disc);
    let t_start = max(-b - sqrt_d, 0.0);
    var t_end = -b + sqrt_d;
    if (t_end <= t_start) {
        discard;
    }

    // Stop cleanly at the inner remnant planet sphere so the veil wraps around it
    let r_inner = r_outer * clamp(synestia.star_dir_and_inner.w, 0.14, 0.58);
    let c_in = dot(oc, oc) - r_inner * r_inner;
    let disc_in = b * b - c_in;
    if (disc_in > 0.0) {
        let t_in_near = -b - sqrt(disc_in);
        if (t_in_near > t_start) {
            t_end = min(t_end, t_in_near);
        }
    }

    let path_len = t_end - t_start;
    if (path_len <= 1e-6) {
        discard;
    }

    var s_axis = synestia.spin_axis_and_flat.xyz;
    if (length(s_axis) < 0.1) {
        s_axis = vec3<f32>(0.0, 1.0, 0.0);
    } else {
        s_axis = normalize(s_axis);
    }
    let s_ref = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(0.0, 1.0, 0.0), abs(s_axis.z) > 0.92);
    let tan_u = normalize(cross(s_axis, s_ref));
    let tan_v = cross(s_axis, tan_u);

    var star_dir = synestia.star_dir_and_inner.xyz;
    if (length(star_dir) < 0.1) {
        star_dir = vec3<f32>(1.0, 0.2, 0.0);
    } else {
        star_dir = normalize(star_dir);
    }

    let age = clamp(synestia.state_params.x, 0.0, 1.0);
    let base_temp = max(synestia.state_params.y, 900.0);
    // Bounded impact-local timer (seconds since impact, ~0..14s) so shear never aliases into stripes
    let impact_t = min(max(synestia.state_params.z, 0.0), 30.0);
    let opacity_scale = clamp(synestia.state_params.w, 0.0, 1.5);
    let torus_flat = clamp(synestia.spin_axis_and_flat.w, 0.24, 0.72);

    // 24 steps + Interleaved Gradient Noise (IGN) ray-start jitter eliminates concentric slice banding
    let steps: i32 = 24;
    let dt = path_len / f32(steps);
    let step_norm = dt / r_outer;
    let ign = fract(52.9829189 * fract(dot(in.position.xy, vec2<f32>(0.06711056, 0.00583715))));

    var accum_rgb = vec3<f32>(0.0);
    var accum_alpha = 0.0;

    for (var i: i32 = 0; i < steps; i = i + 1) {
        let t_s = t_start + (f32(i) + ign) * dt;
        let p_rel = (ray_dir * t_s - center) / r_outer;
        let r = length(p_rel);
        // Strictly fade to zero inside r <= 0.94 so no spherical shell boundary is ever visible
        if (r >= 0.94 || r <= 0.12) {
            continue;
        }

        let h_axial = dot(p_rel, s_axis);
        let p_eq = p_rel - s_axis * h_axial;
        let r_cyl = length(p_eq);
        let az = atan2(dot(p_eq, tan_v), dot(p_eq, tan_u));

        // Differentially rotating Keplerian synestia torus + early billowing blast envelope
        let ring_peak_r = mix(0.40, 0.60, age);
        let rad_dev = (r_cyl - ring_peak_r) / mix(0.28, 0.34, age);
        let vert_scale = torus_flat * mix(0.55, 0.36, age) + 0.40 * r_cyl * torus_flat;
        let vert_dev = h_axial / max(vert_scale, 0.12);
        let torus_env = exp(-(rad_dev * rad_dev * 1.35 + vert_dev * vert_dev * 1.55));
        let early_plume = exp(-r * r * 3.8) * (1.0 - smoothstep(0.0, 0.45, age)) * 0.65;

        // Gentle bounded Keplerian shear + 3D Cartesian turbulence (no high-frequency azimuthal winding)
        let kepler_phase = impact_t * 0.22 / max(pow(r_cyl + 0.32, 0.85), 0.35);
        let swirl_az = az - kepler_phase - r_cyl * 1.65;
        let rot_p = vec3<f32>(
            cos(swirl_az) * r_cyl,
            h_axial * 1.35,
            sin(swirl_az) * r_cyl,
        );
        let n_coarse = syn_fbm(rot_p * 3.2 + vec3<f32>(impact_t * 0.08, -impact_t * 0.05, 0.0));
        let n_detail = syn_fbm(rot_p * 6.4 - vec3<f32>(0.0, impact_t * 0.11, impact_t * 0.06));
        let vapor_clump = smoothstep(0.24, 0.78, n_coarse * 0.68 + n_detail * 0.32);

        let outer_fade = smoothstep(0.94, 0.62, r);
        let dens = (torus_env + early_plume) * (0.28 + vapor_clump * 1.05) * outer_fade * opacity_scale;

        if (dens > 0.004) {
            // Inner torus glows hot with vaporized silicate magma; outer halo cools into lit smoke/ash
            let radial_cool = clamp((r - 0.22) / 0.66, 0.0, 1.0);
            let local_temp = base_temp * mix(1.0, 0.34, radial_cool) * (0.78 + vapor_clump * 0.36);
            let thermal_glow = magma_vapor_rgb(local_temp) * smoothstep(950.0, 2200.0, local_temp);

            // External starlight scattering through the cooling outer silicate smoke veil
            let sun_lit = clamp(dot(normalize(p_rel), star_dir) * 0.65 + 0.35, 0.08, 1.0);
            let silicate_smoke = vec3<f32>(0.42, 0.34, 0.28) * sun_lit * (0.42 + radial_cool * 0.78);

            let slice_col = thermal_glow * (1.0 - radial_cool * 0.52) + silicate_smoke;
            let slice_a = clamp(dens * step_norm * 2.8, 0.0, 0.48);

            accum_rgb += slice_col * slice_a * (1.0 - accum_alpha);
            accum_alpha = clamp(accum_alpha + slice_a * (1.0 - accum_alpha), 0.0, 0.90);
            if (accum_alpha > 0.88) {
                break;
            }
        }
    }

    if (accum_alpha < 0.008) {
        discard;
    }
    return vec4<f32>(accum_rgb, accum_alpha);
}
