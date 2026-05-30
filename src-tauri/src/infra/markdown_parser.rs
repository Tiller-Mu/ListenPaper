use uuid::Uuid;

use crate::{
    domain::{ChapterDraft, ChaptersDraft, SynthesisStatus},
    error::AppResult,
    infra::{markdown_hash, now_string, source_file_name},
};

use std::path::Path;

struct MutableChapter {
    title: String,
    paragraphs: Vec<String>,
}

pub fn create_chapters_draft(
    source_path: &Path,
    project_name: String,
    markdown: &str,
    keep_leading_number: bool,
) -> AppResult<ChaptersDraft> {
    let now = now_string();
    let chapters = extract_english_chapters(markdown, keep_leading_number, &now);

    Ok(ChaptersDraft {
        source_path: source_path.to_string_lossy().to_string(),
        source_file_name: source_file_name(source_path)?,
        project_name,
        source_markdown_hash: markdown_hash(markdown),
        keep_leading_number,
        updated_at: now,
        chapters,
    })
}

pub fn extract_english_chapters(
    markdown: &str,
    keep_leading_number: bool,
    updated_at: &str,
) -> Vec<ChapterDraft> {
    let mut chapters = vec![MutableChapter {
        title: "Untitled".to_string(),
        paragraphs: Vec::new(),
    }];
    let mut pending_lines: Vec<String> = Vec::new();

    for line in markdown.lines() {
        let trimmed = line.trim();

        if let Some(title) = parse_heading(trimmed) {
            flush_paragraph(&mut chapters, &mut pending_lines, keep_leading_number);

            if chapters.len() == 1
                && chapters[0].title == "Untitled"
                && chapters[0].paragraphs.is_empty()
            {
                chapters.clear();
            }

            chapters.push(MutableChapter {
                title: title.to_string(),
                paragraphs: Vec::new(),
            });
            continue;
        }

        if trimmed.is_empty() {
            flush_paragraph(&mut chapters, &mut pending_lines, keep_leading_number);
        } else {
            pending_lines.push(trimmed.to_string());
        }
    }

    flush_paragraph(&mut chapters, &mut pending_lines, keep_leading_number);

    chapters
        .into_iter()
        .filter(|chapter| !chapter.paragraphs.is_empty())
        .map(|chapter| ChapterDraft {
            id: Uuid::new_v4().to_string(),
            title: chapter.title,
            content: chapter.paragraphs.join("\n\n"),
            collapsed: false,
            audio_path: None,
            status: SynthesisStatus::Idle,
            updated_at: updated_at.to_string(),
        })
        .collect()
}

fn flush_paragraph(
    chapters: &mut Vec<MutableChapter>,
    pending_lines: &mut Vec<String>,
    keep_leading_number: bool,
) {
    if pending_lines.is_empty() {
        return;
    }

    if chapters.is_empty() {
        chapters.push(MutableChapter {
            title: "Untitled".to_string(),
            paragraphs: Vec::new(),
        });
    }

    let paragraph = pending_lines.join(" ");
    pending_lines.clear();

    if !is_english_like_paragraph(&paragraph) {
        return;
    }

    let normalized = if keep_leading_number {
        paragraph.trim().to_string()
    } else {
        strip_leading_number_marker(&paragraph)
    };

    if !normalized.is_empty() {
        if let Some(chapter) = chapters.last_mut() {
            chapter.paragraphs.push(normalized);
        }
    }
}

fn parse_heading(line: &str) -> Option<&str> {
    let marker_count = line
        .chars()
        .take_while(|character| *character == '#')
        .count();
    if !(1..=3).contains(&marker_count) {
        return None;
    }

    let rest = &line[marker_count..];
    if !rest.starts_with(' ') {
        return None;
    }

    let title = rest.trim();
    (!title.is_empty()).then_some(title)
}

