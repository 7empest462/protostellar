//! Systems for calculating and applying gravitational tidal dissipation,
//! orbital circularization, spin-orbit synchronization, and internal viscoelastic heating.

use bevy::math::DVec3;
use bevy::prelude::*;
use std::f64::consts::PI;

use super::dissipation::*;
use super::types::*;
use crate::simulation::components::*;
use crate::simulation::resources::*;
use crate::utils::constants::*;
use crate::utils::math::state_vectors_to_orbital_elements;

struct HostOrbitalContext {
    host_entity: Entity,
    semi_major_axis: f64,
    eccentricity: f64,
    mean_motion: f64,
    host_mass: f64,
    rel_pos: DVec3,
    rel_vel: DVec3,
}

/// Resolves host gravitational context and Keplerian elements for planets or natural satellites.
fn resolve_host_context(
    pos: DVec3,
    vel: DVec3,
    mass: f64,
    opt_sat: Option<&SatelliteOf>,
    star_opt: Option<(Entity, DVec3, DVec3, f64)>,
    parent_opt: Option<(Entity, DVec3, DVec3, f64)>,
) -> Option<HostOrbitalContext> {
    if let Some(sat) = opt_sat {
        let a_vis = sat.semi_major_axis_au.max(1e-5);
        let p_yr = sat.orbital_period_years.max(1e-5);
        let n = (2.0 * PI) / p_yr;
        let (p_ent, p_pos, p_vel, m_parent) = parent_opt.unwrap_or((
            sat.parent,
            pos - DVec3::new(a_vis, 0.0, 0.0),
            DVec3::ZERO,
            1e-5,
        ));
        let m_parent = m_parent.max(1e-10);
        // Recover true physical semi-major axis from Kepler's 3rd Law when visual separation is exaggerated (e.g. The Moon)
        let a_phys = (G_ASTRO * (m_parent + mass) * (p_yr / (2.0 * PI)).powi(2))
            .cbrt()
            .clamp(1e-5, a_vis);
        let rel_pos = pos - p_pos;
        let rel_vel = vel - p_vel;
        let ecc = state_vectors_to_orbital_elements(rel_pos, rel_vel, m_parent, mass)
            .map_or(0.01, |el| el.eccentricity.clamp(0.0, 0.95));
        return Some(HostOrbitalContext {
            host_entity: p_ent,
            semi_major_axis: a_phys,
            eccentricity: ecc,
            mean_motion: n,
            host_mass: m_parent,
            rel_pos,
            rel_vel,
        });
    }

    if let Some((s_ent, s_pos, s_vel, s_mass)) = star_opt {
        // Supermassive or intermediate black holes (> 100 M☉) at galactic centers
        // do not act as local stellar hosts for planetary tidal dissipation.
        if s_mass > 100.0 {
            return None;
        }
        let rel_pos = pos - s_pos;
        let rel_vel = vel - s_vel;
        let elements = state_vectors_to_orbital_elements(rel_pos, rel_vel, s_mass, mass)?;
        if elements.eccentricity >= 1.0 || elements.semi_major_axis <= 1e-4 {
            return None;
        }
        let n = calculate_mean_motion(s_mass, mass, elements.semi_major_axis);
        return Some(HostOrbitalContext {
            host_entity: s_ent,
            semi_major_axis: elements.semi_major_axis,
            eccentricity: elements.eccentricity,
            mean_motion: n,
            host_mass: s_mass,
            rel_pos,
            rel_vel,
        });
    }

    None
}

/// Applies gentle radial velocity damping ($v_{\text{rad}} \to 0$) which strictly conserves
/// specific angular momentum $\vec{h} = \vec{r} \times \vec{v}$ while monotonically draining
/// orbital energy so any eccentric orbit ($0 < e < 1$) circularizes safely toward
/// $a_{\text{eq}} = a(1 - e^2)$ without ever injecting angular momentum or ejecting high-$e$ worlds.
fn apply_orbital_circularization(
    rel_pos: DVec3,
    rel_vel: DVec3,
    vel: &mut SimVelocity,
    tau_circ_yr: f64,
    effective_dt_yr: f64,
    semi_major_axis: f64,
    eccentricity: f64,
) {
    if eccentricity <= 1e-4 || tau_circ_yr <= 1e-3 || semi_major_axis <= 1e-5 {
        return;
    }

    let r = rel_pos.length();
    if r < 1e-5 {
        return;
    }

    let r_hat = rel_pos / r;
    let v_rad = rel_vel.dot(r_hat);

    // Pure radial damping preserves tangential velocity and specific angular momentum h = r x v
    // identically, driving the orbit smoothly toward a_eq = a(1 - e^2) for all eccentricities.
    let damping_factor = (-effective_dt_yr / tau_circ_yr).exp();
    let delta_v_rad = v_rad * (damping_factor - 1.0) * r_hat;
    vel.0 += delta_v_rad;
}

