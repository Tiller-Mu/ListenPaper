use std::{fs, path::Path};

use crate::{
    domain::{ChaptersDraft, ProjectDraft},
    error::AppResult,
    infra::{
        create_chapters_draft, log_info, normalize_imported_markdown, open_project,
        project_name_from_source, read_chapters, write_chapters, MARKDOWN_FILE,
    },
};

pub fn save_draft(project_dir: String, mut draft: ChaptersDraft) -> AppResult<ProjectDraft> {
    let project_dir = Path::new(&project_dir);
    write_chapters(project_dir, &mut draft)?;
    open_project(project_dir)
}

pub fn regenerate_draft(project_dir: String, keep_leading_number: bool) -> AppResult<ProjectDraft> {
    let project_dir = Path::new(&project_dir);
    log_info(
        "draft.regenerate.start",
        format!(
            "project_dir={}; keep_leading_number={keep_leading_number}",
            project_dir.display()
        ),
    );
    let existing = read_chapters(project_dir)?;
    let source_path = Path::new(&existing.source_path);
    let stored_markdown = fs::read_to_string(project_dir.join(MARKDOWN_FILE))?;
    let markdown = if is_docx_source(source_path) {
        normalize_imported_markdown(&stored_markdown)
    } else {
        stored_markdown
    };
    let project_name = if existing.project_name.trim().is_empty() {
        project_name_from_source(source_path)?
    } else {
        existing.project_name.clone()
    };
    let mut draft =
        create_chapters_draft(source_path, project_name, &markdown, keep_leading_number)?;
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

fn is_docx_source(source_path: &Path) -> bool {
    source_path
        .extension()
        .map(|extension| extension.to_string_lossy().eq_ignore_ascii_case("docx"))
        .unwrap_or(false)
}
