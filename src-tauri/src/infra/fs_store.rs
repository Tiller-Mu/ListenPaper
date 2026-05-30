use std::{
    fs,
    path::{Path, PathBuf},
};

use chrono::{Local, NaiveDate, Utc};
use sha2::{Digest, Sha256};

use crate::{
    domain::{AppSettings, ChaptersDraft, ProjectDraft, ProjectSummary},
    error::{AppError, AppResult},
};

use super::log_warn;

pub const PORTABLE_DATA_DIR: &str = "data";
pub const SETTINGS_FILE: &str = "settings.json";
pub const ORIGINAL_DIR: &str = "original";
pub const AUDIO_DIR: &str = "audio";
pub const MARKDOWN_FILE: &str = "document.md";
pub const CHAPTERS_FILE: &str = "chapters.json";

pub fn app_dir() -> AppResult<PathBuf> {
    app_dir_for_exe(&std::env::current_exe().map_err(|error| AppError::AppDir(error.to_string()))?)
}

pub fn portable_data_dir() -> AppResult<PathBuf> {
    Ok(app_dir()?.join(PORTABLE_DATA_DIR))
}

fn app_dir_for_exe(exe_path: &Path) -> AppResult<PathBuf> {
    exe_path
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| AppError::AppDir("无法确定应用程序所在目录".to_string()))
}

pub fn default_workspace_dir(_app: &tauri::AppHandle) -> AppResult<PathBuf> {
    portable_data_dir()
}

pub fn ensure_dir(path: &Path) -> AppResult<()> {
    fs::create_dir_all(path)?;
    Ok(())
}

pub fn settings_path(app: &tauri::AppHandle) -> AppResult<PathBuf> {
    let _ = app;
    Ok(app_dir()?.join(SETTINGS_FILE))
}

pub fn read_settings(app: &tauri::AppHandle) -> AppResult<AppSettings> {
    let path = settings_path(app)?;
    if !path.exists() {
        let workspace_dir = default_workspace_dir(app)?;
        ensure_dir(&workspace_dir)?;
        let settings = AppSettings::default_with_workspace(path_to_string(&workspace_dir));
        write_settings(app, &settings)?;
        return Ok(settings);
    }

    let text = fs::read_to_string(path)?;
    let mut settings: AppSettings = serde_json::from_str(&text)?;
    if settings.workspace_dir.trim().is_empty() {
        settings.workspace_dir = path_to_string(&default_workspace_dir(app)?);
    }
    ensure_dir(Path::new(&settings.workspace_dir))?;
    Ok(settings)
}

pub fn write_settings(app: &tauri::AppHandle, settings: &AppSettings) -> AppResult<()> {
    let dir = {
        let _ = app;
        app_dir()?
    };
    ensure_dir(Path::new(&settings.workspace_dir))?;
    let text = serde_json::to_string_pretty(settings)?;
    fs::write(dir.join(SETTINGS_FILE), text)?;
    Ok(())
}

pub fn scan_projects(workspace_dir: &Path) -> AppResult<Vec<ProjectSummary>> {
    ensure_dir(workspace_dir)?;
    let mut projects = Vec::new();

    for entry in fs::read_dir(workspace_dir)? {
        let entry = entry?;
        let project_dir = entry.path();
        if !project_dir.is_dir() {
            continue;
        }

        let markdown_path = project_dir.join(MARKDOWN_FILE);
        let chapters_path = project_dir.join(CHAPTERS_FILE);
        if !markdown_path.exists() || !chapters_path.exists() {
            continue;
        }

        let mut draft = match read_chapters(&project_dir) {
            Ok(draft) => draft,
            Err(error) => {
                log_warn(
                    "scan_projects.skip_invalid_project",
                    format!("project_dir={}; error={error}", project_dir.display()),
                );
                continue;
            }
        };
        draft.reset_transient_statuses();
        projects.push(draft.summary(path_to_string(&project_dir)));
    }

    sort_project_summaries(&mut projects);
    Ok(projects)
}

pub fn open_project(project_dir: &Path) -> AppResult<ProjectDraft> {
    if !project_dir.is_dir() {
        return Err(AppError::ProjectNotFound(project_dir.to_path_buf()));
    }

    let markdown = fs::read_to_string(project_dir.join(MARKDOWN_FILE))?;
    let mut draft = read_chapters(project_dir)?;
    draft.reset_transient_statuses();
    ensure_dir(&project_dir.join(AUDIO_DIR))?;
    let summary = draft.summary(path_to_string(project_dir));

    Ok(ProjectDraft {
        summary,
        markdown,
        draft,
    })
}

