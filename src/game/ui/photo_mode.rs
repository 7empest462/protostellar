//! Enhanced Cinema / Photo Mode Floating Bar (Stage 3 Road to 1.0).
//!
//! When Cinema Mode (`` ` ``) hides the main HUD, displays a minimal, collapsible
//! floating glass toolbar with FOV controls (`25°–85°`), HDR Bloom intensity presets,
//! Pause/Resume, and one-click **Capture Clean PNG** (which auto-hides the Photo Bar
//! for 2 frames and saves a HUD-free PNG directly to `exports/captures/`).

use std::fmt::Write as _;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};

use crate::rendering::camera::PanOrbitCamera;
use crate::rendering::post_processing::{TelescopeOpticsPreset, TelescopeOpticsState};
use crate::simulation::resources::TimeWarp;
use crate::utils::app_paths;

use super::buttons::create_compact_button;
use super::title_screen::TitleScreenState;
use super::types::{HudButton, HudVisibilityState, NotificationToast, UiButtonAction};
use super::update::{set_display_if_changed, set_text_if_changed};

/// Default camera vertical FOV in degrees outside Cinema/Photo Mode.
pub const DEFAULT_CAMERA_FOV_DEG: f32 = 45.0;
/// Minimum Cinema/Photo Mode vertical FOV in degrees (telephoto framing).
pub const MIN_PHOTO_FOV_DEG: f32 = 25.0;
/// Maximum Cinema/Photo Mode vertical FOV in degrees (wide-angle vista).
pub const MAX_PHOTO_FOV_DEG: f32 = 85.0;
/// FOV step increment per button click in degrees.
pub const PHOTO_FOV_STEP_DEG: f32 = 5.0;

/// HDR Bloom intensity preset for Cinema / Photo Mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PhotoBloomPreset {
    /// Uses the engine's adaptive physical exposure & bloom curve.
    #[default]
    Auto,
    /// Disables bloom completely for crisp technical / astrometric plates.
    Off,
    /// Subtle, tight HDR glow (`intensity = 0.08`).
    Subtle,
    /// Balanced cinematic starlight glow (`intensity = 0.24`).
    Cinematic,
    /// High-drama cosmic bloom (`intensity = 0.44`).
    Dramatic,
}

impl PhotoBloomPreset {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Off => "Off",
            Self::Subtle => "Subtle",
            Self::Cinematic => "Cinematic",
            Self::Dramatic => "Dramatic",
        }
    }

    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::Auto => Self::Off,
            Self::Off => Self::Subtle,
            Self::Subtle => Self::Cinematic,
            Self::Cinematic => Self::Dramatic,
            Self::Dramatic => Self::Auto,
        }
    }

    /// Optional explicit `Bloom::intensity` override (`None` = keep adaptive auto bloom).
    #[must_use]
    pub const fn intensity_override(self) -> Option<f32> {
        match self {
            Self::Auto => None,
            Self::Off => Some(0.0),
            Self::Subtle => Some(0.08),
            Self::Cinematic => Some(0.24),
            Self::Dramatic => Some(0.44),
        }
    }
}

/// Live state for the Cinema / Photo Mode floating toolbar and clean PNG capture.
#[derive(Resource, Debug, Clone)]
pub struct PhotoModeState {
    pub fov_deg: f32,
    pub bloom_preset: PhotoBloomPreset,
    /// Physical telescope aperture diffraction PSF preset (Natural Eye / Hubble 4× / JWST 6×).
    pub optics_preset: TelescopeOpticsPreset,
    pub bar_collapsed: bool,
    /// Remaining frames to keep the Photo Bar hidden while a clean PNG screenshot captures.
    pub capture_hide_frames: u8,
    /// When `true`, spawns a `Screenshot::primary_window()` on the next frame after hiding the bar.
    pub pending_png_capture: bool,
    /// Path of the most recently saved clean PNG screenshot, if any.
    pub last_capture_path: Option<String>,
    /// Pending Cinema Mode camera spline command forwarded to `CameraSplineState`.
    pub pending_spline_command: Option<crate::rendering::camera_spline::CinemaSplineCommand>,
    /// Tracks whether Cinema Mode was active on the previous frame so FOV resets cleanly on exit.
    pub was_cinema_active: bool,
}

