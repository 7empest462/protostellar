// WGSL Expanding Big Bang & Comoving ΛCDM Cosmic Web Compute Kernel (Zero-Readback GPU)
// Starts as an ultra-dense blinding singularity, erupts through Slow-Roll Inflation & Reheating
// into an expanding true-AU observable universe with internal BAO/CMB plasma waves, then
// condenses into 3D Zel'dovich Cosmic Web filaments and distinct protogalactic spiral domains
// around every isolated JWST Little Red Dot and Pop-III cluster.

struct Particle {
    pos_mass: vec4<f32>,    // xyz: RenderOrigin-relative world pos (AU), w: mass (> 0 alive)
    vel_temp: vec4<f32>,    // xyz: velocity, w: temperature in K
    composition: vec4<f32>, // Direct linear RGB color + dynamic alpha weight
};

struct CosmologyUniforms {
    num_particles: u32,
    num_modes: u32,
    num_nodes: u32,
    epoch_index: u32,
    // x: growth_factor_d, y: ionization_xe, z: cmb_temp_k, w: reionized_fraction
    cosmo_params: vec4<f32>,
    // x: log10_cosmic_sec, y: sound_horizon_cmpc, z: redshift, w: visual_time
    time_params: vec4<f32>,
    // x: universe_visual_radius (AU), y: explosion_intensity, z: highlight_web (0/1), w: reserved
    expansion_params: vec4<f32>,
    // xyz: RenderOrigin / universe_visual_radius (computed in f64 on CPU for jitter-free close-ups)
    origin_unit: vec4<f32>,
    // xyz: wavevector k, w: amplitude
    mode_k_amp: array<vec4<f32>, 24>,
    // x: phase, yzw: reserved
    mode_phase: array<vec4<f32>, 24>,
    // xyz: RenderOrigin-relative halo pos (AU), w: node_type (0=PBH, 1=PopIII, 2=MediumBH, 3=LittleRedDot)
    nodes_pos_kind: array<vec4<f32>, 32>,
    // x: mass_solar, y: radius_units, z: halo_mass, w: reserved
    nodes_mass_rad: array<vec4<f32>, 32>,
};

@group(0) @binding(0)
var<storage, read_write> particles: array<Particle>;

@group(0) @binding(1)
var<uniform> u: CosmologyUniforms;

const PI: f32 = 3.14159265359;
const COSMOLOGY_BOX_RADIUS_CMPC: f32 = 14250.0;

fn hash_u32(n: u32) -> u32 {
    var x = n;
    x = ((x >> 16u) ^ x) * 0x45d9f3bu;
    x = ((x >> 16u) ^ x) * 0x45d9f3bu;
    x = (x >> 16u) ^ x;
    return x;
}

fn rand01(seed: u32) -> f32 {
    return f32(hash_u32(seed) & 0x00ffffffu) / 16777216.0;
}

fn hash3(p: vec3<f32>) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 = p3 + dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u_f = f * f * (3.0 - 2.0 * f);
    let n00 = mix(hash3(i + vec3<f32>(0.0, 0.0, 0.0)), hash3(i + vec3<f32>(1.0, 0.0, 0.0)), u_f.x);
    let n10 = mix(hash3(i + vec3<f32>(0.0, 1.0, 0.0)), hash3(i + vec3<f32>(1.0, 1.0, 0.0)), u_f.x);
    let n01 = mix(hash3(i + vec3<f32>(0.0, 0.0, 1.0)), hash3(i + vec3<f32>(1.0, 0.0, 1.0)), u_f.x);
    let n11 = mix(hash3(i + vec3<f32>(0.0, 1.0, 1.0)), hash3(i + vec3<f32>(1.0, 1.0, 1.0)), u_f.x);
    return mix(mix(n00, n10, u_f.y), mix(n01, n11, u_f.y), u_f.z);
}

fn fbm_turb3(p: vec3<f32>) -> f32 {
    let n1 = noise3(p);
    let n2 = noise3(p * 2.13 + vec3<f32>(11.7, 23.1, 7.3));
    let n3 = noise3(p * 4.29 + vec3<f32>(5.4, 17.9, 29.2));
    return n1 * 0.56 + n2 * 0.30 + n3 * 0.14;
}

