//! Interactive Cosmology Lab Live Diagnostic Workbench (`x_e(z)`, `C_ℓ CMB`, `P(k) Matter`).
//!
//! Renders a compact 36-bin native `bevy_ui` bar chart with three switchable live tabs:
//! 1. **`x_e(z)`**: HYREC-2 ionization history spanning $z = 3000 \to 0$ (plasma plateau,
//!    $z \approx 1090$ recombination cliff, Dark Ages trough, H / He III reionization) + live $z$ cursor.
//! 2. **`C_ℓ CMB`**: Analytical CMB TT angular power spectrum $D_\ell = \ell(\ell+1)C_\ell / 2\pi$
//!    ($\ell = 2 \to 2200$) showing Sachs-Wolfe plateau, baryon-loaded acoustic peaks 1–5, Silk damping,
//!    and reionization suppression, with a cursor tracking the 1st acoustic peak $\ell_1$.
//! 3. **`P(k) Matter`**: Linear matter power spectrum $P(k)$ ($k = 10^{-3} \to 5\ h\,\text{Mpc}^{-1}$)
//!    with Eisenstein–Hu BAO wiggles and $\Sigma m_\nu$ free-streaming suppression, with a live cursor
//!    tracking the comoving Hubble horizon scale $k_H(z)$.

use std::fmt::Write;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::game::ui::types::HudButton;
use crate::game::ui::window_frame::logical_rect_contains;
use crate::simulation::cosmology::{
    CmbAcousticSummary, CosmologicalSeedTelemetry, CosmologyConfig, CosmologyState,
    RecombinationHistory, cmb_multipole_to_bin, comoving_horizon_wavenumber_k_h_mpc,
    matter_wavenumber_k_to_bin, sample_cmb_cl_bins, sample_matter_pk_bins,
};
use crate::simulation::resources::PlayerInteractionState;
use crate::simulation::scenarios::{ActiveScenarioState, ScenarioPreset};

/// Number of columns in the Cosmology Lab diagnostic chart.
pub const IONIZATION_PLOT_BINS: usize = 36;
/// Highest redshift plotted at the left edge of the $x_e(z)$ chart.
pub const IONIZATION_PLOT_Z_MAX: f64 = 3_000.0;
/// Chart plot height in logical pixels.
const PLOT_HEIGHT_PX: f32 = 42.0;

/// Active tab selected in the Cosmology Lab diagnostic chart card.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CosmologyDiagnosticMode {
    /// HYREC-2 $\log_{10} x_e(z)$ ionization history ($z = 3000 \to 0$).
    #[default]
    IonizationXe,
    /// CMB TT angular power spectrum $D_\ell$ ($\mu\text{K}^2$, $\ell = 2 \to 2200$).
    CmbAngularCl,
    /// Linear matter power spectrum $\log_{10} P(k)$ ($k = 10^{-3} \to 5\ h\,\text{Mpc}^{-1}$).
    MatterPowerPk,
}

/// Marker for one of the 3 switchable diagnostic mode tab pills above the 36-bin chart.
#[derive(Component, Debug, Clone, Copy)]
pub struct CosmologyDiagnosticTabButton(pub CosmologyDiagnosticMode);

/// Marker for an individual vertical bar column (`0..IONIZATION_PLOT_BINS`) in the diagnostic plot.
#[derive(Component, Debug, Clone, Copy)]
pub struct CosmologyIonizationBar(pub u8);

/// Marker for the live header readout line above the 36-bin plot.
#[derive(Component, Debug, Clone, Copy)]
pub struct CosmologyIonizationHeaderText;

/// Marker for the axis footer line below the 36-bin plot.
#[derive(Component, Debug, Clone, Copy)]
pub struct CosmologyDiagnosticFooterText;

