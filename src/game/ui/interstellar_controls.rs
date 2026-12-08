//! Inspector HUD controls and button handlers for Milestone 16 (Space Elevators,
//! Ringworld Segments, Dyson Power Beaming) and Milestone 17 (Interstellar Ark
//! Multi-System Jump with Persistent Lineage).

use bevy::prelude::*;

use crate::rendering::effects::megastructures::DysonSwarm;
use crate::simulation::biology::CivilizationState;
use crate::simulation::components::celestial::{CelestialBody, CentralStar, Luminosity};
use crate::simulation::economy::{
    DysonPowerBeam, GameMode, ProgressionState, RingworldSegments, SpaceElevator,
};
use crate::simulation::interstellar::{
    InterstellarLineage, LaunchInterstellarArkEvent, can_launch_interstellar_ark,
};
use crate::simulation::resources::PlayerInteractionState;
use crate::simulation::scenarios::ScenarioPreset;

use super::types::{NotificationToast, UiButtonAction, create_compact_button};
use super::widgets::ActivatedHudButtons;

/// Spawns the Milestone 16 Megastructure Upgrades and Milestone 17 Interstellar Ark Jump
/// button rows inside the Inspector's Civilization / Life tab.
pub fn spawn_megastructures_and_interstellar_rows(section: &mut ChildSpawnerCommands) {
    section.spawn((
        Text::new("SHKADOV STELLAR ENGINE & DYSON STEERING:"),
        TextFont {
            font_size: FontSize::Px(9.0),
            ..default()
        },
        TextColor(Color::srgb(0.45, 0.95, 1.0)),
    ));
    section
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            margin: UiRect::bottom(Val::Px(2.0)),
            flex_wrap: FlexWrap::Wrap,
            ..default()
        })
        .with_children(|row| {
            const SHKADOV_BUTTONS: [(UiButtonAction, &str, Color, Color); 3] = [
                (
                    UiButtonAction::ShkadovCycleMode,
                    "🌟 Shkadov Mode",
                    Color::srgba(0.06, 0.22, 0.28, 0.92),
                    Color::srgb(0.35, 0.95, 1.0),
                ),
                (
                    UiButtonAction::ShkadovThrottleStep,
                    "⚡ Thrust +25%",
                    Color::srgba(0.24, 0.16, 0.04, 0.92),
                    Color::srgb(1.0, 0.80, 0.25),
                ),
                (
                    UiButtonAction::ShkadovSteerHeading,
                    "🧭 Steer +45°",
                    Color::srgba(0.08, 0.16, 0.30, 0.92),
                    Color::srgb(0.45, 0.85, 1.0),
                ),
            ];
            for (act, label, bg, border) in SHKADOV_BUTTONS {
                create_compact_button(row, act, label, bg, border);
            }
        });
    section.spawn((
        Text::new("ORBITAL MEGASTRUCTURE UPGRADES:"),
        TextFont {
            font_size: FontSize::Px(9.0),
            ..default()
        },
        TextColor(Color::srgb(0.55, 0.92, 1.0)),
    ));
    section
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            margin: UiRect::bottom(Val::Px(2.0)),
            flex_wrap: FlexWrap::Wrap,
            ..default()
        })
        .with_children(|row| {
            const MEGA_BUTTONS: [(UiButtonAction, &str, Color, Color); 3] = [
                (
                    UiButtonAction::ToggleSpaceElevator,
                    "🗼 Space Elevator",
                    Color::srgba(0.06, 0.22, 0.30, 0.92),
                    Color::srgb(0.45, 0.92, 1.0),
                ),
                (
                    UiButtonAction::BuildRingworldSegment,
                    "💍 +Ringworld Arc",
                    Color::srgba(0.06, 0.26, 0.16, 0.92),
                    Color::srgb(0.40, 1.0, 0.65),
                ),
                (
                    UiButtonAction::ToggleDysonPowerBeam,
                    "☀ Dyson Beam",
                    Color::srgba(0.28, 0.18, 0.04, 0.92),
                    Color::srgb(1.0, 0.82, 0.30),
                ),
            ];
            for (act, label, bg, border) in MEGA_BUTTONS {
                create_compact_button(row, act, label, bg, border);
            }
        });

    section.spawn((
        Text::new("INTERSTELLAR ARK MULTI-SYSTEM JUMP:"),
        TextFont {
            font_size: FontSize::Px(9.0),
            ..default()
        },
        TextColor(Color::srgb(1.0, 0.88, 0.38)),
    ));
    section
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            margin: UiRect::bottom(Val::Px(2.0)),
            flex_wrap: FlexWrap::Wrap,
            ..default()
        })
        .with_children(|row| {
            const JUMP_BUTTONS: [(UiButtonAction, &str, Color, Color); 4] = [
                (
                    UiButtonAction::LaunchInterstellarArk(ScenarioPreset::AlphaCentauriTriple),
                    "🌌 Jump -> Alpha Cen",
                    Color::srgba(0.24, 0.16, 0.04, 0.94),
                    Color::srgb(1.0, 0.86, 0.35),
                ),
                (
                    UiButtonAction::LaunchInterstellarArk(ScenarioPreset::Trappist1System),
                    "🌌 Jump -> TRAPPIST-1",
                    Color::srgba(0.26, 0.10, 0.08, 0.94),
                    Color::srgb(1.0, 0.58, 0.40),
                ),
                (
                    UiButtonAction::LaunchInterstellarArk(ScenarioPreset::Kepler16Circumbinary),
                    "🌌 Jump -> Kepler-16",
                    Color::srgba(0.14, 0.12, 0.28, 0.94),
                    Color::srgb(0.75, 0.68, 1.0),
                ),
                (
                    UiButtonAction::LaunchInterstellarArk(ScenarioPreset::SolarNebulaMmsn),
                    "🌌 Jump -> Sol System",
                    Color::srgba(0.06, 0.18, 0.28, 0.94),
                    Color::srgb(0.45, 0.88, 1.0),
                ),
            ];
            for (act, label, bg, border) in JUMP_BUTTONS {
                create_compact_button(row, act, label, bg, border);
            }
        });
}

