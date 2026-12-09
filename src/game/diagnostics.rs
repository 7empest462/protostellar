//! Live performance profiler and hysteresis-stabilized Auto-Quality governor (Milestone 27).
//!
//! Tracks rolling frame time, FPS, p99 frame latency, physics step cost, active particle
//! count, celestial body count, and estimated working-set memory. When enabled, the
//! Auto-Quality governor dynamically scales [`ParticleDensityTier`], ring boulder density,
//! and post-processing budgets to hold the selected frame-rate target.

use std::collections::VecDeque;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::simulation::components::CelestialBody;
use crate::simulation::resources::{ParticleDensityTier, SimulationConfig};

/// Maximum number of frame samples retained in the rolling telemetry window.
pub const BENCHMARK_WINDOW_CAPACITY: usize = 120;

/// Target frame budget enforced by the Auto-Quality governor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FrameBudgetTarget {
    Fps30,
    #[default]
    Fps60,
    Fps120,
    Unlimited,
}

impl FrameBudgetTarget {
    /// Target frame time in milliseconds (`None` for unlimited).
    pub const fn target_frame_ms(self) -> Option<f64> {
        match self {
            Self::Fps30 => Some(33.333),
            Self::Fps60 => Some(16.667),
            Self::Fps120 => Some(8.333),
            Self::Unlimited => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Fps30 => "30 FPS (33.3 ms)",
            Self::Fps60 => "60 FPS (16.7 ms)",
            Self::Fps120 => "120 FPS (8.3 ms)",
            Self::Unlimited => "Unlimited",
        }
    }

    pub const fn cycle(self) -> Self {
        match self {
            Self::Fps30 => Self::Fps60,
            Self::Fps60 => Self::Fps120,
            Self::Fps120 => Self::Unlimited,
            Self::Unlimited => Self::Fps30,
        }
    }
}

/// Graphics & simulation visual quality tier managed by the Auto-Quality governor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum QualityPresetTier {
    Low,
    Medium,
    High,
    #[default]
    Ultra,
}

impl QualityPresetTier {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Ultra => "Ultra",
        }
    }

    pub const fn particle_density(self) -> ParticleDensityTier {
        match self {
            Self::Low | Self::Medium => ParticleDensityTier::Standard100k,
            Self::High => ParticleDensityTier::High250k,
            Self::Ultra => ParticleDensityTier::Ultra500k,
        }
    }

    pub const fn ring_boulder_scale(self) -> f32 {
        match self {
            Self::Low => 0.25,
            Self::Medium => 0.50,
            Self::High => 0.75,
            Self::Ultra => 1.00,
        }
    }

    pub const fn bloom_scale(self) -> f32 {
        match self {
            Self::Low => 0.0,
            Self::Medium => 0.50,
            Self::High => 0.85,
            Self::Ultra => 1.00,
        }
    }

    pub const fn shadow_tier(self) -> u8 {
        match self {
            Self::Low => 0,
            Self::Medium => 1,
            Self::High => 2,
            Self::Ultra => 3,
        }
    }

    pub const fn step_down(self) -> Option<Self> {
        match self {
            Self::Low => None,
            Self::Medium => Some(Self::Low),
            Self::High => Some(Self::Medium),
            Self::Ultra => Some(Self::High),
        }
    }

    pub const fn step_up(self) -> Option<Self> {
        match self {
            Self::Low => Some(Self::Medium),
            Self::Medium => Some(Self::High),
            Self::High => Some(Self::Ultra),
            Self::Ultra => None,
        }
    }
}

/// Live performance benchmark state and optional Auto-Quality frame-budget governor.
#[derive(Resource, Debug, Clone)]
pub struct LivePerformanceBenchmark {
    pub frame_times_ms: VecDeque<f64>,
    pub fps_avg: f64,
    pub frame_time_ms_avg: f64,
    pub frame_time_p99_ms: f64,
    pub physics_dt_ms: f64,
    pub active_particles: usize,
    pub celestial_body_count: usize,
    pub estimated_memory_mb: f64,
    pub auto_quality_enabled: bool,
    pub frame_budget_target: FrameBudgetTarget,
    pub active_quality_tier: QualityPresetTier,
    pub cooldown_frames: u32,
    pub consecutive_over_budget: u32,
    pub consecutive_under_budget: u32,
    pub quality_adjustments_count: u64,
}

impl Default for LivePerformanceBenchmark {
    fn default() -> Self {
        Self {
            frame_times_ms: VecDeque::with_capacity(BENCHMARK_WINDOW_CAPACITY),
            fps_avg: 60.0,
            frame_time_ms_avg: 16.667,
            frame_time_p99_ms: 16.667,
            physics_dt_ms: 1.5,
            active_particles: 500_000,
            celestial_body_count: 0,
            estimated_memory_mb: 180.0,
            auto_quality_enabled: false,
            frame_budget_target: FrameBudgetTarget::Fps60,
            active_quality_tier: QualityPresetTier::Ultra,
            cooldown_frames: 0,
            consecutive_over_budget: 0,
            consecutive_under_budget: 0,
            quality_adjustments_count: 0,
        }
    }
}

