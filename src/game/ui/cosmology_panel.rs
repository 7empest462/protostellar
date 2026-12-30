//! Interactive `COSMOLOGY LAB` Floating Drawer for `ScenarioPreset::BigBangCosmology`.
//!
//! Displays live $\Lambda\text{CDM}$ epoch telemetry (proper time $10^{-36}\text{ s} \to \text{Gyr}$,
//! redshift $z$, $T_{\text{CMB}}$, HYREC-2 $x_e$, prescribed reionization assumptions, BBN abundances,
//! and 3-pathway SMBH seed census), provides 7 one-click epoch jump pills, live cosmological
//! parameter controls, and a one-click **"🔭 Zoom Into Little Red Dot"** system handoff.

use bevy::ecs::system::SystemParam;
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
    CosmologyState, ProtogalacticOrbitStar, RecombinationHistory, SmhbSeedChannel,
    ZoomIntoLittleRedDotEvent, rebuild_cosmology_field, sync_friedmann_state_from_clock,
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
    ToggleCmbMap,
    ZoomLittleRedDot,
}

#[derive(Component, Clone, Copy)]
pub struct CosmologyParamReadout(pub u8);

#[derive(Component, Clone, Copy)]
pub struct CosmologyWebToggleText;

#[derive(Component, Clone, Copy)]
pub struct CosmologyCmbToggleText;

#[derive(Component, Clone, Copy)]
pub struct CosmologyPoiButton(pub u8);

#[derive(Component, Clone, Copy)]
pub struct CosmologyPoiText(pub u8);

pub use super::cosmology_diagnostics::{append_cosmological_seed_telemetry, format_cosmic_time};

fn despawn_cosmology_field_entities(
    commands: &mut Commands,
    entities: impl IntoIterator<Item = Entity>,
) {
    for entity in entities {
        if let Ok(mut entity_commands) = commands.get_entity(entity) {
            entity_commands.try_despawn();
        }
    }
}

#[derive(SystemParam)]
pub struct CosmologyPanelEntityAccess<'w, 's> {
    commands: Commands<'w, 's>,
    existing_cosmology_entities: Query<
        'w,
        's,
        Entity,
        Or<(
            With<CosmologicalSeedTelemetry>,
            With<ProtogalacticOrbitStar>,
        )>,
    >,
    poi_bodies: Query<
        'w,
        's,
        (
            Entity,
            &'static CelestialBody,
            &'static CosmologicalSeedTelemetry,
        ),
    >,
}

pub use super::cosmology_diagnostics::format_cosmology_telemetry;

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
            row.spawn((
                HudButton,
                CosmologyParamButton::ToggleCmbMap,
                Node {
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.24, 0.14, 0.05, 0.95)),
                BorderColor::all(Color::srgba(1.0, 0.68, 0.28, 0.80)),
            ))
            .with_children(|b| {
                b.spawn((
                    CosmologyCmbToggleText,
                    Text::new("🌡️ CMB: OFF"),
                    TextFont {
                        font_size: FontSize::Px(9.5),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.92, 0.78)),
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
    poi_spatial_q: Query<(&SimPosition, &Radius, &CelestialBody)>,
    mut entity_access: CosmologyPanelEntityAccess<'_, '_>,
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

    let pois = collect_top_cosmology_pois(&entity_access.poi_bodies);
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
        despawn_cosmology_field_entities(
            &mut entity_access.commands,
            entity_access.existing_cosmology_entities.iter(),
        );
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
            let keep_cmb = config.show_cmb_anisotropy_map;
            *config = CosmologyConfig::planck_2018();
            config.highlight_cosmic_web = keep_web;
            config.show_cmb_anisotropy_map = keep_cmb;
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
        CosmologyParamButton::ToggleCmbMap => {
            config.show_cmb_anisotropy_map = !config.show_cmb_anisotropy_map;
            if let Some(t) = toast.as_deref_mut() {
                t.message = if config.show_cmb_anisotropy_map {
                    "🌡️ Full-Sky Planck CMB ΔT/T Horizon Map: ON".to_string()
                } else {
                    "🌡️ Full-Sky Planck CMB ΔT/T Horizon Map: OFF".to_string()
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

fn format_cosmology_param_labels(config: &CosmologyConfig) -> [String; 9] {
    [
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
    ]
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
            Without<CosmologyCmbToggleText>,
            Without<CosmologyPoiText>,
        ),
    >,
    mut param_q: Query<
        (&CosmologyParamReadout, &mut Text),
        (
            Without<CosmologyTelemetryText>,
            Without<CosmologyWebToggleText>,
            Without<CosmologyCmbToggleText>,
            Without<CosmologyPoiText>,
        ),
    >,
    mut web_txt_q: Query<
        &mut Text,
        (
            With<CosmologyWebToggleText>,
            Without<CosmologyCmbToggleText>,
            Without<CosmologyTelemetryText>,
            Without<CosmologyParamReadout>,
            Without<CosmologyPoiText>,
        ),
    >,
    mut cmb_txt_q: Query<
        &mut Text,
        (
            With<CosmologyCmbToggleText>,
            Without<CosmologyWebToggleText>,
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
            Without<CosmologyCmbToggleText>,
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
    let cmb_lbl = if config.show_cmb_anisotropy_map {
        "🌡️ CMB: ON"
    } else {
        "🌡️ CMB: OFF"
    };
    for mut t in &mut cmb_txt_q {
        if t.0 != cmb_lbl {
            t.0 = cmb_lbl.to_string();
        }
    }

    let labels = format_cosmology_param_labels(&config);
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

pub use super::cosmology_diagnostics::append_special_scenario_hud_telemetry;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation::components::BodyType;

    fn clear_cosmology_field_test_entities(
        mut commands: Commands,
        entities: Query<
            Entity,
            Or<(
                With<CosmologicalSeedTelemetry>,
                With<ProtogalacticOrbitStar>,
            )>,
        >,
    ) {
        despawn_cosmology_field_entities(&mut commands, entities.iter());
    }

    #[test]
    fn cosmology_field_rebuild_cleanup_removes_seed_and_orbit_star_entities_only() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_systems(Update, clear_cosmology_field_test_entities);
        let seed = app
            .world_mut()
            .spawn(CosmologicalSeedTelemetry {
                node_id: 0,
                seed_channel: SmhbSeedChannel::PopIIILightSeed,
                birth_redshift: 20.0,
                host_halo_mass_solar: 1.0e8,
                lyman_werner_j21: 0.0,
                hydrogen_column_density_cm2: 1.0e22,
                is_little_red_dot: false,
            })
            .id();
        let orbit_star = app
            .world_mut()
            .spawn(ProtogalacticOrbitStar {
                host_node_id: 0,
                semi_major_radius: 100.0,
                inclination_rad: 0.0,
                asc_node_rad: 0.0,
                phase_rad: 0.0,
                angular_speed_rad_per_sec: 0.1,
            })
            .id();
        let unrelated = app
            .world_mut()
            .spawn(CelestialBody {
                name: "Unrelated body".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            })
            .id();

        app.update();

        assert!(app.world().get_entity(seed).is_err());
        assert!(app.world().get_entity(orbit_star).is_err());
        assert!(app.world().get_entity(unrelated).is_ok());
    }
}
