//! A small Markdown parser: headings, paragraphs, lists, quotes, code,
//! rules, emphasis, inline code and links. Enough for the pages the reader
//! shows and for local Markdown files.

use crate::url::resolve_url;
use crate::videos::{decode_audio_ref, decode_video_ref};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub text: String,
    pub url: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Video,
    Audio,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Media {
    pub kind: MediaKind,
    pub url: String,
    pub label: String,
    /// The page link wrapping this image, if any.
    pub link: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub link: Option<usize>,
    pub media: Option<usize>,
    pub media_kind: Option<MediaKind>,
    pub media_inline_image: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inline {
    pub text: String,
    pub style: Style,
}

#[derive(Clone, Debug)]
pub enum Block {
    Heading {
        level: u8,
        spans: Vec<Inline>,
    },
    Paragraph(Vec<Inline>),
    ListItem {
        marker: String,
        depth: u8,
        spans: Vec<Inline>,
    },
    Quote(Vec<Inline>),
    Code(String),
    Table {
        header: bool,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    Rule,
}

#[derive(Clone, Debug, Default)]
pub struct Doc {
    pub title: Option<String>,
    pub blocks: Vec<Block>,
    pub links: Vec<Link>,
    pub media: Vec<Media>,
}

impl Doc {
    /// The readable page as plain text, without Markdown syntax or URLs.
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        let mut push = |text: String| {
            let text = text.trim();
            if text.is_empty() {
                return;
            }
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            out.push_str(text);
        };
        for block in &self.blocks {
            match block {
                Block::Heading { spans, .. } | Block::Paragraph(spans) | Block::Quote(spans) => {
                    let text: String = spans.iter().map(|s| s.text.as_str()).collect();
                    push(text);
                }
                Block::ListItem { marker, spans, .. } => {
                    let text: String = spans.iter().map(|s| s.text.as_str()).collect();
                    push(format!("{marker} {text}"));
                }
                Block::Code(code) => push(code.clone()),
                Block::Table { rows, .. } => {
                    for row in rows {
                        let text = row
                            .iter()
                            .map(|cell| cell.iter().map(|s| s.text.as_str()).collect::<String>())
                            .collect::<Vec<_>>()
                            .join(" · ");
                        push(text);
                    }
                }
                Block::Rule => {}
            }
        }
        out
    }

    /// Plain text of all blocks, for checking whether anything was read.
    pub fn is_empty(&self) -> bool {
        self.blocks.iter().all(|b| match b {
            Block::Rule => true,
            Block::Code(s) => s.trim().is_empty(),
            Block::Table { rows, .. } => rows
                .iter()
                .flatten()
                .flatten()
                .all(|s| s.text.trim().is_empty()),
            Block::Heading { spans, .. }
            | Block::Paragraph(spans)
            | Block::ListItem { spans, .. }
            | Block::Quote(spans) => spans.iter().all(|s| s.text.trim().is_empty()),
        })
    }
}

/// Parses Markdown. `base` resolves relative links.
pub fn parse_markdown(src: &str, base: Option<&str>) -> Doc {
    let mut doc = Doc::default();
    let lines: Vec<&str> = src.lines().collect();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }
        if is_edit_link_line(trimmed) {
            i += 1;
            continue;
        }
        if let Some(fence) = fence_of(trimmed) {
            i += 1;
            let mut code = String::new();
            while i < lines.len() {
                let l = lines[i];
                if l.trim_start().starts_with(fence) && l.trim().len() >= 3 {
                    i += 1;
                    break;
                }
                code.push_str(l);
                code.push('\n');
                i += 1;
            }
            doc.blocks
                .push(Block::Code(code.trim_end_matches('\n').to_string()));
            continue;
        }
        if let Some((level, rest)) = heading_of(trimmed) {
            let text = rest.trim_end().trim_end_matches('#').trim_end();
            let spans = parse_inline(text, base, &mut doc.links, &mut doc.media);
            if level == 1 && doc.title.is_none() {
                let t = spans
                    .iter()
                    .map(|s| s.text.as_str())
                    .collect::<String>()
                    .trim()
                    .to_string();
                if !t.is_empty() {
                    doc.title = Some(t);
                }
            }
            doc.blocks.push(Block::Heading { level, spans });
            i += 1;
            continue;
        }
        if is_rule(trimmed) {
            doc.blocks.push(Block::Rule);
            i += 1;
            continue;
        }
        if trimmed.starts_with('>') {
            let mut text = String::new();
            let mut paragraphs: Vec<String> = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('>') {
                let l = lines[i].trim_start();
                let l = l.strip_prefix('>').unwrap_or(l);
                let l = l.strip_prefix(' ').unwrap_or(l);
                let l = l.trim();
                if l.is_empty() {
                    if !text.trim().is_empty() {
                        paragraphs.push(std::mem::take(&mut text));
                    }
                } else {
                    if !text.is_empty() {
                        text.push(' ');
                    }
                    text.push_str(l);
                }
                i += 1;
            }
            if !text.trim().is_empty() {
                paragraphs.push(text);
            }
            for para in paragraphs {
                let spans = parse_inline(&para, base, &mut doc.links, &mut doc.media);
                doc.blocks.push(Block::Quote(spans));
            }
            continue;
        }
        if let Some((depth, marker, rest)) = list_of(line) {
            let spans = parse_inline(rest.trim(), base, &mut doc.links, &mut doc.media);
            doc.blocks.push(Block::ListItem {
                marker,
                depth,
                spans,
            });
            i += 1;
            continue;
        }
        if let Some(first_cells) = table_row(trimmed) {
            let mut raw_rows = vec![first_cells];
            let mut j = i + 1;
            let header = j < lines.len() && table_separator(lines[j].trim(), raw_rows[0].len());
            if header {
                j += 1;
            }
            while j < lines.len() {
                let Some(cells) = table_row(lines[j].trim()) else {
                    break;
                };
                raw_rows.push(cells);
                j += 1;
            }
            let cols = raw_rows.iter().map(Vec::len).max().unwrap_or(0);
            let rows: Vec<Vec<Vec<Inline>>> = raw_rows
                .into_iter()
                .map(|mut row| {
                    row.resize(cols, String::new());
                    row.into_iter()
                        .map(|cell| parse_inline(&cell, base, &mut doc.links, &mut doc.media))
                        .collect()
                })
                .collect();
            doc.blocks.push(Block::Table { header, rows });
            i = j;
            continue;
        }
        let mut text = String::new();
        while i < lines.len() {
            let l = lines[i];
            let t = l.trim();
            if t.is_empty()
                || fence_of(t).is_some()
                || heading_of(t).is_some()
                || is_rule(t)
                || t.starts_with('>')
                || list_of(l).is_some()
            {
                break;
            }
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(t);
            i += 1;
            // Markdown's hard line break (two trailing spaces) starts a new
            // block. Listing pages such as Hacker News use it between rows.
            if l.ends_with("  ") {
                break;
            }
        }
        if !text.is_empty() {
            let spans = parse_inline(&text, base, &mut doc.links, &mut doc.media);
            doc.blocks.push(Block::Paragraph(spans));
        }
    }
    doc
}

