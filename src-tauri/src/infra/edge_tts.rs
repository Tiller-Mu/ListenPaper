use crate::{
    domain::{SynthesisInput, SynthesisOutput, VoiceOption},
    error::{AppError, AppResult},
};

pub async fn list_edge_voices() -> AppResult<Vec<VoiceOption>> {
    let voices = msedge_tts::voice::get_voices_list_async()
        .await
        .map_err(|error| AppError::Tts(format!("获取 Edge 音色失败：{error}")))?;

    Ok(voices
        .into_iter()
        .filter(|voice| is_supported_voice_locale(voice.locale.as_deref()))
        .map(|voice| VoiceOption {
            id: voice
                .short_name
                .clone()
                .unwrap_or_else(|| voice.name.clone()),
            name: voice.friendly_name.unwrap_or_else(|| voice.name.clone()),
            locale: voice.locale.unwrap_or_else(|| "unknown".to_string()),
            gender: voice.gender,
        })
        .collect())
}

fn is_supported_voice_locale(locale: Option<&str>) -> bool {
    locale
        .map(|value| {
            let lower = value.to_ascii_lowercase();
            lower.starts_with("en-") || lower.starts_with("zh-")
        })
        .unwrap_or(false)
}

pub async fn synthesize_edge(input: SynthesisInput) -> AppResult<SynthesisOutput> {
    let mut config = speech_config_for_voice(&input.voice_id).await?;
    config.rate = input.rate;
    config.volume = input.volume;
    config.pitch = input.pitch;

    let mut client = msedge_tts::tts::client::connect_async()
        .await
        .map_err(|error| AppError::Tts(format!("连接 Edge TTS 失败：{error}")))?;
    let audio = client
        .synthesize(&input.text, &config)
        .await
        .map_err(|error| AppError::Tts(format!("Edge TTS 合成失败：{error}")))?;

    let audio_format = audio.audio_format;
    let extension = extension_from_format(&audio_format).to_string();

    Ok(SynthesisOutput {
        audio_bytes: audio.audio_bytes,
        audio_format,
        extension,
    })
}

async fn speech_config_for_voice(voice_id: &str) -> AppResult<msedge_tts::tts::SpeechConfig> {
    let voices = msedge_tts::voice::get_voices_list_async()
        .await
        .map_err(|error| AppError::Tts(format!("获取 Edge 音色失败：{error}")))?;

    if let Some(voice) = voices.iter().find(|voice| {
        voice.name == voice_id
            || voice
                .short_name
                .as_deref()
                .map(|short_name| short_name == voice_id)
                .unwrap_or(false)
    }) {
        return Ok(msedge_tts::tts::SpeechConfig::from(voice));
    }

    Ok(msedge_tts::tts::SpeechConfig {
        voice_name: voice_id.to_string(),
        audio_format: "audio-24khz-48kbitrate-mono-mp3".to_string(),
        pitch: 0,
        rate: 0,
        volume: 0,
    })
}

fn extension_from_format(format: &str) -> &'static str {
    let lower = format.to_ascii_lowercase();
    if lower.contains("wav") {
        "wav"
    } else if lower.contains("ogg") {
        "ogg"
    } else {
        "mp3"
    }
}
