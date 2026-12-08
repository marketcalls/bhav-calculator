mod commands;
mod db;
mod fetch;
mod holidays;
mod parse;
mod paths;
mod pipeline;
mod source;
pub mod span;

use std::path::PathBuf;

use tauri::Manager;

use crate::commands::AppState;
use crate::paths::DataPaths;
use crate::pipeline::Pipeline;
use crate::span::commands::SpanState;

/// Folder that holds the downloaded files and nse.db.
///
/// BHAV_DATA_DIR overrides it. Development builds use the `data` folder at the
/// project root; installed builds use the per-user app data folder, because the
/// install folder is usually read-only.
fn data_root(app: &tauri::App) -> anyhow::Result<PathBuf> {
    if let Some(dir) = std::env::var_os("BHAV_DATA_DIR") {
        return Ok(PathBuf::from(dir));
    }
    if cfg!(debug_assertions) {
        let project = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        return Ok(project.parent().unwrap_or(&project).join("data"));
    }
    Ok(app.path().app_local_data_dir()?.join("data"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            let pipeline = Pipeline::open(DataPaths::new(data_root(app)?))?;
            app.manage(AppState::new(pipeline));
            app.manage(SpanState::default());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::download_bhavcopy,
            commands::cancel_download,
            commands::get_coverage,
            commands::get_recent_days,
            commands::query_prices,
            commands::get_holidays,
            commands::refresh_holidays,
            commands::open_data_folder,
            span::commands::span_status,
            span::commands::span_load,
            span::commands::span_symbols,
            span::commands::span_strikes,
            span::commands::span_calculate,
            span::commands::open_nse_reports,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the application");
}