fn table_row(line: &str) -> Option<Vec<String>> {
    let line = line.trim();
    if !line.starts_with('|') || !line.ends_with('|') || line.len() < 2 {
        return None;
    }
    let inner = &line[1..line.len() - 1];
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                cur.push(next);
            }
        } else if c == '|' {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    cells.push(cur.trim().to_string());
    Some(cells)
}

fn table_separator(line: &str, cols: usize) -> bool {
    let Some(cells) = table_row(line) else {
        return false;
    };
    if cells.len() != cols || cells.is_empty() {
        return false;
    }
    cells.iter().all(|c| {
        let c = c.trim();
        let c = c.strip_prefix(':').unwrap_or(c);
        let c = c.strip_suffix(':').unwrap_or(c);
        !c.is_empty() && c.chars().all(|ch| ch == '-')
    })
}

fn fence_of(s: &str) -> Option<&'static str> {
    if s.starts_with("```") {
        Some("```")
    } else if s.starts_with("~~~") {
        Some("~~~")
    } else {
        None
    }
}

fn heading_of(s: &str) -> Option<(u8, &str)> {
    let n = s.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&n) {
        return None;
    }
    let rest = &s[n..];
    if !rest.is_empty() && !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    Some((n as u8, rest.trim_start()))
}

fn is_rule(s: &str) -> bool {
    let mut ch = None;
    let mut count = 0usize;
    for c in s.chars() {
        if c == ' ' || c == '\t' {
            continue;
        }
        if !matches!(c, '-' | '*' | '_') {
            return false;
        }
        if let Some(prev) = ch {
            if prev != c {
                return false;
            }
        } else {
            ch = Some(c);
        }
        count += 1;
    }
    count >= 3
}