fn is_m16_m17_action(action: &UiButtonAction) -> bool {
    matches!(
        action,
        UiButtonAction::ToggleSpaceElevator
            | UiButtonAction::BuildRingworldSegment
            | UiButtonAction::ToggleDysonPowerBeam
            | UiButtonAction::LaunchInterstellarArk(_)
    )
}

type MegastructureWorldQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static CelestialBody,
        Option<&'static CivilizationState>,
        Option<&'static SpaceElevator>,
    ),
    Without<CentralStar>,
>;

type MegastructureStarQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static CelestialBody,
        Option<&'static Luminosity>,
        Option<&'static DysonSwarm>,
        Option<&'static mut RingworldSegments>,
        Option<&'static mut DysonPowerBeam>,
    ),
    With<CentralStar>,
>;

/// Handles clicks on M16 Megastructure Upgrade and M17 Interstellar Ark Jump Inspector buttons.
#[allow(
    clippy::too_many_arguments,
    reason = "Coordinates Inspector button clicks for Space Elevators, Ringworlds, Dyson Beaming, and Interstellar Ark jumps"
)]
pub fn handle_megastructure_and_interstellar_buttons(
    mut commands: Commands,
    mut activated: Option<ResMut<ActivatedHudButtons>>,
    button_actions: Query<&UiButtonAction>,
    player_state: Res<PlayerInteractionState>,
    opt_prog: Option<Res<ProgressionState>>,
    opt_lineage: Option<Res<InterstellarLineage>>,
    mut toast: ResMut<NotificationToast>,
    mut launch_ark_events: MessageWriter<LaunchInterstellarArkEvent>,
    worlds_query: MegastructureWorldQuery<'_, '_>,
    mut stars_query: MegastructureStarQuery<'_, '_>,
) {
    let Some(ref mut act) = activated else {
        return;
    };
    if act.0.is_empty() {
        return;
    }

    let mut handled_actions = Vec::new();
    act.0.retain(|&ent| {
        if let Ok(action) = button_actions.get(ent)
            && is_m16_m17_action(action)
        {
            handled_actions.push(*action);
            return false;
        }
        true
    });

    for action in handled_actions {
        match action {
            UiButtonAction::ToggleSpaceElevator => {
                handle_toggle_space_elevator(
                    &mut commands,
                    player_state.selected_entity,
                    &worlds_query,
                    &mut toast,
                );
            }
            UiButtonAction::BuildRingworldSegment => {
                handle_build_ringworld_segment(&mut commands, &mut stars_query, &mut toast);
            }
            UiButtonAction::ToggleDysonPowerBeam => {
                handle_toggle_dyson_power_beam(
                    &mut commands,
                    player_state.selected_entity,
                    &worlds_query,
                    &mut stars_query,
                    &mut toast,
                );
            }
            UiButtonAction::LaunchInterstellarArk(dest) => {
                handle_launch_interstellar_ark_click(
                    dest,
                    player_state.selected_entity,
                    opt_prog.as_deref(),
                    opt_lineage.as_deref(),
                    &worlds_query,
                    &stars_query,
                    &mut launch_ark_events,
                    &mut toast,
                );
            }
            _ => {}
        }
    }
}

