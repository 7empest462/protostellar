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
    // x: universe_visual_radius (AU), y: explosion_intensity, z: highlight_web (0/1), w: show_cmb_map (0/1)
    expansion_params: vec4<f32>,
    // xyz: RenderOrigin / universe_visual_radius (f64-shifted on CPU), w: acoustic angular scale (ell_A / 301.5)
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

// 5-stop ESA Planck diverging colormap for ΔT/T CMB surface-of-last-scattering anisotropies
fn planck_cmb_colormap(dt_norm: f32) -> vec3<f32> {
    let t = clamp(dt_norm, 0.0, 1.0);
    let c0 = vec3<f32>(0.04, 0.15, 0.64); // Cold spot (-300 uK) deep sapphire
    let c1 = vec3<f32>(0.18, 0.66, 1.02); // Cool spot (-120 uK) azure-cyan
    let c2 = vec3<f32>(0.95, 0.94, 0.86); // Mean T_CMB (0 uK) pale cream
    let c3 = vec3<f32>(1.38, 0.78, 0.20); // Warm spot (+120 uK) golden-amber
    let c4 = vec3<f32>(1.58, 0.22, 0.07); // Hot spot (+300 uK) crimson-ochre
    if (t < 0.28) {
        return mix(c0, c1, t / 0.28);
    } else if (t < 0.50) {
        return mix(c1, c2, (t - 0.28) / 0.22);
    } else if (t < 0.72) {
        return mix(c2, c3, (t - 0.50) / 0.22);
    }
    return mix(c3, c4, (t - 0.72) / 0.28);
}

// Multi-harmonic spherical ΔT/T fluctuation coupling large-scale Sachs-Wolfe potential (delta)
// with acoustic peak mottling scaled by live angular horizon scale ell_scale = ell_A / 301.5.
fn sample_cmb_anisotropy(dir: vec3<f32>, delta_sw: f32, bao_wave: f32, ell_scale: f32) -> f32 {
    let ac1 = fbm_turb3(dir * (7.4 * ell_scale) + vec3<f32>(3.1, 7.7, 13.3)) - 0.5;
    let ac2 = noise3(dir * (18.5 * ell_scale) + vec3<f32>(17.2, 5.9, 23.4)) - 0.5;
    return clamp(0.5 + delta_sw * 0.22 + bao_wave * 0.16 + ac1 * 1.12 + ac2 * 0.46, 0.0, 1.0);
}

