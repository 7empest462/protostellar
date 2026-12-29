//! Interactive HYREC-2 Ionization History $x_e(z)$ Diagnostic Plot for the `COSMOLOGY LAB` drawer.
//!
//! Renders a compact 36-bin native `bevy_ui` log-scale bar chart spanning $z = 3000 \to 0$,
//! visually revealing the primordial H/He plasma plateau, the sharp HYREC-2 Recombination drop
//! at $z \approx 1090$, the neutral Dark Ages trough ($x_e \sim 2\times 10^{-4}$), and the
//! late-time H & He III Reionization rise, with a live glowing cursor tracking current redshift.

use bevy::prelude::*;

use crate::simulation::cosmology::{CosmologyConfig, CosmologyState, RecombinationHistory};
use crate::simulation::scenarios::{ActiveScenarioState, ScenarioPreset};

/// Number of log-spaced redshift columns in the HYREC-2 $x_e(z)$ diagnostic chart.
pub const IONIZATION_PLOT_BINS: usize = 36;
/// Highest redshift plotted at the left edge of the chart.
pub const IONIZATION_PLOT_Z_MAX: f64 = 3_000.0;
/// Chart plot height in logical pixels.
const PLOT_HEIGHT_PX: f32 = 42.0;

/// Marker for an individual vertical bar column (`0..IONIZATION_PLOT_BINS`) in the $x_e(z)$ plot.
#[derive(Component, Debug, Clone, Copy)]
pub struct CosmologyIonizationBar(pub u8);

/// Marker for the header readout line above the $x_e(z)$ plot.
#[derive(Component, Debug, Clone, Copy)]
pub struct CosmologyIonizationHeaderText;

/// Cached sampled HYREC-2 bar heights so the chart only recomputes when `CosmologyConfig` changes.
pub struct IonizationPlotCache {
    last_config: Option<CosmologyConfig>,
    heights_norm: [f32; IONIZATION_PLOT_BINS],
    bin_redshifts: [f64; IONIZATION_PLOT_BINS],
    last_cursor_bin: Option<usize>,
}

impl Default for IonizationPlotCache {
    fn default() -> Self {
        Self {
            last_config: None,
            heights_norm: [0.06; IONIZATION_PLOT_BINS],
            bin_redshifts: [0.0; IONIZATION_PLOT_BINS],
            last_cursor_bin: None,
        }
    }
}

/// Converts a chart bin index (`0..IONIZATION_PLOT_BINS`) to its log-spaced redshift
/// ($z = 3000$ at bin `0` down to $z = 0$ at bin `IONIZATION_PLOT_BINS - 1`).
#[must_use]
pub fn curve_bin_to_redshift(bin: usize) -> f64 {
    let frac = (bin as f64) / ((IONIZATION_PLOT_BINS - 1).max(1) as f64);
    let log_max = (1.0 + IONIZATION_PLOT_Z_MAX).ln();
    ((1.0 - frac) * log_max).exp() - 1.0
}

/// Maps a cosmological redshift $z$ to its active column index (`0..IONIZATION_PLOT_BINS`).
#[must_use]
pub fn redshift_to_curve_bin(redshift: f64) -> usize {
    let z = redshift.clamp(0.0, IONIZATION_PLOT_Z_MAX);
    let log_max = (1.0 + IONIZATION_PLOT_Z_MAX).ln();
    let frac = 1.0 - ((1.0 + z).ln() / log_max);
    ((frac * ((IONIZATION_PLOT_BINS - 1) as f64)).round() as usize).min(IONIZATION_PLOT_BINS - 1)
}

/// Samples normalized log-scale bar heights in `[0.06, 1.0]` across `IONIZATION_PLOT_BINS`
/// from `RecombinationHistory`, spanning $\log_{10}(x_e) \in [-4.0, +0.10]$.
#[must_use]
pub fn sample_ionization_curve_bins(
    history: &mut RecombinationHistory,
    config: &CosmologyConfig,
) -> ([f32; IONIZATION_PLOT_BINS], [f64; IONIZATION_PLOT_BINS]) {
    let mut heights = [0.06_f32; IONIZATION_PLOT_BINS];
    let mut zs = [0.0_f64; IONIZATION_PLOT_BINS];
    for i in 0..IONIZATION_PLOT_BINS {
        let z = curve_bin_to_redshift(i);
        if let Some(z_slot) = zs.get_mut(i) {
            *z_slot = z;
        }
        let xe = history
            .sample(z, config)
            .map_or(1.0e-4, |(x, _)| x)
            .max(1.0e-4);
        // Log10 scale from 1e-4 (-4.0) to ~1.25 (+0.10) so primordial plateau, recombination cliff,
        // Dark Ages trough, and late H/He III reionization are all clearly legible simultaneously.
        let norm = ((xe.log10() + 4.0) / 4.10).clamp(0.06, 1.0) as f32;
        if let Some(h_slot) = heights.get_mut(i) {
            *h_slot = norm;
        }
    }
    (heights, zs)
}

