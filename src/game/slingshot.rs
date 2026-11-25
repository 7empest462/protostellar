//! Interactive Orbital Slingshot Launcher system and world spawning.

use bevy::math::DVec3;
use bevy::prelude::*;
use std::f64::consts::PI;

use crate::game::ui::NotificationToast;
use crate::rendering::camera::PanOrbitCamera;
use crate::simulation::components::*;
use crate::simulation::resources::*;
use crate::utils::constants::*;
use crate::utils::math::*;

fn handle_slingshot_hotkeys(
    keyboard: &ButtonInput<KeyCode>,
    slingshot_state: &mut SlingshotState,
    player_state: &mut PlayerInteractionState,
    toast: &mut NotificationToast,
) {
    if keyboard.just_pressed(KeyCode::KeyK) {
        slingshot_state.is_active = !slingshot_state.is_active;
        player_state.active_tool = if slingshot_state.is_active {
            PlayerTool::Slingshot
        } else {
            PlayerTool::Inspect
        };
        toast.message = if slingshot_state.is_active {
            format!(
                "🎯 Slingshot Launcher Active [{} {}] [Click & Drag to Aim | [C] Cycle]",
                slingshot_state.archetype.icon(),
                slingshot_state.archetype.display_name()
            )
        } else {
            "🎯 Slingshot Launcher Closed [K]".to_string()
        };
        toast.timer = 3.5;
        if !slingshot_state.is_active {
            slingshot_state.drag_origin = None;
            slingshot_state.drag_current = None;
            slingshot_state.target_entity = None;
        }
    }

    if slingshot_state.is_active && keyboard.just_pressed(KeyCode::KeyC) {
        slingshot_state.archetype = slingshot_state.archetype.cycle();
        toast.message = format!(
            "🎯 Slingshot Archetype: {} {}",
            slingshot_state.archetype.icon(),
            slingshot_state.archetype.display_name()
        );
        toast.timer = 2.5;
    }
}

fn compute_cursor_plane_coords(
    window: &Window,
    camera: &Camera,
    camera_transform: &GlobalTransform,
    origin: crate::rendering::origin::RenderOrigin,
    plane_sim_y: f64,
) -> Option<DVec3> {
    let cursor_pos = window.cursor_position()?;
    let ray = camera
        .viewport_to_world(camera_transform, cursor_pos)
        .ok()?;
    if ray.direction.y.abs() > 1e-5 {
        let plane_y = (plane_sim_y - origin.0.y) as f32;
        let t = (plane_y - ray.origin.y) / ray.direction.y;
        if t > 0.0 {
            let hit = ray.origin + *ray.direction * t;
            let hit_sim = origin.to_sim(hit);
            Some(DVec3::new(hit_sim.x, plane_sim_y, hit_sim.z))
        } else {
            None
        }
    } else {
        None
    }
}

fn pick_slingshot_body_3d(
    window: &Window,
    camera: &Camera,
    camera_transform: &GlobalTransform,
    origin: crate::rendering::origin::RenderOrigin,
    plane_pt: Option<DVec3>,
    bodies_query: &SlingshotBodiesQuery,
) -> Option<(Entity, DVec3)> {
    let mut nearest_ent: Option<(Entity, DVec3)> = None;
    let mut min_score = 0.35f64;

    let opt_ray = window
        .cursor_position()
        .and_then(|cp| camera.viewport_to_world(camera_transform, cp).ok());

    for (ent, pos, rad, _, _body, _, opt_tf) in bodies_query.iter() {
        let vis_r = opt_tf.map_or(rad.0 as f32 * 1.5, |tf| tf.scale.x * 1.25);
        let hit_radius = f64::from(vis_r).clamp(0.015, 0.35);

        let mut best_d = f64::MAX;
        if let Some(ray) = opt_ray {
            let center_render = origin.to_render(pos.0);
            let to_center = center_render - ray.origin;
            let proj = to_center.dot(*ray.direction);
            if proj > 0.0 {
                let closest = ray.origin + *ray.direction * proj;
                best_d = best_d.min(f64::from(closest.distance(center_render)));
            }
        }
        if let Some(pt) = plane_pt {
            best_d = best_d.min((pos.0 - pt).length());
        }

        if best_d < hit_radius && best_d < min_score {
            min_score = best_d;
            nearest_ent = Some((ent, pos.0));
        }
    }

    nearest_ent
}

type SlingshotBodiesQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimPosition,
        &'static Radius,
        &'static mut SimVelocity,
        &'static CelestialBody,
        &'static Mass,
        Option<&'static Transform>,
    ),
>;

#[allow(
    clippy::too_many_arguments,
    reason = "Slingshot release coordinates impulse or world spawn, camera focus, and energy rebaseline"
)]
fn execute_slingshot_release(
    commands: &mut Commands,
    slingshot_state: &mut SlingshotState,
    bodies_query: &mut SlingshotBodiesQuery,
    pan_orbit_query: &mut Query<&mut PanOrbitCamera>,
    player_state: &mut PlayerInteractionState,
    energy_monitor: Option<&mut EnergyMonitor>,
    star_mass: f64,
    star_pos: DVec3,
    star_vel: DVec3,
    toast: &mut NotificationToast,
) {
    if let (Some(origin), Some(current)) =
        (slingshot_state.drag_origin, slingshot_state.drag_current)
    {
        let delta = current - origin;
        let dist = delta.length();

        if dist >= 0.04 {
            let launch_velocity = delta * slingshot_state.velocity_scale;
            let v_kms = launch_velocity.length() * AU_PER_YR_TO_KM_PER_S;

            if let Some(target_ent) = slingshot_state.target_entity {
                if let Ok((_, _, _, mut vel, body, _, _)) = bodies_query.get_mut(target_ent) {
                    vel.0 += launch_velocity;
                    if let Some(em) = energy_monitor {
                        em.request_rebaseline();
                    }
                    toast.message = format!(
                        "⚡ Slingshot Impulse: {:+.1} km/s applied to {}!",
                        v_kms, body.name
                    );
                    toast.timer = 4.0;
                }
            } else {
                let world_launch_vel = star_vel + launch_velocity;
                let new_ent = spawn_slingshot_world(
                    commands,
                    slingshot_state.archetype,
                    origin,
                    world_launch_vel,
                    star_mass,
                );
                if let Some(em) = energy_monitor {
                    em.request_rebaseline();
                }

                player_state.selected_entity = Some(new_ent);
                if let Ok(mut cam) = pan_orbit_query.single_mut() {
                    cam.target_entity = Some(new_ent);
                }

                let proj_mass = archetype_preset_mass_solar(slingshot_state.archetype);
                let elements = state_vectors_to_orbital_elements(
                    origin - star_pos,
                    launch_velocity,
                    star_mass,
                    proj_mass,
                );
                if let Some(el) = elements {
                    toast.message = format!(
                        "🚀 Launched {}! v={:.1} km/s | a={:.2} AU | e={:.2}",
                        slingshot_state.archetype.display_name(),
                        v_kms,
                        el.semi_major_axis,
                        el.eccentricity
                    );
                } else {
                    toast.message = format!(
                        "🚀 Launched {} into orbit! v={:.1} km/s",
                        slingshot_state.archetype.display_name(),
                        v_kms
                    );
                }
                toast.timer = 5.0;
            }
        } else {
            toast.message = "🎯 Slingshot: Click and drag to set launch velocity!".to_string();
            toast.timer = 2.0;
        }
    }

    slingshot_state.drag_origin = None;
    slingshot_state.drag_current = None;
    slingshot_state.target_entity = None;
}