/// Cached sampled bar heights for all three tabs so switching tabs or stepping time
/// avoids redundant HYREC-2 / transfer-function evaluations.
pub struct CosmologyDiagnosticsCache {
    last_physics_key: Option<[u64; 9]>,
    last_mode: Option<CosmologyDiagnosticMode>,
    last_cursor_bin: Option<usize>,
    xe_heights: [f32; IONIZATION_PLOT_BINS],
    xe_redshifts: [f64; IONIZATION_PLOT_BINS],
    cl_heights: [f32; IONIZATION_PLOT_BINS],
    cl_multipoles: [f64; IONIZATION_PLOT_BINS],
    cmb_summary: Option<CmbAcousticSummary>,
    pk_heights: [f32; IONIZATION_PLOT_BINS],
    pk_wavenumbers: [f64; IONIZATION_PLOT_BINS],
    pk_peak_k: f64,
}

impl Default for CosmologyDiagnosticsCache {
    fn default() -> Self {
        Self {
            last_physics_key: None,
            last_mode: None,
            last_cursor_bin: None,
            xe_heights: [0.06; IONIZATION_PLOT_BINS],
            xe_redshifts: [0.0; IONIZATION_PLOT_BINS],
            cl_heights: [0.06; IONIZATION_PLOT_BINS],
            cl_multipoles: [2.0; IONIZATION_PLOT_BINS],
            cmb_summary: None,
            pk_heights: [0.06; IONIZATION_PLOT_BINS],
            pk_wavenumbers: [1.0e-3; IONIZATION_PLOT_BINS],
            pk_peak_k: 0.016,
        }
    }
}

fn physics_cache_key(c: &CosmologyConfig) -> [u64; 9] {
    [
        c.omega_m.to_bits(),
        c.omega_b.to_bits(),
        c.omega_lambda.to_bits(),
        c.h0_km_s_mpc.to_bits(),
        c.spectral_index_ns.to_bits(),
        c.fluctuation_amp_mult.to_bits(),
        c.sum_neutrino_mass_ev.to_bits(),
        c.reionization_midpoint_redshift.to_bits(),
        c.reionization_width_redshift.to_bits(),
    ]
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
        let norm = ((xe.log10() + 4.0) / 4.10).clamp(0.06, 1.0) as f32;
        if let Some(h_slot) = heights.get_mut(i) {
            *h_slot = norm;
        }
    }
    (heights, zs)
}

fn bar_color_for_mode(
    mode: CosmologyDiagnosticMode,
    axis_val: f64,
    pk_peak_k: f64,
    is_cursor: bool,
) -> Color {
    if is_cursor {
        return Color::srgb(1.0, 0.96, 0.68);
    }
    match mode {
        CosmologyDiagnosticMode::IonizationXe => {
            if axis_val >= 800.0 {
                Color::srgba(0.98, 0.56, 0.24, 0.90) // Primordial plasma / Recombination cliff
            } else if axis_val >= 25.0 {
                Color::srgba(0.36, 0.34, 0.78, 0.82) // Neutral Dark Ages trough
            } else {
                Color::srgba(0.28, 0.82, 1.0, 0.92) // Cosmic Dawn & H / He III Reionization rise
            }
        }
        CosmologyDiagnosticMode::CmbAngularCl => {
            if axis_val < 95.0 {
                Color::srgba(0.26, 0.58, 0.96, 0.88) // Low-l Sachs-Wolfe & ISW plateau
            } else if axis_val <= 1_050.0 {
                Color::srgba(1.0, 0.64, 0.22, 0.92) // Acoustic oscillation peaks 1-3
            } else {
                Color::srgba(0.84, 0.32, 0.56, 0.86) // Silk photon-diffusion damping tail
            }
        }
        CosmologyDiagnosticMode::MatterPowerPk => {
            if axis_val < pk_peak_k * 1.15 {
                Color::srgba(0.24, 0.84, 0.66, 0.88) // Super-equality Harrison-Zel'dovich k^n_s rise
            } else if axis_val <= 0.32 {
                Color::srgba(0.30, 0.78, 1.0, 0.92) // BAO wiggle band
            } else {
                Color::srgba(0.66, 0.42, 0.98, 0.88) // Small-scale & massive-neutrino damping tail
            }
        }
    }
}

