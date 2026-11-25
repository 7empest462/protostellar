//! Celestial body selection and quick bar filter actions.

use bevy::math::DVec3;
use bevy::prelude::*;

use crate::rendering::camera::PanOrbitCamera;
use crate::simulation::components::*;
use crate::simulation::resources::*;
use crate::utils::constants::EARTH_MASS_SOLAR;

use super::super::types::*;

fn compute_selected_query_min_orbit(selected_query: &SelectedWorldQuery) -> (Vec3, f32) {
    let mut star_pos = Vec3::ZERO;
    let mut star_mass = -1.0_f64;
    let mut star_count = 0_usize;
    for (_, m, _, p, _, _, b, s, ..) in selected_query.iter() {
        if s.is_some() || b.body_type.is_star_or_remnant() {
            star_count += 1;
            if m.0 > star_mass {
                star_mass = m.0;
                star_pos = Vec3::new(p.x as f32, p.y as f32, p.z as f32);
            }
        }
    }
    if star_count != 1 {
        return (star_pos, 1.0);
    }
    let mut min_r = f32::MAX;
    for (_, _, _, p, ..) in selected_query.iter() {
        let pv = Vec3::new(p.x as f32, p.y as f32, p.z as f32);
        let dist = (pv - star_pos).length();
        if dist > 0.001 && dist < min_r {
            min_r = dist;
        }
    }
    (star_pos, if min_r < f32::MAX { min_r } else { 1.0 })
}

#[allow(clippy::too_many_arguments, reason = "UI camera framing helper")]
fn focus_camera_on_target(
    cam: &mut PanOrbitCamera,
    pos: DVec3,
    radius: f64,
    mass: f64,
    comp: &Composition,
    show_atmospheres: bool,
    body_type: BodyType,
    config: &SimulationConfig,
    entity: Entity,
    star_pos: Vec3,
    min_orbit_r: f32,
) {
    let target_vec = Vec3::new(pos.x as f32, pos.y as f32, pos.z as f32);
    let frame_r = if radius <= 1e-11 {
        let visual_r = config.calc_visual_radius_for_type(radius, body_type);
        0.015f32.max(config.calc_camera_framing_radius(visual_r))
    } else {
        crate::rendering::bodies::transforms::compute_close_view_camera_framing_radius(
            radius,
            body_type,
            mass,
            Some(comp),
            None,
            show_atmospheres,
            (target_vec - star_pos).length(),
            min_orbit_r,
            config,
        )
    };
    cam.initiate_target_transition_au(entity, pos, frame_r);
}

#[allow(clippy::too_many_arguments, reason = "UI body selection helper")]
fn select_and_toast_body(
    entity: Entity,
    body_name: &str,
    body_type: BodyType,
    radius: f64,
    pos: DVec3,
    mass: f64,
    comp: &Composition,
    is_star: bool,
    dist: f64,
    player_state: &mut PlayerInteractionState,
    camera_query: &mut Query<&mut PanOrbitCamera>,
    config: &SimulationConfig,
    toast: &mut NotificationToast,
    star_pos: Vec3,
    min_orbit_r: f32,
) {
    player_state.selected_entity = Some(entity);
    player_state.just_selected_via_ui = true;
    let show_atmospheres = player_state.show_atmospheres();
    if let Ok(mut cam) = camera_query.single_mut() {
        focus_camera_on_target(
            &mut cam,
            pos,
            radius,
            mass,
            comp,
            show_atmospheres,
            body_type,
            config,
            entity,
            star_pos,
            min_orbit_r,
        );
    }

    let icon = if is_star {
        "☀️"
    } else if body_type == BodyType::GasGiant {
        "🪐"
    } else if body_type == BodyType::IceGiant {
        "❄️"
    } else if crate::utils::math::contains_any_ignore_ascii_case(
        body_name,
        &["earth", "habitable", "1e", "1f", "1g"],
    ) {
        "🌍"
    } else {
        "🪨"
    };

    let m_str = if mass >= 0.01 {
        format!("{mass:.2} M☉")
    } else {
        format!("{:.2} M⊕", mass / EARTH_MASS_SOLAR)
    };

    toast.message = if is_star {
        format!("{icon} Selected: {body_name} (Central Star) | Mass: {m_str}")
    } else {
        format!("{icon} Selected: {body_name} ({dist:.2} AU) | Mass: {m_str}")
    };
    toast.timer = 3.5;
}

