//! Supernova core-collapse explosions, high-velocity matter ejecta, and planetary nebulae.

use bevy::prelude::*;

use crate::rendering::bodies::VisualAssets;
use crate::rendering::effects::remnants::{PersistentRemnantPool, PersistentSupernovaRemnant};
use crate::rendering::materials::{SupernovaMaterial, SupernovaUniforms};
use crate::rendering::particle_swarm::ParticleSwarmData;
use crate::simulation::components::*;
use crate::simulation::resources::SimTime;

/// Classification of stellar death explosion mechanisms based on initial mass and degeneracy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Reflect)]
pub enum SupernovaType {
    /// Type II core-collapse (8 - 25 M☉): violent iron collapse leaving a Pulsar / Neutron Star
    TypeII,
    /// Hypernova / Collapsar (≥ 25 M☉): extreme energetic detonation leaving a Black Hole
    Hypernova,
    /// Type Ia thermonuclear detonation (> 1.44 M☉ White Dwarf): complete disruption
    TypeIa,
    /// Gentle thermal envelope shedding (0.5 - 8 M☉): multi-layer nebula leaving a White Dwarf
    PlanetaryNebula,
    /// Cataclysmic Little Red Dot hydrogen cocoon blowout into a naked Supermassive Quasar
    QuasarBlowout,
}

/// Chemical and physical layer of expanding stellar ejecta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EjectaLayer {
    /// Inner radioactive Nickel-56 / Cobalt / Iron clumps (golden-amber radioactive glow)
    CoreNickelIron,
    /// Intermediate burning mantle: Oxygen, Silicon, Sulfur (intense [O III] cyan/emerald)
    MantleOxygenSilicon,
    /// Outer fast hydrogen-rich envelope (H-alpha crimson / ruby)
    OuterEnvelopeHydrogen,
    /// Relativistic polar shock cone for Hypernovas (sapphire / violet)
    RelativisticJetBreakout,
}

/// A discrete 3D clump of matter ejected at thousands of km/s from the dying star.
#[derive(Debug, Clone)]
pub struct SupernovaEjectaFragment {
    /// Current 3D position in AU
    pub pos: Vec3,
    /// Expansion velocity in AU/sec
    pub vel: Vec3,
    /// Clump size in AU
    pub scale: f32,
    /// Current temperature in Kelvin
    pub temp_k: f32,
    /// Composition layer
    pub layer: EjectaLayer,
    /// Turbulent seed for procedural Raylegh-Taylor curling
    pub seed: f32,
}

/// An active expanding supernova or planetary nebula explosion instance.
#[derive(Debug, Clone)]
pub struct SupernovaExplosionInstance {
    pub star_entity: Entity,
    pub center: Vec3,
    pub explosion_type: SupernovaType,
    pub blast_speed_au_s: f32,
    pub initial_radius_au: f32,
    pub current_radius_au: f32,
    pub max_radius_au: f32,
    pub ejecta_mass_solar: f32,
    pub metals_mass_solar: f32,
    pub remnant_type: BodyType,
    pub timer: f32,
    pub max_timer: f32,
    pub flash_intensity: f32,
    pub fragments: Vec<SupernovaEjectaFragment>,
}

/// Pool resource managing active supernova explosions, matter ejection, and shockwaves.
#[derive(Resource, Default)]
pub struct SupernovaDebrisPool {
    pub explosions: Vec<SupernovaExplosionInstance>,
    pub handled_entities: rustc_hash::FxHashSet<Entity>,
}

impl SupernovaDebrisPool {
    /// Helper to clear tracking when loading a new scenario.
    pub fn clear(&mut self) {
        self.explosions.clear();
        self.handled_entities.clear();
    }
}

fn determine_supernova_type(
    initial_mass: f64,
    remnant_mass: f64,
    remnant_type: BodyType,
) -> SupernovaType {
    if remnant_mass <= 1e-6 {
        // Complete zero-remnant thermonuclear unbinding (double-degenerate Type Ia supernova).
        SupernovaType::TypeIa
    } else if remnant_type == BodyType::WhiteDwarf {
        SupernovaType::PlanetaryNebula
    } else if initial_mass >= 25.0 || remnant_type == BodyType::BlackHole {
        SupernovaType::Hypernova
    } else if remnant_type == BodyType::Pulsar || remnant_type == BodyType::NeutronStar {
        if initial_mass < 2.0 {
            SupernovaType::TypeIa
        } else {
            SupernovaType::TypeII
        }
    } else {
        SupernovaType::TypeII
    }
}

