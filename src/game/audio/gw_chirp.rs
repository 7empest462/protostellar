//! Real-time procedural Gravitational Wave Chirp audio synthesizer (Milestone 18).
//!
//! Tracks the dominant inspiraling compact binary's live Peters quadrupole frequency
//! $f_{\text{GW}}(t) = 2 f_{\text{orb}}(t)$, sweeps a quadrature stereo ($h_+ / h_\times$)
//! continuous oscillator upward in pitch as the binary tightens, and fires a dynamically
//! synthesized coalescence chirp + Kerr quasi-normal-mode (QNM) ringdown burst on merger.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

use bevy::audio::{
    AudioPlayer, AudioSink, AudioSinkPlayback, AudioSource, PlaybackSettings, Volume,
};
use bevy::prelude::*;

use super::synth::{quantize_pcm_sample, synthesize_pcm_wav_stereo};
use super::{CosmicAudioHandles, CosmicAudioState};
use crate::simulation::components::{CelestialBody, Mass};
use crate::simulation::relativity::{
    CompactMergerKind, GravitationalWaveMergerEvent, KerrBlackHole, RelativisticState,
};
use crate::simulation::resources::{SimTime, TimeWarp};
use crate::simulation::scenarios::ScenarioReloadGeneration;

/// Reference fundamental frequency (Hz) of the looping quadrature GW inspiral carrier WAV.
pub const GW_LOOP_BASE_FREQ_HZ: f32 = 110.0;

/// Marker component for the dedicated looping live Gravitational-Wave inspiral oscillator sink.
#[derive(Component, Default)]
pub struct GwChirpLoopPlayer;

/// Live state of the real-time procedural Gravitational-Wave Chirp synthesizer.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct GwChirpSynthState {
    pub active: bool,
    pub live_f_gw_hz: f64,
    pub peak_f_gw_hz: f64,
    pub audible_freq_hz: f32,
    pub strain_norm: f32,
    pub inspiral_progress: f32,
    pub ringdown_timer: f32,
    pub ringdown_freq_hz: f32,
    pub last_merger_kind: Option<CompactMergerKind>,
    pub phase_rad: f32,
    pub waveform_samples: [f32; 16],
}

impl Default for GwChirpSynthState {
    fn default() -> Self {
        Self {
            active: false,
            live_f_gw_hz: 0.0,
            peak_f_gw_hz: 0.0,
            audible_freq_hz: 55.0,
            strain_norm: 0.0,
            inspiral_progress: 0.0,
            ringdown_timer: 0.0,
            ringdown_freq_hz: 360.0,
            last_merger_kind: None,
            phase_rad: 0.0,
            waveform_samples: [0.0; 16],
        }
    }
}