/// Couples viscoelastic tidal dissipation into internal core temperature and surface climate.
/// Includes radiative/volcanic mantle heat rejection so tidally heated worlds (e.g. Io) reach
/// a physical thermal equilibrium rather than climbing unboundedly to 35,000 K.
#[allow(
    clippy::too_many_arguments,
    reason = "Couples tidal power, rotational energy cap, core equilibrium, and surface climate"
)]
fn apply_geothermal_tidal_coupling(
    power_watts: f64,
    flux_w_m2: f64,
    body_mass_solar: f64,
    rad_au: f64,
    current_omega_rad_yr: f64,
    mean_motion_rad_yr: f64,
    dt_yr: f64,
    opt_diff: &mut Option<Mut<'_, InternalDifferentiation>>,
    opt_climate: &mut Option<Mut<'_, PlanetaryClimate>>,
    opt_temp: &mut Option<Mut<'_, Temperature>>,
) {
    if let Some(diff) = opt_diff {
        let m_kg = (body_mass_solar * SOLAR_MASS_KG).max(1e18);
        let r_m = (rad_au * AU_TO_METERS).max(1000.0);
        // Cap single-step rotational tidal energy deposit by available rotational KE 0.5*I*(w-n)^2
        let i_kg_m2 = 0.33 * m_kg * r_m * r_m;
        let dw_si = (current_omega_rad_yr - mean_motion_rad_yr).abs() / YEAR_SECONDS;
        let max_rot_ke_j = 0.5 * i_kg_m2 * dw_si * dw_si;
        // Eccentricity heating is sustained by orbital energy, so cap only when dt is very large
        let raw_energy_j = power_watts * dt_yr * YEAR_SECONDS;
        let capped_energy_j = if dw_si > 1e-12 && max_rot_ke_j > 0.0 {
            raw_energy_j.min(max_rot_ke_j + 1e24 * dt_yr.min(100.0))
        } else {
            raw_energy_j
        };
        let delta_temp_k = (capped_energy_j / (1000.0 * m_kg)).min(1200.0);

        // Mantle/volcanic heat-loss equilibrium: intense tidal flux sustains a hot molten mantle
        // (1,500–5,800 K) without runaway heating to 35,000 K.
        let t_eq_core = (1400.0 + (flux_w_m2.max(0.0).sqrt() * 1400.0)).clamp(1400.0, 5800.0);
        let heated = diff.core_temp_k + delta_temp_k;
        if heated > t_eq_core && diff.core_temp_k < 6500.0 {
            let relax = (1.0 - (-dt_yr * 1e-4).exp()).clamp(0.0, 1.0);
            diff.core_temp_k =
                (diff.core_temp_k + (t_eq_core - diff.core_temp_k) * relax).clamp(200.0, 35000.0);
        } else {
            diff.core_temp_k = heated.clamp(200.0, 35000.0);
        }

        // Tidal heating sustaining molten core and geodynamo magnetic field
        if flux_w_m2 > 0.05 && diff.core_temp_k > 1200.0 && diff.magnetic_field_gauss < 0.05 {
            diff.magnetic_field_gauss =
                0.25 * (body_mass_solar / EARTH_MASS_SOLAR).sqrt().clamp(0.1, 2.0);
        }

        // Subsurface ocean preservation: prevent complete freezing if tidal flux exceeds 20 mW/m^2
        if flux_w_m2 > 0.02 && diff.ocean_ice_thickness_au > 0.0 {
            let min_liquid_au = 1e-6;
            if diff.ocean_ice_thickness_au < min_liquid_au {
                diff.ocean_ice_thickness_au = min_liquid_au;
            }
        }
    }

    if let Some(climate) = opt_climate {
        // Effective surface temperature boost from tidal dissipation flux
        if flux_w_m2 > 0.1 {
            let t_base =
                f64::from(climate.equilibrium_temperature_k + climate.greenhouse_delta_k).max(2.7);
            let t4 = t_base.powi(4) + (flux_w_m2 / STEFAN_BOLTZMANN_SI);
            let new_surf_t = t4.powf(0.25).clamp(20.0, 3000.0);
            climate.surface_temperature_k = new_surf_t as f32;
            if let Some(temp) = opt_temp
                && new_surf_t > temp.0
            {
                temp.0 = new_surf_t;
            }
        }
    }
}

