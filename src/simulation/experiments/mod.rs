//! Scenario & Experiment Editor, Deterministic Seeds, Parameter Grids & Headless Monte Carlo Runner.

pub mod batch_runner;
pub mod types;

pub use batch_runner::*;
pub use types::*;

use std::path::PathBuf;

use bevy::prelude::*;

use crate::game::ui::NotificationToast;
use crate::simulation::serialization::{ImportSystemSeedJsonEvent, encode_system_seed_json};

/// Message requesting a single live 3D launch of the current [`ExperimentDefinition`].
#[derive(Event, Message, Debug, Clone, Default)]
pub struct LaunchExperimentRunEvent {
    pub seed_override: Option<u64>,
}

/// Message requesting a headless Monte Carlo / parameter-grid batch execution.
#[derive(Event, Message, Debug, Clone, Default)]
pub struct RunExperimentBatchEvent;

/// Message requesting saving the active [`ExperimentDefinition`] as a `.protostellar.json` package.
#[derive(Event, Message, Debug, Clone, Default)]
pub struct SaveExperimentPackageEvent {
    pub path: Option<String>,
}

/// Message requesting CSV + JSON export of the most recent batch run results.
#[derive(Event, Message, Debug, Clone, Default)]
pub struct ExportExperimentBatchEvent {
    pub output_dir: Option<String>,
}

pub struct ExperimentsPlugin;

impl Plugin for ExperimentsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ExperimentEditorState>()
            .add_message::<LaunchExperimentRunEvent>()
            .add_message::<RunExperimentBatchEvent>()
            .add_message::<SaveExperimentPackageEvent>()
            .add_message::<ExportExperimentBatchEvent>()
            .add_systems(
                Update,
                (
                    handle_launch_experiment_run_system.before(
                        crate::simulation::serialization::handle_clipboard_seed_import_events,
                    ),
                    handle_run_experiment_batch_system,
                    handle_save_and_export_experiment_events_system,
                ),
            );
    }
}

/// Launches the active [`ExperimentDefinition`] directly into the 3D simulator via `ImportSystemSeedJsonEvent`.
pub fn handle_launch_experiment_run_system(
    mut events: MessageReader<LaunchExperimentRunEvent>,
    editor: Res<ExperimentEditorState>,
    mut import_writer: MessageWriter<ImportSystemSeedJsonEvent>,
    mut toast: Option<ResMut<NotificationToast>>,
) {
    let Some(ev) = events.read().last().cloned() else {
        return;
    };
    let seed = ev.seed_override.unwrap_or(editor.definition.base_seed);
    let save = editor.definition.to_system_save_data(seed, None);
    match encode_system_seed_json(&save) {
        Ok(payload) => {
            import_writer.write(ImportSystemSeedJsonEvent { payload });
            if let Some(ref mut t) = toast {
                t.message = format!(
                    "🧪 Launched Experiment '{}' (seed={seed}, {} bodies)",
                    editor.definition.name,
                    save.bodies.len()
                );
                t.timer = 4.0;
            }
        }
        Err(e) => {
            warn!("Failed encoding experiment run: {e}");
        }
    }
}

/// Executes a headless Monte Carlo / parameter-grid batch and populates distribution statistics.
pub fn handle_run_experiment_batch_system(
    mut events: MessageReader<RunExperimentBatchEvent>,
    mut editor: ResMut<ExperimentEditorState>,
    mut toast: Option<ResMut<NotificationToast>>,
) {
    if events.read().next().is_none() {
        return;
    }
    let (runs, stats) = run_headless_experiment_batch(&editor.definition);
    let n = runs.len();
    editor.compare_run_a = if n >= 1 { Some(0) } else { None };
    editor.compare_run_b = if n >= 2 { Some(n - 1) } else { None };
    editor.last_batch_runs = runs;
    editor.last_batch_stats = Some(stats.clone());

    if let Some(ref mut t) = toast {
        t.message = format!(
            "📊 Batch Complete ({n} runs): Mean Survival {:.2}P | Full Survival {:.0}% | Mean Hab {:.2}",
            stats.mean_surviving_planets,
            stats.full_survival_rate * 100.0,
            stats.mean_habitable_worlds
        );
        t.timer = 5.0;
    }
}

/// Handles saving `.protostellar.json` scenario packages and exporting batch CSV/JSON bundles.
pub fn handle_save_and_export_experiment_events_system(
    mut save_events: MessageReader<SaveExperimentPackageEvent>,
    mut export_events: MessageReader<ExportExperimentBatchEvent>,
    mut editor: ResMut<ExperimentEditorState>,
    mut toast: Option<ResMut<NotificationToast>>,
) {
    for ev in save_events.read() {
        let path = ev.path.as_ref().map_or_else(
            || {
                PathBuf::from(format!(
                    "exports/packages/{}.protostellar.json",
                    editor.definition.template.slug()
                ))
            },
            PathBuf::from,
        );
        match save_experiment_package(&editor.definition, &path) {
            Ok(()) => {
                editor.last_package_path = Some(path.display().to_string());
                if let Some(ref mut t) = toast {
                    t.message = format!("📦 Saved Scenario Package → {}", path.display());
                    t.timer = 4.0;
                }
            }
            Err(e) => {
                if let Some(ref mut t) = toast {
                    t.message = format!("❌ Package Save Failed: {e}");
                    t.timer = 4.0;
                }
            }
        }
    }

    for ev in export_events.read() {
        if editor.last_batch_runs.is_empty() {
            let (runs, stats) = run_headless_experiment_batch(&editor.definition);
            editor.last_batch_runs = runs;
            editor.last_batch_stats = Some(stats);
        }
        let Some(ref stats) = editor.last_batch_stats else {
            continue;
        };
        let dir = ev.output_dir.as_ref().map_or_else(
            || {
                PathBuf::from(format!(
                    "exports/experiment_{}_s{}",
                    editor.definition.template.slug(),
                    editor.definition.base_seed
                ))
            },
            PathBuf::from,
        );
        match export_experiment_batch_bundle(
            &editor.definition,
            &editor.last_batch_runs,
            stats,
            &dir,
        ) {
            Ok(files) => {
                editor.last_export_path = Some(dir.display().to_string());
                if let Some(ref mut t) = toast {
                    t.message = format!(
                        "💾 Exported {} Experiment files (CSV/JSON/Pkg) → {}",
                        files.len(),
                        dir.display()
                    );
                    t.timer = 4.5;
                }
            }
            Err(e) => {
                if let Some(ref mut t) = toast {
                    t.message = format!("❌ Experiment Export Failed: {e}");
                    t.timer = 4.5;
                }
            }
        }
    }
}
