use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use uuid::Uuid;

use crate::{
    domain::{ChapterDraft, ChaptersDraft, SynthesisStatus},
    error::AppResult,
    infra::{markdown_hash, now_string, path_to_string, source_file_name},
};

use std::path::Path;

const MIN_ENGLISH_PARAGRAPH_ASCII_CHARS: usize = 40;
const MAX_ENGLISH_PARAGRAPH_CJK_CHARS: usize = 2;

struct MutableChapter {
    title: String,
    paragraphs: Vec<String>,
}

struct ListContext {
    next_ordered_number: Option<u64>,
    current_ordered_number: Option<u64>,
}

struct ParagraphCandidate {
    ordered_number: Option<u64>,
    text: String,
}

struct CandidateLine {
    ordered_number: Option<u64>,
    text: String,
    starts_new_candidate: bool,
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
    prepend_chapter_title: bool,
) -> AppResult<ChaptersDraft> {
    let source_file_name = source_file_name(source_path)?;
    Ok(create_chapters_draft_with_metadata(
        &path_to_string(source_path),
        source_file_name,
        project_name,
        markdown,
        keep_leading_number,
        prepend_chapter_title,
    ))
}

pub fn create_chapters_draft_with_metadata(
    source_path: &str,
    source_file_name: String,
    project_name: String,
    markdown: &str,
    keep_leading_number: bool,
    prepend_chapter_title: bool,
) -> ChaptersDraft {
    let now = now_string();
    let extraction_markdown = markdown_for_extraction(Path::new(source_path), markdown);
    let chapters = extract_english_chapters_with_options(
        &extraction_markdown,
        keep_leading_number,
        prepend_chapter_title,
        &now,
    );

    ChaptersDraft {
        source_path: source_path.to_string(),
        source_file_name,
        project_name,
        source_markdown_hash: markdown_hash(markdown),
        keep_leading_number,
        updated_at: now,
        chapters,
    }
}

fn markdown_for_extraction(source_path: &Path, markdown: &str) -> String {
    let extension = source_path
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    match extension.as_str() {
        "docx" => normalize_imported_markdown(markdown),
        "pdf" => normalize_pdf_markdown_for_extraction(markdown),
        _ => normalize_manual_markdown_for_extraction(markdown),
    }
}

#[cfg(test)]
pub fn extract_english_chapters(
    markdown: &str,
    keep_leading_number: bool,
    updated_at: &str,
) -> Vec<ChapterDraft> {
    extract_english_chapters_with_options(markdown, keep_leading_number, false, updated_at)
}

pub fn extract_english_chapters_with_options(
    markdown: &str,
    keep_leading_number: bool,
    prepend_chapter_title: bool,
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
            Event::SoftBreak | Event::HardBreak => append_block_text(&mut block, "\n"),
            _ => {}
        }
    }

    chapters
        .into_iter()
        .filter(|chapter| !chapter.paragraphs.is_empty())
        .map(|chapter| {
            let content =
                chapter_content(&chapter.title, &chapter.paragraphs, prepend_chapter_title);
            ChapterDraft {
                id: Uuid::new_v4().to_string(),
                title: chapter.title,
                content,
                collapsed: false,
                audio_path: None,
                status: SynthesisStatus::Idle,
                updated_at: updated_at.to_string(),
            }
        })
        .collect()
}

fn chapter_content(title: &str, paragraphs: &[String], prepend_chapter_title: bool) -> String {
    let content = paragraphs.join("\n\n");
    if !prepend_chapter_title {
        return content;
    }

    let title = title.trim();
    if title.is_empty() {
        return content;
    }

    let title = ensure_sentence_period(title);
    if content.trim().is_empty() {
        title
    } else {
        format!("{title}\n\n{content}")
    }
}

fn ensure_sentence_period(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed
        .chars()
        .last()
        .map(|character| matches!(character, '.' | '!' | '?' | '。' | '！' | '？'))
        .unwrap_or(false)
    {
        trimmed.to_string()
    } else {
        format!("{trimmed}.")
    }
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

    for candidate in paragraph_candidates(paragraph, ordered_number) {
        if !is_english_like_paragraph(&candidate.text) {
            continue;
        }

        let normalized = if keep_leading_number {
            match candidate.ordered_number {
                Some(number) => format!("{number}. {}", candidate.text),
                None => candidate.text,
            }
        } else {
            strip_leading_number_marker(&candidate.text)
        };

        if !normalized.is_empty() {
            if let Some(chapter) = chapters.last_mut() {
                chapter.paragraphs.push(normalized);
            }
        }
    }
}

