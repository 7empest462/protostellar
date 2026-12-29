//! Interactive `COSMOLOGY LAB` Floating Drawer for `ScenarioPreset::BigBangCosmology`.
//!
//! Displays live $\Lambda\text{CDM}$ epoch telemetry (proper time $10^{-36}\text{ s} \to \text{Gyr}$,
//! redshift $z$, $T_{\text{CMB}}$, HYREC-2 $x_e$, prescribed reionization assumptions, BBN abundances,
//! and 3-pathway SMBH seed census), provides 7 one-click epoch jump pills, live cosmological
//! parameter controls, and a one-click **"🔭 Zoom Into Little Red Dot"** system handoff.

use std::fmt::Write;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::game::ui::NotificationToast;
use crate::game::ui::types::HudButton;
use crate::game::ui::window_frame::{
    DraggableWindowRoot, draggable_title_bar_bundle, logical_rect_contains, spawn_drag_grip_dots,
    spawn_window_dock_reset_button,
};
use crate::rendering::camera::PanOrbitCamera;
use crate::simulation::components::{
    BlackHoleStarState, BodyType, CelestialBody, Radius, SimPosition,
};
use crate::simulation::cosmology::{
    CosmologicalSeedTelemetry, CosmologyConfig, CosmologyEpoch, CosmologyJumpEpochEvent,
    CosmologyState, RecombinationHistory, SmhbSeedChannel, ZoomIntoLittleRedDotEvent,
    compute_bbn_abundances, rebuild_cosmology_field, sync_friedmann_state_from_clock,
    sync_thermal_history_state,
};
use crate::simulation::resources::PlayerInteractionState;
use crate::simulation::scenarios::{ActiveScenarioState, ScenarioPreset};

#[derive(Component)]
pub struct CosmologyPanelRoot;

#[derive(Component)]
pub struct CosmologyTelemetryText;

#[derive(Component, Clone, Copy)]
pub struct CosmologyEpochJumpButton(pub CosmologyEpoch);

#[derive(Component, Clone, Copy)]
pub enum CosmologyParamButton {
    OmegaM(f64),
    OmegaLambda(f64),
    OmegaB(f64),
    FluctuationAmp(f64),
    SpectralTilt(f64),
    LymanWerner(f64),
    NeutrinoMass(f64),
    ReionizationMidpoint(f64),
    ReionizationWidth(f64),
    ResetPlanck,
    ToggleCosmicWeb,
    ZoomLittleRedDot,
}

#[derive(Component, Clone, Copy)]
pub struct CosmologyParamReadout(pub u8);

#[derive(Component, Clone, Copy)]
pub struct CosmologyWebToggleText;

#[derive(Component, Clone, Copy)]
pub struct CosmologyPoiButton(pub u8);

#[derive(Component, Clone, Copy)]
pub struct CosmologyPoiText(pub u8);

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

/// Formats the live `COSMOLOGY LAB` telemetry block.
#[must_use]
pub fn format_cosmology_telemetry(state: &CosmologyState, config: &CosmologyConfig) -> String {
    let t_str = format_cosmic_time(state.log10_cosmic_seconds, state.cosmic_time_years);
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
    match compute_bbn_abundances(config.omega_b_h2()) {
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

fn spawn_tiny_action_btn<C: Component>(
    parent: &mut ChildSpawnerCommands,
    marker: C,
    label: &str,
    bg: Color,
    border: Color,
) {
    parent
        .spawn((
            HudButton,
            marker,
            Node {
                padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
            BackgroundColor(bg),
            BorderColor::all(border),
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(9.5),
                    ..default()
                },
                TextColor(Color::srgb(0.92, 0.96, 1.0)),
                Pickable::IGNORE,
            ));
        });
}

