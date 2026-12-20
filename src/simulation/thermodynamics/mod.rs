//! Thermodynamics, Hayashi Track Protostellar Evolution, Core Dynamos, Planetary Climate, Biosphere Genesis, and Far-Future Stellar Metamorphosis.

pub mod carbon_cycle;
mod climate;
pub mod stellar_evolution;
pub mod stellar_lifecycle;
pub use carbon_cycle::*;
pub use climate::*;
pub use stellar_lifecycle::*;

use bevy::math::DVec3;
use bevy::prelude::*;

use crate::rendering::effects::megastructures::DysonSwarm;
use crate::simulation::components::*;
use crate::simulation::resources::*;
use crate::utils::constants::*;

/// Event triggered when the central protostar's core reaches 10,000,000 K and ignites hydrogen fusion.
#[derive(Message, Debug, Clone)]
pub struct StarIgnitionEvent {
    pub star_entity: Entity,
    pub star_mass: f64,
    pub luminosity_l_sun: f64,
    pub surface_temp_kelvin: f64,
}

#[derive(Clone, Copy)]
struct StarThermoInfo {
    entity: Entity,
    pos: DVec3,
    lum: f64,
    temp: f64,
    radius: f64,
    shockwave_radius: f64,
    _is_central: bool,
}

fn attach_remnant_transition_components(
    commands: &mut Commands,
    entity: Entity,
    new_type: BodyType,
    mass_solar: f64,
) {
    match new_type {
        BodyType::BlackHole => {
            attach_black_hole_remnant_components(commands, entity, mass_solar);
        }
        BodyType::Pulsar => {
            if let Ok(mut cmd) = commands.get_entity(entity) {
                cmd.try_insert((
                    crate::simulation::neutron_stars::PulsarGlitchState::default(),
                    RelativisticJetState::pulsar(0.033),
                    ElectromagneticFieldState {
                        magnetic_field_gauss: 1.0e12,
                        rotation_period_sec: 0.033,
                        magnetic_inclination_rad: 0.35,
                        jet_length_au: 0.45,
                        synchrotron_intensity: 1.8,
                    },
                ));
            }
        }
        BodyType::Magnetar => {
            if let Ok(mut cmd) = commands.get_entity(entity) {
                cmd.try_insert((
                    crate::simulation::neutron_stars::MagnetarCrustStress::default(),
                    ElectromagneticFieldState {
                        magnetic_field_gauss: 1.0e15,
                        rotation_period_sec: 5.0,
                        magnetic_inclination_rad: 0.40,
                        jet_length_au: 0.35,
                        synchrotron_intensity: 2.5,
                    },
                ));
            }
        }
        _ => {}
    }
}

