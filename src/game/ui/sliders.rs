//! Smooth Live Property Sliders Drawer (Phase 5).
//!
//! Provides native click-and-drag Bevy UI sliders for continuous real-time editing of the
//! selected body's mass (auto-updating stellar luminosity/temperature), radius, axial tilt,
//! rotation period, surface albedo, semi-major axis, and orbital eccentricity.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::game::ui::sci_fi_widgets::spawn_sci_fi_slider_row;
use crate::game::ui::types::{UiButtonAction, create_compact_button};
use crate::game::ui::window_frame::{
    DraggableWindowRoot, draggable_title_bar_bundle, spawn_drag_grip_dots,
    spawn_window_dock_reset_button,
};
use crate::simulation::components::{
    CelestialBody, CentralStar, Luminosity, Mass, PlanetaryClimate, Radius, SimPosition,
    SimVelocity, SpinState, Temperature,
};
use crate::simulation::physics::reshape_body_orbit_state;
use crate::simulation::resources::PlayerInteractionState;
use crate::utils::constants::{AU_TO_KM, EARTH_MASS_SOLAR, SOLAR_RADIUS_AU};
use crate::utils::math::state_vectors_to_orbital_elements;

/// Continuous physical properties editable via live drag-sliders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditableBodyProperty {
    MassEarthLog,
    RadiusKmLog,
    ObliquityDeg,
    RotationHoursLog,
    Albedo,
    SemiMajorAxisAuLog,
    Eccentricity,
}

impl EditableBodyProperty {
    pub const ALL: [Self; 7] = [
        Self::MassEarthLog,
        Self::RadiusKmLog,
        Self::ObliquityDeg,
        Self::RotationHoursLog,
        Self::Albedo,
        Self::SemiMajorAxisAuLog,
        Self::Eccentricity,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::MassEarthLog => "Mass",
            Self::RadiusKmLog => "Radius",
            Self::ObliquityDeg => "Axial Tilt",
            Self::RotationHoursLog => "Rotation Day",
            Self::Albedo => "Surface Albedo",
            Self::SemiMajorAxisAuLog => "Orbit a (AU)",
            Self::Eccentricity => "Orbit Eccentricity",
        }
    }

    #[must_use]
    pub const fn range_and_log(self, is_star: bool) -> (f64, f64, bool) {
        match self {
            Self::MassEarthLog => {
                if is_star {
                    (0.08 / EARTH_MASS_SOLAR, 40.0 / EARTH_MASS_SOLAR, true)
                } else {
                    (0.005, 5_000.0, true)
                }
            }
            Self::RadiusKmLog => {
                if is_star {
                    (50_000.0, 20_000_000.0, true)
                } else {
                    (250.0, 150_000.0, true)
                }
            }
            Self::ObliquityDeg => (0.0, 180.0, false),
            Self::RotationHoursLog => (1.0, 2_400.0, true),
            Self::Albedo => (0.02, 0.95, false),
            Self::SemiMajorAxisAuLog => (0.05, 50.0, true),
            Self::Eccentricity => (0.0, 0.90, false),
        }
    }
}

/// Maps normalized slider position `t` in `[0.0, 1.0]` to physical value `[min, max]`.
#[must_use]
pub fn slider_norm_to_value(t: f32, min: f64, max: f64, logarithmic: bool) -> f64 {
    let k = f64::from(t.clamp(0.0, 1.0));
    if logarithmic && min > 0.0 && max > min {
        (min.ln() + k * (max.ln() - min.ln())).exp()
    } else {
        min + k * (max - min)
    }
}

/// Maps physical value `[min, max]` to normalized slider position `t` in `[0.0, 1.0]`.
#[must_use]
pub fn value_to_slider_norm(val: f64, min: f64, max: f64, logarithmic: bool) -> f32 {
    if !val.is_finite() || max <= min {
        return 0.0;
    }
    let clamped = val.clamp(min, max);
    if logarithmic && min > 0.0 {
        ((clamped.ln() - min.ln()) / (max.ln() - min.ln())).clamp(0.0, 1.0) as f32
    } else {
        ((clamped - min) / (max - min)).clamp(0.0, 1.0) as f32
    }
}