fn compute_tidal_step_dts(
    sim_time: &SimTime,
    config: &SimulationConfig,
    time_warp: &TimeWarp,
    tidal_config: &TidalConfig,
) -> (f64, f64) {
    let dt_yr = if sim_time.current_dt_yr > 0.0 {
        sim_time.current_dt_yr
    } else {
        config.base_dt_yr
    };
    let accel = if sim_time.current_dt_yr > 0.0 && time_warp.multiplier <= 1.0 {
        1.0
    } else if sim_time.current_dt_yr > 0.0 && time_warp.multiplier < 5.0 {
        let t = ((time_warp.multiplier - 1.0) / 4.0).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        1.0 + (tidal_config.time_scale.max(1.0) - 1.0) * smooth
    } else {
        tidal_config.time_scale.max(1.0)
    };
    (dt_yr, dt_yr * accel)
}

fn apply_host_spin_braking_delta(spin: &mut SpinState, d_omega: f64, mass_solar: f64, rad_au: f64) {
    let p_yr = (spin.rotation_period_hours.abs() * (3600.0 / YEAR_SECONDS)).max(1e-8);
    let cur_omega = (2.0 * PI) / p_yr;
    let min_omega = (2.0 * PI) / (50_000.0 * 3600.0 / YEAR_SECONDS);
    let max_omega = (2.0 * PI) / (1.5 * 3600.0 / YEAR_SECONDS);
    let new_omega = (cur_omega + d_omega).clamp(min_omega, max_omega);
    let new_period_hrs = ((2.0 * PI) / new_omega) * (YEAR_SECONDS / 3600.0);
    let tilt = spin.axial_tilt_degrees;
    spin.set_period_and_tilt(new_period_hrs, tilt, mass_solar, rad_au);
}

/// Updates gravitational tidal dynamics, circularization, spin locking, and internal heating.
#[allow(
    clippy::type_complexity,
    clippy::too_many_arguments,
    reason = "Tidal evolution requires orbital, physical, rotational, and thermodynamic state"
)]
pub fn update_tidal_evolution(
    mut commands: Commands,
    time_warp: Res<TimeWarp>,
    sim_time: Res<SimTime>,
    config: Res<SimulationConfig>,
    tidal_config: Res<TidalConfig>,
    kozai_config: Option<Res<crate::simulation::kozai_lidov::KozaiLidovConfig>>,
    star_query: Query<(Entity, &SimPosition, &SimVelocity, &Mass), With<CentralStar>>,
    mut bodies_query: Query<
        (
            Entity,
            &mut SimPosition,
            &mut SimVelocity,
            &Mass,
            &Radius,
            &CelestialBody,
            &Composition,
            &mut SpinState,
            Option<&mut SatelliteOf>,
            Option<&mut InternalDifferentiation>,
            Option<&mut PlanetaryClimate>,
            Option<&mut Temperature>,
            Option<&mut TidalState>,
            Option<&mut VolcanicState>,
            Option<&crate::simulation::kozai_lidov::KozaiLidovState>,
        ),
        Without<CentralStar>,
    >,
    mut living_entities: Local<rustc_hash::FxHashMap<Entity, (DVec3, DVec3, f64, f64, f64, f64)>>,
    mut host_spin_deltas: Local<rustc_hash::FxHashMap<Entity, f64>>,
) {
    if (time_warp.is_paused && !time_warp.step_once)
        || !tidal_config.is_enabled
        || time_warp.is_reversed
        || sim_time.current_dt_yr < 0.0
    {
        return;
    }

    let (dt_yr, effective_dt_yr) =
        compute_tidal_step_dts(&sim_time, &config, &time_warp, &tidal_config);
    let star_opt = star_query
        .iter()
        .next()
        .map(|(e, p, v, m)| (e, p.0, v.0, m.0));

    living_entities.clear();
    host_spin_deltas.clear();
    for (e, pos, vel, mass, rad, body, comp, spin, _, _, _, _, opt_tide, ..) in bodies_query.iter()
    {
        let p_yr = (spin.rotation_period_hours.abs() * (3600.0 / YEAR_SECONDS)).max(1e-8);
        let omega = (2.0 * PI) / p_yr;
        let k2_q = opt_tide.map_or_else(
            || TidalState::new_from_composition_and_type(comp, body.body_type).dissipation_factor(),
            TidalState::dissipation_factor,
        );
        living_entities.insert(e, (pos.0, vel.0, mass.0, rad.0, omega, k2_q));
    }
    for (e, pos, vel, mass) in star_query.iter() {
        living_entities.insert(e, (pos.0, vel.0, mass.0, SOLAR_RADIUS_AU, 0.0, 0.0));
    }

    for (
        entity,
        mut pos,
        mut vel,
        mass,
        rad,
        body,
        comp,
        mut spin,
        mut opt_sat,
        mut opt_diff,
        mut opt_climate,
        mut opt_temp,
        mut opt_tide,
        mut opt_volc,
        opt_kozai,
    ) in bodies_query.iter_mut()
    {
        let (valid_sat, parent_opt, host_tidal_props) = match opt_sat.as_deref_mut() {
            Some(sat) => {
                let parent_ent = sat.parent;
                if let Some(&(p_pos, p_vel, p_mass, p_rad, p_omega, p_k2_q)) =
                    living_entities.get(&parent_ent)
                {
                    (
                        Some(sat),
                        Some((parent_ent, p_pos, p_vel, p_mass)),
                        Some((p_rad, p_omega, p_k2_q)),
                    )
                } else {
                    if let Ok(mut cmd) = commands.get_entity(entity) {
                        cmd.remove::<SatelliteOf>();
                    }
                    (None, None, None)
                }
            }
            None => (None, None, None),
        };

        let step_params = TidalStepParams {
            star_opt,
            tidal_config: &tidal_config,
            kozai_config: kozai_config.as_deref(),
            dt_yr,
            effective_dt_yr,
        };
        step_body_tidal_evolution(
            &mut commands,
            entity,
            &mut pos,
            &mut vel,
            mass.0,
            rad.0,
            body,
            comp,
            &mut spin,
            valid_sat,
            parent_opt,
            host_tidal_props,
            &mut host_spin_deltas,
            &mut opt_diff,
            &mut opt_climate,
            &mut opt_temp,
            &mut opt_tide,
            &mut opt_volc,
            opt_kozai,
            &step_params,
        );
    }

    // Apply opposing tidal spin braking / spin-up to host planets (spin-orbit angular momentum conservation)
    for (host_ent, &d_omega) in &*host_spin_deltas {
        if d_omega.abs() > 1e-12
            && let Ok((_, _, _, mass, rad, _, _, mut spin, ..)) = bodies_query.get_mut(*host_ent)
        {
            apply_host_spin_braking_delta(&mut spin, d_omega, mass.0, rad.0);
        }
    }
}