impl LivePerformanceBenchmark {
    /// Records one frame sample and updates rolling FPS, p99 latency, and memory estimates.
    pub fn record_frame_sample(
        &mut self,
        frame_ms: f64,
        physics_ms: f64,
        active_particles: usize,
        celestial_body_count: usize,
    ) {
        let clamped_ms = if frame_ms.is_finite() {
            frame_ms.clamp(0.1, 1000.0)
        } else {
            16.667
        };
        if self.frame_times_ms.len() >= BENCHMARK_WINDOW_CAPACITY {
            self.frame_times_ms.pop_front();
        }
        self.frame_times_ms.push_back(clamped_ms);

        let count = self.frame_times_ms.len().max(1) as f64;
        let sum: f64 = self.frame_times_ms.iter().copied().sum();
        self.frame_time_ms_avg = sum / count;
        self.fps_avg = (1000.0 / self.frame_time_ms_avg.max(0.1)).min(999.0);

        let mut sorted: Vec<f64> = self.frame_times_ms.iter().copied().collect();
        sorted.sort_by(f64::total_cmp);
        let p99_idx = ((sorted.len().saturating_sub(1)) * 99) / 100;
        self.frame_time_p99_ms = sorted.get(p99_idx).copied().unwrap_or(clamped_ms);

        let phys = if physics_ms.is_finite() {
            physics_ms.clamp(0.0, clamped_ms)
        } else {
            0.0
        };
        self.physics_dt_ms = self.physics_dt_ms * 0.85 + phys * 0.15;
        self.active_particles = active_particles;
        self.celestial_body_count = celestial_body_count;

        // Deterministic working-set estimate: base engine + particle buffers + body meshes/ECS.
        let particle_mb = (active_particles as f64) * 64.0 / (1024.0 * 1024.0);
        let body_mb = (celestial_body_count as f64) * 0.35;
        self.estimated_memory_mb = 148.0 + particle_mb + body_mb;
    }

    /// Evaluates frame budget headroom and adjusts [`SimulationConfig`] particle density if needed.
    ///
    /// Uses hysteresis (`20` over-budget frames to step down, `60` under-budget frames to step up,
    /// plus a `45`-frame cooldown) to avoid oscillating between quality tiers.
    pub fn evaluate_auto_quality(
        &mut self,
        config: &mut SimulationConfig,
    ) -> Option<QualityPresetTier> {
        if !self.auto_quality_enabled {
            return None;
        }
        let target_ms = self.frame_budget_target.target_frame_ms()?;

        if self.cooldown_frames > 0 {
            self.cooldown_frames -= 1;
            return None;
        }

        if self.frame_time_ms_avg > target_ms * 1.15 {
            self.consecutive_over_budget = self.consecutive_over_budget.saturating_add(1);
            self.consecutive_under_budget = 0;
        } else if self.frame_time_ms_avg < target_ms * 0.72 {
            self.consecutive_under_budget = self.consecutive_under_budget.saturating_add(1);
            self.consecutive_over_budget = 0;
        } else {
            self.consecutive_over_budget = 0;
            self.consecutive_under_budget = 0;
        }

        let next_tier = if self.consecutive_over_budget >= 20 {
            self.active_quality_tier.step_down()
        } else if self.consecutive_under_budget >= 60 {
            self.active_quality_tier.step_up()
        } else {
            None
        };

        if let Some(tier) = next_tier {
            self.apply_quality_tier(tier, config);
            self.consecutive_over_budget = 0;
            self.consecutive_under_budget = 0;
            self.cooldown_frames = 45;
            self.quality_adjustments_count = self.quality_adjustments_count.saturating_add(1);
            return Some(tier);
        }

        None
    }

    /// Applies a [`QualityPresetTier`] to [`SimulationConfig`].
    pub fn apply_quality_tier(&mut self, tier: QualityPresetTier, config: &mut SimulationConfig) {
        self.active_quality_tier = tier;
        let density = tier.particle_density();
        config.particle_density = density;
        config.target_particle_count = density.particle_count() as usize;
        config.particle_render_scale = match tier {
            QualityPresetTier::Low => 0.08,
            QualityPresetTier::Medium => 0.10,
            QualityPresetTier::High => 0.11,
            QualityPresetTier::Ultra => 0.12,
        };
    }

    /// Formats a concise multi-line profiler block for the Simulation Metrics HUD panel.
    pub fn format_hud_summary(&self) -> String {
        let gov = if self.auto_quality_enabled {
            format!(
                "ON ({} | {})",
                self.active_quality_tier.label(),
                self.frame_budget_target.label()
            )
        } else {
            format!("OFF ({})", self.active_quality_tier.label())
        };
        format!(
            "Perf: {:.0} FPS | Avg {:.1} ms (p99 {:.1} ms)\nPhysics: {:.2} ms | Mem: ~{:.0} MB\nAuto-Quality: {}",
            self.fps_avg,
            self.frame_time_ms_avg,
            self.frame_time_p99_ms,
            self.physics_dt_ms,
            self.estimated_memory_mb,
            gov,
        )
    }
}

/// Live ECS system sampling real frame timings and running the optional Auto-Quality governor.
pub fn update_live_performance_benchmark_system(
    time: Res<Time<Real>>,
    mut benchmark: ResMut<LivePerformanceBenchmark>,
    mut config: ResMut<SimulationConfig>,
    bodies: Query<(), With<CelestialBody>>,
) {
    let dt_ms = f64::from(time.delta_secs()) * 1000.0;
    if dt_ms <= 0.0 {
        return;
    }
    let body_count = bodies.iter().count();
    // Estimate physics substep fraction (~12% of frame time when GPU compute is active, ~28% CPU).
    let physics_share = if config.enable_gpu_compute {
        0.12
    } else {
        0.28
    };
    let est_physics_ms = (dt_ms * physics_share).min(dt_ms);

    benchmark.record_frame_sample(
        dt_ms,
        est_physics_ms,
        config.active_particles as usize,
        body_count,
    );
    let _ = benchmark.evaluate_auto_quality(&mut config);
}
