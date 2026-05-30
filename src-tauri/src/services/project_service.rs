use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{
    domain::{ChaptersDraft, ProjectDraft, ProjectSummary},
    error::{AppError, AppResult},
    infra::{
        convert_docx_to_markdown, convert_pdf_to_markdown, copy_original_file,
        create_chapters_draft, create_chapters_draft_with_metadata, create_project_dirs,
        dated_project_name_from_source, dated_project_name_from_title, log_info, open_project,
        path_to_string, project_name_from_source, read_chapters, read_settings, scan_projects,
        write_chapters, write_markdown, CHAPTERS_FILE, MARKDOWN_FILE, ORIGINAL_DIR,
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

pub fn create_blank_project(app: &tauri::AppHandle, title: String) -> AppResult<ProjectDraft> {
    let title = title.trim();
    if title.is_empty() {
        return Err(AppError::InvalidInput("标题不能为空".to_string()));
    }

    let settings = read_settings(app)?;
    let project_name = dated_project_name_from_title(title)?;
    log_info(
        "project.blank.create.start",
        format!(
            "workspace_dir={}; project_name={project_name}",
            settings.workspace_dir
        ),
    );

    let project_dir = create_project_dirs(Path::new(&settings.workspace_dir), &project_name)?;
    let markdown = "";
    write_markdown(&project_dir, markdown)?;
    let mut draft = create_chapters_draft_with_metadata(
        "",
        title.to_string(),
        project_name,
        markdown,
        settings.keep_leading_number,
        settings.prepend_chapter_title,
    );
    write_chapters(&project_dir, &mut draft)?;

    let project = open_project(&project_dir)?;
    log_info(
        "project.blank.create.success",
        format!("project_dir={}", project.summary.project_dir),
    );
    Ok(project)
}

pub fn delete_project(app: &tauri::AppHandle, project_dir: String) -> AppResult<()> {
    let settings = read_settings(app)?;
    let target =
        resolve_workspace_project_dir(Path::new(&settings.workspace_dir), Path::new(&project_dir))?;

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

pub async fn reextract_project(
    app: tauri::AppHandle,
    project_dir: String,
    keep_leading_number: bool,
    prepend_chapter_title: bool,
) -> AppResult<ProjectDraft> {
    tauri::async_runtime::spawn_blocking(move || {
        reextract_project_sync(
            &app,
            project_dir,
            keep_leading_number,
            prepend_chapter_title,
        )
    })
    .await
    .map_err(|error| AppError::Join(format!("{error:?}")))?
}

fn reextract_project_sync(
    app: &tauri::AppHandle,
    project_dir: String,
    keep_leading_number: bool,
    prepend_chapter_title: bool,
) -> AppResult<ProjectDraft> {
    let settings = read_settings(app)?;
    let project_dir =
        resolve_workspace_project_dir(Path::new(&settings.workspace_dir), Path::new(&project_dir))?;
    let existing = read_chapters(&project_dir)?;
    let source_path = resolve_project_source_path(&project_dir, &existing)?;

    log_info(
        "project.reextract.start",
        format!(
            "workspace_dir={}; project_dir={}; source_path={}; keep_leading_number={keep_leading_number}; prepend_chapter_title={prepend_chapter_title}",
            settings.workspace_dir,
            project_dir.display(),
            source_path.display()
        ),
    );

    let markdown = convert_source_to_markdown(&source_path)?;
    let project_name = if existing.project_name.trim().is_empty() {
        project_name_from_source(&source_path)?
    } else {
        existing.project_name.clone()
    };
    let mut draft = create_chapters_draft(
        &source_path,
        project_name,
        &markdown,
        keep_leading_number,
        prepend_chapter_title,
    )?;
    let chapter_count = draft.chapters.len();
    write_markdown(&project_dir, &markdown)?;
    write_chapters(&project_dir, &mut draft)?;

    log_info(
        "project.reextract.success",
        format!(
            "project_dir={}; source_path={}; chapter_count={chapter_count}",
            project_dir.display(),
            source_path.display()
        ),
    );

    open_project(&project_dir)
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
        settings.prepend_chapter_title,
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
        "docx" => convert_docx_to_markdown(source_path),
        "pdf" => convert_pdf_to_markdown(source_path),
        _ => Err(AppError::UnsupportedFileType(extension)),
    }
}

pub(crate) fn resolve_workspace_project_dir(
    workspace_dir: &Path,
    project_dir: &Path,
) -> AppResult<PathBuf> {
    if !project_dir.is_dir() {
        return Err(AppError::ProjectNotFound(project_dir.to_path_buf()));
    }

    let workspace_dir = workspace_dir.canonicalize()?;
    let project_dir = project_dir.canonicalize()?;

    if project_dir == workspace_dir {
        return Err(AppError::InvalidInput("不能操作工作区根目录".to_string()));
    }

    if project_dir.parent() != Some(workspace_dir.as_path()) {
        return Err(AppError::InvalidInput(
            "只能操作当前工作区下的项目目录".to_string(),
        ));
    }

    if !project_dir.join(MARKDOWN_FILE).is_file() || !project_dir.join(CHAPTERS_FILE).is_file() {
        return Err(AppError::InvalidInput(
            "目标不是有效的 ListenPaper 项目目录".to_string(),
        ));
    }

    Ok(project_dir)
}

fn resolve_project_source_path(project_dir: &Path, existing: &ChaptersDraft) -> AppResult<PathBuf> {
    let source_path = PathBuf::from(&existing.source_path);
    if source_path.is_file() {
        return Ok(source_path);
    }

    let copied_source_path = project_dir
        .join(ORIGINAL_DIR)
        .join(existing.source_file_name.trim());
    if copied_source_path.is_file() {
        return Ok(copied_source_path);
    }

    Err(AppError::InvalidInput(format!(
        "原始文件不存在：{}；项目副本也不存在：{}",
        source_path.display(),
        copied_source_path.display()
    )))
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
            resolve_workspace_project_dir(&workspace, &project_dir).expect("resolve project dir");

        assert_eq!(resolved, project_dir.canonicalize().expect("canonicalize"));
        fs::remove_dir_all(workspace).expect("cleanup");
    }

    #[test]
    fn rejects_workspace_root_for_delete() {
        let workspace = test_workspace();
        fs::create_dir_all(&workspace).expect("create workspace");

        let error = resolve_workspace_project_dir(&workspace, &workspace).expect_err("reject root");

        assert!(error.to_string().contains("不能操作工作区根目录"));
        fs::remove_dir_all(workspace).expect("cleanup");
    }

    #[test]
    fn rejects_nested_project_dir_for_delete() {
        let workspace = test_workspace();
        let nested_parent = workspace.join("260530_Alpha");
        fs::create_dir_all(&nested_parent).expect("create nested parent");
        let nested_project = create_project(&nested_parent, "nested");

        let error =
            resolve_workspace_project_dir(&workspace, &nested_project).expect_err("reject nested");

        assert!(error.to_string().contains("只能操作当前工作区下的项目目录"));
        fs::remove_dir_all(workspace).expect("cleanup");
    }

    #[test]
    fn resolves_copied_original_when_source_path_is_missing() {
        let workspace = test_workspace();
        let project_dir = create_project(&workspace, "260530_Alpha");
        let original_dir = project_dir.join(ORIGINAL_DIR);
        fs::create_dir_all(&original_dir).expect("create original dir");
        let copied_source_path = original_dir.join("Alpha.pdf");
        fs::File::create(&copied_source_path)
            .expect("create copied source")
            .write_all(b"%PDF")
            .expect("write copied source");
        let draft = ChaptersDraft {
            source_path: workspace.join("missing.pdf").to_string_lossy().to_string(),
            source_file_name: "Alpha.pdf".to_string(),
            project_name: "260530_Alpha".to_string(),
            source_markdown_hash: "hash".to_string(),
            keep_leading_number: false,
            updated_at: "2026-05-30T00:00:00Z".to_string(),
            chapters: Vec::new(),
        };

        let resolved =
            resolve_project_source_path(&project_dir, &draft).expect("resolve copied source");

        assert_eq!(resolved, copied_source_path);
        fs::remove_dir_all(workspace).expect("cleanup");
    }
}
