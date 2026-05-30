use std::path::Path;

use crate::error::{AppError, AppResult};

pub fn convert_docx_to_markdown(path: &Path) -> AppResult<String> {
    let document = office_oxide::Document::open(path)
        .map_err(|error| AppError::Convert(format!("DOCX 转 Markdown 失败：{error}")))?;

    Ok(document.to_markdown())
}