pub fn is_english_like_paragraph(paragraph: &str) -> bool {
    let trimmed = paragraph.trim();
    if trimmed.is_empty()
        || !trimmed
            .chars()
            .any(|character| character.is_ascii_alphabetic())
    {
        return false;
    }

    trimmed.chars().all(is_allowed_english_paragraph_char)
}

fn is_allowed_english_paragraph_char(character: char) -> bool {
    if is_cjk_character(character) {
        return false;
    }

    character.is_ascii_alphanumeric()
        || character.is_ascii_punctuation()
        || character.is_whitespace()
        || is_common_formula_or_typographic_symbol(character)
        || is_greek_formula_letter(character)
}

fn is_cjk_character(character: char) -> bool {
    matches!(
        character,
        '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
    )
}

fn is_common_formula_or_typographic_symbol(character: char) -> bool {
    matches!(
        character,
        '“' | '”'
            | '‘'
            | '’'
            | '–'
            | '—'
            | '−'
            | '×'
            | '÷'
            | '≤'
            | '≥'
            | '≈'
            | '≠'
            | '±'
            | '√'
            | '∞'
            | '∑'
            | '∏'
            | '∫'
            | '→'
            | '←'
            | '↑'
            | '↓'
            | '°'
    )
}

fn is_greek_formula_letter(character: char) -> bool {
    matches!(character, '\u{0370}'..='\u{03FF}')
}

pub fn strip_leading_number_marker(paragraph: &str) -> String {
    let trimmed = paragraph.trim();

    if let Some(rest) = strip_parenthesized_number(trimmed) {
        return rest.trim_start().to_string();
    }

    if let Some(rest) = strip_plain_number_marker(trimmed) {
        return rest.trim_start().to_string();
    }

    trimmed.to_string()
}

fn strip_parenthesized_number(text: &str) -> Option<&str> {
    let rest = text.strip_prefix('(')?;
    let close_index = rest.find(')')?;
    let marker = &rest[..close_index];

    if marker.is_empty() || !marker.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }

    let after_marker = &rest[close_index + 1..];
    after_marker
        .starts_with(char::is_whitespace)
        .then_some(after_marker)
}

fn strip_plain_number_marker(text: &str) -> Option<&str> {
    let mut end = 0;
    let mut saw_digit = false;
    let mut saw_separator = false;

    for (index, character) in text.char_indices() {
        if character.is_ascii_digit() {
            saw_digit = true;
            end = index + character.len_utf8();
            continue;
        }

        if saw_digit && matches!(character, '.' | '-') {
            saw_separator = true;
            end = index + character.len_utf8();
            continue;
        }

        break;
    }

    if !saw_digit {
        return None;
    }

    let rest = &text[end..];

    if let Some(after_marker) = rest.strip_prefix(')') {
        return after_marker
            .starts_with(char::is_whitespace)
            .then_some(after_marker);
    }

    if saw_separator && rest.starts_with(char::is_whitespace) {
        return Some(rest);
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_english_paragraphs_by_markdown_heading() {
        let markdown = r#"# Chapter 1

这是中文段落。

1. This is an English paragraph.

## Chapter 2

This paragraph contains E = mc^2.
"#;

        let chapters = extract_english_chapters(markdown, false, "now");

        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].title, "Chapter 1");
        assert_eq!(chapters[0].content, "This is an English paragraph.");
        assert_eq!(chapters[1].title, "Chapter 2");
    }

    #[test]
    fn keeps_leading_number_when_enabled() {
        let markdown = "# Chapter\n\n1. Keep this marker.";
        let chapters = extract_english_chapters(markdown, true, "now");

        assert_eq!(chapters[0].content, "1. Keep this marker.");
    }

    #[test]
    fn filters_chinese_paragraph() {
        assert!(!is_english_like_paragraph("This paragraph 包含中文."));
    }

    #[test]
    fn strips_parenthesized_marker() {
        assert_eq!(strip_leading_number_marker("(1) Hello."), "Hello.");
    }
}