fn spawn_param_row(
    parent: &mut ChildSpawnerCommands,
    idx: u8,
    minus_btn: CosmologyParamButton,
    plus_btn: CosmologyParamButton,
    initial_label: &str,
) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: Val::Px(4.0),
            width: Val::Percent(100.0),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                CosmologyParamReadout(idx),
                Text::new(initial_label),
                TextFont {
                    font_size: FontSize::Px(9.5),
                    ..default()
                },
                TextColor(Color::srgb(0.78, 0.90, 1.0)),
            ));
            row.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(3.0),
                ..default()
            })
            .with_children(|btns| {
                let bg = Color::srgba(0.08, 0.14, 0.24, 0.92);
                let bd = Color::srgba(0.38, 0.72, 0.95, 0.55);
                spawn_tiny_action_btn(btns, minus_btn, "−", bg, bd);
                spawn_tiny_action_btn(btns, plus_btn, "+", bg, bd);
            });
        });
}

fn spawn_cosmology_controls_section(panel: &mut ChildSpawnerCommands) {
    // Cosmological parameters, neutrino mass, and the optical-depth reionization prescription.
    spawn_param_row(
        panel,
        0,
        CosmologyParamButton::OmegaM(-0.05),
        CosmologyParamButton::OmegaM(0.05),
        "Matter Ω_cb: 0.314",
    );
    spawn_param_row(
        panel,
        1,
        CosmologyParamButton::OmegaLambda(-0.10),
        CosmologyParamButton::OmegaLambda(0.10),
        "Dark Energy Ω_Λ: 0.685",
    );
    spawn_param_row(
        panel,
        2,
        CosmologyParamButton::OmegaB(-0.01),
        CosmologyParamButton::OmegaB(0.01),
        "Baryons Ω_b: 0.049",
    );
    spawn_param_row(
        panel,
        3,
        CosmologyParamButton::FluctuationAmp(-0.25),
        CosmologyParamButton::FluctuationAmp(0.25),
        "Fluctuation Amp: 1.00×",
    );
    spawn_param_row(
        panel,
        4,
        CosmologyParamButton::SpectralTilt(-0.02),
        CosmologyParamButton::SpectralTilt(0.02),
        "Spectral Tilt n_s: 0.965",
    );
    spawn_param_row(
        panel,
        5,
        CosmologyParamButton::LymanWerner(-0.25),
        CosmologyParamButton::LymanWerner(0.25),
        "Lyman-Werner DCBH: 1.00×",
    );
    spawn_param_row(
        panel,
        6,
        CosmologyParamButton::NeutrinoMass(-0.03),
        CosmologyParamButton::NeutrinoMass(0.03),
        "Neutrino Mass Σmν: 0.06 eV",
    );
    spawn_param_row(
        panel,
        7,
        CosmologyParamButton::ReionizationMidpoint(-0.5),
        CosmologyParamButton::ReionizationMidpoint(0.5),
        "H Reionization z_re: 7.7",
    );
    spawn_param_row(
        panel,
        8,
        CosmologyParamButton::ReionizationWidth(-0.1),
        CosmologyParamButton::ReionizationWidth(0.1),
        "H Reionization Δz: 0.5",
    );

    // Bottom action strip: Reset Planck 2018 + Highlight Cosmic Web + Zoom Into Little Red Dot
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: Val::Px(4.0),
            row_gap: Val::Px(4.0),
            margin: UiRect::top(Val::Px(3.0)),
            ..default()
        })
        .with_children(|row| {
            spawn_tiny_action_btn(
                row,
                CosmologyParamButton::ResetPlanck,
                "↺ Planck",
                Color::srgba(0.10, 0.16, 0.28, 0.95),
                Color::srgba(0.45, 0.80, 1.0, 0.65),
            );
            row.spawn((
                HudButton,
                CosmologyParamButton::ToggleCosmicWeb,
                Node {
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.16, 0.08, 0.30, 0.95)),
                BorderColor::all(Color::srgba(0.68, 0.45, 1.0, 0.78)),
            ))
            .with_children(|b| {
                b.spawn((
                    CosmologyWebToggleText,
                    Text::new("🕸️ Web: OFF"),
                    TextFont {
                        font_size: FontSize::Px(9.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.92, 0.88, 1.0)),
                    Pickable::IGNORE,
                ));
            });
            spawn_tiny_action_btn(
                row,
                CosmologyParamButton::ZoomLittleRedDot,
                "🔭 Zoom LRD",
                Color::srgba(0.32, 0.06, 0.10, 0.96),
                Color::srgba(1.0, 0.42, 0.36, 0.85),
            );
        });

    spawn_cosmology_poi_strip(panel);
}

