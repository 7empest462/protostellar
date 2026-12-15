//! Compact Settings & Display Units drawer (Temperature K/°C/°F, Distance Auto km/mi, Quality, Keymap).

use std::sync::atomic::{AtomicU8, Ordering};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::game::diagnostics::LivePerformanceBenchmark;
use crate::game::ui::sci_fi_widgets::{css_grid_node, spawn_sci_fi_toggle_row};
use crate::game::ui::types::{UiButtonAction, create_compact_button};
use crate::game::ui::window_frame::{
    DraggableWindowRoot, draggable_title_bar_bundle, spawn_drag_grip_dots,
    spawn_window_dock_reset_button,
};
use crate::rendering::camera_bookmarks::CameraBookmarksState;
use crate::rendering::capture::PublicationCaptureSettings;
use crate::simulation::probes::ProbeMissionPlannerState;

/// Display temperature scale used across Inspector, Hover Card, and Selection banners.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TemperatureUnit {
    #[default]
    Kelvin,
    Celsius,
    Fahrenheit,
}

impl TemperatureUnit {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Kelvin => "Kelvin (K)",
            Self::Celsius => "Celsius (°C)",
            Self::Fahrenheit => "Fahrenheit (°F)",
        }
    }

    pub const fn short_symbol(self) -> &'static str {
        match self {
            Self::Kelvin => "K",
            Self::Celsius => "°C",
            Self::Fahrenheit => "°F",
        }
    }

    pub const fn cycle(self) -> Self {
        match self {
            Self::Kelvin => Self::Celsius,
            Self::Celsius => Self::Fahrenheit,
            Self::Fahrenheit => Self::Kelvin,
        }
    }

    /// Converts a physical temperature in Kelvin to the selected display unit.
    pub fn convert(self, kelvin: f64) -> f64 {
        let k = if kelvin.is_finite() {
            kelvin.max(0.0)
        } else {
            0.0
        };
        match self {
            Self::Kelvin => k,
            Self::Celsius => k - 273.15,
            Self::Fahrenheit => (k - 273.15) * 9.0 / 5.0 + 32.0,
        }
    }

    /// Formats a physical temperature in Kelvin using the selected unit (e.g., `288 K`, `15 °C`, `59 °F`).
    pub fn format_temp(self, kelvin: f64) -> String {
        let val = self.convert(kelvin);
        format!("{val:.0} {}", self.short_symbol())
    }
}

/// Global user preferences for display units and the Settings panel state.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
pub struct UserDisplaySettings {
    pub is_open: bool,
    pub temperature_unit: TemperatureUnit,
}

impl UserDisplaySettings {
    pub fn format_temp(&self, kelvin: f64) -> String {
        self.temperature_unit.format_temp(kelvin)
    }
}

static ACTIVE_TEMPERATURE_UNIT: AtomicU8 = AtomicU8::new(0);

/// Updates the active global HUD temperature unit (`0 = K`, `1 = °C`, `2 = °F`).
pub fn set_active_temperature_unit(unit: TemperatureUnit) {
    let code = match unit {
        TemperatureUnit::Kelvin => 0,
        TemperatureUnit::Celsius => 1,
        TemperatureUnit::Fahrenheit => 2,
    };
    ACTIVE_TEMPERATURE_UNIT.store(code, Ordering::Relaxed);
}

/// Returns the active global HUD temperature unit.
pub fn active_temperature_unit() -> TemperatureUnit {
    match ACTIVE_TEMPERATURE_UNIT.load(Ordering::Relaxed) {
        1 => TemperatureUnit::Celsius,
        2 => TemperatureUnit::Fahrenheit,
        _ => TemperatureUnit::Kelvin,
    }
}

/// Formats a temperature in Kelvin using the active HUD [`TemperatureUnit`].
pub fn format_display_temperature(kelvin: f64) -> String {
    active_temperature_unit().format_temp(kelvin)
}

/// Marker component for the floating Settings & Units panel container.
#[derive(Component)]
pub struct SettingsPanelRoot;

/// Marker component for the live settings summary text.
#[derive(Component)]
pub struct SettingsPanelSummaryText;

