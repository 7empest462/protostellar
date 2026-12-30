//! Cinema Mode Catmull-Rom Camera Spline & Fly-Through Recorder (`v1.2.0`).
//!
//! Captures camera keyframes `(focus_offset_au, yaw, pitch, radius, fov_deg)` in Cinema/Photo Mode,
//! evaluates smooth Catmull-Rom splines with ease-in/out pacing and optional looping, and offers
//! a 1-click dramatic 4-keyframe **Showcase Reveal** path around the active target.

use std::f32::consts::PI;

use bevy::math::DVec3;
use bevy::prelude::*;

use crate::game::ui::NotificationToast;
use crate::game::ui::photo_mode::{MAX_PHOTO_FOV_DEG, MIN_PHOTO_FOV_DEG, PhotoModeState};
use crate::rendering::camera::PanOrbitCamera;

/// Default duration in seconds for each spline segment between consecutive keyframes.
pub const DEFAULT_SPLINE_SEGMENT_SECS: f32 = 4.0;

/// One captured camera pose along a Cinema Mode fly-through spline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraSplineKeyframe {
    pub focus_offset_au: DVec3,
    pub yaw: f32,
    pub pitch: f32,
    pub radius: f32,
    pub fov_deg: f32,
    pub segment_duration_secs: f32,
}

/// Deferred command issued from the Photo Mode UI bar to the camera spline system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CinemaSplineCommand {
    AddKeyframe,
    TogglePlay,
    ToggleLoop,
    LoadShowcasePreset,
    Clear,
}

/// Live resource storing Cinema Mode camera spline keyframes and playback state.
#[derive(Resource, Debug, Clone)]
pub struct CameraSplineState {
    pub keyframes: Vec<CameraSplineKeyframe>,
    pub is_playing: bool,
    pub looping: bool,
    pub elapsed_secs: f32,
    pub pending_command: Option<CinemaSplineCommand>,
}

impl Default for CameraSplineState {
    fn default() -> Self {
        Self {
            keyframes: Vec::new(),
            is_playing: false,
            looping: true,
            elapsed_secs: 0.0,
            pending_command: None,
        }
    }
}

