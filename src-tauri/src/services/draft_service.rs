use std::{fs, path::Path};

use crate::{
    domain::{ChaptersDraft, ProjectDraft},
    error::AppResult,
    infra::{
        create_chapters_draft, open_project, project_name_from_source, read_chapters,
        write_chapters, CHAPTERS_FILE, MARKDOWN_FILE,
    },
};

pub fn save_draft(project_dir: String, mut draft: ChaptersDraft) -> AppResult<ProjectDraft> {
    let project_dir = Path::new(&project_dir);
    write_chapters(project_dir, &mut draft)?;
    open_project(project_dir)
}

pub fn regenerate_draft(project_dir: String, keep_leading_number: bool) -> AppResult<ProjectDraft> {
    let project_dir = Path::new(&project_dir);
    let markdown = fs::read_to_string(project_dir.join(MARKDOWN_FILE))?;
    let existing = read_chapters(project_dir)?;
    let source_path = Path::new(&existing.source_path);
    let project_name = if existing.project_name.trim().is_empty() {
        project_name_from_source(source_path)?
    } else {
        existing.project_name
    };
    let mut draft =
        create_chapters_draft(source_path, project_name, &markdown, keep_leading_number)?;
    write_chapters(project_dir, &mut draft)?;
    let _ = project_dir.join(CHAPTERS_FILE);
    open_project(project_dir)
}