fn handle_toggle_space_elevator(
    commands: &mut Commands,
    selected: Option<Entity>,
    worlds_query: &MegastructureWorldQuery<'_, '_>,
    toast: &mut NotificationToast,
) {
    let Some(target) = selected else {
        toast.message = "⚠️ Select a planet or moon first to build a Space Elevator!".to_string();
        toast.timer = 3.0;
        return;
    };
    let Ok((ent, body, _, opt_elev)) = worlds_query.get(target) else {
        toast.message = "⚠️ Select a non-star planet or moon for a Space Elevator!".to_string();
        toast.timer = 3.0;
        return;
    };
    if opt_elev.is_some() {
        if let Ok(mut ec) = commands.get_entity(ent) {
            ec.remove::<SpaceElevator>();
            ec.insert(crate::simulation::economy::SpaceElevatorDecommissioned);
        }
        toast.message = format!("🗼 Space Elevator decommissioned on {}.", body.name);
    } else {
        if let Ok(mut ec) = commands.get_entity(ent) {
            ec.remove::<crate::simulation::economy::SpaceElevatorDecommissioned>();
            ec.insert(SpaceElevator {
                completion_fraction: 1.0,
                ..Default::default()
            });
        }
        toast.message = format!(
            "🗼 Space Elevator online on {}! Visible in orbit & Surface View [Shift-V] (-60% launch cooldown).",
            body.name
        );
    }
    toast.timer = 4.5;
}

fn handle_build_ringworld_segment(
    commands: &mut Commands,
    stars_query: &mut MegastructureStarQuery<'_, '_>,
    toast: &mut NotificationToast,
) {
    let Some((star_ent, star_body, opt_lum, opt_dyson, opt_rw, _)) = stars_query.iter_mut().next()
    else {
        toast.message = "⚠️ No central star found for Ringworld assembly!".to_string();
        toast.timer = 3.0;
        return;
    };
    if opt_dyson.is_none()
        && let Ok(mut ec) = commands.get_entity(star_ent)
    {
        ec.insert(DysonSwarm {
            completion_fraction: 0.35,
            mirror_count: 35_000,
        });
    }
    let lum = opt_lum.map_or(1.0, |l| l.0.max(0.01));
    if let Some(mut rw) = opt_rw {
        let next = (rw.segment_count + 1).min(12);
        rw.segment_count = next;
        toast.message = format!(
            "💍 Ringworld around {}: {}/12 sunlit habitat segments ({:.2} AU)!",
            star_body.name, next, rw.orbital_radius_au
        );
    } else if let Ok(mut ec) = commands.get_entity(star_ent) {
        let r_hz = lum.sqrt().clamp(0.4, 2.5);
        ec.insert(RingworldSegments {
            segment_count: 2,
            orbital_radius_au: r_hz,
            completion_fraction: 0.0,
        });
        toast.message = format!(
            "💍 Ringworld construction initiated around {} at {:.2} AU (2/12 segments)!",
            star_body.name, r_hz
        );
    }
    toast.timer = 4.5;
}

