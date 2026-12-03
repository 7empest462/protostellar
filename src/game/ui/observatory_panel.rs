//! Interactive Exoplanet Transit & Spectroscopy Observatory Drawer (`[Shift-B]`).
//!
//! Displays a live scrolling stellar transit light curve (`F / F_0` and dip in ppm),
//! a JWST-style `0.6–14 µm` molecular transmission absorption spectrum, and detected
//! atmospheric species & biosignature badges.

use std::fmt::Write;

use bevy::prelude::*;

use crate::simulation::observatory::{ObservatoryState, TransmissionSpectrum};

use super::types::*;
use super::widgets::is_text_input_focused;

/// Marker component for the floating Observatory drawer window.
#[derive(Component, Debug, Clone, Copy)]
pub struct ObservatoryPanel;

/// Marker for the live transit photometry light-curve readout text.
#[derive(Component, Debug, Clone, Copy)]
pub struct ObservatoryLightCurveText;

/// Marker for the live `0.6–14 µm` transmission spectrum chart text.
#[derive(Component, Debug, Clone, Copy)]
pub struct ObservatorySpectrumText;

/// Marker for the detected molecular species & biosignature badges text.
#[derive(Component, Debug, Clone, Copy)]
pub struct ObservatoryBadgesText;

const SPARK_GLYPHS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// Formats the rolling stellar flux light curve into a compact multi-line sparkline readout.
#[must_use]
pub fn format_light_curve_chart(state: &ObservatoryState) -> String {
    let mut out = String::with_capacity(256);
    let min_flux = state
        .light_curve_flux
        .iter()
        .copied()
        .fold(1.0_f64, f64::min);
    let span = (1.0 - min_flux).max(1.0e-4);

    let status = match &state.active_transiting_body {
        Some(name) => format!("TRANSIT IN PROGRESS: {name}"),
        None => String::from("Baseline (Monitoring Stellar Disk)"),
    };
    let _ = writeln!(
        out,
        "Host: {} | Flux: {:.6} | Dip: {:.1} ppm",
        state.host_star_name, state.current_flux, state.current_dip_ppm
    );
    let _ = writeln!(out, "Status: {status}");

    // Downsample 96 samples -> 48 characters for crisp drawer width
    let mut line = String::with_capacity(52);
    let samples: Vec<f64> = state.light_curve_flux.iter().copied().collect();
    for pair in samples.chunks(2) {
        let f = pair.iter().copied().fold(1.0_f64, f64::min);
        let norm = ((f - (1.0 - span)) / span).clamp(0.0, 1.0);
        let idx = ((norm * 7.0).round() as usize).min(7);
        line.push(SPARK_GLYPHS.get(idx).copied().unwrap_or('█'));
    }
    let _ = writeln!(out, "1.00 |{line}|");
    let _ = write!(
        out,
        "Transits logged: {} | Biosignatures: {}",
        state.detected_transits.len(),
        state.detected_biosignatures.len()
    );
    out
}

/// Formats a `0.6–14 µm` transmission absorption spectrum into a 2-row block bar chart.
#[must_use]
pub fn format_transmission_spectrum_chart(spec: &TransmissionSpectrum) -> String {
    let mut out = String::with_capacity(320);
    let _ = writeln!(
        out,
        "Target: {} | Geometric Depth: {:.1} ppm",
        spec.target_name, spec.transit_depth_ppm
    );

    let mut top_row = String::with_capacity(spec.absorption_norm.len());
    let mut bot_row = String::with_capacity(spec.absorption_norm.len());
    for &val in &spec.absorption_norm {
        let v = val.clamp(0.0, 1.0);
        if v <= 0.5 {
            top_row.push(' ');
            let idx = ((v * 2.0 * 7.0).round() as usize).min(7);
            bot_row.push(SPARK_GLYPHS.get(idx).copied().unwrap_or('▁'));
        } else {
            let idx = (((v - 0.5) * 2.0 * 7.0).round() as usize).min(7);
            top_row.push(SPARK_GLYPHS.get(idx).copied().unwrap_or('█'));
            bot_row.push('█');
        }
    }

    let _ = writeln!(out, "HI |{top_row}|");
    let _ = writeln!(out, "LO |{bot_row}|");
    let _ = write!(out, "λ  0.6µm    1.9µm    4.3µm    7.7µm    14.0µm");
    out
}