pub fn create_project_dirs(workspace_dir: &Path, project_name: &str) -> AppResult<PathBuf> {
    ensure_dir(workspace_dir)?;
    let project_dir = unique_project_dir(workspace_dir, project_name);
    ensure_dir(&project_dir)?;
    ensure_dir(&project_dir.join(ORIGINAL_DIR))?;
    ensure_dir(&project_dir.join(AUDIO_DIR))?;
    Ok(project_dir)
}

pub fn copy_original_file(source_path: &Path, project_dir: &Path) -> AppResult<PathBuf> {
    let file_name = source_path
        .file_name()
        .ok_or_else(|| AppError::InvalidInput("源文件没有文件名".to_string()))?;
    let target = project_dir.join(ORIGINAL_DIR).join(file_name);
    fs::copy(source_path, &target)?;
    Ok(target)
}

pub fn write_markdown(project_dir: &Path, markdown: &str) -> AppResult<()> {
    fs::write(project_dir.join(MARKDOWN_FILE), markdown)?;
    Ok(())
}

pub fn read_chapters(project_dir: &Path) -> AppResult<ChaptersDraft> {
    let text = fs::read_to_string(project_dir.join(CHAPTERS_FILE))?;
    let draft = serde_json::from_str(&text)?;
    Ok(draft)
}

pub fn write_chapters(project_dir: &Path, draft: &mut ChaptersDraft) -> AppResult<()> {
    draft.updated_at = now_string();
    for chapter in &mut draft.chapters {
        if chapter.updated_at.trim().is_empty() {
            chapter.updated_at = draft.updated_at.clone();
        }
    }
    let text = serde_json::to_string_pretty(draft)?;
    fs::write(project_dir.join(CHAPTERS_FILE), text)?;
    Ok(())
}

pub fn source_file_name(source_path: &Path) -> AppResult<String> {
    source_path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .ok_or_else(|| AppError::InvalidInput("源文件没有文件名".to_string()))
}

pub fn project_name_from_source(source_path: &Path) -> AppResult<String> {
    let stem = source_path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .ok_or_else(|| AppError::InvalidInput("源文件没有名称".to_string()))?;
    Ok(sanitize_path_segment(&stem))
}

pub fn dated_project_name_from_source(source_path: &Path) -> AppResult<String> {
    dated_project_name_from_source_for_date(source_path, Local::now().date_naive())
}

pub fn dated_project_name_from_title(title: &str) -> AppResult<String> {
    dated_project_name_from_title_for_date(title, Local::now().date_naive())
}

pub fn safe_audio_file_name(index: usize, title: &str, extension: &str) -> String {
    let ext = extension.trim_start_matches('.');
    format!("{:03}_{}.{}", index + 1, sanitize_path_segment(title), ext)
}

pub fn sanitize_path_segment(value: &str) -> String {
    let sanitized: String = value
        .chars()
        .map(|character| {
            if character.is_control()
                || matches!(
                    character,
                    '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
                )
            {
                '_'
            } else {
                character
            }
        })
        .collect();

    let whitespace_collapsed = sanitized
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("_")
        .trim_matches(['.', '_', ' '])
        .to_string();
    let collapsed = whitespace_collapsed
        .split('_')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("_");

    if collapsed.is_empty() {
        "chapter".to_string()
    } else {
        collapsed
    }
}

pub fn markdown_hash(markdown: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(markdown.as_bytes());
    format!("{:x}", hasher.finalize())
}

pub fn now_string() -> String {
    Utc::now().to_rfc3339()
}

pub fn path_to_string(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

fn dated_project_name_from_source_for_date(
    source_path: &Path,
    date: NaiveDate,
) -> AppResult<String> {
    let project_name = project_name_from_source(source_path)?;
    Ok(format!("{}_{project_name}", date.format("%y%m%d")))
}

fn dated_project_name_from_title_for_date(title: &str, date: NaiveDate) -> AppResult<String> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput("标题不能为空".to_string()));
    }

    Ok(format!(
        "{}_{}",
        date.format("%y%m%d"),
        sanitize_path_segment(trimmed)
    ))
}

