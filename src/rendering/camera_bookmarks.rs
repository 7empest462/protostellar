//! Camera Bookmarks (`Ctrl+1..9` save / `Alt+1..9` recall), Focus History Stack
//! (`Alt+Left` / `Alt+Right`), and Selectable Keymap Profiles (Milestone 26).

use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::game::ui::NotificationToast;
use crate::rendering::camera::PanOrbitCamera;
use crate::simulation::components::CelestialBody;
use crate::simulation::resources::PlayerInteractionState;

/// Selectable keyboard preset layout for camera & simulation ergonomics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum KeymapProfile {
    #[default]
    Default,
    /// Kerbal / Orbital mechanics style preset (emphasizes prograde/retrograde & node focus).
    KerbalOrbit,
    /// Minimalist presentation / cinema preset (reduced shortcut clutter).
    Minimal,
}

impl KeymapProfile {
    /// Human-readable label for HUD menus and toasts.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::KerbalOrbit => "Kerbal / Orbit",
            Self::Minimal => "Minimal",
        }
    }

    /// Cycles to the next keymap preset.
    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::Default => Self::KerbalOrbit,
            Self::KerbalOrbit => Self::Minimal,
            Self::Minimal => Self::Default,
        }
    }
}

/// Saved camera orientation, zoom distance, and optional tracked target.
#[derive(Debug, Clone, PartialEq)]
pub struct CameraBookmark {
    pub label: String,
    pub focus_au: DVec3,
    pub radius: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub target_entity: Option<Entity>,
}

/// Resource storing up to 9 camera bookmarks, a focus-selection history stack, and keymap profile.
#[derive(Resource, Debug, Clone)]
pub struct CameraBookmarksState {
    pub slots: [Option<CameraBookmark>; 9],
    pub focus_history: Vec<Entity>,
    pub history_cursor: Option<usize>,
    pub keymap_profile: KeymapProfile,
}

impl Default for CameraBookmarksState {
    fn default() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
            focus_history: Vec::new(),
            history_cursor: None,
            keymap_profile: KeymapProfile::Default,
        }
    }
}

impl CameraBookmarksState {
    /// Saves a camera bookmark into 1-based slot `1..=9`.
    pub fn save_slot(&mut self, slot_1_based: usize, bookmark: CameraBookmark) -> bool {
        let Some(idx) = slot_1_based.checked_sub(1) else {
            return false;
        };
        if let Some(slot) = self.slots.get_mut(idx) {
            *slot = Some(bookmark);
            true
        } else {
            false
        }
    }

    /// Retrieves a saved camera bookmark from 1-based slot `1..=9`.
    #[must_use]
    pub fn get_slot(&self, slot_1_based: usize) -> Option<&CameraBookmark> {
        let idx = slot_1_based.checked_sub(1)?;
        self.slots.get(idx).and_then(Option::as_ref)
    }

    /// Records a newly focused entity onto the focus history stack (truncating any forward branch).
    pub fn record_focus(&mut self, entity: Entity) {
        if let Some(cur) = self.history_cursor
            && self.focus_history.get(cur) == Some(&entity)
        {
            return;
        }
        if let Some(cur) = self.history_cursor {
            self.focus_history.truncate(cur + 1);
        }
        self.focus_history.push(entity);
        if self.focus_history.len() > 32 {
            self.focus_history.remove(0);
        }
        self.history_cursor = Some(self.focus_history.len().saturating_sub(1));
    }

    /// Navigates backward in the focus history stack (`Alt+Left`).
    pub fn navigate_back(&mut self) -> Option<Entity> {
        let cur = self.history_cursor?;
        let prev = cur.checked_sub(1)?;
        self.history_cursor = Some(prev);
        self.focus_history.get(prev).copied()
    }

    /// Navigates forward in the focus history stack (`Alt+Right`).
    pub fn navigate_forward(&mut self) -> Option<Entity> {
        let cur = self.history_cursor?;
        let next = cur + 1;
        let ent = self.focus_history.get(next).copied()?;
        self.history_cursor = Some(next);
        Some(ent)
    }
}

/// Applies a [`CameraBookmark`] smoothly to a [`PanOrbitCamera`].
pub fn apply_camera_bookmark(
    cam: &mut PanOrbitCamera,
    player_state: &mut PlayerInteractionState,
    bm: &CameraBookmark,
) {
    cam.set_target_focus_au(bm.focus_au);
    cam.surface_horizon_mode = false;
    cam.target_radius = bm.radius.clamp(cam.min_radius, cam.max_radius);
    cam.target_yaw = bm.yaw;
    cam.target_pitch = bm.pitch;
    cam.target_entity = bm.target_entity;
    if let Some(ent) = bm.target_entity {
        player_state.selected_entity = Some(ent);
    }
}