fn spawn_ejecta_fragments(
    explosion_type: SupernovaType,
    speed_au_s: f32,
    center: Vec3,
    spawn_radius: f32,
) -> Vec<SupernovaEjectaFragment> {
    let n_fragments = match explosion_type {
        SupernovaType::QuasarBlowout => 240,
        SupernovaType::Hypernova => 160,
        SupernovaType::TypeII => 128,
        SupernovaType::TypeIa => 96,
        SupernovaType::PlanetaryNebula => 72,
    };

    let mut fragments = Vec::with_capacity(n_fragments);

    for i in 0..n_fragments {
        let u = (i as f32 + 0.5) / n_fragments as f32;
        let theta = (u * 2.0 - 1.0).asin();
        let golden_angle = 2.399_963_2; // Golden ratio * 2 * PI
        let phi = (i as f32) * golden_angle;

        let base_dir = Vec3::new(
            theta.cos() * phi.cos(),
            theta.sin(),
            theta.cos() * phi.sin(),
        );

        let seed = (i as f32 * 17.3).fract();
        let speed_var = 0.55 + 0.90 * seed;
        let mut fragment_speed = speed_au_s * speed_var;

        let is_polar_jet_type = matches!(
            explosion_type,
            SupernovaType::Hypernova | SupernovaType::QuasarBlowout
        );
        let layer = if is_polar_jet_type && base_dir.y.abs() > 0.72 {
            fragment_speed *= if explosion_type == SupernovaType::QuasarBlowout {
                1.85
            } else {
                1.45
            };
            EjectaLayer::RelativisticJetBreakout
        } else if (0..n_fragments / 4).contains(&i) {
            EjectaLayer::CoreNickelIron
        } else if (n_fragments / 4..n_fragments * 2 / 3).contains(&i) {
            EjectaLayer::MantleOxygenSilicon
        } else {
            EjectaLayer::OuterEnvelopeHydrogen
        };

        let temp_k = match layer {
            EjectaLayer::RelativisticJetBreakout => 250_000.0,
            EjectaLayer::CoreNickelIron => 120_000.0,
            EjectaLayer::MantleOxygenSilicon => 65_000.0,
            EjectaLayer::OuterEnvelopeHydrogen => 35_000.0,
        };

        let scale = match explosion_type {
            SupernovaType::QuasarBlowout => 0.45 + seed * 0.95,
            SupernovaType::Hypernova => 0.18 + seed * 0.25,
            SupernovaType::TypeII => 0.12 + seed * 0.18,
            SupernovaType::TypeIa => 0.10 + seed * 0.15,
            SupernovaType::PlanetaryNebula => 0.08 + seed * 0.12,
        };

        fragments.push(SupernovaEjectaFragment {
            pos: center + base_dir * spawn_radius.max(0.1),
            vel: base_dir * fragment_speed,
            scale,
            temp_k,
            layer,
            seed,
        });
    }

    fragments
}

/// Spawns a cataclysmic multi-layer Quasar Blowout detonation expanding directly from the
/// rendered visual radius of a Little Red Dot hydrogen cocoon.
pub fn trigger_quasar_blowout_explosion(
    pool: &mut SupernovaDebrisPool,
    star_entity: Entity,
    center: Vec3,
    cocoon_mass_solar: f64,
    bh_mass_solar: f64,
    initial_visual_radius: f32,
) {
    let start_r = initial_visual_radius.max(1.77);
    let blast_speed_au_s = 48.0;
    let max_radius_au = 270.0;
    let max_timer = 11.0;
    let fragments = spawn_ejecta_fragments(
        SupernovaType::QuasarBlowout,
        blast_speed_au_s,
        center,
        start_r,
    );
    let ejecta_m = cocoon_mass_solar.max(1_000.0) as f32;
    let metals_m = (bh_mass_solar.max(100.0) * 0.02) as f32;

    pool.explosions.push(SupernovaExplosionInstance {
        star_entity,
        center,
        explosion_type: SupernovaType::QuasarBlowout,
        blast_speed_au_s,
        initial_radius_au: start_r,
        current_radius_au: start_r,
        max_radius_au,
        ejecta_mass_solar: ejecta_m,
        metals_mass_solar: metals_m,
        remnant_type: BodyType::BlackHole,
        timer: 0.0,
        max_timer,
        flash_intensity: 1.0,
        fragments,
    });
    pool.handled_entities.insert(star_entity);
}

