// WGSL Comoving ΛCDM Cosmic Web Compute Kernel (500k Zero-Readback GPU Vertex Pulling)
// Evolves 75% Cold Dark Matter + 25% Primordial Baryon tracers from Slow-Roll Inflation
// through BAO Plasma Ripples, Saha Recombination, Zel'dovich Filament Collapse, Pop-III
// Cosmic Dawn, and converging cold-gas inflows into JWST Little Red Dots.

struct Particle {
    pos_mass: vec4<f32>,    // xyz: comoving pos in [-900, +900], w: mass (> 0 alive)
    vel_temp: vec4<f32>,    // xyz: peculiar velocity, w: temperature in K
    composition: vec4<f32>, // Direct linear RGB color + alpha weight in Galaxy pull mode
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
    // xyz: wavevector k, w: amplitude
    mode_k_amp: array<vec4<f32>, 24>,
    // x: phase, yzw: reserved
    mode_phase: array<vec4<f32>, 24>,
    // xyz: comoving node pos, w: node_type (0=PBH, 1=PopIII, 2=MediumBH, 3=LittleRedDot)
    nodes_pos_kind: array<vec4<f32>, 32>,
    // x: mass_solar, y: radius_units, z: halo_mass, w: reserved
    nodes_mass_rad: array<vec4<f32>, 32>,
};

@group(0) @binding(0)
var<storage, read_write> particles: array<Particle>;

@group(0) @binding(1)
var<uniform> u: CosmologyUniforms;

const PI: f32 = 3.14159265359;
const BOX_HALF: f32 = 860.0;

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

fn lagrangian_pos(idx: u32) -> vec3<f32> {
    // Quasi-random 3D glass distribution inside [-BOX_HALF, +BOX_HALF]^3
    let r1 = fract(f32(idx) * 0.7548776662 + rand01(idx * 3u + 1u) * 0.08);
    let r2 = fract(f32(idx) * 0.5698402909 + rand01(idx * 3u + 2u) * 0.08);
    let r3 = fract(f32(idx) * 0.4301597090 + rand01(idx * 3u + 3u) * 0.08);
    let p = (vec3<f32>(r1, r2, r3) * 2.0 - vec3<f32>(1.0)) * BOX_HALF;
    // Soft spherical envelope so the comoving volume sits gracefully in deep space
    let r = length(p);
    let soft = select(1.0, BOX_HALF * 1.04 / max(r, 1.0), r > BOX_HALF * 1.04);
    return p * soft;
}

