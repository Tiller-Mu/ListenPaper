use std::path::{Path, PathBuf};

use crate::{
    domain::{ProjectDraft, ProjectSummary},
    error::{AppError, AppResult},
    infra::{
        convert_docx_to_markdown, convert_pdf_to_markdown, copy_original_file,
        create_chapters_draft, create_project_dirs, dated_project_name_from_source, log_info,
        normalize_imported_markdown, open_project, path_to_string, read_settings, scan_projects,
        write_chapters, write_markdown,
    },
};

pub fn scan_history(app: &tauri::AppHandle) -> AppResult<Vec<ProjectSummary>> {
    let settings = read_settings(app)?;
    let projects = scan_projects(Path::new(&settings.workspace_dir))?;
    log_info(
        "project.scan",
        format!(
            "workspace_dir={}; project_count={}",
            settings.workspace_dir,
            projects.len()
        ),
    );
    Ok(projects)
}

pub fn open_existing_project(project_dir: String) -> AppResult<ProjectDraft> {
    log_info("project.open", format!("project_dir={project_dir}"));
    open_project(Path::new(&project_dir))
}

pub async fn import_document(
    app: tauri::AppHandle,
    source_path: String,
) -> AppResult<ProjectDraft> {
    tauri::async_runtime::spawn_blocking(move || import_document_sync(&app, source_path))
        .await
        .map_err(|error| AppError::Join(format!("{error:?}")))?
}

fn import_document_sync(app: &tauri::AppHandle, source_path: String) -> AppResult<ProjectDraft> {
    let source_path = PathBuf::from(source_path);
    if !source_path.is_file() {
        return Err(AppError::InvalidInput(format!(
            "源文件不存在：{}",
            source_path.display()
        )));
    }

    let settings = read_settings(app)?;
    let project_name = dated_project_name_from_source(&source_path)?;
    log_info(
        "project.import.start",
        format!(
            "source_path={}; workspace_dir={}; project_name={project_name}",
            source_path.display(),
            settings.workspace_dir
        ),
    );
    let project_dir = create_project_dirs(Path::new(&settings.workspace_dir), &project_name)?;
    let copied_source = copy_original_file(&source_path, &project_dir)?;
    let markdown = convert_source_to_markdown(&source_path)?;
    write_markdown(&project_dir, &markdown)?;

    let mut draft = create_chapters_draft(
        &source_path,
        project_name,
        &markdown,
        settings.keep_leading_number,
    )?;
    write_chapters(&project_dir, &mut draft)?;

    let mut project = open_project(&project_dir)?;
    project.draft.source_path = path_to_string(&source_path);
    project.draft.source_file_name = copied_source
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or(project.draft.source_file_name);
    log_info(
        "project.import.success",
        format!(
            "project_dir={}; chapter_count={}",
            project.summary.project_dir,
            project.draft.chapters.len()
        ),
    );
    Ok(project)
}

fn convert_source_to_markdown(source_path: &Path) -> AppResult<String> {
    let extension = source_path
        .extension()
        .map(|value| value.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    match extension.as_str() {
        "docx" => Ok(normalize_imported_markdown(&convert_docx_to_markdown(
            source_path,
        )?)),
        "pdf" => convert_pdf_to_markdown(source_path),
        _ => Err(AppError::UnsupportedFileType(extension)),
    }
}
