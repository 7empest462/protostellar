//! Stage 1 (Road to 1.0) tests: Title Screen, 5-tab Controls Drawer, Command Palette, and Transition Fade.

use protostellar::game::ui::command_palette::{
    COMMAND_PALETTE_ENTRIES, CommandPaletteState, ScenarioTransitionFade,
    filter_command_palette_entries,
};
use protostellar::game::ui::title_screen::TitleScreenState;
use protostellar::game::ui::types::{ControlsDrawerTab, HudVisibilityState, UiButtonAction};
use protostellar::utils::crash_report::LaunchOptions;

#[test]
fn title_screen_launch_options_and_transitions() {
    let default_opts = LaunchOptions::parse_cli_args(std::iter::empty::<&str>());
    assert!(!default_opts.skip_menu);

    let skip_opts = LaunchOptions::parse_cli_args(["--skip-menu"]);
    assert!(skip_opts.skip_menu);

    let mut ts = TitleScreenState::for_desktop_launch(false);
    assert!(ts.visible);
    ts.dismiss();
    assert!(!ts.visible);
    ts.open();
    assert!(ts.visible);
    assert!(!ts.saves_scanned);

    let skipped = TitleScreenState::for_desktop_launch(true);
    assert!(!skipped.visible);
}

#[test]
fn controls_drawer_tabs_and_tooltips_are_complete() {
    let vis = HudVisibilityState::default();
    assert_eq!(vis.active_controls_tab, ControlsDrawerTab::Tools);
    assert_eq!(ControlsDrawerTab::ALL.len(), 5);

    for tab in ControlsDrawerTab::ALL {
        assert_ne!(tab.label(), "");
        let tip = UiButtonAction::SelectControlsTab(tab).tooltip_description();
        assert!(
            !tip.is_empty(),
            "Controls tab {tab:?} must have a hover tooltip"
        );
    }

    assert_ne!(
        UiButtonAction::ToggleCommandPalette.tooltip_description(),
        ""
    );
    assert_ne!(UiButtonAction::OpenTitleScreen.tooltip_description(), "");
}

#[test]
fn command_palette_filtering_and_state_lifecycle() {
    let all = filter_command_palette_entries("");
    assert_eq!(all.len(), COMMAND_PALETTE_ENTRIES.len());
    assert!(all.len() >= 30);

    let painter = filter_command_palette_entries("painter");
    assert!(
        painter
            .iter()
            .any(|e| e.action == UiButtonAction::ApplySurfacePaintBrush),
        "Searching 'painter' should match Surface Painter Studio"
    );

    let science = filter_command_palette_entries("SCIENCE");
    assert!(
        science.len() >= 5,
        "Category filter 'SCIENCE' should match Science entries"
    );

    let mut state = CommandPaletteState::default();
    assert!(!state.is_open);
    state.toggle();
    assert!(state.is_open);
    state.query = "grav".to_string();
    state.selected_index = 2;
    state.close();
    assert!(!state.is_open);
    assert_eq!(state.query, "");
    assert_eq!(state.selected_index, 0);

    let fade = ScenarioTransitionFade::default();
    assert_eq!(fade.alpha, 0.0);
}
