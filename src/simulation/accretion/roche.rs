use crate::simulation::SupernovaEvent;
use crate::simulation::components::{
    CelestialBody, Luminosity, Mass, Radius, RelativisticJetState, SimPosition, SimVelocity,
    Temperature,
};
use bevy::prelude::*;

/// Marks a star that is actively overflowing its Roche Lobe and transferring mass to a companion.
#[derive(Component, Debug, Clone)]
pub struct RocheLobeOverflow {
    /// Entity ID of the accreting companion star
    pub companion: Entity,
    /// Mass transfer rate in Solar Masses per year
    pub mass_transfer_rate: f64,
    /// Distance to L1 point from the donor star's center
    pub l1_distance_au: f64,
}

/// Live X-Ray Binary accretion state on a compact remnant (Neutron Star / Black Hole) fed by Roche overflow.
#[derive(Component, Debug, Clone, Copy)]
pub struct XRayBinaryAccretion {
    /// Donor star feeding the accretion disk.
    pub donor_entity: Entity,
    /// Live mass accretion rate $\dot{M}$ in $M_\odot/\text{yr}$.
    pub m_dot_solar_per_yr: f64,
    /// Eddington-regulated X-ray luminosity $L_X$ in $L_\odot$.
    pub xray_luminosity_solar: f64,
    /// Dimensionless Eddington ratio $L_X / L_{\text{Edd}}$.
    pub eddington_ratio: f64,
}

/// Computes Eddington-regulated X-ray accretion luminosity ($L_\odot$) and Eddington ratio
/// $L_X / L_{\text{Edd}}$ for a compact remnant of mass `accretor_mass_solar` accreting at
/// `m_dot_solar_per_yr` with radiative efficiency $\eta = 0.10$.
#[must_use]
pub fn compute_xray_binary_luminosity_solar(
    m_dot_solar_per_yr: f64,
    accretor_mass_solar: f64,
) -> (f64, f64) {
    // 1 M_sun / yr * c^2 = 1.483e13 L_sun; with eta = 0.10 -> 1.483e12 L_sun per (M_sun/yr)
    let raw_lum = (m_dot_solar_per_yr.max(0.0) * 1.483e12).max(0.0);
    let l_edd = (3.2e4 * accretor_mass_solar.max(0.1)).max(1.0);
    // Super-Eddington slim-disk logarithmic saturation up to 5 L_Edd
    let ratio = raw_lum / l_edd;
    let effective_ratio = if ratio <= 1.0 {
        ratio
    } else {
        (1.0 + ratio.ln()).min(5.0)
    };
    (effective_ratio * l_edd, effective_ratio)
}

/// Marks an accreting white dwarf in a binary system capable of Classical Nova eruptions.
#[derive(Component, Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct CataclysmicVariable {
    /// Accumulated hydrogen mass on the surface (in Solar Masses)
    pub accreted_hydrogen_mass: f64,
    /// Counter for how many nova eruptions have occurred
    pub nova_count: u32,
}

use crate::simulation::resources::{SimTime, SimulationConfig, TimeWarp};

fn compute_eggleton_roche_overflow(
    m_donor: f64,
    m_accretor: f64,
    r_donor: f64,
    separation_au: f64,
    donor_type: crate::simulation::components::BodyType,
    accretor_type: crate::simulation::components::BodyType,
) -> Option<(f64, f64)> {
    use crate::simulation::components::BodyType;
    let q = (m_donor / m_accretor.max(1e-12)).max(1e-12);
    let q_cbrt = q.cbrt();
    let q_23 = q_cbrt * q_cbrt;
    let r_l = (0.49 * q_23) / (0.6 * q_23 + (1.0 + q_cbrt).ln()) * separation_au;

    // Compact NS/Pulsar/Magnetar inspiraling into a stellar-mass Black Hole produces a continuous
    // magnetized tidal accretion stream inside ~2e-4 AU prior to tidal disruption.
    if accretor_type == BodyType::BlackHole
        && matches!(
            donor_type,
            BodyType::NeutronStar | BodyType::Pulsar | BodyType::Magnetar
        )
        && separation_au <= 2.5e-4
    {
        let prox = (2.5e-4 / separation_au.max(1e-9)).clamp(1.0, 20.0);
        return Some((r_l, (1.0e-5 * prox).clamp(1e-8, 2.0e-4)));
    }

    let eff_r_donor = if accretor_type == BodyType::BlackHole
        || (donor_type == BodyType::WhiteDwarf && accretor_type == BodyType::WhiteDwarf)
    {
        r_donor * 1.15
    } else {
        r_donor
    };
    if eff_r_donor > r_l {
        let overflow_fraction = (eff_r_donor - r_l) / r_l.max(1e-9);
        let m_dot = (overflow_fraction * 1e-4).clamp(1e-9, 1e-3);
        Some((r_l, m_dot))
    } else {
        None
    }
}

