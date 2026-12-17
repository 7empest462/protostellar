//! Time flow controls, scientific overlays, and HUD panel collapsibility handlers.

use super::super::types::*;
use crate::simulation::resources::*;

fn resolve_time_speed_preset(action: &UiButtonAction) -> Option<(f64, &'static str)> {
    match action {
        UiButtonAction::TimeSpeedRealtime => {
            Some((TimeWarp::SPEED_REAL_TIME, "▶ Speed: Real-time (1s = 1.0s)"))
        }
        UiButtonAction::TimeSpeed1Min => Some((
            TimeWarp::SPEED_1_MINUTE,
            "▶ Speed: 1s = 1 min (60x Real-time)",
        )),
        UiButtonAction::TimeSpeed5Min => Some((
            TimeWarp::SPEED_5_MINUTES,
            "▶ Speed: 1s = 5 min (300x Real-time)",
        )),
        UiButtonAction::TimeSpeed6Hr => Some((
            TimeWarp::SPEED_6_HOURS,
            "▶ Speed: 1s = 6 hr (21,600x Real-time)",
        )),
        UiButtonAction::TimeSpeed12Hr => Some((
            TimeWarp::SPEED_12_HOURS,
            "▶ Speed: 1s = 12 hr (43,200x Real-time)",
        )),
        UiButtonAction::TimeSpeed24Hr => {
            Some((TimeWarp::SPEED_24_HOURS, "▶ Speed: 1s = 24 hr (1 day/s)"))
        }
        UiButtonAction::TimeSpeed72Hr => {
            Some((TimeWarp::SPEED_72_HOURS, "▶ Speed: 1s = 72 hr (3 days/s)"))
        }
        UiButtonAction::TimeSpeed1 => Some((1.0, "▶ Speed: 1.0x (1s = 11.0 days)")),
        UiButtonAction::TimeSpeed100 => Some((100.0, "⏩ Speed: 100x (1s = 3.0 yr)")),
        UiButtonAction::TimeSpeed10k => Some((10_000.0, "⚡ Speed: 10,000x (1s = 300 yr)")),
        UiButtonAction::TimeSpeed1M => Some((1_000_000.0, "🚀 Speed: 1,000,000x (1s = 30.0k yr)")),
        _ => None,
    }
}

pub fn handle_time_action(
    action: &UiButtonAction,
    time_warp: &mut TimeWarp,
    toast: &mut NotificationToast,
) -> bool {
    if *action == UiButtonAction::TimePause {
        time_warp.is_paused = !time_warp.is_paused;
        toast.message = if time_warp.is_paused {
            "⏸ Simulation Paused".to_string()
        } else {
            format!(
                "{} Simulation Resumed ({})",
                if time_warp.is_reversed { "◀" } else { "▶" },
                time_warp.human_readable_speed()
            )
        };
        toast.timer = 3.5;
        return true;
    }

    if *action == UiButtonAction::TimeToggleDirection {
        time_warp.is_reversed = !time_warp.is_reversed;
        toast.message = if time_warp.is_reversed {
            format!(
                "◀ Time Direction: REVERSE ({})",
                time_warp.human_readable_speed()
            )
        } else {
            format!(
                "▶ Time Direction: FORWARD ({})",
                time_warp.human_readable_speed()
            )
        };
        toast.timer = 3.5;
        return true;
    }

    if let Some((multiplier, msg)) = resolve_time_speed_preset(action) {
        time_warp.multiplier = multiplier;
        time_warp.is_paused = false;
        toast.message = if time_warp.is_reversed {
            format!("◀ REV {msg}")
        } else {
            msg.to_string()
        };
        toast.timer = 3.5;
        return true;
    }

    false
}

