mod commands;
mod domain;
mod error;
mod infra;
mod services;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_app_settings,
            commands::save_app_settings,
            commands::scan_projects,
            commands::import_document,
            commands::open_project,
            commands::regenerate_draft,
            commands::save_draft,
            commands::list_edge_voices,
            commands::preview_voice,
            commands::synthesize_chapter,
            commands::greet
        ])
        .run(tauri::generate_context!())
        .expect("failed to run ListenPaper application");
}
