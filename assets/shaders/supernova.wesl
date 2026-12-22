// WGSL Volumetric Supernova Blast Wave, Expanding Rayleigh-Taylor Shock Shell, and Core Breakout Shader

import bevy_pbr::render::{
    mesh_view_bindings::view,
    forward_io::{VertexOutput, FragmentOutput},
};


struct SupernovaUniforms {
    params: vec4<f32>,                 // x: elapsed_s, y: max_timer_s, z: current_radius_au, w: blast_speed_au_s
    core_params: vec4<f32>,            // x: flash_intensity, y: explosion_type (0=Type II, 1=Hypernova, 2=Type Ia, 3=PlanetaryNebula), z: ejecta_mass_solar, w: reserved
    center_and_asphericity: vec4<f32>, // xyz: center_pos_au, w: asphericity_factor
    core_color: vec4<f32>,             // Inner Ni-56/Co-56/Fe radioactive glow (golden-amber)
    mantle_color: vec4<f32>,           // Intermediate O-Si-S forbidden line ionization (cyan/emerald)
    envelope_color: vec4<f32>,         // Outer H-alpha / forward shock boundary (crimson/ruby)
    jet_color: vec4<f32>,              // Relativistic polar jet breakout (sapphire/violet)
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> sn: SupernovaUniforms;

const PI: f32 = 3.14159265359;

// Fast 3D Hash and Value Noise
fn hash3(p: vec3<f32>) -> f32 {
    let q = vec3<f32>(
        dot(p, vec3<f32>(127.1, 311.7, 74.7)),
        dot(p, vec3<f32>(269.5, 183.3, 246.1)),
        dot(p, vec3<f32>(113.5, 271.9, 124.6))
    );
    return fract(sin(dot(q, vec3<f32>(1.0, 1.0, 1.0))) * 43758.5453123);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);

