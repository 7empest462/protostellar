//! Clickable Cosmic Event Feed & Jump-to-Action panel for tracking major system milestones.

use bevy::prelude::*;

use crate::simulation::components::{BiosphereState, CelestialBody};
use crate::simulation::resources::SimTime;
use crate::utils::constants::EARTH_MASS_SOLAR;

use super::types::{
    HudButton, HudDynamicText, HudPanelElement, HudVisibilityState, NotificationToast,
    UiButtonAction,
};
use super::widgets::hud_font_source;

/// High-level astrophysical category for filtering and color-coding Cosmic Event History.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CosmicEventCategory {
    /// Star ignitions, supernovae, black hole mergers, crises, and major system milestones.
    #[default]
    Major,
    /// Giant impacts, tidal disruptions, engulfments, and moon formations.
    Impact,
    /// Biosphere emergence, civilization milestones, and off-world colonies.
    Life,
    /// Recurring space weather: CME shockwaves, solar flares, and atmospheric stripping.
    Weather,
}

impl CosmicEventCategory {
    #[must_use]
    pub fn classify(icon: &str, headline: &str) -> Self {
        let upper = headline.to_ascii_uppercase();
        if icon == "⚡"
            || upper.contains("CME SHOCKWAVE")
            || upper.contains("SOLAR FLARE")
            || upper.contains("ATMOSPHERE STRIPPED")
            || upper.contains("MAGNETAR")
            || upper.contains("PULSAR GLITCH")
        {
            Self::Weather
        } else if matches!(icon, "🌱" | "🛸" | "🏛️" | "🧬" | "🏙️")
            || upper.contains("LIFE")
            || upper.contains("BIOSPHERE")
            || upper.contains("COLONY")
            || upper.contains("CIVILIZATION")
            || upper.contains("KARDASHEV")
        {
            Self::Life
        } else if matches!(icon, "☄️" | "💥" | "🌋" | "🌙")
            || upper.contains("IMPACT")
            || upper.contains("DISRUPTION")
            || upper.contains("ENGULFED")
            || upper.contains("MOON")
            || upper.contains("KOZAI")
        {
            Self::Impact
        } else {
            Self::Major
        }
    }

    #[must_use]
    pub const fn border_color(self) -> Color {
        match self {
            Self::Major => Color::srgba(0.95, 0.76, 0.30, 0.78),
            Self::Impact => Color::srgba(1.0, 0.48, 0.28, 0.74),
            Self::Life => Color::srgba(0.35, 0.92, 0.62, 0.78),
            Self::Weather => Color::srgba(0.24, 0.56, 0.86, 0.55),
        }
    }
}

/// Active category filter for the scrollable Cosmic Event History drawer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CosmicEventFilter {
    #[default]
    All,
    MajorOnly,
    Impacts,
    Life,
    Weather,
}

impl CosmicEventFilter {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::MajorOnly => "★ Major",
            Self::Impacts => "☄️ Impacts",
            Self::Life => "🌱 Life",
            Self::Weather => "⚡ Weather",
        }
    }

    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::All => Self::MajorOnly,
            Self::MajorOnly => Self::Impacts,
            Self::Impacts => Self::Life,
            Self::Life => Self::Weather,
            Self::Weather => Self::All,
        }
    }

    #[must_use]
    pub const fn matches(self, cat: CosmicEventCategory) -> bool {
        match self {
            Self::All => true,
            Self::MajorOnly => !matches!(cat, CosmicEventCategory::Weather),
            Self::Impacts => matches!(cat, CosmicEventCategory::Impact),
            Self::Life => matches!(cat, CosmicEventCategory::Life),
            Self::Weather => matches!(cat, CosmicEventCategory::Weather),
        }
    }
}

