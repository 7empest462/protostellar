//! Action-Driven First-Launch Onboarding Checklist (Stage 3 Road to 1.0).
//!
//! Guides first-time players through 5 core interactions in a compact, non-blocking
//! checklist card that automatically checks off each step as the player performs it:
//! 1. Orbit & zoom the camera (`Right-Drag` / `Scroll`)
//! 2. Select a planet from the top bar or 3D view
//! 3. Change time speed (`1–8` or bottom time bar)
//! 4. Try a sandbox tool (`Paint`, `Sliders`, `Laser`, or `Orbit Handles`)
//! 5. Open `Scenarios` or `Campaign` to explore other star systems
//!
//! Completion is persisted as `onboarding_completed: true` in `settings.json` and
//! can be replayed anytime from the Settings drawer.

use std::fmt::Write as _;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::rendering::camera::PanOrbitCamera;
use crate::simulation::physics::OrbitShaperState;
use crate::simulation::resources::{PlayerInteractionState, TimeWarp};
use crate::simulation::terraforming::SurfaceLaserState;

use super::buttons::create_compact_button;
use super::campaign_panel::CampaignPanelState;
use super::settings_panel::UserDisplaySettings;
use super::sliders::LiveSlidersPanelState;
use super::surface_painter_panel::SurfacePainterPanelState;
use super::title_screen::TitleScreenState;
use super::types::{HudVisibilityState, NotificationToast, UiButtonAction};
use super::update::{set_display_if_changed, set_text_if_changed};

/// Ordered labels for the 5-step interactive first-launch onboarding checklist.
pub const ONBOARDING_STEP_LABELS: [&str; 5] = [
    "Orbit & zoom camera (Right-Drag / Scroll)",
    "Select a planet (Top bar or click in 3D)",
    "Change time speed (1–8 or bottom time bar)",
    "Try a sandbox tool (Paint, Sliders, Laser, or Handles)",
    "Open Scenarios or Campaign to explore star systems",
];

/// Resource tracking progress through the 5-step first-launch onboarding checklist.
#[derive(Resource, Debug, Clone, Default)]
pub struct FirstLaunchOnboardingState {
    pub steps_done: [bool; 5],
    pub dismissed: bool,
    pub completion_announced: bool,
    /// Baseline camera `(yaw, pitch, radius)` captured when onboarding starts.
    pub baseline_camera: Option<(f32, f32, f32)>,
    /// Baseline time warp `(multiplier, is_paused, is_reversed)` captured when onboarding starts.
    pub baseline_time_warp: Option<(f64, bool, bool)>,
}

impl FirstLaunchOnboardingState {
    /// Number of onboarding steps completed so far (`0..=5`).
    #[must_use]
    pub fn completed_count(&self) -> usize {
        self.steps_done.iter().filter(|&&done| done).count()
    }

    /// Returns `true` when all 5 onboarding steps have been completed.
    #[must_use]
    pub fn is_all_complete(&self) -> bool {
        self.steps_done.iter().all(|&done| done)
    }

    /// Resets progress so the player can replay the onboarding checklist from Settings.
    pub fn reset_for_replay(&mut self) {
        self.steps_done = [false; 5];
        self.dismissed = false;
        self.completion_announced = false;
        self.baseline_camera = None;
        self.baseline_time_warp = None;
    }

    /// Formats the compact checklist text shown inside the onboarding card.
    #[must_use]
    pub fn format_checklist_text(&self) -> String {
        let done = self.completed_count();
        let mut out = format!("🚀 QUICK START ({done}/5)\n");
        for (idx, label) in ONBOARDING_STEP_LABELS.iter().enumerate() {
            let mark = if self.steps_done.get(idx).copied().unwrap_or(false) {
                "✓"
            } else {
                "○"
            };
            let _ = writeln!(out, "  {mark} {}. {label}", idx + 1);
        }
        out.trim_end().to_string()
    }
}

/// Marker component for the First-Launch Onboarding card root.
#[derive(Component, Debug, Clone, Copy)]
pub struct OnboardingCardRoot;

/// Marker component for the First-Launch Onboarding checklist text.
#[derive(Component, Debug, Clone, Copy)]
pub struct OnboardingCardText;

/// Spawns the compact, non-blocking First-Launch Onboarding checklist card at top-left.
pub fn spawn_onboarding_card(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            OnboardingCardRoot,
            bevy::ui::FocusPolicy::Block,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(14.0),
                top: Val::Px(112.0),
                width: Val::Px(360.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(10.0)),
                border: UiRect::all(Val::Px(1.5)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.06, 0.12, 0.92)),
            BorderColor::all(Color::srgba(0.38, 0.88, 0.95, 0.82)),
            ZIndex(59),
            Name::new("FirstLaunchOnboardingCard"),
        ))
        .with_children(|card| {
            card.spawn((
                Text::new("🚀 QUICK START (0/5)"),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.86, 0.95, 1.0)),
                OnboardingCardText,
                Pickable::IGNORE,
            ));
            card.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::FlexEnd,
                ..default()
            })
            .with_children(|row| {
                create_compact_button(
                    row,
                    UiButtonAction::DismissOnboarding,
                    "✕ Skip Guide",
                    Color::srgba(0.22, 0.08, 0.12, 0.90),
                    Color::srgb(0.95, 0.50, 0.56),
                );
            });
        });
}

