//! Multi-Fragment N-Body Planetary Breakup & Detonation Tool (Phase 2).
//!
//! Shatters a target planet or moon into persistent, self-gravitating N-body rocky/molten/icy
//! fragments while strictly conserving total mass ($\sum m_i = M_0$) and total linear momentum
//! ($\sum m_i \vec{v}_i = M_0 \vec{v}_0$).

use bevy::math::DVec3;
use bevy::prelude::*;

use crate::game::ui::NotificationToast;
use crate::simulation::components::{
    BodyType, CelestialBody, Composition, Mass, Radius, SimAcceleration, SimPosition, SimVelocity,
    SpinState, Temperature,
};
use crate::simulation::resources::{ImpactShockwave, ImpactShockwavePool, PlayerInteractionState};
use crate::simulation::timeline::{CausalEventCategory, CausalEventGraph, TimelineBranchTree};
use crate::utils::constants::G_ASTRO;

/// Request event to shatter a target non-star body into persistent N-body fragments.
#[derive(Message, Debug, Clone, Copy)]
pub struct FragmentBodyEvent {
    pub target: Entity,
    pub fragment_count: usize,
    /// Multiplier on parent surface escape velocity for radial ejection speed (`0.6..=2.5`).
    pub ejection_speed_factor: f64,
}

/// Kinematic and physical specification for one spawned N-body fragment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FragmentSpec {
    pub pos_au: DVec3,
    pub vel_au_yr: DVec3,
    pub mass_solar: f64,
    pub radius_au: f64,
}

/// Computes `count` (`4..=20`) fragment positions, velocities, masses, and radii around a parent
/// body while conserving total mass and total linear momentum to machine precision.
#[must_use]
pub fn compute_fragment_kinematics(
    parent_pos: DVec3,
    parent_vel: DVec3,
    parent_mass: f64,
    parent_radius: f64,
    count: usize,
    ejection_speed_factor: f64,
    seed: u64,
) -> Vec<FragmentSpec> {
    let n = count.clamp(4, 20);
    let safe_mass = parent_mass.max(1e-12);
    let safe_r = parent_radius.max(1e-6);
    let v_esc = (2.0 * G_ASTRO * safe_mass / safe_r).sqrt();
    let v_eject = (v_esc * ejection_speed_factor.clamp(0.4, 3.0)).clamp(0.02, 12.0);

    // Deterministic mass weights (varying 0.55..=1.55) normalized so sum == parent_mass.
    let mut weights = Vec::with_capacity(n);
    let mut weight_sum = 0.0_f64;
    for i in 0..n {
        let h = seed
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add((i as u64 + 1).wrapping_mul(0xBF58_476D_1CE4_E5B9));
        let frac = ((h >> 11) as f64) / ((1u64 << 53) as f64);
        let w = 0.55 + frac;
        weights.push(w);
        weight_sum += w;
    }

    // Golden-angle Fibonacci sphere directions for isotropic 3D breakup.
    let golden = std::f64::consts::PI * (3.0 - 5.0_f64.sqrt());
    let mut rel_vels = Vec::with_capacity(n);
    let mut dirs = Vec::with_capacity(n);
    let mut masses = Vec::with_capacity(n);
    let mut momentum_sum = DVec3::ZERO;

    for (i, &w) in weights.iter().enumerate() {
        let m_i = safe_mass * (w / weight_sum);
        let y = 1.0 - (2.0 * (i as f64 + 0.5)) / (n as f64);
        let r_xz = (1.0 - y * y).max(0.0).sqrt();
        let theta = golden * (i as f64);
        let dir = DVec3::new(r_xz * theta.cos(), y, r_xz * theta.sin()).normalize_or_zero();
        let dv = dir * (v_eject * (0.75 + 0.5 * (w - 0.55)));
        momentum_sum += dv * m_i;
        masses.push(m_i);
        dirs.push(dir);
        rel_vels.push(dv);
    }

    // Subtract center-of-mass velocity residual so sum(m_i * v_i) == parent_mass * parent_vel.
    let v_cm_correction = momentum_sum / safe_mass;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let m_i = masses.get(i).copied().unwrap_or(safe_mass / n as f64);
        let dir = dirs.get(i).copied().unwrap_or(DVec3::X);
        let dv = rel_vels.get(i).copied().unwrap_or(DVec3::ZERO) - v_cm_correction;
        let r_i = (safe_r * (m_i / safe_mass).cbrt()).max(1e-6);
        let offset = dir * (safe_r * 2.2 + r_i * 1.5);
        out.push(FragmentSpec {
            pos_au: parent_pos + offset,
            vel_au_yr: parent_vel + dv,
            mass_solar: m_i,
            radius_au: r_i,
        });
    }
    out
}