fn plasma_blackbody_rgb(temp_k: f32) -> vec3<f32> {
    let t_log = log(max(temp_k, 100.0)) / log(10.0);
    // 10^8+ K: electric violet-white; 10^5 K: blue-white; 6000 K: solar gold; 3000 K: orange-amber
    let c_ultra = vec3<f32>(0.85, 0.90, 1.45);
    let c_hot = vec3<f32>(0.55, 0.80, 1.35);
    let c_warm = vec3<f32>(1.25, 0.88, 0.42);
    let c_recomb = vec3<f32>(1.35, 0.48, 0.16);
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

    let is_baryon = (idx & 3u) == 0u; // 25% baryons, 75% cold dark matter
    let q = lagrangian_pos(idx);
    let growth_d = clamp(u.cosmo_params.x, 0.0, 2.5);
    let xe = clamp(u.cosmo_params.y, 0.0, 1.0);
    let cmb_temp = u.cosmo_params.z;
    let q_hii = clamp(u.cosmo_params.w, 0.0, 1.0);
    let log_t = u.time_params.x;
    let r_s_cmpc = u.time_params.y;
    let redshift = u.time_params.z;
    let vis_t = u.time_params.w;

    // 1. Evaluate 3D Zel'dovich displacement Psi(q) and local overdensity delta(q)
    let inv_box = PI / 900.0;
    var psi = vec3<f32>(0.0);
    var delta = 0.0;
    let mode_count = min(u.num_modes, 24u);
    for (var m = 0u; m < mode_count; m = m + 1u) {
        let ka = u.mode_k_amp[m];
        let k = ka.xyz;
        let amp = ka.w;
        let phase = u.mode_phase[m].x;
        let arg = dot(k, q) * inv_box + phase;
        let k2 = max(dot(k, k), 0.25);
        delta = delta + amp * cos(arg);
        // Gradient of potential: particles flow along -grad(Phi) toward overdensity sheets/filaments
        psi = psi - (k / k2) * (amp * sin(arg));
    }

    // 2. Smooth growth scaling from Inflation -> Dark Ages -> Cosmic Web Filaments
    let inflation_stretch = smoothstep(-36.0, -32.0, log_t);
    let web_factor = clamp(growth_d * 3.8, 0.0, 1.0) * 195.0;
    var disp = psi * web_factor;

    // 3. Baryon Acoustic Oscillations (BAO) ripples for baryons prior to Recombination
    var bao_crest = 0.0;
    if (is_baryon && xe > 0.05) {
        let r_q = max(length(q), 1.0);
        let sound_r_units = clamp(r_s_cmpc * 2.2, 20.0, 380.0);
        let wave = sin(r_q * 0.032 - sound_r_units * 0.065 - vis_t * 1.4);
        bao_crest = wave * xe;
        disp = disp + normalize(q) * (wave * 24.0 * xe);
    }

    // During slow-roll inflation (log_t < -32), visualize exponential horizon expansion
    let inf_scale = mix(0.18, 1.0, inflation_stretch);
    var pos = (q + disp) * inf_scale;

    // 4. Local gravitational infall toward top collapsed NFW halos, Pop-III stars & Little Red Dots
    var near_lrd = 0.0;
    var near_pop3 = 0.0;
    var min_node_dist = 1e6;
    let node_count = min(u.num_nodes, 32u);
    if (node_count > 0u && redshift < 45.0) {
        var infall = vec3<f32>(0.0);
        for (var n = 0u; n < node_count; n = n + 1u) {
            let np = u.nodes_pos_kind[n];
            let nm = u.nodes_mass_rad[n];
            let to_node = np.xyz - pos;
            let dist = max(length(to_node), 12.0);
            if (dist < min_node_dist) {
                min_node_dist = dist;
            }
            let pull_r = select(175.0, 290.0, np.w >= 2.5);
            if (dist < pull_r) {
                let w = pow(1.0 - dist / pull_r, 1.8);
                let baryon_boost = select(0.55, 1.15, is_baryon);
                let swirl = cross(vec3<f32>(0.0, 1.0, 0.0), to_node / dist) * (w * 28.0 * sin(vis_t * 0.6 + f32(n)));
                infall = infall + to_node * (w * 0.36 * baryon_boost) + swirl * select(0.15, 0.65, is_baryon);
                if (np.w >= 2.5) {
                    near_lrd = max(near_lrd, w);
                } else {
                    near_pop3 = max(near_pop3, w);
                }
            }
        }
        pos = pos + infall;
    }

    // Wrap/clamp softly inside comoving box
    pos = clamp(pos, vec3<f32>(-910.0), vec3<f32>(910.0));

    // 5. Epoch-driven physically grounded RGB coloring
    let overdense = smoothstep(-0.2, 1.6, delta);
    var rgb = vec3<f32>(0.18, 0.14, 0.34);

    if (log_t < -31.5) {
        // Slow-roll inflation quantum vacuum fluctuations: electric violet/cyan/white lattice
        rgb = mix(vec3<f32>(0.35, 0.18, 0.85), vec3<f32>(0.95, 0.96, 1.40), overdense);
    } else if (xe > 0.08) {
        // Primordial plasma & BAO era: blackbody temperature glow modulated by acoustic waves
        let bb = plasma_blackbody_rgb(cmb_temp);
        let mod_val = clamp(0.65 + 0.35 * overdense + 0.25 * bao_crest, 0.25, 1.5);
        let dm_hint = vec3<f32>(0.30, 0.22, 0.62);
        rgb = select(mix(dm_hint, bb * 0.55, xe), bb * mod_val, is_baryon);
    } else {
        // Post-Recombination Dark Ages -> Cosmic Web -> Pop-III & JWST Little Red Dots
        let dm_void = vec3<f32>(0.09, 0.07, 0.20);
        let dm_filament = vec3<f32>(0.32, 0.20, 0.78);
        let dm_node = vec3<f32>(0.52, 0.38, 1.15);
        let dm_col = mix(dm_void, mix(dm_filament, dm_node, overdense), smoothstep(0.05, 0.65, growth_d * 4.5));

        let gas_neutral = vec3<f32>(0.16, 0.22, 0.34) * (0.45 + 0.65 * overdense);
        let gas_ionized = mix(vec3<f32>(0.22, 0.68, 1.05), vec3<f32>(0.95, 0.82, 0.45), overdense);
        let baryon_base = mix(gas_neutral, gas_ionized, clamp(q_hii * 0.85 + near_pop3 * 0.9, 0.0, 1.0));
        // Converging cold-stream inflows into JWST Little Red Dots glow deep ruby-crimson
        let lrd_crimson = vec3<f32>(1.45, 0.22, 0.18);
        let baryon_col = mix(baryon_base, lrd_crimson, clamp(near_lrd * 1.35, 0.0, 1.0));

        rgb = select(mix(dm_col, vec3<f32>(0.78, 0.28, 0.85), near_lrd * 0.45), baryon_col, is_baryon);
    }

    particles[idx].pos_mass = vec4<f32>(pos, 1.0);
    particles[idx].vel_temp = vec4<f32>(0.0, 0.0, 0.0, clamp(cmb_temp, 2.7, 1.0e6));
    particles[idx].composition = vec4<f32>(rgb, 1.0);
}