fn handle_toggle_dyson_power_beam(
    commands: &mut Commands,
    selected: Option<Entity>,
    worlds_query: &MegastructureWorldQuery<'_, '_>,
    stars_query: &mut MegastructureStarQuery<'_, '_>,
    toast: &mut NotificationToast,
) {
    let Some((star_ent, star_body, _, opt_dyson, _, opt_beam)) = stars_query.iter_mut().next()
    else {
        toast.message = "⚠️ No central star available for Dyson Power Beaming!".to_string();
        toast.timer = 3.0;
        return;
    };
    let Some(target) = selected else {
        toast.message = "⚠️ Select a frozen planet or icy moon to beam Dyson power to!".to_string();
        toast.timer = 3.5;
        return;
    };
    let Ok((target_ent, target_body, _, _)) = worlds_query.get(target) else {
        toast.message =
            "⚠️ Select a planet or moon (not a star) as the Dyson beam target!".to_string();
        toast.timer = 3.5;
        return;
    };

    if opt_dyson.is_none()
        && let Ok(mut ec) = commands.get_entity(star_ent)
    {
        ec.insert(DysonSwarm {
            completion_fraction: 0.40,
            mirror_count: 40_000,
        });
    }

    if let Some(mut beam) = opt_beam {
        if beam.is_active && beam.target_entity == Some(target_ent) {
            beam.is_active = false;
            toast.message = format!("☀ Dyson Power Beam to {} deactivated.", target_body.name);
        } else {
            beam.target_entity = Some(target_ent);
            beam.target_name.clone_from(&target_body.name);
            beam.is_active = true;
            toast.message = format!(
                "☀ Dyson Power Beam locked from {} -> {}! Warming climate & thawing oceans.",
                star_body.name, target_body.name
            );
        }
    } else if let Ok(mut ec) = commands.get_entity(star_ent) {
        ec.insert(DysonPowerBeam {
            target_entity: Some(target_ent),
            target_name: target_body.name.clone(),
            beam_power_fraction: 0.06,
            is_active: true,
        });
        toast.message = format!(
            "☀ Dyson Power Beam locked from {} -> {}! Warming climate & thawing oceans.",
            star_body.name, target_body.name
        );
    }
    toast.timer = 5.0;
}

#[allow(
    clippy::too_many_arguments,
    reason = "Interstellar Ark UI click resolves departure world, checks sandbox/K1.5 capability, and emits jump event"
)]
fn handle_launch_interstellar_ark_click(
    dest: ScenarioPreset,
    selected: Option<Entity>,
    opt_prog: Option<&ProgressionState>,
    opt_lineage: Option<&InterstellarLineage>,
    worlds_query: &MegastructureWorldQuery<'_, '_>,
    stars_query: &MegastructureStarQuery<'_, '_>,
    launch_ark_events: &mut MessageWriter<LaunchInterstellarArkEvent>,
    toast: &mut NotificationToast,
) {
    let is_sandbox = opt_prog.is_none_or(|p| p.mode == GameMode::Sandbox);
    let has_dyson = stars_query
        .iter()
        .any(|(_, _, _, d, _, _)| d.is_some_and(|s| s.completion_fraction > 0.05));

    // Prefer selected non-star world, else fall back to highest-K civilized world or first planet
    let origin = selected
        .and_then(|e| worlds_query.get(e).ok())
        .or_else(|| {
            worlds_query
                .iter()
                .filter(|(_, _, c, _)| c.is_some())
                .max_by(|a, b| {
                    let ka = a.2.map_or(0.0, |c| c.kardashev_level);
                    let kb = b.2.map_or(0.0, |c| c.kardashev_level);
                    ka.total_cmp(&kb)
                })
        })
        .or_else(|| worlds_query.iter().next());

    let Some((origin_ent, _, opt_civ, _)) = origin else {
        toast.message =
            "⚠️ No departure planet available to launch an Interstellar Ark!".to_string();
        toast.timer = 3.5;
        return;
    };

    if !is_sandbox && !can_launch_interstellar_ark(opt_civ, has_dyson) {
        toast.message =
            "🚀 Interstellar Ark requires K1.5+ civilization or Dyson Swarm in Progression Mode!"
                .to_string();
        toast.timer = 4.0;
        return;
    }

    let lineage_name = opt_lineage.map(|l| l.lineage_name.clone());
    launch_ark_events.write(LaunchInterstellarArkEvent {
        origin_world: origin_ent,
        destination: dest,
        lineage_name,
    });
}