fn cycle_target_body(
    selected_query: &SelectedWorldQuery,
    sat_diff_query: &Query<
        (Option<&SatelliteOf>, Option<&mut InternalDifferentiation>),
        Without<PanOrbitCamera>,
    >,
    player_state: &mut PlayerInteractionState,
    camera_query: &mut Query<&mut PanOrbitCamera>,
    config: &SimulationConfig,
    toast: &mut NotificationToast,
) {
    let mut worlds = collect_sorted_system_worlds(
        selected_query
            .iter()
            .map(|(e, m, r, p, _v, _c, b, s, ..)| (e, b, p, m, r, s)),
        false,
    );
    crate::game::ui::world_list::stabilize_worlds_with_satellites(&mut worlds, |ent| {
        let sat = sat_diff_query.get(ent).ok()?.0?;
        let parent_item = selected_query.get(sat.parent).ok()?;
        parent_item
            .3
            .0
            .is_finite()
            .then_some((parent_item.3.0.length(), sat.semi_major_axis_au))
    });

    if worlds.is_empty() {
        return;
    }

    let next_index = if let Some(current_ent) = player_state.selected_entity {
        worlds
            .iter()
            .position(|w| w.entity == current_ent)
            .map_or(0, |idx| (idx + 1) % worlds.len())
    } else {
        0
    };

    let Some(target) = worlds.get(next_index) else {
        return;
    };
    player_state.selected_entity = Some(target.entity);

    if let Ok(item) = selected_query.get(target.entity) {
        let pos = item.3.0;
        let mass = item.1.0;
        let comp = *item.5;
        let (star_pos, min_orbit_r) = compute_selected_query_min_orbit(selected_query);
        let show_atmo = player_state.show_atmospheres();
        if let Ok(mut cam) = camera_query.single_mut() {
            focus_camera_on_target(
                &mut cam,
                pos,
                target.radius_au,
                mass,
                &comp,
                show_atmo,
                target.body_type,
                config,
                target.entity,
                star_pos,
                min_orbit_r,
            );
        }
    }

    let icon = if target.is_central_star {
        "☀️"
    } else if target.body_type == BodyType::GasGiant {
        "🪐"
    } else if target.body_type == BodyType::IceGiant {
        "❄️"
    } else {
        "🪨"
    };

    let m_str = if target.mass_solar >= 0.01 {
        format!("{:.2} M☉", target.mass_solar)
    } else {
        format!("{:.2} M⊕", target.mass_solar / EARTH_MASS_SOLAR)
    };

    toast.message = format!(
        ">> TARGET: {} {} ({:.3} AU) | Mass: {}",
        icon, target.name, target.distance_au, m_str
    );
    toast.timer = 4.0;
}

fn select_star_target(
    selected_query: &SelectedWorldQuery,
    player_state: &mut PlayerInteractionState,
    camera_query: &mut Query<&mut PanOrbitCamera>,
    config: &SimulationConfig,
    toast: &mut NotificationToast,
) {
    let worlds = collect_sorted_system_worlds(
        selected_query
            .iter()
            .map(|(e, m, r, p, _v, _c, b, s, ..)| (e, b, p, m, r, s)),
        false,
    );
    if let Some(target) = worlds.first() {
        player_state.selected_entity = Some(target.entity);
        player_state.just_selected_via_ui = true;
        let show_atmo = player_state.show_atmospheres();
        if let Ok(item) = selected_query.get(target.entity) {
            let pos = item.3.0;
            let mass = item.1.0;
            let comp = *item.5;
            let (star_pos, min_orbit_r) = compute_selected_query_min_orbit(selected_query);
            if let Ok(mut cam) = camera_query.single_mut() {
                focus_camera_on_target(
                    &mut cam,
                    pos,
                    target.radius_au,
                    mass,
                    &comp,
                    show_atmo,
                    target.body_type,
                    config,
                    target.entity,
                    star_pos,
                    min_orbit_r,
                );
            }
        }
        toast.message = format!("☀️ Selected: {} (Central Star)", target.name);
        toast.timer = 3.5;
    }
}