/// Toggles distraction-free Cinema Mode while saving and restoring orbit/overlay visibility.
pub fn toggle_cinema_mode(
    hud_visibility: &mut HudVisibilityState,
    player_state: &mut PlayerInteractionState,
    toast: &mut NotificationToast,
) {
    hud_visibility.is_full_screen_clean = !hud_visibility.is_full_screen_clean;
    if hud_visibility.is_full_screen_clean {
        hud_visibility.saved_orbit_mode = Some(player_state.orbit_mode);
        hud_visibility.saved_overlay_mode = Some(player_state.overlay_mode);
        player_state.orbit_mode = OrbitVisualizationMode::Off;
        player_state.overlay_mode = DiagnosticOverlayMode::Hidden;
        toast.message = "🎬 Cinema Mode Active — Press [`] or [Esc] to restore HUD".to_string();
    } else {
        if let Some(prev_orbit) = hud_visibility.saved_orbit_mode.take() {
            player_state.orbit_mode = prev_orbit;
        }
        if let Some(prev_overlay) = hud_visibility.saved_overlay_mode.take() {
            player_state.overlay_mode = prev_overlay;
        }
        toast.message = "👁️ Standard HUD Restored [`]".to_string();
    }
    toast.timer = 2.5;
}

pub fn handle_panel_toggle_action(
    action: &UiButtonAction,
    hud_visibility: &mut HudVisibilityState,
    player_state: &mut PlayerInteractionState,
    toast: &mut NotificationToast,
) -> bool {
    match action {
        UiButtonAction::ToggleFullScreenHud => {
            toggle_cinema_mode(hud_visibility, player_state, toast);
            true
        }
        UiButtonAction::ToggleEventFeed => {
            hud_visibility.event_feed_minimized = !hud_visibility.event_feed_minimized;
            true
        }
        UiButtonAction::ToggleTopLeftPanel => {
            hud_visibility.top_left_minimized = !hud_visibility.top_left_minimized;
            true
        }
        UiButtonAction::ToggleTopRightPanel => {
            hud_visibility.top_right_minimized = !hud_visibility.top_right_minimized;
            true
        }
        UiButtonAction::ToggleInspectorPanel => {
            hud_visibility.inspector_minimized = !hud_visibility.inspector_minimized;
            true
        }
        UiButtonAction::ToggleScenariosPanel => {
            hud_visibility.scenarios_is_open = !hud_visibility.scenarios_is_open;
            hud_visibility.scenarios_minimized = !hud_visibility.scenarios_is_open;
            toast.message = if hud_visibility.scenarios_is_open {
                "🌌 Scenario Selector Opened".to_string()
            } else {
                "🌌 Scenario Selector Closed".to_string()
            };
            toast.timer = 2.5;
            true
        }
        UiButtonAction::ToggleTopControlsPanel => {
            hud_visibility.top_controls_minimized = !hud_visibility.top_controls_minimized;
            true
        }
        UiButtonAction::ToggleBottomRightPanel => {
            hud_visibility.bottom_right_minimized = !hud_visibility.bottom_right_minimized;
            true
        }
        UiButtonAction::ToggleBottomCenterPanel => {
            hud_visibility.bottom_center_minimized = !hud_visibility.bottom_center_minimized;
            true
        }
        UiButtonAction::ToggleMinimizeTelemetryPanel => {
            hud_visibility.telemetry_minimized = !hud_visibility.telemetry_minimized;
            true
        }
        UiButtonAction::SelectInspectorTab(tab) => {
            hud_visibility.active_inspector_tab = *tab;
            true
        }
        UiButtonAction::SelectControlsTab(tab) => {
            hud_visibility.active_controls_tab = *tab;
            true
        }
        _ => false,
    }
}