fn sync_donor_radius_after_transfer(
    donor_mass: f64,
    prev_donor_mass: f64,
    donor_rad: &mut Radius,
    donor_type: crate::simulation::components::BodyType,
) {
    use crate::simulation::components::BodyType;
    use crate::utils::constants::SOLAR_RADIUS_AU;

    if prev_donor_mass <= 0.0 || donor_mass <= 0.0 {
        return;
    }
    match donor_type {
        BodyType::BlackHole => {
            donor_rad.0 = (1.974e-8 * donor_mass).max(1e-7);
        }
        BodyType::WhiteDwarf => {
            donor_rad.0 = (0.008 * SOLAR_RADIUS_AU * (0.6 / donor_mass.max(0.05)).cbrt())
                .clamp(1.0e-6, 1.0e-3);
        }
        BodyType::NeutronStar | BodyType::Pulsar | BodyType::Magnetar | BodyType::QuarkStar => {}
        _ => {
            donor_rad.0 *= (donor_mass / prev_donor_mass).cbrt().clamp(0.5, 1.0);
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Accretor sync updates mass-radius relation, stellar evolution phase, and AIC remnant state"
)]
fn sync_accretor_after_transfer(
    commands: &mut Commands,
    accretor_ent: Entity,
    accretor_mass: f64,
    accretor_rad: &mut Radius,
    accretor_body: &mut crate::simulation::components::CelestialBody,
    opt_temp: Option<&mut Temperature>,
    opt_evo: Option<&mut crate::simulation::components::StellarEvolutionState>,
    supernova_events: &mut Option<ResMut<Messages<crate::simulation::components::SupernovaEvent>>>,
) -> bool {
    use crate::simulation::components::BodyType;
    use crate::utils::constants::{CHANDRASEKHAR_LIMIT_SOLAR, SOLAR_RADIUS_AU, TOV_LIMIT_SOLAR};

    match accretor_body.body_type {
        BodyType::BlackHole => {
            accretor_rad.0 = (1.974e-8 * accretor_mass).max(1e-7);
        }
        BodyType::WhiteDwarf => {
            if accretor_mass > CHANDRASEKHAR_LIMIT_SOLAR {
                // Crossing the 1.44 M_sun Chandrasekhar limit triggers a zero-remnant Type Ia
                // thermonuclear supernova detonation that completely unbinds the white dwarf.
                if let Some(events) = supernova_events.as_deref_mut() {
                    events.write(crate::simulation::components::SupernovaEvent {
                        star_entity: accretor_ent,
                        star_name: format!("{} (Type Ia)", accretor_body.name),
                        initial_mass_solar: accretor_mass,
                        remnant_mass_solar: 0.0,
                        remnant_type: BodyType::WhiteDwarf,
                        shockwave_velocity_km_s: 20_000.0,
                        ejected_metals_solar: accretor_mass,
                        ejected_composition:
                            crate::simulation::components::Composition::supernova_ejecta(),
                    });
                }
                if let Ok(mut cmd) = commands.get_entity(accretor_ent) {
                    cmd.try_despawn();
                }
                return true;
            }
            accretor_rad.0 = (0.008 * SOLAR_RADIUS_AU * (0.6 / accretor_mass.max(0.05)).cbrt())
                .clamp(1.0e-6, 1.0e-3);
        }
        BodyType::NeutronStar | BodyType::Pulsar | BodyType::Magnetar | BodyType::QuarkStar => {
            if accretor_mass > TOV_LIMIT_SOLAR {
                accretor_body.body_type = BodyType::BlackHole;
                accretor_rad.0 = (1.974e-8 * accretor_mass).max(1e-7);
                if let Some(temp) = opt_temp {
                    temp.0 = 10.0;
                }
                if let Some(evo) = opt_evo {
                    evo.phase =
                        crate::simulation::components::StellarEvolutionPhase::BlackHoleRemnant;
                }
                crate::simulation::thermodynamics::stellar_lifecycle::attach_black_hole_remnant_components(
                    commands,
                    accretor_ent,
                    accretor_mass,
                );
            }
        }
        BodyType::MainSequenceStar
        | BodyType::RedDwarf
        | BodyType::OrangeDwarf
        | BodyType::YellowDwarf
        | BodyType::BlueMainSequence
        | BodyType::BlueStraggler => {
            accretor_rad.0 =
                (SOLAR_RADIUS_AU * accretor_mass.max(0.08).powf(0.8)).clamp(0.001, 0.15);
            if accretor_mass >= 500.0 {
                accretor_body.body_type = BodyType::BlackHole;
                accretor_rad.0 = (1.974e-8 * accretor_mass).max(1e-7);
                if let Some(evo) = opt_evo {
                    evo.phase =
                        crate::simulation::components::StellarEvolutionPhase::BlackHoleRemnant;
                }
                crate::simulation::thermodynamics::stellar_lifecycle::attach_black_hole_remnant_components(
                    commands,
                    accretor_ent,
                    accretor_mass,
                );
            }
        }
        _ => {
            if accretor_mass >= 500.0 {
                accretor_body.body_type = BodyType::BlackHole;
                accretor_rad.0 = (1.974e-8 * accretor_mass).max(1e-7);
                if let Some(evo) = opt_evo {
                    evo.phase =
                        crate::simulation::components::StellarEvolutionPhase::BlackHoleRemnant;
                }
                crate::simulation::thermodynamics::stellar_lifecycle::attach_black_hole_remnant_components(
                    commands,
                    accretor_ent,
                    accretor_mass,
                );
            }
        }
    }
    false
}

#[allow(
    clippy::too_many_arguments,
    reason = "Binary Roche lobe mass transfer updates donor/accretor masses, radii, and collapse state"
)]
fn apply_roche_mass_transfer(
    commands: &mut Commands,
    cv_query: &mut Query<&mut CataclysmicVariable>,
    donor_ent: Entity,
    accretor_ent: Entity,
    donor_mass: &mut Mass,
    accretor_mass: &mut Mass,
    donor_velocity: &SimVelocity,
    accretor_velocity: &mut SimVelocity,
    donor_rad: &mut Radius,
    accretor_rad: &mut Radius,
    donor_type: crate::simulation::components::BodyType,
    accretor_body: &mut crate::simulation::components::CelestialBody,
    opt_accretor_temp: Option<&mut Temperature>,
    opt_accretor_evo: Option<&mut crate::simulation::components::StellarEvolutionState>,
    supernova_events: &mut Option<ResMut<Messages<crate::simulation::components::SupernovaEvent>>>,
    r_l: f64,
    m_dot: f64,
    dt_yr: f64,
) -> (bool, bool) {
    let donor_floor = 0.01_f64.min(donor_mass.0 * 0.1);
    let max_transferable = (donor_mass.0 - donor_floor).max(0.0);
    let transferred = (m_dot * dt_yr).min(max_transferable);
    if transferred <= 0.0 {
        return (false, false);
    }
    let prev_donor_mass = donor_mass.0;
    let prev_accretor_mass = accretor_mass.0;
    let donor_velocity_before_transfer = donor_velocity.0;
    let accretor_velocity_before_transfer = accretor_velocity.0;
    let initial_accretor_type = accretor_body.body_type;
    let mut accretor_detonated = false;
    if transferred > 0.0 {
        donor_mass.0 -= transferred;
        accretor_mass.0 += transferred;
        accretor_velocity.0 = (accretor_velocity_before_transfer * prev_accretor_mass
            + donor_velocity_before_transfer * transferred)
            / accretor_mass.0;
        sync_donor_radius_after_transfer(donor_mass.0, prev_donor_mass, donor_rad, donor_type);
        accretor_detonated = sync_accretor_after_transfer(
            commands,
            accretor_ent,
            accretor_mass.0,
            accretor_rad,
            accretor_body,
            opt_accretor_temp,
            opt_accretor_evo,
            supernova_events,
        );
    }

    if !accretor_detonated && let Ok(mut ecmd) = commands.get_entity(donor_ent) {
        ecmd.try_insert(RocheLobeOverflow {
            companion: accretor_ent,
            mass_transfer_rate: m_dot,
            l1_distance_au: r_l,
        });
    }

    if !accretor_detonated
        && transferred > 0.0
        && !donor_type.is_remnant()
        && initial_accretor_type == crate::simulation::components::BodyType::WhiteDwarf
        && accretor_body.body_type == crate::simulation::components::BodyType::WhiteDwarf
    {
        if let Ok(mut cv) = cv_query.get_mut(accretor_ent) {
            cv.accreted_hydrogen_mass += transferred;
        } else if let Ok(mut ecmd) = commands.get_entity(accretor_ent) {
            ecmd.try_insert(CataclysmicVariable {
                accreted_hydrogen_mass: transferred,
                nova_count: 0,
            });
        }
    }
    (true, accretor_detonated)
}

type RocheStarQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimPosition,
        &'static mut SimVelocity,
        &'static mut Mass,
        &'static mut Radius,
        &'static mut CelestialBody,
        Option<&'static mut Temperature>,
        Option<&'static mut Luminosity>,
        Option<&'static mut RelativisticJetState>,
        Option<&'static mut crate::simulation::components::StellarEvolutionState>,
        Option<&'static RocheLobeOverflow>,
        Option<&'static XRayBinaryAccretion>,
    ),
>;

#[allow(
    clippy::too_many_arguments,
    reason = "Roche lobe overflow coordinates binary star queries, CV tracking, and AIC supernova events"
)]
pub fn process_roche_lobe_overflow(
    mut commands: Commands,
    mut star_query: RocheStarQuery,
    mut cv_query: Query<&mut CataclysmicVariable>,
    sim_time: Option<Res<SimTime>>,
    time_warp: Option<Res<TimeWarp>>,
    scenario_state: Option<Res<crate::simulation::scenarios::ActiveScenarioState>>,
    config: Res<SimulationConfig>,
    mut supernova_events: Option<ResMut<Messages<crate::simulation::components::SupernovaEvent>>>,
    mut active_donors: Local<rustc_hash::FxHashSet<Entity>>,
    mut detonated_entities: Local<rustc_hash::FxHashSet<Entity>>,
    mut active_accretion_rates: Local<rustc_hash::FxHashMap<Entity, (f64, Entity)>>,
    mut star_entities_buf: Local<Vec<(Entity, bevy::math::DVec3)>>,
) {
    if !config.enable_accretion {
        return;
    }
    if scenario_state.is_some_and(|s| {
        s.current_preset == crate::simulation::scenarios::ScenarioPreset::BigBangCosmology
    }) {
        return;
    }
    let is_paused_or_rev = time_warp
        .as_ref()
        .is_some_and(|tw| (tw.is_paused && !tw.step_once) || tw.is_reversed);
    if is_paused_or_rev {
        return;
    }
    let dt_yr = sim_time
        .as_ref()
        .map_or(config.base_dt_yr, |st| st.current_dt_yr)
        .max(0.0);

    active_donors.clear();
    detonated_entities.clear();
    active_accretion_rates.clear();
    let mut previously_overflowing: smallvec::SmallVec<[Entity; 8]> = smallvec::SmallVec::new();
    for (ent, .., opt_roche, _) in star_query.iter() {
        if opt_roche.is_some() {
            previously_overflowing.push(ent);
        }
    }

    star_entities_buf.clear();
    star_entities_buf.extend(
        star_query
            .iter()
            .filter(|(_, _, _, _, _, body, ..)| body.body_type.is_star_or_remnant())
            .map(|(ent, pos, ..)| (ent, pos.0)),
    );

    for i in 0..star_entities_buf.len() {
        let Some(&(e1, p1)) = star_entities_buf.get(i) else {
            continue;
        };
        if detonated_entities.contains(&e1) {
            continue;
        }
        for j in (i + 1)..star_entities_buf.len() {
            let Some(&(e2, p2)) = star_entities_buf.get(j) else {
                continue;
            };
            if detonated_entities.contains(&e2) {
                continue;
            }
            let dist_sq = p1.distance_squared(p2);
            if dist_sq > 64.0 || dist_sq < 1e-18 {
                continue;
            }
            process_roche_pair(
                &mut commands,
                &mut star_query,
                &mut cv_query,
                &mut supernova_events,
                e1,
                e2,
                dist_sq.sqrt(),
                dt_yr,
                &mut active_donors,
                &mut detonated_entities,
                &mut active_accretion_rates,
            );
        }
    }

    sync_xrb_accretors_and_cleanup(
        &mut commands,
        &mut star_query,
        &previously_overflowing,
        &active_donors,
        &active_accretion_rates,
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Evaluates bidirectional Eggleton Roche-lobe transfer for a single close star pair"
)]
fn process_roche_pair(
    commands: &mut Commands,
    star_query: &mut RocheStarQuery,
    cv_query: &mut Query<&mut CataclysmicVariable>,
    supernova_events: &mut Option<ResMut<Messages<crate::simulation::components::SupernovaEvent>>>,
    e1: Entity,
    e2: Entity,
    a: f64,
    dt_yr: f64,
    active_donors: &mut rustc_hash::FxHashSet<Entity>,
    detonated_entities: &mut rustc_hash::FxHashSet<Entity>,
    active_accretion_rates: &mut rustc_hash::FxHashMap<Entity, (f64, Entity)>,
) {
    let Ok([mut s1, mut s2]) = star_query.get_many_mut([e1, e2]) else {
        return;
    };
    if let Some((r_l1, m_dot)) =
        compute_eggleton_roche_overflow(s1.3.0, s2.3.0, s1.4.0, a, s1.5.body_type, s2.5.body_type)
    {
        let (transferred, detonated) = apply_roche_mass_transfer(
            commands,
            cv_query,
            e1,
            e2,
            &mut s1.3,
            &mut s2.3,
            &s1.2,
            &mut s2.2,
            &mut s1.4,
            &mut s2.4,
            s1.5.body_type,
            &mut s2.5,
            s2.6.as_deref_mut(),
            s2.9.as_deref_mut(),
            supernova_events,
            r_l1,
            m_dot,
            dt_yr,
        );
        record_roche_transfer_outcome(
            e1,
            e2,
            s2.5.body_type,
            m_dot,
            transferred,
            detonated,
            active_donors,
            detonated_entities,
            active_accretion_rates,
        );
    }

    if !detonated_entities.contains(&e1)
        && !detonated_entities.contains(&e2)
        && let Some((r_l2, m_dot)) = compute_eggleton_roche_overflow(
            s2.3.0,
            s1.3.0,
            s2.4.0,
            a,
            s2.5.body_type,
            s1.5.body_type,
        )
    {
        let (transferred, detonated) = apply_roche_mass_transfer(
            commands,
            cv_query,
            e2,
            e1,
            &mut s2.3,
            &mut s1.3,
            &s2.2,
            &mut s1.2,
            &mut s2.4,
            &mut s1.4,
            s2.5.body_type,
            &mut s1.5,
            s1.6.as_deref_mut(),
            s1.9.as_deref_mut(),
            supernova_events,
            r_l2,
            m_dot,
            dt_yr,
        );
        record_roche_transfer_outcome(
            e2,
            e1,
            s1.5.body_type,
            m_dot,
            transferred,
            detonated,
            active_donors,
            detonated_entities,
            active_accretion_rates,
        );
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Records per-direction Roche transfer outcome into reusable Local scratch maps"
)]
fn record_roche_transfer_outcome(
    donor: Entity,
    accretor: Entity,
    accretor_type: crate::simulation::components::BodyType,
    m_dot: f64,
    transferred: bool,
    detonated: bool,
    active_donors: &mut rustc_hash::FxHashSet<Entity>,
    detonated_entities: &mut rustc_hash::FxHashSet<Entity>,
    active_accretion_rates: &mut rustc_hash::FxHashMap<Entity, (f64, Entity)>,
) {
    if detonated {
        detonated_entities.insert(accretor);
    } else if transferred {
        active_donors.insert(donor);
        if is_xrb_compact_accretor(accretor_type) {
            active_accretion_rates
                .entry(accretor)
                .and_modify(|(rate, _)| *rate += m_dot)
                .or_insert((m_dot, donor));
        }
    }
}