fn select_entity_from_query(
    entity: Entity,
    selected_query: &SelectedWorldQuery,
    player_state: &mut PlayerInteractionState,
    camera_query: &mut Query<&mut PanOrbitCamera>,
    config: &SimulationConfig,
    toast: &mut NotificationToast,
) -> bool {
    let Ok(item) = selected_query.get(entity) else {
        return false;
    };
    let body_name = item.6.name.clone();
    let body_type = item.6.body_type;
    let radius = item.2.0;
    let pos = item.3.0;
    let mass = item.1.0;
    let comp = *item.5;
    let is_star = item.7.is_some() || body_type.is_star_or_remnant();
    let dist = if pos.is_finite() { pos.length() } else { 0.0 };
    let (star_pos, min_orbit_r) = compute_selected_query_min_orbit(selected_query);

    select_and_toast_body(
        entity,
        &body_name,
        body_type,
        radius,
        pos,
        mass,
        &comp,
        is_star,
        dist,
        player_state,
        camera_query,
        config,
        toast,
        star_pos,
        min_orbit_r,
    );
    true
}

#[allow(
    clippy::too_many_arguments,
    reason = "Selection action dispatch coordinates worlds, satellites, camera, and quick-bar"
)]
pub fn handle_selection_action(
    action: &UiButtonAction,
    player_state: &mut PlayerInteractionState,
    camera_query: &mut Query<&mut PanOrbitCamera>,
    selected_query: &SelectedWorldQuery,
    sat_diff_query: &Query<
        (Option<&SatelliteOf>, Option<&mut InternalDifferentiation>),
        Without<PanOrbitCamera>,
    >,
    config: &SimulationConfig,
    toast: &mut NotificationToast,
    quick_bar_state: &mut QuickBarState,
) -> bool {
    match action {
        UiButtonAction::JumpToEvent(opt_ent) => {
            let jumped = opt_ent.is_some_and(|entity| {
                select_entity_from_query(
                    entity,
                    selected_query,
                    player_state,
                    camera_query,
                    config,
                    toast,
                )
            });
            if !jumped {
                select_star_target(selected_query, player_state, camera_query, config, toast);
                toast.message =
                    "📡 Event body absorbed or dissipated — framing central system".to_string();
                toast.timer = 3.5;
            }
            true
        }
        UiButtonAction::SelectEntity(target_ent) => {
            select_entity_from_query(
                *target_ent,
                selected_query,
                player_state,
                camera_query,
                config,
                toast,
            );
            true
        }
        UiButtonAction::SelectStar => {
            select_star_target(selected_query, player_state, camera_query, config, toast);
            true
        }
        UiButtonAction::SelectMercury => {
            select_planetary_target(
                selected_query,
                player_state,
                camera_query,
                config,
                toast,
                "mercury",
                "ceres",
            );
            true
        }
        UiButtonAction::SelectEarth => {
            select_planetary_target(
                selected_query,
                player_state,
                camera_query,
                config,
                toast,
                "earth",
                "trappist-1e",
            );
            true
        }
        UiButtonAction::SelectJupiter => {
            select_planetary_target(
                selected_query,
                player_state,
                camera_query,
                config,
                toast,
                "jupiter",
                "gas",
            );
            true
        }
        UiButtonAction::SelectKuiper => {
            select_kuiper_target(selected_query, player_state, camera_query, config, toast);
            true
        }
        UiButtonAction::CycleTarget => {
            cycle_target_body(
                selected_query,
                sat_diff_query,
                player_state,
                camera_query,
                config,
                toast,
            );
            true
        }
        UiButtonAction::SelectEpochTargetPlanet(planet) => {
            let (primary, fallback) = match planet {
                crate::simulation::geology::types::EpochTargetPlanet::Earth => {
                    ("earth", "proto-earth")
                }
                crate::simulation::geology::types::EpochTargetPlanet::Mars => {
                    ("mars", "proto-mars")
                }
                crate::simulation::geology::types::EpochTargetPlanet::Venus => {
                    ("venus", "proto-venus")
                }
            };
            select_planetary_target(
                selected_query,
                player_state,
                camera_query,
                config,
                toast,
                primary,
                fallback,
            );
            true
        }
        _ => handle_quick_bar_action(action, quick_bar_state, toast),
    }
}