/// Spawns a new visual and physical supernova explosion instance.
pub fn trigger_supernova_explosion(
    pool: &mut SupernovaDebrisPool,
    star_entity: Entity,
    center: Vec3,
    initial_mass: f64,
    remnant_mass: f64,
    remnant_type: BodyType,
    ejected_metals_solar: f64,
) {
    let explosion_type = determine_supernova_type(initial_mass, remnant_mass, remnant_type);

    let (blast_speed_au_s, max_radius_au, max_timer, prompt_breakout_au) = match explosion_type {
        SupernovaType::QuasarBlowout => (48.0, 270.0, 11.0, 1.77),
        SupernovaType::Hypernova => (75.0, 150.0, 3.0, 1.0),
        SupernovaType::TypeII => (45.0, 110.0, 2.5, 0.8),
        SupernovaType::TypeIa => (35.0, 95.0, 2.0, 0.4),
        SupernovaType::PlanetaryNebula => (4.5, 45.0, 4.0, 0.2),
    };

    let fragments = spawn_ejecta_fragments(explosion_type, blast_speed_au_s, center, 0.1);
    let ejecta_m = (initial_mass - remnant_mass).max(0.1) as f32;
    let metals_m = if ejected_metals_solar > 0.0 {
        ejected_metals_solar as f32
    } else {
        ejecta_m * 0.25
    };

    pool.explosions.push(SupernovaExplosionInstance {
        star_entity,
        center,
        explosion_type,
        blast_speed_au_s,
        initial_radius_au: prompt_breakout_au,
        current_radius_au: prompt_breakout_au,
        max_radius_au,
        ejecta_mass_solar: ejecta_m,
        metals_mass_solar: metals_m,
        remnant_type,
        timer: 0.0,
        max_timer,
        flash_intensity: 1.0,
        fragments,
    });
    pool.handled_entities.insert(star_entity);
}

fn apply_scenario_explosion_scale(
    pool: &mut SupernovaDebrisPool,
    preset: Option<crate::simulation::scenarios::ScenarioPreset>,
) {
    use crate::simulation::scenarios::ScenarioPreset;
    let Some(exp) = pool.explosions.last_mut() else {
        return;
    };
    match preset {
        Some(ScenarioPreset::MolecularCloudCluster) => {
            let (scaled_blast_speed, scaled_max_r) = match exp.explosion_type {
                SupernovaType::QuasarBlowout => (28.0, 45.0),
                SupernovaType::Hypernova => (16.0, 24.0),
                SupernovaType::TypeII => (12.0, 18.0),
                SupernovaType::TypeIa => (9.0, 14.0),
                SupernovaType::PlanetaryNebula => (3.0, 8.0),
            };
            exp.blast_speed_au_s = scaled_blast_speed;
            exp.max_radius_au = scaled_max_r;
        }
        Some(ScenarioPreset::BinaryWhiteDwarfTypeIa)
            if exp.explosion_type == SupernovaType::TypeIa =>
        {
            // Scale thermonuclear shockwave to compact double-degenerate binary framing (~0.00055 AU)
            exp.initial_radius_au = 6.0e-5;
            exp.current_radius_au = 6.0e-5;
            exp.blast_speed_au_s = 0.00045;
            exp.max_radius_au = 0.0018;
            exp.max_timer = 5.0;
            for frag in &mut exp.fragments {
                frag.pos = exp.center;
                frag.vel = frag.vel.normalize_or_zero() * 0.00038;
                frag.scale = 1.6e-5;
            }
        }
        _ => {}
    }
}

