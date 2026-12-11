//! Stellar Neighborhood drawer: neighbor list with time-to-detonation, radiation status, and a
//! test button that forces the nearest massive neighbor to go supernova.

use bevy::prelude::*;

use crate::game::ui::types::{UiButtonAction, create_compact_button};
use crate::simulation::scenarios::{NeighborStar, StellarNeighborhoodState};

/// Open/closed state of the Stellar Neighborhood drawer.
#[derive(Resource, Debug, Clone, Default)]
pub struct NeighborhoodPanelState {
    pub is_open: bool,
}

/// Marker for the drawer root.
#[derive(Component)]
pub struct NeighborhoodPanelRoot;

/// Marker for the live status text.
#[derive(Component)]
pub struct NeighborhoodPanelText;

/// Forces the nearest living massive neighbor to reach end of life on the next unpaused step.
/// Returns its name, or `None` if no progenitors remain.
pub fn force_nearest_progenitor_supernova(state: &mut StellarNeighborhoodState) -> Option<String> {
    let star = state
        .neighbors
        .iter_mut()
        .filter(|n| !n.has_gone_supernova && n.mass_solar >= 8.0)
        .min_by(|a, b| a.distance_pc.total_cmp(&b.distance_pc))?;
    star.age_myr = star.age_myr.max(star.ms_lifespan_myr);
    Some(star.name.clone())
}

fn neighbor_line(n: &NeighborStar) -> String {
    let status = if n.has_gone_supernova {
        "💥 exploded".to_string()
    } else if n.mass_solar < 8.0 {
        "stable (no SN)".to_string()
    } else {
        let left = (n.ms_lifespan_myr - n.age_myr).max(0.0);
        format!("SN in {left:.2} Myr")
    };
    format!(
        "• {} — {:.1} pc, {:.1} M☉ — {status}",
        n.name, n.distance_pc, n.mass_solar
    )
}

/// Formats the full drawer text.
#[must_use]
pub fn format_neighborhood_panel(state: &StellarNeighborhoodState) -> String {
    let mut out: Vec<String> = state.neighbors.iter().map(neighbor_line).collect();
    out.push(String::new());
    out.push(state.format_hud_summary());
    out.push(state.last_event_summary.clone());
    out.join("\n")
}

/// Spawns the hidden Stellar Neighborhood drawer.
pub fn spawn_neighborhood_panel(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            NeighborhoodPanelRoot,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(74.0),
                left: Val::Percent(50.0),
                margin: UiRect::left(Val::Px(-230.0)),
                width: Val::Px(460.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(10.0)),
                border: UiRect::all(Val::Px(1.5)),
                display: Display::None,
                row_gap: Val::Px(7.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.03, 0.10, 0.94)),
            BorderColor::all(Color::srgba(0.80, 0.55, 1.0, 0.78)),
            ZIndex(66),
            Name::new("NeighborhoodPanel"),
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    width: Val::Percent(100.0),
                    ..default()
                })
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new("🌠 STELLAR NEIGHBORHOOD"),
                        TextFont {
                            font_size: FontSize::Px(11.5),
                            ..default()
                        },
                        TextColor(Color::srgb(0.85, 0.70, 1.0)),
                    ));
                    create_compact_button(
                        hdr,
                        UiButtonAction::ToggleNeighborhoodPanel,
                        "✕",
                        Color::srgba(0.22, 0.08, 0.12, 0.90),
                        Color::srgb(1.0, 0.50, 0.58),
                    );
                });
            panel.spawn((
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.88, 0.90, 0.98)),
                NeighborhoodPanelText,
            ));
            create_compact_button(
                panel,
                UiButtonAction::TriggerNeighborSupernova,
                "💥 Trigger Nearby Supernova (unpause to watch)",
                Color::srgba(0.26, 0.08, 0.06, 0.92),
                Color::srgb(1.0, 0.62, 0.40),
            );
        });
}

/// Syncs drawer visibility and its live text.
pub fn update_neighborhood_panel_ui(
    panel: Res<NeighborhoodPanelState>,
    state: Option<Res<StellarNeighborhoodState>>,
    mut root_q: Query<&mut Node, With<NeighborhoodPanelRoot>>,
    mut text_q: Query<&mut Text, With<NeighborhoodPanelText>>,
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
    let (true, Some(state)) = (panel.is_open, state) else {
        return;
    };
    let body = format_neighborhood_panel(&state);
    for mut t in text_q.iter_mut() {
        if t.0 != body {
            t.0.clone_from(&body);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn force_supernova_targets_nearest_massive_neighbor() {
        let mut s = StellarNeighborhoodState::default();
        let name = force_nearest_progenitor_supernova(&mut s).expect("progenitor");
        assert_eq!(name, "Cluster B2 Giant");
        let n = s
            .neighbors
            .iter()
            .find(|n| n.name == name)
            .expect("neighbor exists");
        assert!(n.age_myr >= n.ms_lifespan_myr);
    }
}
