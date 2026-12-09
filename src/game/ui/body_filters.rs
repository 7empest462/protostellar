//! Inspector Search, Body Filter Chips & Orbit-Group Visibility Controls (Milestone 26).

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::simulation::components::BodyType;

/// Filter chip categories for the body inspector & quick selector bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BodyFilterGroup {
    #[default]
    All,
    Stars,
    Planets,
    Moons,
    Belts,
    Probes,
    Habitable,
}

impl BodyFilterGroup {
    /// Short HUD label for the filter chip button.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Stars => "Stars",
            Self::Planets => "Planets",
            Self::Moons => "Moons",
            Self::Belts => "Belts",
            Self::Probes => "Probes",
            Self::Habitable => "Habitable",
        }
    }

    /// Cycles to the next body filter chip.
    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::All => Self::Stars,
            Self::Stars => Self::Planets,
            Self::Planets => Self::Moons,
            Self::Moons => Self::Belts,
            Self::Belts => Self::Probes,
            Self::Probes => Self::Habitable,
            Self::Habitable => Self::All,
        }
    }
}

/// Resource controlling inspector search, active body filter chip, and per-group orbit visibility.
#[derive(Resource, Debug, Clone, Serialize, Deserialize)]
pub struct BodyFilterAndOrbitGroupState {
    pub active_filter: BodyFilterGroup,
    pub search_query: String,
    pub show_planet_orbits: bool,
    pub show_moon_orbits: bool,
    pub show_belt_orbits: bool,
    pub show_probe_orbits: bool,
}

impl Default for BodyFilterAndOrbitGroupState {
    fn default() -> Self {
        Self {
            active_filter: BodyFilterGroup::All,
            search_query: String::new(),
            show_planet_orbits: true,
            show_moon_orbits: true,
            show_belt_orbits: true,
            show_probe_orbits: true,
        }
    }
}

/// Returns `true` if a celestial body matches both the active [`BodyFilterGroup`] and case-insensitive `search_query`.
#[must_use]
pub fn matches_body_filter_and_search(
    name: &str,
    body_type: BodyType,
    is_habitable: bool,
    is_probe: bool,
    filter: BodyFilterGroup,
    search_query: &str,
) -> bool {
    let q = search_query.trim();
    if !q.is_empty() && !name.to_ascii_lowercase().contains(&q.to_ascii_lowercase()) {
        return false;
    }
    match filter {
        BodyFilterGroup::All => true,
        BodyFilterGroup::Stars => body_type.is_star_or_remnant(),
        BodyFilterGroup::Planets => body_type.is_planet() && !is_probe,
        BodyFilterGroup::Moons => body_type == BodyType::Moon,
        BodyFilterGroup::Belts => matches!(
            body_type,
            BodyType::Asteroid | BodyType::Comet | BodyType::Planetesimal | BodyType::Protoplanet
        ),
        BodyFilterGroup::Probes => is_probe,
        BodyFilterGroup::Habitable => is_habitable,
    }
}

/// Returns `true` if orbit lines for the given body class are enabled in [`BodyFilterAndOrbitGroupState`].
#[must_use]
pub fn is_orbit_visible_for_group(
    body_type: BodyType,
    is_probe: bool,
    state: &BodyFilterAndOrbitGroupState,
) -> bool {
    if is_probe {
        return state.show_probe_orbits;
    }
    if body_type == BodyType::Moon {
        return state.show_moon_orbits;
    }
    if matches!(
        body_type,
        BodyType::Asteroid | BodyType::Comet | BodyType::Planetesimal | BodyType::Protoplanet
    ) {
        return state.show_belt_orbits;
    }
    if body_type.is_planet() {
        return state.show_planet_orbits;
    }
    true
}

/// Applies the active [`BodyFilterGroup`] chip to the quick-body selector bar collections.
pub fn apply_quick_bar_body_filter_group(
    opt_body_filters: Option<&BodyFilterAndOrbitGroupState>,
    major_worlds: &mut Vec<crate::game::ui::types::SystemWorld>,
    embryo_bodies: &mut Vec<crate::game::ui::world_list::QuickBarMinorEntry>,
    minor_bodies: &mut Vec<crate::game::ui::world_list::QuickBarMinorEntry>,
    probes: &mut Vec<crate::game::ui::world_list::QuickBarProbeEntry>,
) {
    if let Some(bf) = opt_body_filters
        && bf.active_filter != BodyFilterGroup::All
    {
        major_worlds.retain(|w| {
            matches_body_filter_and_search(
                &w.name,
                w.body_type,
                false,
                false,
                bf.active_filter,
                &bf.search_query,
            )
        });
        if bf.active_filter != BodyFilterGroup::Probes {
            probes.clear();
        }
        if bf.active_filter != BodyFilterGroup::Belts {
            minor_bodies.clear();
            embryo_bodies.clear();
        }
    }
}

/// Collects, sorts, and applies text + group filters to quick-bar worlds, belts, and probes.
#[allow(
    clippy::type_complexity,
    reason = "Returns grouped quick-bar collections"
)]
pub fn collect_and_filter_quick_bar_entries(
    bodies_query: &crate::game::ui::world_list::QuickBarBodiesQuery,
    satellites_query: &Query<&crate::simulation::components::SatelliteOf>,
    probes_query: &Query<(
        Entity,
        &crate::simulation::probes::SpaceProbe,
        &crate::simulation::components::CelestialBody,
    )>,
    quick_bar_state: &crate::game::ui::types::QuickBarState,
    opt_body_filters: Option<&BodyFilterAndOrbitGroupState>,
) -> (
    Vec<crate::game::ui::types::SystemWorld>,
    Vec<crate::game::ui::world_list::QuickBarMinorEntry>,
    Vec<crate::game::ui::world_list::QuickBarMinorEntry>,
    Vec<crate::game::ui::world_list::QuickBarProbeEntry>,
) {
    let (mut embryo_bodies, mut minor_bodies) =
        crate::game::ui::world_list::collect_embryo_and_minor_bodies(
            bodies_query.iter().map(|(e, b, p, m, r, s)| {
                (
                    e,
                    b,
                    p,
                    m,
                    r,
                    s.is_some() || b.body_type.is_star_or_remnant(),
                )
            }),
            quick_bar_state.sort_by_mass,
        );
    let mut major_worlds = crate::game::ui::world_list::collect_sorted_system_worlds(
        bodies_query.iter(),
        quick_bar_state.sort_by_mass,
    );
    crate::game::ui::world_list::stabilize_satellite_world_order(
        &mut major_worlds,
        bodies_query,
        satellites_query,
        quick_bar_state.sort_by_mass,
    );
    let mut probes: Vec<_> = probes_query
        .iter()
        .map(|(e, p, b)| (e, p.probe_type, p.status, b.name.clone()))
        .collect();
    crate::game::ui::world_list::retain_filtered_quick_bar_items(
        quick_bar_state.filter_text.trim(),
        &mut major_worlds,
        &mut embryo_bodies,
        &mut minor_bodies,
        &mut probes,
    );
    apply_quick_bar_body_filter_group(
        opt_body_filters,
        &mut major_worlds,
        &mut embryo_bodies,
        &mut minor_bodies,
        &mut probes,
    );
    (major_worlds, embryo_bodies, minor_bodies, probes)
}
