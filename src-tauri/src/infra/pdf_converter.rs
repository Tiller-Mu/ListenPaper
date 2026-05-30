use std::{
    env,
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
};

use crate::error::{AppError, AppResult};
use liteparse::{LiteParse, LiteParseConfig, OutputFormat};

pub fn convert_pdf_to_markdown(path: &Path) -> AppResult<String> {
    configure_pdfium_library_path();

    let parser = LiteParse::new(pdf_parse_config());
    let source_path = path.to_string_lossy().to_string();

    let result = catch_unwind(AssertUnwindSafe(|| {
        tauri::async_runtime::block_on(parser.parse(&source_path))
    }))
    .map_err(|error| {
        AppError::Convert(format!(
            "PDFium 加载失败：{}",
            panic_payload_to_string(error)
        ))
    })?;

    result
        .map(|result| result.text)
        .map_err(|error| AppError::Convert(format!("PDF 转 Markdown 失败：{error}")))
}

fn pdf_parse_config() -> LiteParseConfig {
    LiteParseConfig {
        ocr_enabled: false,
        output_format: OutputFormat::Text,
        quiet: true,
        ..LiteParseConfig::default()
    }
}

fn configure_pdfium_library_path() {
    if env::var_os("PDFIUM_LIB_PATH").is_some() {
        return;
    }

    for directory in pdfium_candidate_dirs() {
        if directory.join("pdfium.dll").is_file() {
            env::set_var("PDFIUM_LIB_PATH", directory);
            return;
        }
    }
}

fn pdfium_candidate_dirs() -> Vec<PathBuf> {
    let mut directories = Vec::new();

    if let Ok(executable) = env::current_exe() {
        if let Some(directory) = executable.parent() {
            directories.push(directory.to_path_buf());
        }
    }

    directories.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../lib/pdfium/bin"));
    directories
}

fn panic_payload_to_string(error: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = error.downcast_ref::<String>() {
        return message.clone();
    }

    if let Some(message) = error.downcast_ref::<&str>() {
        return message.to_string();
    }

    "未知错误".to_string()
}