fn catmull_rom_f64(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

fn catmull_rom_f32(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    catmull_rom_f64(
        f64::from(p0),
        f64::from(p1),
        f64::from(p2),
        f64::from(p3),
        f64::from(t),
    ) as f32
}

fn unwrap_angle_near(reference: f32, angle: f32) -> f32 {
    let mut delta = (angle - reference) % (2.0 * PI);
    if delta > PI {
        delta -= 2.0 * PI;
    } else if delta < -PI {
        delta += 2.0 * PI;
    }
    reference + delta
}

impl CameraSplineState {
    /// Total duration of the recorded spline path in seconds.
    #[must_use]
    pub fn total_duration_secs(&self) -> f32 {
        if self.keyframes.len() < 2 {
            return 0.0;
        }
        let seg_count = if self.looping {
            self.keyframes.len()
        } else {
            self.keyframes.len() - 1
        };
        self.keyframes
            .iter()
            .take(seg_count)
            .map(|k| k.segment_duration_secs.max(0.25))
            .sum()
    }

    /// Generates a 4-keyframe cinematic orbit + zoom reveal path around `focus_au`.
    #[must_use]
    pub fn build_showcase_orbit_preset(
        focus_au: DVec3,
        base_radius: f32,
        base_yaw: f32,
        base_fov_deg: f32,
    ) -> Vec<CameraSplineKeyframe> {
        let r = base_radius.clamp(1.0e-5, 6.8e16);
        let fov = base_fov_deg.clamp(MIN_PHOTO_FOV_DEG, MAX_PHOTO_FOV_DEG);
        vec![
            CameraSplineKeyframe {
                focus_offset_au: focus_au,
                yaw: base_yaw,
                pitch: 0.22,
                radius: r * 1.45,
                fov_deg: (fov + 8.0).clamp(MIN_PHOTO_FOV_DEG, MAX_PHOTO_FOV_DEG),
                segment_duration_secs: 4.5,
            },
            CameraSplineKeyframe {
                focus_offset_au: focus_au,
                yaw: base_yaw + 1.45,
                pitch: 0.62,
                radius: r * 0.85,
                fov_deg: fov,
                segment_duration_secs: 4.5,
            },
            CameraSplineKeyframe {
                focus_offset_au: focus_au,
                yaw: base_yaw + 3.10,
                pitch: 0.16,
                radius: r * 0.58,
                fov_deg: (fov - 10.0).clamp(MIN_PHOTO_FOV_DEG, MAX_PHOTO_FOV_DEG),
                segment_duration_secs: 4.5,
            },
            CameraSplineKeyframe {
                focus_offset_au: focus_au,
                yaw: base_yaw + 4.75,
                pitch: 0.48,
                radius: r * 1.25,
                fov_deg: (fov + 4.0).clamp(MIN_PHOTO_FOV_DEG, MAX_PHOTO_FOV_DEG),
                segment_duration_secs: 4.5,
            },
        ]
    }

    /// Evaluates the Catmull-Rom camera pose at playback time `t_secs`.
    #[must_use]
    pub fn sample_at(&self, t_secs: f32) -> Option<CameraSplineKeyframe> {
        let n = self.keyframes.len();
        if n == 0 {
            return None;
        }
        if !t_secs.is_finite() || n == 1 {
            return self.keyframes.first().copied();
        }
        let total = self.total_duration_secs().max(0.01);
        let t_clamped = if self.looping {
            t_secs.rem_euclid(total)
        } else {
            // Apply smoothstep ease-in/out to global normalized time so velocity never stalls at interior keyframes
            let g = (t_secs / total).clamp(0.0, 1.0);
            (g * g * (3.0 - 2.0 * g)) * total
        };

        let seg_count = if self.looping { n } else { n - 1 };
        let mut accum = 0.0_f32;
        let mut seg_idx = seg_count - 1;
        let mut u = 1.0_f32;
        for i in 0..seg_count {
            let dur = self
                .keyframes
                .get(i)
                .map_or(DEFAULT_SPLINE_SEGMENT_SECS, |k| {
                    k.segment_duration_secs.max(0.25)
                });
            if t_clamped <= accum + dur || i + 1 == seg_count {
                seg_idx = i;
                u = ((t_clamped - accum) / dur).clamp(0.0, 1.0);
                break;
            }
            accum += dur;
        }

        let idx_at = |offset: isize| -> usize {
            if self.looping {
                (seg_idx.cast_signed() + offset)
                    .rem_euclid(n.cast_signed())
                    .cast_unsigned()
            } else {
                (seg_idx.cast_signed() + offset)
                    .clamp(0, (n - 1).cast_signed())
                    .cast_unsigned()
            }
        };

        let k0 = *self.keyframes.get(idx_at(-1))?;
        let k1 = *self.keyframes.get(idx_at(0))?;
        let k2 = *self.keyframes.get(idx_at(1))?;
        let k3 = *self.keyframes.get(idx_at(2))?;

        let y1 = k1.yaw;
        let y0 = unwrap_angle_near(y1, k0.yaw);
        let y2 = unwrap_angle_near(y1, k2.yaw);
        let y3 = unwrap_angle_near(y2, k3.yaw);

        // Interpolate camera radius in log-space so zoom sweeps feel uniform across orders of magnitude
        let lr0 = k0.radius.max(1.0e-7).ln();
        let lr1 = k1.radius.max(1.0e-7).ln();
        let lr2 = k2.radius.max(1.0e-7).ln();
        let lr3 = k3.radius.max(1.0e-7).ln();
        let radius = catmull_rom_f32(lr0, lr1, lr2, lr3, u)
            .exp()
            .clamp(1.0e-7, 1.0e17);

        let u64 = f64::from(u);
        let focus = DVec3::new(
            catmull_rom_f64(
                k0.focus_offset_au.x,
                k1.focus_offset_au.x,
                k2.focus_offset_au.x,
                k3.focus_offset_au.x,
                u64,
            ),
            catmull_rom_f64(
                k0.focus_offset_au.y,
                k1.focus_offset_au.y,
                k2.focus_offset_au.y,
                k3.focus_offset_au.y,
                u64,
            ),
            catmull_rom_f64(
                k0.focus_offset_au.z,
                k1.focus_offset_au.z,
                k2.focus_offset_au.z,
                k3.focus_offset_au.z,
                u64,
            ),
        );

        Some(CameraSplineKeyframe {
            focus_offset_au: focus,
            yaw: catmull_rom_f32(y0, y1, y2, y3, u),
            pitch: catmull_rom_f32(k0.pitch, k1.pitch, k2.pitch, k3.pitch, u).clamp(-1.48, 1.48),
            radius,
            fov_deg: catmull_rom_f32(k0.fov_deg, k1.fov_deg, k2.fov_deg, k3.fov_deg, u)
                .clamp(MIN_PHOTO_FOV_DEG, MAX_PHOTO_FOV_DEG),
            segment_duration_secs: k1.segment_duration_secs,
        })
    }
}

/// Processes Photo Mode spline commands and advances Catmull-Rom camera fly-through playback.
#[allow(
    clippy::too_many_arguments,
    reason = "Spline playback coordinates HUD cinema mode, manual camera input cancellation, and PanOrbitCamera"
)]
pub fn update_camera_spline_playback_system(
    time: Res<Time>,
    mut spline: ResMut<CameraSplineState>,
    mut photo_mode: ResMut<PhotoModeState>,
    hud_vis: Option<Res<crate::game::ui::types::HudVisibilityState>>,
    mouse_buttons: Option<Res<ButtonInput<MouseButton>>>,
    keyboard: Option<Res<ButtonInput<KeyCode>>>,
    mut toast: Option<ResMut<NotificationToast>>,
    mut cam_q: Query<&mut PanOrbitCamera>,
) {
    let Ok(mut cam) = cam_q.single_mut() else {
        return;
    };

    // Stop playback automatically if the player exits Cinema Mode or takes manual camera control
    let exited_cinema = hud_vis.is_some_and(|h| !h.is_full_screen_clean);
    let manual_drag = mouse_buttons
        .is_some_and(|m| m.pressed(MouseButton::Right) || m.pressed(MouseButton::Middle));
    let manual_key = keyboard.is_some_and(|k| {
        k.any_pressed([
            KeyCode::KeyW,
            KeyCode::KeyA,
            KeyCode::KeyS,
            KeyCode::KeyD,
            KeyCode::KeyF,
            KeyCode::KeyR,
        ])
    });
    if spline.is_playing && (exited_cinema || manual_drag || manual_key) {
        spline.is_playing = false;
    }

    if let Some(cmd) = spline.pending_command.take() {
        apply_cinema_spline_command(cmd, &mut spline, &photo_mode, &cam, &mut toast);
    }

    if !spline.is_playing {
        return;
    }

    let total = spline.total_duration_secs();
    if total <= 0.01 {
        spline.is_playing = false;
        return;
    }

    spline.elapsed_secs += time.delta_secs();
    if !spline.looping && spline.elapsed_secs >= total {
        spline.elapsed_secs = total;
        spline.is_playing = false;
    }

    if let Some(pose) = spline.sample_at(spline.elapsed_secs) {
        let has_varying_focus = spline.keyframes.first().is_some_and(|first| {
            spline
                .keyframes
                .iter()
                .any(|k| k.focus_offset_au.distance_squared(first.focus_offset_au) > 1.0e-10)
        });
        if has_varying_focus {
            cam.target_entity = None;
            cam.previous_target_entity = None;
            cam.focus_transition_progress = 1.0;
        }
        cam.yaw = pose.yaw;
        cam.target_yaw = pose.yaw;
        cam.pitch = pose.pitch;
        cam.target_pitch = pose.pitch;
        cam.radius = pose.radius;
        cam.target_radius = pose.radius;
        if cam.target_entity.is_none() {
            cam.set_focus_au(pose.focus_offset_au);
            cam.set_target_focus_au(pose.focus_offset_au);
        }
        photo_mode.fov_deg = pose.fov_deg;
    }
}