fn sort_project_summaries(projects: &mut [ProjectSummary]) {
    projects.sort_by(|left, right| {
        project_date_prefix(right)
            .cmp(&project_date_prefix(left))
            .then_with(|| right.updated_at.cmp(&left.updated_at))
    });
}

fn project_date_prefix(summary: &ProjectSummary) -> Option<NaiveDate> {
    parse_project_date_prefix(&summary.project_name).or_else(|| {
        Path::new(&summary.project_dir)
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(parse_project_date_prefix)
    })
}

fn parse_project_date_prefix(value: &str) -> Option<NaiveDate> {
    let prefix = value.split_once('_')?.0;
    if prefix.len() != 6 || !prefix.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }

    let year = 2000 + prefix[0..2].parse::<i32>().ok()?;
    let month = prefix[2..4].parse::<u32>().ok()?;
    let day = prefix[4..6].parse::<u32>().ok()?;
    NaiveDate::from_ymd_opt(year, month, day)
}

fn unique_project_dir(workspace_dir: &Path, project_name: &str) -> PathBuf {
    let mut candidate = workspace_dir.join(project_name);
    let mut index = 2;

    while candidate.exists() {
        candidate = workspace_dir.join(format!("{project_name}_{index}"));
        index += 1;
    }

    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_windows_file_name_chars() {
        assert_eq!(sanitize_path_segment("A:B/C?"), "A_B_C");
    }

    #[test]
    fn builds_stable_audio_file_name() {
        assert_eq!(
            safe_audio_file_name(0, "Introduction", "mp3"),
            "001_Introduction.mp3"
        );
    }

    #[test]
    fn defaults_workspace_to_exe_data_dir() {
        let app_dir =
            app_dir_for_exe(Path::new(r"D:\Apps\ListenPaper\ListenPaper.exe")).expect("app dir");
        let data_dir = app_dir.join(PORTABLE_DATA_DIR);

        assert_eq!(data_dir, PathBuf::from(r"D:\Apps\ListenPaper\data"));
    }

    #[test]
    fn keeps_settings_next_to_exe() {
        let app_dir =
            app_dir_for_exe(Path::new(r"D:\Apps\ListenPaper\ListenPaper.exe")).expect("app dir");

        assert_eq!(
            app_dir.join(SETTINGS_FILE),
            PathBuf::from(r"D:\Apps\ListenPaper\settings.json")
        );
    }

    #[test]
    fn prefixes_project_name_with_import_date() {
        let date = NaiveDate::from_ymd_opt(2026, 5, 30).expect("date");
        let name =
            dated_project_name_from_source_for_date(Path::new(r"D:\docs\A:B File.docx"), date)
                .expect("project name");

        assert_eq!(name, "260530_A_B_File");
    }

    #[test]
    fn prefixes_manual_project_name_with_import_date() {
        let date = NaiveDate::from_ymd_opt(2026, 5, 30).expect("date");
        let name = dated_project_name_from_title_for_date("  My: Notes  ", date)
            .expect("manual project name");

        assert_eq!(name, "260530_My_Notes");
    }

    #[test]
    fn sorts_projects_by_date_prefix_descending() {
        let mut projects = vec![
            ProjectSummary {
                project_dir: r"D:\data\260529_Beta".to_string(),
                project_name: "260529_Beta".to_string(),
                source_file_name: "Beta.docx".to_string(),
                source_path: r"D:\docs\Beta.docx".to_string(),
                updated_at: "2026-05-31T00:00:00Z".to_string(),
            },
            ProjectSummary {
                project_dir: r"D:\data\260530_Alpha".to_string(),
                project_name: "260530_Alpha".to_string(),
                source_file_name: "Alpha.docx".to_string(),
                source_path: r"D:\docs\Alpha.docx".to_string(),
                updated_at: "2026-05-30T00:00:00Z".to_string(),
            },
            ProjectSummary {
                project_dir: r"D:\data\Legacy".to_string(),
                project_name: "Legacy".to_string(),
                source_file_name: "Legacy.docx".to_string(),
                source_path: r"D:\docs\Legacy.docx".to_string(),
                updated_at: "2026-06-01T00:00:00Z".to_string(),
            },
        ];

        sort_project_summaries(&mut projects);

        assert_eq!(
            projects
                .iter()
                .map(|project| project.project_name.as_str())
                .collect::<Vec<_>>(),
            vec!["260530_Alpha", "260529_Beta", "Legacy"]
        );
    }
}
