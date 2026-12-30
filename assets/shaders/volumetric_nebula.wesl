// WGSL 3D Volumetric Raymarching Shader for Giant Molecular Clouds (GMC) & Ionization Cavities
// Evaluates ray-box intersection, Beer-Lambert absorption, Henyey-Greenstein scattering,
// and dynamic HII ionization bubbles carved by protostellar radiation pressure.

import bevy_pbr::render::{
    mesh_view_bindings::view,
    forward_io::{VertexOutput, FragmentOutput},
};

import protostellar::rendering::shaders::scattering::henyey_greenstein;

struct VolumetricNebulaUniforms {
    box_min: vec3<f32>,
    step_count: u32,
    box_max: vec3<f32>,
    absorption_coefficient: f32,
    scattering_albedo: f32,
    phase_g: f32,
    num_stars: u32,
    elapsed_years: f32,
    star_positions_and_cavities: array<vec4<f32>, 16>, // xyz: world_pos, w: cavity_radius_au
    star_colors_and_lum: array<vec4<f32>, 16>,        // rgb: emission color, w: luminosity_solar
    cosmology_params: vec4<f32>,                      // x: is_cosmo, y: Thomson tau, z: temp_k, w: bao_phase
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> neb: VolumetricNebulaUniforms;
@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var density_volume: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2)
var density_sampler: sampler;

const PI: f32 = 3.14159265359;

// Fast ALU-only 3D Hash and Value Noise (zero trig/sin instructions for high GPU throughput)
fn hash3(p: vec3<f32>) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 = p3 + dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn hash3_vec(p: vec3<f32>) -> vec3<f32> {
    var p3 = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    p3 = p3 + dot(p3, p3.yxz + 33.33);
    return fract((p3.xxy + p3.yxx) * p3.zyx);
}