/// Formats detected molecular absorption species & biosignature badges.
#[must_use]
pub fn format_detected_species_badges(spec: &TransmissionSpectrum) -> String {
    if spec.detected_species.is_empty() {
        return String::from("Detected Bands: None (Airless / Flat Continuum)");
    }
    let mut out = String::from("Detected Molecular Bands:\n");
    for sp in &spec.detected_species {
        let tag = if sp.is_biosignature {
            " ★ BIOSIGNATURE"
        } else {
            ""
        };
        let _ = writeln!(
            out,
            "• {} ({}) @ {:.2} µm — {:.0}%{}",
            sp.formula,
            sp.name,
            sp.peak_micron,
            sp.strength * 100.0,
            tag
        );
    }
    out
}

/// Spawns the floating Exoplanet Transit & Spectroscopy Observatory drawer (`[Shift-B]`).
pub fn spawn_observatory_panel(root: &mut ChildSpawnerCommands) {
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(762.0),
            top: Val::Px(52.0),
            width: Val::Px(430.0),
            max_height: Val::Vh(82.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(6.0),
            padding: UiRect::all(Val::Px(10.0)),
            border: UiRect::all(Val::Px(1.5)),
            display: Display::None,
            overflow: Overflow::clip_y(),
            ..default()
        },
        BackgroundColor(Color::srgba(0.012, 0.024, 0.055, 0.96)),
        BorderColor::all(Color::srgba(0.35, 0.85, 1.0, 0.85)),
        ObservatoryPanel,
    ))
    .with_children(|panel| {
        panel
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|hdr| {
                hdr.spawn((
                    Text::new("🔭 TRANSIT & SPECTROSCOPY OBSERVATORY"),
                    TextFont {
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.45, 0.92, 1.0)),
                    Pickable::IGNORE,
                ));
                create_compact_button(
                    hdr,
                    UiButtonAction::ToggleObservatoryPanel,
                    "✕",
                    Color::srgba(0.22, 0.08, 0.12, 0.90),
                    Color::srgb(1.0, 0.45, 0.55),
                );
            });

        // 1. Live Transit Light Curve Box
        panel
            .spawn((
                Node {
                    padding: UiRect::all(Val::Px(7.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.04, 0.08, 0.88)),
                BorderColor::all(Color::srgba(0.25, 0.60, 0.85, 0.55)),
            ))
            .with_children(|box_node| {
                box_node.spawn((
                    Text::new("Awaiting stellar photometry..."),
                    TextFont {
                        font_size: FontSize::Px(10.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.85, 0.95, 1.0)),
                    ObservatoryLightCurveText,
                    Pickable::IGNORE,
                ));
            });

        // 2. JWST-Style Transmission Spectrum Box
        panel
            .spawn((
                Node {
                    padding: UiRect::all(Val::Px(7.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.04, 0.08, 0.88)),
                BorderColor::all(Color::srgba(0.35, 0.85, 0.65, 0.55)),
            ))
            .with_children(|box_node| {
                box_node.spawn((
                    Text::new("Select a planet or await transit to inspect 0.6–14 µm spectrum."),
                    TextFont {
                        font_size: FontSize::Px(10.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.60, 1.0, 0.82)),
                    ObservatorySpectrumText,
                    Pickable::IGNORE,
                ));
            });

        // 3. Molecular Species & Biosignature Badges Box
        panel
            .spawn((
                Node {
                    padding: UiRect::all(Val::Px(7.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.035, 0.07, 0.85)),
                BorderColor::all(Color::srgba(0.45, 0.70, 0.95, 0.45)),
            ))
            .with_children(|box_node| {
                box_node.spawn((
                    Text::new("Detected Bands: —"),
                    TextFont {
                        font_size: FontSize::Px(10.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.90, 0.65)),
                    ObservatoryBadgesText,
                    Pickable::IGNORE,
                ));
            });
    });
}

