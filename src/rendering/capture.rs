//! Publication-ready media capture, astronomical scale bar, and reproducible metadata overlays (Milestone 27).
//!
//! Provides an interactive HUD astronomical scale bar (AU / km / R_earth) with epoch timestamp
//! and scenario seed badge, plus clean SVG overlay plate + JSON sidecar capture export to
//! `exports/captures/` and frame-sequence manifest recording for timelapse / MP4 assembly.

use std::fs;
use std::path::{Path, PathBuf};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::game::diagnostics::LivePerformanceBenchmark;
use crate::game::ui::NotificationToast;
use crate::rendering::camera::PanOrbitCamera;
use crate::simulation::components::CelestialBody;
use crate::simulation::cosmology::{COSMOLOGY_BOX_SIZE_CMPC, CosmologyState};
use crate::simulation::experiments::ExperimentEditorState;
use crate::simulation::resources::{SimTime, SimulationConfig};
use crate::simulation::scenarios::ActiveScenarioState;
use crate::utils::constants::{AU_TO_KM, EARTH_RADIUS_KM};

/// Conversion factor from kilometers to statute miles.
pub const KM_TO_MILES: f64 = 0.621_371_192_237_334;

/// Astronomical Units per Julian light-year (`9.4607304725808e12 km / 1.495978707e8 km`).
pub const AU_PER_LIGHT_YEAR: f64 = 63_241.077_084_266_28;

/// Light-years per Megaparsec (`3.261563777e6 ly / Mpc`).
pub const LIGHT_YEARS_PER_MPC: f64 = 3_261_563.777;

/// Computes a 1–2–5 nice-number **proper cosmological scale bar** label and physical width (in ly)
/// for `ScenarioPreset::BigBangCosmology`, mapping 3D scene render units to the real expanding
/// `200 cMpc × a(t)` ΛCDM physical volume (from km/AU during early inflation up to Mly / Gly).
#[must_use]
pub fn compute_cosmological_scale_bar(
    camera_radius_render: f64,
    universe_visual_radius: f64,
    scale_factor_a: f64,
) -> (String, f64) {
    let box_diameter_render = (2.0 * universe_visual_radius).max(1.0);
    let proper_box_ly =
        (COSMOLOGY_BOX_SIZE_CMPC * LIGHT_YEARS_PER_MPC * scale_factor_a.max(1e-30)).max(1e-24);
    let ly_per_render_unit = proper_box_ly / box_diameter_render;
    let raw_ly = (camera_radius_render.max(1e-6) * 0.22) * ly_per_render_unit;

    if raw_ly >= 1.0e9 {
        let nice_gly = snap_to_1_2_5(raw_ly / 1.0e9);
        let label = if nice_gly >= 10.0 {
            format!("{nice_gly:.0} Gly")
        } else {
            format!("{nice_gly:.1} Gly")
        };
        (label, nice_gly * 1.0e9)
    } else if raw_ly >= 1.0e6 {
        let nice_mly = snap_to_1_2_5(raw_ly / 1.0e6);
        let label = if nice_mly >= 10.0 {
            format!("{nice_mly:.0} Mly")
        } else {
            format!("{nice_mly:.1} Mly")
        };
        (label, nice_mly * 1.0e6)
    } else if raw_ly >= 1.0e3 {
        let nice_kly = snap_to_1_2_5(raw_ly / 1.0e3);
        let label = if nice_kly >= 10.0 {
            format!("{nice_kly:.0} kly")
        } else {
            format!("{nice_kly:.1} kly")
        };
        (label, nice_kly * 1.0e3)
    } else if raw_ly >= 0.01 {
        let nice_ly = snap_to_1_2_5(raw_ly);
        let label = if nice_ly >= 1.0 {
            format!("{nice_ly:.0} ly")
        } else {
            format!("{nice_ly:.2} ly")
        };
        (label, nice_ly)
    } else {
        let raw_au = raw_ly * AU_PER_LIGHT_YEAR;
        if raw_au >= 0.01 {
            let nice_au = snap_to_1_2_5(raw_au);
            let label = if nice_au >= 1.0 {
                format!("{nice_au:.0} AU")
            } else {
                format!("{nice_au:.2} AU")
            };
            (label, nice_au / AU_PER_LIGHT_YEAR)
        } else {
            let raw_km = raw_au * AU_TO_KM;
            let nice_km = snap_to_1_2_5(raw_km);
            let label = if nice_km >= 1.0e6 {
                format!("{:.0}M km", nice_km / 1.0e6)
            } else if nice_km >= 1.0e3 {
                format!("{:.0}k km", nice_km / 1.0e3)
            } else if nice_km >= 1.0 {
                format!("{nice_km:.0} km")
            } else {
                format!("{nice_km:.1e} km")
            };
            (label, nice_km / (AU_TO_KM * AU_PER_LIGHT_YEAR))
        }
    }
}

