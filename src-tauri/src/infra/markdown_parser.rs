use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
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

struct ListContext {
    next_ordered_number: Option<u64>,
    current_ordered_number: Option<u64>,
}

enum MarkdownBlock {
    Heading {
        level: HeadingLevel,
        text: String,
    },
    Paragraph {
        ordered_number: Option<u64>,
        text: String,
    },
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
    let mut block: Option<MarkdownBlock> = None;
    let mut list_stack: Vec<ListContext> = Vec::new();

    for event in Parser::new_ext(markdown, markdown_options()) {
        match event {
            Event::Start(Tag::Heading { level, .. }) if is_supported_heading(level) => {
                block = Some(MarkdownBlock::Heading {
                    level,
                    text: String::new(),
                });
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some(MarkdownBlock::Heading { level, text }) = block.take() {
                    flush_heading(&mut chapters, level, &text);
                }
            }
            Event::Start(Tag::Paragraph) => {
                start_paragraph_block(&mut block, active_ordered_number(&list_stack));
            }
            Event::End(TagEnd::Paragraph) => {
                if let Some(MarkdownBlock::Paragraph {
                    ordered_number,
                    text,
                }) = block.take()
                {
                    flush_parsed_paragraph(
                        &mut chapters,
                        ordered_number,
                        &text,
                        keep_leading_number,
                    );
                }
            }
            Event::Start(Tag::List(start)) => {
                list_stack.push(ListContext {
                    next_ordered_number: start,
                    current_ordered_number: None,
                });
            }
            Event::End(TagEnd::List(_)) => {
                list_stack.pop();
            }
            Event::Start(Tag::Item) => {
                start_list_item(&mut list_stack);
                start_paragraph_block(&mut block, active_ordered_number(&list_stack));
            }
            Event::End(TagEnd::Item) => {
                if let Some(MarkdownBlock::Paragraph {
                    ordered_number,
                    text,
                }) = block.take()
                {
                    flush_parsed_paragraph(
                        &mut chapters,
                        ordered_number,
                        &text,
                        keep_leading_number,
                    );
                }
                end_list_item(&mut list_stack);
            }
            Event::Text(text)
            | Event::Code(text)
            | Event::InlineMath(text)
            | Event::DisplayMath(text) => append_block_text(&mut block, &text),
            Event::Html(html) | Event::InlineHtml(html) => {
                append_block_text(&mut block, &strip_html_tags(&html));
            }
            Event::SoftBreak | Event::HardBreak => append_block_text(&mut block, " "),
            _ => {}
        }
    }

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

fn markdown_options() -> Options {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_MATH);
    options
}

fn is_supported_heading(level: HeadingLevel) -> bool {
    matches!(
        level,
        HeadingLevel::H1 | HeadingLevel::H2 | HeadingLevel::H3
    )
}

fn active_ordered_number(list_stack: &[ListContext]) -> Option<u64> {
    list_stack
        .iter()
        .rev()
        .find_map(|context| context.current_ordered_number)
}

fn start_list_item(list_stack: &mut [ListContext]) {
    if let Some(context) = list_stack.last_mut() {
        if let Some(number) = context.next_ordered_number {
            context.current_ordered_number = Some(number);
            context.next_ordered_number = Some(number + 1);
        }
    }
}

fn start_paragraph_block(block: &mut Option<MarkdownBlock>, ordered_number: Option<u64>) {
    if matches!(block, Some(MarkdownBlock::Paragraph { text, .. }) if text.is_empty()) {
        return;
    }

    *block = Some(MarkdownBlock::Paragraph {
        ordered_number,
        text: String::new(),
    });
}

fn end_list_item(list_stack: &mut [ListContext]) {
    if let Some(context) = list_stack.last_mut() {
        context.current_ordered_number = None;
    }
}

fn append_block_text(block: &mut Option<MarkdownBlock>, text: &str) {
    let target = match block {
        Some(MarkdownBlock::Heading { text: target, .. })
        | Some(MarkdownBlock::Paragraph { text: target, .. }) => target,
        None => return,
    };

    target.push_str(text);
}