fn handle_quick_bar_action(
    action: &UiButtonAction,
    quick_bar_state: &mut QuickBarState,
    toast: &mut NotificationToast,
) -> bool {
    match action {
        UiButtonAction::ToggleMinimizeQuickBar => {
            quick_bar_state.is_minimized = !quick_bar_state.is_minimized;
            toast.message = if quick_bar_state.is_minimized {
                "🗕 Body Bar Minimized (Press [H] or click to Expand)".to_string()
            } else {
                "🗖 Body Bar Expanded".to_string()
            };
            toast.timer = 3.0;
            true
        }
        UiButtonAction::ToggleListSortMode => {
            quick_bar_state.sort_by_mass = !quick_bar_state.sort_by_mass;
            toast.message = if quick_bar_state.sort_by_mass {
                "⚖️ List Sorting: By Mass (Descending)".to_string()
            } else {
                "📏 List Sorting: By Distance (Ascending)".to_string()
            };
            toast.timer = 3.0;
            true
        }
        UiButtonAction::ToggleMinorBodies => {
            quick_bar_state.show_minor_bodies = !quick_bar_state.show_minor_bodies;
            toast.message = if quick_bar_state.show_minor_bodies {
                "☄️ Showing Asteroids & Comets by Belt".to_string()
            } else {
                "🪐 Showing Major Worlds Only".to_string()
            };
            toast.timer = 3.0;
            true
        }
        UiButtonAction::ToggleBelt(zone) => {
            let is_now_expanded = if quick_bar_state.expanded_belts.contains(zone) {
                quick_bar_state.expanded_belts.remove(zone);
                false
            } else {
                quick_bar_state.expanded_belts.insert(*zone);
                true
            };
            toast.message = if is_now_expanded {
                format!("{} {}: Expanded", zone.icon(), zone.short_name())
            } else {
                format!("{} {}: Contracted", zone.icon(), zone.short_name())
            };
            toast.timer = 2.5;
            true
        }
        UiButtonAction::ExpandAllBelts => {
            for zone in BeltZone::all() {
                quick_bar_state.expanded_belts.insert(*zone);
            }
            toast.message = "☄️ All Astronomical Belts Expanded".to_string();
            toast.timer = 2.5;
            true
        }
        UiButtonAction::CollapseAllBelts => {
            quick_bar_state.expanded_belts.clear();
            toast.message = "☄️ All Astronomical Belts Contracted".to_string();
            toast.timer = 2.5;
            true
        }
        UiButtonAction::ToggleEmbryos => {
            quick_bar_state.show_embryos = !quick_bar_state.show_embryos;
            toast.message = if quick_bar_state.show_embryos {
                "🌱 Showing Protoplanetary Embryos".to_string()
            } else {
                "🌱 Hiding Protoplanetary Embryos".to_string()
            };
            toast.timer = 3.0;
            true
        }
        UiButtonAction::ToggleQuickBarFilter => {
            quick_bar_state.show_filter = !quick_bar_state.show_filter;
            toast.message = if quick_bar_state.show_filter {
                "🔍 Body search filter shown".to_string()
            } else {
                "🔍 Body search filter hidden".to_string()
            };
            toast.timer = 2.0;
            true
        }
        UiButtonAction::ToggleQuickBarWrap => {
            quick_bar_state.wrap_rows = !quick_bar_state.wrap_rows;
            toast.message = if quick_bar_state.wrap_rows {
                "⊞ Body Bar: Multi-row wrap enabled".to_string()
            } else {
                "▬ Body Bar: Compact single-row strip".to_string()
            };
            toast.timer = 2.5;
            true
        }
        UiButtonAction::ScrollQuickBarLeft => {
            quick_bar_state.pending_scroll_delta_x -= 220.0;
            true
        }
        UiButtonAction::ScrollQuickBarRight => {
            quick_bar_state.pending_scroll_delta_x += 220.0;
            true
        }
        _ => false,
    }
}