/// Physical unit displayed on the publication astronomical scale bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ScaleBarUnit {
    /// Automatically uses km when zoomed close (`< 0.01 AU`), AU at orbital scales, and ly at interstellar scales (`>= 0.1 ly`).
    #[default]
    AutoMetric,
    /// Automatically uses miles when zoomed close (`< 0.01 AU`), AU at orbital scales, and ly at interstellar scales (`>= 0.1 ly`).
    AutoImperial,
    AstronomicalUnits,
    LightYears,
    Kilometers,
    Miles,
    EarthRadii,
}

impl ScaleBarUnit {
    pub const fn label(self) -> &'static str {
        match self {
            Self::AutoMetric => "Auto (ly / AU / km)",
            Self::AutoImperial => "Auto (ly / AU / mi)",
            Self::AstronomicalUnits => "AU",
            Self::LightYears => "ly",
            Self::Kilometers => "km",
            Self::Miles => "mi",
            Self::EarthRadii => "R⊕",
        }
    }

    pub const fn cycle(self) -> Self {
        match self {
            Self::AutoMetric => Self::AutoImperial,
            Self::AutoImperial => Self::Kilometers,
            Self::Kilometers => Self::Miles,
            Self::Miles => Self::EarthRadii,
            Self::EarthRadii => Self::AstronomicalUnits,
            Self::AstronomicalUnits => Self::LightYears,
            Self::LightYears => Self::AutoMetric,
        }
    }
}

