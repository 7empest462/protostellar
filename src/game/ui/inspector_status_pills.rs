//! Plain-English Inspector Status Pills (Intuitive UX #3).
//!
//! Pins 1–3 concise, color-coded status pills at the top of the Target Inspector
//! summarizing the selected world's live astrophysical story at a glance (e.g.,
//! `🌊 Liquid Ocean`, `🌱 Thriving Biosphere`, `🌋 Tidal Volcanism`, `💨 Losing Atmosphere`,
//! `🔥 Magma Ocean`, `🕳️ Event Horizon`). Uses 3 pre-spawned slots for zero ECS churn.

use bevy::prelude::*;

use crate::simulation::atmosphere_escape::AtmosphericEscapeState;
use crate::simulation::biology::CivilizationState;
use crate::simulation::components::{
    BiosphereState, BodyType, CelestialBody, PlanetaryClimate, PlanetaryRingSystem, Temperature,
    VolatileInventory,
};
use crate::simulation::resources::PlayerInteractionState;
use crate::simulation::terraforming::SurfaceLaserState;
use crate::simulation::tides::TidalState;

use super::types::HudVisibilityState;
use super::update::{set_display_if_changed, set_text_if_changed};

/// Number of pre-spawned status pill slots pinned at the top of the Inspector.
pub const MAX_INSPECTOR_STATUS_PILLS: usize = 3;

/// Visual descriptor for a single plain-English Inspector status pill.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StatusPillSpec {
    pub label: &'static str,
    pub bg: Color,
    pub border: Color,
    pub text: Color,
}

/// Compact snapshot of a world's physical/biological state for computing status pills.
#[derive(Debug, Clone, Copy)]
pub struct WorldStatusPillInput {
    pub body_type: BodyType,
    pub temp_k: f32,
    pub ocean_frac: f32,
    pub ice_frac: f32,
    pub pressure_bar: f32,
    pub biomass_frac: f32,
    pub kardashev_level: f32,
    pub is_domed_colony: bool,
    pub is_tidally_locked: bool,
    pub tidal_flux_w_m2: f64,
    pub atmo_loss_m_earth_per_myr: f64,
    pub has_rings: bool,
    pub laser_heating: bool,
    pub laser_cooling: bool,
}

impl Default for WorldStatusPillInput {
    fn default() -> Self {
        Self {
            body_type: BodyType::TerrestrialPlanet,
            temp_k: 288.0,
            ocean_frac: 0.0,
            ice_frac: 0.0,
            pressure_bar: 0.0,
            biomass_frac: 0.0,
            kardashev_level: 0.0,
            is_domed_colony: false,
            is_tidally_locked: false,
            tidal_flux_w_m2: 0.0,
            atmo_loss_m_earth_per_myr: 0.0,
            has_rings: false,
            laser_heating: false,
            laser_cooling: false,
        }
    }
}

