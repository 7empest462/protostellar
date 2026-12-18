//! In-app Crash-Report Viewer, safe-mode startup handler, and live tick ring-buffer recorder (Milestone 28).

use std::path::{Path, PathBuf};

use bevy::prelude::*;

use crate::game::ui::types::{HudButton, NotificationToast, UiButtonAction, create_compact_button};
use crate::simulation::components::CelestialBody;
use crate::simulation::experiments::ExperimentEditorState;
use crate::simulation::resources::{ParticleDensityTier, SimTime, SimulationConfig, TimeWarp};
use crate::simulation::scenarios::ActiveScenarioState;
use crate::utils::crash_report::{
    CRASH_REPORTS_DIR, CrashReportBundle, LaunchOptions, SimulationTickRecord,
    format_crash_report_summary, list_crash_reports_in_dir, record_simulation_tick,
    set_crash_safe_mode_flag,
};

/// State for the in-app Crash-Report Viewer & Safe Mode diagnostic drawer.
#[derive(Resource, Debug, Clone, Default)]
pub struct CrashViewerPanelState {
    pub is_open: bool,
    pub selected_index: usize,
    pub reports: Vec<(PathBuf, CrashReportBundle)>,
    pub safe_mode_active: bool,
}

impl CrashViewerPanelState {
    /// Reloads crash report bundles from `dir`, clamping the selected index.
    pub fn refresh_from_dir(&mut self, dir: &Path) {
        self.reports = list_crash_reports_in_dir(dir);
        if self.reports.is_empty() {
            self.selected_index = 0;
        } else if self.selected_index >= self.reports.len() {
            self.selected_index = self.reports.len() - 1;
        }
    }

    /// Steps the selected crash report index forward or backward with wrap-around.
    pub fn cycle_selected(&mut self, delta: isize) {
        if self.reports.is_empty() {
            self.selected_index = 0;
            return;
        }
        let len = self.reports.len().cast_signed();
        let next = (self.selected_index.cast_signed() + delta).rem_euclid(len);
        self.selected_index = next.cast_unsigned();
    }

    /// Formats the diagnostic summary shown inside the Crash-Report Viewer panel.
    pub fn format_panel_body(&self) -> String {
        let mode_line = if self.safe_mode_active {
            "Launch Mode: SAFE MODE (CPU Fallback | 100k Swarm Cap | Paused)"
        } else {
            "Launch Mode: Standard (WGPU Compute Enabled)"
        };

        let Some((path, bundle)) = self.reports.get(self.selected_index) else {
            return format!(
                "{mode_line}\n\nNo crash reports found in `{CRASH_REPORTS_DIR}/`.\nStructured JSON panic bundles (OS, seed, last 50 ticks, backtrace) appear here automatically if a crash occurs.\nCLI flags: --safe-mode | --crash-viewer | --list-crashes"
            );
        };

        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("crash.json");
        format!(
            "{mode_line}\nReport {}/{} — {}\n\n{}",
            self.selected_index + 1,
            self.reports.len(),
            file_name,
            format_crash_report_summary(bundle),
        )
    }
}

/// Marker component for the floating Crash-Report Viewer drawer.
#[derive(Component)]
pub struct CrashViewerPanelRoot;

/// Marker component for the live body text inside the Crash-Report Viewer drawer.
#[derive(Component)]
pub struct CrashViewerPanelBodyText;

