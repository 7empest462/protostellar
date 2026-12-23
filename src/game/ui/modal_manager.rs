//! Centralized modal and drawer mutual exclusion manager.
//!
//! Ensures that opening any floating drawer or modal dialog automatically closes
//! other open floating drawers and modals so they do not overlap on screen.
//! Also provides inspection and closing of all open modals for the Escape key stack.

use crate::game::ui::builder_state::PlanetBuilderState;
use crate::game::ui::campaign_panel::CampaignPanelState;
use crate::game::ui::hazards_panel::HazardsPanelState;
use crate::game::ui::types::{
    HrDiagramPanelState, HudVisibilityState, TechTreePanelState, TelemetryPanelState,
    TrophiesPanelState, UiButtonAction,
};
use crate::simulation::geology::types::TimelineScrubber;

/// Identifier for floating modals and side drawers subject to mutual exclusion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveModalKind {
    None,
    PlanetBuilder,
    Telemetry,
    Trophies,
    TechTree,
    Campaign,
    Hazards,
    EpochScrubber,
    HrDiagram,
    ScenarioPresets,
    SavesManager,
    Observatory,
    TimelineBranches,
    ExperimentEditor,
    CampaignMap,
    CrashViewer,
}

/// Mutable reference bundle of all floating drawer and modal states.
#[derive(Default)]
pub struct ModalPanelStates<'a> {
    pub builder: Option<&'a mut PlanetBuilderState>,
    pub telemetry: Option<&'a mut TelemetryPanelState>,
    pub trophies: Option<&'a mut TrophiesPanelState>,
    pub tech_tree: Option<&'a mut TechTreePanelState>,
    pub campaign: Option<&'a mut CampaignPanelState>,
    pub hazards: Option<&'a mut HazardsPanelState>,
    pub scrubber: Option<&'a mut TimelineScrubber>,
    pub hr_diagram: Option<&'a mut HrDiagramPanelState>,
    pub visibility: Option<&'a mut HudVisibilityState>,
    pub saves: Option<&'a mut crate::game::ui::saves_panel::SavesPanelState>,
    pub observatory: Option<&'a mut crate::simulation::observatory::ObservatoryState>,
    pub timeline: Option<&'a mut crate::simulation::timeline::TimelineBranchTree>,
    pub experiment_editor: Option<&'a mut crate::simulation::experiments::ExperimentEditorState>,
    pub galaxy_map: Option<&'a mut crate::simulation::campaign::GalaxyCampaignMap>,
    pub crash_viewer: Option<&'a mut crate::game::ui::crash_viewer::CrashViewerPanelState>,
}