/// Updates a star's luminosity, effective temperature, and radius when its mass is dragged live.
pub fn sync_star_properties_from_mass(
    mass_solar: f64,
    radius: &mut Radius,
    temp: &mut Temperature,
    opt_lum: Option<&mut Luminosity>,
) {
    let m = mass_solar.clamp(0.08, 100.0);
    if let Some(lum) = opt_lum {
        lum.0 = m.powf(3.5).clamp(0.0005, 1.0e6);
    }
    temp.0 = (5778.0 * m.powf(0.505)).clamp(2500.0, 45_000.0);
    radius.0 = (SOLAR_RADIUS_AU * m.powf(0.8)).clamp(0.0005, 0.50);
}

/// Open/closed state of the floating Live Property Sliders drawer.
#[derive(Resource, Debug, Clone, Default)]
pub struct LiveSlidersPanelState {
    pub is_open: bool,
    pub active_drag: Option<EditableBodyProperty>,
}

#[derive(Component)]
pub struct LiveSlidersPanelRoot;

#[derive(Component)]
pub struct LiveSlidersHeaderText;

#[derive(Component, Clone, Copy)]
pub struct LiveSliderTrack(pub EditableBodyProperty);

#[derive(Component, Clone, Copy)]
pub struct LiveSliderFill(pub EditableBodyProperty);

#[derive(Component, Clone, Copy)]
pub struct LiveSliderThumb(pub EditableBodyProperty);

#[derive(Component, Clone, Copy)]
pub struct LiveSliderValueText(pub EditableBodyProperty);

/// Spawns the hidden Live Property Sliders drawer with interactive drag-tracks.
pub fn spawn_live_sliders_panel(parent: &mut ChildSpawnerCommands) {
    let root_node = Node {
        position_type: PositionType::Absolute,
        top: Val::Px(74.0),
        left: Val::Percent(50.0),
        margin: UiRect::left(Val::Px(-215.0)),
        width: Val::Px(430.0),
        flex_direction: FlexDirection::Column,
        padding: UiRect::all(Val::Px(10.0)),
        border: UiRect::all(Val::Px(1.5)),
        border_radius: BorderRadius::all(Val::Px(6.0)),
        display: Display::None,
        row_gap: Val::Px(6.0),
        ..default()
    };
    parent
        .spawn((
            LiveSlidersPanelRoot,
            DraggableWindowRoot::from_node(&root_node),
            bevy::ui::FocusPolicy::Block,
            bevy::picking::hover::Hovered::default(),
            root_node,
            BackgroundColor(Color::srgba(0.02, 0.05, 0.10, 0.95)),
            BorderColor::all(Color::srgba(0.40, 0.85, 1.0, 0.82)),
            ZIndex(67),
            Name::new("LiveSlidersPanel"),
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
                            Text::new("🎛️ LIVE PROPERTY SLIDERS"),
                            TextFont {
                                font_size: FontSize::Px(11.5),
                                ..default()
                            },
                            TextColor(Color::srgb(0.55, 0.92, 1.0)),
                            LiveSlidersHeaderText,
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
                            UiButtonAction::ToggleLiveSlidersPanel,
                            "✕",
                            Color::srgba(0.22, 0.08, 0.12, 0.90),
                            Color::srgb(1.0, 0.50, 0.58),
                        );
                    });
                });

            for prop in EditableBodyProperty::ALL {
                spawn_sci_fi_slider_row(
                    panel,
                    prop.label(),
                    LiveSliderTrack(prop),
                    LiveSliderFill(prop),
                    LiveSliderThumb(prop),
                    LiveSliderValueText(prop),
                );
            }
        });
}

type SliderBodyQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static CelestialBody,
        &'static mut Mass,
        &'static mut Radius,
        &'static mut Temperature,
        &'static mut SimPosition,
        &'static mut SimVelocity,
        Option<&'static mut Luminosity>,
        Option<&'static mut SpinState>,
        Option<&'static mut PlanetaryClimate>,
    ),
>;

/// Converts physical-pixel UI track geometry into logical pixels and computes normalized `[0, 1]`
/// horizontal slider position for `cursor_x` (in logical window coordinates).
#[must_use]
pub fn compute_slider_track_t(
    cursor_x: f32,
    center_physical: Vec2,
    size_physical: Vec2,
    inverse_scale_factor: f32,
) -> Option<f32> {
    let width = size_physical.x * inverse_scale_factor;
    if width <= 1.0 {
        return None;
    }
    let left = center_physical.x * inverse_scale_factor - width * 0.5;
    Some(((cursor_x - left) / width).clamp(0.0, 1.0))
}

fn cursor_hits_slider_track(
    cursor: Vec2,
    computed: &ComputedNode,
    gtf: &UiGlobalTransform,
) -> bool {
    let inv = computed.inverse_scale_factor();
    let half = computed.size() * inv * 0.5;
    let center = gtf.translation * inv;
    let pad_x = 10.0;
    let pad_y = 6.0;
    cursor.x >= center.x - half.x - pad_x
        && cursor.x <= center.x + half.x + pad_x
        && cursor.y >= center.y - half.y - pad_y
        && cursor.y <= center.y + half.y + pad_y
}

/// Handles continuous click-and-drag pointer input on any [`LiveSliderTrack`].
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Maps pointer drag coordinates on slider tracks directly onto selected body physics components"
)]
pub fn handle_live_slider_drag_system(
    mut panel: ResMut<LiveSlidersPanelState>,
    mut undo_history: Option<ResMut<crate::simulation::undo_history::SandboxUndoHistory>>,
    mouse: Res<ButtonInput<MouseButton>>,
    player_state: Res<PlayerInteractionState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    tracks: Query<(&LiveSliderTrack, &ComputedNode, &UiGlobalTransform)>,
    mut star_and_bodies: ParamSet<(
        Query<(&SimPosition, &SimVelocity, &Mass), With<CentralStar>>,
        SliderBodyQuery<'_, '_>,
    )>,
) {
    if !panel.is_open || !mouse.pressed(MouseButton::Left) {
        panel.active_drag = None;
        return;
    }
    let Some(target_ent) = player_state.selected_entity else {
        panel.active_drag = None;
        return;
    };
    let Ok(window) = windows.single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };

    if mouse.just_pressed(MouseButton::Left) || panel.active_drag.is_none() {
        let was_none = panel.active_drag.is_none();
        panel.active_drag = tracks
            .iter()
            .find(|(_, computed, gtf)| cursor_hits_slider_track(cursor, computed, gtf))
            .map(|(track, _, _)| track.0);
        if was_none
            && let Some(prop) = panel.active_drag
            && let Some(ref mut undo) = undo_history
        {
            undo.request_system_checkpoint(format!("Slider: {}", prop.label()));
            // Defer applying the first drag mutation by 1 frame so
            // capture_sandbox_undo_checkpoint_system captures the pristine pre-drag state.
            return;
        }
    }
    let Some(active_prop) = panel.active_drag else {
        return;
    };
    let Some((_, computed, gtf)) = tracks.iter().find(|(track, _, _)| track.0 == active_prop)
    else {
        return;
    };
    let Some(t) = compute_slider_track_t(
        cursor.x,
        gtf.translation,
        computed.size(),
        computed.inverse_scale_factor(),
    ) else {
        return;
    };

    let star_ref = star_and_bodies
        .p0()
        .iter()
        .next()
        .map(|(p, v, m)| (p.0, v.0, m.0));
    let mut bodies = star_and_bodies.p1();

    if let Ok((body, mut mass, mut rad, mut temp, mut pos, mut vel, opt_lum, opt_spin, opt_clim)) =
        bodies.get_mut(target_ent)
    {
        let is_star = body.body_type.is_star_or_remnant();
        let (min_v, max_v, is_log) = active_prop.range_and_log(is_star);
        let val = slider_norm_to_value(t, min_v, max_v, is_log);

        match active_prop {
            EditableBodyProperty::MassEarthLog => {
                mass.0 = val * EARTH_MASS_SOLAR;
                if is_star {
                    sync_star_properties_from_mass(
                        mass.0,
                        &mut rad,
                        &mut temp,
                        opt_lum.map(Mut::into_inner),
                    );
                }
            }
            EditableBodyProperty::RadiusKmLog => {
                rad.0 = (val / AU_TO_KM).max(1e-7);
            }
            EditableBodyProperty::ObliquityDeg => {
                if let Some(mut s) = opt_spin {
                    s.axial_tilt_degrees = val;
                }
            }
            EditableBodyProperty::RotationHoursLog => {
                if let Some(mut s) = opt_spin {
                    s.rotation_period_hours = val;
                }
            }
            EditableBodyProperty::Albedo => {
                if let Some(mut c) = opt_clim {
                    c.albedo = val as f32;
                }
            }
            EditableBodyProperty::SemiMajorAxisAuLog | EditableBodyProperty::Eccentricity => {
                if !is_star
                    && let Some((sp, sv, sm)) = star_ref
                    && let Some(elems) =
                        state_vectors_to_orbital_elements(pos.0 - sp, vel.0 - sv, sm, 0.0)
                {
                    let (scale_a, delta_e) =
                        if active_prop == EditableBodyProperty::SemiMajorAxisAuLog {
                            (val / elems.semi_major_axis.max(0.02), 0.0)
                        } else {
                            (1.0, val - elems.eccentricity)
                        };
                    if let Some((np, nv)) =
                        reshape_body_orbit_state(pos.0 - sp, vel.0 - sv, sm, scale_a, delta_e, 0.0)
                    {
                        pos.0 = sp + np;
                        vel.0 = sv + nv;
                    }
                }
            }
        }
    }
}

