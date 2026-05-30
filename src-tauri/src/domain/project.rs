use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub project_dir: String,
    pub project_name: String,
    pub source_file_name: String,
    pub source_path: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDraft {
    pub summary: ProjectSummary,
    pub markdown: String,
    pub draft: ChaptersDraft,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChaptersDraft {
    pub source_path: String,
    pub source_file_name: String,
    pub project_name: String,
    pub source_markdown_hash: String,
    pub keep_leading_number: bool,
    pub updated_at: String,
    pub chapters: Vec<ChapterDraft>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterDraft {
    pub id: String,
    pub title: String,
    pub content: String,
    pub collapsed: bool,
    pub audio_path: Option<String>,
    pub status: SynthesisStatus,
    pub updated_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SynthesisStatus {
    Idle,
    Queued,
    Synthesizing,
    Success,
    Failed,
}

impl Default for SynthesisStatus {
    fn default() -> Self {
        Self::Idle
    }
}

impl ChaptersDraft {
    pub fn summary(&self, project_dir: String) -> ProjectSummary {
        ProjectSummary {
            project_dir,
            project_name: self.project_name.clone(),
            source_file_name: self.source_file_name.clone(),
            source_path: self.source_path.clone(),
            updated_at: self.updated_at.clone(),
        }
    }

    pub fn reset_transient_statuses(&mut self) {
        for chapter in &mut self.chapters {
            if matches!(
                chapter.status,
                SynthesisStatus::Queued | SynthesisStatus::Synthesizing
            ) {
                chapter.status = SynthesisStatus::Idle;
            }
        }
    }
}