/// Returns a stable coalescing key for noisy recurring events so repeated flares/stripping
/// collapse into a single `×N` row instead of flooding the history log.
fn noisy_event_coalesce_key(headline: &str) -> Option<&'static str> {
    let upper = headline.to_ascii_uppercase();
    if upper.contains("CME SHOCKWAVE") {
        Some("CME_SHOCKWAVE")
    } else if upper.contains("SOLAR FLARE") {
        Some("SOLAR_FLARE")
    } else if upper.contains("ATMOSPHERE STRIPPED") || upper.contains("ATMOSPHERIC STRIP") {
        Some("ATMO_STRIP")
    } else if upper.contains("PULSAR GLITCH") {
        Some("PULSAR_GLITCH")
    } else if upper.contains("MAGNETAR") && upper.contains("FLARE") {
        Some("MAGNETAR_FLARE")
    } else if upper.contains("KOZAI-LIDOV DISRUPTION") {
        Some("KOZAI_DISRUPTION")
    } else {
        None
    }
}

/// A single astrophysical event recorded for UI history and timeline inspection.
#[derive(Debug, Clone, PartialEq)]
pub struct CosmicEventEntry {
    pub timestamp_yr: f64,
    pub icon: &'static str,
    pub headline: String,
    pub target_entity: Option<Entity>,
    pub category: CosmicEventCategory,
    pub repeat_count: u32,
}

/// Bounded ring-buffer resource tracking up to 500 astrophysical events with spam coalescing
/// and category filtering so long-term cosmic history stays readable.
#[derive(Resource, Debug, Clone, Default)]
pub struct CosmicEventLog {
    pub entries: std::collections::VecDeque<CosmicEventEntry>,
    pub revision: u64,
    pub unread_count: usize,
    pub active_filter: CosmicEventFilter,
}

impl CosmicEventLog {
    pub const MAX_ENTRIES: usize = 500;

    pub fn push(
        &mut self,
        timestamp_yr: f64,
        icon: &'static str,
        headline: String,
        target_entity: Option<Entity>,
    ) {
        let category = CosmicEventCategory::classify(icon, &headline);

        if let Some(key) = noisy_event_coalesce_key(&headline) {
            let search_start = self.entries.len().saturating_sub(8);
            if let Some(existing) = self
                .entries
                .iter_mut()
                .skip(search_start)
                .rev()
                .find(|e| noisy_event_coalesce_key(&e.headline) == Some(key))
            {
                existing.timestamp_yr = timestamp_yr;
                existing.headline = headline;
                existing.target_entity = target_entity;
                existing.repeat_count = existing.repeat_count.saturating_add(1);
                self.revision = self.revision.wrapping_add(1);
                return;
            }
        }

        if self.entries.len() >= Self::MAX_ENTRIES {
            if let Some(weather_idx) = self
                .entries
                .iter()
                .position(|e| e.category == CosmicEventCategory::Weather)
            {
                self.entries.remove(weather_idx);
            } else {
                self.entries.pop_front();
            }
        }
        self.entries.push_back(CosmicEventEntry {
            timestamp_yr,
            icon,
            headline,
            target_entity,
            category,
            repeat_count: 1,
        });
        self.revision = self.revision.wrapping_add(1);
        self.unread_count = (self.unread_count + 1).min(Self::MAX_ENTRIES);
    }