/// Synchronizes drawer visibility, fill bar widths, and live numeric value readouts.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Syncs slider tracks, fill widths, and numeric value text against the selected body"
)]
pub fn update_live_sliders_panel_ui(
    panel: Res<LiveSlidersPanelState>,
    player_state: Res<PlayerInteractionState>,
    mut root_q: Query<
        &mut Node,
        (
            With<LiveSlidersPanelRoot>,
            Without<LiveSliderFill>,
            Without<LiveSliderThumb>,
        ),
    >,
    mut hdr_q: Query<&mut Text, (With<LiveSlidersHeaderText>, Without<LiveSliderValueText>)>,
    mut fill_q: Query<
        (&mut Node, &LiveSliderFill),
        (Without<LiveSlidersPanelRoot>, Without<LiveSliderThumb>),
    >,
    mut thumb_q: Query<
        (
            &mut Node,
            &mut BackgroundColor,
            &mut BorderColor,
            &LiveSliderThumb,
        ),
        (Without<LiveSlidersPanelRoot>, Without<LiveSliderFill>),
    >,
    mut val_q: Query<(&mut Text, &LiveSliderValueText), Without<LiveSlidersHeaderText>>,
    stars: Query<(&SimPosition, &SimVelocity, &Mass), With<CentralStar>>,
    bodies: Query<(
        &CelestialBody,
        &Mass,
        &Radius,
        &SimPosition,
        &SimVelocity,
        Option<&SpinState>,
        Option<&PlanetaryClimate>,
    )>,
) {
    let target = if panel.is_open {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in root_q.iter_mut() {
        if node.display != target {
            node.display = target;
        }
    }
    if !panel.is_open {
        return;
    }
    let Some(ent) = player_state.selected_entity else {
        return;
    };
    let Ok((body, mass, rad, pos, vel, opt_spin, opt_clim)) = bodies.get(ent) else {
        return;
    };
    let is_star = body.body_type.is_star_or_remnant();
    let star_ref = stars.iter().next().map(|(p, v, m)| (p.0, v.0, m.0));
    let elems = star_ref.and_then(|(sp, sv, sm)| {
        if is_star {
            None
        } else {
            state_vectors_to_orbital_elements(pos.0 - sp, vel.0 - sv, sm, 0.0)
        }
    });

    let title = format!("🎛️ LIVE SLIDERS — {}", body.name);
    for mut t in hdr_q.iter_mut() {
        if t.0 != title {
            t.0.clone_from(&title);
        }
    }

    let read_prop_value = |prop: EditableBodyProperty| -> f64 {
        match prop {
            EditableBodyProperty::MassEarthLog => mass.0 / EARTH_MASS_SOLAR,
            EditableBodyProperty::RadiusKmLog => rad.0 * AU_TO_KM,
            EditableBodyProperty::ObliquityDeg => opt_spin.map_or(0.0, |s| s.axial_tilt_degrees),
            EditableBodyProperty::RotationHoursLog => {
                opt_spin.map_or(24.0, |s| s.rotation_period_hours)
            }
            EditableBodyProperty::Albedo => opt_clim.map_or(0.30, |c| f64::from(c.albedo)),
            EditableBodyProperty::SemiMajorAxisAuLog => {
                elems.as_ref().map_or(1.0, |e| e.semi_major_axis)
            }
            EditableBodyProperty::Eccentricity => elems.as_ref().map_or(0.0, |el| el.eccentricity),
        }
    };
    let format_prop = |prop: EditableBodyProperty| -> String {
        let v = read_prop_value(prop);
        match prop {
            EditableBodyProperty::MassEarthLog if is_star => format!("{:.3} M☉", mass.0),
            EditableBodyProperty::MassEarthLog => format!("{v:.2} M⊕"),
            EditableBodyProperty::RadiusKmLog => format!("{v:.0} km"),
            EditableBodyProperty::ObliquityDeg => format!("{v:.1}°"),
            EditableBodyProperty::RotationHoursLog => format!("{v:.1} h"),
            EditableBodyProperty::Albedo => format!("{v:.2}"),
            EditableBodyProperty::SemiMajorAxisAuLog => format!("{v:.2} AU"),
            EditableBodyProperty::Eccentricity => format!("{v:.3}"),
        }
    };

    for (mut node, fill) in fill_q.iter_mut() {
        let val = read_prop_value(fill.0);
        let (min_v, max_v, is_log) = fill.0.range_and_log(is_star);
        let next_w = Val::Percent(value_to_slider_norm(val, min_v, max_v, is_log) * 100.0);
        if node.width != next_w {
            node.width = next_w;
        }
    }
    for (mut node, mut bg, mut border, thumb) in thumb_q.iter_mut() {
        let val = read_prop_value(thumb.0);
        let (min_v, max_v, is_log) = thumb.0.range_and_log(is_star);
        let next_left = Val::Percent(value_to_slider_norm(val, min_v, max_v, is_log) * 100.0);
        if node.left != next_left {
            node.left = next_left;
        }
        let dragging = panel.active_drag == Some(thumb.0);
        let next_bg = BackgroundColor(if dragging {
            Color::srgb(1.0, 0.94, 0.62)
        } else {
            Color::srgb(0.88, 0.97, 1.0)
        });
        bg.set_if_neq(next_bg);
        let next_border = BorderColor::all(if dragging {
            Color::srgb(1.0, 0.78, 0.25)
        } else {
            Color::srgb(0.20, 0.78, 1.0)
        });
        border.set_if_neq(next_border);
    }
    for (mut txt, vt) in val_q.iter_mut() {
        let label = format_prop(vt.0);
        if txt.0 != label {
            txt.0 = label;
        }
    }
}