/// Spawns the compact floating Settings & Display Units drawer.
pub fn spawn_settings_panel(parent: &mut ChildSpawnerCommands) {
    let root_node = Node {
        position_type: PositionType::Absolute,
        top: Val::Px(74.0),
        left: Val::Percent(50.0),
        margin: UiRect::left(Val::Px(-220.0)),
        width: Val::Px(440.0),
        flex_direction: FlexDirection::Column,
        padding: UiRect::all(Val::Px(10.0)),
        border: UiRect::all(Val::Px(1.5)),
        border_radius: BorderRadius::all(Val::Px(6.0)),
        display: Display::None,
        row_gap: Val::Px(7.0),
        ..default()
    };
    parent
        .spawn((
            SettingsPanelRoot,
            DraggableWindowRoot::from_node(&root_node),
            bevy::ui::FocusPolicy::Block,
            root_node,
            BackgroundColor(Color::srgba(0.02, 0.05, 0.10, 0.94)),
            BorderColor::all(Color::srgba(0.35, 0.72, 1.0, 0.78)),
            ZIndex(66),
            Name::new("SettingsPanel"),
        ))
        .with_children(|panel| {
            panel
                .spawn(draggable_title_bar_bundle())
                .with_children(|hdr| {
                    hdr.spawn((
                        Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(6.0),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|left| {
                        spawn_drag_grip_dots(left, Color::srgb(0.55, 0.90, 1.0));
                        left.spawn((
                            Text::new("⚙️ SETTINGS & DISPLAY UNITS"),
                            TextFont {
                                font_size: FontSize::Px(11.5),
                                ..default()
                            },
                            TextColor(Color::srgb(0.55, 0.90, 1.0)),
                            Pickable::IGNORE,
                        ));
                    });
                    hdr.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(4.0),
                        ..default()
                    })
                    .with_children(|btns| {
                        spawn_window_dock_reset_button(btns);
                        create_compact_button(
                            btns,
                            UiButtonAction::ToggleSettingsPanel,
                            "✕",
                            Color::srgba(0.22, 0.08, 0.12, 0.90),
                            Color::srgb(1.0, 0.50, 0.58),
                        );
                    });
                });

            panel.spawn((
                Text::new("Temperature: Kelvin (K)"),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.84, 0.92, 0.98)),
                SettingsPanelSummaryText,
            ));

            panel
                .spawn(css_grid_node(2, 5.0, 4.0))
                .with_children(|grid| {
                    create_compact_button(
                        grid,
                        UiButtonAction::CycleTemperatureUnit,
                        "🌡️ Temp: K / °C / °F",
                        Color::srgba(0.20, 0.10, 0.06, 0.90),
                        Color::srgb(1.0, 0.72, 0.42),
                    );
                    create_compact_button(
                        grid,
                        UiButtonAction::CycleDistanceUnit,
                        "📏 Distance: Auto km / mi",
                        Color::srgba(0.06, 0.16, 0.24, 0.90),
                        Color::srgb(0.50, 0.92, 1.0),
                    );
                    spawn_sci_fi_toggle_row(
                        grid,
                        "👁️ Scale Bar",
                        UiButtonAction::TogglePublicationScaleBar,
                        Color::srgb(0.72, 0.88, 1.0),
                    );
                    spawn_sci_fi_toggle_row(
                        grid,
                        "⚡ Auto-Quality",
                        UiButtonAction::ToggleAutoQualityGovernor,
                        Color::srgb(0.48, 0.95, 0.62),
                    );
                    create_compact_button(
                        grid,
                        UiButtonAction::CycleKeymapProfile,
                        "⌨️ Keymap Preset",
                        Color::srgba(0.14, 0.12, 0.22, 0.90),
                        Color::srgb(0.80, 0.72, 1.0),
                    );
                    create_compact_button(
                        grid,
                        UiButtonAction::CycleProbeMissionPreset,
                        "🛰️ Probe Mission Plan",
                        Color::srgba(0.06, 0.16, 0.26, 0.90),
                        Color::srgb(0.45, 0.92, 1.0),
                    );
                    create_compact_button(
                        grid,
                        UiButtonAction::CycleSpacecraftFailureMode,
                        "🛠️ Probe Wear Mode",
                        Color::srgba(0.22, 0.14, 0.05, 0.90),
                        Color::srgb(1.0, 0.78, 0.40),
                    );
                    create_compact_button(
                        grid,
                        UiButtonAction::ToggleCrashViewerPanel,
                        "🩺 Crash Reports & Safe Mode",
                        Color::srgba(0.22, 0.10, 0.08, 0.90),
                        Color::srgb(1.0, 0.68, 0.55),
                    );
                    create_compact_button(
                        grid,
                        UiButtonAction::RunScientificValidationSuite,
                        "🧪 Run Validation Suite",
                        Color::srgba(0.06, 0.20, 0.18, 0.90),
                        Color::srgb(0.45, 0.96, 0.80),
                    );
                });
        });
}

/// Synchronizes the Settings panel visibility and live configuration readout.
#[allow(
    clippy::too_many_arguments,
    reason = "Reads display, capture, benchmark, keymap, and probe planner settings for the Settings panel"
)]
pub fn update_settings_panel_ui(
    settings: Res<UserDisplaySettings>,
    capture: Option<Res<PublicationCaptureSettings>>,
    benchmark: Option<Res<LivePerformanceBenchmark>>,
    bookmarks: Option<Res<CameraBookmarksState>>,
    planner: Option<Res<ProbeMissionPlannerState>>,
    failure_cfg: Option<Res<crate::simulation::probes::SpacecraftFailureSettings>>,
    mut root_q: Query<&mut Node, With<SettingsPanelRoot>>,
    mut summary_q: Query<&mut Text, With<SettingsPanelSummaryText>>,
) {
    set_active_temperature_unit(settings.temperature_unit);
    let target = if settings.is_open {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in root_q.iter_mut() {
        if node.display != target {
            node.display = target;
        }
    }
    if !settings.is_open {
        return;
    }

    let (dist_label, bar_state) = capture
        .as_deref()
        .map_or(("Auto (AU → km)", "Visible"), |c| {
            (
                c.scale_unit.label(),
                if c.show_scale_bar {
                    "Visible"
                } else {
                    "Hidden"
                },
            )
        });
    let auto_qual = benchmark
        .as_deref()
        .map_or("OFF", |b| if b.auto_quality_enabled { "ON" } else { "OFF" });
    let keymap = bookmarks
        .as_deref()
        .map_or("Default", |b| b.keymap_profile.label());
    let probe_plan = planner.as_deref().map_or("Full Multi-Band Survey", |p| {
        p.default_survey_target.label()
    });
    let wear_mode = failure_cfg
        .as_deref()
        .map_or("Realistic Wear", |f| f.mode.label());

    let summary = format!(
        "• Temperature Scale: {}\n• Scale Bar Units: {} ({})\n• Auto-Quality Governor: {}\n• Keymap Preset: {}\n• Default Probe Mission: {}\n• Probe Wear & Failures: {}",
        settings.temperature_unit.label(),
        dist_label,
        bar_state,
        auto_qual,
        keymap,
        probe_plan,
        wear_mode,
    );

    for mut txt in summary_q.iter_mut() {
        if txt.0 != summary {
            txt.0.clone_from(&summary);
        }
    }
}