    pub fn cycle_filter(&mut self) {
        self.active_filter = self.active_filter.cycle();
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.unread_count = 0;
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn mark_read(&mut self) {
        self.unread_count = 0;
    }
}

/// Handles `ClearEventLog` and `CycleEventLogFilter` HUD button clicks.
pub fn handle_event_log_button_action(
    action: UiButtonAction,
    event_log: Option<&mut CosmicEventLog>,
    toast: &mut NotificationToast,
) -> bool {
    match action {
        UiButtonAction::ClearEventLog => {
            if let Some(log) = event_log {
                log.clear();
            }
            toast.message = "📡 Cosmic Event History Cleared".to_string();
            toast.timer = 2.0;
            true
        }
        UiButtonAction::CycleEventLogFilter => {
            if let Some(log) = event_log {
                log.cycle_filter();
                toast.message = format!("📡 Event History Filter: {}", log.active_filter.label());
                toast.timer = 2.0;
            }
            true
        }
        _ => false,
    }
}

/// Marker for the scrollable list container holding clickable [`UiButtonAction::JumpToEvent`] rows.
#[derive(Component)]
pub struct EventFeedListContainer;

/// Marker for the Cosmic Event Feed header filter label text.
#[derive(Component)]
pub struct EventFeedFilterLabel;

/// Formats simulation elapsed years into a compact scannable timestamp for event feed rows.
pub fn format_event_timestamp_yr(years: f64) -> String {
    let yr = years.max(0.0);
    if yr < 1_000.0 {
        format!("{yr:.0}y")
    } else if yr < 1_000_000.0 {
        format!("{:.1}ky", yr / 1_000.0)
    } else if yr < 1_000_000_000.0 {
        format!("{:.1}My", yr / 1_000_000.0)
    } else {
        format!("{:.2}Gy", yr / 1_000_000_000.0)
    }
}

fn format_concise_event_row(entry: &CosmicEventEntry) -> String {
    let ts = format_event_timestamp_yr(entry.timestamp_yr);
    let clean_headline = entry
        .headline
        .strip_prefix(entry.icon)
        .map_or(entry.headline.as_str(), str::trim_start);
    let max_chars = 46;
    let body_text: String = if clean_headline.chars().count() > max_chars {
        let prefix: String = clean_headline.chars().take(max_chars - 1).collect();
        format!("{prefix}…")
    } else {
        clean_headline.to_string()
    };
    let repeat_tag = if entry.repeat_count > 1 {
        format!(" (×{})", entry.repeat_count)
    } else {
        String::new()
    };
    let jump_hint = if entry.target_entity.is_some() {
        " ⌖"
    } else {
        ""
    };
    format!("[{ts}] {} {body_text}{repeat_tag}{jump_hint}", entry.icon)
}

/// Spawns the collapsible Cosmic Event Feed pill and drawer inside the top-left HUD column.
pub fn spawn_event_feed_panel(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            Node {
                margin: UiRect::top(Val::Px(6.0)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|wrap| {
            wrap.spawn((
                HudButton,
                UiButtonAction::ToggleEventFeed,
                HudPanelElement::EventFeedPill,
                Node {
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                    display: Display::Flex,
                    border: UiRect::all(Val::Px(1.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.04, 0.08, 0.85)),
                BorderColor::all(Color::srgba(0.25, 0.5, 0.8, 0.6)),
            ))
            .with_children(|pill| {
                pill.spawn((
                    Text::new("📡 Events (0) [Shift-E]"),
                    TextFont {
                        font_size: FontSize::Px(10.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.5, 0.85, 1.0)),
                    HudDynamicText::EventFeedBadge,
                    Pickable::IGNORE,
                ));
            });

            wrap.spawn((
                HudPanelElement::EventFeedPanel,
                Node {
                    display: Display::None,
                    width: Val::Px(348.0),
                    max_height: Val::Px(310.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(7.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.04, 0.09, 0.90)),
                BorderColor::all(Color::srgba(0.25, 0.55, 0.88, 0.55)),
            ))
            .with_children(|card| {
                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    width: Val::Percent(100.0),
                    margin: UiRect::bottom(Val::Px(4.0)),
                    ..default()
                })
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new("📡 EVENT HISTORY [All]"),
                        TextFont {
                            font_size: FontSize::Px(10.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.4, 0.8, 1.0)),
                        EventFeedFilterLabel,
                    ));
                    hdr.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(3.0),
                        ..default()
                    })
                    .with_children(|btns| {
                        super::types::create_compact_button(
                            btns,
                            UiButtonAction::CycleEventLogFilter,
                            "Filter",
                            Color::srgba(0.08, 0.16, 0.24, 0.88),
                            Color::srgb(0.50, 0.90, 1.0),
                        );
                        super::types::create_compact_button(
                            btns,
                            UiButtonAction::ClearEventLog,
                            "Clear",
                            Color::srgba(0.14, 0.10, 0.20, 0.85),
                            Color::srgb(0.7, 0.6, 0.9),
                        );
                        super::types::create_compact_button(
                            btns,
                            UiButtonAction::ToggleEventFeed,
                            "🗕",
                            Color::srgba(0.14, 0.08, 0.16, 0.85),
                            Color::srgb(0.9, 0.4, 0.6),
                        );
                    });
                });