/// Updates expanding ejecta fragments, applies interstellar drag, and blows away circumstellar matter.
#[allow(clippy::type_complexity, reason = "Supernova System Queries")]
pub fn update_supernova_explosions(
    time: Res<Time>,
    _sim_time: Option<Res<SimTime>>,
    mut pool: ResMut<SupernovaDebrisPool>,
    mut supernova_events: MessageReader<SupernovaEvent>,
    star_query: Query<(
        Entity,
        &SimPosition,
        &Mass,
        &CelestialBody,
        Option<&StellarEvolutionState>,
        Option<&BlackHoleStarState>,
        Option<&Transform>,
    )>,
    mut bodies_query: Query<(
        Entity,
        &SimPosition,
        &mut SimVelocity,
        &mut Temperature,
        &CelestialBody,
        Option<&mut AtmosphericEscapeTail>,
    )>,
    mut swarm: Option<ResMut<ParticleSwarmData>>,
    mut remnant_pool: Option<ResMut<crate::rendering::effects::remnants::PersistentRemnantPool>>,
    mut commands: Commands,
    scenario_state: Option<Res<crate::simulation::scenarios::ActiveScenarioState>>,
) {
    let dt = time.delta_secs();
    let active_preset = scenario_state.as_deref().map(|s| s.current_preset);
    let is_gmc =
        active_preset == Some(crate::simulation::scenarios::ScenarioPreset::MolecularCloudCluster);

    // 1. Ingest SupernovaEvents
    for ev in supernova_events.read() {
        let center = star_query
            .get(ev.star_entity)
            .map_or(Vec3::ZERO, |(_, pos, ..)| {
                Vec3::new(pos.0.x as f32, pos.0.y as f32, pos.0.z as f32)
            });

        trigger_supernova_explosion(
            &mut pool,
            ev.star_entity,
            center,
            ev.initial_mass_solar,
            ev.remnant_mass_solar,
            ev.remnant_type,
            ev.ejected_metals_solar,
        );
        apply_scenario_explosion_scale(&mut pool, active_preset);
    }

    // 2. Fallback check for stars entering SupernovaExplosion/PlanetaryNebulaEjection or LRD Quasar Blowout
    for (entity, pos, mass, _body, opt_evo, opt_bhs, opt_tf) in star_query.iter() {
        if let Some(bhs) = opt_bhs
            && bhs.is_blown_out
            && !pool.handled_entities.contains(&entity)
        {
            let center = Vec3::new(pos.0.x as f32, pos.0.y as f32, pos.0.z as f32);
            let initial_vis_r = opt_tf.map_or(1.77, |tf| tf.scale.x).max(1.77);
            trigger_quasar_blowout_explosion(
                &mut pool,
                entity,
                center,
                bhs.cocoon_mass_solar.max(50_000.0),
                bhs.black_hole_mass_solar,
                initial_vis_r,
            );
            continue;
        }
        if let Some(evo) = opt_evo {
            let is_detonating = matches!(
                evo.phase,
                StellarEvolutionPhase::SupernovaExplosion
                    | StellarEvolutionPhase::PlanetaryNebulaEjection
            );
            if is_detonating && !pool.handled_entities.contains(&entity) {
                let center = Vec3::new(pos.0.x as f32, pos.0.y as f32, pos.0.z as f32);
                let remnant = if mass.0 >= 25.0 {
                    BodyType::BlackHole
                } else if mass.0 >= 8.0 {
                    BodyType::Pulsar
                } else {
                    BodyType::WhiteDwarf
                };
                let remnant_m = if mass.0 >= 25.0 {
                    3.5
                } else if mass.0 >= 8.0 {
                    1.44
                } else {
                    0.55
                };
                let metals = (mass.0 - remnant_m).max(0.1) * 0.25;
                trigger_supernova_explosion(
                    &mut pool, entity, center, mass.0, remnant_m, remnant, metals,
                );
                apply_scenario_explosion_scale(&mut pool, active_preset);
            }
        }
    }

    // 3. Advance explosion shockwaves, ejecta, and blast waves
    for exp in &mut pool.explosions {
        advance_explosion_kinematics(exp, dt);

        if let Some(ref mut swarm_data) = swarm {
            apply_swarm_blast(exp, swarm_data, dt);
        }

        apply_celestial_blast(exp, &mut bodies_query, &mut commands, dt);
    }

    // Hand off completed explosions to persistent interstellar remnants
    if let Some(ref mut r_pool) = remnant_pool {
        for exp in &pool.explosions {
            if exp.timer >= exp.max_timer {
                let has_pwn = matches!(exp.remnant_type, BodyType::Pulsar | BodyType::Magnetar);
                crate::rendering::effects::remnants::spawn_remnant_from_explosion(
                    r_pool, exp, has_pwn, is_gmc,
                );
            }
        }
    }

    // Retain active explosions
    pool.explosions.retain(|exp| exp.timer < exp.max_timer);
}