fn update_slingshot_drag_feedback(
    slingshot_state: &SlingshotState,
    star_pos: DVec3,
    star_vel: DVec3,
    star_mass: f64,
    target_state: Option<(DVec3, f64)>,
    toast: &mut NotificationToast,
) {
    let (Some(origin), Some(current)) = (slingshot_state.drag_origin, slingshot_state.drag_current)
    else {
        return;
    };
    let delta = current - origin;
    if delta.length() < 0.02 {
        return;
    }

    let delta_vel = delta * slingshot_state.velocity_scale;
    let rel_vel = if let Some((existing_vel, _)) = target_state {
        (existing_vel + delta_vel) - star_vel
    } else {
        delta_vel
    };
    let v_au_yr = delta_vel.length();
    let v_kms = v_au_yr * AU_PER_YR_TO_KM_PER_S;
    let rel_pos = origin - star_pos;

    let proj_mass = target_state.map_or_else(
        || archetype_preset_mass_solar(slingshot_state.archetype),
        |(_, m)| m,
    );
    if let Some(el) = state_vectors_to_orbital_elements(rel_pos, rel_vel, star_mass, proj_mass) {
        let (status, icon) = if el.eccentricity >= 1.0 {
            ("Hyperbolic Escape", "🚀")
        } else if el.periapsis <= 0.006 {
            ("STELLAR COLLISION WARNING", "💥")
        } else if el.eccentricity < 0.10 {
            ("CIRCULAR ORBIT", "✨")
        } else {
            ("Bound Orbit", "🪐")
        };

        toast.message = format!(
            "🎯 Slingshot [{}]: Speed: {:.1} km/s ({:.2} AU/yr) | a={:.2} AU, e={:.2} [{} {}]",
            slingshot_state.archetype.display_name(),
            v_kms,
            v_au_yr,
            el.semi_major_axis,
            el.eccentricity,
            status,
            icon,
        );
    } else {
        toast.message = format!(
            "🎯 Slingshot [{}]: Speed: {:.1} km/s ({:.2} AU/yr)",
            slingshot_state.archetype.display_name(),
            v_kms,
            v_au_yr,
        );
    }
    toast.timer = 0.25;
}

#[allow(
    clippy::too_many_arguments,
    reason = "Tracks moving target origin and updates live HUD drag feedback"
)]
fn update_active_slingshot_drag(
    window: &Window,
    camera: &Camera,
    camera_transform: &GlobalTransform,
    origin: crate::rendering::origin::RenderOrigin,
    slingshot_state: &mut SlingshotState,
    bodies_query: &SlingshotBodiesQuery,
    star_pos: DVec3,
    star_vel: DVec3,
    star_mass: f64,
    toast: &mut NotificationToast,
) {
    let mut active_plane_y = star_pos.y;
    if let Some(target_ent) = slingshot_state.target_entity {
        if let Ok((_, live_pos, ..)) = bodies_query.get(target_ent) {
            if let (Some(prev_orig), Some(prev_curr)) =
                (slingshot_state.drag_origin, slingshot_state.drag_current)
            {
                let aim_delta = prev_curr - prev_orig;
                slingshot_state.drag_origin = Some(live_pos.0);
                slingshot_state.drag_current = Some(live_pos.0 + aim_delta);
            } else {
                slingshot_state.drag_origin = Some(live_pos.0);
            }
            active_plane_y = live_pos.0.y;
        } else {
            slingshot_state.target_entity = None;
        }
    } else if let Some(orig) = slingshot_state.drag_origin {
        active_plane_y = orig.y;
    }

    if let Some(plane_pt) =
        compute_cursor_plane_coords(window, camera, camera_transform, origin, active_plane_y)
    {
        slingshot_state.drag_current = Some(plane_pt);
    }
    let target_state = slingshot_state
        .target_entity
        .and_then(|ent| bodies_query.get(ent).ok().map(|t| (t.3.0, t.5.0)));
    update_slingshot_drag_feedback(
        slingshot_state,
        star_pos,
        star_vel,
        star_mass,
        target_state,
        toast,
    );
}