fn spawn_cosmology_poi_strip(panel: &mut ChildSpawnerCommands) {
    // Dynamic Points of Interest (POIs) populated as Singularity / Pop-III / Little Red Dots emerge
    panel.spawn((
        Text::new("📍 POINTS OF INTEREST (CLICK TO FLY TO DOMAIN):"),
        TextFont {
            font_size: FontSize::Px(9.0),
            ..default()
        },
        TextColor(Color::srgb(0.68, 0.86, 1.0)),
        Node {
            margin: UiRect::top(Val::Px(3.0)),
            ..default()
        },
    ));
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(4.0),
            row_gap: Val::Px(3.0),
            ..default()
        })
        .with_children(|row| {
            for slot in 0u8..6u8 {
                let init_lbl = if slot == 0 {
                    "✨ Full Universe"
                } else {
                    "—"
                };
                row.spawn((
                    HudButton,
                    CosmologyPoiButton(slot),
                    Node {
                        display: if slot == 0 {
                            Display::Flex
                        } else {
                            Display::None
                        },
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(2.5)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.08, 0.12, 0.22, 0.92)),
                    BorderColor::all(Color::srgba(0.45, 0.72, 1.0, 0.55)),
                ))
                .with_children(|b| {
                    b.spawn((
                        CosmologyPoiText(slot),
                        Text::new(init_lbl),
                        TextFont {
                            font_size: FontSize::Px(9.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.92, 0.96, 1.0)),
                        Pickable::IGNORE,
                    ));
                });
            }
        });
}

/// Spawns the floating draggable `COSMOLOGY LAB` drawer inside the HUD root.
pub fn spawn_cosmology_panel(parent: &mut ChildSpawnerCommands) {
    let root_node = Node {
        position_type: PositionType::Absolute,
        left: Val::Px(12.0),
        top: Val::Px(96.0),
        width: Val::Px(368.0),
        display: Display::None,
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(5.0),
        padding: UiRect::all(Val::Px(8.0)),
        border: UiRect::all(Val::Px(1.5)),
        border_radius: BorderRadius::all(Val::Px(5.0)),
        ..default()
    };
    parent
        .spawn((
            CosmologyPanelRoot,
            DraggableWindowRoot::from_node(&root_node),
            bevy::ui::FocusPolicy::Block,
            root_node,
            BackgroundColor(Color::srgba(0.03, 0.05, 0.11, 0.92)),
            BorderColor::all(Color::srgba(0.95, 0.45, 0.35, 0.78)),
            ZIndex(35),
        ))
        .with_children(|panel| {
            panel
                .spawn(draggable_title_bar_bundle())
                .with_children(|bar| {
                    spawn_drag_grip_dots(bar, Color::srgb(1.0, 0.68, 0.45));
                    bar.spawn((
                        Text::new("💥 COSMOLOGY LAB (93 Gly ΛCDM)"),
                        TextFont {
                            font_size: FontSize::Px(10.5),
                            ..default()
                        },
                        TextColor(Color::srgb(1.0, 0.68, 0.45)),
                        Pickable::IGNORE,
                    ));
                    spawn_window_dock_reset_button(bar);
                });

            panel.spawn((
                CosmologyTelemetryText,
                Text::new("EPOCH: SLOW-ROLL INFLATION"),
                TextFont {
                    font_size: FontSize::Px(9.5),
                    ..default()
                },
                TextColor(Color::srgb(0.86, 0.93, 1.0)),
            ));

            super::cosmology_diagnostics::spawn_cosmology_ionization_plot(panel);

            // 7 One-Click Epoch Jump Pills
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(4.0),
                    row_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|row| {
                    let epochs = [
                        (CosmologyEpoch::Inflation, "1. Inflation"),
                        (CosmologyEpoch::QuarkGluonAndBbn, "2. BBN"),
                        (CosmologyEpoch::PhotonBaryonBao, "3. BAO Plasma"),
                        (CosmologyEpoch::RecombinationCmb, "4. CMB Flash"),
                        (CosmologyEpoch::DarkAges, "5. Dark Ages"),
                        (CosmologyEpoch::CosmicDawnPopIII, "6. Pop-III"),
                        (CosmologyEpoch::LittleRedDotEra, "7. Little Red Dots"),
                    ];
                    for (ep, lbl) in epochs {
                        spawn_tiny_action_btn(
                            row,
                            CosmologyEpochJumpButton(ep),
                            lbl,
                            Color::srgba(0.10, 0.14, 0.26, 0.95),
                            Color::srgba(0.45, 0.72, 1.0, 0.55),
                        );
                    }
                });

            spawn_cosmology_controls_section(panel);
        });
}

