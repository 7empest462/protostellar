//! Protostellar — Application Entry Point.

use std::io::Write;
use std::path::Path;

use bevy::ecs::error::{BevyError, ErrorContext, FallbackErrorHandler};
use bevy::prelude::*;
use bevy::window::{PresentMode, WindowResolution};

use protostellar::game::GamePlugin;
use protostellar::gpu::GpuSimPlugin;
use protostellar::rendering::RenderingPlugin;
use protostellar::simulation::SimulationPlugin;
use protostellar::utils::app_paths;
use protostellar::utils::crash_report::{
    LaunchOptions, format_crash_report_summary, install_crash_report_panic_hook,
    list_crash_reports_in_dir,
};

fn protostellar_error_handler(error: BevyError, ctx: ErrorContext) {
    let msg = error.to_string();
    if msg.contains("Entity despawned") || msg.contains("is invalid; its index now has generation")
    {
        bevy::log::debug!("Benign accretion collision entity despawn: {error} ({ctx})");
    } else {
        bevy::ecs::error::warn(error, ctx);
    }
}

fn write_crash_report_list(dir: &Path, out: &mut impl Write) -> std::io::Result<()> {
    let reports = list_crash_reports_in_dir(dir);
    if reports.is_empty() {
        writeln!(out, "No crash reports found in `{}`.", dir.display())?;
    } else {
        for (idx, (path, bundle)) in reports.iter().enumerate() {
            writeln!(
                out,
                "=== Crash Report #{} ({}) ===\n{}\n",
                idx + 1,
                path.display(),
                format_crash_report_summary(bundle)
            )?;
        }
    }
    Ok(())
}

fn main() {
    app_paths::init_desktop_app_paths();
    let crash_dir = app_paths::crash_reports_dir();
    install_crash_report_panic_hook(crash_dir.clone());

    let launch_options = LaunchOptions::parse_cli_args(std::env::args().skip(1));
    if launch_options.list_crashes_and_exit {
        let mut stdout = std::io::stdout().lock();
        let _ = write_crash_report_list(&crash_dir, &mut stdout);
        return;
    }

    let window_title = if launch_options.safe_mode {
        "PROTOSTELLAR // Solar System Formation Simulator [SAFE MODE]"
    } else {
        "PROTOSTELLAR // Solar System Formation Simulator"
    };

    let title_screen_state =
        protostellar::game::ui::title_screen::TitleScreenState::for_desktop_launch(
            launch_options.skip_menu || launch_options.initial_scenario.is_some(),
        );

    App::new()
        .insert_resource(launch_options)
        .insert_resource(title_screen_state)
        // Project-wide error policy: downgrade all entity-command errors (e.g. inserting
        // on a just-despawned entity) to DEBUG instead of panicking or polluting the console.
        .insert_resource(FallbackErrorHandler(protostellar_error_handler))
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: window_title.into(),
                        resolution: WindowResolution::new(1440, 900),
                        present_mode: PresentMode::AutoVsync,
                        fit_canvas_to_parent: true,
                        prevent_default_event_handling: false,
                        ..default()
                    }),
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: app_paths::resolve_assets_dir()
                        .to_string_lossy()
                        .into_owned(),
                    ..default()
                })
                .set(bevy::log::LogPlugin {
                    filter: "wgpu=error,naga=warn,bevy_render=info,bevy_ecs::error::handler=error,protostellar=info".into(),
                    ..default()
                }),
        )
        .insert_resource(FallbackErrorHandler(protostellar_error_handler))
        .add_plugins((SimulationPlugin, RenderingPlugin, GamePlugin, GpuSimPlugin))
        .run();
}
