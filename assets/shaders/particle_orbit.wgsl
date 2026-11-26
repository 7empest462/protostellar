// WGSL Compute Shader for 100,000+ Particle Keplerian Orbital Mechanics, Planetary Resonances & Gas Drag
// Emits compact per-body accretion counts + active particle count into `accretion_summary` (132 bytes)
// to eliminate 24 MB/frame full-particle GPU -> CPU readbacks when using GPU Vertex Pulling.

struct Particle {
    pos_mass: vec4<f32>,   // xyz = position in AU, w = mass in M_sun
    vel_temp: vec4<f32>,   // xyz = velocity in AU/yr, w = temp in K
    composition: vec4<f32>, // x: silicate, y: ice, z: metal, w: gas
};

struct SimUniforms {
    star_pos: vec3<f32>,
    star_mass: f32,
    dt: f32,
    gas_scale: f32,
    inner_radius: f32,
    outer_radius: f32,
    g_const: f32,
    enable_gas_drag: u32,
    num_particles: u32,
    ref_temp_1au: f32,
    shockwave_radius: f32,
    softening_sq: f32,
    num_massive_bodies: u32,
    snow_line_au: f32,
    tractor_pos_mass: vec4<f32>,
    massive_bodies: array<vec4<f32>, 32>, // xyz: pos, w: mass
};

@group(0) @binding(0) var<storage, read_write> particles: array<Particle>;
@group(0) @binding(1) var<uniform> uniforms: SimUniforms;
// 0..32: per-massive-body accreted particle counts this frame, 32: total surviving active particles
@group(0) @binding(2) var<storage, read_write> accretion_summary: array<atomic<u32>, 33>;

const PI: f32 = 3.141592653589793;

// High-speed on-chip workgroup-shared cache for coalescing massive body gravitational evaluation
// and workgroup-reducing surviving particle counts (64x fewer global atomic ops).
var<workgroup> shared_massive_bodies: array<vec4<f32>, 32>;
var<workgroup> wg_alive_count: atomic<u32>;

fn compute_newtonian_accel(
    p_pos: vec3<f32>,
    star: vec3<f32>,
    n_bodies: u32,
    is_massive_central: bool,
    max_a: f32,
) -> vec3<f32> {
    var acc = vec3<f32>(0.0, 0.0, 0.0);
    if (uniforms.star_mass > 0.0) {
        let to_star = star - p_pos;
        let d2 = max(dot(to_star, to_star) + uniforms.softening_sq, 1.0e-8);
        let m_eff = uniforms.star_mass * (1.0 - 0.0005);
        acc = acc + to_star * (uniforms.g_const * m_eff / (d2 * sqrt(d2)));
    }
    for (var j: u32 = 0u; j < n_bodies; j = j + 1u) {
        let mb = shared_massive_bodies[j];
        let m_body_mass = mb.w;
        if (m_body_mass <= 0.0) {
            continue;
        }
        let to_body = mb.xyz - p_pos;
        let dist_sq = dot(to_body, to_body) + uniforms.softening_sq;
        let min_eff_sq = select(
            select(0.000001, 0.0004, m_body_mass >= 0.08),
            0.04,
            is_massive_central,
        );
        let eff_d2 = max(dist_sq, min_eff_sq);
        acc = acc + to_body * (uniforms.g_const * m_body_mass / (eff_d2 * sqrt(eff_d2)));
    }
    if (uniforms.tractor_pos_mass.w > 0.0) {
        let to_trac = uniforms.tractor_pos_mass.xyz - p_pos;
        let d2 = dot(to_trac, to_trac) + 0.005 * 0.005;
        acc = acc + to_trac * (uniforms.g_const * uniforms.tractor_pos_mass.w / (d2 * sqrt(d2)));
    }
    let a_mag = length(acc);
    if (a_mag > max_a) {
        acc = acc * (max_a / a_mag);
    }
    return acc;
}