/// Bundled read-only simulation/UI state observed by the onboarding progress tracker.
#[derive(SystemParam)]
pub struct OnboardingObservedState<'w, 's> {
    pub hud_visibility: Res<'w, HudVisibilityState>,
    pub title_screen: Option<Res<'w, TitleScreenState>>,
    pub player_state: Option<Res<'w, PlayerInteractionState>>,
    pub time_warp: Option<Res<'w, TimeWarp>>,
    pub camera_q: Query<'w, 's, &'static PanOrbitCamera>,
    pub painter_panel: Option<Res<'w, SurfacePainterPanelState>>,
    pub sliders_panel: Option<Res<'w, LiveSlidersPanelState>>,
    pub laser: Option<Res<'w, SurfaceLaserState>>,
    pub orbit_shaper: Option<Res<'w, OrbitShaperState>>,
    pub campaign_panel: Option<Res<'w, CampaignPanelState>>,
}

/// Evaluates live player interactions to automatically check off the 5 onboarding steps
/// and persists `onboarding_completed = true` once all 5 steps are done.
pub fn update_first_launch_onboarding_system(
    mut onboarding: ResMut<FirstLaunchOnboardingState>,
    mut display_settings: Option<ResMut<UserDisplaySettings>>,
    mut toast: Option<ResMut<NotificationToast>>,
    observed: OnboardingObservedState,
    mut card_q: Query<&mut Node, With<OnboardingCardRoot>>,
    mut text_q: Query<&mut Text, With<OnboardingCardText>>,
) {
    let already_completed = display_settings
        .as_deref()
        .is_some_and(|d| d.onboarding_completed);
    let title_visible = observed.title_screen.as_deref().is_some_and(|t| t.visible);
    let active = !already_completed
        && !onboarding.dismissed
        && !title_visible
        && !observed.hud_visibility.is_full_screen_clean;

    if active {
        // Step 1: Orbit & zoom camera
        if let Some(cam) = observed.camera_q.iter().next() {
            let cur = (cam.yaw, cam.pitch, cam.radius);
            match onboarding.baseline_camera {
                None => onboarding.baseline_camera = Some(cur),
                Some((by, bp, br)) => {
                    let moved = (cur.0 - by).abs() > 0.08
                        || (cur.1 - bp).abs() > 0.06
                        || (cur.2 - br).abs() > br.abs() * 0.08 + 1e-4;
                    if moved {
                        onboarding.steps_done[0] = true;
                    }
                }
            }
        }

        // Step 2: Select a planet
        if observed
            .player_state
            .as_deref()
            .is_some_and(|p| p.selected_entity.is_some())
        {
            onboarding.steps_done[1] = true;
        }

        // Step 3: Change time speed
        if let Some(tw) = observed.time_warp.as_deref() {
            let cur = (tw.multiplier, tw.is_paused, tw.is_reversed);
            match onboarding.baseline_time_warp {
                None => onboarding.baseline_time_warp = Some(cur),
                Some((bm, bp, br)) => {
                    if (cur.0 - bm).abs() > 1e-6 || cur.1 != bp || cur.2 != br {
                        onboarding.steps_done[2] = true;
                    }
                }
            }
        }

        // Step 4: Try a sandbox tool
        let used_tool = observed.painter_panel.as_deref().is_some_and(|p| p.is_open)
            || observed.sliders_panel.as_deref().is_some_and(|p| p.is_open)
            || observed.laser.as_deref().is_some_and(|l| l.active)
            || observed
                .orbit_shaper
                .as_deref()
                .is_some_and(|s| s.show_handles);
        if used_tool {
            onboarding.steps_done[3] = true;
        }

        // Step 5: Open Scenarios or Campaign
        let opened_explore = !observed.hud_visibility.scenarios_minimized
            || observed
                .campaign_panel
                .as_deref()
                .is_some_and(|p| p.is_open);
        if opened_explore {
            onboarding.steps_done[4] = true;
        }

        if onboarding.is_all_complete() && !onboarding.completion_announced {
            onboarding.completion_announced = true;
            if let Some(ref mut ds) = display_settings {
                ds.onboarding_completed = true;
            }
            if let Some(ref mut t) = toast {
                t.message =
                    "🎉 Quick Start Complete! Press Cmd/Ctrl+K anytime to search all tools & scenarios."
                        .to_string();
                t.timer = 4.5;
            }
        }
    }

    let show_card = active && !onboarding.is_all_complete();
    for mut node in &mut card_q {
        set_display_if_changed(
            &mut node,
            if show_card {
                Display::Flex
            } else {
                Display::None
            },
        );
    }
    if show_card {
        let checklist = onboarding.format_checklist_text();
        for mut txt in &mut text_q {
            set_text_if_changed(&mut txt, checklist.clone());
        }
    }
}

/// Handles `DismissOnboarding` and `ReplayOnboarding` button clicks.
pub fn handle_onboarding_button_action(
    action: UiButtonAction,
    onboarding: Option<&mut FirstLaunchOnboardingState>,
    display_settings: Option<&mut UserDisplaySettings>,
    toast: &mut NotificationToast,
) -> bool {
    match action {
        UiButtonAction::DismissOnboarding => {
            if let Some(ob) = onboarding {
                ob.dismissed = true;
            }
            if let Some(ds) = display_settings {
                ds.onboarding_completed = true;
            }
            toast.message = "🚀 Quick Start dismissed (replay anytime in Settings)".to_string();
            toast.timer = 2.6;
            true
        }
        UiButtonAction::ReplayOnboarding => {
            if let Some(ob) = onboarding {
                ob.reset_for_replay();
            }
            if let Some(ds) = display_settings {
                ds.onboarding_completed = false;
            }
            toast.message = "🚀 Quick Start checklist restarted (0/5)".to_string();
            toast.timer = 2.6;
            true
        }
        _ => false,
    }
}
