use crate::{
    domain::AppSettings,
    error::AppResult,
    infra::{read_settings, write_settings},
};

pub fn get_app_settings(app: &tauri::AppHandle) -> AppResult<AppSettings> {
    read_settings(app)
}

pub fn save_app_settings(app: &tauri::AppHandle, settings: AppSettings) -> AppResult<AppSettings> {
    write_settings(app, &settings)?;
    Ok(settings)
}