#[allow(
    clippy::type_complexity,
    clippy::too_many_arguments,
    reason = "Star thermodynamics iteration passes query sets and event writers"
)]
fn process_stars_thermodynamics(
    star_query: &mut Query<
        (
            Entity,
            &mut Mass,
            &mut Radius,
            &mut Temperature,
            &mut Luminosity,
            &mut IgnitionState,
            &mut CelestialBody,
            Option<&SimPosition>,
            Option<&mut StellarEvolutionState>,
            Option<&mut ElectromagneticFieldState>,
            Option<&DysonSwarm>,
            Has<CentralStar>,
        ),
        (With<IgnitionState>, With<CelestialBody>),
    >,
    dt_yr: f64,
    elapsed_years: f64,
    is_gmc: bool,
    commands: &mut Commands,
    config: &mut SimulationConfig,
    ignition_events: &mut MessageWriter<StarIgnitionEvent>,
    supernova_events: &mut MessageWriter<SupernovaEvent>,
) -> smallvec::SmallVec<[StarThermoInfo; 4]> {
    let mut stars_info = smallvec::SmallVec::new();
    for (
        entity,
        mut mass,
        mut radius,
        mut temp,
        mut lum,
        mut ignition,
        mut body,
        opt_star_pos,
        mut opt_evo,
        opt_em,
        opt_swarm,
        is_central_star,
    ) in star_query.iter_mut()
    {
        let star_pos = opt_star_pos.map_or(DVec3::ZERO, |p| p.0);
        let is_active_supernova = opt_evo
            .as_ref()
            .is_some_and(|e| e.phase == StellarEvolutionPhase::SupernovaExplosion);

        // Quasi-Stars (JWST Little Red Dot) and Black Holes are exotic supermassive objects
        // governed by super-Eddington accretion physics and envelope mechanics in `accretion.rs`.
        // They must NOT undergo standard main-sequence contraction, hydrogen exhaustion, or radius clamping to 0.20 AU!
        if (body.body_type == BodyType::QuasiStar || body.body_type == BodyType::BlackHole)
            && !is_active_supernova
        {
            let mut effective_lum = lum.0;
            if let Some(swarm) = opt_swarm {
                effective_lum *= 1.0 - (f64::from(swarm.completion_fraction) * 0.9);
            }
            stars_info.push(StarThermoInfo {
                entity,
                pos: star_pos,
                lum: effective_lum,
                temp: temp.0,
                radius: radius.0,
                shockwave_radius: ignition.shockwave_radius,
                _is_central: is_central_star,
            });
            continue;
        }

        let prev_type = body.body_type;

        step_protostar_ignition_and_limits(
            entity,
            &mut mass,
            &mut radius,
            &mut temp,
            &mut lum,
            &mut ignition,
            &mut body,
            &mut opt_evo,
            opt_em,
            config,
            dt_yr,
            elapsed_years,
            commands,
            ignition_events,
            supernova_events,
            is_gmc,
        );

        if let Some(ref mut evo) = opt_evo {
            step_stellar_evolution_cycle(
                entity,
                &mut mass,
                &mut radius,
                &mut temp,
                &mut lum,
                &mut body,
                &mut ignition,
                evo,
                dt_yr,
                supernova_events,
                is_gmc,
            );
        }

        if prev_type != body.body_type {
            attach_remnant_transition_components(commands, entity, body.body_type, mass.0);
        }

        let mut effective_lum = lum.0;
        if let Some(swarm) = opt_swarm {
            effective_lum *= 1.0 - (f64::from(swarm.completion_fraction) * 0.9);
        }
        stars_info.push(StarThermoInfo {
            entity,
            pos: star_pos,
            lum: effective_lum,
            temp: temp.0,
            radius: radius.0,
            shockwave_radius: ignition.shockwave_radius,
            _is_central: is_central_star,
        });
    }
    stars_info
}