fn flush_heading(chapters: &mut Vec<MutableChapter>, level: HeadingLevel, title: &str) {
    if !is_supported_heading(level) {
        return;
    }

    let title = normalize_spaces(title);
    if title.is_empty() {
        return;
    }

    if chapters.len() == 1 && chapters[0].title == "Untitled" && chapters[0].paragraphs.is_empty() {
        chapters.clear();
    }

    chapters.push(MutableChapter {
        title,
        paragraphs: Vec::new(),
    });
}

fn flush_parsed_paragraph(
    chapters: &mut Vec<MutableChapter>,
    ordered_number: Option<u64>,
    paragraph: &str,
    keep_leading_number: bool,
) {
    if chapters.is_empty() {
        chapters.push(MutableChapter {
            title: "Untitled".to_string(),
            paragraphs: Vec::new(),
        });
    }

    let paragraph = normalize_spaces(paragraph);
    if !is_english_like_paragraph(&paragraph) {
        return;
    }

    let normalized = if keep_leading_number {
        match ordered_number {
            Some(number) => format!("{number}. {paragraph}"),
            None => paragraph,
        }
    } else {
        strip_leading_number_marker(&paragraph)
    };

    if !normalized.is_empty() {
        if let Some(chapter) = chapters.last_mut() {
            chapter.paragraphs.push(normalized);
        }
    }
}

pub fn normalize_imported_markdown(markdown: &str) -> String {
    let mut normalized = Vec::new();
    let mut saw_top_heading = false;

    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            normalized.push(String::new());
            continue;
        }

        if let Some((level, title)) = parse_heading_parts(trimmed) {
            normalized.push(format!(
                "{} {}",
                "#".repeat(level),
                clean_inline_markdown_text(title)
            ));
            continue;
        }

        let plain = clean_inline_markdown_text(&decode_basic_entities(&strip_html_tags(trimmed)));
        let plain = normalize_spaces(&plain);

        if plain.is_empty() {
            normalized.push(String::new());
            continue;
        }

        if let Some((number, rest)) = strip_circled_number_marker(&plain) {
            normalized.push(format!("{number}. {rest}"));
            continue;
        }

        if let Some(bullet) = strip_bullet_marker(&plain) {
            normalized.push(format!("- {bullet}"));
            continue;
        }

        if is_bold_only_line(trimmed) && contains_cjk(&plain) {
            let level = if looks_like_top_heading(&plain) {
                saw_top_heading = true;
                "#"
            } else if saw_top_heading {
                "##"
            } else {
                "##"
            };
            normalized.push(format!("{level} {plain}"));
            continue;
        }

        normalized.push(html_inline_to_markdown(trimmed));
    }

    collapse_blank_lines(normalized).join("\n")
}

fn parse_heading_parts(line: &str) -> Option<(usize, &str)> {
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
    (!title.is_empty()).then_some((marker_count, title))
}

fn clean_inline_markdown_text(text: &str) -> String {
    text.replace("**", "").replace("__", "")
}

fn is_bold_only_line(line: &str) -> bool {
    let trimmed = line.trim();
    let lower = trimmed.to_ascii_lowercase();

    (lower.starts_with("<strong>")
        && lower.ends_with("</strong>")
        && lower.matches("<strong>").count() == 1
        && lower.matches("</strong>").count() == 1)
        || (lower.starts_with("<b>")
            && lower.ends_with("</b>")
            && lower.matches("<b>").count() == 1
            && lower.matches("</b>").count() == 1)
}

fn looks_like_top_heading(text: &str) -> bool {
    text.chars()
        .next()
        .map(|character| {
            matches!(
                character,
                '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十'
            )
        })
        .unwrap_or(false)
}

fn strip_circled_number_marker(text: &str) -> Option<(u32, String)> {
    let mut chars = text.chars();
    let first = chars.next()?;
    let number = circled_number_value(first)?;
    let rest = chars.as_str().trim();
    if rest.is_empty() {
        None
    } else {
        Some((number, rest.to_string()))
    }
}

