//! Target world selection and Tab cycling (including spacecraft and Ark colony vessels).

use bevy::math::DVec3;
use bevy::prelude::*;

use crate::game::ui::types::SystemWorld;
use crate::rendering::camera::PanOrbitCamera;
use crate::simulation::components::{CelestialBody, SimPosition, celestial::BodyType};
use crate::simulation::probes::SpaceProbe;
use crate::simulation::resources::{PlayerInteractionState, SimulationConfig};
use crate::utils::constants::EARTH_MASS_SOLAR;

use super::body_tools::SelectedBodyQuery;

pub type ProbeNavQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static CelestialBody,
        &'static SimPosition,
        &'static SpaceProbe,
    ),
    Without<PanOrbitCamera>,
>;

fn focus_tab_selected_target(
    target: &SystemWorld,
    is_probe: bool,
    probe_pos: Option<DVec3>,
    min_orbit_r: f32,
    config: &SimulationConfig,
    show_atmospheres: bool,
    camera_query: &mut Query<(&Transform, &mut PanOrbitCamera)>,
    selected_query: &SelectedBodyQuery,
) {
    let Ok((_, mut cam)) = camera_query.single_mut() else {
        return;
    };
    if is_probe {
        let visual_r = config.calc_visual_radius_for_type(target.radius_au, target.body_type);
        let frame_r = 0.015f32.max(config.calc_camera_framing_radius(visual_r));
        if let Some(pos_au) = probe_pos {
            cam.initiate_target_transition_au(target.entity, pos_au, frame_r);
        } else {
            cam.surface_horizon_mode = false;
            cam.target_entity = Some(target.entity);
            cam.target_radius = frame_r;
        }
        return;
    }

    let item_ok = selected_query.get(target.entity).ok();
    let frame_r = if target.body_type == BodyType::BlackHole && target.mass_solar > 1_000_000.0 {
        100_000.0
    } else if target.name.starts_with("🚀") || target.radius_au <= 1e-11 {
        let visual_r = config.calc_visual_radius_for_type(target.radius_au, target.body_type);
        0.015f32.max(config.calc_camera_framing_radius(visual_r))
    } else if let Some(ref item) = item_ok {
        crate::rendering::bodies::transforms::compute_close_view_camera_framing_radius(
            target.radius_au,
            target.body_type,
            target.mass_solar,
            Some(item.6),
            item.8,
            show_atmospheres,
            target.distance_au as f32,
            min_orbit_r,
            config,
        )
    } else {
        crate::rendering::bodies::transforms::compute_close_camera_framing_radius(
            target.radius_au,
            target.body_type,
            target.distance_au as f32,
            min_orbit_r,
            config,
        )
    };
    if let Some(item) = item_ok {
        cam.initiate_target_transition_au(target.entity, item.4.0, frame_r);
    } else {
        cam.surface_horizon_mode = false;
        cam.target_entity = Some(target.entity);
        cam.target_radius = frame_r;
    }
}

#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Tab cycling coordinates world and spacecraft queries with camera framing"
)]
pub fn handle_tab_selection(
    keyboard: &ButtonInput<KeyCode>,
    config: &SimulationConfig,
    player_state: &mut PlayerInteractionState,
    toast: &mut crate::game::ui::NotificationToast,
    camera_query: &mut Query<(&Transform, &mut PanOrbitCamera)>,
    selected_query: &SelectedBodyQuery,
    probes_query: &ProbeNavQuery,
) {
    if !keyboard.just_pressed(KeyCode::Tab) {
        return;
    }
    let mut worlds = crate::game::ui::collect_sorted_system_worlds(
        selected_query
            .iter()
            .map(|item| (item.0, item.7, item.4, item.1, item.2, item.12)),
        false,
    );
    crate::game::ui::world_list::stabilize_worlds_with_satellites(&mut worlds, |ent| {
        let item = selected_query.get(ent).ok()?;
        let sat = item.13?;
        let parent_item = selected_query.get(sat.parent).ok()?;
        parent_item
            .4
            .0
            .is_finite()
            .then_some((parent_item.4.0.length(), sat.semi_major_axis_au))
    });
    let mut probe_entries: Vec<(Entity, String, BodyType, DVec3)> = probes_query
        .iter()
        .map(|(e, b, p, _)| (e, b.name.clone(), b.body_type, p.0))
        .collect();
    probe_entries.sort_by(|a, b| a.1.cmp(&b.1));
    for (p_ent, p_name, p_type, p_pos) in &probe_entries {
        let idx = worlds.len();
        worlds.push(SystemWorld {
            entity: *p_ent,
            name: p_name.clone(),
            body_type: *p_type,
            is_central_star: false,
            distance_au: if p_pos.is_finite() {
                p_pos.length()
            } else {
                0.0
            },
            mass_solar: 0.0,
            radius_au: 1.0e-11,
            index: idx,
        });
    }
    if worlds.is_empty() {
        return;
    }

    let shift = keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
    let len = worlds.len();
    let next_idx = if let Some(curr) = player_state.selected_entity {
        worlds.iter().position(|w| w.entity == curr).map_or(
            usize::from(!shift && len > 1),
            |curr_idx| {
                if shift {
                    (curr_idx + len - 1) % len
                } else {
                    (curr_idx + 1) % len
                }
            },
        )
    } else if shift {
        len - 1
    } else {
        0
    };

    let Some(target) = worlds.get(next_idx) else {
        return;
    };
    let star_count = worlds
        .iter()
        .filter(|w| w.is_central_star || w.body_type.is_star_or_remnant())
        .count();
    let min_orbit_r = if star_count == 1 {
        let min_d = worlds
            .iter()
            .filter(|w| w.mass_solar > 0.0)
            .map(|w| w.distance_au as f32)
            .filter(|&d| d > 0.001)
            .fold(f32::MAX, f32::min);
        if min_d < f32::MAX { min_d } else { 1.0 }
    } else {
        1.0
    };

    let probe_pos = probe_entries
        .iter()
        .find(|(e, ..)| *e == target.entity)
        .map(|(_, _, _, p)| *p);
    let is_probe = probe_pos.is_some();

    player_state.selected_entity = Some(target.entity);
    focus_tab_selected_target(
        target,
        is_probe,
        probe_pos,
        min_orbit_r,
        config,
        player_state.show_atmospheres(),
        camera_query,
        selected_query,
    );

    if is_probe {
        toast.message = format!(
            ">> TARGET: 🚀 {} ({:.2} AU)",
            target.name, target.distance_au
        );
    } else {
        let m_str = if target.mass_solar >= 0.01 {
            format!("{:.2} M☉", target.mass_solar)
        } else {
            format!("{:.2} M⊕", target.mass_solar / EARTH_MASS_SOLAR)
        };
        let icon = if target.is_central_star || target.body_type.is_star_or_remnant() {
            "☀️"
        } else if target.body_type == BodyType::GasGiant {
            "🪐"
        } else {
            "🌍"
        };
        toast.message = format!(
            ">> TARGET: {} {} ({:.3} AU) | Mass: {}",
            icon, target.name, target.distance_au, m_str
        );
    }
    toast.timer = 4.0;
}