/// Computes a 1–2–5 nice-number astronomical scale bar label and physical width in AU
/// from the current orbital camera distance.
pub fn compute_astronomical_scale_bar(camera_radius_au: f64, unit: ScaleBarUnit) -> (String, f64) {
    let raw_au = if camera_radius_au.is_finite() {
        (camera_radius_au * 0.22).max(1e-7)
    } else {
        0.2
    };

    let effective_unit = match unit {
        ScaleBarUnit::AutoMetric => {
            if raw_au < 0.01 {
                ScaleBarUnit::Kilometers
            } else if raw_au >= AU_PER_LIGHT_YEAR * 0.1 {
                ScaleBarUnit::LightYears
            } else {
                ScaleBarUnit::AstronomicalUnits
            }
        }
        ScaleBarUnit::AutoImperial => {
            if raw_au < 0.01 {
                ScaleBarUnit::Miles
            } else if raw_au >= AU_PER_LIGHT_YEAR * 0.1 {
                ScaleBarUnit::LightYears
            } else {
                ScaleBarUnit::AstronomicalUnits
            }
        }
        other => other,
    };

    let au_to_mi = AU_TO_KM * KM_TO_MILES;
    let (raw_in_unit, unit_to_au) = match effective_unit {
        ScaleBarUnit::AstronomicalUnits | ScaleBarUnit::AutoMetric | ScaleBarUnit::AutoImperial => {
            (raw_au, 1.0)
        }
        ScaleBarUnit::LightYears => (raw_au / AU_PER_LIGHT_YEAR, AU_PER_LIGHT_YEAR),
        ScaleBarUnit::Kilometers => (raw_au * AU_TO_KM, 1.0 / AU_TO_KM),
        ScaleBarUnit::Miles => (raw_au * au_to_mi, 1.0 / au_to_mi),
        ScaleBarUnit::EarthRadii => (
            raw_au * AU_TO_KM / EARTH_RADIUS_KM,
            EARTH_RADIUS_KM / AU_TO_KM,
        ),
    };

    let nice_val = snap_to_1_2_5(raw_in_unit);
    let physical_au = nice_val * unit_to_au;

    let label = match effective_unit {
        ScaleBarUnit::AstronomicalUnits | ScaleBarUnit::AutoMetric | ScaleBarUnit::AutoImperial => {
            if nice_val >= 1.0 {
                format!("{nice_val:.0} AU")
            } else if nice_val >= 0.01 {
                format!("{nice_val:.2} AU")
            } else {
                format!("{nice_val:.1e} AU")
            }
        }
        ScaleBarUnit::LightYears => {
            if nice_val >= 1.0e6 {
                format!("{:.1}M ly", nice_val / 1.0e6)
            } else if nice_val >= 1.0e3 {
                format!("{:.0}k ly", nice_val / 1.0e3)
            } else if nice_val >= 1.0 {
                format!("{nice_val:.0} ly")
            } else if nice_val >= 0.01 {
                format!("{nice_val:.2} ly")
            } else {
                format!("{nice_val:.1e} ly")
            }
        }
        ScaleBarUnit::Kilometers => {
            if nice_val >= 1.0e6 {
                format!("{:.1}M km", nice_val / 1.0e6)
            } else if nice_val >= 1.0e3 {
                format!("{:.0}k km", nice_val / 1.0e3)
            } else if nice_val >= 1.0 {
                format!("{nice_val:.0} km")
            } else {
                format!("{:.0} m", nice_val * 1000.0)
            }
        }
        ScaleBarUnit::Miles => {
            if nice_val >= 1.0e6 {
                format!("{:.1}M mi", nice_val / 1.0e6)
            } else if nice_val >= 1.0e3 {
                format!("{:.0}k mi", nice_val / 1.0e3)
            } else if nice_val >= 1.0 {
                format!("{nice_val:.0} mi")
            } else {
                format!("{:.0} ft", nice_val * 5280.0)
            }
        }
        ScaleBarUnit::EarthRadii => {
            if nice_val >= 100.0 {
                format!("{nice_val:.0} R⊕")
            } else if nice_val >= 1.0 {
                format!("{nice_val:.1} R⊕")
            } else {
                format!("{nice_val:.2} R⊕")
            }
        }
    };

    (label, physical_au)
}

fn snap_to_1_2_5(value: f64) -> f64 {
    let v = value.max(1e-12);
    let exp = v.log10().floor();
    let base = 10.0_f64.powf(exp);
    let norm = v / base;
    let nice = if norm < 1.5 {
        1.0
    } else if norm < 3.5 {
        2.0
    } else if norm < 7.5 {
        5.0
    } else {
        10.0
    };
    nice * base
}

/// Persistent settings and capture counters for publication media export.
#[derive(Resource, Debug, Clone, Serialize, Deserialize)]
pub struct PublicationCaptureSettings {
    pub show_scale_bar: bool,
    pub show_epoch_timestamp: bool,
    pub show_seed_badge: bool,
    pub scale_unit: ScaleBarUnit,
    pub recording_sequence: bool,
    pub sequence_frame_index: u32,
    pub captures_saved: u32,
    pub last_capture_path: Option<String>,
}

impl Default for PublicationCaptureSettings {
    fn default() -> Self {
        Self {
            show_scale_bar: true,
            show_epoch_timestamp: true,
            show_seed_badge: true,
            scale_unit: ScaleBarUnit::AstronomicalUnits,
            recording_sequence: false,
            sequence_frame_index: 0,
            captures_saved: 0,
            last_capture_path: None,
        }
    }
}

/// Reproducible metadata sidecar persisted alongside each publication capture.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicationCaptureMetadata {
    pub capture_id: u32,
    pub timestamp_epoch_yr: f64,
    pub visual_clock: String,
    pub scenario_name: String,
    pub scenario_seed: u64,
    pub camera_distance_au: f64,
    pub scale_bar_label: String,
    pub scale_bar_physical_au: f64,
    pub body_count: usize,
    pub active_particles: usize,
    pub fps_avg: f64,
    pub quality_tier: String,
    pub sequence_frame: Option<u32>,
}