fn advance_explosion_kinematics(exp: &mut SupernovaExplosionInstance, dt: f32) {
    exp.timer += dt;
    let progress = (exp.timer / exp.max_timer).clamp(0.0, 1.0);

    if exp.explosion_type == SupernovaType::QuasarBlowout {
        // Two-act detonation: 0..0.45s violent superheating crack-swell, then relativistic blast wave
        let breakout_t = 0.45_f32;
        if exp.timer < breakout_t {
            let u = (exp.timer / breakout_t).clamp(0.0, 1.0);
            exp.flash_intensity = (0.45 + 0.55 * u * u).clamp(0.0, 1.0);
            exp.current_radius_au = exp.initial_radius_au * (1.0 + 0.85 * u * u);
        } else {
            let post_t = exp.timer - breakout_t;
            exp.flash_intensity = (-2.1 * post_t).exp();
            let p_blast = (post_t / (exp.max_timer - breakout_t).max(0.1)).clamp(0.0, 1.0);
            let r_breakout = exp.initial_radius_au * 1.85;
            exp.current_radius_au =
                r_breakout + (exp.max_radius_au - r_breakout) * p_blast.powf(0.72);
        }
    } else {
        // Flash decays sharply in the first second
        exp.flash_intensity = (-3.5 * exp.timer).exp();

        // Expanding blast radius from initial breakout radius (r ~ t^0.65).
        // Respects compact binary scaling (e.g. Type Ia max_radius_au ~ 0.014 AU) while preserving
        // prompt 1.8 AU breakout for full-scale core-collapse supernovae.
        let min_breakout = exp.initial_radius_au.max(1e-6);
        let max_breakout = 1.8_f32.min(exp.max_radius_au * 0.25).max(min_breakout);
        let prompt_breakout_au = (exp.max_radius_au * 0.08).clamp(min_breakout, max_breakout);
        let blast_progress = progress.powf(0.65);
        exp.current_radius_au =
            prompt_breakout_au + (exp.max_radius_au - prompt_breakout_au) * blast_progress;
    }

    for frag in &mut exp.fragments {
        // Apply Rayleigh-Taylor curling turbulence
        let curl = Vec3::new(
            (frag.seed * 10.0 + exp.timer * 2.0).sin() * 0.15,
            (frag.seed * 7.0 + exp.timer * 2.0).cos() * 0.15,
            (frag.seed * 13.0 + exp.timer * 2.0).sin() * 0.15,
        );
        frag.pos += (frag.vel + curl * frag.vel.length() * 0.25) * dt;

        // Deceleration from interstellar medium resistance
        frag.vel *= 1.0 - (0.04 * dt).min(0.2);

        // Thermal cooling
        frag.temp_k = (frag.temp_k * (1.0 - 0.25 * dt)).max(120.0);
    }
}

fn apply_swarm_blast(
    exp: &SupernovaExplosionInstance,
    swarm_data: &mut ParticleSwarmData,
    dt: f32,
) {
    let r_shock = exp.current_radius_au;
    let r_prev = if exp.timer <= dt * 2.0 + 0.1 {
        0.0
    } else {
        (exp.current_radius_au - exp.blast_speed_au_s * dt.max(0.016)).max(0.0)
    };

    for i in 0..swarm_data.count {
        let Some(&[px, py, pz]) = swarm_data.positions.get(i) else {
            continue;
        };
        let dist = (px * px + py * py + pz * pz).sqrt();

        if dist >= r_prev && dist <= r_shock + 2.5 {
            let dir_x = if dist > 0.001 { px / dist } else { 1.0 };
            let dir_z = if dist > 0.001 { pz / dist } else { 0.0 };
            let kick = if exp.explosion_type == SupernovaType::QuasarBlowout {
                28.0
            } else {
                15.0
            };
            if let Some(vel) = swarm_data.velocities.get_mut(i) {
                vel[0] += dir_x * kick;
                vel[2] += dir_z * kick;
            }
            if let Some(temp) = swarm_data.temperatures.get_mut(i) {
                *temp = if exp.explosion_type == SupernovaType::QuasarBlowout {
                    8500.0
                } else {
                    4500.0
                };
            }
            if let Some(comp) = swarm_data.compositions.get_mut(i) {
                comp.ice_frac = 0.0;
            }
            if let Some(col) = swarm_data.colors.get_mut(i) {
                *col = if exp.explosion_type == SupernovaType::QuasarBlowout {
                    [1.0, 0.72, 0.35, 0.98]
                } else {
                    [1.0, 0.65, 0.25, 0.95]
                };
            }
        }
    }
    swarm_data.is_dirty = true;
}