                card.spawn((
                    EventFeedListContainer,
                    ScrollPosition::default(),
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(2.5),
                        max_height: Val::Px(256.0),
                        overflow: Overflow::scroll_y(),
                        width: Val::Percent(100.0),
                        ..default()
                    },
                ));
            });
        });
}

/// Rebuilds the clickable Cosmic Event Feed rows only when [`CosmicEventLog::revision`] changes.
pub fn update_cosmic_event_feed_ui(
    mut commands: Commands,
    mut event_log: Option<ResMut<CosmicEventLog>>,
    hud_visibility: Option<Res<HudVisibilityState>>,
    list_query: Query<Entity, With<EventFeedListContainer>>,
    mut filter_label_query: Query<&mut Text, With<EventFeedFilterLabel>>,
    mut last_revision: Local<u64>,
    mut initialized: Local<bool>,
) {
    let Some(ref mut log) = event_log else {
        return;
    };
    if hud_visibility
        .as_deref()
        .is_some_and(|v| !v.event_feed_minimized && !v.is_full_screen_clean)
        && log.unread_count > 0
    {
        log.mark_read();
    }

    if *initialized && log.revision == *last_revision {
        return;
    }

    let Ok(list_ent) = list_query.single() else {
        return;
    };

    *initialized = true;
    *last_revision = log.revision;

    let filter = log.active_filter;
    let filtered: Vec<&CosmicEventEntry> = log
        .entries
        .iter()
        .rev()
        .filter(|e| filter.matches(e.category))
        .take(80)
        .collect();

    if let Ok(mut hdr) = filter_label_query.single_mut() {
        let next = format!("📡 HISTORY [{}] ({})", filter.label(), filtered.len());
        if hdr.0 != next {
            hdr.0 = next;
        }
    }

    let Ok(mut cmd) = commands.get_entity(list_ent) else {
        return;
    };
    cmd.despawn_children();
    cmd.with_children(|list| {
        if filtered.is_empty() {
            let empty_msg = if log.entries.is_empty() {
                "Listening for ignitions, collisions, supernovae, and life..."
            } else {
                "No events match this filter yet — click [Filter] to switch."
            };
            list.spawn((
                Text::new(empty_msg),
                TextFont {
                    font: hud_font_source(),
                    font_size: FontSize::Px(9.5),
                    ..default()
                },
                TextColor(Color::srgba(0.6, 0.72, 0.85, 0.75)),
                Pickable::IGNORE,
            ));
            return;
        }

        for entry in filtered {
            let row_text = format_concise_event_row(entry);
            list.spawn((
                HudButton,
                UiButtonAction::JumpToEvent(entry.target_entity),
                Node {
                    width: Val::Percent(100.0),
                    padding: UiRect::axes(Val::Px(5.0), Val::Px(3.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.11, 0.20, 0.86)),
                BorderColor::all(entry.category.border_color()),
            ))
            .with_children(|btn| {
                btn.spawn((
                    Text::new(row_text),
                    TextFont {
                        font: hud_font_source(),
                        font_size: FontSize::Px(9.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.88, 0.96, 1.0)),
                    Pickable::IGNORE,
                ));
            });
        }
    });
}

/// Logs first-time organic biosphere emergence on habitable planets into [`CosmicEventLog`].
#[allow(clippy::too_many_arguments, reason = "Biosphere event detector system")]
pub fn detect_biosphere_emergence_events(
    biospheres: Query<(Entity, &CelestialBody, &BiosphereState)>,
    sim_time: Option<Res<SimTime>>,
    reload_gen: Option<Res<crate::simulation::scenarios::ScenarioReloadGeneration>>,
    mut event_log: Option<ResMut<CosmicEventLog>>,
    mut toast: Option<ResMut<NotificationToast>>,
    mut seen_gen: Local<u64>,
    mut seen_entities: Local<rustc_hash::FxHashSet<Entity>>,
) {
    let curr_gen = reload_gen.as_deref().map_or(0, |r| r.0);
    if curr_gen != *seen_gen {
        *seen_gen = curr_gen;
        seen_entities.clear();
    }

    let elapsed_yr = sim_time.as_deref().map_or(0.0, |st| st.elapsed_years);
    for (ent, body, bio) in biospheres.iter() {
        if bio.biomass_coverage_frac <= 0.01 || seen_entities.contains(&ent) {
            continue;
        }
        seen_entities.insert(ent);
        if elapsed_yr <= 0.01 {
            continue;
        }
        let msg = format!("🌱 LIFE EMERGED! Biosphere detected on \"{}\"!", body.name);
        if let Some(ref mut log) = event_log {
            log.push(elapsed_yr, "🌱", msg.clone(), Some(ent));
        }
        if let Some(ref mut t) = toast {
            t.message = msg;
            t.timer = 6.0;
        }
    }
}

/// Logs optional stellar ignition, planetary engulfment, and major accretion events into [`CosmicEventLog`].
pub(crate) fn record_optional_lifecycle_events(
    readers: &mut super::update::CosmicEventsReaders,
    toast: &mut NotificationToast,
    event_log: &mut CosmicEventLog,
    timestamp_yr: f64,
    bodies: &Query<&CelestialBody>,
) {
    if let Some(msgs) = readers.star_ignition.as_deref() {
        for ev in readers.star_ignition_cursor.read(msgs) {
            let name = bodies
                .get(ev.star_entity)
                .map_or("Protostar", |b| b.name.as_str());
            let msg = format!(
                "🔥 STAR IGNITED! \"{name}\" reached main sequence ({:.2} M☉, {:.0} K)!",
                ev.star_mass, ev.surface_temp_kelvin
            );
            event_log.push(timestamp_yr, "🔥", msg.clone(), Some(ev.star_entity));
            toast.message = msg;
            toast.timer = 6.0;
        }
    }

    if let Some(msgs) = readers.engulfment.as_deref() {
        for ev in readers.engulfment_cursor.read(msgs) {
            let msg = format!(
                "🌋 PLANET ENGULFED! \"{}\" ({:.2} M⊕) swallowed at {:.3} AU!",
                ev.planet_name, ev.planet_mass_earth, ev.distance_au
            );
            event_log.push(timestamp_yr, "🌋", msg.clone(), Some(ev.planet_entity));
            toast.message = msg;
            toast.timer = 6.0;
        }
    }

    if let Some(msgs) = readers.accretion_merge.as_deref() {
        for ev in readers.accretion_merge_cursor.read(msgs) {
            if ev.new_body_type.is_star_or_remnant()
                || (ev.merged_mass < 0.05 * EARTH_MASS_SOLAR && ev.energy_released < 1.0e31)
            {
                continue;
            }
            let name = bodies
                .get(ev.primary_entity)
                .map_or("Body", |b| b.name.as_str());
            let mass_earth = ev.merged_mass / EARTH_MASS_SOLAR;
            let msg = format!("☄️ GIANT IMPACT! \"{name}\" accreted to {mass_earth:.2} M⊕!");
            event_log.push(timestamp_yr, "☄️", msg.clone(), Some(ev.primary_entity));
            toast.message = msg;
            toast.timer = 6.0;
        }
    }
}

/// Logs crisis onset/resolution, civilization milestones, and off-world colonies into [`CosmicEventLog`].
#[allow(
    clippy::too_many_arguments,
    reason = "Reads crisis and civilization lifecycle message streams"
)]
pub fn log_crisis_and_civilization_events(
    sim_time: Option<Res<SimTime>>,
    mut event_log: Option<ResMut<CosmicEventLog>>,
    mut toast: Option<ResMut<NotificationToast>>,
    mut crisis_started: Option<MessageReader<crate::simulation::events::CosmicEventStartedEvent>>,
    mut crisis_resolved: Option<MessageReader<crate::simulation::events::CosmicEventResolvedEvent>>,
    mut civ_milestones: Option<
        MessageReader<crate::simulation::biology::CivilizationMilestoneEvent>,
    >,
    mut colonies: Option<MessageReader<crate::simulation::biology::ColonyFoundedEvent>>,
) {
    let Some(ref mut log) = event_log else {
        return;
    };
    let ts = sim_time.as_deref().map_or(0.0, |s| s.elapsed_years);

    if let Some(ref mut r) = crisis_started {
        for ev in r.read() {
            let msg = format!("🚨 CRISIS // {}", ev.event_type.title());
            log.push(ts, "🚨", msg, ev.target_entity);
        }
    }
    if let Some(ref mut r) = crisis_resolved {
        for ev in r.read() {
            let msg = format!(
                "✅ {} {} (+{:.0} Sci)",
                ev.event_type.title(),
                ev.outcome.label(),
                ev.science_reward
            );
            log.push(ts, "✅", msg, ev.target_entity);
        }
    }
    if let Some(ref mut r) = civ_milestones {
        for ev in r.read() {
            let msg = if ev.collapsed {
                format!(
                    "💀 COLLAPSE // {} civilization destabilized!",
                    ev.world_name
                )
            } else {
                format!(
                    "🏙️ {} reached {} (K{:.2})!",
                    ev.world_name,
                    ev.era.short_badge(),
                    ev.kardashev_level
                )
            };
            let icon = if ev.collapsed { "💀" } else { "🏙️" };
            log.push(ts, icon, msg.clone(), Some(ev.world_entity));
            if let Some(ref mut t) = toast {
                t.message = msg;
                t.timer = 5.0;
            }
        }
    }
    if let Some(ref mut r) = colonies {
        for ev in r.read() {
            let msg = format!(
                "🛸 COLONY FOUNDED // {} colonized {}!",
                ev.origin_name, ev.colony_name
            );
            log.push(ts, "🛸", msg.clone(), Some(ev.colony_entity));
            if let Some(ref mut t) = toast {
                t.message = msg;
                t.timer = 5.0;
            }
        }
    }
}