/// Event requesting an immediate publication capture (SVG overlay plate + JSON manifest).
#[derive(Message, Debug, Clone, Default)]
pub struct TriggerPublicationCaptureEvent {
    pub output_dir_override: Option<PathBuf>,
}

/// Event toggling frame-sequence capture mode for timelapse / MP4 export.
#[derive(Message, Debug, Clone, Default)]
pub struct ToggleSequenceRecordingEvent;

/// Renders a crisp publication-grade SVG overlay plate containing the astronomical scale bar,
/// simulation epoch timestamp, scenario seed badge, and telemetry footer.
pub fn render_publication_overlay_svg(meta: &PublicationCaptureMetadata) -> String {
    let scenario_escaped = meta
        .scenario_name
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let clock_escaped = meta
        .visual_clock
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let scale_escaped = meta
        .scale_bar_label
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="960" height="160" viewBox="0 0 960 160">
  <rect x="0" y="0" width="960" height="160" rx="10" fill="#070d18" stroke="#2c6096" stroke-width="2"/>
  <text x="24" y="36" fill="#8fd6ff" font-family="monospace" font-size="18" font-weight="bold">PROTOSTELLAR // PUBLICATION PLATE #{id:04}</text>
  <text x="24" y="64" fill="#d8ecff" font-family="monospace" font-size="14">Scenario: {scenario}  |  Seed: 0x{seed:016X}</text>
  <text x="24" y="88" fill="#a8d8f0" font-family="monospace" font-size="13">Epoch: T + {epoch:.3} yr ({clock})</text>
  <text x="24" y="114" fill="#7aa4c4" font-family="monospace" font-size="12">Bodies: {bodies}  |  Particles: {particles}  |  Perf: {fps:.0} FPS [{tier}]</text>
  <text x="24" y="138" fill="#5b84a6" font-family="monospace" font-size="11">Camera Distance: {cam:.4} AU  |  Scale Bar Width: {scale_au:.4e} AU</text>
  <g transform="translate(680, 74)">
    <line x1="0" y1="20" x2="220" y2="20" stroke="#7fe3ff" stroke-width="3"/>
    <line x1="0" y1="12" x2="0" y2="28" stroke="#7fe3ff" stroke-width="3"/>
    <line x1="220" y1="12" x2="220" y2="28" stroke="#7fe3ff" stroke-width="3"/>
    <text x="110" y="8" text-anchor="middle" fill="#b8f0ff" font-family="monospace" font-size="15" font-weight="bold">{scale}</text>
    <text x="110" y="44" text-anchor="middle" fill="#6aa0c2" font-family="monospace" font-size="11">ASTRONOMICAL SCALE BAR</text>
  </g>
</svg>
"##,
        id = meta.capture_id,
        scenario = scenario_escaped,
        seed = meta.scenario_seed,
        epoch = meta.timestamp_epoch_yr,
        clock = clock_escaped,
        bodies = meta.body_count,
        particles = meta.active_particles,
        fps = meta.fps_avg,
        tier = meta.quality_tier,
        cam = meta.camera_distance_au,
        scale_au = meta.scale_bar_physical_au,
        scale = scale_escaped,
    )
}

/// Writes both the JSON sidecar manifest and SVG overlay plate to `dir`.
pub fn write_publication_capture_bundle(
    dir: &Path,
    meta: &PublicationCaptureMetadata,
) -> std::io::Result<(PathBuf, PathBuf)> {
    fs::create_dir_all(dir)?;
    let stem = format!("capture_{:04}", meta.capture_id);
    let json_path = dir.join(format!("{stem}.json"));
    let svg_path = dir.join(format!("{stem}.svg"));

    let json = serde_json::to_string_pretty(meta).map_err(std::io::Error::other)?;
    let svg = render_publication_overlay_svg(meta);

    fs::write(&json_path, json)?;
    fs::write(&svg_path, svg)?;
    Ok((json_path, svg_path))
}

/// Marker component for the HUD publication scale bar & seed badge container.
#[derive(Component)]
pub struct PublicationOverlayHudRoot;