/// Updates stellar thermodynamics, core heating, planetary dynamos, greenhouse atmospheres, biospheres, and stellar evolution.
#[allow(clippy::type_complexity, reason = "bevy ECS query is complex")]
pub fn update_thermodynamics(
    mut commands: Commands,
    time_warp: Res<TimeWarp>,
    sim_time: Res<SimTime>,
    mut config: ResMut<SimulationConfig>,
    scenario_state: Option<Res<crate::simulation::scenarios::ActiveScenarioState>>,
    reload_gen: Option<Res<crate::simulation::scenarios::ScenarioReloadGeneration>>,
    mut last_reload_gen: Local<u64>,
    mut ignition_events: MessageWriter<StarIgnitionEvent>,
    mut engulfment_events: MessageWriter<PlanetaryEngulfmentEvent>,
    mut supernova_events: MessageWriter<SupernovaEvent>,
    mut prev_steam_cache: Local<rustc_hash::FxHashMap<Entity, (f32, f32)>>,
    mut star_query: Query<
        (
            Entity,
            &mut Mass,
            &mut Radius,
            &mut Temperature,
            &mut Luminosity,
            &mut IgnitionState,
            &mut CelestialBody,
            Option<&SimPosition>,
            Option<&mut StellarEvolutionState>,
            Option<&mut ElectromagneticFieldState>,
            Option<&DysonSwarm>,
            Has<CentralStar>,
        ),
        (With<IgnitionState>, With<CelestialBody>),
    >,
    mut bodies_query: Query<
        (
            Entity,
            &mut Mass,
            Option<&mut Radius>,
            &SimPosition,
            &mut SimVelocity,
            &mut Temperature,
            &mut Composition,
            &CelestialBody,
            Option<&mut InternalDifferentiation>,
            Option<&SpinState>,
            (
                Option<&mut VolatileInventory>,
                Option<&mut PlanetaryClimate>,
                Option<&mut BiosphereState>,
            ),
            Option<&SatelliteOf>,
            Has<crate::simulation::terraforming::TerraformingAtmosphere>,
            Option<&crate::simulation::atmosphere_escape::types::AtmosphericEscapeState>,
        ),
        (
            Without<CentralStar>,
            Without<IgnitionState>,
            Without<crate::simulation::probes::SpaceProbe>,
        ),
    >,
    directives_query: Query<&crate::simulation::biology::PlanetaryExpansionDirective>,
    dyson_beams_query: Query<
        (
            &crate::rendering::effects::DysonSwarm,
            &crate::simulation::economy::DysonPowerBeam,
        ),
        With<CentralStar>,
    >,
) {
    if ((!config.enable_thermodynamics || time_warp.is_paused) && !time_warp.step_once)
        || time_warp.is_reversed
        || sim_time.current_dt_yr < 0.0
    {
        return;
    }

    let dt_yr = if sim_time.current_dt_yr > 0.0 {
        sim_time.current_dt_yr
    } else {
        config.base_dt_yr * time_warp.multiplier.max(TimeWarp::MIN_SPEED)
    };
    let is_gmc = scenario_state.is_some_and(|s| {
        s.current_preset == crate::simulation::scenarios::ScenarioPreset::MolecularCloudCluster
    });

    // 1. Process Protostellar Core Heating, Ignition, and Multi-Branch Stellar Evolution
    let stars_info = process_stars_thermodynamics(
        &mut star_query,
        dt_yr,
        sim_time.elapsed_years,
        is_gmc,
        &mut commands,
        &mut config,
        &mut ignition_events,
        &mut supernova_events,
    );

    let current_gen = reload_gen.as_deref().map_or(0, |g| g.0);
    if current_gen != *last_reload_gen {
        *last_reload_gen = current_gen;
        prev_steam_cache.clear();
    }

    // 2. Update Disk Body Temperatures & Planetary Thermal Processing
    if !stars_info.is_empty() {
        let beamed_targets: smallvec::SmallVec<[Entity; 2]> = dyson_beams_query
            .iter()
            .filter(|(s, b)| b.is_active && s.completion_fraction > 0.05)
            .filter_map(|(_, b)| b.target_entity)
            .collect();
        update_disk_bodies_thermodynamics(
            &mut commands,
            &mut bodies_query,
            &directives_query,
            &beamed_targets,
            &stars_info,
            &mut prev_steam_cache,
            dt_yr,
            sim_time.elapsed_years,
            &mut engulfment_events,
        );
        prev_steam_cache.retain(|&ent, _| bodies_query.contains(ent));
    }
}

#[allow(
    clippy::type_complexity,
    clippy::too_many_arguments,
    reason = "Thermodynamics iteration passes massive query sets and state parameters"
)]
type DiskBodyThermodynamicsItem<'w> = (
    Entity,
    Mut<'w, Mass>,
    Option<Mut<'w, Radius>>,
    &'w SimPosition,
    Mut<'w, SimVelocity>,
    Mut<'w, Temperature>,
    Mut<'w, Composition>,
    &'w CelestialBody,
    Option<Mut<'w, InternalDifferentiation>>,
    Option<&'w SpinState>,
    (
        Option<Mut<'w, VolatileInventory>>,
        Option<Mut<'w, PlanetaryClimate>>,
        Option<Mut<'w, BiosphereState>>,
    ),
    Option<&'w SatelliteOf>,
    bool,
    Option<&'w crate::simulation::atmosphere_escape::types::AtmosphericEscapeState>,
);