/// Handles the `[Shift-B]` hotkey to open/close the Exoplanet Transit & Spectroscopy Observatory.
pub fn handle_observatory_hotkey(
    keyboard: Res<ButtonInput<KeyCode>>,
    focus: Option<Res<bevy::input_focus::InputFocus>>,
    editable_query: Query<(), With<bevy::text::EditableText>>,
    mut observatory: Option<ResMut<ObservatoryState>>,
    mut toast: ResMut<NotificationToast>,
) {
    if is_text_input_focused(focus.as_deref(), &editable_query) {
        return;
    }
    let Some(ref mut obs) = observatory else {
        return;
    };
    let shift = keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
    if shift && keyboard.just_pressed(KeyCode::KeyB) {
        obs.is_open = !obs.is_open;
        toast.message = if obs.is_open {
            "🔭 Exoplanet Transit & Spectroscopy Observatory Opened [Shift-B]".to_string()
        } else {
            "🔭 Observatory Closed [Shift-B]".to_string()
        };
        toast.timer = 2.5;
    } else if keyboard.just_pressed(KeyCode::Escape) && obs.is_open {
        obs.is_open = false;
    }
}

/// Synchronizes the Observatory drawer visibility and live light-curve/spectrum text readouts.
#[allow(
    clippy::type_complexity,
    reason = "Disjoint UI text queries for observatory panel light curve, spectrum, and badges"
)]
pub fn update_observatory_panel_ui(
    observatory: Option<Res<ObservatoryState>>,
    hud_visibility: Res<HudVisibilityState>,
    mut panel_query: Query<&mut Node, With<ObservatoryPanel>>,
    mut lc_text: Query<
        &mut Text,
        (
            With<ObservatoryLightCurveText>,
            Without<ObservatorySpectrumText>,
            Without<ObservatoryBadgesText>,
        ),
    >,
    mut spec_text: Query<
        &mut Text,
        (
            With<ObservatorySpectrumText>,
            Without<ObservatoryLightCurveText>,
            Without<ObservatoryBadgesText>,
        ),
    >,
    mut badges_text: Query<
        &mut Text,
        (
            With<ObservatoryBadgesText>,
            Without<ObservatoryLightCurveText>,
            Without<ObservatorySpectrumText>,
        ),
    >,
) {
    let is_visible = observatory
        .as_deref()
        .is_some_and(|o| o.is_open && !hud_visibility.is_full_screen_clean);

    for mut node in panel_query.iter_mut() {
        let target = if is_visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != target {
            node.display = target;
        }
    }

    if !is_visible {
        return;
    }
    let Some(obs) = observatory.as_deref() else {
        return;
    };

    let lc_str = format_light_curve_chart(obs);
    for mut t in lc_text.iter_mut() {
        if t.0 != lc_str {
            t.0.clone_from(&lc_str);
        }
    }

    let (spec_str, badge_str) = match &obs.inspected_spectrum {
        Some(spec) => (
            format_transmission_spectrum_chart(spec),
            format_detected_species_badges(spec),
        ),
        None => (
            String::from("Select any planet/moon or await transit to inspect 0.6–14 µm spectrum."),
            String::from("Detected Bands: —"),
        ),
    };
    for mut t in spec_text.iter_mut() {
        if t.0 != spec_str {
            t.0.clone_from(&spec_str);
        }
    }
    for mut t in badges_text.iter_mut() {
        if t.0 != badge_str {
            t.0.clone_from(&badge_str);
        }
    }
}
