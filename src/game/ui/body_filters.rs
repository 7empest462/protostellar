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