impl Default for PhotoModeState {
    fn default() -> Self {
        Self {
            fov_deg: DEFAULT_CAMERA_FOV_DEG,
            bloom_preset: PhotoBloomPreset::Auto,
            optics_preset: TelescopeOpticsPreset::NaturalEye,
            bar_collapsed: false,
            capture_hide_frames: 0,
            pending_png_capture: false,
            last_capture_path: None,
            pending_spline_command: None,
            was_cinema_active: false,
        }
    }
}

impl PhotoModeState {
    pub fn step_fov(&mut self, delta_deg: f32) {
        self.fov_deg = (self.fov_deg + delta_deg).clamp(MIN_PHOTO_FOV_DEG, MAX_PHOTO_FOV_DEG);
    }

    pub fn request_clean_png_capture(&mut self) {
        self.capture_hide_frames = 2;
        self.pending_png_capture = true;
    }

    #[must_use]
    pub fn format_status(&self, is_paused: bool) -> String {
        let state = if is_paused { "PAUSED" } else { "LIVE" };
        format!(
            "📷 PHOTO MODE  |  FOV {:.0}°  |  Bloom: {}  |  {}  |  {state}",
            self.fov_deg,
            self.bloom_preset.label(),
            self.optics_preset.label(),
        )
    }
}

/// Marker component for the Cinema / Photo Mode floating bar root.
#[derive(Component, Debug, Clone, Copy)]
pub struct PhotoModeBarRoot;

/// Marker component for the collapsible button row inside the Photo Mode bar.
#[derive(Component, Debug, Clone, Copy)]
pub struct PhotoModeExpandedControls;

/// Marker component for the Photo Mode status readout text.
#[derive(Component, Debug, Clone, Copy)]
pub struct PhotoModeStatusText;

/// Marker component for the Visuals drawer Telescope Optics badge text.
#[derive(Component, Debug, Clone, Copy)]
pub struct TelescopeOpticsBadgeText;

/// Spawns the Telescope Optics PSF preset toggle badge inside the Visuals drawer.
pub fn spawn_telescope_optics_badge(col: &mut ChildSpawnerCommands) {
    col.spawn((
        HudButton,
        UiButtonAction::CycleTelescopeOptics,
        Node {
            padding: UiRect::axes(Val::Px(5.0), Val::Px(2.5)),
            margin: UiRect::all(Val::Px(1.5)),
            border: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.06, 0.08, 0.18, 0.88)),
        BorderColor::all(Color::srgba(0.45, 0.72, 1.0, 0.65)),
    ))
    .with_children(|badge| {
        badge.spawn((
            Text::new(TelescopeOpticsPreset::NaturalEye.badge_label()),
            TextFont {
                font_size: FontSize::Px(10.5),
                ..default()
            },
            TextColor(Color::srgb(0.68, 0.88, 1.0)),
            TelescopeOpticsBadgeText,
            Pickable::IGNORE,
        ));
    });
}

