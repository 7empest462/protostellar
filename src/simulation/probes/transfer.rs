//! Analytical Hohmann transfer solver, N-body ballistic probe integration,
//! gravity-assist flyby detection, and sphere-of-influence (`R_SOI`) orbital capture.

use bevy::math::DVec3;
use bevy::prelude::{Entity, Query, Res, Transform, Vec3, Without};

use crate::simulation::components::celestial::SpinState;
use crate::simulation::components::{BiosphereState, Composition, PlanetaryClimate, SimPosition};
use crate::utils::constants::{AU_PER_YR_TO_KM_PER_S, EARTH_MASS_SOLAR, G_ASTRO};

use super::navigation::NavigationTargetData;
use super::{FlightComputer, ProbeStatus, ProbeType, SpaceProbe};

/// Gravity-source snapshot used during sub-stepped N-body ballistic integration.
#[derive(Debug, Clone)]
pub struct BallisticGravitySource {
    pub entity: Entity,
    pub name: String,
    pub pos: DVec3,
    pub vel: DVec3,
    pub mass_solar: f64,
    pub radius_au: f64,
    pub is_star: bool,
    pub soi_au: f64,
}

/// Analytical two-body Hohmann transfer solution between two heliocentric radii.
#[derive(Debug, Clone, Copy)]
pub struct HohmannTransferSolution {
    pub transfer_semi_major_axis_au: f64,
    pub departure_delta_v_au_yr: f64,
    pub arrival_delta_v_au_yr: f64,
    pub total_delta_v_au_yr: f64,
    pub departure_delta_v_kms: f64,
    pub arrival_delta_v_kms: f64,
    pub total_delta_v_kms: f64,
    pub transfer_time_yr: f64,
    pub departure_vel_au_yr: DVec3,
}

/// Collects massive stars and planets into a lightweight snapshot for N-body ballistic integration.
pub fn collect_ballistic_gravity_sources(
    targets: &Query<NavigationTargetData, Without<SpaceProbe>>,
    (star_pos, _star_vel, star_mass): (DVec3, DVec3, f64),
) -> Vec<BallisticGravitySource> {
    let mut sources = Vec::new();
    for (ent, pos, vel, opt_m, opt_r, body, ..) in targets.iter() {
        let m = opt_m.map_or(0.0, |mass| mass.0);
        if m <= 0.0 {
            continue;
        }
        let is_star = body.body_type.is_star_or_remnant();
        let r_orb = (pos.0 - star_pos).length().max(0.05);
        let soi_au = if is_star {
            1e6
        } else {
            compute_sphere_of_influence_au(m, r_orb, star_mass)
        };
        sources.push(BallisticGravitySource {
            entity: ent,
            name: body.name.clone(),
            pos: pos.0,
            vel: vel.0,
            mass_solar: m,
            radius_au: opt_r.map_or(1e-5, |r| r.0),
            is_star,
            soi_au,
        });
    }
    sources
}

/// Computes the Laplace Sphere of Influence radius $R_{\text{SOI}} = a (m / M_\star)^{2/5}$ in AU.
pub fn compute_sphere_of_influence_au(
    body_mass_solar: f64,
    orbital_radius_au: f64,
    star_mass_solar: f64,
) -> f64 {
    if body_mass_solar <= 0.0 || star_mass_solar <= 0.0 || orbital_radius_au <= 0.0 {
        return 1e-4;
    }
    let ratio = (body_mass_solar / star_mass_solar).max(1e-12);
    let r_soi = orbital_radius_au * ratio.powf(0.4);
    r_soi.clamp(1e-4, orbital_radius_au * 0.45)
}