fn is_xrb_compact_accretor(body_type: crate::simulation::components::BodyType) -> bool {
    matches!(
        body_type,
        crate::simulation::components::BodyType::BlackHole
            | crate::simulation::components::BodyType::NeutronStar
            | crate::simulation::components::BodyType::Pulsar
            | crate::simulation::components::BodyType::Magnetar
    )
}

fn sync_xrb_accretors_and_cleanup(
    commands: &mut Commands,
    star_query: &mut RocheStarQuery,
    previously_overflowing: &[Entity],
    active_donors: &rustc_hash::FxHashSet<Entity>,
    active_accretion_rates: &rustc_hash::FxHashMap<Entity, (f64, Entity)>,
) {
    for &ent in previously_overflowing {
        if !active_donors.contains(&ent)
            && let Ok(mut ecmd) = commands.get_entity(ent)
        {
            ecmd.remove::<RocheLobeOverflow>();
        }
    }

    let stale_accretors: smallvec::SmallVec<[Entity; 8]> = star_query
        .iter()
        .filter_map(|(entity, .., xray)| {
            (xray.is_some() && !active_accretion_rates.contains_key(&entity)).then_some(entity)
        })
        .collect();
    for entity in stale_accretors {
        if let Ok(mut star) = star_query.get_mut(entity) {
            if let Some(luminosity) = star.7.as_deref_mut() {
                luminosity.0 = 0.0;
            }
            if let Some(jet) = star.8.as_deref_mut() {
                jet.synchrotron_luminosity = 0.0;
                jet.is_accreting = false;
                jet.accretion_timer_years = 0.0;
            }
        }
        if let Ok(mut entity_commands) = commands.get_entity(entity) {
            entity_commands.remove::<XRayBinaryAccretion>();
        }
    }

    for (accretor, (m_dot, donor)) in active_accretion_rates {
        if let Ok(mut star) = star_query.get_mut(*accretor) {
            let (luminosity, eddington_ratio) =
                compute_xray_binary_luminosity_solar(*m_dot, star.3.0);
            if let Some(accretor_luminosity) = star.7.as_deref_mut() {
                accretor_luminosity.0 = luminosity;
            }
            if let Some(jet) = star.8.as_deref_mut() {
                // Map Eddington ratio cleanly into the calibrated [10.0, 28.0] HDR shader range
                jet.synchrotron_luminosity = 10.0 + 3.6 * eddington_ratio.clamp(0.0, 5.0) as f32;
                jet.is_accreting = true;
                jet.accretion_timer_years = 5.0;
            }
            if let Ok(mut entity_commands) = commands.get_entity(*accretor) {
                entity_commands.try_insert(XRayBinaryAccretion {
                    donor_entity: *donor,
                    m_dot_solar_per_yr: *m_dot,
                    xray_luminosity_solar: luminosity,
                    eddington_ratio,
                });
            }
        }
    }
}