/// Spawns the minimal floating Cinema / Photo Mode glass toolbar at bottom-center
/// (spawned outside `RootContainer` so it remains visible while Cinema Mode hides the main HUD).
pub fn spawn_photo_mode_bar(commands: &mut Commands) {
    commands
        .spawn((
            PhotoModeBarRoot,
            bevy::ui::FocusPolicy::Block,
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(14.0),
                left: Val::Percent(50.0),
                margin: UiRect::left(Val::Px(-285.0)),
                width: Val::Px(570.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
                row_gap: Val::Px(6.0),
                border: UiRect::all(Val::Px(1.5)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.04, 0.09, 0.86)),
            BorderColor::all(Color::srgba(0.38, 0.78, 1.0, 0.72)),
            ZIndex(62),
            Name::new("PhotoModeBar"),
        ))
        .with_children(|bar| {
            bar.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|hdr| {
                hdr.spawn((
                    Text::new("📷 PHOTO MODE  |  FOV 45°  |  Bloom: Auto  |  LIVE"),
                    TextFont {
                        font_size: FontSize::Px(10.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.76, 0.92, 1.0)),
                    PhotoModeStatusText,
                    Pickable::IGNORE,
                ));
                hdr.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|right| {
                    create_compact_button(
                        right,
                        UiButtonAction::PhotoModeToggleCollapse,
                        "▾",
                        Color::srgba(0.08, 0.14, 0.24, 0.90),
                        Color::srgb(0.62, 0.88, 1.0),
                    );
                    create_compact_button(
                        right,
                        UiButtonAction::ToggleFullScreenHud,
                        "✕ [`]",
                        Color::srgba(0.24, 0.08, 0.12, 0.90),
                        Color::srgb(1.0, 0.52, 0.58),
                    );
                });
            });

            bar.spawn((
                PhotoModeExpandedControls,
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::Center,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(5.0),
                    row_gap: Val::Px(4.0),
                    ..default()
                },
            ))
            .with_children(|row| {
                create_compact_button(
                    row,
                    UiButtonAction::PhotoModeFovDown,
                    "🔭 FOV −",
                    Color::srgba(0.08, 0.14, 0.24, 0.90),
                    Color::srgb(0.55, 0.90, 1.0),
                );
                create_compact_button(
                    row,
                    UiButtonAction::PhotoModeFovUp,
                    "🔭 FOV +",
                    Color::srgba(0.08, 0.14, 0.24, 0.90),
                    Color::srgb(0.55, 0.90, 1.0),
                );
                create_compact_button(
                    row,
                    UiButtonAction::PhotoModeCycleBloom,
                    "✨ Bloom",
                    Color::srgba(0.16, 0.12, 0.26, 0.90),
                    Color::srgb(0.86, 0.72, 1.0),
                );
                create_compact_button(
                    row,
                    UiButtonAction::CycleTelescopeOptics,
                    "🔭 Optics",
                    Color::srgba(0.10, 0.14, 0.28, 0.90),
                    Color::srgb(0.68, 0.88, 1.0),
                );
                create_compact_button(
                    row,
                    UiButtonAction::TimePause,
                    "⏯ Pause / Play",
                    Color::srgba(0.14, 0.14, 0.20, 0.90),
                    Color::srgb(0.95, 0.86, 0.52),
                );
                create_compact_button(
                    row,
                    UiButtonAction::PhotoModeCaptureCleanPng,
                    "📸 Capture Clean PNG",
                    Color::srgba(0.06, 0.22, 0.18, 0.94),
                    Color::srgb(0.45, 0.98, 0.80),
                );
                spawn_photo_spline_controls(row);
            });
        });
}

fn spawn_photo_spline_controls(row: &mut ChildSpawnerCommands) {
    create_compact_button(
        row,
        UiButtonAction::CinemaSplineAddKeyframe,
        "🎬 +Key",
        Color::srgba(0.10, 0.16, 0.28, 0.92),
        Color::srgb(0.58, 0.86, 1.0),
    );
    create_compact_button(
        row,
        UiButtonAction::CinemaSplineTogglePlay,
        "▶ Play/Stop",
        Color::srgba(0.08, 0.22, 0.14, 0.92),
        Color::srgb(0.45, 0.96, 0.64),
    );
    create_compact_button(
        row,
        UiButtonAction::CinemaSplineToggleLoop,
        "🔁 Loop",
        Color::srgba(0.14, 0.12, 0.24, 0.92),
        Color::srgb(0.78, 0.68, 1.0),
    );
    create_compact_button(
        row,
        UiButtonAction::CinemaSplineShowcasePreset,
        "✨ Showcase",
        Color::srgba(0.24, 0.14, 0.06, 0.94),
        Color::srgb(1.0, 0.78, 0.36),
    );
    create_compact_button(
        row,
        UiButtonAction::CinemaSplineClear,
        "✖ Clear",
        Color::srgba(0.22, 0.08, 0.12, 0.90),
        Color::srgb(1.0, 0.48, 0.54),
    );
}