/// System that handles interactive orbital slingshot clicks, aiming drag vector, and launching.
#[allow(
    deprecated,
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Bevy system query dispatches across window, cameras, bodies, and slingshot state"
)]
pub fn handle_slingshot_input(
    mut commands: Commands,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    window_query: Query<&Window>,
    camera_query: Query<(&Camera, &GlobalTransform), With<PanOrbitCamera>>,
    mut pan_orbit_query: Query<&mut PanOrbitCamera>,
    mut slingshot_state: ResMut<SlingshotState>,
    mut player_state: ResMut<PlayerInteractionState>,
    disk_params: Res<DiskParameters>,
    mut toast: ResMut<NotificationToast>,
    ui_interaction_query: crate::rendering::camera_picking::UiInteractionStateQuery,
    ui_nodes_query: crate::rendering::camera_picking::UiPickingNodesQuery,
    mut star_and_bodies: ParamSet<(
        Query<(&SimPosition, &SimVelocity), With<CentralStar>>,
        SlingshotBodiesQuery,
    )>,
    (opt_origin, opt_energy_monitor, focus, editable_query): (
        Option<Res<crate::rendering::origin::RenderOrigin>>,
        Option<ResMut<EnergyMonitor>>,
        Option<Res<bevy::input_focus::InputFocus>>,
        Query<(), With<bevy::text::EditableText>>,
    ),
) {
    if crate::game::ui::widgets::is_text_input_focused(focus.as_deref(), &editable_query) {
        return;
    }

    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let mut opt_energy_monitor = opt_energy_monitor;
    handle_slingshot_hotkeys(
        &keyboard,
        &mut slingshot_state,
        &mut player_state,
        &mut toast,
    );

    if !slingshot_state.is_active {
        return;
    }

    let Ok(window) = window_query.single() else {
        return;
    };
    let Ok((camera, camera_transform)) = camera_query.single() else {
        return;
    };

    let cursor_over_ui = window.cursor_position().is_some_and(|cursor_pos| {
        crate::rendering::camera_picking::is_cursor_over_active_ui(
            window,
            cursor_pos,
            &ui_interaction_query,
            &ui_nodes_query,
            None,
        )
    });

    let (star_pos, star_vel) = star_and_bodies
        .p0()
        .iter()
        .next()
        .map_or((DVec3::ZERO, DVec3::ZERO), |(p, v)| (p.0, v.0));
    let mut bodies_query = star_and_bodies.p1();
    let ecliptic_plane_coords =
        compute_cursor_plane_coords(window, camera, camera_transform, origin, star_pos.y);

    // 1. Mouse down: Start drag (3D ray-sphere pick supports inclined bodies + ecliptic plane fallback)
    if mouse_buttons.just_pressed(MouseButton::Left) && !cursor_over_ui {
        if let Some((target_ent, target_pos)) = pick_slingshot_body_3d(
            window,
            camera,
            camera_transform,
            origin,
            ecliptic_plane_coords,
            &bodies_query,
        ) {
            slingshot_state.target_entity = Some(target_ent);
            slingshot_state.drag_origin = Some(target_pos);
            let target_plane_pt =
                compute_cursor_plane_coords(window, camera, camera_transform, origin, target_pos.y)
                    .unwrap_or(target_pos);
            slingshot_state.drag_current = Some(target_plane_pt);
        } else if let Some(plane_pt) = ecliptic_plane_coords {
            slingshot_state.target_entity = None;
            slingshot_state.drag_origin = Some(plane_pt);
            slingshot_state.drag_current = Some(plane_pt);
        }
    }

    // 2. Mouse dragging: keep target origin locked onto moving planets at TimeWarp > 1
    if mouse_buttons.pressed(MouseButton::Left) && slingshot_state.drag_origin.is_some() {
        update_active_slingshot_drag(
            window,
            camera,
            camera_transform,
            origin,
            &mut slingshot_state,
            &bodies_query,
            star_pos,
            star_vel,
            disk_params.central_star_mass,
            &mut toast,
        );
    }

    // 3. Mouse released: execute launch or impulse
    if mouse_buttons.just_released(MouseButton::Left) {
        let star_mass = disk_params.central_star_mass;
        execute_slingshot_release(
            &mut commands,
            &mut slingshot_state,
            &mut bodies_query,
            &mut pan_orbit_query,
            &mut player_state,
            opt_energy_monitor.as_deref_mut(),
            star_mass,
            star_pos,
            star_vel,
            &mut toast,
        );
    }
}