pub fn handle_instrument_action(
    action: &UiButtonAction,
    player_state: &mut PlayerInteractionState,
    toast: &mut NotificationToast,
    mut slingshot: Option<&mut SlingshotState>,
    mut opt_predictor: Option<&mut crate::simulation::predictor::TrajectoryPredictorState>,
) -> bool {
    match action {
        UiButtonAction::ToggleOrbitMode => {
            player_state.orbit_mode = player_state.orbit_mode.cycle();
            // When toggling to cinematic/Hidden, also hide diagnostic overlays
            if player_state.orbit_mode == OrbitVisualizationMode::Off {
                player_state.overlay_mode = DiagnosticOverlayMode::Hidden;
            }

            toast.message = match player_state.orbit_mode {
                OrbitVisualizationMode::All => "궤 Orbit Visualization: All Worlds [Y]".to_string(),
                OrbitVisualizationMode::SelectedOnly => {
                    "궤 Orbit Visualization: Selected Target Only [Y]".to_string()
                }
                OrbitVisualizationMode::Off => {
                    "궤 Orbit Visualization: Hidden (Cinematic) [Y]".to_string()
                }
            };
            toast.timer = 2.5;
            true
        }
        UiButtonAction::CycleOverlayMode => {
            player_state.overlay_mode = player_state.overlay_mode.cycle();
            toast.message = format!(
                "📊 Diagnostic Overlay: {}",
                player_state.overlay_mode.display_name()
            );
            toast.timer = 3.5;
            true
        }
        UiButtonAction::ToggleTractor => {
            if player_state.active_tool == PlayerTool::GravitationalTractor {
                player_state.active_tool = PlayerTool::Inspect;
                player_state.tractor_position = None;
                player_state.tractor_mass = 0.0;
                toast.message = "🔬 Switched to Inspector Tool".to_string();
            } else {
                player_state.active_tool = PlayerTool::GravitationalTractor;
                player_state.tractor_position = Some(bevy::math::DVec3::new(10.0, 0.0, 10.0));
                player_state.tractor_mass = crate::utils::constants::EARTH_MASS_SOLAR * 5.0;
                toast.message =
                    "🧲 Gravitational Tractor Active [Drag to redirect bodies]".to_string();
            }
            toast.timer = 3.5;
            true
        }
        UiButtonAction::ToggleTrajectoryPredictor => {
            if let Some(ref mut predictor) = opt_predictor {
                predictor.is_enabled = !predictor.is_enabled;
                toast.message = if predictor.is_enabled {
                    "🎯 Trajectory & Encounter Forecast: Active [N]".to_string()
                } else {
                    "🎯 Trajectory & Encounter Forecast: Disabled [N]".to_string()
                };
                toast.timer = 2.5;
            }
            true
        }
        UiButtonAction::ToggleAtmospheres => {
            player_state.hide_atmospheres = !player_state.hide_atmospheres;
            toast.message = if player_state.hide_atmospheres {
                "🪨 Atmospheres & Gas Envelopes: HIDDEN [Shift-A] (Showing Planetary Cores & Surfaces)"
                    .to_string()
            } else {
                "🌫️ Atmospheres & Gas Envelopes: VISIBLE [Shift-A]".to_string()
            };
            toast.timer = 2.8;
            true
        }
        UiButtonAction::ToggleClouds => {
            player_state.hide_clouds = !player_state.hide_clouds;
            toast.message = if player_state.hide_clouds {
                "☀️ Planetary Clouds: HIDDEN [Shift-W] (Atmospheres Retained)".to_string()
            } else {
                "☁️ Planetary Clouds: VISIBLE [Shift-W]".to_string()
            };
            toast.timer = 2.8;
            true
        }
        UiButtonAction::ToggleSlingshotMode => {
            if let Some(ref mut sl) = slingshot {
                sl.is_active = !sl.is_active;
                player_state.active_tool = if sl.is_active {
                    PlayerTool::Slingshot
                } else {
                    PlayerTool::Inspect
                };
                toast.message = if sl.is_active {
                    format!(
                        "🎯 Slingshot Launcher Active [{} {}] [Click & Drag to Aim]",
                        sl.archetype.icon(),
                        sl.archetype.display_name()
                    )
                } else {
                    "🎯 Slingshot Launcher Closed".to_string()
                };
                toast.timer = 3.5;
            }
            true
        }
        UiButtonAction::CycleSlingshotArchetype => {
            if let Some(ref mut sl) = slingshot {
                sl.archetype = sl.archetype.cycle();
                toast.message = format!(
                    "🎯 Slingshot Archetype: {} {}",
                    sl.archetype.icon(),
                    sl.archetype.display_name()
                );
                toast.timer = 2.5;
            }
            true
        }
        _ => false,
    }
}