/// Marker component for the live text inside the publication scale bar badge.
#[derive(Component)]
pub struct PublicationOverlayHudText;

/// Spawns the toggleable astronomical scale bar & seed badge in the bottom-right corner.
pub fn spawn_publication_scale_bar_overlay(commands: &mut Commands) {
    commands
        .spawn((
            PublicationOverlayHudRoot,
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(12.0),
                bottom: Val::Px(46.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                display: Display::Flex,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.05, 0.10, 0.80)),
            BorderColor::all(Color::srgba(0.28, 0.65, 0.90, 0.55)),
            ZIndex(25),
            Name::new("PublicationScaleBarHud"),
        ))
        .with_children(|root| {
            root.spawn((
                Text::new("📏 [━━ 0.20 AU ━━]"),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.68, 0.92, 1.0)),
                PublicationOverlayHudText,
            ));
        });
}

/// Keeps the bottom-right astronomical scale bar, epoch timestamp, and seed badge synchronized.
#[allow(
    clippy::too_many_arguments,
    reason = "Reads publication settings, cosmology scale state, camera, and HUD queries"
)]
pub fn update_publication_scale_bar_hud_system(
    settings: Res<PublicationCaptureSettings>,
    sim_time: Res<SimTime>,
    editor: Option<Res<ExperimentEditorState>>,
    cosmology_state: Option<Res<CosmologyState>>,
    visibility: Option<Res<crate::game::ui::HudVisibilityState>>,
    camera_q: Query<&PanOrbitCamera>,
    mut root_q: Query<&mut Node, With<PublicationOverlayHudRoot>>,
    mut text_q: Query<&mut Text, With<PublicationOverlayHudText>>,
) {
    let cinema_hidden = visibility
        .as_deref()
        .is_some_and(|v| v.is_full_screen_clean);
    let shortcuts_open = visibility
        .as_deref()
        .is_some_and(|v| !v.bottom_right_minimized);
    let any_visible = !cinema_hidden
        && (settings.show_scale_bar || settings.show_epoch_timestamp || settings.show_seed_badge);
    let (target_right, target_bottom) = if shortcuts_open {
        // Shift cleanly to the left of the expanded Shortcuts & Help panel (max_width 240px + 10px margin)
        (Val::Px(262.0), Val::Px(10.0))
    } else {
        (Val::Px(12.0), Val::Px(42.0))
    };
    for mut node in root_q.iter_mut() {
        let target = if any_visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != target {
            node.display = target;
        }
        if node.right != target_right {
            node.right = target_right;
        }
        if node.bottom != target_bottom {
            node.bottom = target_bottom;
        }
    }
    if !any_visible {
        return;
    }

    let (cam_dist, has_target) = camera_q.iter().next().map_or((1.0, false), |c| {
        (f64::from(c.radius).max(1e-6), c.target_entity.is_some())
    });
    let (scale_label, _) = match cosmology_state.as_deref() {
        // Only switch to local AU/km body scale when locked onto an individual star/BH/LRD up close;
        // everywhere else in BigBangCosmology, keep a smooth continuous proper cosmological scale.
        Some(cosmo) if cosmo.active && has_target && cam_dist < 50.0 => {
            let (body_lbl, au) = compute_astronomical_scale_bar(cam_dist, settings.scale_unit);
            (format!("Body: {body_lbl}"), au)
        }
        Some(cosmo) if cosmo.active => compute_cosmological_scale_bar(
            cam_dist,
            cosmo.universe_visual_radius,
            cosmo.scale_factor,
        ),
        _ => compute_astronomical_scale_bar(cam_dist, settings.scale_unit),
    };

    let mut parts: Vec<String> = Vec::with_capacity(4);
    if settings.show_scale_bar {
        parts.push(format!("📏 [━━ {scale_label} ━━]"));
    }
    if settings.show_epoch_timestamp {
        parts.push(format!("T+{}", sim_time.format_visual_clock()));
    }
    if settings.show_seed_badge {
        let seed = editor.as_ref().map_or(42, |e| e.definition.base_seed);
        parts.push(format!("Seed #{seed}"));
    }
    if settings.recording_sequence {
        parts.push(format!("🔴 REC #{}", settings.sequence_frame_index));
    }

    let summary = parts.join("  |  ");
    for mut txt in text_q.iter_mut() {
        if txt.0 != summary {
            txt.0.clone_from(&summary);
        }
    }
}