pub fn format_gw_merger_toast(
    ev: &crate::simulation::relativity::GravitationalWaveMergerEvent,
) -> (&'static str, String, Option<Entity>) {
    use crate::simulation::relativity::CompactMergerKind;
    match ev.merger_kind {
        CompactMergerKind::BinaryWhiteDwarfTypeIa => (
            "💥",
            format!(
                "💥 TYPE Ia THERMONUCLEAR DETONATION! Double-degenerate WD merger unbound (0 remnant core, ΔE_GW={:.4} M☉c², {:.1} Hz)!",
                ev.radiated_gw_mass_solar, ev.peak_gw_frequency_hz
            ),
            None,
        ),
        CompactMergerKind::NeutronStarBlackHole => (
            "🌊",
            format!(
                "🌊 NS–BH TIDAL MERGER & KILONOVA! Kerr BH grew to {:.2} M☉ + short-GRB jets (ΔE_GW={:.3} M☉c², {:.0} Hz)!",
                ev.remnant_mass_solar, ev.radiated_gw_mass_solar, ev.peak_gw_frequency_hz
            ),
            Some(ev.merged_entity),
        ),
        _ => {
            let label = crate::game::telemetry_format::format_body_inspector_type(
                ev.remnant_type,
                ev.remnant_mass_solar,
            );
            (
                "🌊",
                format!(
                    "🌊 GRAVITATIONAL-WAVE MERGER! {:.2} M☉ {} formed (ΔE_GW={:.3} M☉c², {:.0} Hz)!",
                    ev.remnant_mass_solar,
                    label,
                    ev.radiated_gw_mass_solar,
                    ev.peak_gw_frequency_hz
                ),
                Some(ev.merged_entity),
            )
        }
    }
}

pub fn format_supernova_toast(
    ev: &crate::simulation::components::SupernovaEvent,
) -> (String, Option<Entity>) {
    if ev.remnant_mass_solar <= 1e-6 {
        (
            format!(
                "🌟 TYPE Ia SUPERNOVA! \"{}\" completely disrupted (0 remnant core, {:.0} km/s shock)!",
                ev.star_name, ev.shockwave_velocity_km_s
            ),
            None,
        )
    } else {
        let label = crate::game::telemetry_format::format_body_inspector_type(
            ev.remnant_type,
            ev.remnant_mass_solar,
        );
        (
            format!(
                "🌟 SUPERNOVA DETONATION! \"{}\" collapsed to {:.2} M☉ {} ({:.0} km/s shock)!",
                ev.star_name, ev.remnant_mass_solar, label, ev.shockwave_velocity_km_s
            ),
            Some(ev.star_entity),
        )
    }
}