/// Spawns the floating Crash-Report Viewer panel inside the HUD root container.
pub fn spawn_crash_viewer_panel(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            CrashViewerPanelRoot,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(74.0),
                left: Val::Percent(50.0),
                margin: UiRect::left(Val::Px(-240.0)),
                width: Val::Px(480.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(10.0)),
                border: UiRect::all(Val::Px(1.5)),
                display: Display::None,
                row_gap: Val::Px(6.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.05, 0.10, 0.94)),
            BorderColor::all(Color::srgba(0.85, 0.45, 0.35, 0.80)),
            ZIndex(65),
            Name::new("CrashViewerPanel"),
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    width: Val::Percent(100.0),
                    ..default()
                })
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new("🩺 LAUNCHER DIAGNOSTICS & CRASH-REPORT VIEWER"),
                        TextFont {
                            font_size: FontSize::Px(11.5),
                            ..default()
                        },
                        TextColor(Color::srgb(1.0, 0.68, 0.55)),
                    ));
                    create_compact_button(
                        hdr,
                        UiButtonAction::ToggleCrashViewerPanel,
                        "✕",
                        Color::srgba(0.24, 0.08, 0.10, 0.90),
                        Color::srgb(1.0, 0.55, 0.55),
                    );
                });

            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(4.0),
                    row_gap: Val::Px(3.0),
                    ..default()
                })
                .with_children(|bar| {
                    create_compact_button(
                        bar,
                        UiButtonAction::CrashViewerRefresh,
                        "🔄 Refresh",
                        Color::srgba(0.06, 0.16, 0.24, 0.90),
                        Color::srgb(0.45, 0.90, 1.0),
                    );
                    create_compact_button(
                        bar,
                        UiButtonAction::CrashViewerCycle(-1),
                        "◀ Prev",
                        Color::srgba(0.12, 0.14, 0.22, 0.90),
                        Color::srgb(0.75, 0.85, 1.0),
                    );
                    create_compact_button(
                        bar,
                        UiButtonAction::CrashViewerCycle(1),
                        "Next ▶",
                        Color::srgba(0.12, 0.14, 0.22, 0.90),
                        Color::srgb(0.75, 0.85, 1.0),
                    );
                    bar.spawn((
                        HudButton,
                        UiButtonAction::ToggleSafeMode,
                        Node {
                            padding: UiRect::axes(Val::Px(6.0), Val::Px(2.5)),
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.22, 0.14, 0.04, 0.90)),
                        BorderColor::all(Color::srgba(1.0, 0.75, 0.30, 0.70)),
                    ))
                    .with_children(|btn| {
                        btn.spawn((
                            Text::new("🛡️ Toggle Safe Mode"),
                            TextFont {
                                font_size: FontSize::Px(10.0),
                                ..default()
                            },
                            TextColor(Color::srgb(1.0, 0.82, 0.42)),
                            Pickable::IGNORE,
                        ));
                    });
                });

            panel.spawn((
                Text::new("No crash reports found."),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.86, 0.92, 0.98)),
                CrashViewerPanelBodyText,
            ));
        });
}

