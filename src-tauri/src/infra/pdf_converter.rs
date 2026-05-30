use std::{fs, path::Path};

use crate::error::{AppError, AppResult};

pub fn convert_pdf_to_markdown(path: &Path) -> AppResult<String> {
    let bytes = fs::read(path)?;
    pdf_text_extract::pdf_to_markdown(&bytes)
        .map_err(|error| AppError::Convert(format!("PDF 转 Markdown 失败：{error}")))
}