/// Computes an analytical Hohmann transfer ellipse and departure velocity vector
/// from `origin_pos` / `origin_vel` toward `target_pos` around a primary star.
#[allow(
    clippy::too_many_arguments,
    reason = "Hohmann transfer solver requires origin, target, and primary star kinematics"
)]
pub fn compute_hohmann_transfer(
    origin_pos: DVec3,
    origin_vel: DVec3,
    target_pos: DVec3,
    _target_vel: DVec3,
    star_pos: DVec3,
    star_vel: DVec3,
    star_mass_solar: f64,
) -> HohmannTransferSolution {
    let mu = G_ASTRO * star_mass_solar.max(0.08);
    let r1_vec = origin_pos - star_pos;
    let r2_vec = target_pos - star_pos;
    let r1 = r1_vec.length().max(0.02);
    let r2 = r2_vec.length().max(0.02);

    let a_t = f64::midpoint(r1, r2);
    let v_c1 = (mu / r1).sqrt();
    let v_c2 = (mu / r2).sqrt();
    let v_t1 = (mu * (2.0 / r1 - 1.0 / a_t)).max(0.0).sqrt();
    let v_t2 = (mu * (2.0 / r2 - 1.0 / a_t)).max(0.0).sqrt();

    let dv1 = (v_t1 - v_c1).abs();
    let dv2 = (v_c2 - v_t2).abs();
    let total_dv = dv1 + dv2;
    let transfer_time_yr = std::f64::consts::PI * (a_t.powi(3) / mu).sqrt();

    // Local orbital prograde tangent at origin
    let rel_v1 = origin_vel - star_vel;
    let r1_hat = r1_vec / r1;
    let mut h_vec = r1_vec.cross(rel_v1);
    if h_vec.length_squared() < 1e-12 {
        h_vec = DVec3::Y;
    }
    let tangent = h_vec.cross(r1_hat).normalize_or(DVec3::Z);

    // Base Hohmann injection velocity (prograde for outward, retrograde for inward)
    let signed_dv1 = v_t1 - v_c1;
    let mut dep_rel_vel = if rel_v1.length_squared() > 1e-8 {
        rel_v1 + tangent * signed_dv1
    } else {
        tangent * v_t1
    };

    // Subtle out-of-plane component if target has significant inclination
    let target_y_offset = r2_vec.y - r1_vec.y;
    if target_y_offset.abs() > 1e-3 && transfer_time_yr > 1e-4 {
        let vy_bias = (target_y_offset / transfer_time_yr).clamp(-0.5 * v_t1, 0.5 * v_t1);
        dep_rel_vel.y += vy_bias * 0.5;
    }

    HohmannTransferSolution {
        transfer_semi_major_axis_au: a_t,
        departure_delta_v_au_yr: dv1,
        arrival_delta_v_au_yr: dv2,
        total_delta_v_au_yr: total_dv,
        departure_delta_v_kms: dv1 * AU_PER_YR_TO_KM_PER_S,
        arrival_delta_v_kms: dv2 * AU_PER_YR_TO_KM_PER_S,
        total_delta_v_kms: total_dv * AU_PER_YR_TO_KM_PER_S,
        transfer_time_yr,
        departure_vel_au_yr: star_vel + dep_rel_vel,
    }
}

/// Computes gravitational acceleration at `pos` from all massive `sources` at time offset `t_offset`.
fn compute_nbody_accel(pos: DVec3, sources: &[BallisticGravitySource], t_offset: f64) -> DVec3 {
    let mut acc = DVec3::ZERO;
    for src in sources {
        if src.mass_solar <= 0.0 {
            continue;
        }
        let src_pos = src.pos + src.vel * t_offset;
        let diff = src_pos - pos;
        let r2 = diff.length_squared();
        let soft = src.radius_au.max(1e-5);
        let soft2 = soft * soft;
        let inv_r3 = 1.0 / (r2 + soft2).powf(1.5);
        acc += diff * (G_ASTRO * src.mass_solar * inv_r3);
    }
    acc
}

