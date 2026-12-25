// WGSL Expanding Big Bang & Comoving ΛCDM Cosmic Web Compute Kernel (500k Zero-Readback GPU)
// Starts as an ultra-dense blinding singularity, erupts through Slow-Roll Inflation & Reheating
// into an expanding 80,000-unit observable universe with internal BAO/CMB plasma waves, then
// condenses into 3D Zel'dovich Cosmic Web filaments and distinct protogalactic spiral domains
// around every isolated JWST Little Red Dot and Pop-III cluster.

struct Particle {
    pos_mass: vec4<f32>,    // xyz: world pos, w: mass (> 0 alive)
    vel_temp: vec4<f32>,    // xyz: velocity, w: temperature in K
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
    // x: universe_visual_radius, y: explosion_intensity, z: highlight_web (0/1), w: reserved
    expansion_params: vec4<f32>,
    // xyz: wavevector k, w: amplitude
    mode_k_amp: array<vec4<f32>, 24>,
    // x: phase, yzw: reserved
    mode_phase: array<vec4<f32>, 24>,
    // xyz: halo world pos, w: node_type (0=PBH, 1=PopIII, 2=MediumBH, 3=LittleRedDot)
    nodes_pos_kind: array<vec4<f32>, 32>,
    // x: mass_solar, y: radius_units, z: halo_mass, w: reserved
    nodes_mass_rad: array<vec4<f32>, 32>,
};

@group(0) @binding(0)
var<storage, read_write> particles: array<Particle>;

@group(0) @binding(1)
var<uniform> u: CosmologyUniforms;

const PI: f32 = 3.14159265359;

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

