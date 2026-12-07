// WGSL Volumetric Nebular Gas Cloud & Turbulent Flow Shader

@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{VertexOutput, FragmentOutput};
@else
import bevy_pbr::render::forward_io::{VertexOutput, FragmentOutput};


struct GasUniforms {
    time_data: vec4<f32>,     // x: time, y: inner_r, z: outer_r, w: gas_scale
    star_params: vec4<f32>,   // x: radius, y: temp, z: lum, w: shockwave_r
    camera_params: vec4<f32>, // xyz: camera world pos (AU), w: close-up zoom contrast fade [0.18..1.0]
    disk_center: vec4<f32>,   // xyz: render-origin shifted disk center (AU), w: reserved
};

@group(constants::MATERIAL_BIND_GROUP) @binding(101)
var<uniform> gas: GasUniforms;

// Hash & Noise Functions for Procedural Volumetric Turbulence
fn sq_f32(x: f32) -> f32 {
    return x * x;
}

fn hash2(p: vec2<f32>) -> f32 {
    let q = vec2<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3)));
    return fract(sin(dot(q, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

fn noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);

    let a = hash2(i + vec2<f32>(0.0, 0.0));
    let b = hash2(i + vec2<f32>(1.0, 0.0));
    let c = hash2(i + vec2<f32>(0.0, 1.0));
    let d = hash2(i + vec2<f32>(1.0, 1.0));

    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm2(p: vec2<f32>) -> f32 {
    var v: f32 = 0.0;
    var a: f32 = 0.5;
    var shift = vec2<f32>(100.0, 100.0);
    var pos = p;
    for (var i = 0; i < 4; i = i + 1) {
        v = v + a * noise2(pos);
        pos = pos * 2.0 + shift;
        a = a * 0.5;
    }
    return v;
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var out: FragmentOutput;

    let pos_world = in.world_position.xyz - gas.disk_center.xyz;
    let r_cyl = length(pos_world.xz);

    let inner_r = gas.time_data.y;
    let outer_r = gas.time_data.z;
    let gas_density_scale = gas.time_data.w;
    let time = gas.time_data.x;

    let is_massive = outer_r > 100.0 || gas.star_params.x > 10.0;

    // 1. Smooth Radial Boundaries
    let inner_fade = select(
        smoothstep(inner_r * 0.70, inner_r * 1.35, r_cyl),
        smoothstep(inner_r * 0.88, inner_r * 1.04, r_cyl),
        is_massive
    );
    let outer_fade = select(
        1.0 - smoothstep(outer_r * 0.80, outer_r * 1.15, r_cyl),
        1.0 - smoothstep(outer_r * 0.82, outer_r * 1.04, r_cyl),
        is_massive
    );
    let radial_mask = inner_fade * outer_fade;

    if (radial_mask < 0.005 || gas_density_scale < 0.005) {
        discard;
    }

    // 2. Coherent Logarithmic Spiral Density Waves + Gentle Bounded Shear (No Moiré Winding)
    // Rotate the protoplanetary spiral pattern smoothly as a coherent density wave while
    // advecting turbulent filaments gently, preserving arm structure across centuries of warp.
    let omega = select(
        0.18,
        0.85 * pow(max(r_cyl / 6.0, 0.5), -0.75),
        is_massive
    );
    let v_k_rot = time * omega;
    let cos_a = cos(v_k_rot);
    let sin_a = sin(v_k_rot);

    // Continuous 2D rotational mapping in Cartesian space (completely eliminates branch cut seams)
    let p_rot = vec2<f32>(
        pos_world.x * cos_a - pos_world.z * sin_a,
        pos_world.x * sin_a + pos_world.z * cos_a
    );

    // Logarithmic gravitational spiral density waves and sheared dusty filaments:
    let angle_rot = atan2(p_rot.y, p_rot.x);
    let log_r = log(max(r_cyl, 0.18));
    let spiral_k = select(3.2, 2.6, is_massive);
    let spiral_phase = angle_rot - spiral_k * log_r;
    // Multi-arm sheared logarithmic spiral density waves (smooth, 2pi-periodic, zero seams)
    let arm2 = 0.5 + 0.5 * cos(2.0 * spiral_phase);
    let arm3 = 0.5 + 0.5 * cos(3.0 * (angle_rot - (spiral_k * 1.15) * log_r) + 1.1);
    let arm5 = 0.5 + 0.5 * cos(5.0 * (angle_rot - (spiral_k * 0.85) * log_r) - 0.7);
    let grav_spiral = clamp(arm2 * 0.54 + arm3 * 0.30 + arm5 * 0.16, 0.0, 1.0);

    let uv_scale = select(0.14, 0.045, is_massive);
    // Displace UVs along the logarithmic spiral twist so filaments shear into sweeping dust arms
    let uv1 = (p_rot + vec2<f32>(cos(spiral_phase), sin(spiral_phase)) * (1.9 * grav_spiral)) * uv_scale;

    // Multi-octave domain warping for vivid wispy dusty filaments & dark carbonaceous lanes
    let q = vec2<f32>(
        fbm2(uv1 + vec2<f32>(time * 0.024, time * 0.015)),
        fbm2(uv1 + vec2<f32>(4.3, 1.7) + vec2<f32>(-time * 0.018, time * 0.025))
    );
    let r_warp = vec2<f32>(
        fbm2(uv1 + 2.5 * q + vec2<f32>(1.5, 8.2)),
        fbm2(uv1 + 2.5 * q + vec2<f32>(7.8, 2.3))
    );
    let base_wisps = fbm2(uv1 + 2.2 * r_warp);
    let fine_grain = fbm2(uv1 * 4.5 + r_warp * 3.0);
    // Warped spiral dust lane modulation: vivid bright golden ridges vs dark dusty lanes
    let warped_arm = 0.5 + 0.5 * cos(2.0 * spiral_phase + (q.x - 0.5) * 2.6);
    let spiral_contrast = pow(clamp(grav_spiral * 0.58 + warped_arm * 0.42, 0.0, 1.0), 1.30);
    let wisps = select(
        clamp((base_wisps * 0.62 + fine_grain * 0.38) * (0.24 + 1.40 * spiral_contrast), 0.0, 1.45),
        mix(base_wisps, base_wisps * (0.55 + 0.85 * grav_spiral), 0.70),
        is_massive
    );

    // 3. Dynamic Annular Planetary Gap Clearing (gently warped so channels feel organic, not bullseyes)
    var gap_clearance: f32 = 1.0;
    if (is_massive) {
        let m_scale = max(outer_r / 280.0, 0.1);
        let g1 = smoothstep(0.0, 4.5 * m_scale, abs(r_cyl - 88.0 * m_scale));
        let g2 = smoothstep(0.0, 5.0 * m_scale, abs(r_cyl - 120.0 * m_scale));
        let g3 = smoothstep(0.0, 4.0 * m_scale, abs(r_cyl - 155.0 * m_scale));
        let g4 = smoothstep(0.0, 4.5 * m_scale, abs(r_cyl - 190.0 * m_scale));
        let g5 = smoothstep(0.0, 3.5 * m_scale, abs(r_cyl - 225.0 * m_scale));
        let g6 = smoothstep(0.0, 4.0 * m_scale, abs(r_cyl - 260.0 * m_scale));
        gap_clearance = clamp(g1 * g2 * g3 * g4 * g5 * g6, 0.20, 1.0);
    } else {
        let d_scale = max(outer_r / 45.0, 0.004);
        let r_warped = r_cyl + (q.x - 0.5) * 1.4 * d_scale;
        let jupiter_gap = smoothstep(0.0, 1.8 * d_scale, abs(r_warped - 6.2 * d_scale));
        let saturn_gap = smoothstep(0.0, 2.4 * d_scale, abs(r_warped - 12.0 * d_scale));
        let uranus_gap = smoothstep(0.0, 3.0 * d_scale, abs(r_warped - 22.0 * d_scale));
        let neptune_gap = smoothstep(0.0, 3.4 * d_scale, abs(r_warped - 33.0 * d_scale));
        gap_clearance = clamp(jupiter_gap * saturn_gap * uranus_gap * neptune_gap, 0.30, 1.0);
    }

    // 4. Stellar Wind & Outward Gas Push Compression Wave
    let shockwave_r = gas.star_params.w;
    var inner_clear_factor: f32 = 1.0;
    if (shockwave_r > 0.0) {
        if (!is_massive) {
            let clear_edge = min(shockwave_r, 2.7);
            if (r_cyl < clear_edge) {
                inner_clear_factor = clamp((r_cyl / max(clear_edge, 0.01)) * 0.4, 0.05, 0.4);
            } else if (r_cyl < shockwave_r + 5.0) {
                let compression = 1.0 + 1.4 * exp(-sq_f32((r_cyl - (shockwave_r + 1.5)) / 2.5));
                inner_clear_factor = compression;
            }
        } else {
            if (r_cyl < shockwave_r) {
                inner_clear_factor = 0.02;
            } else if (r_cyl < shockwave_r + 15.0) {
                let compression = 1.0 + 1.8 * exp(-sq_f32((r_cyl - (shockwave_r + 5.0)) / 8.0));
                inner_clear_factor = compression;
            }
        }
    }

    // 5. Astrophysical Spectral Color Palette
    var color: vec3<f32>;
    if (is_massive) {
        // JWST Little Red Dot Primordial Infall & Circum-Nuclear Disk Colors:
        let span = max(outer_r - inner_r, 1.0);
        let r_norm = clamp((r_cyl - inner_r) / span, 0.0, 1.0);

        if (r_norm < 0.20) {
            let t = r_norm / 0.20;
            color = mix(vec3<f32>(1.0, 0.45, 0.18), vec3<f32>(1.0, 0.82, 0.35), t);
        } else if (r_norm < 0.58) {
            let t = (r_norm - 0.20) / 0.38;
            color = mix(vec3<f32>(0.28, 0.92, 0.82), vec3<f32>(0.20, 0.65, 0.98), t);
        } else {
            let t = (r_norm - 0.58) / 0.42;
            color = mix(vec3<f32>(0.32, 0.52, 0.98), vec3<f32>(0.55, 0.35, 0.92), t);
        }
    } else {
        // Photorealistic Protoplanetary Disk Dust Palette (stronger radial temperature gradient):
        // Blazing creamy ivory-gold inner accretion glow -> vivid molten amber & bronze mid-disk ->
        // cooler smoky blue-gray / charcoal-slate outer halo fading into deep space.
        let r_norm = clamp((r_cyl - inner_r) / max(outer_r - inner_r, 1.0), 0.0, 1.0);
        let inner_hot = exp(-r_norm * 5.6);
        let mid_warm = exp(-r_norm * 1.85);

        let core_ivory = vec3<f32>(1.00, 0.90, 0.62);
        let inner_gold = vec3<f32>(0.96, 0.60, 0.22);
        let mid_bronze = vec3<f32>(0.58, 0.38, 0.20);
        let outer_cool = vec3<f32>(0.22, 0.25, 0.31);
        let dark_lane = vec3<f32>(0.075, 0.062, 0.055);

        let radial_col = mix(
            mix(outer_cool, mid_bronze, smoothstep(0.0, 0.72, mid_warm)),
            mix(inner_gold, core_ivory, smoothstep(0.28, 0.95, inner_hot)),
            smoothstep(0.04, 0.85, inner_hot * 0.90 + mid_warm * 0.38)
        );
        // Dark carbonaceous dust lanes in spiral troughs, vivid sunlit clouds on spiral crests
        let lane_shade = smoothstep(0.16, 0.84, wisps);
        color = mix(dark_lane, radial_col * (0.90 + 0.50 * fine_grain), lane_shade);
    }

    // 6. 3D Volumetric Flared Scale-Height Vertical Attenuation + Midplane Optical-Depth Shadow Lane
    let h_scale = select(
        max(0.10 * pow(max(r_cyl, 1e-4), 1.18), 0.22),
        max(0.038 * r_cyl, 1.5),
        is_massive
    );
    let y_dist = abs(pos_world.y);
    let vertical_falloff = exp(-0.5 * sq_f32(y_dist / h_scale));

    // Subtle darker midplane shadow lane through the densest spiral arm crests to imply optical depth
    let midplane_core = exp(-sq_f32(y_dist / max(h_scale * 0.36, 0.04)));
    let dense_arm_shadow = select(
        midplane_core * smoothstep(0.62, 0.92, spiral_contrast) * 0.42,
        0.0,
        is_massive
    );
    color *= (1.0 - dense_arm_shadow);

    // 7. Dynamic Alpha, Near-Edge 3D Perspective Volume Bias & Close-Up Planet Contrast Fade
    let base_density = (wisps * 0.74 + 0.16) * radial_mask * gap_clearance * inner_clear_factor * gas_density_scale * vertical_falloff;
    let alpha_mul = select(0.32, 0.26, is_massive);
    let alpha_cap = select(0.54, 0.38, is_massive);
    let zoom_contrast = clamp(gas.camera_params.w, 0.12, 1.0);
    let cam_vec = pos_world - gas.camera_params.xyz;
    let cam_dist = length(cam_vec);
    let view_dir = cam_vec / max(cam_dist, 1e-4);
    let cam_center_dist = max(length(gas.camera_params.xyz), 1.0);
    // Subtle near-edge vs far-edge perspective density gradient when tilted off face-on (sells 3D volume)
    let near_far_bias = select(
        clamp(1.0 + 0.22 * clamp((cam_center_dist - cam_dist) / max(outer_r * 0.75, 1.0), -1.0, 1.0), 0.78, 1.24),
        1.0,
        is_massive
    );
    // Edge-on / Surface Horizon Mode forward-scattered starlight glow through dusty disk haze
    let edge_on = 1.0 - smoothstep(0.08, 0.48, abs(view_dir.y));
    let cam_to_star = -gas.camera_params.xyz / cam_center_dist;
    let forward_scatter = select(
        pow(max(dot(view_dir, cam_to_star), 0.0), 4.0) * edge_on * 0.85,
        0.0,
        is_massive
    );
    let near_cam_softness = smoothstep(0.06, select(1.2, 10.0, is_massive), cam_dist);
    let alpha = clamp(base_density * alpha_mul * near_far_bias * zoom_contrast * near_cam_softness * (1.0 + forward_scatter * 0.35), 0.0, alpha_cap);

    if (alpha < 0.003) {
        discard;
    }

    // Relativistic Doppler beaming asymmetry across massive accretion disks;
    // warm forward-scattered inner starlight across vivid protoplanetary dust clouds.
    let doppler = select(1.0, 1.0 + 0.18 * (p_rot.x / max(r_cyl, 1.0)), is_massive);
    let inner_radiance = select(1.0 + 1.15 * exp(-r_cyl / max(outer_r * 0.14, 0.5)), 1.0, is_massive);
    let emissive_boost = select(1.12, 1.30, is_massive);
    let scatter_tint = vec3<f32>(1.0, 0.72, 0.38) * forward_scatter * 0.65;
    let emissive_glow = (color * (emissive_boost + wisps * 0.62) * inner_radiance + scatter_tint) * doppler;
    out.color = vec4<f32>(emissive_glow, alpha);
    return out;
}