impl GwChirpSynthState {
    /// Resets transient chirp tracking when a new scenario is loaded.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Strictly monotonically increasing logarithmic mapping from astrophysical quadrupole
/// gravitational-wave frequency $f_{\text{GW}} = 2 f_{\text{orb}}$ (Hz) into the audible
/// LIGO sonification band (`55 Hz .. 880 Hz`).
#[must_use]
pub fn map_gw_frequency_to_audible_hz(f_gw_hz: f64) -> f32 {
    if !f_gw_hz.is_finite() || f_gw_hz <= 0.0 {
        return 55.0;
    }
    let log_f = (f_gw_hz.max(1e-6).log10() + 6.0).clamp(0.0, 10.0) as f32;
    (55.0 + 48.0 * log_f + 3.4 * log_f * log_f).clamp(55.0, 880.0)
}

/// Estimates the audible Kerr $(l=2, m=2)$ quasi-normal-mode ringdown pitch (Hz) for a merger remnant.
#[must_use]
pub fn compute_ringdown_qnm_freq_hz(remnant_mass_solar: f64, kerr_spin: f64) -> f32 {
    let m = remnant_mass_solar.max(0.5);
    let a = kerr_spin.clamp(0.0, 0.998);
    // Berti-Cardoso-Will approximate Kerr QNM scaling: f_QNM ~ (32.3 kHz / M_sun) * (1 - 0.63*(1-a)^0.3)
    let phys_hz = (32_300.0 / m) * (1.0 - 0.63 * (1.0 - a).powf(0.3));
    map_gw_frequency_to_audible_hz(phys_hz).clamp(180.0, 760.0)
}

/// Synthesizes a seamless 1.5-second integer-cycle quadrature stereo ($h_+ / h_\times$)
/// gravitational-wave carrier loop at [`GW_LOOP_BASE_FREQ_HZ`] (`110 Hz`) for continuous
/// live pitch-sweeping via `AudioSink::set_speed`.
#[must_use]
pub fn build_gw_inspiral_loop_wav(sample_rate: u32) -> Vec<u8> {
    if sample_rate == 0 {
        return synthesize_pcm_wav_stereo(sample_rate, &[]);
    }
    // Exact integer cycle count at 110 Hz (165 cycles = 1.500 s) for click-free looping.
    let duration_secs = 165.0_f32 / GW_LOOP_BASE_FREQ_HZ;
    let total_samples = ((sample_rate as f32) * duration_secs).round().max(1.0) as usize;
    let mut samples = Vec::with_capacity(total_samples);
    for i in 0..total_samples {
        let u = (i as f32) / (total_samples as f32);
        let phase = TAU * 165.0 * u;
        // h_+ (left) and quadrature h_x (right, +90 deg) with subtle 2nd quadrupole overtone
        let h_plus = 0.72 * phase.sin() + 0.22 * (phase * 2.0).sin() + 0.06 * (phase * 3.0).sin();
        let h_cross = 0.72 * (phase + FRAC_PI_2).sin()
            + 0.22 * (phase * 2.0 + FRAC_PI_2).sin()
            + 0.06 * (phase * 3.0 + FRAC_PI_2).sin();
        samples.push((
            quantize_pcm_sample(h_plus * 0.48),
            quantize_pcm_sample(h_cross * 0.48),
        ));
    }
    synthesize_pcm_wav_stereo(sample_rate, &samples)
}

/// Synthesizes a dynamic stereo Peters inspiral chirp ($f(t) \propto (t_c - t)^{-3/8}$) sweeping
/// from `f_start_hz` up to `f_peak_hz` followed by a damped Kerr QNM ringdown tail (or sharp
/// thermonuclear shock burst when `is_type_ia` is `true`).
#[must_use]
pub fn build_gw_coalescence_ringdown_wav(
    sample_rate: u32,
    f_start_hz: f32,
    f_peak_hz: f32,
    ringdown_hz: f32,
    is_type_ia: bool,
) -> Vec<u8> {
    if sample_rate == 0 {
        return synthesize_pcm_wav_stereo(sample_rate, &[]);
    }
    let duration_secs = 1.35_f32;
    let total_samples = ((sample_rate as f32) * duration_secs).round().max(1.0) as usize;
    let dt = 1.0 / (sample_rate as f32);
    let f0 = f_start_hz.clamp(55.0, 500.0);
    let f1 = f_peak_hz.max(f0 + 45.0).clamp(110.0, 920.0);
    let f_qnm = ringdown_hz.clamp(160.0, 880.0);

    let mut samples = Vec::with_capacity(total_samples);
    let mut phase = 0.0_f32;
    let merger_u = 0.68_f32;

    for i in 0..total_samples {
        let u = (i as f32) / (total_samples as f32);
        let (freq, env) = if u < merger_u {
            // Peters (1964) inspiral chirp law: f(tau) ~ tau^(-3/8) mapped cleanly onto [f0, f1]
            let p = u / merger_u;
            let chirp_curve = ((1.0 - 0.92 * p).powf(-0.375) - 1.0) / (0.08_f32.powf(-0.375) - 1.0);
            let freq = f0 + (f1 - f0) * chirp_curve.clamp(0.0, 1.0);
            let fade_in = (u * 24.0).min(1.0);
            let amp_growth = 0.22 + 0.78 * chirp_curve.clamp(0.0, 1.0).powf(0.85);
            (freq, fade_in * amp_growth)
        } else {
            let tail = (u - merger_u) / (1.0 - merger_u);
            if is_type_ia {
                // Abrupt GW cutoff at white dwarf unbinding + crisp low-end detonation shock decay
                let freq = (f1 * (1.0 - 0.55 * tail)).max(60.0);
                (freq, (-tail * 9.5).exp())
            } else {
                // Damped Kerr QNM ringdown exponentially decaying at f_qnm
                let freq = f_qnm + (f1 - f_qnm) * (-tail * 8.0).exp();
                (freq, (-tail * 7.2).exp())
            }
        };

        phase += TAU * freq * dt;
        let h_plus = (phase.sin() * 0.74 + (phase * 2.0).sin() * 0.26) * env;
        let h_cross =
            ((phase + FRAC_PI_2).sin() * 0.74 + (phase * 2.0 + FRAC_PI_2).sin() * 0.26) * env;
        samples.push((
            quantize_pcm_sample((h_plus * 0.58).clamp(-1.0, 1.0)),
            quantize_pcm_sample((h_cross * 0.58).clamp(-1.0, 1.0)),
        ));
    }

    synthesize_pcm_wav_stereo(sample_rate, &samples)
}

/// Pure telemetry updater computing the next [`GwChirpSynthState`] from the dominant compact binary.
pub fn advance_gw_chirp_state(
    state: &mut GwChirpSynthState,
    dominant_binary: Option<(f64, f64, f64, bool)>,
    dt_secs: f32,
) {
    let dt = dt_secs.clamp(0.0, 0.25);
    if state.ringdown_timer > 0.0 {
        state.ringdown_timer = (state.ringdown_timer - dt).max(0.0);
    }

    if let Some((f_gw_hz, strain, tau_yr, is_coalescing)) = dominant_binary {
        state.active = true;
        state.live_f_gw_hz = f_gw_hz;
        state.peak_f_gw_hz = state.peak_f_gw_hz.max(f_gw_hz);
        state.audible_freq_hz = map_gw_frequency_to_audible_hz(f_gw_hz);
        let log_strain = ((strain.max(1e-26).log10() + 24.0) / 7.0).clamp(0.0, 1.0) as f32;
        let tau_boost = if is_coalescing || tau_yr < 1.0 {
            1.0
        } else {
            (1.0 - (tau_yr.max(1.0).log10() / 10.0)).clamp(0.15, 0.95) as f32
        };
        state.inspiral_progress = tau_boost;
        state.strain_norm = (0.20 + 0.55 * log_strain + 0.25 * tau_boost).clamp(0.15, 1.0);
        state.phase_rad =
            (state.phase_rad + TAU * (1.2 + state.audible_freq_hz * 0.025) * dt).rem_euclid(TAU);
        for (idx, sample) in state.waveform_samples.iter_mut().enumerate() {
            let p = state.phase_rad + (idx as f32) * (0.28 + 0.45 * state.inspiral_progress);
            *sample = (p.sin() * 0.75 + (p * 2.0).sin() * 0.25) * state.strain_norm;
        }
    } else if state.ringdown_timer > 0.0 {
        state.active = false;
        let decay = (state.ringdown_timer / 1.35).clamp(0.0, 1.0);
        state.audible_freq_hz = state.ringdown_freq_hz;
        state.strain_norm = decay;
        state.phase_rad = (state.phase_rad + TAU * 6.0 * dt).rem_euclid(TAU);
        for (idx, sample) in state.waveform_samples.iter_mut().enumerate() {
            let p = state.phase_rad + (idx as f32) * 0.65;
            *sample = p.sin() * decay;
        }
    } else if state.active || state.live_f_gw_hz != 0.0 || state.strain_norm != 0.0 {
        state.active = false;
        state.live_f_gw_hz = 0.0;
        state.strain_norm = 0.0;
        state.inspiral_progress = 0.0;
        state.waveform_samples = [0.0; 16];
    }
}

fn find_dominant_gw_binary(
    binaries_query: &Query<(
        &CelestialBody,
        &Mass,
        &RelativisticState,
        Option<&KerrBlackHole>,
    )>,
) -> (Option<(f64, f64, f64, bool)>, f64) {
    let mut dominant: Option<(f64, f64, f64, bool)> = None;
    let mut best_lum = 0.0_f64;
    let mut best_spin = 0.0_f64;
    for (body, _mass, rel, opt_kerr) in binaries_query.iter() {
        if !body.body_type.is_remnant() {
            continue;
        }
        if rel.gw_frequency_hz > 1e-5
            && (rel.gw_luminosity_watts >= 1.0e20 || rel.is_coalescing)
            && rel.gw_luminosity_watts >= best_lum
        {
            best_lum = rel.gw_luminosity_watts;
            best_spin = opt_kerr.map_or(0.0, |k| k.spin_param.abs());
            dominant = Some((
                rel.gw_frequency_hz,
                rel.gw_strain,
                rel.inspiral_timescale_yr,
                rel.is_coalescing,
            ));
        }
    }
    (dominant, best_spin)
}

/// Live ECS system driving the real-time Gravitational-Wave Chirp loop pitch/gain and
/// dynamically synthesizing coalescence chirp + ringdown bursts on compact mergers.
#[allow(
    clippy::too_many_arguments,
    reason = "Coordinates compact-binary GW telemetry, live AudioSink modulation, and merger ringdown synthesis"
)]
pub fn update_live_gw_chirp_audio_system(
    mut commands: Commands,
    time: Res<Time>,
    sim_time: Option<Res<SimTime>>,
    time_warp: Option<Res<TimeWarp>>,
    audio_state: Res<CosmicAudioState>,
    mixer: Option<Res<crate::game::ui::user_settings_io::AudioMixerSettings>>,
    handles: Res<CosmicAudioHandles>,
    mut chirp_state: ResMut<GwChirpSynthState>,
    mut audio_assets: Option<ResMut<Assets<AudioSource>>>,
    binaries_query: Query<(
        &CelestialBody,
        &Mass,
        &RelativisticState,
        Option<&KerrBlackHole>,
    )>,
    mut merger_events: MessageReader<GravitationalWaveMergerEvent>,
    mut loop_sinks: Query<(Entity, Option<&mut AudioSink>), With<GwChirpLoopPlayer>>,
    reload_gen: Option<Res<ScenarioReloadGeneration>>,
    mut last_reload_gen: Local<u64>,
) {
    let curr_gen = reload_gen.as_deref().map_or(0, |g| g.0);
    if curr_gen != *last_reload_gen {
        *last_reload_gen = curr_gen;
        chirp_state.reset();
    }

    // 1. Find the loudest inspiraling compact binary in the scene
    let (dominant, best_spin) = find_dominant_gw_binary(&binaries_query);

    // 2. Consume coalescence events and fire dynamic chirp + ringdown burst
    for ev in merger_events.read() {
        let qnm_hz = if ev.is_type_ia_detonation() {
            map_gw_frequency_to_audible_hz(ev.peak_gw_frequency_hz)
        } else {
            compute_ringdown_qnm_freq_hz(ev.remnant_mass_solar, best_spin.max(0.68))
        };
        let start_hz = chirp_state.audible_freq_hz.clamp(70.0, 420.0);
        let peak_hz = map_gw_frequency_to_audible_hz(ev.peak_gw_frequency_hz).max(start_hz + 60.0);
        chirp_state.last_merger_kind = Some(ev.merger_kind);
        chirp_state.ringdown_timer = 1.35;
        chirp_state.ringdown_freq_hz = qnm_hz;
        chirp_state.peak_f_gw_hz = chirp_state.peak_f_gw_hz.max(ev.peak_gw_frequency_hz);

        if audio_state.enabled
            && let Some(assets) = audio_assets.as_deref_mut()
        {
            let wav = build_gw_coalescence_ringdown_wav(
                22_050,
                start_hz,
                peak_hz,
                qnm_hz,
                ev.is_type_ia_detonation(),
            );
            let handle = assets.add(AudioSource {
                bytes: Arc::from(wav.into_boxed_slice()),
            });
            let sonify_gain = mixer.as_deref().map_or(1.0, |m| m.sonification_volume);
            let vol = (audio_state.master_volume * sonify_gain * 0.88).clamp(0.0, 1.0);
            commands.spawn((
                AudioPlayer::new(handle),
                PlaybackSettings::DESPAWN.with_volume(Volume::Linear(vol)),
            ));
        }
    }

    // 3. Advance continuous synthesizer state (frozen cleanly while paused)
    let is_paused = time_warp
        .as_deref()
        .is_some_and(|tw| tw.is_paused && !tw.step_once);
    let _ = sim_time;
    let dt = if is_paused { 0.0 } else { time.delta_secs() };
    advance_gw_chirp_state(&mut chirp_state, dominant, dt);

    // 4. Modulate, deduplicate, or spawn the continuous quadrature GW inspiral oscillator sink
    let should_play_loop =
        !is_paused && audio_state.enabled && chirp_state.active && chirp_state.strain_norm > 0.02;
    let target_speed = (chirp_state.audible_freq_hz / GW_LOOP_BASE_FREQ_HZ).clamp(0.45, 5.5);
    let sonify_gain = mixer.as_deref().map_or(1.0, |m| m.sonification_volume);
    let target_vol = if should_play_loop {
        (audio_state.master_volume * sonify_gain * 0.42 * chirp_state.strain_norm).clamp(0.0, 0.85)
    } else {
        0.0
    };

    let mut kept_player = false;
    for (ent, opt_sink) in loop_sinks.iter_mut() {
        if !should_play_loop || kept_player {
            if let Some(mut sink) = opt_sink {
                sink.mute();
                sink.set_volume(Volume::Linear(0.0));
            }
            if let Ok(mut cmd) = commands.get_entity(ent) {
                cmd.try_despawn();
            }
            continue;
        }
        kept_player = true;
        if let Some(mut sink) = opt_sink {
            if sink.is_muted() {
                sink.unmute();
            }
            let next_vol = Volume::Linear(target_vol);
            if (sink.volume().to_linear() - target_vol).abs() > 0.005 {
                sink.set_volume(next_vol);
            }
            if (sink.speed() - target_speed).abs() > 0.01 {
                sink.set_speed(target_speed);
            }
        }
    }

    if !kept_player
        && should_play_loop
        && let Some(ref loop_handle) = handles.gw_inspiral_loop
    {
        commands.spawn((
            AudioPlayer::new(loop_handle.clone()),
            PlaybackSettings::LOOP
                .with_volume(Volume::Linear(target_vol))
                .with_speed(target_speed),
            GwChirpLoopPlayer,
        ));
    }
}
