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
        .map(|result| normalize_pdf_text_to_markdown(&result.text))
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

fn normalize_pdf_text_to_markdown(text: &str) -> String {
    let mut normalized = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if is_liteparse_page_header(trimmed) || is_standalone_page_number(trimmed) {
            continue;
        }

        normalized.push(trimmed.to_string());
    }

    collapse_blank_lines(normalized).join("\n")
}

fn is_liteparse_page_header(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("--- Page ") else {
        return false;
    };
    let Some(page_number) = rest.strip_suffix(" ---") else {
        return false;
    };

    !page_number.is_empty()
        && page_number
            .chars()
            .all(|character| character.is_ascii_digit())
}

fn is_standalone_page_number(line: &str) -> bool {
    !line.is_empty() && line.len() <= 4 && line.chars().all(|character| character.is_ascii_digit())
}

fn collapse_blank_lines(lines: Vec<String>) -> Vec<String> {
    let mut collapsed = Vec::new();
    let mut previous_blank = false;

    for line in lines {
        let is_blank = line.trim().is_empty();
        if is_blank && previous_blank {
            continue;
        }
        previous_blank = is_blank;
        collapsed.push(line);
    }

    while collapsed
        .last()
        .map(|line| line.trim().is_empty())
        .unwrap_or(false)
    {
        collapsed.pop();
    }

    collapsed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_pdf_text_without_turning_paragraphs_into_code_blocks() {
        let normalized = normalize_pdf_text_to_markdown(
            "    ❶ Researchers asked participants\n    to remember pictures.\n\n        1\n\n• 翻译：中文",
        );

        assert!(normalized.starts_with("❶ Researchers asked participants"));
        assert!(normalized.contains("to remember pictures."));
        assert!(!normalized.contains("\n        1\n"));
        assert!(!normalized.contains("    ❶"));
    }

    #[test]
    fn removes_liteparse_page_headers() {
        let normalized = normalize_pdf_text_to_markdown("--- Page 1 ---\nHello.\n--- Page 2 ---");

        assert_eq!(normalized, "Hello.");
    }
}
