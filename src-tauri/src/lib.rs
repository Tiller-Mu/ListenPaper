mod commands;
mod domain;
mod error;
mod infra;
mod services;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    infra::init_logging();

    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_app_settings,
            commands::save_app_settings,
            commands::scan_projects,
            commands::import_document,
            commands::create_blank_project,
            commands::open_project,
            commands::delete_project,
            commands::reextract_project,
            commands::regenerate_draft,
            commands::save_draft,
            commands::save_markdown,
            commands::list_edge_voices,
            commands::preview_voice,
            commands::synthesize_chapter,
            commands::read_chapter_audio,
            commands::log_frontend_event,
            commands::greet
        ])
        .run(tauri::generate_context!());

    if let Err(error) = result {
        infra::log_error("app.run", format!("Tauri 运行失败：{error}"));
        panic!("failed to run ListenPaper application: {error}");
    }
}
