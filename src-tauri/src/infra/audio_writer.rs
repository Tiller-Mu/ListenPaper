use std::{fs, path::Path};

use crate::{
    error::AppResult,
    infra::{safe_audio_file_name, AUDIO_DIR},
};

pub fn write_chapter_audio(
    project_dir: &Path,
    chapter_index: usize,
    title: &str,
    extension: &str,
    audio_bytes: &[u8],
) -> AppResult<String> {
    let audio_dir = project_dir.join(AUDIO_DIR);
    fs::create_dir_all(&audio_dir)?;
    let mut file_name = safe_audio_file_name(chapter_index, title, extension);
    let mut path = audio_dir.join(&file_name);
    let mut suffix = 2;

    while path.exists() {
        let stem = file_name
            .trim_end_matches(&format!(".{}", extension.trim_start_matches('.')))
            .to_string();
        file_name = format!("{}_{}.{}", stem, suffix, extension.trim_start_matches('.'));
        path = audio_dir.join(&file_name);
        suffix += 1;
    }

    fs::write(&path, audio_bytes)?;
    Ok(format!("{AUDIO_DIR}/{file_name}"))
}