fn select_planetary_target(
    selected_query: &SelectedWorldQuery,
    player_state: &mut PlayerInteractionState,
    camera_query: &mut Query<&mut PanOrbitCamera>,
    config: &SimulationConfig,
    toast: &mut NotificationToast,
    primary_name: &str,
    fallback_name: &str,
) {
    let mut sorted: Vec<_> = selected_query
        .iter()
        .filter(|item| item.7.is_none() && !item.6.body_type.is_star_or_remnant())
        .collect();
    sorted.sort_by(|a, b| {
        a.3.0
            .length()
            .partial_cmp(&b.3.0.length())
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let target = sorted
        .iter()
        .find(|item| {
            crate::utils::math::contains_ignore_ascii_case(&item.6.name, primary_name)
                || crate::utils::math::contains_ignore_ascii_case(&item.6.name, fallback_name)
        })
        .or_else(|| sorted.first());

    if let Some(item) = target {
        let ent = item.0;
        let body_name = item.6.name.clone();
        let pos = item.3.0;
        let (star_pos, min_orbit_r) = compute_selected_query_min_orbit(selected_query);
        player_state.selected_entity = Some(ent);
        player_state.just_selected_via_ui = true;
        if let Ok(mut cam) = camera_query.single_mut() {
            focus_camera_on_target(
                &mut cam,
                pos,
                item.2.0,
                item.1.0,
                item.5,
                player_state.show_atmospheres(),
                item.6.body_type,
                config,
                ent,
                star_pos,
                min_orbit_r,
            );
        }
        toast.message = format!("🪐 Selected: {body_name}");
        toast.timer = 4.0;
    }
}

fn select_kuiper_target(
    selected_query: &SelectedWorldQuery,
    player_state: &mut PlayerInteractionState,
    camera_query: &mut Query<&mut PanOrbitCamera>,
    config: &SimulationConfig,
    toast: &mut NotificationToast,
) {
    let mut sorted: Vec<_> = selected_query
        .iter()
        .filter(|item| item.7.is_none() && !item.6.body_type.is_star_or_remnant())
        .collect();
    sorted.sort_by(|a, b| {
        b.3.0
            .length()
            .partial_cmp(&a.3.0.length())
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let target = sorted
        .iter()
        .find(|item| {
            crate::utils::math::contains_any_ignore_ascii_case(&item.6.name, &["kuiper", "pluto"])
        })
        .or_else(|| sorted.first());

    if let Some(item) = target {
        let ent = item.0;
        let body_name = item.6.name.clone();
        let pos = item.3.0;
        let (star_pos, min_orbit_r) = compute_selected_query_min_orbit(selected_query);
        player_state.selected_entity = Some(ent);
        player_state.just_selected_via_ui = true;
        if let Ok(mut cam) = camera_query.single_mut() {
            focus_camera_on_target(
                &mut cam,
                pos,
                item.2.0,
                item.1.0,
                item.5,
                player_state.show_atmospheres(),
                item.6.body_type,
                config,
                ent,
                star_pos,
                min_orbit_r,
            );
        }
        toast.message = format!("🧊 Selected: {body_name}");
        toast.timer = 4.0;
    }
}