fn list_of(line: &str) -> Option<(u8, String, &str)> {
    let spaces = line
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count();
    let depth = ((spaces / 2).min(6)) as u8;
    let rest = &line[spaces..];
    for mark in ["- ", "* ", "+ ", "• "] {
        if let Some(after) = rest.strip_prefix(mark) {
            return Some((depth, "•".to_string(), after));
        }
    }
    let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 {
        let after = &rest[digits..];
        if let Some(after) = after
            .strip_prefix("\\. ")
            .or_else(|| after.strip_prefix(". "))
            .or_else(|| after.strip_prefix(") "))
        {
            return Some((depth, format!("{}.", &rest[..digits]), after));
        }
    }
    None
}

fn parse_inline(
    src: &str,
    base: Option<&str>,
    links: &mut Vec<Link>,
    media: &mut Vec<Media>,
) -> Vec<Inline> {
    parse_styled(src, base, links, media, Style::default())
}

fn push_span(out: &mut Vec<Inline>, text: &str, style: &Style) {
    if text.is_empty() && style.media.is_none() {
        return;
    }
    if let Some(last) = out.last_mut()
        && last.style == *style
    {
        last.text.push_str(text);
        return;
    }
    out.push(Inline {
        text: text.to_string(),
        style: style.clone(),
    });
}

fn inside_link_label(src: &str, pos: usize) -> bool {
    let b = src.as_bytes();
    let mut i = 0usize;
    while i < pos && i < b.len() {
        if b[i] == b'\\' {
            i += 2;
            continue;
        }
        if b[i] == b'['
            && let Some(close) = matching_bracket(src, i)
            && pos < close
            && src.get(close + 1..close + 2) == Some("(")
        {
            return true;
        }
        i += 1;
    }
    false
}