fn collect_top_cosmology_pois(
    bodies_q: &Query<(Entity, &CelestialBody, &CosmologicalSeedTelemetry)>,
) -> Vec<(Entity, String)> {
    let mut items: Vec<(u8, u32, Entity, String)> = bodies_q
        .iter()
        .map(|(ent, body, tele)| {
            let prio = match tele.seed_channel {
                SmhbSeedChannel::LymanWernerDirectCollapse => 0,
                SmhbSeedChannel::PrimordialBlackHole => 1,
                SmhbSeedChannel::ClusterRunawayMedium => 2,
                SmhbSeedChannel::PopIIILightSeed => 3,
            };
            let icon = match tele.seed_channel {
                SmhbSeedChannel::LymanWernerDirectCollapse => "🔴",
                SmhbSeedChannel::PrimordialBlackHole => "⚫",
                SmhbSeedChannel::ClusterRunawayMedium => "🕳️",
                SmhbSeedChannel::PopIIILightSeed => "🌟",
            };
            let short = body
                .name
                .replace("JWST Little Red Dot", "LRD")
                .replace("Cluster IMBH Seed", "IMBH")
                .replace("Pop-III Light BH Seed", "Light BH")
                .replace("Pop-III Halo", "Pop-III");
            (prio, tele.node_id, ent, format!("{icon} {short}"))
        })
        .collect();
    items.sort_by_key(|(prio, id, _, _)| (*prio, *id));
    items
        .into_iter()
        .take(5)
        .map(|(_, _, e, lbl)| (e, lbl))
        .collect()
}