// Dedicated 120k-particle GPU kernel for `ScenarioPreset::FirstGalaxies` (epoch_index == 8u):
// Renders 3 merging protogalactic spiral starburst disks bound to live N-body SMBH/LRD nuclei,
// curved tidal gas bridges, outer cosmic-web cold-accretion filaments, and bipolar quasar outflows.
fn compute_first_galaxies_particle(idx: u32) {
    let node_count = min(u.num_nodes, 8u);
    if (node_count == 0u) {
        particles[idx].pos_mass = vec4<f32>(0.0, 0.0, 0.0, 0.0);
        return;
    }

    let vis_t = u.time_params.w;
    let r1 = rand01(idx * 5u + 11u);
    let r2 = rand01(idx * 5u + 23u);
    let r3 = rand01(idx * 5u + 37u);
    let r4 = rand01(idx * 5u + 53u);

    // Partition 120k tracers: 78% spiral starburst disks, 14% tidal bridges & cosmic web streams, 8% quasar outflows
    let bucket = idx % 100u;

    if (bucket < 78u) {
        // Assign particle to one of the merging protogalactic nuclei (weighted by galaxy size)
        let g_idx = select(
            select(0u, 1u, bucket >= 40u),
            min(2u, node_count - 1u),
            bucket >= 64u,
        ) % node_count;
        let host = u.nodes_pos_kind[g_idx];
        let is_lrd = host.w >= 2.5;
        let disk_r = select(select(1380.0, 1020.0, g_idx == 1u), 760.0, g_idx >= 2u);

        // Tilted 3D disk basis per protogalaxy
        let tilt_x = select(select(0.24, -0.48, g_idx == 1u), 0.62, g_idx >= 2u);
        let tilt_z = select(select(0.14, 0.36, g_idx == 1u), -0.42, g_idx >= 2u);
        let disk_up = normalize(vec3<f32>(sin(tilt_z), cos(tilt_x) * cos(tilt_z), sin(tilt_x)));
        let disk_right = normalize(cross(disk_up, vec3<f32>(0.0, 0.0, 1.0)));
        let disk_fwd = normalize(cross(disk_right, disk_up));

        // Exponential radial profile with 2-arm logarithmic starburst spiral density waves
        let rad_norm = pow(max(r1, 0.002), 0.72);
        let r = rad_norm * disk_r;
        let arm_idx = f32(idx & 1u);
        let spiral_pitch = 4.6 * log(rad_norm * 8.0 + 1.0);
        let arm_scatter = (r2 - 0.5) * (0.55 + 0.95 * rad_norm);
        let omega = 1.15 / (pow(rad_norm, 0.65) + 0.14);
        let angle = arm_idx * PI + spiral_pitch + arm_scatter + vis_t * omega * 0.22;

        // Vertical scale height flares near outer starburst rim
        let h_scale = disk_r * (0.04 + 0.09 * rad_norm) * (r3 * 2.0 - 1.0);
        var local_p = (disk_right * cos(angle) + disk_fwd * sin(angle)) * r + disk_up * h_scale;

        // Live tidal warping toward neighboring merging galaxy
        if (node_count > 1u) {
            let nbr_idx = (g_idx + 1u) % node_count;
            let to_nbr = u.nodes_pos_kind[nbr_idx].xyz - host.xyz;
            let sep = max(length(to_nbr), 250.0);
            let tidal_pull = clamp(1800.0 / sep, 0.08, 0.55) * rad_norm * rad_norm;
            let pull_dir = to_nbr / sep;
            let align = dot(normalize(local_p + vec3<f32>(1e-4)), pull_dir);
            local_p = local_p + pull_dir * (align * disk_r * 0.38 * tidal_pull);
        }

        let pos = host.xyz + local_p;

        // Starburst spiral arm contrast & JWST color palette
        let arm_core = exp(-arm_scatter * arm_scatter * 5.2);
        let bulge = smoothstep(0.32, 0.0, rad_norm);
        let c_core = select(vec3<f32>(2.3, 1.45, 0.72), vec3<f32>(2.55, 0.38, 0.18), is_lrd);
        let c_ob_starburst = vec3<f32>(0.55, 1.10, 2.75);
        let c_halpha_knot = vec3<f32>(2.25, 0.34, 1.18);
        let c_disk_haze = vec3<f32>(0.34, 0.42, 0.92);

        let is_halpha = r4 > 0.76 && arm_core > 0.45 && rad_norm > 0.16;
        let arm_rgb = select(
            mix(c_disk_haze, c_ob_starburst, arm_core),
            c_halpha_knot,
            is_halpha,
        );
        let rgb = mix(arm_rgb, c_core, bulge);
        let alpha = clamp((0.26 + 0.62 * arm_core + 0.35 * bulge) * smoothstep(1.06, 0.75, rad_norm), 0.08, 1.0);

        particles[idx].pos_mass = vec4<f32>(pos, 1.0);
        particles[idx].vel_temp = vec4<f32>(0.0, 0.0, 0.0, 12000.0);
        particles[idx].composition = vec4<f32>(rgb, alpha);
        return;
    }

    if (bucket < 92u) {
        // Tidal gas bridges between the merging nuclei + outer cosmic-web cold accretion streams
        let seg = idx % 6u;
        var p_a = u.nodes_pos_kind[0u].xyz;
        var p_b = u.nodes_pos_kind[min(1u, node_count - 1u)].xyz;
        var is_outer_web = false;
        if (seg < 3u && node_count > 1u) {
            p_a = u.nodes_pos_kind[seg % node_count].xyz;
            p_b = u.nodes_pos_kind[(seg + 1u) % node_count].xyz;
        } else {
            is_outer_web = true;
            let anchor = seg % node_count;
            p_a = u.nodes_pos_kind[anchor].xyz;
            let web_angle = f32(seg) * 2.094 + 0.55;
            let web_dir = normalize(vec3<f32>(cos(web_angle), 0.32 * sin(web_angle * 2.0), sin(web_angle)));
            p_b = p_a + web_dir * 4200.0;
        }

        let t_flow = fract(r1 + vis_t * select(0.035, -0.025, is_outer_web));
        let mid = (p_a + p_b) * 0.5;
        let perp = normalize(cross(p_b - p_a, vec3<f32>(0.0, 1.0, 0.15)) + vec3<f32>(1e-4));
        let arch = perp * (sin(t_flow * PI) * select(420.0, 580.0, is_outer_web));
        let tube_r = (0.12 + 0.88 * r2) * select(165.0, 260.0, is_outer_web);
        let tube_ang = r3 * 2.0 * PI;
        let radial_off = (perp * cos(tube_ang) + vec3<f32>(0.0, sin(tube_ang), 0.0)) * tube_r;
        let pos = mix(p_a, p_b, t_flow) + arch + radial_off;

        let c_bridge = mix(vec3<f32>(0.36, 0.72, 1.65), vec3<f32>(1.45, 0.42, 1.25), sin(t_flow * PI));
        let c_web = vec3<f32>(0.42, 0.24, 1.05);
        let rgb = select(c_bridge, c_web, is_outer_web);
        let alpha = select(0.42, 0.26, is_outer_web) * smoothstep(0.0, 0.14, t_flow) * smoothstep(1.0, 0.82, t_flow);

        particles[idx].pos_mass = vec4<f32>(pos, 1.0);
        particles[idx].vel_temp = vec4<f32>(0.0, 0.0, 0.0, 8000.0);
        particles[idx].composition = vec4<f32>(rgb, clamp(alpha, 0.05, 0.85));
        return;
    }

    // Bipolar quasar ionization cones / outflows billowing perpendicular to the active galactic nuclei
    let g_idx = (idx % node_count);
    let host = u.nodes_pos_kind[g_idx];
    let tilt_x = select(select(0.24, -0.48, g_idx == 1u), 0.62, g_idx >= 2u);
    let tilt_z = select(select(0.14, 0.36, g_idx == 1u), -0.42, g_idx >= 2u);
    let jet_axis = normalize(vec3<f32>(sin(tilt_z), cos(tilt_x) * cos(tilt_z), sin(tilt_x)));
    let jet_r = normalize(cross(jet_axis, vec3<f32>(0.0, 0.0, 1.0)));
    let jet_f = normalize(cross(jet_r, jet_axis));

    let side = select(-1.0, 1.0, (idx & 1u) == 0u);
    let z_flow = fract(r1 + vis_t * 0.08);
    let dist_along = (0.04 + 0.96 * z_flow) * 1650.0;
    let cone_w = (35.0 + dist_along * 0.22) * sqrt(r2);
    let cone_ang = r3 * 2.0 * PI + vis_t * 0.6;
    let pos = host.xyz
        + jet_axis * (side * dist_along)
        + (jet_r * cos(cone_ang) + jet_f * sin(cone_ang)) * cone_w;

    let c_quasar = mix(vec3<f32>(0.75, 1.35, 2.85), vec3<f32>(1.95, 0.45, 1.35), z_flow);
    let alpha = 0.58 * (1.0 - z_flow) * smoothstep(0.0, 0.08, z_flow);
    particles[idx].pos_mass = vec4<f32>(pos, 1.0);
    particles[idx].vel_temp = vec4<f32>(0.0, 0.0, 0.0, 50000.0);
    particles[idx].composition = vec4<f32>(c_quasar, clamp(alpha, 0.04, 0.90));
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let idx = global_id.x;
    if (idx >= u.num_particles) {
        return;
    }

    if (u.epoch_index == 8u) {
        compute_first_galaxies_particle(idx);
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
    let show_cmb_map = u.expansion_params.w > 0.5;
    let ell_scale = clamp(u.origin_unit.w, 0.45, 2.40);
    let is_cmb_shell_tracer = select((idx & 7u) == 1u, (idx & 1u) == 0u, show_cmb_map);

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
    if ((is_baryon || is_cmb_shell_tracer) && primordial_xe > 0.04) {
        let r_comoving_cmpc = q_r * COSMOLOGY_BOX_RADIUS_CMPC;
        let wave = cos(PI * (r_comoving_cmpc - r_s_cmpc) / max(r_s_cmpc, 1e-3));
        bao_crest = wave * primordial_xe;
        if (is_baryon) {
            let dir = normalize(q_unit + vec3<f32>(1e-5));
            disp_unit = disp_unit + dir * (wave * 0.025 * primordial_xe);
        }
    }

    // Smooth radial boundary damping eliminates any compressed hard outer shell crust
    if (exp_flash <= 0.04) {
        disp_unit = disp_unit * smoothstep(1.05, 0.72, q_r);
    } else {
        disp_unit = disp_unit * smoothstep(1.18, 0.62, q_r);
    }

    var pos_unit = q_unit + disp_unit;
    let q_dir = normalize(q_unit + vec3<f32>(1e-5));
    let w_infl = 1.0 - smoothstep(-32.0, -30.5, log_t);
    let last_scatter_window =
        smoothstep(640.0, 960.0, redshift) * (1.0 - smoothstep(1260.0, 1620.0, redshift));
    let cmb_dt = sample_cmb_anisotropy(q_dir, delta, bao_crest, ell_scale);
    let shell_w = select(
        0.0,
        clamp(select(last_scatter_window * 0.72, 1.0, show_cmb_map) * (1.0 - w_infl), 0.0, 1.0),
        is_cmb_shell_tracer,
    );
    let shell_pos_unit = q_dir * (0.955 + 0.012 * (cmb_dt - 0.5));
    pos_unit = mix(pos_unit, shell_pos_unit, shell_w);
    let edge_fade = mix(smoothstep(1.05, 0.76, length(pos_unit)), 1.0, shell_w);

    // Floating-origin-shifted RenderOrigin-relative position in AU (zero f32 cancellation near zoomed halos)
    var pos = (pos_unit - u.origin_unit.xyz) * univ_r;

    // 3. Protogalactic domain capture around isolated Little Red Dots / IMBHs / Pop-III halos
    var near_lrd = 0.0;
    var near_pop3 = 0.0;
    let node_count = min(u.num_nodes, 32u);
    if (node_count > 0u && redshift < 45.0 && shell_w < 0.5) {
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
    let w_cmb = smoothstep(0.015, 0.18, primordial_xe);

    // 4a. Inflation detonation palette: searing blue-white core -> gold-orange -> deep ember-red
    let core_glow = smoothstep(0.58, 0.0, q_r);
    let c_infl_core = vec3<f32>(3.5, 4.0, 5.5);
    let c_infl_gold = vec3<f32>(2.8, 1.1, 0.25);
    let c_infl_ember = vec3<f32>(1.65, 0.20, 0.05);
    let outer_shock = mix(c_infl_ember, c_infl_gold, clamp(overdense * 0.7 + turb_boost * 0.65, 0.0, 1.0));
    let inflation_col = mix(outer_shock, c_infl_core, clamp(core_glow + shock_crest * 0.38, 0.0, 1.0));

    // 4b. Primordial CMB / BAO plasma fireball + Planck ΔT/T Surface of Last Scattering
    let bb = plasma_blackbody_rgb(cmb_temp);
    let planck_col = planck_cmb_colormap(cmb_dt);
    let cmb_hot = vec3<f32>(1.65, 0.62, 0.16);
    let cmb_cold = vec3<f32>(0.24, 0.52, 1.15);
    let cmb_mottle = mix(
        mix(cmb_cold, cmb_hot, clamp(overdense + 0.35 * bao_crest, 0.0, 1.0)),
        planck_col * 1.12,
        clamp(last_scatter_window * 0.85, 0.0, 1.0),
    );
    let recomb_blend = smoothstep(5000.0, 2900.0, cmb_temp);
    let base_p = mix(bb * (0.72 + 0.45 * overdense), cmb_mottle * 1.25, recomb_blend * 0.78);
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

    // Smooth crossfade: post-recombination -> CMB fireball -> Planck horizon shell -> inflation
    var rgb = mix(post_recomb_col, cmb_col, w_cmb);
    rgb = mix(rgb, planck_col * 1.18, shell_w);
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
    alpha = mix(alpha, 0.56, shell_w);
    alpha = mix(alpha, infl_alpha, w_infl) * edge_fade;

    particles[idx].pos_mass = vec4<f32>(pos, 1.0);
    particles[idx].vel_temp = vec4<f32>(0.0, 0.0, 0.0, clamp(cmb_temp, 2.7, 1.0e6));
    particles[idx].composition = vec4<f32>(rgb, clamp(alpha, 0.0, 1.0));
}