fn compute_kozai_tidal_boost(
    kozai_config: Option<&crate::simulation::kozai_lidov::KozaiLidovConfig>,
    opt_kozai: Option<&crate::simulation::kozai_lidov::KozaiLidovState>,
    eccentricity: f64,
) -> f64 {
    if kozai_config.is_some_and(|kc| kc.enable_kozai_lidov && kc.enable_tidal_circularization)
        && opt_kozai.is_some_and(|ks| ks.is_in_resonance && !ks.is_gr_suppressed)
        && eccentricity > 0.4
    {
        let one_minus_e2 = (1.0 - eccentricity * eccentricity).max(0.01);
        ((1.0 + 3.75 * eccentricity * eccentricity) / one_minus_e2.powf(7.5)).clamp(1.0, 1e5)
    } else {
        1.0
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Spin synchronization updates SpinState period/tilt and TidalState lock progress"
)]
fn apply_body_spin_sync(
    spin: &mut SpinState,
    tide: &mut TidalState,
    current_omega: f64,
    omega_eq: f64,
    resonance_ratio: f32,
    tau_sync: f64,
    effective_dt_yr: f64,
    mass_solar: f64,
    rad_au: f64,
) {
    let (new_omega, new_tilt, progress) = apply_spin_synchronization_step(
        current_omega,
        omega_eq,
        spin.axial_tilt_degrees,
        tau_sync,
        effective_dt_yr,
    );
    let synced_omega = if (new_omega - omega_eq).abs() <= omega_eq * 1e-4 {
        omega_eq
    } else {
        new_omega
    };
    let new_period_hours = ((2.0 * PI) / synced_omega.max(1e-6)) * (YEAR_SECONDS / 3600.0);
    spin.set_period_and_tilt(new_period_hours, new_tilt, mass_solar, rad_au);
    tide.locking_progress = progress;
    tide.is_tidally_locked = progress >= 0.99;
    tide.resonance_ratio = resonance_ratio;
}