/// Handles button presses inside the `COSMOLOGY LAB` drawer.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Handles epoch jump pills, live ΛCDM parameter tuning, Cosmic Web highlight, POI focus, and LRD zoom"
)]
pub fn handle_cosmology_panel_interactions_system(
    mut jump_events: MessageWriter<CosmologyJumpEpochEvent>,
    mut zoom_events: MessageWriter<ZoomIntoLittleRedDotEvent>,
    mut config: ResMut<CosmologyConfig>,
    mut state: ResMut<CosmologyState>,
    mut recombination_history: ResMut<RecombinationHistory>,
    mut player_state: ResMut<PlayerInteractionState>,
    mut toast: Option<ResMut<NotificationToast>>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    epoch_btns: Query<(
        &CosmologyEpochJumpButton,
        &ComputedNode,
        &UiGlobalTransform,
        Option<&bevy::picking::hover::Hovered>,
    )>,
    param_btns: Query<(
        &CosmologyParamButton,
        &ComputedNode,
        &UiGlobalTransform,
        Option<&bevy::picking::hover::Hovered>,
    )>,
    poi_btns: Query<(
        &CosmologyPoiButton,
        &Node,
        &ComputedNode,
        &UiGlobalTransform,
        Option<&bevy::picking::hover::Hovered>,
    )>,
    mut camera_q: Query<&mut PanOrbitCamera>,
    lrd_q: Query<(Entity, &CosmologicalSeedTelemetry, &BlackHoleStarState)>,
    poi_bodies_q: Query<(Entity, &CelestialBody, &CosmologicalSeedTelemetry)>,
    poi_spatial_q: Query<(&SimPosition, &Radius, &CelestialBody)>,
) {
    if !state.active || !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    let cursor = windows.single().ok().and_then(Window::cursor_position);
    let is_hit = |comp: &ComputedNode,
                  gtf: &UiGlobalTransform,
                  hovered: Option<&bevy::picking::hover::Hovered>| {
        hovered.is_some_and(bevy::picking::hover::Hovered::get)
            || cursor.is_some_and(|c| logical_rect_contains(c, comp, gtf))
    };

    for (btn, comp, gtf, hovered) in &epoch_btns {
        if is_hit(comp, gtf, hovered) {
            player_state.just_selected_via_ui = true;
            jump_events.write(CosmologyJumpEpochEvent(btn.0));
        }
    }

    let pois = collect_top_cosmology_pois(&poi_bodies_q);
    for (btn, node, comp, gtf, hovered) in &poi_btns {
        if node.display == Display::None || !is_hit(comp, gtf, hovered) {
            continue;
        }
        player_state.just_selected_via_ui = true;
        if btn.0 == 0 {
            player_state.selected_entity = None;
            if let Some(mut cam) = camera_q.iter_mut().next() {
                cam.target_entity = None;
                cam.target_focus = Vec3::ZERO;
                cam.target_radius =
                    ((state.universe_visual_radius as f32) * 1.65).clamp(200.0, 5.0e16);
            }
        } else if let Some(&(ent, _)) = pois.get((btn.0 - 1) as usize) {
            player_state.selected_entity = Some(ent);
            if let Some(mut cam) = camera_q.iter_mut().next() {
                if let Ok((pos, rad, body)) = poi_spatial_q.get(ent) {
                    let frame_r = match body.body_type {
                        BodyType::BlackHole => ((rad.0 as f32) * 14.0).clamp(0.0005, 80.0),
                        BodyType::QuasiStar => ((rad.0 as f32) * 4.5).clamp(40.0, 220.0),
                        _ => ((rad.0 as f32) * 10.0).clamp(0.05, 80.0),
                    };
                    cam.initiate_target_transition_au(ent, pos.0, frame_r);
                } else {
                    cam.target_entity = Some(ent);
                    cam.target_radius = 120.0;
                }
            }
        }
    }

    let mut config_changed = false;
    for (btn, comp, gtf, hovered) in &param_btns {
        if !is_hit(comp, gtf, hovered) {
            continue;
        }
        player_state.just_selected_via_ui = true;
        if apply_cosmology_param_action(
            *btn,
            &mut config,
            &player_state,
            &mut toast,
            &lrd_q,
            &mut zoom_events,
        ) {
            config_changed = true;
        }
    }

    if config_changed && state.active {
        let prev_log = state.log10_cosmic_seconds;
        rebuild_cosmology_field(&mut state, &config);
        state.log10_cosmic_seconds = prev_log;
        sync_friedmann_state_from_clock(&mut state, &config);
        if let Err(error) =
            sync_thermal_history_state(&mut state, &config, &mut recombination_history)
        {
            bevy::log::error!(
                "Failed to update HYREC-2 cosmology history after parameter change: {error}"
            );
        }
    }
}