fn unit_sphere_lagrangian(idx: u32) -> vec3<f32> {
    // Uniform spherical 3D distribution in unit ball (radius <= 0.96) so the observable universe
    // expands as a crisp 3D sphere inside pure black primordial void.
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

    // 2. Physical expansion from Singularity (R=15) -> 40,000-unit Observable Universe
    let web_amp = clamp(growth_d * 4.2, 0.0, 1.0) * 0.24;
    var disp_unit = psi * web_amp;

    // During Singularity & Inflation detonation, launch explosive radial starburst streamers & shockwaves
    var shock_crest = 0.0;
    var jet_boost = 0.0;
    if (exp_flash > 0.04) {
        let dir = normalize(q_unit + vec3<f32>(1e-5));
        let angular_jet = pow(
            clamp(
                0.5 + 0.5 * sin(dir.x * 11.0 + dir.y * 9.0) * cos(dir.z * 13.0 - dir.x * 7.0),
                0.0,
                1.0,
            ),
            2.4,
        );
        let wave_r = sin(q_r * 18.0 - vis_t * 6.5);
        shock_crest = smoothstep(0.45, 0.95, q_r) + max(wave_r, 0.0) * 0.55;
        jet_boost = angular_jet * exp_flash;
        // Propel glowing plasma jets & shock ejecta beyond the core sphere so the blast looks visceral
        disp_unit = disp_unit + dir * (exp_flash * (0.22 + 0.95 * angular_jet * q_r + wave_r * 0.08));
    }

    // Baryon Acoustic Oscillations (BAO) inside the expanding plasma sphere prior to Recombination
    var bao_crest = 0.0;
    if (is_baryon && xe > 0.04) {
        let wave = sin(q_r * 28.0 - r_s_cmpc * 0.14 - vis_t * 1.5);
        bao_crest = wave * xe;
        let dir = normalize(q_unit + vec3<f32>(1e-5));
        disp_unit = disp_unit + dir * (wave * 0.025 * xe);
    }

    var pos_unit = q_unit + disp_unit;
    let r_u = length(pos_unit);
    let max_r_u = mix(0.98, 2.25, exp_flash);
    if (r_u > max_r_u) {
        pos_unit = pos_unit * (max_r_u / r_u);
    }
    var pos = pos_unit * univ_r;

    // 3. Protogalactic domain capture: each isolated Little Red Dot / IMBH / Pop-III halo
    // forms its own swirling protogalactic spiral disk & filamentary inflow streams!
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
            // Flatten baryons gently toward an equatorial protogalactic disk + spiral swirl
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

    // 4. Epoch-driven physically grounded RGB coloring
    let overdense = smoothstep(-0.15, 1.45, delta);
    var rgb = vec3<f32>(0.18, 0.14, 0.34);

    if (log_t < -31.5) {
        // Magnificent Singularity & Inflation Detonation: blinding Planck core + fiery gold-violet-crimson jets
        let core_glow = smoothstep(0.60, 0.0, q_r);
        let c_core = vec3<f32>(4.8, 4.4, 5.6);
        let c_gold = vec3<f32>(3.6, 1.75, 0.42);
        let c_violet = vec3<f32>(2.4, 0.58, 3.6);
        let c_crimson = vec3<f32>(2.8, 0.36, 0.24);
        let outer_jet = mix(c_violet, c_crimson, smoothstep(0.35, 1.0, q_r));
        let blast_col = mix(outer_jet, c_gold, clamp(overdense + jet_boost * 0.85, 0.0, 1.0));
        rgb = mix(blast_col, c_core, clamp(core_glow + shock_crest * 0.45, 0.0, 1.0));
    } else if (xe > 0.06) {
        // Internal CMB / Primordial Plasma Fireball with acoustic hot/cold mottling
        let bb = plasma_blackbody_rgb(cmb_temp);
        let cmb_hot = vec3<f32>(1.65, 0.62, 0.16);
        let cmb_cold = vec3<f32>(0.24, 0.52, 1.15);
        let cmb_mottle = mix(cmb_cold, cmb_hot, clamp(overdense + 0.35 * bao_crest, 0.0, 1.0));
        let recomb_blend = smoothstep(5000.0, 2900.0, cmb_temp);
        let base_p = mix(bb * (0.72 + 0.45 * overdense), cmb_mottle * 1.25, recomb_blend * 0.75);
        rgb = select(base_p * 0.72, base_p * 1.15, is_baryon);
    } else {
        // Post-Recombination Dark Ages -> 3D Cosmic Web -> Isolated Protogalaxies & Little Red Dots
        let web_boost = select(1.0, 2.35, highlight_web);
        let dm_void = vec3<f32>(0.05, 0.04, 0.14);
        let dm_filament = vec3<f32>(0.36, 0.22, 0.92) * web_boost;
        let dm_node = vec3<f32>(0.68, 0.48, 1.45) * web_boost;
        let dm_col = mix(dm_void, mix(dm_filament, dm_node, overdense), smoothstep(0.05, 0.58, growth_d * 4.5));

        let gas_neutral = vec3<f32>(0.14, 0.20, 0.34) * (0.45 + 0.70 * overdense);
        let gas_ionized = mix(vec3<f32>(0.28, 0.78, 1.25), vec3<f32>(1.15, 0.88, 0.42), overdense);
        let baryon_base = mix(gas_neutral, gas_ionized, clamp(q_hii * 0.85 + near_pop3 * 1.1, 0.0, 1.0));
        // Protogalactic crimson-gold spiral streams feeding each JWST Little Red Dot
        let lrd_crimson = mix(vec3<f32>(1.55, 0.20, 0.18), vec3<f32>(1.85, 0.72, 0.28), near_lrd * 0.5);
        let baryon_col = mix(baryon_base, lrd_crimson, clamp(near_lrd * 1.4, 0.0, 1.0));

        rgb = select(mix(dm_col, vec3<f32>(0.92, 0.34, 0.95), near_lrd * 0.55), baryon_col, is_baryon);
    }

    particles[idx].pos_mass = vec4<f32>(pos, 1.0);
    particles[idx].vel_temp = vec4<f32>(0.0, 0.0, 0.0, clamp(cmb_temp, 2.7, 1.0e6));
    particles[idx].composition = vec4<f32>(rgb, 1.0);
}