/// Integrates a ballistic probe forward by `dt` years through the N-body gravitational field
/// using symplectic Velocity Verlet sub-stepping, tracking gravity-assist flybys and
/// applying bounded mid-course corrections (MCC) until `R_SOI` capture.
///
/// Returns `true` when the probe enters the target's capture zone and completes orbital insertion.
#[allow(
    clippy::too_many_arguments,
    reason = "Ballistic N-body probe step requires kinematics, target state, gravity field, and probe telemetry"
)]
pub fn step_ballistic_probe_nbody(
    probe_pos: &mut DVec3,
    probe_vel: &mut DVec3,
    probe: &mut SpaceProbe,
    computer: &mut FlightComputer,
    target_pos: DVec3,
    target_vel: DVec3,
    target_mass_solar: f64,
    target_vis_rad: f64,
    (star_pos, star_vel, star_mass): (DVec3, DVec3, f64),
    sources: &[BallisticGravitySource],
    dt: f64,
) -> bool {
    if dt <= 0.0 {
        return false;
    }

    let target_r_orb = (target_pos - star_pos).length().max(0.05);
    let target_soi = compute_sphere_of_influence_au(target_mass_solar, target_r_orb, star_mass);
    let capture_radius = (target_vis_rad * 2.8).max(target_soi.min(0.18));

    let mu_star = G_ASTRO * star_mass.max(0.08);
    let r_helio_before = (*probe_pos - star_pos).length().max(1e-4);
    let v_helio_before = (*probe_vel - star_vel).length();
    let e_helio_before = 0.5 * v_helio_before * v_helio_before - mu_star / r_helio_before;

    // Sub-stepped Velocity Verlet so close planetary flybys and cislunar gravity wells resolve accurately
    let init_dist = (target_pos - *probe_pos).length();
    let max_sub_dt = if init_dist < 0.05 { 0.00015 } else { 0.0015 };
    let n_steps = ((dt / max_sub_dt).ceil() as usize).clamp(1, 128);
    let sub_dt = dt / (n_steps as f64);

    let mut assist_candidate: Option<(String, f64)> = None;
    let mut acc = compute_nbody_accel(*probe_pos, sources, 0.0);

    for step_idx in 0..n_steps {
        let prev_pos = *probe_pos;
        let t_next = ((step_idx + 1) as f64) * sub_dt;
        *probe_pos += *probe_vel * sub_dt + acc * (0.5 * sub_dt * sub_dt);
        let acc_next = compute_nbody_accel(*probe_pos, sources, t_next);
        *probe_vel += (acc + acc_next) * (0.5 * sub_dt);
        acc = acc_next;

        // Check for close gravity-assist flybys of intermediate planets/giants
        for src in sources {
            if src.is_star || src.entity == computer.target_entity {
                continue;
            }
            if src.mass_solar < EARTH_MASS_SOLAR * 0.5 {
                continue;
            }
            let src_p = src.pos + src.vel * t_next;
            // Ignore the probe's own launch origin during initial departure
            if (src_p - computer.launch_pos).length() < 0.06 {
                continue;
            }
            let d = (*probe_pos - src_p).length();
            let assist_zone = (src.soi_au * 2.2).max(0.04);
            if d < assist_zone {
                let closer = assist_candidate
                    .as_ref()
                    .is_none_or(|(_, best_d)| d < *best_d);
                if closer {
                    assist_candidate = Some((src.name.clone(), d));
                }
            }
        }

        // Swept segment-to-point check for target R_SOI capture so substeps never tunnel past small SOIs
        let t_pos_now = target_pos + target_vel * (t_next - dt);
        let seg = *probe_pos - prev_pos;
        let seg_len2 = seg.length_squared();
        let proj = if seg_len2 > 1e-16 {
            ((t_pos_now - prev_pos).dot(seg) / seg_len2).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let closest_pt = prev_pos + seg * proj;
        if (closest_pt - t_pos_now).length() <= capture_radius {
            *probe_pos = closest_pt;
            let arrival_dv_kms = (*probe_vel - target_vel).length() * AU_PER_YR_TO_KM_PER_S;
            probe.latest_assay = format!(
                "R_SOI capture burn complete at {} (arrival Δv {:.2} km/s, {} gravity assist(s))",
                computer.target_name, arrival_dv_kms, probe.gravity_assist_count
            );
            return true;
        }
    }

    // Record gravity-assist heliocentric energy/speed boost when swinging past an intermediate giant.
    // Specific orbital energy E = v²/2 - μ/r is invariant under solar gravity alone, so ΔE
    // isolates pure planetary gravity-assist work cleanly.
    if let Some((assist_name, min_d_au)) = assist_candidate {
        let r_helio_after = (*probe_pos - star_pos).length().max(1e-4);
        let v_helio_after = (*probe_vel - star_vel).length();
        let e_helio_after = 0.5 * v_helio_after * v_helio_after - mu_star / r_helio_after;
        let delta_e = e_helio_after - e_helio_before;
        let dv_assist_kms = (delta_e / v_helio_after.max(0.5)) * AU_PER_YR_TO_KM_PER_S;
        if dv_assist_kms.abs() > 0.02 {
            let is_new_body = probe.last_assist_body.as_deref() != Some(assist_name.as_str());
            if is_new_body {
                probe.gravity_assist_count += 1;
                probe.last_assist_body = Some(assist_name.clone());
            }
            probe.gravity_assist_dv_kms += dv_assist_kms;
            probe.latest_assay = format!(
                "Gravity-assist flyby at {} (periapsis {:.3} AU, Δv_assist {:+.2} km/s, cumulative {:+.2} km/s)",
                assist_name, min_d_au, dv_assist_kms, probe.gravity_assist_dv_kms
            );
        }
    }

    // Bounded Mid-Course Correction (MCC) trim during terminal approach so out-of-phase
    // launches converge cleanly without disturbing the initial Hohmann coast ellipse
    apply_ballistic_mcc_trim(
        *probe_pos,
        probe_vel,
        probe,
        target_pos,
        target_vel,
        star_pos,
        target_r_orb,
        capture_radius,
        dt,
    );

    let final_dist = (target_pos - *probe_pos).length();
    if final_dist <= capture_radius {
        let arrival_dv_kms = (*probe_vel - target_vel).length() * AU_PER_YR_TO_KM_PER_S;
        probe.latest_assay = format!(
            "R_SOI capture burn complete at {} (arrival Δv {:.2} km/s, {} gravity assist(s))",
            computer.target_name, arrival_dv_kms, probe.gravity_assist_count
        );
        return true;
    }

    false
}

/// Applies a small fuel-budgeted mid-course correction impulse during terminal approach
/// without overriding the initial ballistic Hohmann coast ellipse.
#[allow(
    clippy::too_many_arguments,
    reason = "Terminal MCC guidance requires probe, target, star, and capture geometry"
)]
fn apply_ballistic_mcc_trim(
    probe_pos: DVec3,
    probe_vel: &mut DVec3,
    probe: &mut SpaceProbe,
    target_pos: DVec3,
    target_vel: DVec3,
    star_pos: DVec3,
    target_r_orb: f64,
    capture_radius: f64,
    dt: f64,
) {
    if probe.mcc_delta_v_remaining_kms <= 0.0 || dt <= 0.0 {
        return;
    }
    let to_target = target_pos - probe_pos;
    let dist = to_target.length();
    if dist <= capture_radius || dist < 1e-6 {
        return;
    }

    // Preserve pure Hohmann coast until the probe enters terminal proximity of the target
    let _ = star_pos;
    if dist > (target_r_orb * 0.35).max(0.45) {
        return;
    }

    // Proportional Navigation (zero-effort-miss) terminal trim:
    // cancel cross-track relative velocity perpendicular to line-of-sight and maintain gentle closing speed.
    let los_dir = to_target / dist;
    let rel_vel = *probe_vel - target_vel;
    let v_closing = rel_vel.dot(los_dir);
    let (min_close, max_close) = if dist < 0.05 {
        (
            (dist * 6.0).clamp(0.05, 0.35),
            (dist * 18.0).clamp(0.20, 1.2),
        )
    } else {
        (0.35, 2.2)
    };
    let desired_closing =
        v_closing.clamp(min_close, max_close) + probe.manual_speed_boost.clamp(0.0, 20.0);
    let desired_rel_vel = los_dir * desired_closing;
    let dv_needed = desired_rel_vel - rel_vel;
    let dv_needed_mag = dv_needed.length();
    if dv_needed_mag < 1e-6 {
        return;
    }

    let budget_au_yr = probe.mcc_delta_v_remaining_kms / AU_PER_YR_TO_KM_PER_S;
    let max_step_dv = (4.5 * dt).min(budget_au_yr).min(dv_needed_mag);
    if max_step_dv > 0.0 {
        *probe_vel += (dv_needed / dv_needed_mag) * max_step_dv;
        probe.mcc_delta_v_remaining_kms =
            (probe.mcc_delta_v_remaining_kms - max_step_dv * AU_PER_YR_TO_KM_PER_S).max(0.0);
    }
}