fn apply_cosmology_param_action(
    btn: CosmologyParamButton,
    config: &mut CosmologyConfig,
    player_state: &PlayerInteractionState,
    toast: &mut Option<ResMut<NotificationToast>>,
    lrd_q: &Query<(Entity, &CosmologicalSeedTelemetry, &BlackHoleStarState)>,
    zoom_events: &mut MessageWriter<ZoomIntoLittleRedDotEvent>,
) -> bool {
    match btn {
        CosmologyParamButton::OmegaM(d) => {
            config.omega_m = (config.omega_m + d).clamp(0.05, 1.65);
            true
        }
        CosmologyParamButton::OmegaLambda(d) => {
            config.omega_lambda = (config.omega_lambda + d).clamp(0.0, 1.80);
            true
        }
        CosmologyParamButton::OmegaB(d) => {
            config.omega_b = (config.omega_b + d).clamp(0.01, config.omega_m.min(0.25));
            true
        }
        CosmologyParamButton::FluctuationAmp(d) => {
            config.fluctuation_amp_mult = (config.fluctuation_amp_mult + d).clamp(0.2, 5.0);
            true
        }
        CosmologyParamButton::SpectralTilt(d) => {
            config.spectral_index_ns = (config.spectral_index_ns + d).clamp(0.85, 1.15);
            true
        }
        CosmologyParamButton::LymanWerner(d) => {
            config.lyman_werner_efficiency = (config.lyman_werner_efficiency + d).clamp(0.0, 3.0);
            true
        }
        CosmologyParamButton::NeutrinoMass(d) => {
            config.sum_neutrino_mass_ev = (config.sum_neutrino_mass_ev + d).clamp(0.0, 1.0);
            true
        }
        CosmologyParamButton::ReionizationMidpoint(d) => {
            config.reionization_midpoint_redshift =
                (config.reionization_midpoint_redshift + d).clamp(4.0, 15.0);
            true
        }
        CosmologyParamButton::ReionizationWidth(d) => {
            config.reionization_width_redshift =
                (config.reionization_width_redshift + d).clamp(0.1, 2.5);
            true
        }
        CosmologyParamButton::ResetPlanck => {
            let keep_web = config.highlight_cosmic_web;
            *config = CosmologyConfig::planck_2018();
            config.highlight_cosmic_web = keep_web;
            true
        }
        CosmologyParamButton::ToggleCosmicWeb => {
            config.highlight_cosmic_web = !config.highlight_cosmic_web;
            if let Some(t) = toast.as_deref_mut() {
                t.message = if config.highlight_cosmic_web {
                    "🕸️ Cosmic Web Filament Highlight: ON".to_string()
                } else {
                    "🕸️ Cosmic Web Filament Highlight: OFF".to_string()
                };
                t.timer = 2.5;
            }
            false
        }
        CosmologyParamButton::ZoomLittleRedDot => {
            let target_lrd = player_state
                .selected_entity
                .and_then(|e| lrd_q.get(e).ok())
                .filter(|(_, tele, _)| tele.is_little_red_dot)
                .or_else(|| {
                    lrd_q
                        .iter()
                        .filter(|(_, tele, _)| tele.is_little_red_dot)
                        .max_by(|a, b| {
                            a.2.black_hole_mass_solar
                                .total_cmp(&b.2.black_hole_mass_solar)
                        })
                });
            if let Some((_, tele, bhs)) = target_lrd {
                zoom_events.write(ZoomIntoLittleRedDotEvent {
                    bh_mass_solar: bhs.black_hole_mass_solar,
                    cocoon_mass_solar: bhs.cocoon_mass_solar,
                    birth_redshift: tele.birth_redshift,
                    host_halo_mass_solar: tele.host_halo_mass_solar,
                });
            } else if let Some(t) = toast.as_deref_mut() {
                t.message = "⏳ Advance to z < 12 (or click '7. Little Red Dots') to form a Little Red Dot first!".to_string();
                t.timer = 4.0;
            }
            false
        }
    }
}