#[allow(clippy::type_complexity, reason = "Celestial Blast Query")]
fn apply_celestial_blast(
    exp: &SupernovaExplosionInstance,
    bodies_query: &mut Query<(
        Entity,
        &SimPosition,
        &mut SimVelocity,
        &mut Temperature,
        &CelestialBody,
        Option<&mut AtmosphericEscapeTail>,
    )>,
    commands: &mut Commands,
    dt: f32,
) {
    let center_dvec = exp.center.as_dvec3();
    let r_shock = f64::from(exp.current_radius_au);
    let r_prev = if exp.timer <= dt * 2.0 + 0.1 {
        0.0
    } else {
        f64::from((exp.current_radius_au - exp.blast_speed_au_s * dt.max(0.016)).max(0.0))
    };

    for (b_ent, b_pos, mut b_vel, mut b_temp, b_body, mut opt_tail) in bodies_query.iter_mut() {
        if b_ent == exp.star_entity {
            continue;
        }
        let rel_pos = b_pos.0 - center_dvec;
        let dist = rel_pos.length();

        if dist <= r_shock {
            // Vaporize small asteroids within inner 2.0 AU of core collapse
            if dist < 2.0 && matches!(b_body.body_type, BodyType::Asteroid | BodyType::Comet) {
                if let Ok(mut cmd) = commands.get_entity(b_ent) {
                    cmd.try_despawn();
                }
                continue;
            }

            // Blast outward momentum impulse: delivered once as the shock front sweeps past the body
            if dist >= r_prev {
                let impulse_mag = (0.05 / dist.max(0.5)).min(0.2);
                b_vel.0 += rel_pos.normalize_or_zero() * impulse_mag;
            }

            // Superheat planet surface
            let heating_boost = (5000.0 / (dist * dist).max(0.2)).clamp(100.0, 8000.0);
            b_temp.0 = b_temp.0.max(heating_boost);

            // Push atmospheric ablation tail pointing away from the remnant
            if let Some(ref mut tail) = opt_tail {
                tail.is_active = true;
                tail.tail_length_au = (2.5 / dist.sqrt()).clamp(0.5, 4.0) as f32;
                tail.loss_rate_m_earth_per_myr = 15.0;
                tail.ion_color = Color::srgba(1.0, 0.45, 0.20, 0.90);
            } else if !b_body.body_type.is_star_or_remnant()
                && let Ok(mut cmd) = commands.get_entity(b_ent)
            {
                cmd.insert(AtmosphericEscapeTail {
                    loss_rate_m_earth_per_myr: 15.0,
                    tail_length_au: 2.0,
                    ion_color: Color::srgba(1.0, 0.45, 0.20, 0.90),
                    is_active: true,
                });
            }
        }
    }
}