#[allow(
    clippy::type_complexity,
    clippy::too_many_arguments,
    reason = "Thermodynamics iteration passes massive query sets and state parameters"
)]
fn update_disk_bodies_thermodynamics(
    commands: &mut Commands,
    bodies_query: &mut Query<
        (
            Entity,
            &mut Mass,
            Option<&mut Radius>,
            &SimPosition,
            &mut SimVelocity,
            &mut Temperature,
            &mut Composition,
            &CelestialBody,
            Option<&mut InternalDifferentiation>,
            Option<&SpinState>,
            (
                Option<&mut VolatileInventory>,
                Option<&mut PlanetaryClimate>,
                Option<&mut BiosphereState>,
            ),
            Option<&SatelliteOf>,
            Has<crate::simulation::terraforming::TerraformingAtmosphere>,
            Option<&crate::simulation::atmosphere_escape::types::AtmosphericEscapeState>,
        ),
        (
            Without<CentralStar>,
            Without<IgnitionState>,
            Without<crate::simulation::probes::SpaceProbe>,
        ),
    >,
    directives_query: &Query<&crate::simulation::biology::PlanetaryExpansionDirective>,
    beamed_targets: &[Entity],
    stars_info: &[StarThermoInfo],
    prev_steam_cache: &mut rustc_hash::FxHashMap<Entity, (f32, f32)>,
    dt_yr: f64,
    elapsed_years: f64,
    engulfment_events: &mut MessageWriter<PlanetaryEngulfmentEvent>,
) {
    for body in bodies_query.iter_mut() {
        let has_active_directive_terra = directives_query.get(body.0).is_ok_and(|d| {
            d.directive
                == crate::simulation::biology::WorldExpansionDirective::TerraformThenColonize
                && d.terraforming_progress > 0.0
                && d.terraforming_progress < 1.0
        }) || beamed_targets.contains(&body.0);
        process_disk_body_thermodynamics(
            commands,
            body,
            has_active_directive_terra,
            stars_info,
            prev_steam_cache,
            dt_yr,
            elapsed_years,
            engulfment_events,
        );
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Per-body thermodynamics keeps the query item and shared update state together"
)]
fn process_disk_body_thermodynamics(
    commands: &mut Commands,
    body: DiskBodyThermodynamicsItem<'_>,
    has_active_directive_terra: bool,
    stars_info: &[StarThermoInfo],
    prev_steam_cache: &mut rustc_hash::FxHashMap<Entity, (f32, f32)>,
    dt_yr: f64,
    elapsed_years: f64,
    engulfment_events: &mut MessageWriter<PlanetaryEngulfmentEvent>,
) {
    let (
        body_ent,
        mut b_mass,
        mut opt_rad,
        pos,
        mut vel,
        mut p_temp,
        mut comp,
        b_body,
        mut opt_diff,
        opt_spin,
        (mut opt_vol, mut opt_climate, mut opt_bio),
        opt_sat,
        has_terraforming,
        opt_escape_state,
    ) = body;
    let Some(host_star) = select_host_star(pos.0, opt_sat, stars_info) else {
        return;
    };
    let rel_pos = pos.0 - host_star.pos;
    let irradiation_lum = compute_relative_irradiation(pos.0, rel_pos.length_squared(), stars_info);
    let previous_composition = update_disk_body_thermal_state(
        commands,
        body_ent,
        &mut b_mass,
        opt_rad.as_deref().map_or(0.0, |r| r.0),
        rel_pos,
        &mut vel,
        &mut p_temp,
        &mut comp,
        b_body,
        &mut opt_diff,
        opt_spin,
        &mut opt_vol,
        &mut opt_climate,
        &mut opt_bio,
        host_star,
        irradiation_lum,
        has_terraforming || has_active_directive_terra,
        opt_escape_state,
        prev_steam_cache,
        dt_yr,
        elapsed_years,
        engulfment_events,
    );
    update_disk_body_radius_if_needed(
        previous_composition,
        &comp,
        b_body,
        &b_mass,
        &mut opt_rad,
        &mut opt_diff,
    );
}

