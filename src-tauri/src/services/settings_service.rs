use crate::{
    domain::AppSettings,
    error::AppResult,
    infra::{log_info, read_settings, write_settings},
};

pub fn get_app_settings(app: &tauri::AppHandle) -> AppResult<AppSettings> {
    read_settings(app)
}

pub fn save_app_settings(app: &tauri::AppHandle, settings: AppSettings) -> AppResult<AppSettings> {
    log_info(
        "settings.save",
        format!("workspace_dir={}", settings.workspace_dir),
    );
    write_settings(app, &settings)?;
    Ok(settings)
}