/// Synchronizes Crash-Report Viewer visibility and formatted diagnostic text.
pub fn update_crash_viewer_panel_ui(
    state: Res<CrashViewerPanelState>,
    mut root_q: Query<&mut Node, With<CrashViewerPanelRoot>>,
    mut body_q: Query<&mut Text, With<CrashViewerPanelBodyText>>,
) {
    let target = if state.is_open {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in root_q.iter_mut() {
        if node.display != target {
            node.display = target;
        }
    }
    if !state.is_open {
        return;
    }

    let formatted = state.format_panel_body();
    for mut txt in body_q.iter_mut() {
        if txt.0 != formatted {
            txt.0.clone_from(&formatted);
        }
    }
}

/// Applies cross-platform [`LaunchOptions`] (`--safe-mode`, `--crash-viewer`, `--scenario=`) at startup.
pub fn apply_safe_mode_launch_options_system(
    launch: Option<Res<LaunchOptions>>,
    mut config: ResMut<SimulationConfig>,
    mut time_warp: ResMut<TimeWarp>,
    mut viewer: ResMut<CrashViewerPanelState>,
    mut toast: Option<ResMut<NotificationToast>>,
    mut load_writer: Option<MessageWriter<crate::simulation::scenarios::LoadScenarioEvent>>,
) {
    let Some(opts) = launch else {
        return;
    };

    if opts.safe_mode {
        config.enable_gpu_compute = false;
        config.particle_density = ParticleDensityTier::Standard100k;
        config.target_particle_count = ParticleDensityTier::Standard100k.particle_count() as usize;
        time_warp.is_paused = true;
        viewer.safe_mode_active = true;
        set_crash_safe_mode_flag(true);
        if let Some(ref mut t) = toast {
            t.message = "🛡️ Safe Mode Active (CPU Fallback | 100k Swarm | Paused)".to_string();
            t.timer = 4.0;
        }
    }

    if opts.open_crash_viewer {
        let dir = crate::utils::app_paths::crash_reports_dir();
        viewer.refresh_from_dir(&dir);
        viewer.is_open = true;
    }

    if let Some(ref name) = opts.initial_scenario
        && let Some(preset) = parse_launch_scenario_preset(name)
        && let Some(ref mut w) = load_writer
    {
        w.write(crate::simulation::scenarios::LoadScenarioEvent(preset));
    }
}

fn parse_launch_scenario_preset(raw: &str) -> Option<crate::simulation::scenarios::ScenarioPreset> {
    use crate::simulation::scenarios::ScenarioPreset;
    let key = raw.trim().to_ascii_lowercase();
    match key.as_str() {
        "solar" | "solarsystem" | "sol" | "solarnebulammsn" => {
            Some(ScenarioPreset::SolarNebulaMmsn)
        }
        "genesis" | "accretiondiskgenesis" => Some(ScenarioPreset::AccretionDiskGenesis),
        "trappist" | "trappist1" | "trappist1system" => Some(ScenarioPreset::Trappist1System),
        "kepler16" | "kepler16circumbinary" => Some(ScenarioPreset::Kepler16Circumbinary),
        "alphacen" | "alphacentauri" | "alphacentauritriple" => {
            Some(ScenarioPreset::AlphaCentauriTriple)
        }
        "hotjupiter" | "hotjupitermigration" => Some(ScenarioPreset::HotJupiterMigration),
        "rogue" | "rogueplanet" | "rogueplanetflyby" => Some(ScenarioPreset::RoguePlanetFlyby),
        "dyingsun" | "dyingsunexodus" => Some(ScenarioPreset::DyingSunExodus),
        "pulsar" | "pulsarsystem" => Some(ScenarioPreset::PulsarSystem),
        "magnetar" | "magnetaroutburst" => Some(ScenarioPreset::MagnetarOutburst),
        "sgr" | "sagittariusastar" => Some(ScenarioPreset::SagittariusAStar),
        "gmc" | "molecularcloud" | "molecularcloudcluster" => {
            Some(ScenarioPreset::MolecularCloudCluster)
        }
        "galaxy" | "galacticcollision" => Some(ScenarioPreset::GalacticCollision),
        _ => None,
    }
}

/// Periodically appends live simulation ticks into the 50-entry crash telemetry ring buffer.
pub fn record_crash_telemetry_tick_system(
    sim_time: Res<SimTime>,
    config: Res<SimulationConfig>,
    scenario: Option<Res<ActiveScenarioState>>,
    editor: Option<Res<ExperimentEditorState>>,
    bodies: Query<(), With<CelestialBody>>,
    mut last_recorded_step: Local<u64>,
) {
    if sim_time.step_count == *last_recorded_step && *last_recorded_step > 0 {
        return;
    }
    *last_recorded_step = sim_time.step_count;

    let scenario_name = scenario.as_ref().map_or_else(
        || "Custom".to_string(),
        |s| format!("{:?}", s.current_preset),
    );
    let scenario_seed = editor.as_ref().map_or(42, |e| e.definition.base_seed);

    record_simulation_tick(SimulationTickRecord {
        step_count: sim_time.step_count,
        elapsed_years: sim_time.elapsed_years,
        body_count: bodies.iter().count(),
        active_particles: config.active_particles,
        scenario_name,
        scenario_seed,
    });
}