/// Handles [`TriggerPublicationCaptureEvent`] and [`ToggleSequenceRecordingEvent`] messages.
#[allow(
    clippy::too_many_arguments,
    reason = "Publication capture gathers camera, scenario, seed, timing, and benchmark telemetry from ECS"
)]
pub fn handle_publication_capture_events_system(
    mut capture_events: MessageReader<TriggerPublicationCaptureEvent>,
    mut seq_events: MessageReader<ToggleSequenceRecordingEvent>,
    mut settings: ResMut<PublicationCaptureSettings>,
    sim_time: Res<SimTime>,
    config: Res<SimulationConfig>,
    scenario: Option<Res<ActiveScenarioState>>,
    editor: Option<Res<ExperimentEditorState>>,
    benchmark: Option<Res<LivePerformanceBenchmark>>,
    camera_q: Query<&PanOrbitCamera>,
    bodies: Query<(), With<CelestialBody>>,
    mut toast: Option<ResMut<NotificationToast>>,
) {
    for _ in seq_events.read() {
        settings.recording_sequence = !settings.recording_sequence;
        if settings.recording_sequence {
            settings.sequence_frame_index = 0;
        }
        if let Some(ref mut t) = toast {
            t.message = if settings.recording_sequence {
                "🔴 Sequence Recording Started (exports/captures/)".to_string()
            } else {
                format!(
                    "⏹️ Sequence Recording Stopped ({} frames)",
                    settings.sequence_frame_index
                )
            };
            t.timer = 2.5;
        }
    }

    for ev in capture_events.read() {
        settings.captures_saved = settings.captures_saved.saturating_add(1);
        let cam_dist = camera_q
            .iter()
            .next()
            .map_or(1.0, |c| f64::from(c.radius).max(1e-6));
        let (scale_label, scale_au) = compute_astronomical_scale_bar(cam_dist, settings.scale_unit);

        let scenario_name = scenario.as_ref().map_or_else(
            || "Custom".to_string(),
            |s| format!("{:?}", s.current_preset),
        );
        let scenario_seed = editor.as_ref().map_or(42, |e| e.definition.base_seed);
        let (fps_avg, quality_tier) = benchmark.as_ref().map_or_else(
            || (60.0, "Ultra".to_string()),
            |b| (b.fps_avg, b.active_quality_tier.label().to_string()),
        );
        let seq_frame = if settings.recording_sequence {
            settings.sequence_frame_index = settings.sequence_frame_index.saturating_add(1);
            Some(settings.sequence_frame_index)
        } else {
            None
        };

        let meta = PublicationCaptureMetadata {
            capture_id: settings.captures_saved,
            timestamp_epoch_yr: sim_time.elapsed_years,
            visual_clock: sim_time.format_visual_clock(),
            scenario_name,
            scenario_seed,
            camera_distance_au: cam_dist,
            scale_bar_label: scale_label,
            scale_bar_physical_au: scale_au,
            body_count: bodies.iter().count(),
            active_particles: config.active_particles as usize,
            fps_avg,
            quality_tier,
            sequence_frame: seq_frame,
        };

        let out_dir = ev
            .output_dir_override
            .clone()
            .unwrap_or_else(|| crate::utils::app_paths::exports_dir().join("captures"));

        match write_publication_capture_bundle(&out_dir, &meta) {
            Ok((json_path, svg_path)) => {
                let path_str = svg_path.display().to_string();
                settings.last_capture_path = Some(path_str.clone());
                if let Some(ref mut t) = toast {
                    t.message = format!(
                        "📸 Publication Plate #{} Saved ({} + {})",
                        meta.capture_id,
                        svg_path.display(),
                        json_path.display()
                    );
                    t.timer = 3.0;
                }
            }
            Err(err) => {
                if let Some(ref mut t) = toast {
                    t.message = format!("⚠️ Publication capture failed: {err}");
                    t.timer = 3.0;
                }
            }
        }
    }
}