struct SlingshotWorldConfig {
    name: String,
    body_type: BodyType,
    mass_solar: f64,
    comp: Composition,
    temp_k: f64,
    has_tail: bool,
}

pub fn archetype_preset_mass_solar(archetype: SlingshotArchetype) -> f64 {
    archetype_preset(archetype).mass_solar
}

fn archetype_preset(archetype: SlingshotArchetype) -> SlingshotWorldConfig {
    match archetype {
        SlingshotArchetype::Asteroid => SlingshotWorldConfig {
            name: "Slingshot Asteroid".to_string(),
            body_type: BodyType::Asteroid,
            mass_solar: 1.5e-8 * EARTH_MASS_SOLAR,
            comp: Composition {
                silicate_frac: 0.70,
                ice_frac: 0.10,
                metal_frac: 0.20,
                organics_frac: 0.0,
                gas_frac: 0.0,
            },
            temp_k: 180.0,
            has_tail: false,
        },
        SlingshotArchetype::Comet => SlingshotWorldConfig {
            name: "Slingshot Comet".to_string(),
            body_type: BodyType::Comet,
            mass_solar: 2.0e-9 * EARTH_MASS_SOLAR,
            comp: Composition {
                silicate_frac: 0.15,
                ice_frac: 0.80,
                metal_frac: 0.05,
                organics_frac: 0.0,
                gas_frac: 0.0,
            },
            temp_k: 120.0,
            has_tail: true,
        },
        SlingshotArchetype::TerrestrialPlanet => SlingshotWorldConfig {
            name: "Slingshot Terrestrial World".to_string(),
            body_type: BodyType::TerrestrialPlanet,
            mass_solar: 1.0 * EARTH_MASS_SOLAR,
            comp: Composition {
                silicate_frac: 0.67,
                ice_frac: 0.01,
                metal_frac: 0.32,
                organics_frac: 0.0,
                gas_frac: 0.0,
            },
            temp_k: 288.0,
            has_tail: false,
        },
        SlingshotArchetype::WaterWorld => SlingshotWorldConfig {
            name: "Slingshot Ocean World".to_string(),
            body_type: BodyType::SuperEarth,
            mass_solar: 2.2 * EARTH_MASS_SOLAR,
            comp: Composition {
                silicate_frac: 0.25,
                ice_frac: 0.70,
                metal_frac: 0.05,
                organics_frac: 0.0,
                gas_frac: 0.0,
            },
            temp_k: 275.0,
            has_tail: false,
        },
        SlingshotArchetype::GasGiant => SlingshotWorldConfig {
            name: "Slingshot Gas Giant".to_string(),
            body_type: BodyType::GasGiant,
            mass_solar: 1.0 * JUPITER_MASS_SOLAR,
            comp: Composition {
                silicate_frac: 0.03,
                ice_frac: 0.02,
                metal_frac: 0.01,
                organics_frac: 0.0,
                gas_frac: 0.94,
            },
            temp_k: 165.0,
            has_tail: false,
        },
        SlingshotArchetype::RoguePlanet => SlingshotWorldConfig {
            name: "Slingshot Rogue Invader".to_string(),
            body_type: BodyType::GasGiant,
            mass_solar: 3.0 * JUPITER_MASS_SOLAR,
            comp: Composition {
                silicate_frac: 0.02,
                ice_frac: 0.02,
                metal_frac: 0.01,
                organics_frac: 0.0,
                gas_frac: 0.95,
            },
            temp_k: 95.0,
            has_tail: false,
        },
    }
}

