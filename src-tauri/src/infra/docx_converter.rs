use std::{fs, path::Path};

use crate::error::{AppError, AppResult};

pub fn convert_docx_to_markdown(path: &Path) -> AppResult<String> {
    let bytes = fs::read(path)?;
    let options = dm2xcod::ConvertOptions {
        image_handling: dm2xcod::ImageHandling::Skip,
        ..Default::default()
    };
    let converter = dm2xcod::DocxToMarkdown::new(options);

    converter
        .convert_from_bytes(&bytes)
        .map_err(|error| AppError::Convert(format!("DOCX 转 Markdown 失败：{error}")))
}