// Fast 2x2x2 (8-cell) 3D Voronoi Cosmic Web cellular evaluator (3.4x faster than 3x3x3):
// returns (wall_sheet, filament_ridge, supercluster_knot) enclosing dark 3D cosmic voids.
fn eval_cosmic_web_3d(p: vec3<f32>) -> vec3<f32> {
    let shifted = p - vec3<f32>(0.5);
    let base = floor(shifted);
    let frac = fract(shifted);
    var d1 = 8.0;
    var d2 = 8.0;
    var d3 = 8.0;

    for (var z = 0; z <= 1; z = z + 1) {
        for (var y = 0; y <= 1; y = y + 1) {
            for (var x = 0; x <= 1; x = x + 1) {
                let g = vec3<f32>(f32(x), f32(y), f32(z));
                let jitter = 0.18 + 0.64 * hash3_vec(base + g);
                let diff = g + jitter - frac;
                let d = length(diff);
                if (d < d1) {
                    d3 = d2;
                    d2 = d1;
                    d1 = d;
                } else if (d < d2) {
                    d3 = d2;
                    d2 = d;
                } else if (d < d3) {
                    d3 = d;
                }
            }
        }
    }

    // 2D cosmic sheets (d2 - d1 small), 1D Voronoi filament edges (d3 - d1 small), and dense knots
    let wall = exp(-pow((d2 - d1) / 0.14, 2.0));
    let filament = exp(-pow((d3 - d1) / 0.18, 2.0));
    let knot = exp(-pow((d3 - d1) / 0.09, 2.0));
    return vec3<f32>(wall, filament, knot);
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

fn fbm2(p_in: vec3<f32>) -> f32 {
    return 0.65 * noise3(p_in) + 0.35 * noise3(p_in * 2.03 + vec3<f32>(17.3, 31.7, 11.9));
}

fn fbm3(p: vec3<f32>) -> f32 {
    var v = 0.0;
    var a = 0.5;
    var shift = vec3<f32>(100.0);
    var pos = p;
    for (var i = 0; i < 4; i = i + 1) {
        v = v + a * noise3(pos);
        pos = pos * 2.0 + shift;
        a = a * 0.5;
    }
    return v;
}

// Ray-box slab intersection test against [box_min, box_max]
fn intersect_box(ray_orig: vec3<f32>, ray_dir: vec3<f32>, b_min: vec3<f32>, b_max: vec3<f32>) -> vec2<f32> {
    let dir_sign = select(vec3<f32>(-1.0), vec3<f32>(1.0), ray_dir >= vec3<f32>(0.0));
    let safe_d = select(ray_dir, dir_sign * 1e-6, abs(ray_dir) < vec3<f32>(1e-6));
    let inv_d = 1.0 / safe_d;
    let t0 = (b_min - ray_orig) * inv_d;
    let t1 = (b_max - ray_orig) * inv_d;

    let t_min = min(t0, t1);
    let t_max = max(t0, t1);

    let t_near = max(max(t_min.x, t_min.y), t_min.z);
    let t_far = min(min(t_max.x, t_max.y), t_max.z);

    return vec2<f32>(t_near, t_far);
}


@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    var out: FragmentOutput;

    let ray_origin = view.world_position;
    let ray_dir = normalize(in.world_position.xyz - ray_origin);

    // 1. Ray-Box Intersection
    let hit = intersect_box(ray_origin, ray_dir, neb.box_min, neb.box_max);
    let t_near = max(hit.x, 0.0);
    let t_far = hit.y;

    if (t_near >= t_far || t_far <= 0.0) {
        out.color = vec4<f32>(0.0);
        return out;
    }

    let march_dist = min(t_far - t_near, length(neb.box_max - neb.box_min));
    // Dynamic step count: cap cosmology volume at 24 steps (dithered) for smooth 60+ FPS
    let is_cosmo_ray = neb.cosmology_params.x > 0.5;
    let base_max_steps = select(64u, 40u, t_near <= 0.0);
    let max_steps = select(base_max_steps, 24u, is_cosmo_ray);
    let steps = clamp(neb.step_count, 16u, max_steps);
    let ds = march_dist / f32(steps);

    // Dithering based on pixel coordinates to reduce banding
    let dither = fract(sin(dot(in.position.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453);
    var current_t = t_near + ds * dither;

    var transmittance = 1.0;
    var accumulated_color = vec3<f32>(0.0);

    let cloud_center = 0.5 * (neb.box_min + neb.box_max);

    for (var s = 0u; s < steps; s = s + 1u) {
        if (transmittance < 0.01) {
            break; // Optical depth saturation early exit
        }

        let sample_pos = ray_origin + ray_dir * current_t;
        let local_pos = sample_pos - cloud_center;
        let r_core = length(local_pos);

        // Ambient dense cold molecular cloud core profile (dense Plummer sphere)
        let core_profile = 1.0 / pow(1.0 + (r_core / 460.0) * (r_core / 460.0), 1.25);

        // Smooth evolution over cosmic time from turbulent collapse into rotating spiral galaxy,
        // with a spherical boundary fade so density vanishes cleanly before the 1100 AU cube faces.
        let t_spiral = clamp((neb.elapsed_years - 600.0) / 1400.0, 0.0, 1.0);
        let boundary_fade = 1.0 - smoothstep(760.0, 1040.0, r_core);
        var spiral_modulation = 0.0;
        var eff_profile = core_profile * boundary_fade;
        if (t_spiral > 0.001) {
            // Lin-Shu logarithmic spiral galaxy density wave profile (matched to 2200 AU domain)
            let r_cyl = max(length(local_pos.xz), 0.1);
            let phi = atan2(local_pos.z + 1e-5, local_pos.x + 1e-5);
            let pattern_angle = 0.00028 * neb.elapsed_years;
            let r_norm_spiral = max(r_cyl / 110.0, 0.20);
            let xi = 4.0 * (phi - pattern_angle) - 7.2 * log(r_norm_spiral);
            spiral_modulation = 0.5 + 0.5 * cos(xi);
            let z_disk = exp(-abs(local_pos.y) / 60.0);

            // Galactic nucleus bulge smoothly transitions into sweeping spiral arms
            let bulge_profile = exp(-r_core / 85.0) * 1.65;
            let arm_weight = smoothstep(35.0, 120.0, r_cyl);
            let arm_profile = exp(-r_cyl / 520.0) * z_disk * (0.06 + 2.60 * pow(max(spiral_modulation, 0.0), 2.3));
            let spiral_composite = mix(bulge_profile, arm_profile, arm_weight);
            eff_profile = mix(core_profile, spiral_composite, t_spiral) * boundary_fade;
        }

        let is_cosmo = neb.cosmology_params.x > 0.5;
        let highlight_web = neb.cosmology_params.x > 1.5;
        let cosmo_tau = max(neb.cosmology_params.y, 0.0);
        let cosmo_temp = neb.cosmology_params.z;
        // Integrated Thomson depth captures opacity; late reionization adds electrons but little tau.
        let plasma_opacity = 1.0 - exp(-cosmo_tau);
        let bao_phase = neb.cosmology_params.w;
        let exp_flash = clamp(neb.elapsed_years, 0.0, 1.0);
        let box_half = max(0.5 * (neb.box_max.x - neb.box_min.x), 1.0);
        let r_frac = r_core / box_half;

        // Live 96^3 GPU Eulerian fluid density & shock-heat sampling (zero CPU readback).
        // Skip in cosmology mode to save 24 3D texture fetches/px and prevent stale GMC leakage.
        var live_active = 0.0;
        var live_rho = 0.0;
        var live_shock_heat = 0.0;
        var live_speed = 0.0;
        if (!is_cosmo) {
            let uvw = clamp(
                (sample_pos - neb.box_min) / max(neb.box_max - neb.box_min, vec3<f32>(1.0)),
                vec3<f32>(0.0),
                vec3<f32>(1.0),
            );
            let vol_sample = textureSampleLevel(density_volume, density_sampler, uvw, 0.0);
            live_active = clamp(vol_sample.a, 0.0, 1.0);
            live_rho = vol_sample.r * boundary_fade;
            live_shock_heat = vol_sample.g * boundary_fade;
            live_speed = vol_sample.b * boundary_fade;
        }

        var density = 0.0;
        var fbm_turb = 0.5;
        var cosmo_shell = 0.0;
        var cosmo_jets = 0.0;
        var web_vals = vec3<f32>(0.0);

        if (is_cosmo) {
            // Expanding observable universe inside pure pitch-black primordial void:
            // 1. Turbulent Singularity Detonation & Inflationary Starburst Shockwaves (exp_flash -> 1.0)
            // 2. Internal glowing 3D CMB / BAO plasma fireball (x_e -> 1.0)
            // 3. Post-Recombination 3D Voronoi Cosmic Web (voids, sheets, filaments & supercluster knots)
            let horizon_fade = 1.0 - smoothstep(0.86, 0.98, r_frac);
            if (horizon_fade > 0.005) {
                let norm_p = local_pos / box_half;
                fbm_turb = fbm2(norm_p * 5.2 + vec3<f32>(bao_phase * 0.08));
                var jet_plumes = 0.0;
                if (exp_flash > 0.01) {
                    let dir_p = normalize(local_pos + vec3<f32>(1e-4));
                    let ray_noise = fbm2(dir_p * 5.8 - vec3<f32>(bao_phase * 0.22, -bao_phase * 0.14, bao_phase * 0.18));
                    let ray_jets = pow(clamp(ray_noise * 1.18, 0.0, 1.0), 2.2);
                    let shock_r = mix(0.56, 0.88, fbm_turb);
                    let shock_ring = exp(-pow((r_frac - shock_r) / 0.11, 2.0)) * (0.45 + 1.45 * ray_jets) * exp_flash;
                    let inner_ring = exp(-pow((r_frac - 0.34) / 0.13, 2.0)) * (0.55 + 1.15 * fbm_turb) * exp_flash;
                    let core_burst = exp(-r_frac * r_frac * 15.0) * (1.3 + 1.8 * ray_jets) * exp_flash;
                    jet_plumes = smoothstep(0.14, 0.88, r_frac) * ray_jets * (0.45 + 0.85 * fbm_turb) * exp_flash * 1.35;
                    cosmo_shell = core_burst + inner_ring * 0.85 + shock_ring;
                    cosmo_jets = clamp(ray_jets * 1.25 + shock_ring, 0.0, 1.5);
                }

                let bao_ring = 0.5 + 0.5 * sin(r_frac * 26.0 - bao_phase * 1.4);
                let plasma_fog = plasma_opacity
                    * pow(1.0 - exp_flash, 2.0)
                    * (0.28 + 0.48 * fbm_turb + 0.30 * bao_ring);
                // Delicate outer CMB last-scattering shell right after Recombination
                let cmb_horizon_shell = (1.0 - plasma_opacity) * exp(-pow((r_frac - 0.90) / 0.04, 2.0)) * select(0.08, 0.16, highlight_web);

                // Fast 2x2x2 3D Voronoi Cosmic Web (emerges as Thomson opacity falls after Recombination)
                var cosmic_web_density = 0.0;
                let post_recomb = 1.0 - plasma_opacity;
                if (post_recomb > 0.01) {
                    let w_y = noise3(norm_p * 3.4 + vec3<f32>(4.2, -2.7, 1.9)) - 0.5;
                    let warp = vec3<f32>(fbm_turb - 0.5, w_y, (fbm_turb - w_y) * 0.5) * 0.52;
                    web_vals = eval_cosmic_web_3d(norm_p * 3.4 + warp + vec3<f32>(2.5));
                    let web_gain = select(0.32, 1.45, highlight_web);
                    let sheet_d = web_vals.x * select(0.04, 0.14, highlight_web);
                    let fil_d = web_vals.y * 0.58;
                    let knot_d = web_vals.z * 0.95;
                    cosmic_web_density = post_recomb * web_gain * (sheet_d + fil_d + knot_d);
                }

                density = (plasma_fog + cosmo_shell * 1.35 + jet_plumes + cmb_horizon_shell + cosmic_web_density) * horizon_fade;
            }
        } else if (eff_profile > 0.015 || live_rho > 0.02) {
            // Early exit optimization for empty space (skip procedural fbm3 when both fields are vacant)
            fbm_turb = fbm3(local_pos * 0.0045);
            let proc_density = eff_profile * (0.35 + 0.90 * fbm_turb);
            let live_density = live_rho * (0.68 + 0.55 * fbm_turb);
            density = mix(proc_density, live_density, live_active * 0.88);
        }

        // Ionization cavity carving and glowing H-alpha / [O III] emission fronts around protostars
        var cavity_glow = vec3<f32>(0.0);
        var in_scatter = vec3<f32>(0.0);
        var min_cavity_factor = 1.0;

        if (density > 1e-4 || live_shock_heat > 1e-4) {
            for (var i = 0u; i < neb.num_stars; i = i + 1u) {
                let star_data = neb.star_positions_and_cavities[i];
                let star_pos = star_data.xyz;
                let cav_radius = star_data.w;
                let star_color = neb.star_colors_and_lum[i].rgb;
                let star_lum = neb.star_colors_and_lum[i].w;

                let light_vec = star_pos - sample_pos;
                let light_dist = max(length(light_vec), 1.0);

                if (cav_radius > 0.5) {
                    // Carve cavity: track strongest clearing across all stellar bubbles
                    let cavity_factor = smoothstep(cav_radius * 0.45, cav_radius, light_dist);
                    min_cavity_factor = min(min_cavity_factor, cavity_factor);

                    // Ionization shock front glow: H-alpha (656 nm, crimson) and [O III] (501 nm, teal)
                    let edge_dist = abs(light_dist - cav_radius);
                    if (edge_dist < 25.0) {
                        let front_intensity = (1.0 - edge_dist / 25.0) * clamp(star_lum * 0.15, 0.1, 1.8);
                        let h_alpha = vec3<f32>(1.0, 0.15, 0.35); // Crimson / magenta ionization
                        let o_iii = vec3<f32>(0.1, 0.85, 0.9);    // Forbidden teal [O III] line
                        // Reuse the previously calculated fbm_turb instead of computing an entirely new fbm3 inside an O(N) loop
                        cavity_glow = cavity_glow + mix(h_alpha, o_iii, fract(fbm_turb * 3.7)) * front_intensity;
                    }
                }

                // Protostellar starlight in-scattering
                let light_dir = light_vec / light_dist;
                let cos_theta = dot(ray_dir, light_dir);
                let phase = henyey_greenstein(cos_theta, neb.phase_g);

                let eff_lum = clamp(star_lum, 0.1, 20.0);
                let illuminance = (star_color * eff_lum * 1.8) / (light_dist * light_dist + 80.0);
                in_scatter = in_scatter + illuminance * phase;
            }
        }

        // Keep a residual ionized-gas floor so overlapping HII bubbles don't erase the cloud
        density = density * mix(0.15, 1.0, min_cavity_factor);

        // Optical depth and Beer-Lambert extinction (scale-invariant in cosmology mode!)
        let eff_abs = select(neb.absorption_coefficient, 2.2 / box_half, is_cosmo);
        let d_tau = eff_abs * density * ds;
        let step_transmittance = exp(-d_tau);

        // Ambient cold molecular gas emission (rich celestial hues across radii)
        let r_norm = clamp(r_core / 450.0, 0.0, 1.0);
        let core_color = vec3<f32>(1.25, 0.65, 0.28);  // Warm glowing pre-stellar amber core
        let mid_color = vec3<f32>(0.20, 0.75, 0.85);   // Luminous celestial cyan / teal
        let outer_color = vec3<f32>(0.55, 0.25, 0.85); // Cosmic violet outer veil

        let gas_color = mix(core_color, mix(mid_color, outer_color, smoothstep(0.35, 0.85, r_norm)), smoothstep(0.10, 0.45, r_norm));
        // Spiral arm contrast: luminous cyan/blue arm ridges and deep amber/smoky dust lanes
        let arm_tint = mix(vec3<f32>(0.22, 0.12, 0.08), vec3<f32>(0.35, 0.95, 1.45), pow(max(spiral_modulation, 0.0), 1.8));
        let final_gas_color = mix(gas_color, arm_tint, t_spiral * 0.85);
        var ambient_gas = final_gas_color * density * 0.11;
        var ambient_scatter = vec3<f32>(0.25, 0.45, 0.85) * density * neb.scattering_albedo * 0.05;
        if (is_cosmo) {
            let t_log = log(max(cosmo_temp, 100.0)) / log(10.0);
            let c_recomb = vec3<f32>(2.4, 0.68, 0.16);   // 3000 K glowing CMB last-scattering orange
            let c_cold_cmb = vec3<f32>(0.24, 0.62, 1.55); // CMB acoustic cold troughs inside sphere
            let c_warm = vec3<f32>(2.1, 1.35, 0.55);
            let c_hot = vec3<f32>(0.85, 1.15, 2.4);      // Early radiation-era plasma
            let plasma_bb = mix(
                mix(c_recomb, c_warm, smoothstep(3.45, 4.1, t_log)),
                c_hot,
                smoothstep(4.1, 5.6, t_log),
            );
            let cmb_mottle = mix(c_cold_cmb, c_recomb, clamp(fbm_turb * 1.38, 0.0, 1.0));
            let plasma_rgb = mix(plasma_bb, cmb_mottle, smoothstep(5000.0, 2900.0, cosmo_temp) * 0.72);
            // Rich IllustrisTNG / Millennium-style 3D Cosmic Web palette:
            // Deep indigo sheets -> luminous violet-sapphire filaments -> incandescent gold-crimson knots
            let c_sheet = vec3<f32>(0.24, 0.16, 0.68);
            let c_fil = vec3<f32>(0.78, 0.42, 1.85);
            let c_knot = vec3<f32>(3.2, 1.45, 0.55);
            let web_rgb = mix(
                mix(c_sheet, c_fil, clamp(web_vals.y * 1.45, 0.0, 1.0)),
                c_knot,
                clamp(web_vals.z * 1.35, 0.0, 1.0),
            ) * select(0.75, 1.65, highlight_web);
            var cosmo_tint = mix(web_rgb, plasma_rgb, smoothstep(0.02, 0.45, plasma_opacity));

            // Multi-layered HDR Singularity Detonation palette:
            // Blinding Planck white-blue core -> molten gold shock -> electric violet-crimson tendrils
            if (exp_flash > 0.01) {
                let c_planck = vec3<f32>(9.5, 9.0, 11.5);
                let c_fire = vec3<f32>(6.8, 2.4, 0.48);
                let c_violet = vec3<f32>(3.4, 0.62, 5.2);
                let c_crimson = vec3<f32>(3.8, 0.36, 0.22);
                let outer_blast = mix(c_violet, c_crimson, smoothstep(0.45, 0.88, r_frac));
                let mid_blast = mix(c_fire, outer_blast, smoothstep(0.28, 0.76, r_frac));
                let core_w = clamp(exp(-r_frac * r_frac * 10.0) * (1.0 + cosmo_jets * 0.5), 0.0, 1.0);
                let detonation_rgb = mix(mid_blast, c_planck, core_w);
                cosmo_tint = mix(cosmo_tint, detonation_rgb, clamp(exp_flash * (0.72 + 0.45 * cosmo_shell), 0.0, 1.0));
            }

            let web_emit = select(0.42, 1.05, highlight_web);
            ambient_gas = cosmo_tint * density * mix(web_emit, 1.15, max(plasma_opacity * 0.65, exp_flash));
            ambient_scatter = cosmo_tint * density * 0.14;
        }
        // Live GPU fluid thermal shock glow (supernova blast heating & dense collapsing Jeans cores)
        let shock_tint = mix(vec3<f32>(1.40, 0.55, 0.22), vec3<f32>(0.45, 0.95, 1.65), clamp(live_speed * 0.4, 0.0, 1.0));
        let live_thermal_glow = select(shock_tint * live_shock_heat * live_active * 0.32, vec3<f32>(0.0), is_cosmo);

        let total_emission = ambient_gas + ambient_scatter + in_scatter * neb.scattering_albedo + cavity_glow + live_thermal_glow;
        accumulated_color = accumulated_color + transmittance * total_emission * (1.0 - step_transmittance);

        transmittance = transmittance * step_transmittance;
        current_t = current_t + ds;
    }

    let cosmo_mode = neb.cosmology_params.x > 0.5;
    let alpha = clamp(1.0 - transmittance, 0.0, select(0.72, 0.94, cosmo_mode));
    let max_hdr = select(2.2, 12.0, cosmo_mode);
    let safe_color = clamp(accumulated_color, vec3<f32>(0.0), vec3<f32>(max_hdr));
    out.color = vec4<f32>(safe_color, alpha);
    return out;
}