fn create_slingshot_differentiation(
    mass_solar: f64,
    radius_au: f64,
    temp_k: f64,
    comp: &Composition,
) -> InternalDifferentiation {
    InternalDifferentiation {
        is_differentiated: mass_solar >= 0.01 * EARTH_MASS_SOLAR,
        differentiation_fraction: 0.85,
        core_radius_au: radius_au * 0.40,
        mantle_radius_au: radius_au * 0.88,
        crust_thickness_au: radius_au * 0.08,
        ocean_ice_thickness_au: if comp.ice_frac > 0.2 {
            radius_au * 0.05
        } else {
            0.0
        },
        core_temp_k: temp_k * 3.5,
        magnetic_field_gauss: if comp.metal_frac > 0.15 { 0.4 } else { 0.02 },
        has_theia_llsvp: false,
        llsvp_density_contrast: 0.0,
    }
}

/// Spawns a new celestial body according to the chosen Slingshot archetype.
pub fn spawn_slingshot_world(
    commands: &mut Commands,
    archetype: SlingshotArchetype,
    pos: DVec3,
    vel: DVec3,
    _star_mass: f64,
) -> Entity {
    let cfg = archetype_preset(archetype);
    let avg_density = cfg.comp.average_density();
    let radius_au = ((3.0 * cfg.mass_solar / avg_density) / (4.0 * PI))
        .cbrt()
        .max(EARTH_RADIUS_AU * 0.15);

    let diff = create_slingshot_differentiation(cfg.mass_solar, radius_au, cfg.temp_k, &cfg.comp);

    let mut entity_cmds = commands.spawn((
        SimPosition(pos),
        SimVelocity(vel),
        SimAcceleration(DVec3::ZERO),
        Mass(cfg.mass_solar),
        Radius(radius_au),
        Temperature(cfg.temp_k),
        cfg.comp,
        CelestialBody {
            body_type: cfg.body_type,
            name: cfg.name,
        },
        diff,
        SpinState {
            spin_vector: DVec3::new(0.0, 1e-12, 0.0),
            rotation_period_hours: 24.0,
            axial_tilt_degrees: 15.0,
        },
        VolatileInventory {
            delivered_water_m_earth: if cfg.comp.ice_frac > 0.1 { 1.0 } else { 0.0 },
            ocean_coverage_frac: if cfg.body_type == BodyType::Comet {
                0.0
            } else if cfg.comp.ice_frac > 0.3 {
                0.85
            } else {
                0.0
            },
            atmospheric_pressure_bar: if cfg.body_type == BodyType::Comet {
                0.0
            } else if cfg.comp.gas_frac > 0.1 {
                50.0
            } else {
                1.0
            },
            cometary_impact_count: u32::from(cfg.has_tail),
        },
        PlanetaryClimate {
            surface_temperature_k: cfg.temp_k as f32,
            equilibrium_temperature_k: cfg.temp_k as f32,
            greenhouse_delta_k: 20.0,
            albedo: 0.30,
            ice_coverage_frac: if cfg.temp_k < 260.0 { 0.6 } else { 0.1 },
            cloud_coverage_frac: if cfg.body_type == BodyType::Comet {
                0.0
            } else {
                0.4
            },
            climate_regime: if cfg.comp.gas_frac > 0.4 {
                ClimateRegime::GasGiantEnvelope
            } else if cfg.temp_k < 260.0 {
                ClimateRegime::SnowballIceAge
            } else {
                ClimateRegime::TemperateHabitable
            },
            polar_ice_cap_latitude_deg: if cfg.temp_k < 260.0 { 35.0 } else { 75.0 },
        },
        BiosphereState::default(),
        ElectromagneticFieldState {
            magnetic_field_gauss: if cfg.comp.metal_frac > 0.15 {
                0.5
            } else {
                0.05
            },
            rotation_period_sec: 24.0 * 3600.0,
            magnetic_inclination_rad: 0.15,
            jet_length_au: 0.0,
            synchrotron_intensity: 0.0,
        },
    ));

    if cfg.has_tail {
        entity_cmds.insert(AtmosphericEscapeTail {
            loss_rate_m_earth_per_myr: 0.05,
            tail_length_au: 0.35,
            ion_color: Color::srgba(0.25, 0.90, 1.0, 0.85),
            is_active: true,
        });
    }

    entity_cmds.id()
}
