use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceOption {
    pub id: String,
    pub name: String,
    pub locale: String,
    pub gender: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioPreview {
    pub audio_bytes: Vec<u8>,
    pub audio_format: String,
    pub extension: String,
}

#[derive(Debug, Clone)]
pub struct SynthesisInput {
    pub text: String,
    pub voice_id: String,
    pub rate: i32,
    pub volume: i32,
    pub pitch: i32,
}

#[derive(Debug, Clone)]
pub struct SynthesisOutput {
    pub audio_bytes: Vec<u8>,
    pub audio_format: String,
    pub extension: String,
}