/// Cleans up Roche Lobe overflow visual state when a star moves out of range.
pub fn cleanup_roche_lobe_overflow(
    mut commands: Commands,
    query: Query<(Entity, &SimPosition, &RocheLobeOverflow)>,
    target_query: Query<&SimPosition>,
) {
    for (entity, pos, overflow) in query.iter() {
        let should_remove = if let Ok(target_pos) = target_query.get(overflow.companion) {
            let dist_sq = pos.0.distance_squared(target_pos.0);
            dist_sq > 64.0 // 8 AU
        } else {
            true // Companion despawned
        };

        if should_remove && let Ok(mut ecmd) = commands.get_entity(entity) {
            ecmd.remove::<RocheLobeOverflow>();
        }
    }
}

#[allow(
    clippy::type_complexity,
    reason = "Classical Nova query updates mass, temperature, luminosity, and CV shell counter"
)]
type ClassicalNovaQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut CataclysmicVariable,
        &'static SimPosition,
        &'static mut Mass,
        Option<&'static CelestialBody>,
        Option<&'static mut Temperature>,
        Option<&'static mut Luminosity>,
    ),
>;

pub fn process_classical_novae(
    _commands: Commands,
    mut cv_query: ClassicalNovaQuery,
    mut supernova_events: bevy::prelude::MessageWriter<SupernovaEvent>,
    mut toast: Option<ResMut<crate::game::ui::NotificationToast>>,
    sim_time: Option<Res<SimTime>>,
    time_warp: Option<Res<TimeWarp>>,
) {
    if time_warp
        .as_ref()
        .is_some_and(|tw| (tw.is_paused && !tw.step_once) || tw.is_reversed)
    {
        return;
    }
    let dt_yr = sim_time
        .as_ref()
        .map_or(0.05, |st| st.current_dt_yr)
        .max(0.0);
    let flash_decay = (-dt_yr / 0.5).exp();
    let critical_mass = 1.0e-4; // 10^-4 M_sun is a typical nova ignition threshold
    for (entity, mut cv, _pos, mut mass, opt_body, opt_temp, opt_lum) in cv_query.iter_mut() {
        if cv.accreted_hydrogen_mass >= critical_mass {
            // Retain 25% helium ash so sustained single-degenerate accretion can grow toward 1.44 M_sun
            let shell_mass = cv.accreted_hydrogen_mass;
            let ejected_mass = shell_mass * 0.75;
            cv.accreted_hydrogen_mass = 0.0;
            cv.nova_count += 1;

            // Blow off the ejected fraction & flash white dwarf photosphere / luminosity
            mass.0 = (mass.0 - ejected_mass).max(0.05);
            if let Some(mut temp) = opt_temp {
                temp.0 = temp.0.max(120_000.0);
            }
            if let Some(mut lum) = opt_lum {
                lum.0 = lum.0.max(5.0e4);
            }
            if let Some(ref mut t) = toast {
                let name = opt_body.map_or("White Dwarf", |b| b.name.as_str());
                t.message = format!(
                    "💥 Classical Nova #{} erupted on {name}! ({:.1e} M☉ H shell blown off)",
                    cv.nova_count, ejected_mass
                );
                t.timer = 4.5;
            }

            // Emit a Nova blast event through the SupernovaEvent pipeline
            supernova_events.write(SupernovaEvent {
                star_entity: entity,
                star_name: "Classical Nova".into(),
                initial_mass_solar: ejected_mass,
                remnant_mass_solar: mass.0,
                remnant_type: crate::simulation::components::BodyType::WhiteDwarf,
                shockwave_velocity_km_s: 3000.0,
                ejected_metals_solar: ejected_mass * 0.15,
                ejected_composition: crate::simulation::components::Composition::supernova_ejecta(),
            });
        } else if cv.nova_count > 0 && dt_yr > 0.0 {
            // Exponentially decay post-nova flash back to quiescent White Dwarf photosphere
            if let Some(mut temp) = opt_temp
                && temp.0 > 35_000.0
            {
                temp.0 = 35_000.0 + (temp.0 - 35_000.0) * flash_decay;
            }
            if let Some(mut lum) = opt_lum
                && lum.0 > 0.1
            {
                lum.0 = 0.1 + (lum.0 - 0.1) * flash_decay;
            }
        }
    }
}