#[allow(
    clippy::too_many_arguments,
    reason = "Applies secular host-raised tidal da/dt and opposing host spin angular momentum change"
)]
fn apply_satellite_host_tidal_migration(
    pos: &mut SimPosition,
    vel: &mut SimVelocity,
    sat: &mut SatelliteOf,
    ctx: &HostOrbitalContext,
    mass_solar: f64,
    host_tidal_props: (f64, f64, f64),
    effective_dt_yr: f64,
    host_spin_deltas: &mut rustc_hash::FxHashMap<Entity, f64>,
) {
    let (r_host_au, host_omega, host_k2_q) = host_tidal_props;
    let a = ctx.semi_major_axis;
    let da_dt = calculate_host_tidal_migration_rate_au_yr(
        host_k2_q,
        mass_solar,
        ctx.host_mass,
        r_host_au,
        a,
        ctx.mean_motion,
        host_omega,
    );
    if da_dt.abs() <= 1e-18 || a <= 1e-6 {
        return;
    }
    let delta_a = (da_dt * effective_dt_yr).clamp(-a * 0.05, a * 0.05);
    let new_a = (a + delta_a).max(r_host_au * 1.02);
    let scale = new_a / a;
    if (scale - 1.0).abs() <= 1e-12 {
        return;
    }

    let host_pos = pos.0 - ctx.rel_pos;
    let host_vel = vel.0 - ctx.rel_vel;
    pos.0 = host_pos + ctx.rel_pos * scale;
    vel.0 = host_vel + ctx.rel_vel * scale.powf(-0.5);
    sat.semi_major_axis_au = new_a;
    let mu = G_ASTRO * (ctx.host_mass + mass_solar.max(0.0));
    sat.orbital_period_years = 2.0 * PI * (new_a.powi(3) / mu.max(1e-18)).sqrt();

    // Conserve spin-orbit angular momentum: Delta L_host = -Delta L_orb
    let e_fac = (1.0 - ctx.eccentricity * ctx.eccentricity).max(0.05).sqrt();
    let delta_l_orb = mass_solar * mu.sqrt() * e_fac * (new_a.sqrt() - a.sqrt());
    let i_host = (0.33 * ctx.host_mass * r_host_au * r_host_au).max(1e-24);
    let d_omega_host = -delta_l_orb / i_host;
    *host_spin_deltas.entry(ctx.host_entity).or_insert(0.0) += d_omega_host;
}

struct BodyTidalRates {
    de_dt: f64,
    tau_circ: f64,
    tau_sync: f64,
    current_omega: f64,
    omega_eq: f64,
    resonance_ratio: f32,
    power_watts: f64,
    flux_w_m2: f64,
}

#[allow(
    clippy::too_many_arguments,
    reason = "Evaluates tidal circularization, spin sync, and Kozai-boosted heating rates"
)]
fn compute_body_tidal_rates(
    ctx: &HostOrbitalContext,
    k2_q: f64,
    mass_solar: f64,
    rad_au: f64,
    spin: &SpinState,
    kozai_config: Option<&crate::simulation::kozai_lidov::KozaiLidovConfig>,
    opt_kozai: Option<&crate::simulation::kozai_lidov::KozaiLidovState>,
) -> BodyTidalRates {
    let (a, e, n) = (ctx.semi_major_axis, ctx.eccentricity, ctx.mean_motion);
    let mut de_dt =
        calculate_circularization_rate(k2_q, ctx.host_mass, mass_solar, rad_au, a, e, n);
    let mut tau_circ =
        calculate_circularization_timescale(k2_q, ctx.host_mass, mass_solar, rad_au, a, n);
    let tau_sync = calculate_sync_timescale(k2_q, ctx.host_mass, mass_solar, rad_au, a, n);

    let period_yr = (spin.rotation_period_hours.abs() * (3600.0 / YEAR_SECONDS)).max(1e-8);
    let current_omega = (2.0 * PI) / period_yr;
    let (omega_eq, resonance_ratio) = calculate_equilibrium_spin_frequency(n, e, e >= 0.15);

    let kozai_boost = compute_kozai_tidal_boost(kozai_config, opt_kozai, e);
    let mut power_watts =
        calculate_tidal_heating_power(k2_q, ctx.host_mass, rad_au, a, e, current_omega, n);
    if kozai_boost > 1.0 {
        power_watts = (power_watts * kozai_boost).min(1e24);
        let circ_boost = kozai_boost.min(1e4);
        de_dt *= circ_boost;
        tau_circ = (tau_circ / circ_boost).max(1.0);
    }
    let flux_w_m2 = calculate_tidal_heat_flux(power_watts, rad_au);
    BodyTidalRates {
        de_dt,
        tau_circ,
        tau_sync,
        current_omega,
        omega_eq,
        resonance_ratio,
        power_watts,
        flux_w_m2,
    }
}

struct TidalStepParams<'a> {
    star_opt: Option<(Entity, DVec3, DVec3, f64)>,
    tidal_config: &'a TidalConfig,
    kozai_config: Option<&'a crate::simulation::kozai_lidov::KozaiLidovConfig>,
    dt_yr: f64,
    effective_dt_yr: f64,
}