fn select_host_star<'a>(
    body_pos: DVec3,
    opt_sat: Option<&SatelliteOf>,
    stars_info: &'a [StarThermoInfo],
) -> Option<&'a StarThermoInfo> {
    let fallback_star = stars_info.first()?;
    Some(
        opt_sat
            .and_then(|sat| stars_info.iter().find(|star| star.entity == sat.parent))
            .unwrap_or_else(|| {
                stars_info
                    .iter()
                    .min_by(|a, b| {
                        (body_pos - a.pos)
                            .length_squared()
                            .partial_cmp(&(body_pos - b.pos).length_squared())
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .unwrap_or(fallback_star)
            }),
    )
}

fn compute_relative_irradiation(
    body_pos: DVec3,
    host_r_sq: f64,
    stars_info: &[StarThermoInfo],
) -> f64 {
    stars_info
        .iter()
        .map(|star| {
            let lum = if star.lum.is_finite() {
                star.lum.max(0.0)
            } else {
                0.0
            };
            lum / (body_pos - star.pos).length_squared().max(1e-12)
        })
        .sum::<f64>()
        * host_r_sq
}

#[allow(
    clippy::too_many_arguments,
    reason = "Thermal processing forwards the body components and simulation state to the established update routine"
)]
fn update_disk_body_thermal_state(
    commands: &mut Commands,
    body_ent: Entity,
    b_mass: &mut Mass,
    b_radius_au: f64,
    rel_pos: DVec3,
    vel: &mut SimVelocity,
    p_temp: &mut Temperature,
    comp: &mut Composition,
    b_body: &CelestialBody,
    opt_diff: &mut Option<Mut<'_, InternalDifferentiation>>,
    opt_spin: Option<&SpinState>,
    opt_vol: &mut Option<Mut<'_, VolatileInventory>>,
    opt_climate: &mut Option<Mut<'_, PlanetaryClimate>>,
    opt_bio: &mut Option<Mut<'_, BiosphereState>>,
    host_star: &StarThermoInfo,
    irradiation_lum: f64,
    has_terraforming: bool,
    opt_escape_state: Option<&crate::simulation::atmosphere_escape::types::AtmosphericEscapeState>,
    prev_steam_cache: &mut rustc_hash::FxHashMap<Entity, (f32, f32)>,
    dt_yr: f64,
    elapsed_years: f64,
    engulfment_events: &mut MessageWriter<PlanetaryEngulfmentEvent>,
) -> (f64, f64) {
    let prev_gas = comp.gas_frac;
    let prev_ice = comp.ice_frac;
    let current_total_bar = opt_vol
        .as_deref()
        .map_or(0.0, |v| v.atmospheric_pressure_bar);
    let prev_steam_bar = prev_steam_cache
        .get(&body_ent)
        .copied()
        .filter(|&(_, last_total)| (current_total_bar - last_total).abs() <= 0.05)
        .map_or(0.0, |(steam, _)| steam);
    let active_escape_rate = opt_escape_state.map_or(0.0, |e| e.total_loss_rate_m_earth_per_myr);
    let new_steam_bar = update_body_thermodynamics(
        commands,
        body_ent,
        b_mass,
        b_radius_au,
        rel_pos,
        vel,
        p_temp,
        comp,
        b_body,
        opt_diff,
        opt_spin,
        opt_vol,
        opt_climate,
        opt_bio,
        irradiation_lum,
        host_star.temp,
        host_star.radius,
        host_star.shockwave_radius,
        has_terraforming,
        prev_steam_bar,
        active_escape_rate,
        dt_yr,
        elapsed_years,
        engulfment_events,
    );
    let post_total_bar = opt_vol
        .as_deref()
        .map_or(0.0, |v| v.atmospheric_pressure_bar);
    if new_steam_bar > 0.0 || prev_steam_cache.contains_key(&body_ent) {
        prev_steam_cache.insert(body_ent, (new_steam_bar, post_total_bar));
    }
    (prev_gas, prev_ice)
}

fn update_disk_body_radius_if_needed(
    previous_composition: (f64, f64),
    comp: &Composition,
    b_body: &CelestialBody,
    b_mass: &Mass,
    opt_rad: &mut Option<Mut<'_, Radius>>,
    opt_diff: &mut Option<Mut<'_, InternalDifferentiation>>,
) {
    let comp_shifted = (comp.gas_frac - previous_composition.0).abs() > 1e-5
        || (comp.ice_frac - previous_composition.1).abs() > 1e-5;
    if comp_shifted
        && !b_body.body_type.is_star_or_remnant()
        && !matches!(
            b_body.body_type,
            BodyType::GasGiant | BodyType::IceGiant | BodyType::BrownDwarf
        )
        && let Some(rad) = opt_rad
    {
        let new_r = crate::simulation::accretion::impact_regimes::radius_from_mass_density(
            b_mass.0,
            comp.average_density(),
        );
        rad.0 = new_r;
        if let Some(diff) = opt_diff {
            diff.recalculate(b_mass.0, new_r, comp);
        }
    }
}

