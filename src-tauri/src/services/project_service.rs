use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{
    domain::{ProjectDraft, ProjectSummary},
    error::{AppError, AppResult},
    infra::{
        convert_docx_to_markdown, convert_pdf_to_markdown, copy_original_file,
        create_chapters_draft, create_project_dirs, dated_project_name_from_source, log_info,
        normalize_imported_markdown, open_project, path_to_string, read_settings, scan_projects,
        write_chapters, write_markdown, CHAPTERS_FILE, MARKDOWN_FILE,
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

pub fn delete_project(app: &tauri::AppHandle, project_dir: String) -> AppResult<()> {
    let settings = read_settings(app)?;
    let target =
        resolve_deletable_project_dir(Path::new(&settings.workspace_dir), Path::new(&project_dir))?;

    log_info(
        "project.delete.start",
        format!(
            "workspace_dir={}; project_dir={}",
            settings.workspace_dir,
            target.display()
        ),
    );
    fs::remove_dir_all(&target)?;
    log_info(
        "project.delete.success",
        format!("project_dir={}", target.display()),
    );
    Ok(())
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

fn resolve_deletable_project_dir(workspace_dir: &Path, project_dir: &Path) -> AppResult<PathBuf> {
    if !project_dir.is_dir() {
        return Err(AppError::ProjectNotFound(project_dir.to_path_buf()));
    }

    let workspace_dir = workspace_dir.canonicalize()?;
    let project_dir = project_dir.canonicalize()?;

    if project_dir == workspace_dir {
        return Err(AppError::InvalidInput("不能删除工作区根目录".to_string()));
    }

    if project_dir.parent() != Some(workspace_dir.as_path()) {
        return Err(AppError::InvalidInput(
            "只能删除当前工作区下的项目目录".to_string(),
        ));
    }

    if !project_dir.join(MARKDOWN_FILE).is_file() || !project_dir.join(CHAPTERS_FILE).is_file() {
        return Err(AppError::InvalidInput(
            "目标不是有效的 ListenPaper 项目目录".to_string(),
        ));
    }

    Ok(project_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn test_workspace() -> PathBuf {
        std::env::temp_dir().join(format!("listenpaper-delete-test-{}", uuid::Uuid::new_v4()))
    }

    fn create_project(workspace: &Path, name: &str) -> PathBuf {
        let project_dir = workspace.join(name);
        fs::create_dir_all(&project_dir).expect("create project dir");
        fs::File::create(project_dir.join(MARKDOWN_FILE))
            .expect("create markdown")
            .write_all(b"# Title")
            .expect("write markdown");
        fs::File::create(project_dir.join(CHAPTERS_FILE))
            .expect("create chapters")
            .write_all(b"{}")
            .expect("write chapters");
        project_dir
    }

    #[test]
    fn resolves_direct_project_under_workspace_for_delete() {
        let workspace = test_workspace();
        fs::create_dir_all(&workspace).expect("create workspace");
        let project_dir = create_project(&workspace, "260530_Alpha");

        let resolved =
            resolve_deletable_project_dir(&workspace, &project_dir).expect("resolve project dir");

        assert_eq!(resolved, project_dir.canonicalize().expect("canonicalize"));
        fs::remove_dir_all(workspace).expect("cleanup");
    }

    #[test]
    fn rejects_workspace_root_for_delete() {
        let workspace = test_workspace();
        fs::create_dir_all(&workspace).expect("create workspace");

        let error = resolve_deletable_project_dir(&workspace, &workspace).expect_err("reject root");

        assert!(error.to_string().contains("不能删除工作区根目录"));
        fs::remove_dir_all(workspace).expect("cleanup");
    }

    #[test]
    fn rejects_nested_project_dir_for_delete() {
        let workspace = test_workspace();
        let nested_parent = workspace.join("260530_Alpha");
        fs::create_dir_all(&nested_parent).expect("create nested parent");
        let nested_project = create_project(&nested_parent, "nested");

        let error =
            resolve_deletable_project_dir(&workspace, &nested_project).expect_err("reject nested");

        assert!(error.to_string().contains("只能删除当前工作区下的项目目录"));
        fs::remove_dir_all(workspace).expect("cleanup");
    }
}