/// If the host planet grew via pebble/gas accretion earlier in this frame, adiabatically
/// rescales the satellite's relative velocity BEFORE tidal context evaluation or period
/// writeback so `apply_satellite_host_tidal_migration` never overwrites
/// `sat.orbital_period_years` with `mu_new` before velocity adaptation runs.
fn sync_satellite_for_host_growth(
    pos: &SimPosition,
    vel: &mut SimVelocity,
    mass_solar: f64,
    opt_sat: &mut Option<&mut SatelliteOf>,
    parent_opt: Option<(Entity, DVec3, DVec3, f64)>,
) {
    if let (Some(sat), Some((_, p_pos, p_vel, m_parent))) = (opt_sat.as_deref_mut(), parent_opt) {
        let rel_pos = pos.0 - p_pos;
        let mut rel_vel = vel.0 - p_vel;
        if crate::simulation::physics::adapt_satellite_velocity_for_host_growth(
            sat,
            rel_pos,
            &mut rel_vel,
            m_parent,
            mass_solar,
        ) {
            vel.0 = p_vel + rel_vel;
            let mu = G_ASTRO * (m_parent + mass_solar.max(0.0));
            if mu > 1e-18 && sat.semi_major_axis_au > 1e-6 {
                sat.orbital_period_years = 2.0 * PI * (sat.semi_major_axis_au.powi(3) / mu).sqrt();
            }
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Tidal stepping requires body, context, and thermodynamic components"
)]
fn step_body_tidal_evolution(
    commands: &mut Commands,
    entity: Entity,
    pos: &mut SimPosition,
    vel: &mut SimVelocity,
    mass_solar: f64,
    rad_au: f64,
    body: &CelestialBody,
    comp: &Composition,
    spin: &mut SpinState,
    mut opt_sat: Option<&mut SatelliteOf>,
    parent_opt: Option<(Entity, DVec3, DVec3, f64)>,
    host_tidal_props: Option<(f64, f64, f64)>,
    host_spin_deltas: &mut rustc_hash::FxHashMap<Entity, f64>,
    opt_diff: &mut Option<Mut<'_, InternalDifferentiation>>,
    opt_climate: &mut Option<Mut<'_, PlanetaryClimate>>,
    opt_temp: &mut Option<Mut<'_, Temperature>>,
    opt_tide: &mut Option<Mut<'_, TidalState>>,
    opt_volc: &mut Option<Mut<'_, VolcanicState>>,
    opt_kozai: Option<&crate::simulation::kozai_lidov::KozaiLidovState>,
    step: &TidalStepParams<'_>,
) {
    if body.body_type.is_star_or_remnant()
        || (opt_sat.is_none()
            && opt_tide.is_none()
            && opt_volc.is_none()
            && matches!(
                body.body_type,
                BodyType::Planetesimal
                    | BodyType::Asteroid
                    | BodyType::Comet
                    | BodyType::DustGrain
                    | BodyType::DebrisRing
            ))
    {
        return;
    }

    sync_satellite_for_host_growth(pos, vel, mass_solar, &mut opt_sat, parent_opt);

    let Some(ctx) = resolve_host_context(
        pos.0,
        vel.0,
        mass_solar,
        opt_sat.as_deref(),
        step.star_opt,
        parent_opt,
    ) else {
        return;
    };

    let mut tide = opt_tide
        .as_deref()
        .copied()
        .unwrap_or_else(|| TidalState::new_from_composition_and_type(comp, body.body_type));

    let (a, e, n) = (ctx.semi_major_axis, ctx.eccentricity, ctx.mean_motion);
    let BodyTidalRates {
        de_dt,
        tau_circ,
        tau_sync,
        current_omega,
        omega_eq,
        resonance_ratio,
        power_watts,
        flux_w_m2,
    } = compute_body_tidal_rates(
        &ctx,
        tide.dissipation_factor(),
        mass_solar,
        rad_au,
        spin,
        step.kozai_config,
        opt_kozai,
    );

    if step.tidal_config.enable_spin_synchronization && (opt_sat.is_some() || tau_sync <= 5e7) {
        apply_body_spin_sync(
            spin,
            &mut tide,
            current_omega,
            omega_eq,
            resonance_ratio,
            tau_sync,
            step.effective_dt_yr,
            mass_solar,
            rad_au,
        );
    }

    if step.tidal_config.enable_circularization {
        apply_orbital_circularization(
            ctx.rel_pos,
            ctx.rel_vel,
            vel,
            tau_circ,
            step.effective_dt_yr,
            a,
            e,
        );
        if let (Some(sat), Some(host_props)) = (opt_sat, host_tidal_props) {
            apply_satellite_host_tidal_migration(
                pos,
                vel,
                sat,
                &ctx,
                mass_solar,
                host_props,
                step.effective_dt_yr,
                host_spin_deltas,
            );
        }
    }

    if step.tidal_config.enable_heating && power_watts > 0.0 {
        apply_geothermal_tidal_coupling(
            power_watts,
            flux_w_m2,
            mass_solar,
            rad_au,
            current_omega,
            n,
            step.dt_yr,
            opt_diff,
            opt_climate,
            opt_temp,
        );
    }

    // Apply Volcanic & Cryovolcanic state transitions
    update_body_volcanism(commands, entity, body, comp, flux_w_m2, opt_volc);

    write_tidal_telemetry(
        commands,
        entity,
        ctx.host_entity,
        power_watts,
        flux_w_m2,
        de_dt,
        tau_circ,
        tau_sync,
        tide,
        opt_tide,
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Writes updated tidal telemetry onto existing or newly inserted TidalState component"
)]
fn write_tidal_telemetry(
    commands: &mut Commands,
    entity: Entity,
    host_entity: Entity,
    power_watts: f64,
    flux_w_m2: f64,
    de_dt: f64,
    tau_circ: f64,
    tau_sync: f64,
    mut tide: TidalState,
    opt_tide: &mut Option<Mut<'_, TidalState>>,
) {
    tide.host_entity = Some(host_entity);
    tide.tidal_heating_power_watts = power_watts;
    tide.tidal_heating_flux_w_m2 = flux_w_m2;
    tide.circularization_rate_per_myr = de_dt * 1e6;
    tide.circularization_timescale_yr = tau_circ;
    tide.sync_timescale_yr = tau_sync;

    if let Some(t) = opt_tide {
        **t = tide;
    } else if let Ok(mut entity_cmd) = commands.get_entity(entity) {
        entity_cmd.try_insert(tide);
    }
}

/// Computes volcanic and cryovolcanic activity state based on body composition and tidal heating.
pub fn compute_volcanic_state(
    name: &str,
    comp: &Composition,
    flux_w_m2: f64,
    existing: Option<VolcanicState>,
) -> Option<VolcanicState> {
    let norm = comp.normalized();
    // Vacuum umbrella plumes (Io/Enceladus style) cannot escape once a thick primary gas envelope forms;
    // silicate/metal-rich gas giants express interior heat through deep core-envelope upwelling instead.
    if norm.gas_frac > 0.12 {
        return None;
    }

    // Whole-word match for "Io" (matches "Io" and "Io (Volcanic Moon)", rejects "Dione", "Hyperion", "Orion").
    let trimmed = name.trim();
    let is_io = trimmed.eq_ignore_ascii_case("Io")
        || trimmed
            .get(..2)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("io"))
            && trimmed
                .as_bytes()
                .get(2)
                .is_some_and(|&b| !b.is_ascii_alphanumeric());
    let is_enceladus = crate::utils::math::contains_ascii_case_insensitive(name, "enceladus");
    let is_europa = crate::utils::math::contains_ascii_case_insensitive(name, "europa");

    let is_hyperactive_sulfur =
        is_io || (norm.silicate_frac > 0.45 && norm.ice_frac < 0.10 && flux_w_m2 > 0.4);
    let is_cryo_water = is_enceladus || is_europa || (norm.ice_frac > 0.35 && flux_w_m2 > 0.01);

    if !is_hyperactive_sulfur && !is_cryo_water {
        return None;
    }

    let mut state = if let Some(v) = existing {
        v
    } else if is_io {
        VolcanicState::io()
    } else if is_enceladus {
        VolcanicState::enceladus()
    } else if is_europa {
        VolcanicState::europa()
    } else {
        VolcanicState::default()
    };

    if is_hyperactive_sulfur {
        state.activity_type = VolcanicActivityType::IoSulfurVolcanism;
        state.active_plumes = ((flux_w_m2 / 0.45).round() as u32).clamp(2, 8);
        state.max_plume_height_km = (220.0 + (flux_w_m2 as f32 * 80.0)).clamp(200.0, 520.0);
        state.caldera_temperature_k = (1200.0 + (flux_w_m2 as f32 * 180.0)).clamp(1150.0, 1850.0);
        state.sulfur_fallout_fraction = ((flux_w_m2 as f32 - 0.3) / 2.2).clamp(0.3, 0.95);
        state.eruption_flux_kg_s = flux_w_m2 * 4.8e4;
        state.cryo_ring_feed_rate_kg_s = 0.0;
    } else if is_cryo_water {
        state.activity_type = VolcanicActivityType::CryoWaterIce;
        state.active_plumes = ((flux_w_m2 * 25.0).round() as u32).clamp(1, 6);
        state.max_plume_height_km = (160.0 + (flux_w_m2 as f32 * 1400.0)).clamp(120.0, 550.0);
        state.caldera_temperature_k = (100.0 + (flux_w_m2 as f32 * 450.0)).clamp(95.0, 210.0);
        state.sulfur_fallout_fraction = 0.0;
        state.eruption_flux_kg_s = flux_w_m2 * 3200.0;
        state.cryo_ring_feed_rate_kg_s = state.eruption_flux_kg_s * 0.80;
    }

    Some(state)
}