fn bar_color_for_bin(bin_z: f64, is_cursor: bool) -> Color {
    if is_cursor {
        Color::srgb(1.0, 0.96, 0.68) // Bright gold-white live redshift cursor
    } else if bin_z >= 800.0 {
        Color::srgba(0.98, 0.56, 0.24, 0.90) // Primordial plasma / Recombination cliff
    } else if bin_z >= 25.0 {
        Color::srgba(0.36, 0.34, 0.78, 0.82) // Neutral Dark Ages trough
    } else {
        Color::srgba(0.28, 0.82, 1.0, 0.92) // Cosmic Dawn & H / He III Reionization rise
    }
}

/// Spawns the compact native `bevy_ui` HYREC-2 $x_e(z)$ ionization history chart inside the Cosmology Lab.
pub fn spawn_cosmology_ionization_plot(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                padding: UiRect::axes(Val::Px(5.0), Val::Px(4.0)),
                margin: UiRect::vertical(Val::Px(1.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.04, 0.09, 0.92)),
            BorderColor::all(Color::srgba(0.32, 0.55, 0.85, 0.45)),
        ))
        .with_children(|box_node| {
            box_node.spawn((
                CosmologyIonizationHeaderText,
                Text::new("HYREC-2 log₁₀ x_e(z)  |  Recombination → Dark Ages → Reionization"),
                TextFont {
                    font_size: FontSize::Px(8.5),
                    ..default()
                },
                TextColor(Color::srgb(0.68, 0.88, 1.0)),
                Pickable::IGNORE,
            ));

            // 36 bottom-aligned log-scale bars
            box_node
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::FlexEnd,
                    column_gap: Val::Px(1.5),
                    width: Val::Percent(100.0),
                    height: Val::Px(PLOT_HEIGHT_PX),
                    padding: UiRect::top(Val::Px(2.0)),
                    ..default()
                })
                .with_children(|plot| {
                    for idx in 0..IONIZATION_PLOT_BINS {
                        plot.spawn((
                            CosmologyIonizationBar(idx as u8),
                            Node {
                                flex_grow: 1.0,
                                height: Val::Px(4.0),
                                border_radius: BorderRadius::top(Val::Px(1.5)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.36, 0.34, 0.78, 0.82)),
                            Pickable::IGNORE,
                        ));
                    }
                });

            // Compact redshift axis footer
            box_node.spawn((
                Text::new("z=3000      z≈1090 (CMB)      z≈100 (Dark Ages)      z_re      z=0"),
                TextFont {
                    font_size: FontSize::Px(8.0),
                    ..default()
                },
                TextColor(Color::srgba(0.62, 0.74, 0.88, 0.85)),
                Pickable::IGNORE,
            ));
        });
}

/// Synchronizes the 36-bin HYREC-2 $x_e(z)$ diagnostic chart and live redshift cursor.
pub fn update_cosmology_diagnostics_plot_system(
    scenario_state: Option<Res<ActiveScenarioState>>,
    config: Res<CosmologyConfig>,
    state: Res<CosmologyState>,
    mut history: ResMut<RecombinationHistory>,
    mut cache: Local<IonizationPlotCache>,
    mut header_q: Query<&mut Text, With<CosmologyIonizationHeaderText>>,
    mut bars_q: Query<(&CosmologyIonizationBar, &mut Node, &mut BackgroundColor)>,
) {
    let active = scenario_state
        .as_deref()
        .is_some_and(|s| s.current_preset == ScenarioPreset::BigBangCosmology);
    if !active {
        return;
    }

    let config_changed = cache.last_config.is_none_or(|prev| prev != *config);
    if config_changed {
        let (heights, zs) = sample_ionization_curve_bins(&mut history, &config);
        cache.heights_norm = heights;
        cache.bin_redshifts = zs;
        cache.last_config = Some(*config);
    }

    let cursor_bin = redshift_to_curve_bin(state.redshift);
    let cursor_changed = cache.last_cursor_bin != Some(cursor_bin);

    if config_changed || cursor_changed {
        cache.last_cursor_bin = Some(cursor_bin);
        for (bar, mut node, mut bg) in &mut bars_q {
            let idx = bar.0 as usize;
            let h_norm = cache.heights_norm.get(idx).copied().unwrap_or(0.06);
            let bin_z = cache.bin_redshifts.get(idx).copied().unwrap_or(0.0);
            let target_h = Val::Px((h_norm * PLOT_HEIGHT_PX).clamp(2.5, PLOT_HEIGHT_PX));
            if node.height != target_h {
                node.height = target_h;
            }
            let target_col = bar_color_for_bin(bin_z, idx == cursor_bin);
            if bg.0 != target_col {
                bg.0 = target_col;
            }
        }
    }

    let z_label = if state.redshift > 1.0e4 {
        format!("{:.1e}", state.redshift)
    } else {
        format!("{:.1}", state.redshift)
    };
    let header_str = format!(
        "HYREC-2 log₁₀ x_e(z)  |  Cursor z = {z_label} (x_e = {:.4})",
        state.ionization_xe
    );
    for mut txt in &mut header_q {
        if txt.0 != header_str {
            txt.0.clone_from(&header_str);
        }
    }
}