fn apply_stellar_envelope_drag_and_engulfment(
    commands: &mut Commands,
    body_ent: Entity,
    b_mass_solar: f64,
    r: f64,
    vel: &mut SimVelocity,
    b_body: &CelestialBody,
    star_temp: f64,
    star_r: f64,
    dt_yr: f64,
    engulfment_events: &mut MessageWriter<PlanetaryEngulfmentEvent>,
) -> bool {
    if b_body.body_type.is_star_or_remnant() || star_temp <= 100.0 || r >= star_r * 2.0 {
        return false;
    }

    let drag_coeff = if r < star_r { 0.25 } else { 0.08 };
    vel.0 *= 1.0 - (drag_coeff * dt_yr).min(0.8);

    let is_deep_engulfment = if star_r > 0.15 {
        r < 0.18 || r < star_r * 0.20
    } else {
        r <= star_r || r < 0.005
    };

    if is_deep_engulfment {
        engulfment_events.write(PlanetaryEngulfmentEvent {
            planet_entity: body_ent,
            planet_name: b_body.name.clone(),
            distance_au: r,
            planet_mass_earth: b_mass_solar / EARTH_MASS_SOLAR,
        });
        if let Ok(mut cmd) = commands.get_entity(body_ent) {
            cmd.try_despawn();
        }
        return true;
    }
    false
}

fn update_planetary_core_dynamo(
    opt_diff: &mut Option<Mut<'_, InternalDifferentiation>>,
    b_mass_solar: f64,
    period_hrs: f64,
    dt_yr: f64,
) -> f32 {
    let mut magnetic_field_gauss = 0.0f32;
    if let Some(diff) = opt_diff
        && diff.is_differentiated
    {
        if diff.core_temp_k > 1200.0 {
            let temp_factor = ((diff.core_temp_k - 1200.0) / 2000.0).clamp(0.0, 1.5);
            let spin_factor = (24.0 / period_hrs.max(1.0)).sqrt().clamp(0.2, 3.0);
            // Normalize core volume fraction against Earth's liquid outer/inner core (~16.3% by volume)
            // so a 1 M_earth, 24 h Earth sits at its real ~0.31 G equatorial dipole field.
            let core_vol_frac = (diff.core_radius_au / (diff.mantle_radius_au.max(1e-5)))
                .powi(3)
                .clamp(0.02, 0.65);
            let core_factor = (core_vol_frac / 0.163).sqrt().clamp(0.35, 2.0);

            let b_gauss = (0.275
                * (b_mass_solar / EARTH_MASS_SOLAR).sqrt().max(0.1)
                * core_factor
                * spin_factor
                * temp_factor.powf(0.33))
            .clamp(0.0, 5.0);

            diff.magnetic_field_gauss = b_gauss;
            magnetic_field_gauss = b_gauss as f32;
        } else {
            diff.magnetic_field_gauss = 0.0;
        }

        // Physical radius-scaled secular mantle/core cooling (~100 K/Gyr for Earth, faster for
        // smaller worlds like Mars) so Earth-like planets sustain their geodynamo for >4.5 Gyr.
        let r_earth_ratio = (diff.mantle_radius_au / EARTH_RADIUS_AU).max(0.25);
        let cooling_k_per_yr = 1.0e-7 / r_earth_ratio;
        diff.core_temp_k = (diff.core_temp_k - (cooling_k_per_yr * dt_yr)).max(300.0);
    }
    magnetic_field_gauss
}

fn apply_outer_giant_thaw(
    opt_vol: &mut Option<Mut<'_, VolatileInventory>>,
    comp: &Composition,
    r: f64,
    star_lum: f64,
    dt_yr: f64,
) {
    if star_lum > 500.0
        && (25.0..=65.0).contains(&r)
        && comp.ice_frac > 0.25
        && let Some(vol) = opt_vol
    {
        vol.delivered_water_m_earth =
            (vol.delivered_water_m_earth + 0.000_01 * dt_yr).min(0.0005 * 0.85);
        vol.ocean_coverage_frac = (vol.ocean_coverage_frac + 0.02 * dt_yr as f32).min(0.85);
        vol.atmospheric_pressure_bar =
            (vol.atmospheric_pressure_bar + 0.03 * dt_yr as f32).min(1.2);
    }
}