/// Handles [`FragmentBodyEvent`] by shattering the target planet/moon into persistent N-body fragments.
#[allow(
    clippy::too_many_arguments,
    reason = "Fragmentation spawns persistent N-body entities, shockwaves, causal events, and toast alerts"
)]
pub fn handle_fragment_body_events_system(
    mut commands: Commands,
    mut events: MessageReader<FragmentBodyEvent>,
    mut player_state: Option<ResMut<PlayerInteractionState>>,
    mut shockwaves: Option<ResMut<ImpactShockwavePool>>,
    mut toast: Option<ResMut<NotificationToast>>,
    mut causal: Option<ResMut<CausalEventGraph>>,
    timeline: Option<Res<TimelineBranchTree>>,
    sim_time: Option<Res<crate::simulation::resources::SimTime>>,
    targets: Query<(
        &CelestialBody,
        &SimPosition,
        &SimVelocity,
        &Mass,
        &Radius,
        Option<&Composition>,
    )>,
) {
    for ev in events.read() {
        let Ok((body, pos, vel, mass, rad, opt_comp)) = targets.get(ev.target) else {
            continue;
        };
        if body.body_type.is_star_or_remnant() {
            continue;
        }
        let comp = opt_comp.copied().unwrap_or(Composition {
            metal_frac: 0.15,
            silicate_frac: 0.70,
            ice_frac: 0.15,
            organics_frac: 0.0,
            gas_frac: 0.0,
        });
        let epoch_yr = sim_time.as_deref().map_or(0.0, |st| st.elapsed_years);
        let specs = compute_fragment_kinematics(
            pos.0,
            vel.0,
            mass.0,
            rad.0,
            ev.fragment_count,
            ev.ejection_speed_factor,
            ev.target.to_bits() ^ (epoch_yr.to_bits()),
        );

        let mut first_frag = None;
        for (idx, spec) in specs.iter().enumerate() {
            let frag_ent = commands
                .spawn((
                    CelestialBody {
                        name: format!("{} Frag-{}", body.name, idx + 1),
                        body_type: BodyType::Asteroid,
                    },
                    SimPosition(spec.pos_au),
                    SimVelocity(spec.vel_au_yr),
                    SimAcceleration::default(),
                    Mass(spec.mass_solar),
                    Radius(spec.radius_au),
                    Temperature(2100.0),
                    SpinState {
                        rotation_period_hours: 2.5 + (idx as f64) * 1.3,
                        axial_tilt_degrees: ((idx * 41) % 180) as f64,
                        ..Default::default()
                    },
                    comp,
                ))
                .id();
            if first_frag.is_none() {
                first_frag = Some(frag_ent);
            }
        }

        if let Ok(mut cmd) = commands.get_entity(ev.target) {
            cmd.try_despawn();
        }
        if let Some(ref mut ps) = player_state
            && ps.selected_entity == Some(ev.target)
        {
            ps.selected_entity = first_frag;
        }
        if let Some(ref mut pool) = shockwaves {
            pool.shockwaves.push(ImpactShockwave {
                position: pos.0.as_vec3(),
                radius: (rad.0 as f32).max(0.01),
                max_radius: ((rad.0 as f32) * 18.0).clamp(0.08, 2.5),
                timer: 0.0,
                max_timer: 2.2,
                color: Color::srgb(1.0, 0.55, 0.15),
                primary_entity: None,
                local_position: Vec3::ZERO,
            });
        }
        if let Some(ref mut t) = toast {
            t.message = format!(
                "💥 {} shattered into {} self-gravitating N-body fragments!",
                body.name,
                specs.len()
            );
            t.timer = 4.0;
        }
        if let Some(ref mut cg) = causal {
            let branch = timeline
                .as_deref()
                .map_or("Main", |tl| tl.active_branch.as_str());
            cg.record_event(
                epoch_yr,
                branch,
                CausalEventCategory::Impact,
                format!("Planetary Shattering: {}", body.name),
                format!(
                    "{} fragmented into {} N-body debris bodies",
                    body.name,
                    specs.len()
                ),
                body.name.clone(),
                None,
            );
        }
    }
}
