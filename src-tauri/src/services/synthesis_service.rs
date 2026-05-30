use std::{fs, path::Path};

use crate::{
    domain::{
        AudioPreview, ChapterDraft, SynthesisInput, SynthesisStatus, TtsSettings, VoiceOption,
    },
    error::{AppError, AppResult},
    infra::{
        list_edge_voices as infra_list_edge_voices, log_error, log_info, open_project,
        read_chapters, read_settings, synthesize_edge, write_chapter_audio, write_chapters,
        AUDIO_DIR,
    },
};

use super::project_service::resolve_workspace_project_dir;

pub async fn list_edge_voices() -> AppResult<Vec<VoiceOption>> {
    let voices = infra_list_edge_voices().await?;
    log_info("tts.list_voices", format!("voice_count={}", voices.len()));
    Ok(voices)
}

pub async fn preview_voice(
    text: String,
    voice_id: String,
    settings: TtsSettings,
) -> AppResult<AudioPreview> {
    log_info(
        "tts.preview.start",
        format!("voice_id={voice_id}; text_chars={}", text.chars().count()),
    );
    let input = SynthesisInput {
        text,
        voice_id,
        rate: settings.rate,
        volume: settings.volume,
        pitch: settings.pitch,
    };
    let output = synthesize_edge(input).await?;
    log_info(
        "tts.preview.success",
        format!(
            "audio_format={}; bytes={}",
            output.audio_format,
            output.audio_bytes.len()
        ),
    );
    Ok(AudioPreview {
        audio_bytes: output.audio_bytes,
        audio_format: output.audio_format,
        extension: output.extension,
    })
}

pub async fn synthesize_chapter(
    project_dir: String,
    chapter_id: String,
    settings: TtsSettings,
) -> AppResult<ChapterDraft> {
    let project_path = Path::new(&project_dir);
    log_info(
        "tts.chapter.start",
        format!("project_dir={project_dir}; chapter_id={chapter_id}"),
    );
    let mut draft = read_chapters(project_path)?;
    let chapter_index = draft
        .chapters
        .iter()
        .position(|chapter| chapter.id == chapter_id)
        .ok_or_else(|| AppError::ChapterNotFound(chapter_id.clone()))?;

    draft.chapters[chapter_index].status = SynthesisStatus::Synthesizing;
    write_chapters(project_path, &mut draft)?;

    let text = draft.chapters[chapter_index].content.clone();
    let title = draft.chapters[chapter_index].title.clone();
    let result = synthesize_edge(SynthesisInput {
        text,
        voice_id: settings.voice_id,
        rate: settings.rate,
        volume: settings.volume,
        pitch: settings.pitch,
    })
    .await;

    let mut draft = read_chapters(project_path)?;
    let chapter = draft
        .chapters
        .get_mut(chapter_index)
        .ok_or_else(|| AppError::ChapterNotFound(chapter_id.clone()))?;

    match result {
        Ok(output) => {
            let audio_path = write_chapter_audio(
                project_path,
                chapter_index,
                &title,
                &output.extension,
                &output.audio_bytes,
            )?;
            chapter.audio_path = Some(audio_path);
            chapter.status = SynthesisStatus::Success;
            log_info(
                "tts.chapter.success",
                format!(
                    "project_dir={project_dir}; chapter_id={chapter_id}; bytes={}",
                    output.audio_bytes.len()
                ),
            );
        }
        Err(error) => {
            chapter.status = SynthesisStatus::Failed;
            write_chapters(project_path, &mut draft)?;
            log_error(
                "tts.chapter.failed",
                format!("project_dir={project_dir}; chapter_id={chapter_id}; error={error}"),
            );
            return Err(error);
        }
    }

    write_chapters(project_path, &mut draft)?;
    let project = open_project(project_path)?;
    project
        .draft
        .chapters
        .into_iter()
        .find(|chapter| chapter.id == chapter_id)
        .ok_or(AppError::ChapterNotFound(chapter_id))
}

pub fn read_chapter_audio(
    app: &tauri::AppHandle,
    project_dir: String,
    chapter_id: String,
) -> AppResult<AudioPreview> {
    let settings = read_settings(app)?;
    let project_path =
        resolve_workspace_project_dir(Path::new(&settings.workspace_dir), Path::new(&project_dir))?;
    let draft = read_chapters(&project_path)?;
    let chapter = draft
        .chapters
        .iter()
        .find(|chapter| chapter.id == chapter_id)
        .ok_or_else(|| AppError::ChapterNotFound(chapter_id.clone()))?;
    let audio_path = chapter
        .audio_path
        .as_deref()
        .filter(|path| !path.trim().is_empty())
        .ok_or_else(|| AppError::InvalidInput("章节还没有合成音频".to_string()))?;

    let audio_file = project_path.join(audio_path);
    let audio_file = audio_file.canonicalize()?;
    let audio_root = project_path.join(AUDIO_DIR).canonicalize()?;
    if !audio_file.starts_with(&audio_root) {
        return Err(AppError::InvalidInput(
            "音频路径不在当前项目 audio 目录下".to_string(),
        ));
    }

    let extension = audio_file
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let audio_format = audio_mime_type(&extension).to_string();
    let audio_bytes = fs::read(&audio_file)?;

    log_info(
        "tts.chapter_audio.read",
        format!(
            "project_dir={}; chapter_id={chapter_id}; bytes={}",
            project_path.display(),
            audio_bytes.len()
        ),
    );

    Ok(AudioPreview {
        audio_bytes,
        audio_format,
        extension,
    })
}

fn audio_mime_type(extension: &str) -> &'static str {
    match extension.trim_start_matches('.') {
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "webm" => "audio/webm",
        _ => "application/octet-stream",
    }
}