fn circled_number_value(character: char) -> Option<u32> {
    match character {
        '❶'..='❿' => Some(character as u32 - '❶' as u32 + 1),
        '①'..='⑳' => Some(character as u32 - '①' as u32 + 1),
        '⓫'..='⓴' => Some(character as u32 - '⓫' as u32 + 11),
        '㉑'..='㉟' => Some(character as u32 - '㉑' as u32 + 21),
        _ => None,
    }
}

fn strip_bullet_marker(text: &str) -> Option<String> {
    let rest = text
        .strip_prefix('')
        .or_else(|| text.strip_prefix('•'))
        .or_else(|| text.strip_prefix('·'))?;
    let rest = rest.trim();
    (!rest.is_empty()).then(|| rest.to_string())
}

fn html_inline_to_markdown(line: &str) -> String {
    let mut output = decode_basic_entities(line);
    output = replace_tag_pair(&output, "strong", "**", "**");
    output = replace_tag_pair(&output, "b", "**", "**");
    output = replace_tag_pair(&output, "em", "*", "*");
    output = replace_tag_pair(&output, "i", "*", "*");
    normalize_spaces(&strip_unknown_html_tags(&output))
}

fn replace_tag_pair(input: &str, tag: &str, open: &str, close: &str) -> String {
    let mut output = input.to_string();
    for source in [
        format!("<{tag}>"),
        format!("<{tag} >"),
        format!("<{}>", tag.to_ascii_uppercase()),
    ] {
        output = output.replace(&source, open);
    }
    for source in [
        format!("</{tag}>"),
        format!("</{}>", tag.to_ascii_uppercase()),
    ] {
        output = output.replace(&source, close);
    }
    output
}

fn strip_html_tags(line: &str) -> String {
    strip_unknown_html_tags(line)
}

fn strip_unknown_html_tags(line: &str) -> String {
    let mut output = String::new();
    let mut in_tag = false;

    for character in line.chars() {
        match character {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => output.push(character),
            _ => {}
        }
    }

    output
}

fn decode_basic_entities(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
}

fn normalize_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn is_english_like_paragraph(paragraph: &str) -> bool {
    let trimmed = paragraph.trim();
    if trimmed.is_empty() || is_cjk_wrapped(trimmed) {
        return false;
    }

    let meaningful_chars: Vec<char> = trimmed
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    if meaningful_chars.is_empty()
        || !meaningful_chars
            .iter()
            .any(|character| character.is_ascii_alphabetic())
    {
        return false;
    }

    let ascii_count = meaningful_chars
        .iter()
        .filter(|character| character.is_ascii())
        .count();

    ascii_count * 4 > meaningful_chars.len() * 3
}

fn is_cjk_character(character: char) -> bool {
    matches!(
        character,
        '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
    )
}

fn contains_cjk(text: &str) -> bool {
    text.chars().any(is_cjk_character)
}

fn is_cjk_wrapped(text: &str) -> bool {
    let first = boundary_text_char(text.chars());
    let last = boundary_text_char(text.chars().rev());

    matches!((first, last), (Some(first), Some(last)) if is_cjk_character(first) && is_cjk_character(last))
}