fn star_status_pill(body_type: BodyType) -> StatusPillSpec {
    match body_type {
        BodyType::BlackHole => StatusPillSpec {
            label: "🕳️ Event Horizon",
            bg: Color::srgba(0.20, 0.06, 0.28, 0.92),
            border: Color::srgb(0.86, 0.45, 1.0),
            text: Color::srgb(0.95, 0.82, 1.0),
        },
        BodyType::QuasiStar => StatusPillSpec {
            label: "🌑 Quasi-Star (BH Seed)",
            bg: Color::srgba(0.24, 0.08, 0.22, 0.92),
            border: Color::srgb(0.95, 0.48, 0.92),
            text: Color::srgb(1.0, 0.86, 0.98),
        },
        BodyType::QuarkStar => StatusPillSpec {
            label: "💎 Strange Quark Star",
            bg: Color::srgba(0.10, 0.14, 0.30, 0.92),
            border: Color::srgb(0.58, 0.72, 1.0),
            text: Color::srgb(0.86, 0.92, 1.0),
        },
        BodyType::Pulsar | BodyType::Magnetar | BodyType::NeutronStar => StatusPillSpec {
            label: "⚡ Relativistic Remnant",
            bg: Color::srgba(0.06, 0.16, 0.28, 0.92),
            border: Color::srgb(0.42, 0.92, 1.0),
            text: Color::srgb(0.82, 0.96, 1.0),
        },
        BodyType::WhiteDwarf => StatusPillSpec {
            label: "⚪ White Dwarf",
            bg: Color::srgba(0.14, 0.18, 0.24, 0.92),
            border: Color::srgb(0.80, 0.90, 1.0),
            text: Color::srgb(0.92, 0.96, 1.0),
        },
        BodyType::BlackDwarf => StatusPillSpec {
            label: "🪨 Black Dwarf",
            bg: Color::srgba(0.08, 0.09, 0.12, 0.92),
            border: Color::srgb(0.46, 0.52, 0.62),
            text: Color::srgb(0.76, 0.82, 0.90),
        },
        BodyType::BrownDwarf => StatusPillSpec {
            label: "🟤 Brown Dwarf",
            bg: Color::srgba(0.22, 0.11, 0.08, 0.92),
            border: Color::srgb(0.82, 0.44, 0.30),
            text: Color::srgb(0.96, 0.78, 0.70),
        },
        BodyType::Protostar => StatusPillSpec {
            label: "✨ Accreting Protostar",
            bg: Color::srgba(0.26, 0.15, 0.04, 0.92),
            border: Color::srgb(1.0, 0.78, 0.32),
            text: Color::srgb(1.0, 0.92, 0.72),
        },
        BodyType::RedGiant => StatusPillSpec {
            label: "🔴 Red Giant Phase",
            bg: Color::srgba(0.28, 0.08, 0.06, 0.92),
            border: Color::srgb(1.0, 0.42, 0.30),
            text: Color::srgb(1.0, 0.82, 0.74),
        },
        BodyType::RedSupergiant => StatusPillSpec {
            label: "🔥 Red Supergiant",
            bg: Color::srgba(0.32, 0.07, 0.05, 0.92),
            border: Color::srgb(1.0, 0.36, 0.22),
            text: Color::srgb(1.0, 0.80, 0.70),
        },
        BodyType::BlueSupergiant => StatusPillSpec {
            label: "💠 Blue Supergiant",
            bg: Color::srgba(0.06, 0.16, 0.32, 0.92),
            border: Color::srgb(0.45, 0.78, 1.0),
            text: Color::srgb(0.84, 0.94, 1.0),
        },
        BodyType::WolfRayet => StatusPillSpec {
            label: "🌟 Wolf-Rayet Star",
            bg: Color::srgba(0.10, 0.12, 0.32, 0.92),
            border: Color::srgb(0.62, 0.74, 1.0),
            text: Color::srgb(0.88, 0.92, 1.0),
        },
        _ => StatusPillSpec {
            label: "☀️ Main Sequence Star",
            bg: Color::srgba(0.24, 0.17, 0.05, 0.92),
            border: Color::srgb(1.0, 0.84, 0.38),
            text: Color::srgb(1.0, 0.94, 0.76),
        },
    }
}