    let n000 = hash3(i + vec3<f32>(0.0, 0.0, 0.0));
    let n100 = hash3(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = hash3(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = hash3(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = hash3(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = hash3(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = hash3(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = hash3(i + vec3<f32>(1.0, 1.0, 1.0));

    let nx00 = mix(n000, n100, u.x);
    let nx10 = mix(n010, n110, u.x);
    let nx01 = mix(n001, n101, u.x);
    let nx11 = mix(n011, n111, u.x);

    let nxy0 = mix(nx00, nx10, u.y);
    let nxy1 = mix(nx01, nx11, u.y);

    return mix(nxy0, nxy1, u.z);
}

// 4-Octave Fractal Brownian Motion for Rayleigh-Taylor filaments
fn fbm3(p: vec3<f32>) -> f32 {
    var v: f32 = 0.0;
    var a: f32 = 0.5;
    let shift: vec3<f32> = vec3<f32>(100.0);
    var pos: vec3<f32> = p;
    for (var i: i32 = 0; i < 4; i = i + 1) {
        v = v + a * noise3(pos);
        pos = pos * 2.02 + shift;
        a = a * 0.5;
    }
    return v;
}

fn evaluate_quasar_blowout_layer(
    dir: vec3<f32>,
    cos_theta: f32,
    elapsed: f32,
    progress: f32,
    explosion_type: f32,
    flash_intensity: f32,
    opacity_factor: f32,
) -> vec4<f32> {
    let rim_base = max(1.0 - cos_theta, 0.0);
    let limb_rim = pow(rim_base, 1.55);
    let sharp_rim = pow(rim_base, 3.2);

    // 3D domain-warped turbulence advected violently outward
    let warp_coord = dir * 3.8 + vec3<f32>(elapsed * 0.22, -elapsed * 0.35, elapsed * 0.18);
    let q = vec3<f32>(
        fbm3(warp_coord),
        fbm3(warp_coord + vec3<f32>(4.3, 1.7, 8.2)),
        fbm3(warp_coord + vec3<f32>(2.1, 7.5, 3.4))
    );
    let filament = fbm3(warp_coord * 1.65 + 2.1 * q);
    let ridge_crack = 1.0 - smoothstep(0.0, 0.12, abs(filament - 0.50));
    let clump = smoothstep(0.26, 0.78, filament);
    let knots = pow(smoothstep(0.58, 0.93, filament), 2.8) * 3.2;

    // Layer 4.0: Outer Shattering Primordial Hydrogen Cocoon Fireball
    if (explosion_type < 4.5) {
        let crack_phase = 1.0 - smoothstep(0.02, 0.14, progress);
        let dark_crimson = vec3<f32>(0.55, 0.04, 0.02);
        let h_alpha_ruby = sn.envelope_color.rgb * 1.35;
        let molten_gold = sn.core_color.rgb * 1.55;
        let o_iii_cyan = sn.mantle_color.rgb * 1.25;
        let eddington_white = vec3<f32>(2.8, 3.6, 5.2);

        // Cocoon fractures with blinding blue-white fissures before tearing into Rayleigh-Taylor plumes
        var shell_col = mix(dark_crimson, h_alpha_ruby, clump);
        shell_col = mix(shell_col, molten_gold, smoothstep(0.45, 0.85, filament) * (1.0 - progress * 0.45));
        shell_col = mix(shell_col, o_iii_cyan, smoothstep(0.60, 0.94, q.x) * progress * 0.75);
        let fissure_glow = eddington_white * ridge_crack * (1.8 * crack_phase + 0.55 * (1.0 - progress));
        let shock_edge = mix(molten_gold, eddington_white, flash_intensity * 0.75) * (limb_rim * 3.4 + sharp_rim * 4.5);

        let energy_decay = mix(1.0, pow(max(1.0 - progress, 0.0), 0.75), 0.78);
        let final_rgb = (shell_col * (1.45 + clump * 1.85 + knots) + fissure_glow + shock_edge)
            * (1.0 + flash_intensity * 2.6) * energy_decay * max(opacity_factor, 0.30);

        let shell_density = mix(
            clamp(0.72 + ridge_crack * 0.45 + limb_rim * 0.65, 0.0, 1.0),
            clamp(limb_rim * 0.82 + clump * 0.58 + knots * 0.35 + ridge_crack * 0.25, 0.0, 1.0),
            1.0 - crack_phase
        );
        let alpha_fade = mix(pow(max(1.0 - progress, 0.0), 1.05), 1.0, clamp(opacity_factor * 0.75, 0.0, 0.90));
        let final_alpha = clamp(shell_density * alpha_fade * opacity_factor * 0.95, 0.0, 1.0);
        return vec4<f32>(final_rgb, final_alpha);
    }

    // Layer 5.0: Inner Relativistic Photon Cavern & Cherenkov Radiation Core
    if (explosion_type < 5.5) {
        let caustic = pow(smoothstep(0.38, 0.86, fbm3(dir * 5.2 - vec3<f32>(0.0, elapsed * 0.8, 0.0) + q * 1.6)), 2.0);
        let cherenkov_blue = vec3<f32>(0.35, 0.82, 2.4);
        let ultraviolet_violet = vec3<f32>(0.95, 0.32, 2.1);
        let blinding_core = vec3<f32>(3.4, 3.8, 4.8);

        var core_col = mix(ultraviolet_violet, cherenkov_blue, smoothstep(0.25, 0.80, q.y));
        core_col = mix(core_col, blinding_core, clamp(flash_intensity * 0.85 + caustic * 0.65, 0.0, 1.0));
        let final_rgb = core_col * (limb_rim * 4.2 + caustic * 3.0 + flash_intensity * 5.5) * max(1.0 - progress * 0.85, 0.15);
        let base_a = clamp(limb_rim * 0.85 + caustic * 0.55 + flash_intensity * 0.90, 0.0, 1.0);
        let final_alpha = clamp(base_a * pow(max(1.0 - progress, 0.0), 1.25) * opacity_factor * 0.92, 0.0, 1.0);
        return vec4<f32>(final_rgb, final_alpha);
    }

    // Layer 6.0: Equatorial Supersonic Mach Shock Torus / Accretion Blast Disk
    if (explosion_type < 6.5) {
        let eq_band = pow(max(1.0 - abs(dir.y), 0.0), 2.2);
        let azimuth = atan2(dir.z, dir.x);
        let spiral_wave = 0.5 + 0.5 * sin(azimuth * 7.0 - elapsed * 4.8 + filament * 6.5);
        let mach_crest = pow(eq_band, 2.0) * (0.65 + 0.65 * spiral_wave);

        let inner_gold = vec3<f32>(2.6, 1.25, 0.25);
        let outer_cyan = vec3<f32>(0.25, 1.45, 2.4);
        let crimson_wake = vec3<f32>(1.5, 0.22, 0.10);

        var ring_col = mix(crimson_wake, inner_gold, smoothstep(0.25, 0.78, spiral_wave));
        ring_col = mix(ring_col, outer_cyan, sharp_rim * 0.85 + (1.0 - clump) * 0.35);
        ring_col = mix(ring_col, vec3<f32>(3.0, 3.2, 3.8), flash_intensity * 0.70);

        let final_rgb = ring_col * (mach_crest * 4.8 + sharp_rim * 5.2 + knots * 0.8) * (1.0 + flash_intensity * 2.2);
        let base_a = clamp((eq_band * 0.72 + sharp_rim * 0.65) * (0.45 + 0.55 * spiral_wave + clump * 0.35), 0.0, 1.0);
        let final_alpha = clamp(base_a * pow(max(1.0 - progress, 0.0), 1.10) * opacity_factor * 0.92, 0.0, 1.0);
        return vec4<f32>(final_rgb, final_alpha);
    }

    // Layer 7.0: Bipolar Relativistic Jet Breakout Cones
    let abs_y = abs(dir.y);
    let polar_cone = smoothstep(0.42, 0.90, abs_y);
    let azimuth = atan2(dir.z, dir.x);
    let helix = 0.5 + 0.5 * sin(azimuth * 5.0 + abs_y * 16.0 - elapsed * 9.5 + q.x * 4.0);
    let bow_shock = smoothstep(0.84, 0.985, abs_y);

    let jet_sapphire = sn.jet_color.rgb * 1.9;
    let jet_violet = vec3<f32>(0.85, 0.28, 2.2);
    let bow_white = vec3<f32>(3.6, 4.2, 5.5);

    var jet_col = mix(jet_violet, jet_sapphire, helix);
    jet_col = mix(jet_col, bow_white, clamp(bow_shock * 0.85 + flash_intensity * 0.65, 0.0, 1.0));

    let final_rgb = jet_col * polar_cone * (2.6 + helix * 2.8 + bow_shock * 5.0 + limb_rim * 2.4);
    let base_a = clamp(polar_cone * (0.42 + helix * 0.45 + bow_shock * 0.65 + limb_rim * 0.35), 0.0, 1.0);
    let final_alpha = clamp(base_a * pow(max(1.0 - progress, 0.0), 1.15) * opacity_factor * 0.92, 0.0, 1.0);
    return vec4<f32>(final_rgb, final_alpha);
}

@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    var out: FragmentOutput;

    let elapsed = sn.params.x;
    let max_timer = max(sn.params.y, 0.1);
    let progress = clamp(elapsed / max_timer, 0.0, 1.0);
    let explosion_type = sn.core_params.y;
    let flash_intensity = sn.core_params.x;
    let opacity_factor = clamp(sn.core_params.w, 0.0, 1.0);

    // 1. Vector from explosion center to current shell surface point
    let d_pos = in.world_position.xyz - sn.center_and_asphericity.xyz;
    let dist = max(length(d_pos), 1e-9);
    let dir = d_pos / dist;

    // View direction and normal for limb brightening
    let cam_pos = view.world_position;
    let V = normalize(cam_pos - in.world_position.xyz);
    let N = normalize(in.world_normal);
    let cos_theta = abs(dot(N, V));

    // Dedicated multi-layer cinematic Little Red Dot Quasar Blowout rendering
    if (explosion_type >= 3.5) {
        let blowout_rgba = evaluate_quasar_blowout_layer(
            dir,
            cos_theta,
            elapsed,
            progress,
            explosion_type,
            flash_intensity,
            opacity_factor,
        );
        if (blowout_rgba.a < 0.003) {
            discard;
        }
        out.color = blowout_rgba;
        return out;
    }

    // 2. True 3D Volumetric Raymarching through the bounding sphere interior:
    // Every lobe fades to zero strictly INSIDE r = 0.94 along an irregular 3D noise boundary,
    // completely eliminating the spherical mesh silhouette!
    let center = sn.center_and_asphericity.xyz;
    let bound_r = max(dist, 1e-5);
    let ray_dir = normalize(in.world_position.xyz - cam_pos);
    let oc = cam_pos - center;
    let b_dot = dot(oc, ray_dir);
    let c_val = dot(oc, oc) - bound_r * bound_r;
    let disc = max(b_dot * b_dot - c_val, 0.0);
    let sqrt_disc = sqrt(disc);
    let t_near = max(-b_dot - sqrt_disc, 0.0);
    let t_far = max(-b_dot + sqrt_disc, t_near);
    let span = t_far - t_near;
    if (span <= 1e-5) {
        discard;
    }

    let seed_off = fract(center * 0.0173 + vec3<f32>(0.13, 0.47, 0.83)) * 23.0;
    let steps: i32 = 16;
    let ds = span / f32(steps);
    let ds_norm = ds / bound_r;

    let s_ii_crimson = vec3<f32>(1.95, 0.24, 0.14);
    let ni56_gold = vec3<f32>(2.85, 1.35, 0.28);
    let o_iii_teal = vec3<f32>(0.18, 1.55, 1.30);
    let synchrotron_blue = vec3<f32>(0.55, 0.72, 2.25);
    let flash_hdr = vec3<f32>(10.5, 11.2, 14.5);

    var accum = vec3<f32>(0.0);
    var trans = 1.0;

    for (var i: i32 = 0; i < steps; i = i + 1) {
        if (trans < 0.03) {
            break;
        }
        let t = t_near + (f32(i) + 0.5) * ds;
        let sample_pos = cam_pos + ray_dir * t;
        let p_norm = (sample_pos - center) / bound_r;
        let r = length(p_norm);
        if (r >= 0.96) {
            continue;
        }
        let dir_p = p_norm / max(r, 1e-4);

        // Deeply asymmetric 3D Rayleigh-Taylor shock lobes (max radius varies 0.34..0.93 — never a sphere!)
        let lobe = fbm3(dir_p * 2.15 + seed_off);
        let plume = pow(clamp(fbm3(dir_p * 4.4 - seed_off * 0.65), 0.0, 1.0), 1.65);
        let max_r = clamp(0.32 + 0.44 * lobe + 0.24 * plume, 0.28, 0.93);
        let outer_fade = 1.0 - smoothstep(max_r * 0.42, max_r, r);

        // Volumetric starburst god-rays & blinding core during initial shock breakout
        let core_flash = exp(-r * r * 16.0) * flash_intensity;
        let god_rays = smoothstep(0.04, 0.78, r) * (1.0 - smoothstep(0.55, 0.94, r))
            * pow(plume, 1.45) * flash_intensity;

        if (outer_fade <= 0.002 && core_flash <= 0.002 && god_rays <= 0.002) {
            continue;
        }

        // Domain-warped 3D webbed filaments & hollow interior blast shell
        let turb_p = p_norm * 3.6 + seed_off + vec3<f32>(elapsed * 0.12, -elapsed * 0.10, elapsed * 0.08);
        let q = vec3<f32>(
            fbm3(turb_p),
            fbm3(turb_p + vec3<f32>(3.7, 1.9, 6.1)),
            fbm3(turb_p + vec3<f32>(1.4, 5.8, 2.9))
        );
        let fil_n = fbm3(turb_p * 1.45 + 1.65 * q);
        let ridge = pow(clamp(1.0 - abs(fil_n * 2.0 - 1.0), 0.0, 1.0), 2.1);
        let knots = pow(smoothstep(0.52, 0.88, fil_n), 2.4) * 2.6;
        let shell_ring = exp(-pow((r - max_r * 0.68) / max(max_r * 0.26, 0.08), 2.0));

        // Relativistic bipolar jet breakout for Hypernova / Hawking bursts
        var jet_d = 0.0;
        if (explosion_type > 0.5 && explosion_type < 1.5) {
            let polar = smoothstep(0.68, 0.96, abs(dir_p.y));
            jet_d = polar * smoothstep(0.10, 0.85, r) * (1.0 - smoothstep(0.68, 0.94, r)) * 1.65;
        }

        let ejecta_d = (shell_ring * (0.45 + 1.35 * ridge) + ridge * 0.75 + knots * 0.55) * outer_fade;
        let density = ejecta_d + jet_d + core_flash * 2.6 + god_rays * 1.4;
        if (density <= 0.004) {
            continue;
        }

        // Multi-element shock emission palette
        var col = mix(s_ii_crimson, o_iii_teal, smoothstep(0.28, 0.78, q.y));
        col = mix(col, ni56_gold, clamp(knots * 0.45 + (1.0 - r / max(max_r, 0.1)) * 0.55, 0.0, 1.0));
        col = mix(col, synchrotron_blue, smoothstep(0.45, 0.90, ridge * q.x) * 0.75);
        col = mix(col, sn.jet_color.rgb * 2.4, clamp(jet_d, 0.0, 1.0));
        col = mix(col, flash_hdr, clamp(core_flash * 1.6 + god_rays * 0.85, 0.0, 1.0));

        let step_tau = density * ds_norm * 2.65;
        let step_trans = exp(-step_tau);
        let emit_gain = (1.65 + flash_intensity * 3.8) * max(opacity_factor, 0.28);
        accum = accum + trans * col * emit_gain * (1.0 - step_trans);
        trans = trans * step_trans;
    }

    let alpha_decay = mix(pow(max(1.0 - progress, 0.0), 1.05), 1.0, clamp(opacity_factor * 0.80, 0.0, 0.92));
    let final_alpha = clamp((1.0 - trans) * alpha_decay * opacity_factor * 0.96, 0.0, 1.0);
    if (final_alpha < 0.008) {
        discard;
    }

    out.color = vec4<f32>(accum * alpha_decay, final_alpha);
    return out;
}