fn parse_styled(
    src: &str,
    base: Option<&str>,
    links: &mut Vec<Link>,
    media: &mut Vec<Media>,
    base_style: Style,
) -> Vec<Inline> {
    let mut out = Vec::new();
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut text = String::new();
    while i < bytes.len() {
        let ch = src[i..].chars().next().unwrap_or('\0');
        match ch {
            '\\' => {
                let next_i = i + ch.len_utf8();
                if let Some(next) = src[next_i..].chars().next() {
                    text.push(next);
                    i = next_i + next.len_utf8();
                } else {
                    text.push('\\');
                    i += 1;
                }
            }
            '`' => {
                let start = i + 1;
                if let Some(rel) = src[start..].find('`') {
                    let end = start + rel;
                    push_span(&mut out, &text, &base_style);
                    text.clear();
                    let mut style = base_style.clone();
                    style.code = true;
                    push_span(&mut out, &src[start..end], &style);
                    i = end + 1;
                } else {
                    text.push('`');
                    i += 1;
                }
            }
            '*' | '_' => {
                if ch == '_' {
                    let prev = src[..i].chars().next_back();
                    let next = src[i + 1..].chars().next();
                    if prev.is_some_and(char::is_alphanumeric)
                        && next.is_some_and(char::is_alphanumeric)
                    {
                        text.push('_');
                        i += 1;
                        continue;
                    }
                }
                let dbl = if ch == '*' { "**" } else { "__" };
                let after = i + 1;
                if src[after..].starts_with(&dbl[1..]) {
                    let inner_start = i + 2;
                    let mut search = inner_start;
                    let mut bold_end = None;
                    while let Some(rel) = src[search..].find(dbl) {
                        let inner_end = search + rel;
                        if inner_end > inner_start && !inside_link_label(src, inner_end) {
                            bold_end = Some(inner_end);
                            break;
                        }
                        search = inner_end + dbl.len();
                    }
                    if let Some(inner_end) = bold_end {
                        push_span(&mut out, &text, &base_style);
                        text.clear();
                        let mut style = base_style.clone();
                        style.bold = true;
                        let inner =
                            parse_styled(&src[inner_start..inner_end], base, links, media, style);
                        out.extend(inner);
                        i = inner_end + 2;
                        continue;
                    }
                    if src[after..].starts_with(&dbl[1..]) {
                        i = after + 1;
                        continue;
                    }
                }
                let single = ch.to_string();
                let mut search = after;
                let mut italic_end = None;
                while let Some(rel) = src[search..].find(&single) {
                    let inner_end = search + rel;
                    if inner_end > after && !inside_link_label(src, inner_end) {
                        italic_end = Some(inner_end);
                        break;
                    }
                    search = inner_end + single.len();
                }
                if let Some(inner_end) = italic_end {
                    push_span(&mut out, &text, &base_style);
                    text.clear();
                    let mut style = base_style.clone();
                    style.italic = true;
                    let inner = parse_styled(&src[after..inner_end], base, links, media, style);
                    out.extend(inner);
                    i = inner_end + 1;
                    continue;
                }
                text.push(ch);
                i += ch.len_utf8();
            }
            '!' if src[i + 1..].starts_with('[') => {
                if let Some(end) = image_end(src, i) {
                    let close = matching_bracket(src, i + 1).unwrap_or(i + 1);
                    let label = clean_label(&src[i + 2..close]);
                    let raw = link_url(&src[close + 2..end - 1]);
                    let resolved = match base {
                        Some(b) => resolve_url(b, &raw),
                        None => {
                            if raw.starts_with("http://") || raw.starts_with("https://") {
                                Some(raw.clone())
                            } else {
                                None
                            }
                        }
                    };
                    if let Some(url) = resolved {
                        push_span(&mut out, &text, &base_style);
                        text.clear();
                        let inline_icon = is_ico_url(&url);
                        let id = media.len();
                        media.push(Media {
                            kind: MediaKind::Image,
                            url,
                            label: label.clone(),
                            link: None,
                        });
                        let mut style = base_style.clone();
                        style.media = Some(id);
                        style.media_kind = Some(MediaKind::Image);
                        style.media_inline_image = inline_icon;
                        if inline_icon {
                            push_span(&mut out, "", &style);
                        } else {
                            push_span(&mut out, &label, &style);
                        }
                    } else if !label.is_empty() {
                        text.push_str(&label);
                    }
                    i = end;
                } else {
                    text.push('!');
                    i += 1;
                }
            }
            '[' => {
                if let Some(close) = matching_bracket(src, i)
                    && src.get(close + 1..close + 2) == Some("(")
                    && let Some(end) = matching_paren(src, close + 1)
                {
                    let label = &src[i + 1..close];
                    let raw = src[close + 2..end].trim();
                    let url = link_url(raw);
                    let label_text = clean_label(label);
                    let citation = url.contains("#cite_note-")
                        || url.contains("#cite_ref-")
                        || url.starts_with("#cite_");
                    let edit = url.contains("action=edit")
                        && label_text.trim().eq_ignore_ascii_case("edit");
                    let image = label.contains("![") || label.trim_start().starts_with('!');
                    if citation || edit {
                        i = end + 1;
                        continue;
                    }
                    if let Some(video_url) = decode_video_ref(&url) {
                        push_span(&mut out, &text, &base_style);
                        text.clear();
                        let label_text = label_text.trim().to_string();
                        let shown = if label_text.eq_ignore_ascii_case("video") {
                            String::new()
                        } else {
                            label_text.clone()
                        };
                        let id = media.len();
                        media.push(Media {
                            kind: MediaKind::Video,
                            url: video_url,
                            label: label_text,
                            link: None,
                        });
                        let mut style = base_style.clone();
                        style.media = Some(id);
                        style.media_kind = Some(MediaKind::Video);
                        push_span(&mut out, &shown, &style);
                        i = end + 1;
                        continue;
                    }
                    if let Some(audio_url) = decode_audio_ref(&url) {
                        push_span(&mut out, &text, &base_style);
                        text.clear();
                        let label_text = label_text.trim().to_string();
                        let shown = if label_text.eq_ignore_ascii_case("audio") {
                            String::new()
                        } else {
                            label_text.clone()
                        };
                        let id = media.len();
                        media.push(Media {
                            kind: MediaKind::Audio,
                            url: audio_url,
                            label: label_text,
                            link: None,
                        });
                        let mut style = base_style.clone();
                        style.media = Some(id);
                        style.media_kind = Some(MediaKind::Audio);
                        push_span(&mut out, &shown, &style);
                        i = end + 1;
                        continue;
                    }
                    if image {
                        push_span(&mut out, &text, &base_style);
                        text.clear();
                        let outer = match base {
                            Some(b) => resolve_url(b, &url),
                            None => {
                                if url.starts_with("http://") || url.starts_with("https://") {
                                    Some(url.clone())
                                } else {
                                    None
                                }
                            }
                        };
                        let start = media.len();
                        let inner = parse_styled(label, base, links, media, base_style.clone());
                        if let Some(outer) = outer {
                            for m in media.iter_mut().skip(start) {
                                if m.kind == MediaKind::Image && m.link.is_none() {
                                    m.link = Some(outer.clone());
                                }
                            }
                        }
                        out.extend(inner);
                        i = end + 1;
                        continue;
                    }
                    let resolved = match base {
                        Some(b) => resolve_url(b, &url),
                        None => {
                            if url.starts_with("http://") || url.starts_with("https://") {
                                Some(url.clone())
                            } else {
                                None
                            }
                        }
                    };
                    if let Some(url) = resolved {
                        push_span(&mut out, &text, &base_style);
                        text.clear();
                        let id = match links.iter().position(|l| l.url == url) {
                            Some(id) => id,
                            None => {
                                links.push(Link {
                                    text: label_text.trim().to_string(),
                                    url,
                                });
                                links.len() - 1
                            }
                        };
                        let mut style = base_style.clone();
                        style.link = Some(id);
                        let inner = parse_styled(label, base, links, media, style);
                        let plain: String = inner.iter().map(|s| s.text.as_str()).collect();
                        if !plain.trim().is_empty() {
                            links[id].text = plain.trim().to_string();
                        }
                        out.extend(inner);
                    } else {
                        push_span(&mut out, &text, &base_style);
                        text.clear();
                        push_span(&mut out, label_text.trim(), &base_style);
                    }
                    i = end + 1;
                    continue;
                }
                text.push('[');
                i += 1;
            }
            _ => {
                text.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    push_span(&mut out, &text, &base_style);
    out
}

fn is_edit_link_line(line: &str) -> bool {
    let t = line.trim();
    (t.starts_with("\\[[edit](") || t.starts_with("[edit](")) && t.contains("action=edit")
}

fn matching_bracket(s: &str, open: usize) -> Option<usize> {
    let b = s.as_bytes();
    if b.get(open) != Some(&b'[') {
        return None;
    }
    let mut depth = 0i32;
    let mut i = open;
    while i < b.len() {
        match b[i] {
            b'\\' => {
                i += 2;
                continue;
            }
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn matching_paren(s: &str, open: usize) -> Option<usize> {
    let b = s.as_bytes();
    if b.get(open) != Some(&b'(') {
        return None;
    }
    let mut depth = 0i32;
    let mut i = open;
    while i < b.len() {
        match b[i] {
            b'\\' => {
                i += 2;
                continue;
            }
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// End of an image `![alt](url)`, starting at `!`.
fn image_end(s: &str, bang: usize) -> Option<usize> {
    let open = bang + 1;
    if s.as_bytes().get(open) != Some(&b'[') {
        return None;
    }
    let close = matching_bracket(s, open)?;
    if s.get(close + 1..close + 2) != Some("(") {
        return None;
    }
    let end = matching_paren(s, close + 1)?;
    Some(end + 1)
}

fn link_url(raw: &str) -> String {
    let raw = raw.trim();
    let url = if let Some(rest) = raw.strip_prefix('<') {
        rest.split_once('>').map(|(u, _)| u).unwrap_or(rest)
    } else {
        raw.split_whitespace().next().unwrap_or("")
    };
    decode_basic(url.trim())
}

fn clean_label(label: &str) -> String {
    let mut out = String::new();
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(n) = chars.next() {
                out.push(n);
            }
        } else {
            out.push(c);
        }
    }
    let out = decode_basic(&out);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_ico_url(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.to_ascii_lowercase().ends_with(".ico")
}

fn decode_basic(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_blocks_and_inline_styles() {
        let src = "# Title\n\nHello **bold** and *soft* with `code` and [a link](https://x.test/a).\n\n- one\n- **two**\n\n> quoted text\n\n```\nlet x = 1;\n```\n\n---";
        let doc = parse_markdown(src, Some("https://x.test/page"));
        assert_eq!(doc.title.as_deref(), Some("Title"));
        assert_eq!(doc.blocks.len(), 7);
        assert!(matches!(&doc.blocks[0], Block::Heading { level: 1, .. }));
        assert!(matches!(&doc.blocks[2], Block::ListItem { .. }));
        assert!(matches!(&doc.blocks[4], Block::Quote(_)));
        assert!(matches!(&doc.blocks[5], Block::Code(s) if s == "let x = 1;"));
        assert!(matches!(&doc.blocks[6], Block::Rule));
        assert_eq!(doc.links.len(), 1);
        assert_eq!(doc.links[0].url, "https://x.test/a");
        let para = match &doc.blocks[1] {
            Block::Paragraph(s) => s,
            _ => panic!("paragraph"),
        };
        assert!(para.iter().any(|s| s.text == "bold" && s.style.bold));
        assert!(para.iter().any(|s| s.text == "soft" && s.style.italic));
        assert!(para.iter().any(|s| s.text == "code" && s.style.code));
        assert!(
            para.iter()
                .any(|s| s.text == "a link" && s.style.link == Some(0))
        );
    }

    #[test]
    fn links_with_parentheses_images_and_citations() {
        let src = "[Rust](https://en.wikipedia.org/wiki/Rust_(programming_language)) and [x](https://x.test/a \"Title\") ![Logo](https://x.test/i.png) [[1]](#cite_note-1)\n\n\\[[edit](https://x.test/?action=edit&section=1 \"Edit\")]\\]";
        let doc = parse_markdown(
            src,
            Some("https://en.wikipedia.org/wiki/Rust_(programming_language)"),
        );
        assert_eq!(
            doc.links[0].url,
            "https://en.wikipedia.org/wiki/Rust_(programming_language)"
        );
        assert_eq!(doc.links[1].url, "https://x.test/a");
        assert_eq!(doc.links.len(), 2, "citations and edit links are skipped");
        assert_eq!(doc.media.len(), 1);
        assert_eq!(doc.media[0].kind, MediaKind::Image);
        assert_eq!(doc.media[0].url, "https://x.test/i.png");
        assert_eq!(doc.media[0].label, "Logo");
        assert_eq!(doc.media[0].link, None);
        let para = match &doc.blocks[0] {
            Block::Paragraph(s) => s,
            _ => panic!("paragraph"),
        };
        let text: String = para.iter().map(|s| s.text.as_str()).collect();
        assert!(text.contains("Rust"));
        assert!(text.contains("Logo"), "{text}");
        assert!(!text.contains("[Image"), "{text}");
        assert!(!text.contains("edit"));
    }

    #[test]
    fn emphasis_around_broken_labels_does_not_break_links() {
        let doc = parse_markdown(
            "СПЕЦТЕМА: [Війна в Ірані**](https://example.com/a) and **bold [link](https://example.com/b)**",
            Some("https://example.com/"),
        );
        assert_eq!(doc.links.len(), 2, "{:?}", doc.links);
        assert_eq!(doc.links[0].url, "https://example.com/a");
        let para = match &doc.blocks[0] {
            Block::Paragraph(s) => s,
            _ => panic!("paragraph"),
        };
        let text: String = para.iter().map(|s| s.text.as_str()).collect();
        assert!(!text.contains("]("), "{text}");
        assert!(!text.contains("**"), "{text}");
        assert!(text.contains("Війна в Ірані"), "{text}");
    }

    #[test]
    fn quote_blank_lines_split_paragraphs() {
        let doc = parse_markdown(
            "> one [a](https://e.test/a)\n>\n> two [b](https://e.test/b)",
            Some("https://e.test/"),
        );
        assert_eq!(doc.blocks.len(), 2, "{:?}", doc.blocks);
        assert!(matches!(&doc.blocks[0], Block::Quote(_)));
        assert!(matches!(&doc.blocks[1], Block::Quote(_)));
        assert_eq!(doc.links.len(), 2);
    }

    #[test]
    fn parses_pipe_tables() {
        let doc = parse_markdown(
            "Intro\n\n| Name | Year |\n| --- | :---: |\n| Rust | 2015 |\n| Go | 2009 |\n",
            Some("https://e.test/"),
        );
        assert_eq!(doc.blocks.len(), 2, "{:?}", doc.blocks);
        match &doc.blocks[1] {
            Block::Table { header, rows } => {
                assert!(header);
                assert_eq!(rows.len(), 3);
                let first: String = rows[0][0].iter().map(|s| s.text.as_str()).collect();
                assert_eq!(first, "Name");
                let last: String = rows[2][1].iter().map(|s| s.text.as_str()).collect();
                assert_eq!(last, "2009");
            }
            other => panic!("not a table: {other:?}"),
        }
    }

    #[test]
    fn plain_text_has_no_markup_or_urls() {
        let doc = parse_markdown(
            "# Title\n\nHello [link](https://e.test/a) and **bold** text.\n\n- one\n- two\n\n> quoted\n\n```\nlet x = 1;\n```\n\n---",
            Some("https://e.test/"),
        );
        assert_eq!(
            doc.plain_text(),
            "Title\n\nHello link and bold text.\n\n• one\n\n• two\n\nquoted\n\nlet x = 1;"
        );
    }

    #[test]
    fn hard_breaks_and_escaped_numbers_form_separate_items() {
        let src = "1\\. [First story](https://e.test/1)  \n12 points by [alice](https://e.test/u) | [3 comments](https://e.test/1)  \n2\\. [Second story](https://e.test/2)  \n4 points by [bob](https://e.test/b) | [discuss](https://e.test/2)  \n[More](https://e.test/more)";
        let doc = parse_markdown(src, Some("https://e.test/"));
        assert_eq!(doc.blocks.len(), 5, "{:?}", doc.blocks);
        assert!(matches!(&doc.blocks[0], Block::ListItem { marker, .. } if marker == "1."));
        assert!(matches!(&doc.blocks[1], Block::Paragraph(_)));
        assert!(matches!(&doc.blocks[2], Block::ListItem { marker, .. } if marker == "2."));
        assert!(matches!(&doc.blocks[3], Block::Paragraph(_)));
        assert!(matches!(&doc.blocks[4], Block::Paragraph(_)));
    }

    #[test]
    fn linked_images_keep_their_wrapping_link() {
        let doc = parse_markdown(
            "[![A picture](https://x.test/pic.webp)](https://x.test/page)",
            Some("https://x.test/"),
        );
        assert_eq!(doc.media.len(), 1);
        assert_eq!(doc.media[0].kind, MediaKind::Image);
        assert_eq!(doc.media[0].url, "https://x.test/pic.webp");
        assert_eq!(doc.media[0].label, "A picture");
        assert_eq!(doc.media[0].link.as_deref(), Some("https://x.test/page"));
        let para = match &doc.blocks[0] {
            Block::Paragraph(s) => s,
            _ => panic!("paragraph"),
        };
        let text: String = para.iter().map(|s| s.text.as_str()).collect();
        assert!(text.contains("A picture"), "{text}");
        assert!(!text.contains("[Image"), "{text}");
    }

    #[test]
    fn videos_become_media_spans_with_their_title() {
        let doc = parse_markdown(
            "[Demo clip](gh0st-video:https://e.test/v.mp4) and [Video](gh0st-video:https://e.test/other.mp4) [Audio](gh0st-audio:https://e.test/a.mp3)",
            Some("https://e.test/"),
        );
        assert_eq!(doc.links.len(), 0);
        assert_eq!(doc.media.len(), 3);
        assert_eq!(doc.media[0].kind, MediaKind::Video);
        assert_eq!(doc.media[0].url, "https://e.test/v.mp4");
        assert_eq!(doc.media[2].kind, MediaKind::Audio);
        assert_eq!(doc.media[2].url, "https://e.test/a.mp3");
        let para = match &doc.blocks[0] {
            Block::Paragraph(s) => s,
            _ => panic!("paragraph"),
        };
        let text: String = para.iter().map(|s| s.text.as_str()).collect();
        assert!(text.contains("Demo clip"), "{text}");
        assert!(!text.contains("[Video"), "{text}");
        assert!(para.iter().any(|s| s.style.media == Some(0)));
        assert!(
            para.iter()
                .any(|s| s.style.media == Some(1) && s.text.is_empty())
        );
        assert!(
            para.iter()
                .any(|s| s.style.media == Some(2) && s.text.is_empty())
        );
    }

    #[test]
    fn relative_links_resolve_and_unsafe_ones_stay_text() {
        let doc = parse_markdown(
            "[next](/next.html) and [bad](javascript:alert(1))",
            Some("https://site.test/a/b"),
        );
        assert_eq!(doc.links[0].url, "https://site.test/next.html");
        assert_eq!(doc.links.len(), 1);
        let para = match &doc.blocks[0] {
            Block::Paragraph(s) => s,
            _ => panic!("paragraph"),
        };
        assert!(para.iter().any(|s| s.text.contains("bad")));
    }
}