/// Syncs `COSMOLOGY LAB` visibility, live telemetry text, Cosmic Web toggle, POIs, and readouts.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Disjoint queries for Cosmology Lab root, telemetry, parameter readouts, web toggle, and POI slots"
)]
pub fn update_cosmology_panel_ui(
    scenario_state: Option<Res<ActiveScenarioState>>,
    config: Res<CosmologyConfig>,
    state: Res<CosmologyState>,
    mut root_q: Query<&mut Node, (With<CosmologyPanelRoot>, Without<CosmologyPoiButton>)>,
    mut poi_btn_q: Query<(&CosmologyPoiButton, &mut Node), Without<CosmologyPanelRoot>>,
    mut tele_q: Query<
        &mut Text,
        (
            With<CosmologyTelemetryText>,
            Without<CosmologyParamReadout>,
            Without<CosmologyWebToggleText>,
            Without<CosmologyPoiText>,
        ),
    >,
    mut param_q: Query<
        (&CosmologyParamReadout, &mut Text),
        (
            Without<CosmologyTelemetryText>,
            Without<CosmologyWebToggleText>,
            Without<CosmologyPoiText>,
        ),
    >,
    mut web_txt_q: Query<
        &mut Text,
        (
            With<CosmologyWebToggleText>,
            Without<CosmologyTelemetryText>,
            Without<CosmologyParamReadout>,
            Without<CosmologyPoiText>,
        ),
    >,
    mut poi_txt_q: Query<
        (&CosmologyPoiText, &mut Text),
        (
            Without<CosmologyTelemetryText>,
            Without<CosmologyParamReadout>,
            Without<CosmologyWebToggleText>,
        ),
    >,
    poi_bodies_q: Query<(Entity, &CelestialBody, &CosmologicalSeedTelemetry)>,
) {
    let show = scenario_state
        .as_deref()
        .is_some_and(|s| s.current_preset == ScenarioPreset::BigBangCosmology);
    let target_disp = if show { Display::Flex } else { Display::None };
    for mut node in &mut root_q {
        if node.display != target_disp {
            node.display = target_disp;
        }
    }
    if !show {
        return;
    }

    let next_tele = format_cosmology_telemetry(&state, &config);
    for mut t in &mut tele_q {
        if t.0 != next_tele {
            t.0.clone_from(&next_tele);
        }
    }

    let web_lbl = if config.highlight_cosmic_web {
        "🕸️ Web: ON"
    } else {
        "🕸️ Web: OFF"
    };
    for mut t in &mut web_txt_q {
        if t.0 != web_lbl {
            t.0 = web_lbl.to_string();
        }
    }

    let labels = [
        format!("Matter Ω_cb: {:.3}", config.omega_m),
        format!("Dark Energy Ω_Λ: {:.3}", config.omega_lambda),
        format!("Baryons Ω_b: {:.3}", config.omega_b),
        format!("Fluctuation Amp: {:.2}×", config.fluctuation_amp_mult),
        format!("Spectral Tilt n_s: {:.3}", config.spectral_index_ns),
        format!("Lyman-Werner DCBH: {:.2}×", config.lyman_werner_efficiency),
        format!("Neutrino Mass Σmν: {:.2} eV", config.sum_neutrino_mass_ev),
        format!(
            "H Reionization z_re: {:.1}",
            config.reionization_midpoint_redshift
        ),
        format!(
            "H Reionization Δz: {:.1}",
            config.reionization_width_redshift
        ),
    ];
    for (readout, mut t) in &mut param_q {
        if let Some(expected) = labels.get(readout.0 as usize)
            && t.0 != *expected
        {
            t.0.clone_from(expected);
        }
    }

    let pois = collect_top_cosmology_pois(&poi_bodies_q);
    for (btn, mut node) in &mut poi_btn_q {
        let vis = if btn.0 == 0 || pois.get((btn.0 - 1) as usize).is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != vis {
            node.display = vis;
        }
    }
    for (txt, mut t) in &mut poi_txt_q {
        let next = if txt.0 == 0 {
            "✨ Full Universe".to_string()
        } else if let Some((_, lbl)) = pois.get((txt.0 - 1) as usize) {
            lbl.clone()
        } else {
            "—".to_string()
        };
        if t.0 != next {
            t.0 = next;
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