fn apply_shockwave_ice_sublimation(
    mass: &mut Mass,
    comp: &mut Composition,
    r: f64,
    shockwave_r: f64,
    dt_yr: f64,
) {
    if shockwave_r > 0.05
        && shockwave_r < 25.0
        && (r - shockwave_r).abs() < 2.5
        && r < 2.7
        && comp.ice_frac > 0.001
    {
        let old_mass = mass.0.max(1e-12);
        let m_metal = old_mass * comp.metal_frac;
        let m_silicate = old_mass * comp.silicate_frac;
        let mut m_ice = old_mass * comp.ice_frac;
        let m_organics = old_mass * comp.organics_frac;
        let m_gas = old_mass * comp.gas_frac;

        let frac_loss = (0.15 * dt_yr).clamp(0.0, 1.0);
        let dm_lost = (m_ice * frac_loss).min((old_mass - 1e-12).max(0.0));
        if dm_lost > 0.0 {
            m_ice = (m_ice - dm_lost).max(0.0);
            let new_total = (m_metal + m_silicate + m_ice + m_organics + m_gas).max(1e-12);
            mass.0 = new_total;
            comp.metal_frac = m_metal / new_total;
            comp.silicate_frac = m_silicate / new_total;
            comp.ice_frac = m_ice / new_total;
            comp.organics_frac = m_organics / new_total;
            comp.gas_frac = m_gas / new_total;
            *comp = comp.normalized();
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Coordinates single-body engulfment, dynamo, outer thaw, climate, and shockwave checks"
)]
fn update_body_thermodynamics(
    commands: &mut Commands,
    body_ent: Entity,
    b_mass: &mut Mass,
    b_radius_au: f64,
    pos: DVec3,
    vel: &mut SimVelocity,
    p_temp: &mut Temperature,
    comp: &mut Composition,
    b_body: &CelestialBody,
    opt_diff: &mut Option<Mut<'_, InternalDifferentiation>>,
    opt_spin: Option<&SpinState>,
    opt_vol: &mut Option<Mut<'_, VolatileInventory>>,
    opt_climate: &mut Option<Mut<'_, PlanetaryClimate>>,
    opt_bio: &mut Option<Mut<'_, BiosphereState>>,
    star_lum: f64,
    star_temp: f64,
    star_r: f64,
    shockwave_r: f64,
    has_terraforming: bool,
    prev_steam_bar: f32,
    active_escape_rate: f64,
    dt_yr: f64,
    elapsed_years: f64,
    engulfment_events: &mut MessageWriter<PlanetaryEngulfmentEvent>,
) -> f32 {
    if b_body.body_type.is_star_or_remnant() {
        return 0.0;
    }

    let b_mass_solar = b_mass.0;
    let r = pos.length().max(1e-4);
    let period_hrs = opt_spin.map_or(24.0, |s| s.rotation_period_hours);

    if apply_stellar_envelope_drag_and_engulfment(
        commands,
        body_ent,
        b_mass_solar,
        r,
        vel,
        b_body,
        star_temp,
        star_r,
        dt_yr,
        engulfment_events,
    ) {
        return 0.0;
    }

    let magnetic_field_gauss =
        update_planetary_core_dynamo(opt_diff, b_mass_solar, period_hrs, dt_yr);

    if has_terraforming {
        let mut surface_temp = p_temp.0;
        if let Some(climate) = opt_climate {
            let eq = compute_equilibrium_temp_k(
                r,
                star_lum,
                star_temp,
                star_r,
                climate.albedo.clamp(0.05, 0.90),
            );
            climate.equilibrium_temperature_k = eq as f32;
            surface_temp = f64::from(climate.surface_temperature_k).max(20.0);
            p_temp.0 = surface_temp;
        }
        let (ocean_frac, atm_pressure) = opt_vol.as_deref().map_or((0.0, 0.0), |v| {
            (v.ocean_coverage_frac, v.atmospheric_pressure_bar)
        });
        climate::update_body_biosphere(
            commands,
            body_ent,
            b_mass_solar,
            surface_temp,
            star_temp,
            ocean_frac,
            magnetic_field_gauss,
            atm_pressure,
            opt_bio,
            dt_yr,
            elapsed_years,
        );
        0.0
    } else {
        apply_outer_giant_thaw(opt_vol, comp, r, star_lum, dt_yr);

        let steam_bar = update_body_climate_and_biosphere(
            commands,
            body_ent,
            b_mass_solar,
            b_radius_au,
            b_body,
            comp,
            p_temp,
            opt_vol.as_deref_mut(),
            opt_climate,
            opt_bio,
            r,
            star_lum,
            star_temp,
            star_r,
            shockwave_r,
            magnetic_field_gauss,
            prev_steam_bar,
            active_escape_rate,
            dt_yr,
            elapsed_years,
        );

        apply_shockwave_ice_sublimation(b_mass, comp, r, shockwave_r, dt_yr);
        steam_bar
    }
}