/// Automatically records target selection changes into [`CameraBookmarksState::focus_history`].
pub fn track_camera_focus_history_system(
    player_state: Res<PlayerInteractionState>,
    mut bookmarks: ResMut<CameraBookmarksState>,
) {
    if !player_state.is_changed() {
        return;
    }
    if let Some(ent) = player_state.selected_entity {
        bookmarks.record_focus(ent);
    }
}

const DIGIT_KEYS: [(KeyCode, usize); 9] = [
    (KeyCode::Digit1, 1),
    (KeyCode::Digit2, 2),
    (KeyCode::Digit3, 3),
    (KeyCode::Digit4, 4),
    (KeyCode::Digit5, 5),
    (KeyCode::Digit6, 6),
    (KeyCode::Digit7, 7),
    (KeyCode::Digit8, 8),
    (KeyCode::Digit9, 9),
];

/// Handles `Ctrl+1..9` bookmark save, `Alt+1..9` bookmark recall, and `Alt+Left`/`Alt+Right` focus history.
#[allow(
    clippy::too_many_arguments,
    reason = "Reads keyboard, text focus guard, bookmarks, camera, bodies, and toast"
)]
pub fn handle_camera_bookmark_and_history_hotkeys(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut bookmarks: ResMut<CameraBookmarksState>,
    mut player_state: ResMut<PlayerInteractionState>,
    mut cam_query: Query<&mut PanOrbitCamera>,
    bodies: Query<&CelestialBody>,
    mut toast: Option<ResMut<NotificationToast>>,
    (focus, editable_query): (
        Option<Res<bevy::input_focus::InputFocus>>,
        Query<(), With<bevy::text::EditableText>>,
    ),
) {
    if crate::game::ui::widgets::is_text_input_focused(focus.as_deref(), &editable_query) {
        return;
    }
    let is_ctrl = keyboard.pressed(KeyCode::ControlLeft)
        || keyboard.pressed(KeyCode::ControlRight)
        || keyboard.pressed(KeyCode::SuperLeft)
        || keyboard.pressed(KeyCode::SuperRight);
    let is_alt = keyboard.pressed(KeyCode::AltLeft) || keyboard.pressed(KeyCode::AltRight);

    if is_alt && keyboard.just_pressed(KeyCode::ArrowLeft) {
        if let Some(ent) = bookmarks.navigate_back()
            && let Ok(body) = bodies.get(ent)
        {
            player_state.selected_entity = Some(ent);
            if let Ok(mut cam) = cam_query.single_mut() {
                cam.surface_horizon_mode = false;
                cam.target_entity = Some(ent);
            }
            if let Some(ref mut t) = toast {
                t.message = format!("◀ Focus History Back → {}", body.name);
                t.timer = 2.0;
            }
        }
        return;
    }

    if is_alt && keyboard.just_pressed(KeyCode::ArrowRight) {
        if let Some(ent) = bookmarks.navigate_forward()
            && let Ok(body) = bodies.get(ent)
        {
            player_state.selected_entity = Some(ent);
            if let Ok(mut cam) = cam_query.single_mut() {
                cam.surface_horizon_mode = false;
                cam.target_entity = Some(ent);
            }
            if let Some(ref mut t) = toast {
                t.message = format!("▶ Focus History Forward → {}", body.name);
                t.timer = 2.0;
            }
        }
        return;
    }

    let Ok(mut cam) = cam_query.single_mut() else {
        return;
    };

    for (key, slot) in DIGIT_KEYS {
        if !keyboard.just_pressed(key) {
            continue;
        }
        if is_ctrl {
            let label = cam
                .target_entity
                .and_then(|e| bodies.get(e).ok())
                .map_or_else(|| format!("View #{slot}"), |b| b.name.clone());
            let bm = CameraBookmark {
                label: label.clone(),
                focus_au: cam.target_focus_au,
                radius: cam.target_radius,
                yaw: cam.target_yaw,
                pitch: cam.target_pitch,
                target_entity: cam.target_entity,
            };
            bookmarks.save_slot(slot, bm);
            if let Some(ref mut t) = toast {
                t.message =
                    format!("📌 Saved Camera Bookmark [{slot}]: {label} (Alt+{slot} to recall)");
                t.timer = 3.0;
            }
            return;
        }
        if is_alt {
            if let Some(mut bm) = bookmarks.get_slot(slot).cloned() {
                if bm.target_entity.is_some_and(|e| !bodies.contains(e)) {
                    bm.target_entity = None;
                }
                apply_camera_bookmark(&mut cam, &mut player_state, &bm);
                if let Some(ref mut t) = toast {
                    t.message = format!("🎥 Recalled Camera Bookmark [{slot}]: {}", bm.label);
                    t.timer = 2.5;
                }
            } else if let Some(ref mut t) = toast {
                t.message =
                    format!("ℹ️ Camera Bookmark [{slot}] is empty (press Ctrl+{slot} to save)");
                t.timer = 2.5;
            }
            return;
        }
    }
}