const fn footer_for_mode(mode: CosmologyDiagnosticMode) -> &'static str {
    match mode {
        CosmologyDiagnosticMode::IonizationXe => {
            "z=3000      z≈1090 (CMB)      z≈100 (Dark Ages)      z_re      z=0"
        }
        CosmologyDiagnosticMode::CmbAngularCl => {
            "ℓ=2 (SW)     ℓ₁≈220 (1st)     ℓ₂≈535     ℓ₃≈820     ℓ>1350 (Silk)"
        }
        CosmologyDiagnosticMode::MatterPowerPk => {
            "k=10⁻³ h/Mpc     k_eq (Peak)     BAO Wiggles     k=5 (Σm_ν Damp)"
        }
    }
}

/// Spawns the compact native `bevy_ui` 3-tab cosmological diagnostic chart inside the Cosmology Lab.
pub fn spawn_cosmology_ionization_plot(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.5),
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
            // Switchable 3-tab bar: [x_e(z)] [C_ℓ CMB] [P(k) Matter]
            box_node
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(3.0),
                    width: Val::Percent(100.0),
                    ..default()
                })
                .with_children(|tabs| {
                    let modes = [
                        (CosmologyDiagnosticMode::IonizationXe, "⚡ x_e(z) History"),
                        (CosmologyDiagnosticMode::CmbAngularCl, "🌡️ C_ℓ CMB Peaks"),
                        (CosmologyDiagnosticMode::MatterPowerPk, "🕸️ P(k) Matter"),
                    ];
                    for (mode, label) in modes {
                        let active = mode == CosmologyDiagnosticMode::IonizationXe;
                        tabs.spawn((
                            HudButton,
                            CosmologyDiagnosticTabButton(mode),
                            Node {
                                flex_grow: 1.0,
                                justify_content: JustifyContent::Center,
                                padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                border_radius: BorderRadius::all(Val::Px(2.5)),
                                ..default()
                            },
                            BackgroundColor(if active {
                                Color::srgba(0.16, 0.30, 0.52, 0.96)
                            } else {
                                Color::srgba(0.06, 0.10, 0.18, 0.88)
                            }),
                            BorderColor::all(if active {
                                Color::srgba(0.55, 0.86, 1.0, 0.90)
                            } else {
                                Color::srgba(0.28, 0.45, 0.68, 0.45)
                            }),
                        ))
                        .with_children(|btn| {
                            btn.spawn((
                                Text::new(label),
                                TextFont {
                                    font_size: FontSize::Px(8.5),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.90, 0.96, 1.0)),
                                Pickable::IGNORE,
                            ));
                        });
                    }
                });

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

            // 36 bottom-aligned bars reused across all 3 diagnostic modes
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

            box_node.spawn((
                CosmologyDiagnosticFooterText,
                Text::new(footer_for_mode(CosmologyDiagnosticMode::IonizationXe)),
                TextFont {
                    font_size: FontSize::Px(8.0),
                    ..default()
                },
                TextColor(Color::srgba(0.62, 0.74, 0.88, 0.85)),
                Pickable::IGNORE,
            ));
        });
}

/// Handles clicks on the `[x_e(z)] / [C_ℓ CMB] / [P(k) Matter]` diagnostic tabs.
pub fn handle_cosmology_diagnostics_interactions_system(
    state: Res<CosmologyState>,
    mut mode_res: Option<ResMut<CosmologyDiagnosticMode>>,
    mut player_state: ResMut<PlayerInteractionState>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    tab_btns: Query<(
        &CosmologyDiagnosticTabButton,
        &ComputedNode,
        &UiGlobalTransform,
        Option<&bevy::picking::hover::Hovered>,
    )>,
) {
    if !state.active || !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    let Some(ref mut mode) = mode_res else {
        return;
    };
    let cursor = windows.single().ok().and_then(Window::cursor_position);
    for (tab, comp, gtf, hovered) in &tab_btns {
        let hit = hovered.is_some_and(bevy::picking::hover::Hovered::get)
            || cursor.is_some_and(|c| logical_rect_contains(c, comp, gtf));
        if hit {
            player_state.just_selected_via_ui = true;
            **mode = tab.0;
        }
    }
}

