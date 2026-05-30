use std::{io, path::PathBuf};

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("输入无效：{0}")]
    InvalidInput(String),
    #[error("不支持的文件类型：{0}")]
    UnsupportedFileType(String),
    #[error("文件系统错误：{0}")]
    Io(#[from] io::Error),
    #[error("JSON 读写错误：{0}")]
    Json(#[from] serde_json::Error),
    #[error("应用目录不可用：{0}")]
    AppDir(String),
    #[error("文档转换失败：{0}")]
    Convert(String),
    #[error("语音合成失败：{0}")]
    Tts(String),
    #[error("项目不存在：{0}")]
    ProjectNotFound(PathBuf),
    #[error("章节不存在：{0}")]
    ChapterNotFound(String),
    #[error("后台任务失败：{0}")]
    Join(String),
}
