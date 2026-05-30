use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub workspace_dir: String,
    pub keep_leading_number: bool,
    #[serde(default)]
    pub prepend_chapter_title: bool,
    pub tts: TtsSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsSettings {
    pub engine_id: String,
    pub voice_id: String,
    pub rate: i32,
    pub volume: i32,
    pub pitch: i32,
    pub preview_text: String,
    pub engines: Vec<TtsEngineConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsEngineConfig {
    pub id: String,
    pub display_name: String,
    pub kind: TtsEngineKind,
    pub enabled: bool,
    pub endpoint: Option<String>,
    pub api_key: Option<String>,
    pub api_secret: Option<String>,
    pub app_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TtsEngineKind {
    EdgeTts,
    AzureSpeech,
    Xfyun,
    Piper,
}

impl AppSettings {
    pub fn default_with_workspace(workspace_dir: String) -> Self {
        Self {
            workspace_dir,
            keep_leading_number: false,
            prepend_chapter_title: false,
            tts: TtsSettings::default(),
        }
    }
}

impl Default for TtsSettings {
    fn default() -> Self {
        Self {
            engine_id: "edge-tts".to_string(),
            voice_id: "en-US-JennyNeural".to_string(),
            rate: 0,
            volume: 0,
            pitch: 0,
            preview_text: "This is a short preview for ListenPaper.".to_string(),
            engines: vec![
                TtsEngineConfig {
                    id: "edge-tts".to_string(),
                    display_name: "Edge TTS".to_string(),
                    kind: TtsEngineKind::EdgeTts,
                    enabled: true,
                    endpoint: None,
                    api_key: None,
                    api_secret: None,
                    app_id: None,
                },
                TtsEngineConfig {
                    id: "azure-speech".to_string(),
                    display_name: "Azure Speech".to_string(),
                    kind: TtsEngineKind::AzureSpeech,
                    enabled: false,
                    endpoint: None,
                    api_key: None,
                    api_secret: None,
                    app_id: None,
                },
                TtsEngineConfig {
                    id: "xfyun".to_string(),
                    display_name: "讯飞在线语音合成".to_string(),
                    kind: TtsEngineKind::Xfyun,
                    enabled: false,
                    endpoint: None,
                    api_key: None,
                    api_secret: None,
                    app_id: None,
                },
            ],
        }
    }
}