/// Pins landed and descending rovers directly onto the host body's post-adaptive rendered
/// surface sphere so they never float above a close-up shrunken planet or moon.
#[allow(
    clippy::type_complexity,
    reason = "Disjoint probe and target transform queries for post-adaptive surface contact"
)]
pub fn snap_landed_probes_to_adaptive_surface(
    mut probes: Query<(
        &mut SimPosition,
        &mut Transform,
        &SpaceProbe,
        &FlightComputer,
    )>,
    targets: Query<(&SimPosition, &Transform, Option<&SpinState>), Without<SpaceProbe>>,
    sim_time: Option<Res<crate::simulation::resources::SimTime>>,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
) {
    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let elapsed_years = sim_time.as_deref().map_or(0.0, |st| st.elapsed_years);

    for (mut probe_pos, mut probe_tf, probe, comp) in probes.iter_mut() {
        if probe.status != ProbeStatus::Landed {
            continue;
        }
        let Ok((target_pos, target_tf, opt_spin)) = targets.get(comp.target_entity) else {
            continue;
        };
        let host_vis_r = f64::from(target_tf.scale.x);
        if !host_vis_r.is_finite() || host_vis_r <= 1e-10 {
            continue;
        }
        let (spin_dir, spin_angle) =
            super::navigation::compute_planet_spin_frame(opt_spin, elapsed_years);
        let unspun = probe.landed_unspun_pos.unwrap_or(DVec3::Y);
        let rotated_dir = (bevy::math::DQuat::from_axis_angle(spin_dir, spin_angle) * unspun)
            .normalize_or(DVec3::Y);

        let rover_scale = (host_vis_r as f32 * 0.0006).clamp(1e-9, 0.00004);
        let alt_factor = 1.0 + f64::from(probe.landing_altitude_frac.max(0.0)) + 0.0005;
        probe_pos.0 = target_pos.0 + rotated_dir * (host_vis_r * alt_factor);
        probe_tf.translation = origin.to_render(probe_pos.0);
        probe_tf.scale = Vec3::splat(rover_scale);
    }
}