/// Renders prompt core fireball, expanding filamentary ejecta clumps, and supersonic shock boundaries.
pub fn draw_supernova_explosions(
    gizmos: &mut Gizmos,
    pool: &SupernovaDebrisPool,
    origin: crate::rendering::origin::RenderOrigin,
) {
    for exp in &pool.explosions {
        let p = (exp.timer / exp.max_timer).clamp(0.0, 1.0);
        let alpha = (1.0 - p).clamp(0.0, 1.0);
        let is_quasar_blowout = exp.explosion_type == SupernovaType::QuasarBlowout;
        let center = origin.shift_vec3(exp.center);

        // 1. Prompt Core Detonation Flash (Shock Breakout Fireball)
        // QuasarBlowout renders real 3D multi-shell volumetric WGSL meshes + HDR shards instead of wireframe cages.
        if !is_quasar_blowout && exp.flash_intensity > 0.01 {
            let max_flash = (exp.max_radius_au * 0.08).clamp(1e-5, 2.5);
            let flash_r = (exp.timer * max_flash * 2.2).min(max_flash);
            gizmos.sphere(
                Isometry3d::from_translation(center),
                flash_r,
                Color::srgba(1.0, 1.0, 1.0, exp.flash_intensity * 0.95),
            );
            gizmos.sphere(
                Isometry3d::from_translation(center),
                flash_r * 1.8,
                Color::srgba(0.5, 0.85, 1.0, exp.flash_intensity * 0.60),
            );
        }

        // 2. Supersonic Forward Shockwave Shell
        if !is_quasar_blowout {
            let shock_col = match exp.explosion_type {
                SupernovaType::QuasarBlowout => Color::srgba(1.0, 0.42, 0.22, alpha * 0.85),
                SupernovaType::Hypernova => Color::srgba(0.85, 0.45, 1.0, alpha * 0.85),
                SupernovaType::TypeII => Color::srgba(0.40, 0.90, 1.0, alpha * 0.75),
                SupernovaType::TypeIa => Color::srgba(1.0, 0.95, 0.80, alpha * 0.80),
                SupernovaType::PlanetaryNebula => Color::srgba(0.25, 0.95, 0.75, alpha * 0.70),
            };

            gizmos.circle(
                Isometry3d::new(center, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                exp.current_radius_au,
                shock_col,
            );
            gizmos.circle(
                Isometry3d::new(center, Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                exp.current_radius_au * 0.95,
                Color::srgba(
                    shock_col.to_srgba().red,
                    shock_col.to_srgba().green,
                    shock_col.to_srgba().blue,
                    alpha * 0.45,
                ),
            );
        }

        // 3. 3D Filamentary Matter Ejecta Knots and Streamers
        for frag in &exp.fragments {
            let frag_pos = origin.shift_vec3(frag.pos);
            let knot_col = match frag.layer {
                EjectaLayer::RelativisticJetBreakout => Color::srgba(0.65, 0.35, 1.0, alpha * 0.95),
                EjectaLayer::CoreNickelIron => Color::srgba(1.0, 0.75, 0.20, alpha * 0.90),
                EjectaLayer::MantleOxygenSilicon => Color::srgba(0.15, 0.95, 0.85, alpha * 0.85),
                EjectaLayer::OuterEnvelopeHydrogen => Color::srgba(0.95, 0.25, 0.30, alpha * 0.80),
            };

            if !is_quasar_blowout {
                // Glowing ejecta knot
                gizmos.sphere(Isometry3d::from_translation(frag_pos), frag.scale, knot_col);
            }

            // Streamer trail connecting ejecta knot back toward center (Rayleigh-Taylor finger)
            let streak_mult = if is_quasar_blowout { 12.0 } else { 6.0 };
            let tail_len = (frag_pos - center).length().min(frag.scale * streak_mult);
            let trail_dir = (center - frag_pos).normalize_or_zero();
            let trail_end = frag_pos + trail_dir * tail_len;

            let trail_col = Color::srgba(
                knot_col.to_srgba().red,
                knot_col.to_srgba().green,
                knot_col.to_srgba().blue,
                alpha * if is_quasar_blowout { 0.62 } else { 0.40 },
            );
            gizmos.line(frag_pos, trail_end, trail_col);
        }
    }
}

/// Component marking an instantiated 3D volumetric supernova shock shell entity.
#[derive(Component, Debug, Clone, Copy)]
pub struct SupernovaVisualShell {
    pub star_entity: Entity,
}

fn supernova_explosion_uniforms(
    exp: &SupernovaExplosionInstance,
    render_center: Vec3,
) -> (SupernovaUniforms, f32) {
    let asphericity = match exp.explosion_type {
        SupernovaType::QuasarBlowout => 0.65,
        SupernovaType::Hypernova => 0.45,
        SupernovaType::TypeII => 0.15,
        SupernovaType::TypeIa => 0.05,
        SupernovaType::PlanetaryNebula => 0.25,
    };

    let type_id = match exp.explosion_type {
        SupernovaType::TypeII => 0.0,
        SupernovaType::Hypernova => 1.0,
        SupernovaType::TypeIa => 2.0,
        SupernovaType::PlanetaryNebula => 3.0,
        SupernovaType::QuasarBlowout => 4.0,
    };

    let (core_color, mantle_color, envelope_color, jet_color) =
        if exp.explosion_type == SupernovaType::QuasarBlowout {
            (
                Vec4::new(1.55, 0.92, 0.30, 1.0),
                Vec4::new(0.20, 0.95, 1.15, 0.90),
                Vec4::new(1.25, 0.18, 0.08, 0.95),
                Vec4::new(0.45, 0.72, 1.65, 1.0),
            )
        } else {
            (
                Vec4::new(1.0, 0.75, 0.20, 1.0),
                Vec4::new(0.15, 0.95, 0.85, 0.85),
                Vec4::new(0.95, 0.25, 0.30, 0.80),
                Vec4::new(0.65, 0.35, 1.0, 0.95),
            )
        };

    let uniforms = SupernovaUniforms {
        params: Vec4::new(
            exp.timer,
            exp.max_timer,
            exp.current_radius_au,
            exp.blast_speed_au_s,
        ),
        core_params: Vec4::new(exp.flash_intensity, type_id, exp.ejecta_mass_solar, 1.0),
        center_and_asphericity: Vec4::new(
            render_center.x,
            render_center.y,
            render_center.z,
            asphericity,
        ),
        core_color,
        mantle_color,
        envelope_color,
        jet_color,
    };

    let scale_r = exp.current_radius_au.max(1e-6);
    (uniforms, scale_r)
}

fn persistent_remnant_uniforms(
    rem: &PersistentSupernovaRemnant,
    render_center: Vec3,
) -> (SupernovaUniforms, f32) {
    let asphericity = match rem.remnant_type {
        SupernovaType::QuasarBlowout => 0.65,
        SupernovaType::Hypernova => 0.45,
        SupernovaType::TypeII => 0.15,
        SupernovaType::TypeIa => 0.05,
        SupernovaType::PlanetaryNebula => 0.25,
    };

    let type_id = match rem.remnant_type {
        SupernovaType::TypeII => 0.0,
        SupernovaType::Hypernova => 1.0,
        SupernovaType::TypeIa => 2.0,
        SupernovaType::PlanetaryNebula => 3.0,
        SupernovaType::QuasarBlowout => 4.0,
    };

    let core_color = if rem.has_pwn {
        Vec4::new(0.30, 0.85, 1.0, 1.0)
    } else {
        Vec4::new(1.0, 0.75, 0.20, 1.0)
    };

    let uniforms = SupernovaUniforms {
        params: Vec4::new(
            rem.age_years as f32,
            rem.max_age_years as f32,
            rem.current_radius_au,
            rem.expansion_rate_au_yr,
        ),
        core_params: Vec4::new(0.0, type_id, 2.0, rem.opacity),
        center_and_asphericity: Vec4::new(
            render_center.x,
            render_center.y,
            render_center.z,
            asphericity,
        ),
        core_color,
        mantle_color: Vec4::new(0.15, 0.95, 0.85, 0.85),
        envelope_color: Vec4::new(0.95, 0.25, 0.30, 0.80),
        jet_color: Vec4::new(0.65, 0.35, 1.0, 0.95),
    };

    let scale_r = rem.current_radius_au.max(1e-6);
    (uniforms, scale_r)
}

#[allow(
    clippy::too_many_arguments,
    reason = "Visual shell upsert requires ECS commands, asset pools, materials, and transform parameters"
)]
fn upsert_supernova_visual_shell(
    commands: &mut Commands,
    assets: &VisualAssets,
    materials: &mut Assets<SupernovaMaterial>,
    existing_shells: &mut rustc_hash::FxHashMap<
        Entity,
        (Entity, Mut<'_, Transform>, Handle<SupernovaMaterial>),
    >,
    star_entity: Entity,
    center: Vec3,
    scale_r: f32,
    uniforms: SupernovaUniforms,
) {
    if let Some(&mut (_, ref mut trans, ref mat_handle)) = existing_shells.get_mut(&star_entity) {
        if trans.translation != center {
            trans.translation = center;
        }
        let target_scale = Vec3::splat(scale_r);
        if trans.scale != target_scale {
            trans.scale = target_scale;
        }

        if let Some(mat) = materials.get(mat_handle)
            && mat.uniforms != uniforms
            && let Some(mut mat_mut) = materials.get_mut(mat_handle)
        {
            mat_mut.uniforms = uniforms;
        }
    } else {
        let mat_handle = materials.add(SupernovaMaterial { uniforms });

        commands.spawn((
            SupernovaVisualShell { star_entity },
            Mesh3d(assets.star_mesh.clone()),
            MeshMaterial3d(mat_handle),
            Transform::from_translation(center).with_scale(Vec3::splat(scale_r)),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ));
    }
}

/// Synchronizes 3D volumetric supernova blast wave meshes and custom WGSL shader uniforms.
#[allow(clippy::type_complexity, reason = "Supernova Visual Sync Query")]
pub fn sync_supernova_visuals(
    mut commands: Commands,
    pool: Res<SupernovaDebrisPool>,
    remnant_pool: Option<Res<PersistentRemnantPool>>,
    visual_assets: Option<Res<VisualAssets>>,
    sn_materials: Option<ResMut<Assets<SupernovaMaterial>>>,
    mut shell_query: Query<(
        Entity,
        &SupernovaVisualShell,
        &mut Transform,
        &MeshMaterial3d<SupernovaMaterial>,
    )>,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
) {
    let (Some(assets), Some(mut materials)) = (visual_assets, sn_materials) else {
        return;
    };
    let origin = opt_origin.as_deref().copied().unwrap_or_default();

    let mut existing_shells: rustc_hash::FxHashMap<
        Entity,
        (Entity, Mut<'_, Transform>, Handle<SupernovaMaterial>),
    > = rustc_hash::FxHashMap::default();

    for (e, shell, trans, mat) in shell_query.iter_mut() {
        existing_shells.insert(shell.star_entity, (e, trans, mat.0.clone()));
    }

    let mut active_stars: rustc_hash::FxHashSet<Entity> = rustc_hash::FxHashSet::default();

    for exp in &pool.explosions {
        active_stars.insert(exp.star_entity);
        let center = origin.shift_vec3(exp.center);
        let (uniforms, scale_r) = supernova_explosion_uniforms(exp, center);
        upsert_supernova_visual_shell(
            &mut commands,
            &assets,
            &mut materials,
            &mut existing_shells,
            exp.star_entity,
            center,
            scale_r,
            uniforms,
        );
    }

    if let Some(ref rem_pool) = remnant_pool {
        for rem in &rem_pool.remnants {
            if rem.opacity <= 0.005 {
                continue;
            }
            active_stars.insert(rem.star_entity);
            let center = origin.shift_vec3(rem.center);
            let (uniforms, scale_r) = persistent_remnant_uniforms(rem, center);
            upsert_supernova_visual_shell(
                &mut commands,
                &assets,
                &mut materials,
                &mut existing_shells,
                rem.star_entity,
                center,
                scale_r,
                uniforms,
            );
        }
    }

    // Despawn visual shells for explosions and remnants that completed
    for (star_ent, (e, _, _)) in existing_shells {
        if !active_stars.contains(&star_ent)
            && let Ok(mut cmd) = commands.get_entity(e)
        {
            cmd.try_despawn();
        }
    }
}