fn unit_sphere_lagrangian(idx: u32) -> vec3<f32> {
    // Uniform spherical 3D distribution in unit ball (radius <= 0.95)
    let u1 = fract(f32(idx) * 0.7548776662 + rand01(idx * 3u + 1u) * 0.09);
    let u2 = fract(f32(idx) * 0.5698402909 + rand01(idx * 3u + 2u) * 0.09);
    let u3 = fract(f32(idx) * 0.4301597090 + rand01(idx * 3u + 3u) * 0.09);
    let cos_th = u1 * 2.0 - 1.0;
    let sin_th = sqrt(max(1.0 - cos_th * cos_th, 0.0));
    let phi = u2 * 2.0 * PI;
    let rad = pow(max(u3, 1e-5), 0.3333333) * 0.95;
    return vec3<f32>(sin_th * cos(phi), cos_th, sin_th * sin(phi)) * rad;
}

fn plasma_blackbody_rgb(temp_k: f32) -> vec3<f32> {
    let t_log = log(max(temp_k, 100.0)) / log(10.0);
    let c_ultra = vec3<f32>(1.15, 1.20, 1.85);
    let c_hot = vec3<f32>(0.62, 0.90, 1.55);
    let c_warm = vec3<f32>(1.40, 0.95, 0.42);
    let c_recomb = vec3<f32>(1.55, 0.48, 0.14);
    let f1 = smoothstep(3.45, 4.1, t_log);
    let f2 = smoothstep(4.1, 5.5, t_log);
    let f3 = smoothstep(5.5, 8.0, t_log);
    return mix(mix(mix(c_recomb, c_warm, f1), c_hot, f2), c_ultra, f3);
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let idx = global_id.x;
    if (idx >= u.num_particles) {
        return;
    }

    let is_baryon = (idx & 3u) == 0u;
    let q_unit = unit_sphere_lagrangian(idx);
    let q_r = length(q_unit);
    let growth_d = clamp(u.cosmo_params.x, 0.0, 2.5);
    let xe = clamp(u.cosmo_params.y, 0.0, 1.0);
    let cmb_temp = u.cosmo_params.z;
    let q_hii = clamp(u.cosmo_params.w, 0.0, 1.0);
    let log_t = u.time_params.x;
    let r_s_cmpc = u.time_params.y;
    let redshift = u.time_params.z;
    let vis_t = u.time_params.w;
    let univ_r = max(u.expansion_params.x, 0.5);
    let exp_flash = clamp(u.expansion_params.y, 0.0, 1.0);
    let highlight_web = u.expansion_params.z > 0.5;

    // Gate primordial ionization by redshift so late-time H/He Reionization (z <= 10)
    // never re-triggers BAO plasma waves or the primordial CMB fireball.
    let primordial_era = smoothstep(150.0, 450.0, redshift);
    let primordial_xe = xe * primordial_era;

    // 1. Evaluate 3D Zel'dovich displacement Psi(q) and primordial overdensity delta(q)
    var psi = vec3<f32>(0.0);
    var delta = 0.0;
    let mode_count = min(u.num_modes, 24u);
    for (var m = 0u; m < mode_count; m = m + 1u) {
        let ka = u.mode_k_amp[m];
        let k = ka.xyz;
        let amp = ka.w;
        let phase = u.mode_phase[m].x;
        let arg = dot(k, q_unit) * PI + phase;
        let k2 = max(dot(k, k), 0.25);
        delta = delta + amp * cos(arg);
        psi = psi - (k / k2) * (amp * sin(arg));
    }

    // 2. Physical expansion with smooth boundary damping (no hard outer crust)
    let web_amp = clamp(growth_d * 4.2, 0.0, 1.0) * 0.24;
    var disp_unit = psi * web_amp;

    // Asymmetric, turbulent Singularity & Inflation detonation driven by layered 3D noise
    // and amplified primordial delta perturbations (no periodic flower-spoke sin/cos lobes).
    var shock_crest = 0.0;
    var turb_boost = 0.0;
    if (exp_flash > 0.04) {
        let dir = normalize(q_unit + vec3<f32>(1e-5));
        let n_turb = fbm_turb3(q_unit * 4.6 + vec3<f32>(vis_t * 0.35, -vis_t * 0.22, vis_t * 0.18));
        let asym_plume = clamp(n_turb * 0.72 + smoothstep(-0.4, 1.2, delta) * 0.45, 0.0, 1.25);
        let wave_r = sin(q_r * 14.0 + n_turb * 4.2 - vis_t * 5.2);
        shock_crest = smoothstep(0.40, 0.92, q_r) * (0.55 + 0.65 * n_turb) + max(wave_r, 0.0) * 0.40;
        turb_boost = asym_plume * exp_flash;
        let radial_push = exp_flash * (0.12 + 0.48 * asym_plume * q_r + wave_r * 0.05);
        disp_unit = disp_unit + dir * radial_push + psi * (exp_flash * 0.14);
    }

    // Baryon Acoustic Oscillations (BAO) strictly inside the primordial plasma era
    var bao_crest = 0.0;
    if (is_baryon && primordial_xe > 0.04) {
        let r_comoving_cmpc = q_r * COSMOLOGY_BOX_RADIUS_CMPC;
        let wave = cos(PI * (r_comoving_cmpc - r_s_cmpc) / max(r_s_cmpc, 1e-3));
        bao_crest = wave * primordial_xe;
        let dir = normalize(q_unit + vec3<f32>(1e-5));
        disp_unit = disp_unit + dir * (wave * 0.025 * primordial_xe);
    }

    // Smooth radial boundary damping eliminates any compressed hard outer shell crust
    if (exp_flash <= 0.04) {
        disp_unit = disp_unit * smoothstep(1.05, 0.72, q_r);
    } else {
        disp_unit = disp_unit * smoothstep(1.18, 0.62, q_r);
    }

    let pos_unit = q_unit + disp_unit;
    let edge_fade = smoothstep(1.05, 0.76, length(pos_unit));

    // Floating-origin-shifted RenderOrigin-relative position in AU (zero f32 cancellation near zoomed halos)
    var pos = (pos_unit - u.origin_unit.xyz) * univ_r;

    // 3. Protogalactic domain capture around isolated Little Red Dots / IMBHs / Pop-III halos
    var near_lrd = 0.0;
    var near_pop3 = 0.0;
    let node_count = min(u.num_nodes, 32u);
    if (node_count > 0u && redshift < 45.0) {
        var best_idx = 0u;
        var best_dist = 1e30;
        for (var n = 0u; n < node_count; n = n + 1u) {
            let d = length(u.nodes_pos_kind[n].xyz - pos);
            if (d < best_dist) {
                best_dist = d;
                best_idx = n;
            }
        }
        let np = u.nodes_pos_kind[best_idx];
        let domain_r = univ_r * select(0.055, 0.090, np.w >= 2.5);
        if (best_dist < domain_r) {
            let to_node = np.xyz - pos;
            let w = pow(1.0 - best_dist / domain_r, 1.55);
            let radial = to_node / max(best_dist, 1.0);
            let spin_axis = normalize(vec3<f32>(
                sin(f32(best_idx) * 1.7),
                1.2,
                cos(f32(best_idx) * 2.3),
            ));
            let tangent = normalize(cross(spin_axis, radial) + vec3<f32>(1e-4));
            let orbital_angle = vis_t * (0.35 + 1.2 * w) + f32(best_idx);
            let swirl_mag = domain_r * 0.16 * w * select(0.28, 0.85, is_baryon);
            let disk_flatten = -spin_axis * (dot(pos - np.xyz, spin_axis) * w * select(0.15, 0.52, is_baryon));
            pos = pos
                + to_node * (w * select(0.26, 0.42, is_baryon))
                + tangent * (swirl_mag * (0.7 + 0.3 * sin(orbital_angle)))
                + disk_flatten;
            if (np.w >= 2.5) {
                near_lrd = w;
            } else {
                near_pop3 = w;
            }
        }
    }

    // 4. Smooth epoch-crossfaded RGB coloring & dynamic alpha aligned with `classify_cosmology_epoch`
    let overdense = smoothstep(-0.15, 1.45, delta);
    let filament_mask = smoothstep(0.15, 0.85, overdense);
    let w_infl = 1.0 - smoothstep(-32.0, -30.5, log_t);
    let w_cmb = smoothstep(0.015, 0.18, primordial_xe);

    // 4a. Inflation detonation palette: searing blue-white core -> gold-orange -> deep ember-red
    let core_glow = smoothstep(0.58, 0.0, q_r);
    let c_infl_core = vec3<f32>(3.5, 4.0, 5.5);
    let c_infl_gold = vec3<f32>(2.8, 1.1, 0.25);
    let c_infl_ember = vec3<f32>(1.65, 0.20, 0.05);
    let outer_shock = mix(c_infl_ember, c_infl_gold, clamp(overdense * 0.7 + turb_boost * 0.65, 0.0, 1.0));
    let inflation_col = mix(outer_shock, c_infl_core, clamp(core_glow + shock_crest * 0.38, 0.0, 1.0));

    // 4b. Primordial CMB / BAO plasma fireball palette
    let bb = plasma_blackbody_rgb(cmb_temp);
    let cmb_hot = vec3<f32>(1.65, 0.62, 0.16);
    let cmb_cold = vec3<f32>(0.24, 0.52, 1.15);
    let cmb_mottle = mix(cmb_cold, cmb_hot, clamp(overdense + 0.35 * bao_crest, 0.0, 1.0));
    let recomb_blend = smoothstep(5000.0, 2900.0, cmb_temp);
    let base_p = mix(bb * (0.72 + 0.45 * overdense), cmb_mottle * 1.25, recomb_blend * 0.75);
    let cmb_col = select(base_p * 0.72, base_p * 1.15, is_baryon);

    // 4c. Post-Recombination Cosmic Web, Electric Blue-White Pop-III & Dusty Crimson-Amber LRDs
    let web_boost = select(1.0, 2.35, highlight_web);
    let dm_void = vec3<f32>(0.05, 0.04, 0.14);
    let dm_filament = vec3<f32>(0.36, 0.22, 0.92) * web_boost;
    let dm_node = vec3<f32>(0.68, 0.48, 1.45) * web_boost;
    let dm_col = mix(dm_void, mix(dm_filament, dm_node, overdense), smoothstep(0.05, 0.58, growth_d * 4.5));

    let gas_neutral = vec3<f32>(0.14, 0.20, 0.34) * (0.45 + 0.70 * overdense);
    let gas_ionized = mix(vec3<f32>(0.28, 0.78, 1.25), vec3<f32>(0.78, 0.92, 1.45), overdense);
    let pop3_starburst = vec3<f32>(0.75, 1.05, 2.35);
    let lrd_crimson = mix(vec3<f32>(2.15, 0.24, 0.16), vec3<f32>(2.35, 0.62, 0.22), near_lrd * 0.35);
    let baryon_reion = mix(gas_neutral, gas_ionized, clamp(q_hii * 0.85, 0.0, 1.0));
    let baryon_pop3 = mix(baryon_reion, pop3_starburst, clamp(near_pop3 * 1.35, 0.0, 1.0));
    let baryon_col = mix(baryon_pop3, lrd_crimson, clamp(near_lrd * 1.45, 0.0, 1.0));

    let post_recomb_col = select(
        mix(dm_col, vec3<f32>(0.95, 0.36, 0.24), near_lrd * 0.45),
        baryon_col,
        is_baryon,
    );

    // Smooth crossfade: post-recombination -> CMB fireball -> inflation detonation
    var rgb = mix(post_recomb_col, cmb_col, w_cmb);
    rgb = mix(rgb, inflation_col, w_infl);

    // Dynamic alpha: transparent voids, dim neutral Dark Ages filaments, luminous Pop-III & LRDs
    let void_alpha = select(0.03, 0.22, highlight_web);
    let dm_alpha = mix(void_alpha, select(0.24, 0.68, highlight_web), filament_mask);
    let neutral_baryon_alpha = mix(0.04, 0.26, filament_mask);
    let active_boost = clamp(q_hii * 0.72 + near_pop3 * 0.95 + near_lrd * 1.0, 0.0, 1.0);
    let baryon_alpha = mix(neutral_baryon_alpha, mix(0.75, 1.0, max(near_pop3, near_lrd)), active_boost);
    let post_recomb_alpha = select(dm_alpha, baryon_alpha, is_baryon);

    let cmb_alpha = select(0.68, 0.88, is_baryon);
    let infl_alpha = clamp(0.78 + core_glow * 0.22, 0.0, 1.0);
    var alpha = mix(post_recomb_alpha, cmb_alpha, w_cmb);
    alpha = mix(alpha, infl_alpha, w_infl) * edge_fade;

    particles[idx].pos_mass = vec4<f32>(pos, 1.0);
    particles[idx].vel_temp = vec4<f32>(0.0, 0.0, 0.0, clamp(cmb_temp, 2.7, 1.0e6));
    particles[idx].composition = vec4<f32>(rgb, clamp(alpha, 0.0, 1.0));
}
