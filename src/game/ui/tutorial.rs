//! Context-Sensitive Guided Science Missions & Interactive Tutorial Banner (Milestone 26).
//!
//! Guides users step-by-step through Protostellar's Scientific Mission Mode workflows
//! (RV exoplanet detection, timeline branching, astrobiology biosignature resolution,
//! and star-hopping exodus) with automatic step completion and one-click dismissal.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::simulation::biology::{BiosignatureAssessment, FollowUpMissionTier};
use crate::simulation::campaign::GalaxyCampaignMap;
use crate::simulation::observatory::{ObservatoryState, ObservatoryViewMode};
use crate::simulation::timeline::TimelineBranchTree;

use super::buttons::create_compact_button;
use super::types::{HudVisibilityState, UiButtonAction};
use super::update::{set_display_if_changed, set_text_if_changed};

/// Guided scientific mission tracks available in the context-sensitive tutorial.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GuidedScienceMission {
    #[default]
    DetectExoplanetRv,
    ForkAlternateTimeline,
    ResolveBiosignature,
    SaveEarthStarHop,
}

impl GuidedScienceMission {
    /// Human-readable mission title.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::DetectExoplanetRv => "1. Detect an Exoplanet via Radial Velocity",
            Self::ForkAlternateTimeline => "2. Branch & Compare an Alternate Timeline",
            Self::ResolveBiosignature => "3. Resolve an Astrobiology Biosignature",
            Self::SaveEarthStarHop => "4. Plan & Launch a Star-Hopping Exodus",
        }
    }

    /// Bit index in `TutorialState::completed_mask`.
    #[must_use]
    pub const fn bit(self) -> u8 {
        match self {
            Self::DetectExoplanetRv => 0,
            Self::ForkAlternateTimeline => 1,
            Self::ResolveBiosignature => 2,
            Self::SaveEarthStarHop => 3,
        }
    }

    /// Cycles to the next guided science mission.
    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::DetectExoplanetRv => Self::ForkAlternateTimeline,
            Self::ForkAlternateTimeline => Self::ResolveBiosignature,
            Self::ResolveBiosignature => Self::SaveEarthStarHop,
            Self::SaveEarthStarHop => Self::DetectExoplanetRv,
        }
    }

    /// Returns the ordered step instructions for this guided science mission.
    #[must_use]
    pub const fn steps(self) -> &'static [&'static str] {
        match self {
            Self::DetectExoplanetRv => &[
                "Open the Scientific Observatory [Shift-B].",
                "Switch Observatory view to Radial Velocity (RV).",
                "Cycle Platform to Space Telescope or Interferometer to clear the noise floor.",
            ],
            Self::ForkAlternateTimeline => &[
                "Open the Timeline & Causal History drawer [Shift-Y].",
                "Capture at least 1 Timeline Snapshot [+ Snapshot].",
                "Fork an alternate branch [Fork Here] to compare divergent histories.",
            ],
            Self::ResolveBiosignature => &[
                "Select any rocky planet or moon in the Quick Selector bar.",
                "Click [🔬 Bio Survey] in the Inspector to dispatch an Orbiter or Probe.",
                "Advance the survey to Atmospheric Probe or Surface Rover to resolve ambiguity.",
            ],
            Self::SaveEarthStarHop => &[
                "Open the Star-Hopping Campaign Map [Shift-J].",
                "Select a destination star system & ship class (check Lorentz γ & survival).",
                "Launch a Star-Hop expedition to establish a new colony or recover ruins.",
            ],
        }
    }
}

/// Resource tracking the active guided science mission, step progress, and dismissibility.
#[derive(Resource, Debug, Clone, Serialize, Deserialize)]
pub struct GuidedTutorialState {
    pub is_open: bool,
    pub dismissed: bool,
    pub active_mission: GuidedScienceMission,
    pub step_index: usize,
    pub completed_mask: u8,
}

impl Default for GuidedTutorialState {
    fn default() -> Self {
        Self {
            is_open: false,
            dismissed: false,
            active_mission: GuidedScienceMission::DetectExoplanetRv,
            step_index: 0,
            completed_mask: 0,
        }
    }
}

impl GuidedTutorialState {
    /// Returns `true` if `mission` has been completed.
    #[must_use]
    pub const fn is_completed(&self, mission: GuidedScienceMission) -> bool {
        (self.completed_mask & (1u8 << mission.bit())) != 0
    }

    /// Marks the current step complete and advances to the next step (or completes the mission).
    pub fn advance_step(&mut self) {
        let total = self.active_mission.steps().len();
        if self.step_index + 1 < total {
            self.step_index += 1;
        } else {
            self.completed_mask |= 1u8 << self.active_mission.bit();
            self.step_index = total;
        }
    }

    /// Formats the compact tutorial banner readout.
    #[must_use]
    pub fn format_banner_text(&self) -> String {
        let steps = self.active_mission.steps();
        let total = steps.len();
        let done_count = self.completed_mask.count_ones();
        if self.is_completed(self.active_mission) {
            return format!(
                "🎓 GUIDED SCIENCE ({done_count}/4 Complete) — {} ✓ COMPLETED!\n  Click [Next Mission ▶] to continue or [✕] to dismiss.",
                self.active_mission.title()
            );
        }
        let step_num = (self.step_index + 1).min(total);
        let instruction = steps
            .get(self.step_index)
            .copied()
            .unwrap_or("Explore the simulation!");
        format!(
            "🎓 GUIDED SCIENCE ({done_count}/4) — {}\n  Step {step_num}/{total}: {instruction}",
            self.active_mission.title()
        )
    }
}

