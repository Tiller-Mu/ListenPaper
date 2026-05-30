use std::{fs, path::Path};

use crate::{
    domain::{ChaptersDraft, ProjectDraft},
    error::AppResult,
    infra::{
        create_chapters_draft_with_metadata, log_info, open_project, project_name_from_source,
        read_chapters, read_settings, write_chapters, write_markdown, MARKDOWN_FILE,
    },
};

use super::project_service::resolve_workspace_project_dir;

pub fn save_draft(project_dir: String, mut draft: ChaptersDraft) -> AppResult<ProjectDraft> {
    let project_dir = Path::new(&project_dir);
    write_chapters(project_dir, &mut draft)?;
    open_project(project_dir)
}

pub fn save_markdown(
    app: &tauri::AppHandle,
    project_dir: String,
    markdown: String,
) -> AppResult<()> {
    let settings = read_settings(app)?;
    let project_dir =
        resolve_workspace_project_dir(Path::new(&settings.workspace_dir), Path::new(&project_dir))?;
    write_markdown(&project_dir, &markdown)
}

pub fn regenerate_draft(
    project_dir: String,
    keep_leading_number: bool,
    prepend_chapter_title: bool,
) -> AppResult<ProjectDraft> {
    let project_dir = Path::new(&project_dir);
    log_info(
        "draft.regenerate.start",
        format!(
            "project_dir={}; keep_leading_number={keep_leading_number}; prepend_chapter_title={prepend_chapter_title}",
            project_dir.display()
        ),
    );
    let existing = read_chapters(project_dir)?;
    let source_path = Path::new(&existing.source_path);
    let markdown = fs::read_to_string(project_dir.join(MARKDOWN_FILE))?;
    let project_name = if !existing.project_name.trim().is_empty() {
        existing.project_name.clone()
    } else if existing.source_path.trim().is_empty() {
        project_dir
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "Untitled".to_string())
    } else {
        project_name_from_source(source_path)?
    };
    let mut draft = create_chapters_draft_with_metadata(
        &existing.source_path,
        existing.source_file_name,
        project_name,
        &markdown,
        keep_leading_number,
        prepend_chapter_title,
    );
    let chapter_count = draft.chapters.len();
    write_chapters(project_dir, &mut draft)?;
    log_info(
        "draft.regenerate.success",
        format!(
            "project_dir={}; chapter_count={chapter_count}",
            project_dir.display()
        ),
    );
    open_project(project_dir)
}
