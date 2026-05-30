use crate::{
    domain::{
        AppSettings, AudioPreview, ChapterDraft, ChaptersDraft, ProjectDraft, ProjectSummary,
        TtsSettings, VoiceOption,
    },
    error::AppResult,
    infra::{log_error, log_info, log_warn},
    services,
};

fn into_command_result<T>(command: &str, result: AppResult<T>) -> Result<T, String> {
    match result {
        Ok(value) => Ok(value),
        Err(error) => {
            log_error(command, error.to_string());
            Err(error.to_string())
        }
    }
}

#[tauri::command]
pub fn greet(name: &str) -> String {
    format!("Rust 后端已就绪：{name}")
}

#[tauri::command]
pub fn get_app_settings(app: tauri::AppHandle) -> Result<AppSettings, String> {
    into_command_result("command.get_app_settings", services::get_app_settings(&app))
}

#[tauri::command]
pub fn save_app_settings(
    app: tauri::AppHandle,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    into_command_result(
        "command.save_app_settings",
        services::save_app_settings(&app, settings),
    )
}

#[tauri::command]
pub fn scan_projects(app: tauri::AppHandle) -> Result<Vec<ProjectSummary>, String> {
    into_command_result("command.scan_projects", services::scan_history(&app))
}

#[tauri::command]
pub async fn import_document(
    app: tauri::AppHandle,
    source_path: String,
) -> Result<ProjectDraft, String> {
    into_command_result(
        "command.import_document",
        services::import_document(app, source_path).await,
    )
}

#[tauri::command]
pub fn create_blank_project(app: tauri::AppHandle, title: String) -> Result<ProjectDraft, String> {
    into_command_result(
        "command.create_blank_project",
        services::create_blank_project(&app, title),
    )
}

#[tauri::command]
pub fn open_project(project_dir: String) -> Result<ProjectDraft, String> {
    into_command_result(
        "command.open_project",
        services::open_existing_project(project_dir),
    )
}

#[tauri::command]
pub fn delete_project(app: tauri::AppHandle, project_dir: String) -> Result<(), String> {
    into_command_result(
        "command.delete_project",
        services::delete_project(&app, project_dir),
    )
}

#[tauri::command]
pub async fn reextract_project(
    app: tauri::AppHandle,
    project_dir: String,
    keep_leading_number: bool,
    prepend_chapter_title: bool,
) -> Result<ProjectDraft, String> {
    into_command_result(
        "command.reextract_project",
        services::reextract_project(app, project_dir, keep_leading_number, prepend_chapter_title)
            .await,
    )
}

#[tauri::command]
pub fn regenerate_draft(
    project_dir: String,
    keep_leading_number: bool,
    prepend_chapter_title: bool,
) -> Result<ProjectDraft, String> {
    into_command_result(
        "command.regenerate_draft",
        services::regenerate_draft(project_dir, keep_leading_number, prepend_chapter_title),
    )
}

#[tauri::command]
pub fn save_draft(project_dir: String, draft: ChaptersDraft) -> Result<ProjectDraft, String> {
    into_command_result(
        "command.save_draft",
        services::save_draft(project_dir, draft),
    )
}

#[tauri::command]
pub fn save_markdown(
    app: tauri::AppHandle,
    project_dir: String,
    markdown: String,
) -> Result<(), String> {
    into_command_result(
        "command.save_markdown",
        services::save_markdown(&app, project_dir, markdown),
    )
}

#[tauri::command]
pub async fn list_edge_voices() -> Result<Vec<VoiceOption>, String> {
    into_command_result(
        "command.list_edge_voices",
        services::list_edge_voices().await,
    )
}

#[tauri::command]
pub async fn preview_voice(
    text: String,
    voice_id: String,
    settings: TtsSettings,
) -> Result<AudioPreview, String> {
    into_command_result(
        "command.preview_voice",
        services::preview_voice(text, voice_id, settings).await,
    )
}

#[tauri::command]
pub async fn synthesize_chapter(
    project_dir: String,
    chapter_id: String,
    settings: TtsSettings,
) -> Result<ChapterDraft, String> {
    into_command_result(
        "command.synthesize_chapter",
        services::synthesize_chapter(project_dir, chapter_id, settings).await,
    )
}

#[tauri::command]
pub fn read_chapter_audio(
    app: tauri::AppHandle,
    project_dir: String,
    chapter_id: String,
) -> Result<AudioPreview, String> {
    into_command_result(
        "command.read_chapter_audio",
        services::read_chapter_audio(&app, project_dir, chapter_id),
    )
}

#[tauri::command]
pub fn log_frontend_event(level: String, action: String, message: String) -> Result<(), String> {
    match level.to_ascii_lowercase().as_str() {
        "error" => log_error(&format!("frontend.{action}"), message),
        "warn" => log_warn(&format!("frontend.{action}"), message),
        _ => log_info(&format!("frontend.{action}"), message),
    }
    Ok(())
}