fn format_diagnostic_header(
    mode: CosmologyDiagnosticMode,
    state: &CosmologyState,
    config: &CosmologyConfig,
    cache: &CosmologyDiagnosticsCache,
) -> String {
    match mode {
        CosmologyDiagnosticMode::IonizationXe => {
            let z_label = if state.redshift > 1.0e4 {
                format!("{:.1e}", state.redshift)
            } else {
                format!("{:.1}", state.redshift)
            };
            format!(
                "HYREC-2 log₁₀ x_e(z)  |  Cursor z = {z_label} (x_e = {:.4})",
                state.ionization_xe
            )
        }
        CosmologyDiagnosticMode::CmbAngularCl => {
            if let Some(s) = cache.cmb_summary {
                format!(
                    "CMB TT D_ℓ (µK²)  |  ℓ₁ = {:.0} (ℓ_A = {:.0})  |  R_* = {:.2}, τ = {:.3}",
                    s.ell_first_peak, s.ell_acoustic, s.baryon_loading_r_star, s.tau_reion
                )
            } else {
                "CMB TT D_ℓ (µK²)  |  Acoustic Peak Spectrum".to_string()
            }
        }
        CosmologyDiagnosticMode::MatterPowerPk => {
            let k_h = comoving_horizon_wavenumber_k_h_mpc(state.redshift, config);
            format!(
                "Matter log₁₀ P(k)  |  k_eq ≈ {:.3} h/Mpc  |  Horizon k_H = {:.1e}, Σm_ν = {:.2} eV",
                cache.pk_peak_k, k_h, config.sum_neutrino_mass_ev
            )
        }
    }
}

fn refresh_diagnostics_cache_if_needed(
    cache: &mut CosmologyDiagnosticsCache,
    history: &mut RecombinationHistory,
    config: &CosmologyConfig,
) -> bool {
    let phys_key = physics_cache_key(config);
    if cache.last_physics_key == Some(phys_key) {
        return false;
    }
    let (xe_h, xe_z) = sample_ionization_curve_bins(history, config);
    let (cl_h, cl_l, summary) = sample_cmb_cl_bins(config);
    let (pk_h, pk_k, k_peak) = sample_matter_pk_bins(config);
    cache.xe_heights = xe_h;
    cache.xe_redshifts = xe_z;
    cache.cl_heights = cl_h;
    cache.cl_multipoles = cl_l;
    cache.cmb_summary = Some(summary);
    cache.pk_heights = pk_h;
    cache.pk_wavenumbers = pk_k;
    cache.pk_peak_k = k_peak;
    cache.last_physics_key = Some(phys_key);
    true
}