/// Handles Cinema / Photo Mode toolbar button clicks.
pub fn handle_photo_mode_button_action(
    action: UiButtonAction,
    photo_mode: Option<&mut PhotoModeState>,
    toast: &mut NotificationToast,
) -> bool {
    let Some(photo) = photo_mode else {
        return false;
    };
    match action {
        UiButtonAction::PhotoModeFovDown => {
            photo.step_fov(-PHOTO_FOV_STEP_DEG);
            toast.message = format!("🔭 Photo Mode FOV: {:.0}°", photo.fov_deg);
            toast.timer = 2.0;
        }
        UiButtonAction::PhotoModeFovUp => {
            photo.step_fov(PHOTO_FOV_STEP_DEG);
            toast.message = format!("🔭 Photo Mode FOV: {:.0}°", photo.fov_deg);
            toast.timer = 2.0;
        }
        UiButtonAction::PhotoModeCycleBloom => {
            photo.bloom_preset = photo.bloom_preset.cycle();
            toast.message = format!("✨ Photo Mode Bloom: {}", photo.bloom_preset.label());
            toast.timer = 2.2;
        }
        UiButtonAction::CycleTelescopeOptics => {
            photo.optics_preset = photo.optics_preset.cycle();
            toast.message = format!("🔭 Telescope Optics: {}", photo.optics_preset.label());
            toast.timer = 2.4;
        }
        UiButtonAction::PhotoModeToggleCollapse => {
            photo.bar_collapsed = !photo.bar_collapsed;
        }
        UiButtonAction::PhotoModeCaptureCleanPng => {
            photo.request_clean_png_capture();
        }
        UiButtonAction::CinemaSplineAddKeyframe => {
            photo.pending_spline_command =
                Some(crate::rendering::camera_spline::CinemaSplineCommand::AddKeyframe);
        }
        UiButtonAction::CinemaSplineTogglePlay => {
            photo.pending_spline_command =
                Some(crate::rendering::camera_spline::CinemaSplineCommand::TogglePlay);
        }
        UiButtonAction::CinemaSplineToggleLoop => {
            photo.pending_spline_command =
                Some(crate::rendering::camera_spline::CinemaSplineCommand::ToggleLoop);
        }
        UiButtonAction::CinemaSplineShowcasePreset => {
            photo.pending_spline_command =
                Some(crate::rendering::camera_spline::CinemaSplineCommand::LoadShowcasePreset);
        }
        UiButtonAction::CinemaSplineClear => {
            photo.pending_spline_command =
                Some(crate::rendering::camera_spline::CinemaSplineCommand::Clear);
        }
        _ => return false,
    }
    true
}