fn update_body_volcanism(
    commands: &mut Commands,
    entity: Entity,
    body: &CelestialBody,
    comp: &Composition,
    flux_w_m2: f64,
    opt_volc: &mut Option<Mut<'_, VolcanicState>>,
) {
    if let Some(state) =
        compute_volcanic_state(&body.name, comp, flux_w_m2, opt_volc.as_ref().map(|v| **v))
    {
        if let Some(v) = opt_volc {
            **v = state;
        } else if let Ok(mut entity_cmd) = commands.get_entity(entity) {
            entity_cmd.try_insert(state);
        }
    } else if opt_volc.is_some()
        && let Ok(mut entity_cmd) = commands.get_entity(entity)
    {
        entity_cmd.remove::<VolcanicState>();
    }
}

/// Feeds mass from active cryovolcanic plumes into the host planet's ring system,
/// conserving mass by deducting the ejected ice from the host moon's ice budget.
pub fn cryovolcanic_ring_feeding_system(
    time_warp: Res<TimeWarp>,
    sim_time: Res<SimTime>,
    config: Res<SimulationConfig>,
    mut volc_query: Query<(
        &VolcanicState,
        &SatelliteOf,
        Option<&mut Mass>,
        Option<&mut Composition>,
    )>,
    mut ring_query: Query<&mut PlanetaryRingSystem>,
) {
    if time_warp.is_paused && !time_warp.step_once {
        return;
    }

    let dt_yr = if sim_time.current_dt_yr > 0.0 {
        sim_time.current_dt_yr
    } else {
        config.base_dt_yr
    };
    let dt_s = dt_yr * YEAR_SECONDS;

    for (volc, sat, opt_mass, opt_comp) in volc_query.iter_mut() {
        if volc.cryo_ring_feed_rate_kg_s <= 0.0 {
            continue;
        }

        // Earth mass in kg ≈ 5.972e24
        let mass_ejected_kg = volc.cryo_ring_feed_rate_kg_s * dt_s;
        let mut mass_earth = mass_ejected_kg / 5.972e24;

        // Deduct ejected ice from host moon's mass and ice fraction when present
        if let (Some(mut m), Some(mut comp)) = (opt_mass, opt_comp) {
            let moon_m = m.0.max(1e-18);
            let avail_ice_solar = (moon_m * comp.ice_frac.max(0.0)).max(0.0);
            let req_solar = mass_earth * EARTH_MASS_SOLAR;
            let actual_solar = req_solar.min(avail_ice_solar * 0.5);
            if actual_solar <= 0.0 {
                continue;
            }
            let new_m = (moon_m - actual_solar).max(1e-18);
            let rem_ice = (avail_ice_solar - actual_solar).max(0.0);
            comp.metal_frac = (moon_m * comp.metal_frac) / new_m;
            comp.silicate_frac = (moon_m * comp.silicate_frac) / new_m;
            comp.ice_frac = rem_ice / new_m;
            comp.organics_frac = (moon_m * comp.organics_frac) / new_m;
            comp.gas_frac = (moon_m * comp.gas_frac) / new_m;
            *comp = comp.normalized();
            m.0 = new_m;
            mass_earth = actual_solar / EARTH_MASS_SOLAR;
        }

        if let Ok(mut rings) = ring_query.get_mut(sat.parent) {
            let prev_mass = rings.ring_mass_earth.max(1e-18);
            let new_mass = prev_mass + mass_earth;
            rings.ring_mass_earth = new_mass;
            // Ejected micron-sized ice grains replenish optical depth
            rings.optical_depth =
                (rings.optical_depth + (mass_earth * 5.0e5) as f32).clamp(0.01, 2.5);
            // Cryovolcanism delivers fresh water ice (>99%), mass-weighted continuously by dt_yr
            let weight = (mass_earth / new_mass).clamp(0.0, 1.0) as f32;
            let blend = weight.max((0.0005 * dt_yr.clamp(0.0, 20.0)) as f32);
            rings.ice_fraction =
                (rings.ice_fraction * (1.0 - blend) + 0.995 * blend).clamp(0.0, 1.0);
            rings.silicate_fraction = (1.0 - rings.ice_fraction).clamp(0.0, 1.0);
        }
    }
}