fn apply_cinema_spline_command(
    cmd: CinemaSplineCommand,
    spline: &mut CameraSplineState,
    photo_mode: &PhotoModeState,
    cam: &PanOrbitCamera,
    toast: &mut Option<ResMut<NotificationToast>>,
) {
    match cmd {
        CinemaSplineCommand::AddKeyframe => {
            spline.keyframes.push(CameraSplineKeyframe {
                focus_offset_au: cam.focus_au,
                yaw: cam.yaw,
                pitch: cam.pitch,
                radius: cam.radius,
                fov_deg: photo_mode.fov_deg,
                segment_duration_secs: DEFAULT_SPLINE_SEGMENT_SECS,
            });
            if let Some(t) = toast.as_deref_mut() {
                t.message = format!(
                    "🎬 Added Cinema Keyframe #{} ({:.1}s path)",
                    spline.keyframes.len(),
                    spline.total_duration_secs()
                );
                t.timer = 2.5;
            }
        }
        CinemaSplineCommand::TogglePlay => {
            if spline.is_playing {
                spline.is_playing = false;
                if let Some(t) = toast.as_deref_mut() {
                    t.message = "■ Cinema Spline Playback Stopped".to_string();
                    t.timer = 2.0;
                }
            } else if spline.keyframes.len() >= 2 {
                spline.is_playing = true;
                spline.elapsed_secs = 0.0;
                if let Some(t) = toast.as_deref_mut() {
                    t.message = format!(
                        "▶ Playing Cinema Spline ({} keyframes)",
                        spline.keyframes.len()
                    );
                    t.timer = 2.5;
                }
            } else if let Some(t) = toast.as_deref_mut() {
                t.message = "⚠️ Add at least 2 keyframes (or click ✨ Showcase) first!".to_string();
                t.timer = 3.0;
            }
        }
        CinemaSplineCommand::ToggleLoop => {
            spline.looping = !spline.looping;
            if let Some(t) = toast.as_deref_mut() {
                t.message = if spline.looping {
                    "🔁 Cinema Spline Loop: ON".to_string()
                } else {
                    "🔁 Cinema Spline Loop: OFF".to_string()
                };
                t.timer = 2.0;
            }
        }
        CinemaSplineCommand::LoadShowcasePreset => {
            spline.keyframes = CameraSplineState::build_showcase_orbit_preset(
                cam.focus_au,
                cam.radius,
                cam.yaw,
                photo_mode.fov_deg,
            );
            spline.elapsed_secs = 0.0;
            spline.is_playing = true;
            if let Some(t) = toast.as_deref_mut() {
                t.message = "✨ Playing 4-Keyframe Cinematic Showcase Orbit!".to_string();
                t.timer = 3.0;
            }
        }
        CinemaSplineCommand::Clear => {
            spline.keyframes.clear();
            spline.is_playing = false;
            spline.elapsed_secs = 0.0;
            if let Some(t) = toast.as_deref_mut() {
                t.message = "✖ Cleared Cinema Spline Keyframes".to_string();
                t.timer = 2.0;
            }
        }
    }
}