/// Syncs Photo Mode camera FOV & Bloom overrides, bar visibility, and clean PNG screenshot capture.
#[allow(
    clippy::too_many_arguments,
    reason = "Coordinates Photo Mode UI bar, camera FOV/Bloom overrides, and primary window screenshot capture"
)]
pub fn sync_photo_mode_camera_and_bar_system(
    mut commands: Commands,
    mut photo_mode: ResMut<PhotoModeState>,
    mut opt_spline: Option<ResMut<crate::rendering::camera_spline::CameraSplineState>>,
    mut opt_optics: Option<ResMut<TelescopeOpticsState>>,
    hud_visibility: Res<HudVisibilityState>,
    time_warp: Res<TimeWarp>,
    title_screen: Option<Res<TitleScreenState>>,
    mut toast: Option<ResMut<NotificationToast>>,
    mut cam_q: Query<(&mut Projection, Option<&mut Bloom>), With<PanOrbitCamera>>,
    mut bar_q: Query<&mut Node, (With<PhotoModeBarRoot>, Without<PhotoModeExpandedControls>)>,
    mut expanded_q: Query<&mut Node, (With<PhotoModeExpandedControls>, Without<PhotoModeBarRoot>)>,
    mut status_q: Query<&mut Text, (With<PhotoModeStatusText>, Without<TelescopeOpticsBadgeText>)>,
    mut optics_badge_q: Query<
        &mut Text,
        (With<TelescopeOpticsBadgeText>, Without<PhotoModeStatusText>),
    >,
) {
    if let Some(cmd) = photo_mode.pending_spline_command.take()
        && let Some(ref mut spline) = opt_spline
    {
        spline.pending_command = Some(cmd);
    }
    if let Some(ref mut optics) = opt_optics
        && optics.preset != photo_mode.optics_preset
    {
        optics.preset = photo_mode.optics_preset;
    }
    let badge_label = photo_mode.optics_preset.badge_label();
    for mut badge_txt in &mut optics_badge_q {
        set_text_if_changed(&mut badge_txt, badge_label.to_string());
    }
    let in_cinema = hud_visibility.is_full_screen_clean && !title_screen.is_some_and(|t| t.visible);

    if in_cinema {
        for (mut proj, opt_bloom) in &mut cam_q {
            if let Projection::Perspective(ref mut p) = *proj {
                p.fov = photo_mode.fov_deg.to_radians();
            }
            if let Some(intensity) = photo_mode.bloom_preset.intensity_override()
                && let Some(mut bloom) = opt_bloom
            {
                bloom.intensity = intensity;
            }
        }
    } else if photo_mode.was_cinema_active {
        for (mut proj, _) in &mut cam_q {
            if let Projection::Perspective(ref mut p) = *proj {
                p.fov = DEFAULT_CAMERA_FOV_DEG.to_radians();
            }
        }
    }
    photo_mode.was_cinema_active = in_cinema;

    // Trigger clean PNG capture once the Photo Bar has been hidden for at least 1 frame.
    if photo_mode.pending_png_capture && photo_mode.capture_hide_frames == 1 {
        photo_mode.pending_png_capture = false;
        let captures_dir = app_paths::exports_dir().join("captures");
        if fs::create_dir_all(&captures_dir).is_ok() {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let path = captures_dir.join(format!("protostellar_photo_{stamp}.png"));
            let path_display = path.display().to_string();
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(path));
            photo_mode.last_capture_path = Some(path_display.clone());
            if let Some(ref mut t) = toast {
                t.message = format!("📸 Saved clean PNG: {path_display}");
                t.timer = 4.0;
            }
        }
    }

    let show_bar = in_cinema && photo_mode.capture_hide_frames == 0;
    if photo_mode.capture_hide_frames > 0 {
        photo_mode.capture_hide_frames = photo_mode.capture_hide_frames.saturating_sub(1);
    }

    for mut node in &mut bar_q {
        set_display_if_changed(
            &mut node,
            if show_bar {
                Display::Flex
            } else {
                Display::None
            },
        );
    }
    for mut node in &mut expanded_q {
        set_display_if_changed(
            &mut node,
            if show_bar && !photo_mode.bar_collapsed {
                Display::Flex
            } else {
                Display::None
            },
        );
    }
    if show_bar {
        let mut summary = photo_mode.format_status(time_warp.is_paused);
        if let Some(spline) = opt_spline.as_deref()
            && (!spline.keyframes.is_empty() || spline.is_playing)
        {
            let tag = if spline.is_playing { "PLAY" } else { "READY" };
            let _ = write!(summary, "  |  🎬 {} keys [{tag}]", spline.keyframes.len());
        }
        for mut txt in &mut status_q {
            set_text_if_changed(&mut txt, summary.clone());
        }
    }
}