/// Synchronizes the 36-bin Cosmology Lab diagnostic chart, tab highlights, headers, and live cursor.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Updates tab pill highlights, header, footer, and 36 bar nodes across 3 cosmological diagnostic modes"
)]
pub fn update_cosmology_diagnostics_plot_system(
    scenario_state: Option<Res<ActiveScenarioState>>,
    config: Res<CosmologyConfig>,
    state: Res<CosmologyState>,
    mode_res: Option<Res<CosmologyDiagnosticMode>>,
    mut history: ResMut<RecombinationHistory>,
    mut cache: Local<CosmologyDiagnosticsCache>,
    mut tab_q: Query<
        (
            &CosmologyDiagnosticTabButton,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        Without<CosmologyIonizationBar>,
    >,
    mut header_q: Query<
        &mut Text,
        (
            With<CosmologyIonizationHeaderText>,
            Without<CosmologyDiagnosticFooterText>,
        ),
    >,
    mut footer_q: Query<
        &mut Text,
        (
            With<CosmologyDiagnosticFooterText>,
            Without<CosmologyIonizationHeaderText>,
        ),
    >,
    mut bars_q: Query<
        (&CosmologyIonizationBar, &mut Node, &mut BackgroundColor),
        Without<CosmologyDiagnosticTabButton>,
    >,
) {
    if !scenario_state
        .as_deref()
        .is_some_and(|s| s.current_preset == ScenarioPreset::BigBangCosmology)
    {
        return;
    }

    let mode = mode_res.as_deref().copied().unwrap_or_default();
    let config_changed = refresh_diagnostics_cache_if_needed(&mut cache, &mut history, &config);
    let cursor_bin = match mode {
        CosmologyDiagnosticMode::IonizationXe => redshift_to_curve_bin(state.redshift),
        CosmologyDiagnosticMode::CmbAngularCl => cache
            .cmb_summary
            .map_or(10, |s| cmb_multipole_to_bin(s.ell_first_peak)),
        CosmologyDiagnosticMode::MatterPowerPk => {
            matter_wavenumber_k_to_bin(comoving_horizon_wavenumber_k_h_mpc(state.redshift, &config))
        }
    };

    let mode_changed = cache.last_mode != Some(mode);
    let cursor_changed = cache.last_cursor_bin != Some(cursor_bin);

    if mode_changed {
        for (tab, mut bg, mut bd) in &mut tab_q {
            let sel = tab.0 == mode;
            bg.0 = if sel {
                Color::srgba(0.16, 0.30, 0.52, 0.96)
            } else {
                Color::srgba(0.06, 0.10, 0.18, 0.88)
            };
            *bd = BorderColor::all(if sel {
                Color::srgba(0.55, 0.86, 1.0, 0.90)
            } else {
                Color::srgba(0.28, 0.45, 0.68, 0.45)
            });
        }
        let footer_str = footer_for_mode(mode);
        for mut txt in &mut footer_q {
            if txt.0 != footer_str {
                txt.0 = footer_str.to_string();
            }
        }
        cache.last_mode = Some(mode);
    }

    if config_changed || mode_changed || cursor_changed {
        cache.last_cursor_bin = Some(cursor_bin);
        for (bar, mut node, mut bg) in &mut bars_q {
            let idx = bar.0 as usize;
            let (h_norm, axis_val) = match mode {
                CosmologyDiagnosticMode::IonizationXe => (
                    cache.xe_heights.get(idx).copied().unwrap_or(0.06),
                    cache.xe_redshifts.get(idx).copied().unwrap_or(0.0),
                ),
                CosmologyDiagnosticMode::CmbAngularCl => (
                    cache.cl_heights.get(idx).copied().unwrap_or(0.06),
                    cache.cl_multipoles.get(idx).copied().unwrap_or(2.0),
                ),
                CosmologyDiagnosticMode::MatterPowerPk => (
                    cache.pk_heights.get(idx).copied().unwrap_or(0.06),
                    cache.pk_wavenumbers.get(idx).copied().unwrap_or(1.0e-3),
                ),
            };
            let target_h = Val::Px((h_norm * PLOT_HEIGHT_PX).clamp(2.5, PLOT_HEIGHT_PX));
            if node.height != target_h {
                node.height = target_h;
            }
            let target_col = bar_color_for_mode(mode, axis_val, cache.pk_peak_k, idx == cursor_bin);
            if bg.0 != target_col {
                bg.0 = target_col;
            }
        }
    }

    let header_str = format_diagnostic_header(mode, &state, &config, &cache);
    for mut txt in &mut header_q {
        if txt.0 != header_str {
            txt.0.clone_from(&header_str);
        }
    }
}

/// Appends live Globular Cluster Core Collapse or Degenerate & Black Hole Era telemetry
/// to the top-left `HudHeaderStatsText` card whenever either scenario is active.
pub fn append_special_scenario_hud_telemetry(
    scenario_state: Option<Res<ActiveScenarioState>>,
    globular: Option<Res<crate::simulation::scenarios::GlobularClusterState>>,
    degenerate: Option<Res<crate::simulation::scenarios::DegenerateEraState>>,
    mut header_q: Query<&mut Text, With<crate::game::ui::types::HudHeaderStatsText>>,
) {
    let Some(preset) = scenario_state.as_deref().map(|s| s.current_preset) else {
        return;
    };
    let line = match preset {
        ScenarioPreset::GlobularClusterCoreCollapse => {
            let Some(g) = globular.as_deref() else {
                return;
            };
            format!(
                "\n🌟 GLOBULAR CORE: r_c={:.0} AU ({:.0}% collapse) | σ={:.1} km/s | Seg={:.2}\n🕳️ IMBH: {:.1} M☉ | 💙 Stragglers: {} | 💨 Runaways: {} | Mergers: {}",
                g.current_core_radius_au,
                g.core_collapse_progress * 100.0,
                g.velocity_dispersion_km_s,
                g.mass_segregation_ratio,
                g.central_imbh_mass_solar,
                g.blue_straggler_count,
                g.runaway_ejection_count,
                g.merger_count,
            )
        }
        ScenarioPreset::DegenerateBlackHoleEra => {
            let Some(d) = degenerate.as_deref() else {
                return;
            };
            format!(
                "\n⚫ {} (t = 10^{:.1} yr)\nWD: {} | Black Dwarfs: {} | Iron Stars: {} | 🔥 BD Ignitions: {}\n🕳️ Active BHs: {} | ⚡ Hawking Flashes: {} | Max T_H: {:.2e} K",
                d.epoch.label(),
                d.log10_years,
                d.white_dwarf_count,
                d.black_dwarf_count,
                d.iron_star_count,
                d.brown_dwarf_ignitions,
                d.active_black_holes,
                d.hawking_evaporations,
                d.hottest_hawking_temp_k,
            )
        }
        _ => return,
    };
    if let Ok(mut text) = header_q.single_mut()
        && !text.0.contains("🌟 GLOBULAR CORE:")
        && !text.0.contains("⚡ Hawking Flashes:")
    {
        text.0.push_str(&line);
    }
}

/// Formats cosmic proper time cleanly across all 53 orders of magnitude ($10^{-36}\text{ s} \to \text{Gyr}$).
#[must_use]
pub fn format_cosmic_time(log10_sec: f64, years: f64) -> String {
    if log10_sec < -2.0 {
        format!("10^{log10_sec:.1} s")
    } else if log10_sec < 2.0 {
        format!("{:.2} s", 10.0_f64.powf(log10_sec))
    } else if log10_sec < 3.8 {
        format!("{:.1} min", 10.0_f64.powf(log10_sec) / 60.0)
    } else if years < 1_000.0 {
        format!("{years:.1} yr")
    } else if years < 1.0e6 {
        format!("{:.1} kyr", years / 1_000.0)
    } else if years < 1.0e9 {
        format!("{:.1} Myr", years / 1.0e6)
    } else {
        format!("{:.2} Gyr", years / 1.0e9)
    }
}

/// Appends cosmological seed pedigree telemetry to the Target Inspector.
pub fn append_cosmological_seed_telemetry(out: &mut String, tele: &CosmologicalSeedTelemetry) {
    out.push_str("\n─── 《 COSMOLOGICAL SEED TELEMETRY 》 ───\n");
    let _ = writeln!(out, "• Pathway: {}", tele.seed_channel.label());
    let _ = writeln!(
        out,
        "• Birth Redshift: z = {:.2} | Host Halo: {:.2e} M☉",
        tele.birth_redshift, tele.host_halo_mass_solar
    );
    let _ = writeln!(
        out,
        "• Lyman-Werner Flux: J_21 = {:.1} | N_H = {:.2e} cm⁻²",
        tele.lyman_werner_j21, tele.hydrogen_column_density_cm2
    );
    if tele.is_little_red_dot {
        out.push_str("• JWST Little Red Dot: Compact crimson Balmer-break cocoon (use Cosmology Lab to zoom into 60 AU system scale)\n");
    }
}

/// Formats the live `COSMOLOGY LAB` telemetry block.
#[must_use]
pub fn format_cosmology_telemetry(
    state: &crate::simulation::cosmology::CosmologyState,
    config: &crate::simulation::cosmology::CosmologyConfig,
) -> String {
    use std::fmt::Write as _;
    let t_str = super::cosmology_panel::format_cosmic_time(
        state.log10_cosmic_seconds,
        state.cosmic_time_years,
    );
    let z_str = if state.redshift > 1.0e5 {
        format!("{:.1e}", state.redshift)
    } else {
        format!("{:.1}", state.redshift)
    };
    let temp_str = if state.cmb_temp_k > 1.0e6 {
        format!("{:.2e} K", state.cmb_temp_k)
    } else {
        format!("{:.1} K", state.cmb_temp_k)
    };
    let max_bh_str = if state.max_smbh_mass_solar >= 1.0e5 {
        format!("{:.2e} M☉", state.max_smbh_mass_solar)
    } else if state.max_smbh_mass_solar > 0.0 {
        format!("{:.0} M☉", state.max_smbh_mass_solar)
    } else {
        "—".to_string()
    };

    let proper_mpc =
        crate::simulation::cosmology::COSMOLOGY_BOX_SIZE_CMPC * state.scale_factor.max(1e-30);
    let proper_ly = proper_mpc * crate::rendering::capture::LIGHT_YEARS_PER_MPC;
    let proper_size_str = if proper_ly >= 1.0e9 {
        format!("{:.2} Gly ({proper_mpc:.0} Mpc)", proper_ly / 1.0e9)
    } else if proper_ly >= 1.0e6 {
        format!("{:.1} Mly ({proper_mpc:.1} Mpc)", proper_ly / 1.0e6)
    } else if proper_ly >= 1.0e3 {
        format!("{:.1} kly", proper_ly / 1.0e3)
    } else if proper_ly >= 0.01 {
        format!("{proper_ly:.2} ly")
    } else {
        format!("{proper_ly:.2e} ly")
    };

    let h_str = if state.hubble_km_s_mpc.abs() >= 1.0e5 {
        format!("{:.2e}", state.hubble_km_s_mpc)
    } else {
        format!("{:.1}", state.hubble_km_s_mpc)
    };

    let mut out = String::with_capacity(680);
    let _ = writeln!(out, "EPOCH: {}", state.epoch.label());
    let _ = writeln!(
        out,
        "t = {t_str} | z = {z_str} | a = {:.3e} | H = {h_str} km/s/Mpc",
        state.scale_factor
    );
    let _ = writeln!(
        out,
        "Proper Diameter: {proper_size_str} | Comoving: 93.0 Gly (Observable Universe)"
    );
    let _ = writeln!(
        out,
        "T_CMB = {temp_str} | x_e = {:.4} | τ_T = {:.2} | r_s = {:.1} cMpc",
        state.ionization_xe, state.thomson_tau, state.sound_horizon_cmpc
    );
    let _ = writeln!(
        out,
        "Inflation: N_e = {:.1}/60 | r = {:.4} | Source-driven Q_HII = {:.0}%",
        state.inflaton_efolds,
        state.tensor_to_scalar_r,
        state.reionized_fraction * 100.0
    );
    let _ = writeln!(
        out,
        "Optical-depth x_e model (separate tanh history): H z_re = {:.1}, Δz = {:.1}; He III z_re = {:.1}, Δz = {:.1} | Σm_ν = {:.2} eV",
        config.reionization_midpoint_redshift,
        config.reionization_width_redshift,
        config.helium_double_ionization_midpoint_redshift,
        config.helium_double_ionization_width_redshift,
        config.sum_neutrino_mass_ev
    );
    let _ = writeln!(
        out,
        "BBN: H {:.1}% | ⁴He {:.2}% | D/H {:.2e} | ⁷Li/H {:.2e}",
        state.bbn_h_mass_frac * 100.0,
        state.bbn_he4_mass_frac * 100.0,
        state.bbn_d_over_h,
        state.bbn_li7_over_h
    );
    match crate::simulation::cosmology::compute_bbn_abundances(config.omega_b_h2()) {
        Ok(abundances) => {
            let _ = writeln!(
                out,
                "BBN nuclear-rate 1σ: Yp {:.2e} | D/H {:.2e} | ⁷Li/H {:.2e}",
                abundances.sigma_y_p, abundances.sigma_d_over_h, abundances.sigma_li7_over_h
            );
        }
        Err(error) => {
            let _ = writeln!(out, "BBN uncertainties unavailable: {error}");
        }
    }
    let _ = write!(
        out,
        "SMBH Census (Ω_k={:+.3}): Pop-III {} | Light BH {} | Cluster {} | PBH {} | LRDs {} | Max BH {}",
        config.omega_k(),
        state.pop3_count,
        state.light_seed_bh_count,
        state.medium_seed_bh_count,
        state.pbh_count,
        state.lrd_count,
        max_bh_str
    );
    out
}
