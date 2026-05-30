use crate::{
    domain::{
        AppSettings, AudioPreview, ChapterDraft, ChaptersDraft, ProjectDraft, ProjectSummary,
        TtsSettings, VoiceOption,
    },
    error::AppResult,
    services,
};

fn into_command_result<T>(result: AppResult<T>) -> Result<T, String> {
    result.map_err(|error| error.to_string())
}

#[tauri::command]
pub fn greet(name: &str) -> String {
    format!("Rust 后端已就绪：{name}")
}

#[tauri::command]
pub fn get_app_settings(app: tauri::AppHandle) -> Result<AppSettings, String> {
    into_command_result(services::get_app_settings(&app))
}

#[tauri::command]
pub fn save_app_settings(
    app: tauri::AppHandle,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    into_command_result(services::save_app_settings(&app, settings))
}

#[tauri::command]
pub fn scan_projects(app: tauri::AppHandle) -> Result<Vec<ProjectSummary>, String> {
    into_command_result(services::scan_history(&app))
}

#[tauri::command]
pub async fn import_document(
    app: tauri::AppHandle,
    source_path: String,
) -> Result<ProjectDraft, String> {
    into_command_result(services::import_document(app, source_path).await)
}

#[tauri::command]
pub fn open_project(project_dir: String) -> Result<ProjectDraft, String> {
    into_command_result(services::open_existing_project(project_dir))
}

#[tauri::command]
pub fn regenerate_draft(
    project_dir: String,
    keep_leading_number: bool,
) -> Result<ProjectDraft, String> {
    into_command_result(services::regenerate_draft(project_dir, keep_leading_number))
}

#[tauri::command]
pub fn save_draft(project_dir: String, draft: ChaptersDraft) -> Result<ProjectDraft, String> {
    into_command_result(services::save_draft(project_dir, draft))
}

#[tauri::command]
pub async fn list_edge_voices() -> Result<Vec<VoiceOption>, String> {
    into_command_result(services::list_edge_voices().await)
}

#[tauri::command]
pub async fn preview_voice(
    text: String,
    voice_id: String,
    settings: TtsSettings,
) -> Result<AudioPreview, String> {
    into_command_result(services::preview_voice(text, voice_id, settings).await)
}

#[tauri::command]
pub async fn synthesize_chapter(
    project_dir: String,
    chapter_id: String,
    settings: TtsSettings,
) -> Result<ChapterDraft, String> {
    into_command_result(services::synthesize_chapter(project_dir, chapter_id, settings).await)
}