impl ModalPanelStates<'_> {
    /// Closes all conflicting modals and drawers except `keep_open`.
    /// When `keep_open` is `ActiveModalKind::None`, closes all open modals.
    /// Returns `true` if at least one modal was open and has been closed.
    pub fn close_conflicting_modals(&mut self, keep_open: ActiveModalKind) -> bool {
        let mut closed_any = false;

        if keep_open != ActiveModalKind::PlanetBuilder
            && let Some(ref mut b) = self.builder
            && b.is_open
        {
            b.is_open = false;
            b.click_to_spawn_mode = false;
            b.slingshot_launch_mode = false;
            b.clear_launch_drag();
            closed_any = true;
        }
        if keep_open != ActiveModalKind::Telemetry
            && let Some(ref mut t) = self.telemetry
            && t.is_open
        {
            t.is_open = false;
            closed_any = true;
        }
        if keep_open != ActiveModalKind::Trophies
            && let Some(ref mut tr) = self.trophies
            && tr.is_open
        {
            tr.is_open = false;
            closed_any = true;
        }
        if keep_open != ActiveModalKind::TechTree
            && let Some(ref mut tt) = self.tech_tree
            && tt.is_open
        {
            tt.is_open = false;
            closed_any = true;
        }
        if keep_open != ActiveModalKind::Campaign
            && let Some(ref mut c) = self.campaign
            && c.is_open
        {
            c.is_open = false;
            closed_any = true;
        }
        if keep_open != ActiveModalKind::Hazards
            && let Some(ref mut h) = self.hazards
            && h.is_open
        {
            h.is_open = false;
            closed_any = true;
        }
        if keep_open != ActiveModalKind::EpochScrubber
            && let Some(ref mut s) = self.scrubber
            && s.is_open
        {
            s.is_open = false;
            closed_any = true;
        }
        if keep_open != ActiveModalKind::HrDiagram
            && let Some(ref mut hr) = self.hr_diagram
            && hr.is_open
        {
            hr.is_open = false;
            closed_any = true;
        }
        if keep_open != ActiveModalKind::ScenarioPresets
            && let Some(ref mut v) = self.visibility
            && v.scenarios_is_open
        {
            v.scenarios_is_open = false;
            v.scenarios_minimized = true;
            closed_any = true;
        }
        if keep_open != ActiveModalKind::SavesManager
            && let Some(ref mut saves) = self.saves
            && saves.is_open
        {
            saves.is_open = false;
            saves.pending_delete_idx = None;
            closed_any = true;
        }
        if keep_open != ActiveModalKind::Observatory
            && let Some(ref mut obs) = self.observatory
            && obs.is_open
        {
            obs.is_open = false;
            closed_any = true;
        }
        if keep_open != ActiveModalKind::TimelineBranches
            && let Some(ref mut tl) = self.timeline
            && tl.is_open
        {
            tl.is_open = false;
            closed_any = true;
        }
        if keep_open != ActiveModalKind::ExperimentEditor
            && let Some(ref mut exp) = self.experiment_editor
            && exp.is_open
        {
            exp.is_open = false;
            closed_any = true;
        }
        if keep_open != ActiveModalKind::CampaignMap
            && let Some(ref mut gm) = self.galaxy_map
            && gm.is_open
        {
            gm.is_open = false;
            closed_any = true;
        }
        if keep_open != ActiveModalKind::CrashViewer
            && let Some(ref mut cv) = self.crash_viewer
            && cv.is_open
        {
            cv.is_open = false;
            closed_any = true;
        }

        closed_any
    }

    /// Returns `true` if any floating modal or drawer is currently open.
    pub fn has_any_open_modal(&self) -> bool {
        self.builder.as_ref().is_some_and(|b| b.is_open)
            || self.telemetry.as_ref().is_some_and(|t| t.is_open)
            || self.trophies.as_ref().is_some_and(|tr| tr.is_open)
            || self.tech_tree.as_ref().is_some_and(|tt| tt.is_open)
            || self.campaign.as_ref().is_some_and(|c| c.is_open)
            || self.hazards.as_ref().is_some_and(|h| h.is_open)
            || self.scrubber.as_ref().is_some_and(|s| s.is_open)
            || self.hr_diagram.as_ref().is_some_and(|hr| hr.is_open)
            || self
                .visibility
                .as_ref()
                .is_some_and(|v| v.scenarios_is_open)
            || self.saves.as_ref().is_some_and(|s| s.is_open)
            || self.observatory.as_ref().is_some_and(|o| o.is_open)
            || self.timeline.as_ref().is_some_and(|tl| tl.is_open)
            || self.experiment_editor.as_ref().is_some_and(|e| e.is_open)
            || self.galaxy_map.as_ref().is_some_and(|gm| gm.is_open)
            || self.crash_viewer.as_ref().is_some_and(|cv| cv.is_open)
    }

    /// If the given button action opened a modal or drawer, automatically closes all conflicting ones.
    pub fn enforce_mutual_exclusion_for_action(&mut self, action: &UiButtonAction) {
        let opened_modal = match action {
            UiButtonAction::TogglePlanetBuilder
                if self.builder.as_ref().is_some_and(|b| b.is_open) =>
            {
                Some(ActiveModalKind::PlanetBuilder)
            }
            UiButtonAction::ToggleTelemetryPanel
                if self.telemetry.as_ref().is_some_and(|t| t.is_open) =>
            {
                Some(ActiveModalKind::Telemetry)
            }
            UiButtonAction::ToggleTrophiesPanel
                if self.trophies.as_ref().is_some_and(|tr| tr.is_open) =>
            {
                Some(ActiveModalKind::Trophies)
            }
            UiButtonAction::ToggleTechTreePanel
                if self.tech_tree.as_ref().is_some_and(|tt| tt.is_open) =>
            {
                Some(ActiveModalKind::TechTree)
            }
            UiButtonAction::ToggleCampaignPanel
                if self.campaign.as_ref().is_some_and(|c| c.is_open) =>
            {
                Some(ActiveModalKind::Campaign)
            }
            UiButtonAction::ToggleHazardsPanel
                if self.hazards.as_ref().is_some_and(|h| h.is_open) =>
            {
                Some(ActiveModalKind::Hazards)
            }
            UiButtonAction::ToggleEpochScrubberPanel
                if self.scrubber.as_ref().is_some_and(|s| s.is_open) =>
            {
                Some(ActiveModalKind::EpochScrubber)
            }
            UiButtonAction::ToggleHrDiagram
                if self.hr_diagram.as_ref().is_some_and(|hr| hr.is_open) =>
            {
                Some(ActiveModalKind::HrDiagram)
            }
            UiButtonAction::ToggleScenariosPanel
                if self
                    .visibility
                    .as_ref()
                    .is_some_and(|v| v.scenarios_is_open) =>
            {
                Some(ActiveModalKind::ScenarioPresets)
            }
            UiButtonAction::ToggleSavesPanel if self.saves.as_ref().is_some_and(|s| s.is_open) => {
                Some(ActiveModalKind::SavesManager)
            }
            UiButtonAction::ToggleObservatoryPanel
                if self.observatory.as_ref().is_some_and(|o| o.is_open) =>
            {
                Some(ActiveModalKind::Observatory)
            }
            UiButtonAction::ToggleTimelinePanel
                if self.timeline.as_ref().is_some_and(|tl| tl.is_open) =>
            {
                Some(ActiveModalKind::TimelineBranches)
            }
            UiButtonAction::ToggleExperimentEditorPanel
                if self.experiment_editor.as_ref().is_some_and(|e| e.is_open) =>
            {
                Some(ActiveModalKind::ExperimentEditor)
            }
            UiButtonAction::ToggleGalaxyMapPanel
                if self.galaxy_map.as_ref().is_some_and(|gm| gm.is_open) =>
            {
                Some(ActiveModalKind::CampaignMap)
            }
            UiButtonAction::ToggleCrashViewerPanel
                if self.crash_viewer.as_ref().is_some_and(|cv| cv.is_open) =>
            {
                Some(ActiveModalKind::CrashViewer)
            }
            _ => None,
        };

        if let Some(keep_open) = opened_modal {
            self.close_conflicting_modals(keep_open);
        }
    }
}

/// Centralized helper function to close all conflicting modals except `keep_open`.
pub fn close_conflicting_modals(keep_open: ActiveModalKind, states: &mut ModalPanelStates) -> bool {
    states.close_conflicting_modals(keep_open)
}