fn boundary_text_char<I>(mut chars: I) -> Option<char>
where
    I: Iterator<Item = char>,
{
    chars.find(|character| {
        character.is_ascii_alphanumeric()
            || is_cjk_character(*character)
            || circled_number_value(*character).is_some()
    })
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

pub fn strip_leading_number_marker(paragraph: &str) -> String {
    let trimmed = paragraph.trim();

    if let Some((_, rest)) = strip_circled_number_marker(trimmed) {
        return rest.trim_start().to_string();
    }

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
    fn accepts_circled_leading_number_without_requiring_it_in_output() {
        let markdown = "❶ Researchers asked participants to remember pictures.";

        let chapters = extract_english_chapters(markdown, false, "now");

        assert_eq!(
            chapters[0].content,
            "Researchers asked participants to remember pictures."
        );
    }

    #[test]
    fn keeps_circled_leading_number_when_enabled() {
        let markdown = "⓫ Instead of thinking about the task, use data.";

        let chapters = extract_english_chapters(markdown, true, "now");

        assert_eq!(
            chapters[0].content,
            "⓫ Instead of thinking about the task, use data."
        );
    }

    #[test]
    fn accepts_english_paragraph_with_chinese_source_prefix() {
        assert!(is_english_like_paragraph(
            "原文：Accepting yourself means getting clear about how you typically think, feel, and behave, while also understanding why those patterns may have developed."
        ));
    }

    #[test]
    fn filters_short_english_inside_chinese_paragraph() {
        assert!(!is_english_like_paragraph(
            "这是一段中文说明，only a short English phrase。"
        ));
    }

    #[test]
    fn filters_english_wrapped_by_chinese_boundaries() {
        assert!(!is_english_like_paragraph(
            "中文 Accepting yourself means getting clear about how you typically think, feel, and behave, while also understanding why those patterns may have developed 中文"
        ));
    }

    #[test]
    fn strips_parenthesized_marker() {
        assert_eq!(strip_leading_number_marker("(1) Hello."), "Hello.");
    }

    #[test]
    fn extracts_commonmark_headings_and_strong_list_items() {
        let markdown = r#"## **一、东城一模**

### **C篇（Joint Attention 共同注意）**

1. **Researchers asked participants to remember pictures.**

- **翻译**：研究者让参与者记住图片。

2. **The results showed that people were more accurate.**
"#;

        let chapters = extract_english_chapters(markdown, false, "now");

        assert_eq!(chapters.len(), 1);
        assert_eq!(chapters[0].title, "C篇（Joint Attention 共同注意）");
        assert_eq!(
            chapters[0].content,
            "Researchers asked participants to remember pictures.\n\nThe results showed that people were more accurate."
        );
    }

    #[test]
    fn normalizes_html_like_docx_export() {
        let markdown = r#"<strong>一、东城一模 </strong>

<strong>C篇（Joint Attention 共同注意） </strong>

<strong>❶ Researchers asked participants to remember pictures.</strong>

 <strong>翻译</strong>：研究者让参与者记住图片。

<strong>❷ The results showed that people were more accurate.</strong>"#;

        let normalized = normalize_imported_markdown(markdown);

        assert!(normalized.contains("# 一、东城一模"));
        assert!(normalized.contains("## C篇（Joint Attention 共同注意）"));
        assert!(normalized.contains("1. Researchers asked participants to remember pictures."));
        assert!(normalized.contains("- 翻译：研究者让参与者记住图片。"));

        let chapters = extract_english_chapters(&normalized, false, "now");
        assert_eq!(chapters.len(), 1);
        assert_eq!(chapters[0].title, "C篇（Joint Attention 共同注意）");
        assert!(chapters[0]
            .content
            .contains("Researchers asked participants to remember pictures."));
        assert!(chapters[0]
            .content
            .contains("The results showed that people were more accurate."));
    }

    #[test]
    fn normalizes_multiple_top_level_sections_and_large_circled_numbers() {
        let markdown = r#"<strong>一、东城一模 </strong>

<strong>C篇（Joint Attention 共同注意） </strong>

<strong>❿ What has happened?</strong>

<strong>二、西城一模 </strong>

<strong>D篇（Planning Fallacy 规划谬误） </strong>

<strong>⓫ Instead of thinking about the task, use data.</strong>"#;

        let normalized = normalize_imported_markdown(markdown);

        assert!(normalized.contains("# 一、东城一模"));
        assert!(normalized.contains("# 二、西城一模"));
        assert!(normalized.contains("10. What has happened?"));
        assert!(normalized.contains("11. Instead of thinking about the task, use data."));

        let chapters = extract_english_chapters(&normalized, false, "now");

        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].title, "C篇（Joint Attention 共同注意）");
        assert_eq!(chapters[1].title, "D篇（Planning Fallacy 规划谬误）");
    }
}