@compute @workgroup_size(64)
fn main(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_index) lid: u32,
) {
    // Cooperative workgroup caching: first 32 threads preload massive bodies into LDS
    if (lid < 32u) {
        shared_massive_bodies[lid] = uniforms.massive_bodies[lid];
    }
    if (lid == 0u) {
        atomicStore(&wg_alive_count, 0u);
    }
    workgroupBarrier();

    let gas_drag_enabled = (uniforms.enable_gas_drag & 1u) != 0u;
    let record_alive = (uniforms.enable_gas_drag & 2u) == 0u;
    let dt = max(uniforms.dt, 0.0);

    let idx = gid.x;
    if (idx < uniforms.num_particles && idx < arrayLength(&particles)) {
        var p = particles[idx];
        let mass = p.pos_mass.w;
        if (mass > 0.0) {
            if (dt <= 0.0) {
                if (record_alive) {
                    atomicAdd(&wg_alive_count, 1u);
                }
            } else {
                var killed = false;
                let star = uniforms.star_pos;
                var pos = p.pos_mass.xyz;
                let rel_star = pos - star;
                let dx = rel_star.x;
                let dz = rel_star.z;
                let min_r = max(uniforms.inner_radius * 0.5, 0.001);
                var r = max(sqrt(dx * dx + dz * dz), min_r);
                let r_3d = max(length(rel_star), min_r);
                let safe_star_mass = max(uniforms.star_mass, 1.0e-9);
                let is_massive_central = uniforms.star_mass > 10.0;
                var phi = atan2(dz, dx);
                let prev_phi = phi;

                // Effective stellar mass (radiation pressure reduces effective gravity by ~0.05%)
                let m_eff = max(uniforms.star_mass, 0.0) * (1.0 - 0.0005);
                let omega = sqrt(uniforms.g_const * m_eff / (r * r * r));
                let v_k = omega * r;
                let v_circ_prev = vec3<f32>(-v_k * sin(prev_phi), 0.0, v_k * cos(prev_phi));
                let has_prev_vel = dot(p.vel_temp.xyz, p.vel_temp.xyz) > 1.0e-10;
                let cur_vel = select(v_circ_prev, p.vel_temp.xyz, has_prev_vel);

                // Scan massive bodies for companion dominance, circumplanetary sub-disks, and max system mass
                let n_bodies = min(uniforms.num_massive_bodies, 32u);
                var max_mb_mass: f32 = 0.0;
                var is_companion_dominated = false;
                var best_comp_score: f32 = 0.0;
                var dom_mass: f32 = 0.0;
                var dom_d: f32 = 1.0;
                var in_cpd = false;
                var cpd_pos = vec3<f32>(0.0, 0.0, 0.0);
                var cpd_mass: f32 = 0.0;
                var cpd_roche: f32 = 0.0;
                var cpd_outer: f32 = 0.0;

                for (var j: u32 = 0u; j < n_bodies; j = j + 1u) {
                    let mb = shared_massive_bodies[j];
                    let m_body = mb.w;
                    if (m_body <= 0.0) {
                        continue;
                    }
                    max_mb_mass = max(max_mb_mass, m_body);
                    if (m_body >= 0.08) {
                        let d_comp = max(length(mb.xyz - pos), 0.001);
                        let comp_r_star = max(length(mb.xyz - star), 0.001);
                        let comp_hill = comp_r_star * pow(m_body / (3.0 * safe_star_mass), 0.3333333);
                        let grav_dom = (m_body / (d_comp * d_comp)) >= (safe_star_mass / (r_3d * r_3d)) * 0.25;
                        let in_capture_zone = d_comp < min(max(comp_hill * 1.5, 4.0), comp_r_star * 0.75);
                        if (grav_dom || in_capture_zone) {
                            is_companion_dominated = true;
                        }
                        let score = m_body / (d_comp * d_comp);
                        if (score > best_comp_score) {
                            best_comp_score = score;
                            dom_mass = m_body;
                            dom_d = d_comp;
                            in_cpd = false;
                        }
                    } else if (m_body >= 0.0000030 && !is_massive_central) {
                        let d_p = max(length(mb.xyz - pos), 0.00001);
                        let p_r_star = max(length(mb.xyz - star), 0.01);
                        let hill_r = p_r_star * pow(m_body / (3.0 * safe_star_mass), 0.3333333);
                        let phys_r = clamp(0.0000426 * pow(m_body / 0.000003003, 0.3333333), 0.00004, 0.0012);
                        let roche_r = phys_r * 2.6;
                        // Shield captured Hill-sphere dust (full 1.0 R_Hill) around all >= 1 M_earth
                        // planets from stellar wind & ignition shockwaves so moons can coalesce.
                        let outer_r = hill_r * 1.00;
                        if (outer_r > roche_r * 1.2 && d_p > roche_r && d_p < outer_r) {
                            is_companion_dominated = true;
                            let score = m_body / (d_p * d_p);
                            if (score > best_comp_score) {
                                best_comp_score = score;
                                dom_mass = m_body;
                                dom_d = d_p;
                                in_cpd = true;
                                cpd_pos = mb.xyz;
                                cpd_mass = m_body;
                                cpd_roche = roche_r;
                                cpd_outer = outer_r;
                            }
                        }
                    }
                }

                let is_massive_system = max(uniforms.star_mass, max_mb_mass) > 10.0;
                let max_a = select(2500.0, 45000.0, is_massive_system);
                let max_speed = select(300.0, 8000.0, is_massive_system);
                let specific_energy = 0.5 * dot(cur_vel, cur_vel) - uniforms.g_const * max(uniforms.star_mass, 0.0) / r_3d;
                let is_unbound = specific_energy >= 0.0;
                let use_newtonian = is_companion_dominated || (r > uniforms.outer_radius * 1.10) || is_unbound;

                var vel = cur_vel;

                if (in_cpd) {
                    // Direct co-moving circumplanetary Keplerian integration:
                    // Locks captured dust to the giant planet's moving frame so neither high time
                    // warp nor stellar ignition shockwaves can strip the moon-forming sub-disk.
                    let rel_p = pos - cpd_pos;
                    let r_cpd_raw = max(length(rel_p.xz), cpd_roche * 1.10);
                    let r_cpd = clamp(r_cpd_raw * exp(-0.06 * dt), cpd_roche * 1.12, cpd_outer * 0.82);
                    let phi_cpd_0 = atan2(rel_p.z, rel_p.x);
                    let omega_cpd = sqrt(uniforms.g_const * cpd_mass / (r_cpd * r_cpd * r_cpd));
                    let v_cpd = omega_cpd * r_cpd;
                    var phi_cpd = phi_cpd_0 + omega_cpd * dt;
                    phi_cpd = phi_cpd - floor(phi_cpd / (2.0 * PI)) * (2.0 * PI);

                    let y_rel = clamp(rel_p.y * exp(-1.2 * dt), -r_cpd * 0.12, r_cpd * 0.12);
                    let star_rel = cpd_pos - star;
                    let r_p = max(length(star_rel.xz), 0.01);
                    let v_p_mag = sqrt(uniforms.g_const * safe_star_mass / r_p);
                    let p_vel = vec3<f32>(-v_p_mag * (star_rel.z / r_p), 0.0, v_p_mag * (star_rel.x / r_p));
                    // Advect planet center along its circular arc over this substep
                    let omega_p = v_p_mag / r_p;
                    let phi_p = atan2(star_rel.z, star_rel.x) + omega_p * dt;
                    let next_cpd_pos = vec3<f32>(
                        star.x + r_p * cos(phi_p),
                        cpd_pos.y,
                        star.z + r_p * sin(phi_p),
                    );
                    pos = next_cpd_pos + vec3<f32>(r_cpd * cos(phi_cpd), y_rel, r_cpd * sin(phi_cpd));
                    vel = p_vel + vec3<f32>(-v_cpd * sin(phi_cpd), 0.0, v_cpd * cos(phi_cpd));
                } else if (use_newtonian) {
                    // Pure 3D Newtonian KDK with adaptive inner substepping for companion-captured,
                    // outer-disk, or unbound particles (skips central-star circularization & midplane clamp).
                    var min_period: f32 = 1.0e9;
                    if (dom_mass > 0.0) {
                        min_period = min(
                            min_period,
                            2.0 * PI * sqrt((dom_d * dom_d * dom_d) / max(uniforms.g_const * dom_mass, 1.0e-9)),
                        );
                    }
                    if (uniforms.star_mass > 0.0) {
                        min_period = min(
                            min_period,
                            2.0 * PI * sqrt((r_3d * r_3d * r_3d) / max(uniforms.g_const * uniforms.star_mass, 1.0e-9)),
                        );
                    }
                    let inner_steps = clamp(u32(ceil(dt / max(min_period * 0.05, 1.0e-4))), 1u, 32u);
                    let h = dt / f32(inner_steps);
                    let half_h = 0.5 * h;
                    var acc = compute_newtonian_accel(pos, star, n_bodies, is_massive_central, max_a);

                    for (var s: u32 = 0u; s < inner_steps; s = s + 1u) {
                        vel = vel + acc * half_h;
                        let v_half_mag = length(vel);
                        if (v_half_mag > max_speed) {
                            vel = vel * (max_speed / v_half_mag);
                        }
                        pos = pos + vel * h;

                        acc = compute_newtonian_accel(pos, star, n_bodies, is_massive_central, max_a);
                        vel = vel + acc * half_h;
                        let v_end_mag = length(vel);
                        if (v_end_mag > max_speed) {
                            vel = vel * (max_speed / v_end_mag);
                        }

                        for (var j: u32 = 0u; j < n_bodies; j = j + 1u) {
                            let mb = shared_massive_bodies[j];
                            let m_body_mass = mb.w;
                            if (m_body_mass <= 0.0) {
                                continue;
                            }
                            let to_body = mb.xyz - pos;
                            let dist = sqrt(dot(to_body, to_body) + uniforms.softening_sq);
                            let p_dist_au = max(length(mb.xyz - star), 0.001);
                            let hill_r = p_dist_au * pow(m_body_mass / (3.0 * safe_star_mass), 0.3333333);
                            let physical_r = clamp(0.0000426 * pow(m_body_mass / 0.000003003, 0.3333333), 0.00001, 0.010);
                            let max_acc = select(0.005, 0.85, is_massive_system);
                            let is_cpd_giant = !is_massive_central && m_body_mass >= 0.0000030 && m_body_mass < 0.08 && (hill_r * 0.45 > physical_r * 3.0);
                            let default_acc_r = clamp(physical_r + 0.60 * hill_r, physical_r, max(physical_r, max_acc));
                            let acc_r = select(default_acc_r, max(physical_r, min(physical_r * 2.4, hill_r * 0.14)), is_cpd_giant);

                            if (dist < acc_r) {
                                atomicAdd(&accretion_summary[j], 1u);
                                p.pos_mass = vec4<f32>(0.0, -5000.0, 0.0, -(1.0 + f32(j)));
                                p.vel_temp = vec4<f32>(0.0, 0.0, 0.0, 0.0);
                                particles[idx] = p;
                                killed = true;
                                break;
                            }
                        }
                        if (killed) {
                            break;
                        }
                    }

                    // Gentle prograde circumplanetary viscous circularization inside 2.6 R_p .. 0.45 R_Hill
                    if (!killed && in_cpd) {
                        let rel_p = pos - cpd_pos;
                        let d_xz = length(rel_p.xz);
                        let d_3d = length(rel_p);
                        if (d_xz > 0.00001 && d_3d > cpd_roche && d_3d < cpd_outer) {
                            let star_rel = cpd_pos - star;
                            let r_p = max(length(star_rel.xz), 0.01);
                            let v_p_mag = sqrt(uniforms.g_const * safe_star_mass / r_p);
                            let p_vel = vec3<f32>(-v_p_mag * (star_rel.z / r_p), 0.0, v_p_mag * (star_rel.x / r_p));
                            let v_cpd = sqrt(uniforms.g_const * cpd_mass / d_xz);
                            let tangent = vec3<f32>(-rel_p.z / d_xz, 0.0, rel_p.x / d_xz);
                            let target_vel = p_vel + tangent * v_cpd;
                            let relax = clamp(1.0 - exp(-1.4 * dt), 0.0, 0.45);
                            vel = mix(vel, target_vel, relax);
                            pos.y = cpd_pos.y + (pos.y - cpd_pos.y) * exp(-1.2 * dt);
                        }
                    }
                } else {
                    let v_pert = select(
                        vec3<f32>(0.0, 0.0, 0.0),
                        (p.vel_temp.xyz - v_circ_prev) * exp(-2.5 * dt),
                        has_prev_vel,
                    );

                    // Smooth orbital phase advance
                    phi = phi + omega * dt;
                    phi = phi - floor(phi / (2.0 * PI)) * (2.0 * PI);

                    // Aerodynamic Gas Drag & Secular Inward Drift with Dual Pressure Traps
                    // (Inner silicate trap ~0.35 AU & cold-finger water snow line ~2.7-3.65 AU)
                    // Only apply central-star disk gas drag inside the primary protoplanetary disk so
                    // particles captured by an escaping companion/intruder star are not pulled back.
                    if (gas_drag_enabled && uniforms.gas_scale > 0.001 && r <= uniforms.outer_radius * 1.10) {
                        let r_norm = max(r / 1.0, 0.01);
                        let h_norm = 0.033 * pow(r_norm, 0.25);
                        let h_scale = max(0.030 * r * pow(r_norm, 0.25), 0.0001);
                        let z_atten = exp(-0.5 * (pos.y * pos.y) / (h_scale * h_scale));
                        let eta_0 = 0.5 * h_norm * h_norm * 3.25;

                        let snow_line = select(2.7, uniforms.snow_line_au, uniforms.snow_line_au > 0.1);
                        let dr_snow = r - snow_line;
                        let snow_trap = 1.0 - 1.85 * exp(-(dr_snow * dr_snow) / (2.0 * 0.25 * 0.25));

                        let inner_trap_r = max(uniforms.inner_radius * 2.0, 0.35);
                        let dr_inner = r - inner_trap_r;
                        let inner_trap = select(
                            1.0,
                            1.0 - 1.65 * exp(-(dr_inner * dr_inner) / (2.0 * 0.16 * 0.16)),
                            r < 1.8,
                        );

                        let eta_eff = eta_0 * snow_trap * inner_trap;
                        let stokes = 0.055;
                        let drift_factor = (2.0 * stokes) / (1.0 + stokes * stokes);
                        let v_drift = -drift_factor * eta_eff * v_k * uniforms.gas_scale * z_atten;

                        let max_inward = select(r * 0.005, r * 0.0012, r < 2.0);
                        let radial_step = clamp(-v_drift * dt, -r * 0.001, max_inward);
                        r = max(r - radial_step, uniforms.inner_radius * 0.95);
                    }

                    // Stellar Blast Shockwave & Photo-evaporative Dust Clearing
                    // Planets >= 1 M_earth cast a gravitational wind shadow (1.65 R_Hill) so passing
                    // dust is shielded and captured into moon-forming sub-disks during ignition.
                    var in_giant_wind_shadow = false;
                    if (!is_massive_central && uniforms.shockwave_radius > 0.0) {
                        for (var j: u32 = 0u; j < n_bodies; j = j + 1u) {
                            let mb = shared_massive_bodies[j];
                            if (mb.w >= 0.0000030 && mb.w < 0.08) {
                                let p_r_s = max(length(mb.xyz - star), 0.01);
                                let hill_r = p_r_s * pow(mb.w / (3.0 * safe_star_mass), 0.3333333);
                                if (length(pos - mb.xyz) < hill_r * 1.65) {
                                    in_giant_wind_shadow = true;
                                    break;
                                }
                            }
                        }
                    }
                    if (uniforms.shockwave_radius > 0.0 && !in_giant_wind_shadow) {
                        // T-Tauri ignition wind clears the inner sublimation cavity (< 2.2 AU) and
                        // tenuous gas-rich dust, while rocky/icy pebbles in the Asteroid Belt,
                        // giant-planet feeding zones, and Kuiper Belt remain in orbit to form
                        // asteroids, comets, and moons.
                        let inner_clear_r = min(uniforms.shockwave_radius, 2.2);
                        let is_light_gas_dust = p.composition.w > 0.35;
                        if (r < inner_clear_r) {
                            if (r < min(uniforms.shockwave_radius * 0.85, 1.45)) {
                                p.pos_mass = vec4<f32>(0.0, -5000.0, 0.0, 0.0);
                                particles[idx] = p;
                                killed = true;
                            } else {
                                let smooth_push = max(1.2 * dt, (inner_clear_r - r) * clamp(1.2 * dt, 0.0, 0.25));
                                r = min(r + smooth_push, uniforms.outer_radius);
                            }
                        } else if (is_light_gas_dust && r < uniforms.shockwave_radius) {
                            let gas_push = max(0.8 * dt, (uniforms.shockwave_radius - r) * clamp(0.6 * dt, 0.0, 0.15));
                            r = min(r + gas_push, uniforms.outer_radius);
                        } else if (abs(r - uniforms.shockwave_radius) < 1.2) {
                            let shock_boost = (1.2 - abs(r - uniforms.shockwave_radius)) / 1.2;
                            r = r + shock_boost * 0.25 * dt;
                        }
                    }

                    if (!killed) {
                        // Keep particles outside the star's inner sublimation cavity without artificially
                        // walling off escaping or companion-captured circumstellar disks at outer_radius.
                        let escape_limit = max(uniforms.outer_radius * 12.0, 600.0);
                        r = clamp(r, uniforms.inner_radius * 0.75, escape_limit);

                        // Baseline coordinates with vertical flared scale-height confinement
                        pos.x = star.x + r * cos(phi);
                        let h_disk = max(0.030 * r * pow(r / 1.0, 0.25), 0.0002);
                        pos.y = clamp(pos.y * exp(-0.02 * dt), -h_disk * 2.5, h_disk * 2.5);
                        pos.z = star.z + r * sin(phi);

                        // Baseline circular velocity plus carried non-circular perturbation
                        vel = vec3<f32>(-v_k * sin(phi), 0.0, v_k * cos(phi)) + v_pert;

                        // Phase 2: Planetary Perturbations & Hill-Sphere Resonant Clearing (cached via workgroup LDS)
                        var a_pert = vec3<f32>(0.0, 0.0, 0.0);
                        for (var j: u32 = 0u; j < n_bodies; j = j + 1u) {
                            let mb = shared_massive_bodies[j];
                            let m_body_mass = mb.w;
                            if (m_body_mass <= 0.0) {
                                continue;
                            }

                            let to_body = mb.xyz - pos;
                            let dist_sq = dot(to_body, to_body) + uniforms.softening_sq;
                            let dist = sqrt(dist_sq);

                            // Planetary Accretion Check: If particle enters physical/bound envelope, absorb it!
                            let p_dist_au = max(length(mb.xyz - star), 0.001);
                            let hill_r = p_dist_au * pow(m_body_mass / (3.0 * safe_star_mass), 0.3333333);
                            let physical_r = clamp(0.0000426 * pow(m_body_mass / 0.000003003, 0.3333333), 0.00001, 0.010);
                            let max_acc = select(0.005, 0.85, is_massive_system);
                            let is_cpd_giant = !is_massive_central && m_body_mass >= 0.0000030 && m_body_mass < 0.08 && (hill_r * 0.45 > physical_r * 3.0);
                            let default_acc_r = clamp(physical_r + 0.60 * hill_r, physical_r, max(physical_r, max_acc));
                            let acc_r = select(default_acc_r, max(physical_r, min(physical_r * 2.4, hill_r * 0.14)), is_cpd_giant);

                            if (dist < acc_r) {
                                // Accreted! Record into compact atomic summary and mark particle slot dead
                                atomicAdd(&accretion_summary[j], 1u);
                                p.pos_mass = vec4<f32>(0.0, -5000.0, 0.0, -(1.0 + f32(j)));
                                p.vel_temp = vec4<f32>(0.0, 0.0, 0.0, 0.0);
                                particles[idx] = p;
                                killed = true;
                                break;
                            }

                            // Planetary Hill-Sphere resonance with numerical close-encounter softening
                            let min_eff_sq = select(0.000001, 0.04, is_massive_central);
                            let eff_dist_sq = max(dist_sq, min_eff_sq);
                            let inv_dist3 = 1.0 / (eff_dist_sq * sqrt(eff_dist_sq));
                            let f_grav = uniforms.g_const * m_body_mass * inv_dist3;
                            a_pert = a_pert + to_body * f_grav;
                        }

                        if (!killed) {
                            // Phase 2: Player Gravitational Tractor
                            if (uniforms.tractor_pos_mass.w > 0.0) {
                                let to_trac = uniforms.tractor_pos_mass.xyz - pos;
                                let dist_sq = dot(to_trac, to_trac) + 0.005 * 0.005;
                                let dist = sqrt(dist_sq);
                                let f_trac = uniforms.g_const * uniforms.tractor_pos_mass.w / (dist_sq * dist);
                                a_pert = a_pert + to_trac * f_trac;
                            }

                            // Acceleration limiting to protect against numerical kicks
                            let a_mag = length(a_pert);
                            if (a_mag > max_a) {
                                a_pert = a_pert * (max_a / a_mag);
                            }

                            // Apply acceleration perturbations and carried non-circular drift smoothly
                            vel = vel + a_pert * dt;
                            pos = pos + v_pert * dt + a_pert * (0.5 * dt * dt);
                            pos.y = clamp(pos.y, -h_disk * 2.8, h_disk * 2.8);

                            // Enforce cosmic speed limit (AU/yr)
                            let speed = length(vel);
                            if (speed > max_speed) {
                                vel = vel * (max_speed / speed);
                            }
                        }
                    }
                }

                if (!killed) {
                    // Allow stolen disks and ejected debris to travel freely with escaping stars
                    // far beyond outer_radius; only enforce the inner sublimation floor and a
                    // deep-space retirement ceiling at 12x outer_radius (>= 600 AU).
                    let delta_xz = pos.xz - star.xz;
                    let p_r = length(delta_xz);
                    let p_r_3d = length(pos - star);
                    let unit_dir = select(vec2<f32>(1.0, 0.0), delta_xz / max(p_r, 1e-5), p_r > 1e-5);
                    let deep_space_limit = max(uniforms.outer_radius * 12.0, 600.0);
                    if (p_r > deep_space_limit || p_r_3d > deep_space_limit) {
                        p.pos_mass = vec4<f32>(0.0, -5000.0, 0.0, 0.0);
                        p.vel_temp = vec4<f32>(0.0, 0.0, 0.0, 0.0);
                        particles[idx] = p;
                        killed = true;
                    } else if (p_r_3d < uniforms.inner_radius * 0.85) {
                        let clamped_r = uniforms.inner_radius * 0.95;
                        pos.x = star.x + unit_dir.x * clamped_r;
                        pos.z = star.z + unit_dir.y * clamped_r;
                        let v_rad = dot(vel.xz, unit_dir);
                        if (v_rad < 0.0) {
                            vel.x = vel.x - unit_dir.x * v_rad * 0.85;
                            vel.z = vel.z - unit_dir.y * v_rad * 0.85;
                        }
                    }

                    if (!killed) {
                        // Blackbody temperature calculation using post-integration 3D radius
                        let r_temp = max(length(pos - star), 0.01);
                        let temp = uniforms.ref_temp_1au * pow(r_temp, -0.5);

                        p.pos_mass = vec4<f32>(pos, mass);
                        p.vel_temp = vec4<f32>(vel, temp);
                        particles[idx] = p;

                        if (record_alive) {
                            atomicAdd(&wg_alive_count, 1u);
                        }
                    }
                }
            }
        }
    }

    workgroupBarrier();
    if (lid == 0u && record_alive) {
        let local_alive = atomicLoad(&wg_alive_count);
        if (local_alive > 0u) {
            atomicAdd(&accretion_summary[32], local_alive);
        }
    }
}