fn trim_leading_list_marker(line: &str) -> &str {
    let trimmed = line.trim_start();
    let trimmed = trimmed
        .strip_prefix('•')
        .or_else(|| trimmed.strip_prefix('·'))
        .or_else(|| trimmed.strip_prefix('-'))
        .unwrap_or(trimmed)
        .trim_start();

    if let Some(rest) = trimmed.strip_prefix("o ") {
        return rest.trim_start();
    }

    trimmed
}

pub fn normalize_imported_markdown(markdown: &str) -> String {
    let mut normalized = Vec::new();
    let mut saw_top_heading = false;

    for line in split_logical_lines(markdown) {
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

fn normalize_pdf_markdown_for_extraction(markdown: &str) -> String {
    let mut normalized = Vec::new();

    for line in split_logical_lines(markdown) {
        let trimmed = line.trim();
        if is_liteparse_page_header(trimmed) || is_standalone_page_number(trimmed) {
            continue;
        }

        normalized.push(trimmed.to_string());
    }

    collapse_blank_lines(normalized).join("\n")
}

fn normalize_manual_markdown_for_extraction(markdown: &str) -> String {
    let normalized = split_logical_lines(markdown)
        .map(|line| line.trim_start().to_string())
        .collect();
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
    text.replace('*', "").replace("__", "")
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
    let (number, rest) = strip_circled_number_marker_ref(text)?;
    Some((number, rest.to_string()))
}

fn strip_circled_number_marker_ref(text: &str) -> Option<(u32, &str)> {
    let mut chars = text.chars();
    let first = chars.next()?;
    let number = circled_number_value(first)?;
    let rest = chars.as_str().trim();
    if rest.is_empty() {
        None
    } else {
        Some((number, rest))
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
    let trimmed = strip_leading_cjk_label(paragraph.trim()).trim();
    if trimmed.is_empty()
        || is_cjk_wrapped(trimmed)
        || trimmed
            .chars()
            .filter(|character| is_cjk_character(*character))
            .count()
            > MAX_ENGLISH_PARAGRAPH_CJK_CHARS
    {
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
    if ascii_count < MIN_ENGLISH_PARAGRAPH_ASCII_CHARS {
        return false;
    }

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

fn paragraph_candidates(paragraph: &str, ordered_number: Option<u64>) -> Vec<ParagraphCandidate> {
    let mut candidates = Vec::new();
    let mut current: Option<ParagraphCandidate> = None;

    for line in split_logical_lines(paragraph) {
        let Some(candidate) = paragraph_candidate_from_line(line, ordered_number) else {
            if let Some(candidate) = current.take() {
                candidates.push(candidate);
            }
            continue;
        };

        if candidate.starts_new_candidate {
            if let Some(candidate) = current.take() {
                candidates.push(candidate);
            }
        }

        if let Some(current) = &mut current {
            current.text.push(' ');
            current.text.push_str(&candidate.text);
        } else {
            current = Some(ParagraphCandidate {
                ordered_number: candidate.ordered_number,
                text: candidate.text,
            });
        }
    }

    if let Some(candidate) = current {
        candidates.push(candidate);
    }

    candidates
}

fn paragraph_candidate_from_line(line: &str, ordered_number: Option<u64>) -> Option<CandidateLine> {
    let line = normalize_spaces(&clean_inline_markdown_text(&decode_basic_entities(
        &strip_html_tags(line),
    )));
    let starts_with_list_marker = has_leading_list_marker(&line);
    let starts_with_circled_marker = starts_with_circled_number_marker(&line);
    let (line_number, text) = strip_leading_number_marker_with_value(&line);
    let (text, stripped_cjk_label) = strip_leading_cjk_label_with_flag(text);
    let text = text.trim();

    (!text.is_empty()).then(|| CandidateLine {
        ordered_number: line_number.or(ordered_number),
        text: text.to_string(),
        starts_new_candidate: starts_with_list_marker
            || starts_with_circled_marker
            || line_number.is_some()
            || stripped_cjk_label,
    })
}

fn strip_leading_cjk_label(text: &str) -> &str {
    strip_leading_cjk_label_with_flag(text).0
}

fn strip_leading_cjk_label_with_flag(text: &str) -> (&str, bool) {
    let text = trim_leading_list_marker(text);

    for separator in [':', '：'] {
        if let Some(index) = text.find(separator) {
            let label = text[..index].trim();
            let rest = text[index + separator.len_utf8()..].trim_start();
            if !label.is_empty()
                && !rest.is_empty()
                && label.chars().count() <= 8
                && label.chars().any(is_cjk_character)
            {
                return (rest, true);
            }
        }
    }

    (text, false)
}

fn has_leading_list_marker(text: &str) -> bool {
    let trimmed = text.trim_start();
    trimmed.starts_with('•')
        || trimmed.starts_with('·')
        || trimmed.starts_with("- ")
        || trimmed.starts_with("o ")
}

fn starts_with_circled_number_marker(text: &str) -> bool {
    text.trim_start()
        .chars()
        .next()
        .and_then(circled_number_value)
        .is_some()
}

fn strip_leading_number_marker_with_value(text: &str) -> (Option<u64>, &str) {
    let text = text.trim();
    if let Some((number, rest)) = strip_circled_number_marker_ref(text) {
        return (Some(u64::from(number)), rest.trim_start());
    }

    if let Some(rest) = text.strip_prefix('(') {
        if let Some(close_index) = rest.find(')') {
            let number_text = &rest[..close_index];
            let after_marker = rest[close_index + 1..].trim_start();
            if let Ok(number) = number_text.parse::<u64>() {
                return (Some(number), after_marker);
            }
        }
    }

    let mut digit_end = 0;
    for (index, character) in text.char_indices() {
        if !character.is_ascii_digit() {
            break;
        }
        digit_end = index + character.len_utf8();
    }

    if digit_end == 0 {
        return (None, text);
    }

    let number = text[..digit_end].parse::<u64>().ok();
    let rest = text[digit_end..].trim_start();
    let rest = match rest.chars().next() {
        Some('.' | '．' | ')' | '）' | '-' | '－' | '、') => {
            let marker_len = rest.chars().next().map(char::len_utf8).unwrap_or_default();
            rest[marker_len..].trim_start()
        }
        _ => return (None, text),
    };

    if rest
        .chars()
        .next()
        .map(|character| character.is_ascii_alphabetic() || is_cjk_character(character))
        .unwrap_or(false)
    {
        (number, rest)
    } else {
        (None, text)
    }
}

fn split_logical_lines(text: &str) -> impl Iterator<Item = &str> {
    text.split(|character| matches!(character, '\r' | '\n'))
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

1. This is an English paragraph with enough context to become a useful listening unit.

## Chapter 2

This paragraph contains E = mc^2 and explains the idea with enough surrounding English words.
"#;

        let chapters = extract_english_chapters(markdown, false, "now");

        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].title, "Chapter 1");
        assert_eq!(
            chapters[0].content,
            "This is an English paragraph with enough context to become a useful listening unit."
        );
        assert_eq!(chapters[1].title, "Chapter 2");
    }

    #[test]
    fn keeps_leading_number_when_enabled() {
        let markdown =
            "# Chapter\n\n1. Keep this marker because it identifies the original sentence order.";
        let chapters = extract_english_chapters(markdown, true, "now");

        assert_eq!(
            chapters[0].content,
            "1. Keep this marker because it identifies the original sentence order."
        );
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
    fn normalizes_circled_leading_number_when_enabled() {
        let markdown = "⓫ Instead of thinking about the task, use data from similar experiences so your plan stays realistic and useful.";

        let chapters = extract_english_chapters(markdown, true, "now");

        assert_eq!(
            chapters[0].content,
            "11. Instead of thinking about the task, use data from similar experiences so your plan stays realistic and useful."
        );
    }

    #[test]
    fn normalizes_starred_circled_number_when_enabled() {
        let markdown = "**❶**** Researchers asked participants to remember pictures and found that shared attention can improve memory in a social setting.**";

        let chapters = extract_english_chapters(markdown, true, "now");

        assert_eq!(
            chapters[0].content,
            "1. Researchers asked participants to remember pictures and found that shared attention can improve memory in a social setting."
        );
    }

    #[test]
    fn accepts_long_english_paragraph() {
        assert!(is_english_like_paragraph(
            "Accepting yourself means getting clear about how you typically think, feel, and behave, while also understanding why those patterns may have developed."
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
    fn filters_chinese_analysis_with_embedded_english() {
        assert!(!is_english_like_paragraph(
            "结构分析：前半句 Picking up a T-shirt and folding it 动名词短语作主语，后半句 how objects move in three dimensions 作宾语从句。"
        ));
        assert!(!is_english_like_paragraph(
            "宾语：由 and 连接的两个并列成分 stepping out of your comfort zone 和 pushing you to grow beyond your limits；"
        ));
    }

    #[test]
    fn filters_short_analysis_fragments() {
        assert!(!is_english_like_paragraph("Recent studies suggest that..."));
        assert!(!is_english_like_paragraph(
            "Cellerino examined... and found that..."
        ));
    }

    #[test]
    fn extracts_labeled_docx_line_without_translation_or_analysis() {
        let markdown = r#"**25****.**原文：Recent studies suggest that some organs of Greenland sharks may not be easily harmed by aging, while others seem able to handle tissue damage that builds up over time.
翻译：近期研究表明，格陵兰鲨的部分器官不易受衰老影响。
结构分析：
- 主句：Recent studies suggest that...
- 分句1：some organs of Greenland sharks may not be easily harmed by aging（被动语态，核心：器官不受衰老伤害）
"#;

        let chapters = extract_english_chapters(markdown, false, "now");

        assert_eq!(chapters.len(), 1);
        assert_eq!(
            chapters[0].content,
            "Recent studies suggest that some organs of Greenland sharks may not be easily harmed by aging, while others seem able to handle tissue damage that builds up over time."
        );
    }

    #[test]
    fn extracts_starred_circled_line_by_newline_boundary() {
        let markdown = r#"**❶**** Researchers asked participants to remember pictures and found that when people believed another person was looking at the same picture and doing the same task, they remembered the picture better.**
- **翻译**：研究者让参与者记住图片，发现当人们相信另一个人也在看同一张图片并做相同任务时，他们对图片的记忆更好。
"#;

        let chapters = extract_english_chapters(markdown, false, "now");

        assert_eq!(chapters.len(), 1);
        assert_eq!(
            chapters[0].content,
            "Researchers asked participants to remember pictures and found that when people believed another person was looking at the same picture and doing the same task, they remembered the picture better."
        );
    }

    #[test]
    fn does_not_merge_analysis_line_with_next_english_line() {
        let markdown = r#"结构分析：主句 Researchers asked... and found [that 宾语从句]。that宾从中含when时间状语从句，when从句中嵌套believed (that) another person was looking...宾语从句。they remembered the picture better是that宾从的主句部分。
❷** The results showed that people were more accurate when they thought they were working together with a partner, but (people were) faster when they thought they were competing with that partner.**
"#;

        let chapters = extract_english_chapters(markdown, false, "now");

        assert_eq!(chapters.len(), 1);
        assert_eq!(
            chapters[0].content,
            "The results showed that people were more accurate when they thought they were working together with a partner, but (people were) faster when they thought they were competing with that partner."
        );
    }

    #[test]
    fn creates_draft_from_raw_docx_markdown_without_rewriting_source_hash() {
        let markdown = r#"<strong>一、东城一模 </strong>

<strong>C篇（Joint Attention 共同注意） </strong>

<strong>❶ Researchers asked participants to remember pictures because the study examined how attention changes memory in a shared social setting.</strong>"#;

        let draft = create_chapters_draft(
            Path::new("paper.docx"),
            "paper".to_string(),
            markdown,
            false,
            false,
        )
        .unwrap();

        assert_eq!(draft.source_markdown_hash, markdown_hash(markdown));
        assert_eq!(draft.chapters.len(), 1);
        assert_eq!(draft.chapters[0].title, "C篇（Joint Attention 共同注意）");
        assert!(draft.chapters[0]
            .content
            .contains("Researchers asked participants to remember pictures"));
    }

    #[test]
    fn creates_manual_draft_without_source_path() {
        let markdown = "Manual notes can contain an English paragraph that should be extracted when the user runs analysis.";

        let draft = create_chapters_draft_with_metadata(
            "",
            "Manual Notes".to_string(),
            "260530_Manual_Notes".to_string(),
            markdown,
            false,
            false,
        );

        assert_eq!(draft.source_path, "");
        assert_eq!(draft.source_file_name, "Manual Notes");
        assert_eq!(draft.project_name, "260530_Manual_Notes");
        assert_eq!(draft.chapters.len(), 1);
    }

    #[test]
    fn prepends_chapter_title_to_generated_draft_content_when_enabled() {
        let markdown = "## Introduction\n\nThis chapter explains the background and gives enough English context for listening practice.";

        let draft = create_chapters_draft_with_metadata(
            "",
            "Manual Notes".to_string(),
            "260530_Manual_Notes".to_string(),
            markdown,
            false,
            true,
        );

        assert_eq!(
            draft.chapters[0].content,
            "Introduction.\n\nThis chapter explains the background and gives enough English context for listening practice."
        );
    }

    #[test]
    fn extracts_wrapped_manual_markdown_after_deindenting_source() {
        let markdown = r#"## 一、东城一模

 ### C 篇（Joint Attention 共同注意）

    ❶ Researchers asked participants to remember pictures and found that when
    people believed another person was looking at the same picture and doing the
    same task, they remembered the picture better.

    •   翻译：研究者让参与者记住图片，发现当人们相信另一个人也在看同一张图片并
        做相同任务时，他们对图片的记忆更好。
    •   结构分析：主句 Researchers asked... and found [that 宾语从句]。that 宾
        从中含 when 时间状语从句，when 从句中嵌套 believed (that) another person
        was looking...宾语从句。they remembered the picture better 是 that 宾从
        的主句部分。

    ❷ The results showed that people were more accurate when they thought they
    were working together with a partner, but (people were) faster when they thought
    they were competing with that partner.

    •   翻译：结果显示，当人们以为自己在与合作者共同工作时更准确，但以为在与对
        方竞争时（完成任务的）速度更快。
    •   结构分析：The results showed + that 宾从。宾从为 people were more accurate
        [when...], but (were) faster [when...]——两个 when 各引导时间状语从句，
        内嵌 they thought (that)...作 when 从句的宾语。

    ❸ It is important to understand whether online interactions with others
    influence people's attention.

    •   翻译：去了解线上与他人的互动是否影响人们的注意力是很重要的。
    •   结构分析：It（形式主语）is important（系表）to understand whether...
        （真正主语，whether 引导宾语从句）。"#;

        let draft = create_chapters_draft_with_metadata(
            "",
            "Manual Notes".to_string(),
            "260531_Manual_Notes".to_string(),
            markdown,
            false,
            false,
        );

        assert_eq!(draft.chapters.len(), 1);
        assert_eq!(draft.chapters[0].title, "C 篇（Joint Attention 共同注意）");
        assert_eq!(
            draft.chapters[0].content,
            "Researchers asked participants to remember pictures and found that when people believed another person was looking at the same picture and doing the same task, they remembered the picture better.\n\nThe results showed that people were more accurate when they thought they were working together with a partner, but (people were) faster when they thought they were competing with that partner.\n\nIt is important to understand whether online interactions with others influence people's attention."
        );
    }

    #[test]
    fn prepares_pdf_text_for_extraction_without_changing_converter_output() {
        let markdown = "    ❶ Researchers asked participants to remember pictures because the study examined how attention changes memory.\n\n        1\n\n--- Page 2 ---";

        let extraction_markdown = markdown_for_extraction(Path::new("paper.pdf"), markdown);

        assert!(extraction_markdown.starts_with("❶ Researchers asked participants"));
        assert!(!extraction_markdown.contains("        1"));
        assert!(!extraction_markdown.contains("--- Page 2 ---"));
        assert!(markdown.contains("    ❶"));
        assert!(markdown.contains("--- Page 2 ---"));
    }

    #[test]
    fn strips_any_short_cjk_label_before_english_candidate() {
        let markdown = "例句：Changing personality features actually means stepping out of your comfort zone and pushing you to grow beyond your limits, like bravely voicing your ideas in discussions.";

        let chapters = extract_english_chapters(markdown, false, "now");

        assert_eq!(
            chapters[0].content,
            "Changing personality features actually means stepping out of your comfort zone and pushing you to grow beyond your limits, like bravely voicing your ideas in discussions."
        );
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

<strong>❿ What has happened? Most likely, you pictured yourself writing the message and sending it quickly.</strong>

<strong>二、西城一模 </strong>

<strong>D篇（Planning Fallacy 规划谬误） </strong>

<strong>⓫ Instead of thinking about the task, use data from similar experiences so your plan stays realistic and useful.</strong>"#;

        let normalized = normalize_imported_markdown(markdown);

        assert!(normalized.contains("# 一、东城一模"));
        assert!(normalized.contains("# 二、西城一模"));
        assert!(normalized.contains(
            "10. What has happened? Most likely, you pictured yourself writing the message and sending it quickly."
        ));
        assert!(normalized
            .contains("Instead of thinking about the task, use data from similar experiences"));

        let chapters = extract_english_chapters(&normalized, false, "now");

        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].title, "C篇（Joint Attention 共同注意）");
        assert_eq!(chapters[1].title, "D篇（Planning Fallacy 规划谬误）");
    }
}