/// Marker component for the dismissible Guided Science Tutorial banner root.
#[derive(Component, Debug, Clone, Copy)]
pub struct GuidedTutorialBanner;

/// Marker component for the Guided Science Tutorial banner text.
#[derive(Component, Debug, Clone, Copy)]
pub struct GuidedTutorialText;

/// Spawns the compact, dismissible Guided Science Missions banner at top-center-below-quickbar.
pub fn spawn_guided_tutorial_banner(root: &mut ChildSpawnerCommands) {
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(14.0),
            top: Val::Px(104.0),
            width: Val::Px(460.0),
            max_width: Val::Percent(44.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(5.0),
            padding: UiRect::all(Val::Px(9.0)),
            border: UiRect::all(Val::Px(1.5)),
            display: Display::None,
            ..default()
        },
        BackgroundColor(Color::srgba(0.03, 0.06, 0.12, 0.92)),
        BorderColor::all(Color::srgba(0.40, 0.90, 0.78, 0.88)),
        ZIndex(58),
        GuidedTutorialBanner,
    ))
    .with_children(|banner| {
        banner.spawn((
            Text::new("🎓 GUIDED SCIENCE MISSIONS"),
            TextFont {
                font_size: FontSize::Px(10.5),
                ..default()
            },
            TextColor(Color::srgb(0.86, 0.96, 0.94)),
            GuidedTutorialText,
            Pickable::IGNORE,
        ));
        banner
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(5.0),
                ..default()
            })
            .with_children(|row| {
                create_compact_button(
                    row,
                    UiButtonAction::TutorialNextMission,
                    "Next Mission ▶",
                    Color::srgba(0.08, 0.20, 0.24, 0.92),
                    Color::srgb(0.45, 0.92, 0.85),
                );
                create_compact_button(
                    row,
                    UiButtonAction::ToggleTutorialBanner,
                    "✕ Dismiss",
                    Color::srgba(0.24, 0.08, 0.12, 0.90),
                    Color::srgb(0.95, 0.45, 0.50),
                );
            });
    });
}

/// Evaluates live simulation state to automatically advance Guided Science Mission steps and sync UI.
pub fn update_guided_tutorial_system(
    mut tutorial: ResMut<GuidedTutorialState>,
    hud_visibility: Res<HudVisibilityState>,
    obs: Option<Res<ObservatoryState>>,
    timeline: Option<Res<TimelineBranchTree>>,
    galaxy_map: Option<Res<GalaxyCampaignMap>>,
    astrobio: Query<&BiosignatureAssessment>,
    mut banner_query: Query<&mut Node, With<GuidedTutorialBanner>>,
    mut text_query: Query<&mut Text, With<GuidedTutorialText>>,
) {
    if tutorial.is_open && !tutorial.dismissed && !tutorial.is_completed(tutorial.active_mission) {
        let step_met = match (tutorial.active_mission, tutorial.step_index) {
            (GuidedScienceMission::DetectExoplanetRv, 0) => {
                obs.as_deref().is_some_and(|o| o.is_open)
            }
            (GuidedScienceMission::DetectExoplanetRv, 1) => obs
                .as_deref()
                .is_some_and(|o| o.view_mode == ObservatoryViewMode::RadialVelocity),
            (GuidedScienceMission::DetectExoplanetRv, 2) => obs.as_deref().is_some_and(|o| {
                !matches!(
                    o.platform,
                    crate::simulation::observatory::ObserverPlatform::EarthGround
                )
            }),
            (GuidedScienceMission::ForkAlternateTimeline, 0) => {
                timeline.as_deref().is_some_and(|t| t.is_open)
            }
            (GuidedScienceMission::ForkAlternateTimeline, 1) => {
                timeline.as_deref().is_some_and(|t| !t.nodes.is_empty())
            }
            (GuidedScienceMission::ForkAlternateTimeline, 2) => timeline
                .as_deref()
                .is_some_and(|t| t.active_branch != "Main"),
            (GuidedScienceMission::ResolveBiosignature, 0) => !astrobio.is_empty(),
            (GuidedScienceMission::ResolveBiosignature, 1) => astrobio
                .iter()
                .any(|a| a.mission_tier >= FollowUpMissionTier::Orbiter),
            (GuidedScienceMission::ResolveBiosignature, 2) => astrobio
                .iter()
                .any(|a| a.mission_tier >= FollowUpMissionTier::AtmosphericProbe),
            (GuidedScienceMission::SaveEarthStarHop, 0) => {
                galaxy_map.as_deref().is_some_and(|g| g.is_open)
            }
            (GuidedScienceMission::SaveEarthStarHop, 1) => galaxy_map
                .as_deref()
                .is_some_and(|g| g.active_system_id != g.selected_target_id),
            (GuidedScienceMission::SaveEarthStarHop, 2) => galaxy_map
                .as_deref()
                .is_some_and(|g| g.cumulative_ships_launched > 0),
            _ => false,
        };
        if step_met {
            tutorial.advance_step();
        }
    }

    let visible = tutorial.is_open && !tutorial.dismissed && !hud_visibility.is_full_screen_clean;
    let target_display = if visible {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut banner_query {
        set_display_if_changed(&mut node, target_display);
    }
    if visible && let Ok(mut text) = text_query.single_mut() {
        set_text_if_changed(&mut text, tutorial.format_banner_text());
    }
}