/// Computes up to 3 prioritized, plain-English status pills for the selected celestial body.
#[must_use]
pub fn compute_world_status_pills(input: &WorldStatusPillInput) -> Vec<StatusPillSpec> {
    let mut pills = Vec::with_capacity(MAX_INSPECTOR_STATUS_PILLS);
    let mut push = |label: &'static str, bg: Color, border: Color, text: Color| {
        if pills.len() < MAX_INSPECTOR_STATUS_PILLS {
            pills.push(StatusPillSpec {
                label,
                bg,
                border,
                text,
            });
        }
    };

    let is_star = input.body_type.is_star_or_remnant();
    let is_fluid_giant = matches!(input.body_type, BodyType::GasGiant | BodyType::IceGiant);
    let is_rocky = !is_star && !is_fluid_giant;

    // 1. Active player terraforming laser takes top visibility
    if input.laser_heating {
        push(
            "🔥 Laser Heating",
            Color::srgba(0.28, 0.10, 0.04, 0.92),
            Color::srgb(1.0, 0.55, 0.22),
            Color::srgb(1.0, 0.85, 0.65),
        );
    } else if input.laser_cooling {
        push(
            "❄️ Laser Cooling",
            Color::srgba(0.05, 0.18, 0.28, 0.92),
            Color::srgb(0.45, 0.90, 1.0),
            Color::srgb(0.80, 0.96, 1.0),
        );
    }

    // 2. Stars & relativistic remnants
    if is_star {
        if pills.len() < MAX_INSPECTOR_STATUS_PILLS {
            pills.push(star_status_pill(input.body_type));
        }
        return pills;
    }

    // 3. Civilizations & Biospheres
    if input.is_domed_colony {
        push(
            "🏙️ Domed Colony",
            Color::srgba(0.06, 0.16, 0.26, 0.92),
            Color::srgb(0.48, 0.90, 1.0),
            Color::srgb(0.82, 0.96, 1.0),
        );
    } else if input.kardashev_level >= 0.70 {
        push(
            "🏛️ Spacefaring Civ",
            Color::srgba(0.24, 0.18, 0.05, 0.92),
            Color::srgb(1.0, 0.82, 0.32),
            Color::srgb(1.0, 0.93, 0.70),
        );
    }
    if input.biomass_frac > 0.05 {
        push(
            "🌱 Thriving Biosphere",
            Color::srgba(0.05, 0.22, 0.12, 0.92),
            Color::srgb(0.35, 0.95, 0.58),
            Color::srgb(0.76, 1.0, 0.84),
        );
    }

    // 4. Dramatic hazards & geodynamics
    if input.tidal_flux_w_m2 > 0.25 {
        push(
            "🌋 Tidal Volcanism",
            Color::srgba(0.28, 0.10, 0.05, 0.92),
            Color::srgb(1.0, 0.48, 0.24),
            Color::srgb(1.0, 0.82, 0.68),
        );
    }
    if is_rocky && input.temp_k >= 1200.0 {
        push(
            "🔥 Magma Ocean",
            Color::srgba(0.30, 0.08, 0.05, 0.92),
            Color::srgb(1.0, 0.38, 0.20),
            Color::srgb(1.0, 0.80, 0.66),
        );
    } else if is_rocky && input.temp_k >= 420.0 && input.pressure_bar >= 5.0 {
        push(
            "☁️ Runaway Greenhouse",
            Color::srgba(0.26, 0.15, 0.05, 0.92),
            Color::srgb(1.0, 0.72, 0.28),
            Color::srgb(1.0, 0.90, 0.68),
        );
    }
    if input.atmo_loss_m_earth_per_myr > 1e-4 {
        push(
            "💨 Losing Atmosphere",
            Color::srgba(0.22, 0.08, 0.20, 0.92),
            Color::srgb(0.95, 0.48, 0.82),
            Color::srgb(1.0, 0.82, 0.94),
        );
    }

    // 5. Oceans, Ice, Rings & Tidal Lock
    if is_rocky && input.ocean_frac >= 0.10 && (260.0..=375.0).contains(&input.temp_k) {
        push(
            "🌊 Liquid Ocean",
            Color::srgba(0.05, 0.16, 0.28, 0.92),
            Color::srgb(0.38, 0.82, 1.0),
            Color::srgb(0.78, 0.94, 1.0),
        );
    } else if is_rocky
        && (input.ice_frac >= 0.60 || (input.temp_k < 210.0 && input.ocean_frac > 0.05))
    {
        push(
            "❄️ Frozen World",
            Color::srgba(0.06, 0.18, 0.26, 0.92),
            Color::srgb(0.55, 0.92, 1.0),
            Color::srgb(0.84, 0.96, 1.0),
        );
    }
    if input.has_rings {
        push(
            "🪐 Ring System",
            Color::srgba(0.22, 0.16, 0.08, 0.92),
            Color::srgb(0.95, 0.78, 0.45),
            Color::srgb(1.0, 0.92, 0.76),
        );
    }
    if input.is_tidally_locked {
        push(
            "🔒 Tidally Locked",
            Color::srgba(0.08, 0.14, 0.24, 0.92),
            Color::srgb(0.56, 0.78, 1.0),
            Color::srgb(0.84, 0.92, 1.0),
        );
    }

    pills
}

/// Marker for the Inspector status pills container row.
#[derive(Component, Debug, Clone, Copy)]
pub struct InspectorStatusPillsRow;

/// Marker for one of the 3 pre-spawned Inspector status pill badges (`slot: 0..3`).
#[derive(Component, Debug, Clone, Copy)]
pub struct InspectorStatusPillSlot(pub usize);

/// Marker for the text inside one of the 3 pre-spawned Inspector status pill badges.
#[derive(Component, Debug, Clone, Copy)]
pub struct InspectorStatusPillText(pub usize);

/// Spawns the compact 3-slot plain-English status pill row at the top of the Target Inspector.
pub fn spawn_inspector_status_pills_row(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            InspectorStatusPillsRow,
            Node {
                display: Display::None,
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                width: Val::Percent(100.0),
                column_gap: Val::Px(4.0),
                row_gap: Val::Px(3.0),
                margin: UiRect::bottom(Val::Px(4.0)),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|row| {
            for slot in 0..MAX_INSPECTOR_STATUS_PILLS {
                row.spawn((
                    InspectorStatusPillSlot(slot),
                    Node {
                        display: Display::None,
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(10.0)),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.14, 0.24, 0.90)),
                    BorderColor::all(Color::srgb(0.4, 0.8, 1.0)),
                    Pickable::IGNORE,
                ))
                .with_children(|pill| {
                    pill.spawn((
                        InspectorStatusPillText(slot),
                        Text::new(""),
                        TextFont {
                            font_size: FontSize::Px(9.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.90, 0.96, 1.0)),
                        Pickable::IGNORE,
                    ));
                });
            }
        });
}

type StatusPillBodyQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static CelestialBody,
        Option<&'static Temperature>,
        Option<&'static PlanetaryClimate>,
        Option<&'static VolatileInventory>,
        Option<&'static BiosphereState>,
        Option<&'static CivilizationState>,
        Option<&'static TidalState>,
        Option<&'static AtmosphericEscapeState>,
        Option<&'static PlanetaryRingSystem>,
    ),
>;

/// Synchronizes the 3 pre-spawned Inspector Status Pills with the currently selected world.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Reads selected body components and updates 3 pre-spawned status pill UI slots"
)]
pub fn update_inspector_status_pills_system(
    player_state: Option<Res<PlayerInteractionState>>,
    hud_visibility: Option<Res<HudVisibilityState>>,
    laser: Option<Res<SurfaceLaserState>>,
    bodies: StatusPillBodyQuery,
    mut row_q: Query<
        &mut Node,
        (
            With<InspectorStatusPillsRow>,
            Without<InspectorStatusPillSlot>,
        ),
    >,
    mut slot_q: Query<
        (
            &InspectorStatusPillSlot,
            &mut Node,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        Without<InspectorStatusPillsRow>,
    >,
    mut text_q: Query<(&InspectorStatusPillText, &mut Text, &mut TextColor)>,
) {
    let inspector_visible = hud_visibility
        .as_deref()
        .is_none_or(|v| !v.inspector_minimized && !v.is_full_screen_clean);
    let selected_ent = player_state.as_deref().and_then(|p| p.selected_entity);

    let pills = if inspector_visible
        && let Some(ent) = selected_ent
        && let Ok((body, opt_t, opt_clim, opt_vol, opt_bio, opt_civ, opt_tide, opt_esc, opt_rings)) =
            bodies.get(ent)
    {
        let laser_active_here = laser.as_deref().is_some_and(|l| l.active);
        let cooling = laser.as_deref().is_some_and(|l| l.cooling_mode);
        let input = WorldStatusPillInput {
            body_type: body.body_type,
            temp_k: opt_clim.map_or_else(
                || opt_t.map_or(288.0, |t| t.0 as f32),
                |c| c.surface_temperature_k,
            ),
            ocean_frac: opt_vol.map_or(0.0, |v| v.ocean_coverage_frac),
            ice_frac: opt_clim.map_or(0.0, |c| c.ice_coverage_frac),
            pressure_bar: opt_vol.map_or(0.0, |v| v.atmospheric_pressure_bar),
            biomass_frac: opt_bio.map_or(0.0, |b| b.biomass_coverage_frac),
            kardashev_level: opt_civ.map_or(0.0, |c| c.kardashev_level),
            is_domed_colony: opt_civ.is_some_and(|c| c.is_domed_colony),
            is_tidally_locked: opt_tide.is_some_and(|t| t.is_tidally_locked),
            tidal_flux_w_m2: opt_tide.map_or(0.0, |t| t.tidal_heating_flux_w_m2),
            atmo_loss_m_earth_per_myr: opt_esc.map_or(0.0, |e| e.total_loss_rate_m_earth_per_myr),
            has_rings: opt_rings.is_some(),
            laser_heating: laser_active_here && !cooling,
            laser_cooling: laser_active_here && cooling,
        };
        compute_world_status_pills(&input)
    } else {
        Vec::new()
    };

    for mut row_node in &mut row_q {
        set_display_if_changed(
            &mut row_node,
            if pills.is_empty() {
                Display::None
            } else {
                Display::Flex
            },
        );
    }

    for (slot, mut node, mut bg, mut border) in &mut slot_q {
        if let Some(spec) = pills.get(slot.0) {
            set_display_if_changed(&mut node, Display::Flex);
            bg.set_if_neq(BackgroundColor(spec.bg));
            border.set_if_neq(BorderColor::all(spec.border));
        } else {
            set_display_if_changed(&mut node, Display::None);
        }
    }

    for (slot, mut txt, mut color) in &mut text_q {
        if let Some(spec) = pills.get(slot.0) {
            set_text_if_changed(&mut txt, spec.label.to_string());
            color.set_if_neq(TextColor(spec.text));
        }
    }
}