/// Synthesizes remote spectrometry or regolith core-drilling assays for Orbiters and Rovers.
pub fn synthesize_probe_assay(
    probe_type: ProbeType,
    sample_index: u32,
    opt_comp: Option<&Composition>,
    opt_climate: Option<&PlanetaryClimate>,
    opt_bio: Option<&BiosphereState>,
) -> String {
    if let Some(bio) = opt_bio
        && bio.biomass_coverage_frac > 0.05
    {
        let pigment_str = bio.flora_pigment.label();
        return match probe_type {
            ProbeType::Rover => format!(
                "Core #{sample_index}: Organic microfossils & {pigment_str} biosignatures confirmed (O2: {:.1}%)",
                bio.oxygen_fraction * 100.0
            ),
            ProbeType::Orbiter => format!(
                "Pass #{sample_index}: Red-edge reflectance & O2/CH4 disequilibrium ({pigment_str})"
            ),
            ProbeType::ColonyArk | ProbeType::InterstellarArk => format!(
                "Colony established: thriving {pigment_str} biosphere integrated (O2: {:.1}%)",
                bio.oxygen_fraction * 100.0
            ),
            ProbeType::TerraformerShip => {
                format!("Orbital climate engineering nominal: stabilizing {pigment_str} biosphere")
            }
        };
    }

    if let Some(bio) = opt_bio
        && (bio.hydrothermal_biomass >= 0.05 || bio.subsurface_ocean_habitability >= 0.35)
    {
        return match probe_type {
            ProbeType::Rover => format!(
                "Core #{sample_index}: Cryovolcanic ice-plume biosignatures! Hydrothermal H2/CH4 & complex organics from subsurface ocean (Vent Biomass: {:.0}%)",
                bio.hydrothermal_biomass * 100.0
            ),
            ProbeType::Orbiter => format!(
                "Pass #{sample_index}: Subsurface ocean plume spectroscopy! Molecular H2, silica nanoparticles & hydrothermal biosignatures (Habitability: {:.0}%)",
                bio.subsurface_ocean_habitability * 100.0
            ),
            ProbeType::ColonyArk | ProbeType::InterstellarArk => format!(
                "Ice-crust domed colony established above liquid hydrothermal ocean (Habitability: {:.0}%)",
                bio.subsurface_ocean_habitability * 100.0
            ),
            ProbeType::TerraformerShip => format!(
                "Orbital solar mirrors warming icy crust above subsurface ocean (Habitability: {:.0}%)",
                bio.subsurface_ocean_habitability * 100.0
            ),
        };
    }

    let temp_k = opt_climate.map_or(280.0, |c| c.surface_temperature_k);
    let comp = opt_comp.copied().unwrap_or_else(Composition::rocky);
    match probe_type {
        ProbeType::Rover => {
            if comp.ice_frac > 0.20 || temp_k < 245.0 {
                format!(
                    "Core #{sample_index}: Cryogenic H2O/CO2 clathrate ice & hydrated phyllosilicates ({temp_k:.0} K)"
                )
            } else if comp.metal_frac > 0.35 {
                format!(
                    "Core #{sample_index}: High-density Fe-Ni metallic regolith & olivine basalts ({temp_k:.0} K)"
                )
            } else {
                format!(
                    "Core #{sample_index}: Basaltic silicate crust & ancient evaporite sulfates ({temp_k:.0} K)"
                )
            }
        }
        ProbeType::Orbiter => {
            if comp.gas_frac > 0.30 {
                format!(
                    "Pass #{sample_index}: Deep H2/He convective bands & ammonia-ice cloud decks ({temp_k:.0} K)"
                )
            } else {
                format!(
                    "Pass #{sample_index}: Gravimetric crustal mapping & IR thermal emission survey ({temp_k:.0} K)"
                )
            }
        }
        ProbeType::ColonyArk | ProbeType::InterstellarArk => {
            format!("Colony Ark habitat modules deployed & pressurized ({temp_k:.0} K)")
        }
        ProbeType::TerraformerShip => {
            format!(
                "Terraformer Vanguard on station: atmospheric processors & orbital mirrors active ({temp_k:.0} K)"
            )
        }
    }
}
