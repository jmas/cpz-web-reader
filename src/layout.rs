//! Lays a document out into rows of styled text for a panel width.

use crate::markdown::{Block, Doc, Inline, MediaKind, Style};
use gh0st_app::gfx::color::mix;
use gh0st_app::gfx::font::Font;
use gh0st_app::gfx::icon::{IconSize, draw as draw_icon};
use gh0st_app::gfx::theme::Theme;
use gh0st_app::gfx::{Canvas, Color, Image, Rect};

const INLINE_ICON: i32 = IconSize::Tiny as i32;
const INLINE_ICON_GAP: i32 = 3;
const INLINE_IMAGE_SIZE: i32 = 16;
const INLINE_CHIP_PAD: i32 = 4;
const INLINE_CHIP_GAP: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkTarget {
    Link(usize),
    Media(usize),
}

#[derive(Clone)]
pub struct Run {
    pub x: i32,
    pub text: String,
    pub font: Font,
    pub color: Color,
    pub target: Option<LinkTarget>,
    pub icon: Option<&'static str>,
    pub chip: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Code,
    Rule,
    Gap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardFrame {
    pub target: Option<LinkTarget>,
    pub left: i32,
    pub width: i32,
    pub first: bool,
    pub last: bool,
}

#[derive(Clone)]
pub struct Line {
    pub runs: Vec<Run>,
    pub h: i32,
    pub bar: bool,
    pub kind: Kind,
    pub card: Option<CardFrame>,
    pub keep_with_next: bool,
}

pub struct Layout {
    pub lines: Vec<Line>,
    pub height: i32,
}

#[derive(Clone)]
struct Part {
    text: String,
    font: Font,
    color: Color,
    target: Option<LinkTarget>,
}

struct Word {
    parts: Vec<Part>,
}

struct MediaItem {
    kind: MediaKind,
    label: String,
    target: LinkTarget,
    inline_image: bool,
}

enum Item {
    Text(Word),
    Media(MediaItem),
}

struct Prefix {
    text: String,
    font: Font,
    color: Color,
    width: i32,
}

enum Mode {
    Paragraph,
    Heading(u8),
    Quote,
}

pub fn layout(doc: &Doc, t: &Theme, width: i32) -> Layout {
    let width = width.max(40);
    let mut lines: Vec<Line> = Vec::new();
    let mut prev_list = false;
    let mut prev_heading = false;
    let mut prev_code = false;
    let mut prev_table = false;
    let mut first = true;
    for block in &doc.blocks {
        let is_list_item = matches!(block, Block::ListItem { .. });
        let heading_level = match block {
            Block::Heading { level, .. } => Some(*level),
            _ => None,
        };
        let is_code = matches!(block, Block::Code(_));
        let is_table = matches!(block, Block::Table { .. });
        let gap = if first {
            0
        } else if is_list_item && prev_list {
            2
        } else if prev_heading {
            3
        } else if let Some(level) = heading_level {
            if level <= 2 { 12 } else { 9 }
        } else if prev_code || prev_table || is_code || is_table {
            t.m.block_gap.max(4) + 2
        } else {
            t.m.block_gap.max(4)
        };
        if gap > 0 {
            lines.push(gap_line(gap));
        }
        first = false;
        prev_list = is_list_item;
        prev_heading = heading_level.is_some();
        prev_code = is_code;
        prev_table = is_table;
        match block {
            Block::Heading { level, spans } => {
                let (font, h) = match *level {
                    1 => (t.f.title, t.m.head_h),
                    2 => (t.f.title, (t.m.head_h - 2).max(t.m.text_h)),
                    _ => (t.f.body_bold, t.m.text_h),
                };
                let words = words(spans, t, Mode::Heading(*level), None);
                let mut ls = flow(words, font, h, 0, 0, width, false, Kind::Text, None, t);
                for line in &mut ls {
                    line.keep_with_next = true;
                }
                lines.append(&mut ls);
            }
            Block::Paragraph(spans) => {
                let words = words(spans, t, Mode::Paragraph, None);
                let mut ls = flow(
                    words,
                    t.f.body,
                    t.m.text_h,
                    0,
                    0,
                    width,
                    false,
                    Kind::Text,
                    None,
                    t,
                );
                lines.append(&mut ls);
            }
            Block::Quote(spans) => {
                let quote_color = t.c.soft();
                let words = words(spans, t, Mode::Quote, Some(quote_color));
                let mut ls = flow(
                    words,
                    t.f.body,
                    t.m.text_h,
                    9,
                    9,
                    width - 2,
                    true,
                    Kind::Text,
                    None,
                    t,
                );
                lines.append(&mut ls);
            }
            Block::ListItem {
                marker,
                depth,
                spans,
            } => {
                let prefix = Prefix {
                    text: marker.clone(),
                    font: t.f.body_bold,
                    color: t.c.accent,
                    width: t.f.body_bold.measure(marker),
                };
                let indent = 4 + i32::from(*depth) * 12;
                let cont = indent + prefix.width + 4;
                let words = words(spans, t, Mode::Paragraph, None);
                let mut ls = flow(
                    words,
                    t.f.body,
                    t.m.text_h,
                    indent,
                    cont,
                    width,
                    false,
                    Kind::Text,
                    Some(prefix),
                    t,
                );
                lines.append(&mut ls);
            }
            Block::Code(text) => {
                let code_w = width.saturating_sub(16).max(20);
                let mut block_lines: Vec<Line> = Vec::new();
                for raw in text.split('\n') {
                    let line = raw.trim_end_matches('\r').trim_end();
                    if line.trim().is_empty() {
                        block_lines.push(Line {
                            runs: Vec::new(),
                            h: (t.m.note_h / 2).max(6),
                            bar: false,
                            kind: Kind::Code,
                            card: None,
                            keep_with_next: false,
                        });
                        continue;
                    }
                    for chunk in t.f.mono.wrap_chars(line, code_w) {
                        block_lines.push(Line {
                            runs: vec![Run {
                                x: 7,
                                text: chunk,
                                font: t.f.mono,
                                color: t.c.fg,
                                target: None,
                                icon: None,
                                chip: false,
                            }],
                            h: t.m.note_h,
                            bar: false,
                            kind: Kind::Code,
                            card: None,
                            keep_with_next: false,
                        });
                    }
                }
                let n = block_lines.len();
                for (i, line) in block_lines.iter_mut().enumerate() {
                    line.card = Some(CardFrame {
                        target: None,
                        left: 0,
                        width,
                        first: i == 0,
                        last: i + 1 == n,
                    });
                }
                lines.append(&mut block_lines);
            }
            Block::Table { header, rows } => {
                lines.append(&mut table_lines(*header, rows, t, width));
            }
            Block::Rule => {
                lines.push(Line {
                    runs: Vec::new(),
                    h: 10,
                    bar: false,
                    kind: Kind::Rule,
                    card: None,
                    keep_with_next: false,
                });
            }
        }
    }
    if lines.is_empty() {
        lines.push(gap_line(t.m.note_h));
    }
    let height: i32 = lines.iter().map(|l| l.h).sum();
    Layout { lines, height }
}

fn table_lines(header: bool, rows: &[Vec<Vec<Inline>>], t: &Theme, width: i32) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut prev_row = false;
    for (ri, row) in rows.iter().enumerate() {
        if prev_row {
            out.push(gap_line(2));
        }
        prev_row = true;
        let mut spans: Vec<Inline> = Vec::new();
        for (ci, cell) in row.iter().enumerate() {
            if ci > 0 {
                spans.push(Inline {
                    text: " · ".to_string(),
                    style: Style::default(),
                });
            }
            for sp in cell {
                let mut sp = sp.clone();
                if header || ci == 0 {
                    sp.style.bold = true;
                }
                spans.push(sp);
            }
        }
        let words = words(&spans, t, Mode::Paragraph, None);
        let mut ls = flow(
            words,
            t.f.body,
            t.m.text_h,
            6,
            6,
            width - 6,
            false,
            Kind::Text,
            None,
            t,
        );
        let text_lines: Vec<usize> = ls
            .iter()
            .enumerate()
            .filter(|(_, l)| l.kind == Kind::Text && l.card.is_none())
            .map(|(i, _)| i)
            .collect();
        if let (Some(&first_i), Some(&last_i)) = (text_lines.first(), text_lines.last()) {
            for &i in &text_lines {
                ls[i].card = Some(CardFrame {
                    target: None,
                    left: 0,
                    width,
                    first: i == first_i,
                    last: i == last_i,
                });
            }
        }
        let _ = ri;
        out.append(&mut ls);
    }
    out
}

fn gap_line(h: i32) -> Line {
    Line {
        runs: Vec::new(),
        h,
        bar: false,
        kind: Kind::Gap,
        card: None,
        keep_with_next: false,
    }
}

fn words(spans: &[Inline], t: &Theme, mode: Mode, base_color: Option<Color>) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    let mut cur: Vec<Part> = Vec::new();
    for sp in spans {
        if let Some(kind) = sp.style.media_kind {
            if !cur.is_empty() {
                out.push(Item::Text(Word {
                    parts: std::mem::take(&mut cur),
                }));
            }
            if let Some(target) = style_target(&sp.style) {
                out.push(Item::Media(MediaItem {
                    kind,
                    label: sp.text.trim().to_string(),
                    target,
                    inline_image: sp.style.media_inline_image,
                }));
            }
            continue;
        }
        let (font, color) = style_for(&sp.style, t, &mode, base_color);
        let target = style_target(&sp.style);
        let mut buf = String::new();
        for ch in sp.text.chars() {
            if ch.is_whitespace() {
                if !buf.is_empty() {
                    cur.push(Part {
                        text: std::mem::take(&mut buf),
                        font,
                        color,
                        target,
                    });
                }
                if !cur.is_empty() {
                    out.push(Item::Text(Word {
                        parts: std::mem::take(&mut cur),
                    }));
                }
            } else {
                buf.push(ch);
            }
        }
        if !buf.is_empty() {
            cur.push(Part {
                text: buf,
                font,
                color,
                target,
            });
        }
    }
    if !cur.is_empty() {
        out.push(Item::Text(Word { parts: cur }));
    }
    out
}

fn media_icon(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Image => "file-image",
        MediaKind::Video => "file-video",
        MediaKind::Audio => "file-music",
    }
}

fn media_fallback(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Image => "Image",
        MediaKind::Video => "Video",
        MediaKind::Audio => "Audio",
    }
}

fn run_width(run: &Run) -> i32 {
    if run.chip {
        return INLINE_CHIP_PAD * 2 + INLINE_ICON + INLINE_CHIP_GAP + run.font.measure(&run.text);
    }
    if run.icon.is_some() && !run.chip {
        return INLINE_IMAGE_SIZE + run.font.measure(&run.text);
    }
    run.font.measure(&run.text)
}

fn media_label(media: &MediaItem) -> String {
    if media.label.trim().is_empty() {
        media_fallback(media.kind).to_string()
    } else {
        media.label.trim().to_string()
    }
}

fn media_chip_width(media: &MediaItem, t: &Theme) -> i32 {
    let label = media_label(media);
    INLINE_CHIP_PAD * 2 + INLINE_ICON + INLINE_CHIP_GAP + t.f.small.measure(&label)
}

fn media_run(media: &MediaItem, t: &Theme, x: i32) -> Run {
    if media.inline_image {
        Run {
            x,
            text: String::new(),
            font: t.f.body,
            color: t.c.accent,
            target: Some(media.target),
            icon: Some("file-image"),
            chip: false,
        }
    } else {
        Run {
            x,
            text: media_label(media),
            font: t.f.small,
            color: t.c.fg,
            target: Some(media.target),
            icon: Some(media_icon(media.kind)),
            chip: true,
        }
    }
}

fn media_cards(media: &MediaItem, t: &Theme, left: i32, right: i32) -> Vec<Line> {
    let width = (right - left).max(40);
    let pad = 5;
    let icon_w = INLINE_ICON + 4;
    let text_x = left + pad + icon_w;
    let text_w = (right - pad - text_x).max(20);
    let font = t.f.small;
    let label = media_label(media);
    let mut wrapped = Vec::new();
    for line in font.wrap(&label, text_w) {
        if font.measure(&line) > text_w {
            wrapped.extend(font.wrap_chars(&line, text_w));
        } else {
            wrapped.push(line);
        }
    }
    if wrapped.is_empty() {
        wrapped.push(String::new());
    }
    let h = (t.m.note_h + 4).max(INLINE_ICON + 4);
    let n = wrapped.len();
    wrapped
        .into_iter()
        .enumerate()
        .map(|(i, text)| {
            let mut runs = Vec::new();
            if i == 0 {
                runs.push(Run {
                    x: left + pad,
                    text: String::new(),
                    font: t.f.body,
                    color: t.c.accent,
                    target: Some(media.target),
                    icon: Some(media_icon(media.kind)),
                    chip: false,
                });
            }
            if !text.is_empty() {
                runs.push(Run {
                    x: text_x,
                    text,
                    font,
                    color: t.c.fg,
                    target: Some(media.target),
                    icon: None,
                    chip: false,
                });
            }
            Line {
                runs,
                h,
                bar: false,
                kind: Kind::Text,
                card: Some(CardFrame {
                    target: Some(media.target),
                    left,
                    width,
                    first: i == 0,
                    last: i + 1 == n,
                }),
                keep_with_next: false,
            }
        })
        .collect()
}

fn style_target(style: &crate::markdown::Style) -> Option<LinkTarget> {
    style
        .link
        .map(LinkTarget::Link)
        .or_else(|| style.media.map(LinkTarget::Media))
}

fn style_for(
    style: &crate::markdown::Style,
    t: &Theme,
    mode: &Mode,
    base_color: Option<Color>,
) -> (Font, Color) {
    match mode {
        Mode::Heading(level) => {
            let font = if *level <= 2 {
                t.f.title
            } else {
                t.f.body_bold
            };
            let color = if style.link.is_some() || style.media.is_some() {
                t.c.accent
            } else {
                t.c.fg
            };
            (font, color)
        }
        Mode::Quote => {
            let color = if style.link.is_some() || style.media.is_some() {
                t.c.accent
            } else {
                base_color.unwrap_or(t.c.soft())
            };
            let font = if style.bold { t.f.body_bold } else { t.f.body };
            (font, color)
        }
        Mode::Paragraph => {
            if style.code {
                (t.f.mono, t.c.info)
            } else {
                let font = if style.bold { t.f.body_bold } else { t.f.body };
                let color = if style.link.is_some() || style.media.is_some() {
                    t.c.accent
                } else {
                    base_color.unwrap_or(t.c.fg)
                };
                (font, color)
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn flow(
    words: Vec<Item>,
    primary: Font,
    line_h: i32,
    first_x: i32,
    cont_x: i32,
    right: i32,
    bar: bool,
    kind: Kind,
    prefix: Option<Prefix>,
    t: &Theme,
) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut runs: Vec<Run> = Vec::new();
    let mut x = first_x;
    let mut has_word = false;
    let mut is_first = true;
    let space_w = primary.measure(" ");
    let prefix_gap = 4;

    let start_line =
        |runs: &mut Vec<Run>, x: &mut i32, has_word: &mut bool, is_first: &mut bool| {
            runs.clear();
            *has_word = false;
            if *is_first {
                *x = first_x;
                if let Some(p) = &prefix {
                    runs.push(Run {
                        x: *x,
                        text: p.text.clone(),
                        font: p.font,
                        color: p.color,
                        target: None,
                        icon: None,
                        chip: false,
                    });
                    *x += p.width + prefix_gap;
                }
            } else {
                *x = cont_x.max(first_x);
            }
        };
    start_line(&mut runs, &mut x, &mut has_word, &mut is_first);

    for item in words {
        let word = match item {
            Item::Text(word) => word,
            Item::Media(media) => {
                let chip_w = if media.inline_image {
                    INLINE_IMAGE_SIZE
                } else {
                    media_chip_width(&media, t)
                };
                let here_fits = if has_word {
                    x + space_w + chip_w <= right
                } else {
                    x + chip_w <= right
                };
                if here_fits {
                    if has_word {
                        runs.push(Run {
                            x,
                            text: " ".to_string(),
                            font: primary,
                            color: t.c.fg,
                            target: None,
                            icon: None,
                            chip: false,
                        });
                        x += space_w;
                    }
                    runs.push(media_run(&media, t, x));
                    x += chip_w;
                    has_word = true;
                    continue;
                }
                let fresh_x = if is_first {
                    first_x
                } else {
                    cont_x.max(first_x)
                };
                if chip_w <= right - fresh_x {
                    if has_word || !runs.is_empty() {
                        lines.push(Line {
                            runs: std::mem::take(&mut runs),
                            h: line_h,
                            bar,
                            kind,
                            card: None,
                            keep_with_next: false,
                        });
                    }
                    is_first = false;
                    start_line(&mut runs, &mut x, &mut has_word, &mut is_first);
                    runs.push(media_run(&media, t, x));
                    x += chip_w;
                    has_word = true;
                    continue;
                }
                if has_word || !runs.is_empty() {
                    lines.push(Line {
                        runs: std::mem::take(&mut runs),
                        h: line_h,
                        bar,
                        kind,
                        card: None,
                        keep_with_next: false,
                    });
                }
                has_word = false;
                is_first = false;
                x = cont_x.max(first_x);
                lines.append(&mut media_cards(&media, t, first_x, right));
                start_line(&mut runs, &mut x, &mut has_word, &mut is_first);
                continue;
            }
        };
        let word_w: i32 = word.parts.iter().map(|p| p.font.measure(&p.text)).sum();
        let fresh_x = cont_x.max(first_x);
        if has_word && x + space_w + word_w > right && word_w <= right - fresh_x {
            lines.push(Line {
                runs: std::mem::take(&mut runs),
                h: line_h,
                bar,
                kind,
                card: None,
                keep_with_next: false,
            });
            is_first = false;
            start_line(&mut runs, &mut x, &mut has_word, &mut is_first);
        }
        if word_w <= right - x {
            if has_word {
                let next_target = word
                    .parts
                    .first()
                    .and_then(|p| p.target)
                    .filter(|t| word.parts.iter().all(|p| p.target == Some(*t)));
                let prev_target = runs
                    .iter()
                    .rev()
                    .find(|r| !r.text.trim().is_empty())
                    .and_then(|r| r.target);
                let space_target = if next_target.is_some() && next_target == prev_target {
                    next_target
                } else {
                    None
                };
                runs.push(Run {
                    x,
                    text: " ".to_string(),
                    font: primary,
                    color: if space_target.is_some() {
                        t.c.accent
                    } else {
                        t.c.fg
                    },
                    target: space_target,
                    icon: None,
                    chip: false,
                });
                x += space_w;
            }
            for part in word.parts {
                let w = part.font.measure(&part.text);
                runs.push(Run {
                    x,
                    text: part.text,
                    font: part.font,
                    color: part.color,
                    target: part.target,
                    icon: None,
                    chip: false,
                });
                x += w;
            }
            has_word = true;
        } else {
            if has_word {
                let first_w = word
                    .parts
                    .first()
                    .and_then(|p| p.text.chars().next())
                    .map(|ch| {
                        let mut one = [0u8; 4];
                        word.parts[0].font.measure(ch.encode_utf8(&mut one))
                    })
                    .unwrap_or(0);
                if x + space_w + first_w <= right {
                    let next_target = word
                        .parts
                        .first()
                        .and_then(|p| p.target)
                        .filter(|t| word.parts.iter().all(|p| p.target == Some(*t)));
                    let prev_target = runs
                        .iter()
                        .rev()
                        .find(|r| !r.text.trim().is_empty())
                        .and_then(|r| r.target);
                    let space_target = if next_target.is_some() && next_target == prev_target {
                        next_target
                    } else {
                        None
                    };
                    runs.push(Run {
                        x,
                        text: " ".to_string(),
                        font: primary,
                        color: if space_target.is_some() {
                            t.c.accent
                        } else {
                            t.c.fg
                        },
                        target: space_target,
                        icon: None,
                        chip: false,
                    });
                    x += space_w;
                } else {
                    lines.push(Line {
                        runs: std::mem::take(&mut runs),
                        h: line_h,
                        bar,
                        kind,
                        card: None,
                        keep_with_next: false,
                    });
                    is_first = false;
                    start_line(&mut runs, &mut x, &mut has_word, &mut is_first);
                }
            }
            for part in word.parts {
                let mut buf = String::new();
                let mut buf_x = x;
                for ch in part.text.chars() {
                    let mut one = [0u8; 4];
                    let s = ch.encode_utf8(&mut one);
                    let cw = part.font.measure(s);
                    if has_word && x + cw > right {
                        if !buf.is_empty() {
                            runs.push(Run {
                                x: buf_x,
                                text: std::mem::take(&mut buf),
                                font: part.font,
                                color: part.color,
                                target: part.target,
                                icon: None,
                                chip: false,
                            });
                        }
                        lines.push(Line {
                            runs: std::mem::take(&mut runs),
                            h: line_h,
                            bar,
                            kind,
                            card: None,
                            keep_with_next: false,
                        });
                        is_first = false;
                        start_line(&mut runs, &mut x, &mut has_word, &mut is_first);
                    }
                    if buf.is_empty() {
                        buf_x = x;
                    }
                    buf.push(ch);
                    x += cw;
                    has_word = true;
                }
                if !buf.is_empty() {
                    runs.push(Run {
                        x: buf_x,
                        text: buf,
                        font: part.font,
                        color: part.color,
                        target: part.target,
                        icon: None,
                        chip: false,
                    });
                }
            }
        }
    }
    if has_word || !runs.is_empty() || is_first {
        lines.push(Line {
            runs,
            h: line_h,
            bar,
            kind,
            card: None,
            keep_with_next: false,
        });
    }
    avoid_widow(&mut lines, t, space_w, first_x, right);
    lines
}

fn avoid_widow(lines: &mut [Line], t: &Theme, space_w: i32, first_x: i32, right: i32) {
    let Some(last_idx) = lines.len().checked_sub(1) else {
        return;
    };
    if last_idx == 0 {
        return;
    }
    let word_count = |line: &Line| -> usize {
        let text: String = line.runs.iter().map(|r| r.text.as_str()).collect();
        text.split_whitespace().count()
    };
    {
        let last = &lines[last_idx];
        if last.kind != Kind::Text
            || last.card.is_some()
            || last.bar
            || last.runs.iter().any(|r| r.chip || r.icon.is_some())
            || word_count(last) != 1
        {
            return;
        }
    }
    let prev_idx = last_idx - 1;
    {
        let prev = &lines[prev_idx];
        if prev.kind != Kind::Text
            || prev.card.is_some()
            || prev.bar
            || prev.runs.iter().any(|r| r.chip || r.icon.is_some())
            || word_count(prev) < 2
        {
            return;
        }
    }
    let Some(space_idx) = lines[prev_idx]
        .runs
        .iter()
        .rposition(|r| !r.text.is_empty() && r.text.chars().all(char::is_whitespace))
    else {
        return;
    };
    if space_idx + 1 >= lines[prev_idx].runs.len()
        || lines[prev_idx].runs[..space_idx]
            .iter()
            .all(|r| r.text.trim().is_empty())
    {
        return;
    }
    let moved_start_x = lines[prev_idx].runs[space_idx + 1].x;
    let last_run = lines[prev_idx].runs.last().unwrap();
    let moved_w = last_run.x + run_width(last_run) - moved_start_x;
    let base_x = lines[last_idx].runs.first().map(|r| r.x).unwrap_or(first_x);
    let existing_w = lines[last_idx]
        .runs
        .last()
        .map(|r| r.x + run_width(r) - base_x)
        .unwrap_or(0);
    if base_x + moved_w + space_w + existing_w > right {
        return;
    }
    let moved: Vec<Run> = lines[prev_idx]
        .runs
        .drain(space_idx + 1..)
        .map(|mut r| {
            let dx = r.x - moved_start_x;
            r.x = base_x + dx;
            r
        })
        .collect();
    lines[prev_idx].runs.truncate(space_idx);
    let last = &mut lines[last_idx];
    for r in &mut last.runs {
        r.x += moved_w + space_w;
    }
    let moved_target = moved.last().and_then(|r| r.target);
    let existing_target = last.runs.first().and_then(|r| r.target);
    let space_target = if moved_target.is_some() && moved_target == existing_target {
        moved_target
    } else {
        None
    };
    let space = Run {
        x: base_x + moved_w,
        text: " ".to_string(),
        font: t.f.body,
        color: if space_target.is_some() {
            t.c.accent
        } else {
            t.c.fg
        },
        target: space_target,
        icon: None,
        chip: false,
    };
    let mut combined = moved;
    combined.push(space);
    combined.append(&mut last.runs);
    last.runs = combined;
}

/// First row to show when `first` would scroll `lines` past its end.
pub fn clamp_first(lines: &[Line], height: i32, first: usize) -> usize {
    let height = height.max(1);
    let total: i32 = lines.iter().map(|l| l.h).sum();
    if total <= height {
        return 0;
    }
    let mut taken = 0i32;
    let mut i = lines.len();
    while i > 0 && taken + lines[i - 1].h <= height {
        i -= 1;
        taken += lines[i].h;
    }
    first.min(i)
}

/// How many rows fit from `first` down.
pub fn rows_on_screen(lines: &[Line], first: usize, height: i32) -> usize {
    let mut used = 0i32;
    let mut n = 0usize;
    for line in lines.iter().skip(first) {
        if used + line.h > height {
            break;
        }
        used += line.h;
        n += 1;
    }
    n.max(1)
}

fn inline_image(target: Option<LinkTarget>, inline_images: &[Option<Image>]) -> Option<&Image> {
    match target {
        Some(LinkTarget::Media(id)) => inline_images.get(id).and_then(|x| x.as_ref()),
        _ => None,
    }
}

/// Draws the rows of a layout in `r`. `x` is the text column's left edge.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    c: &mut Canvas,
    t: &Theme,
    lines: &[Line],
    first: usize,
    x: i32,
    r: Rect,
    scrollbar: bool,
    focus: Option<LinkTarget>,
    find: Option<(&str, usize)>,
    inline_images: &[Option<Image>],
) -> usize {
    let mut y = r.y;
    let mut drawn = 0usize;
    for line in lines.iter().skip(first) {
        if y + line.h > r.y + r.h + 1 {
            break;
        }
        match line.kind {
            Kind::Gap => {}
            Kind::Rule => {
                c.hline(x, x + r.w, y + line.h / 2, t.c.border);
            }
            Kind::Text | Kind::Code => {
                if line.bar {
                    c.fill(Rect::new(x, y, r.w, line.h), t.c.surface);
                    c.fill(Rect::new(x + 2, y + 2, 3, (line.h - 4).max(2)), t.c.accent);
                }
                if let Some(card) = line.card {
                    let focused = card.target.is_some() && focus == card.target;
                    let fill = if focused { t.c.accent } else { t.c.surface };
                    let edge = if focused {
                        t.c.accent
                    } else {
                        mix(t.c.surface, t.c.border, 170)
                    };
                    let frame = Rect::new(x + card.left, y, card.width, line.h);
                    c.fill(frame, fill);
                    if card.first {
                        c.hline(frame.x, frame.right() - 1, frame.y, edge);
                    }
                    if card.last {
                        c.hline(frame.x, frame.right() - 1, frame.bottom() - 1, edge);
                    }
                    c.vline(frame.x, frame.y, frame.bottom() - 1, edge);
                    c.vline(frame.right() - 1, frame.y, frame.bottom() - 1, edge);
                    for run in &line.runs {
                        let base = y + (line.h + run.font.cap()) / 2;
                        let sx = x + run.x;
                        let run_focused = !focused && run.target.is_some() && run.target == focus;
                        if run_focused {
                            c.fill(
                                Rect::new(sx, y + 2, run_width(run).max(1), (line.h - 4).max(2)),
                                run.color,
                            );
                        }
                        let fg = if focused || run_focused {
                            t.c.bg
                        } else {
                            run.color
                        };
                        if let Some(icon) = run.icon {
                            if let Some(img) = inline_image(run.target, inline_images) {
                                let slot = INLINE_ICON + 4;
                                let ix = sx + (slot - img.w).max(0) / 2;
                                let iy = y + (line.h - img.h).max(0) / 2;
                                c.image(ix, iy, img);
                            } else {
                                draw_icon(
                                    c,
                                    icon,
                                    IconSize::Tiny,
                                    sx,
                                    y + (line.h - INLINE_ICON) / 2,
                                    fg,
                                );
                            }
                        }
                        if !run.text.is_empty() {
                            run.font.draw(c, sx, base, &run.text, fg);
                        }
                    }
                    y += line.h;
                    drawn += 1;
                    continue;
                }
                for run in &line.runs {
                    let base = y + (line.h + run.font.cap()) / 2;
                    let sx = x + run.x;
                    let w = run_width(run);
                    let focused = run.target.is_some() && run.target == focus;
                    if run.icon.is_some() && !run.chip {
                        let top = y + (line.h - INLINE_IMAGE_SIZE).max(0) / 2;
                        if focused {
                            c.fill(
                                Rect::new(sx, top, INLINE_IMAGE_SIZE, INLINE_IMAGE_SIZE),
                                t.c.accent,
                            );
                        }
                        if let Some(img) = inline_image(run.target, inline_images) {
                            let px = sx + (INLINE_IMAGE_SIZE - img.w).max(0) / 2;
                            let py = top + (INLINE_IMAGE_SIZE - img.h).max(0) / 2;
                            c.image(px, py, img);
                        } else {
                            draw_icon(
                                c,
                                run.icon.unwrap_or("file-image"),
                                IconSize::Tiny,
                                sx + (INLINE_IMAGE_SIZE - INLINE_ICON) / 2,
                                y + (line.h - INLINE_ICON) / 2,
                                if focused { t.c.bg } else { t.c.accent },
                            );
                        }
                        continue;
                    }
                    if run.chip {
                        let frame = Rect::new(sx, y + 1, w.max(1), (line.h - 2).max(1));
                        let fill = if focused { t.c.accent } else { t.c.surface };
                        let edge = if focused {
                            t.c.accent
                        } else {
                            mix(t.c.surface, t.c.border, 170)
                        };
                        c.fill(frame, fill);
                        c.hline(frame.x, frame.right() - 1, frame.y, edge);
                        c.hline(frame.x, frame.right() - 1, frame.bottom() - 1, edge);
                        c.vline(frame.x, frame.y, frame.bottom() - 1, edge);
                        c.vline(frame.right() - 1, frame.y, frame.bottom() - 1, edge);
                        let fg = if focused { t.c.bg } else { t.c.fg };
                        let icon_fg = if focused { t.c.bg } else { t.c.accent };
                        let ix = sx + INLINE_CHIP_PAD;
                        if let Some(icon) = run.icon {
                            if let Some(img) = inline_image(run.target, inline_images) {
                                let slot = INLINE_ICON + INLINE_CHIP_GAP;
                                let px = ix + (slot - img.w).max(0) / 2;
                                let py = y + (line.h - img.h).max(0) / 2;
                                c.image(px, py, img);
                            } else {
                                draw_icon(
                                    c,
                                    icon,
                                    IconSize::Tiny,
                                    ix,
                                    y + (line.h - INLINE_ICON) / 2,
                                    icon_fg,
                                );
                            }
                        }
                        let tx = ix + INLINE_ICON + INLINE_CHIP_GAP;
                        if !run.text.is_empty() {
                            run.font.draw(c, tx, base, &run.text, fg);
                        }
                        continue;
                    }
                    if focused {
                        c.fill(
                            Rect::new(sx, y + 2, w.max(1), (line.h - 4).max(2)),
                            run.color,
                        );
                    } else if let Some((query, current)) = find {
                        let mark = if first + drawn == current {
                            mix(t.c.bg, t.c.accent, 150)
                        } else {
                            mix(t.c.bg, t.c.accent, 50)
                        };
                        for (a, b) in find_ranges(&run.text, query) {
                            let px = sx + run.font.measure(&run.text[..a]);
                            let pw = run.font.measure(&run.text[a..b]);
                            c.fill(Rect::new(px, y + 2, pw.max(1), (line.h - 4).max(2)), mark);
                        }
                    }
                    let fg = if focused { t.c.bg } else { run.color };
                    let mut tx = sx;
                    if let Some(icon) = run.icon {
                        draw_icon(
                            c,
                            icon,
                            IconSize::Tiny,
                            tx,
                            y + (line.h - INLINE_ICON) / 2,
                            fg,
                        );
                        tx += INLINE_ICON + INLINE_ICON_GAP;
                    }
                    let _ = if run.text.is_empty() {
                        tx
                    } else {
                        run.font.draw(c, tx, base, &run.text, fg)
                    };
                }
            }
        }
        y += line.h;
        drawn += 1;
    }
    if scrollbar && drawn > 0 && lines.len() > drawn {
        gh0st_app::gfx::widgets::scrollbar(
            c,
            t,
            Rect::new(x, r.y, r.w, r.h),
            first,
            drawn,
            lines.len(),
        );
    }
    drawn
}

/// Screen rectangles of link runs drawn with `first` at the top of `r`.
pub fn link_hits(lines: &[Line], first: usize, x: i32, r: Rect) -> Vec<(Rect, LinkTarget)> {
    let mut out = Vec::new();
    let mut y = r.y;
    for line in lines.iter().skip(first) {
        if y + line.h > r.y + r.h + 1 {
            break;
        }
        let card_target = line.card.and_then(|card| card.target);
        if let Some(card) = line.card
            && let Some(target) = card_target
        {
            out.push((
                Rect::new(x + card.left, y, card.width.max(1), line.h),
                target,
            ));
        } else if matches!(line.kind, Kind::Text | Kind::Code) {
            for run in &line.runs {
                if let Some(id) = run.target {
                    let w = run_width(run);
                    out.push((Rect::new(x + run.x, y, w.max(1), line.h), id));
                }
            }
        }
        y += line.h;
    }
    out
}

/// Whether `target` is drawn among the lines from `first` to `end`.
pub fn target_on_screen(lines: &[Line], first: usize, end: usize, target: LinkTarget) -> bool {
    lines
        .iter()
        .skip(first)
        .take(end.saturating_sub(first))
        .any(|l| l.runs.iter().any(|r| r.target == Some(target)))
}

/// Every interactive target with the line it first appears on, in reading
/// order.
pub fn interactive_targets(lines: &[Line]) -> Vec<(usize, LinkTarget)> {
    let mut out: Vec<(usize, LinkTarget)> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        for run in &line.runs {
            if let Some(t) = run.target
                && !out.iter().any(|(_, x)| *x == t)
            {
                out.push((i, t));
            }
        }
    }
    out
}

fn line_text(line: &Line) -> String {
    let mut s = String::new();
    for r in &line.runs {
        s.push_str(&r.text);
    }
    s
}

/// Lines that contain `query`, ignoring case.
pub fn find_matches(lines: &[Line], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    lines
        .iter()
        .enumerate()
        .filter(|(_, l)| line_text(l).to_lowercase().contains(&q))
        .map(|(i, _)| i)
        .collect()
}

fn find_ranges(hay: &str, query: &str) -> Vec<(usize, usize)> {
    let q = query.to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let lower = hay.to_lowercase();
    if lower.len() != hay.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut at = 0usize;
    while let Some(i) = lower[at..].find(&q) {
        let a = at + i;
        let b = a + q.len();
        out.push((a, b));
        at = b;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::parse_markdown;

    #[test]
    fn headings_tables_and_code_get_their_block_structure() {
        let t = Theme::default();
        let doc = parse_markdown(
            "# Title\n\n## Section\n\n| Name | Year |\n| --- | --- |\n| Rust | 2015 |\n\n```\nlet x = 1;\n```",
            None,
        );
        let lay = layout(&doc, &t, 260);
        assert!(
            lay.lines
                .iter()
                .any(|l| l.keep_with_next && l.runs.iter().any(|r| r.text == "Section"))
        );
        let table_cards: Vec<_> = lay
            .lines
            .iter()
            .filter(|l| l.card.is_some_and(|c| c.target.is_none()))
            .collect();
        assert!(!table_cards.is_empty(), "table rows are framed");
        let table_text: String = table_cards
            .iter()
            .flat_map(|l| l.runs.iter())
            .map(|r| r.text.as_str())
            .collect();
        assert!(table_text.contains("Rust"), "{table_text}");
        assert!(
            lay.lines
                .iter()
                .any(|l| l.kind == Kind::Code && l.card.is_some()),
            "code blocks are framed"
        );
    }

    #[test]
    fn inline_ico_stays_on_the_same_line_as_a_long_url() {
        let t = Theme::default();
        let doc = parse_markdown(
            "[![](https://example.com/icon.ico)](https://example.com/page) [en.wikipedia.org/wiki/Large_language_model](https://example.com/page)",
            Some("https://example.com/"),
        );
        let lay = layout(&doc, &t, 300);
        let icon_line = lay
            .lines
            .iter()
            .find(|l| {
                l.runs
                    .iter()
                    .any(|r| r.target == Some(LinkTarget::Media(0)))
            })
            .expect("icon line");
        let text: String = icon_line.runs.iter().map(|r| r.text.as_str()).collect();
        assert!(
            text.contains("en.wikipedia.org/wiki/Large_langua"),
            "{:?}",
            icon_line
                .runs
                .iter()
                .map(|r| r.text.as_str())
                .collect::<Vec<_>>()
        );
        let all: String = lay
            .lines
            .iter()
            .flat_map(|l| l.runs.iter())
            .map(|r| r.text.as_str())
            .collect();
        assert!(
            all.contains("en.wikipedia.org/wiki/Large_language_model"),
            "underscores stay in the URL: {all:?}"
        );
    }

    #[test]
    fn inline_ico_images_replace_the_device_icon_in_chips() {
        let t = Theme::default();
        let doc = parse_markdown(
            "Before ![Site icon](https://example.com/icon.ico) after",
            Some("https://example.com/"),
        );
        let lay = layout(&doc, &t, 200);
        let runs: Vec<&Run> = lay.lines.iter().flat_map(|l| l.runs.iter()).collect();
        let icon = runs
            .iter()
            .find(|r| r.target == Some(LinkTarget::Media(0)))
            .expect("inline image run");
        assert!(!icon.chip, "ICO is not a framed chip");
        assert!(icon.icon.is_some());
        assert!(icon.text.is_empty(), "no alt text for ICO");
        let text: String = runs.iter().map(|r| r.text.as_str()).collect();
        assert!(text.contains("Before"), "{text}");
        assert!(text.contains("after"), "{text}");
        assert!(!text.contains("Site icon"), "{text}");
        let img = Image {
            w: 2,
            h: 2,
            px: vec![gh0st_app::gfx::color::rgb(255, 0, 0); 4],
            alpha: vec![255; 4],
        };
        let r = Rect::new(0, 0, 200, 40);
        let mut canvas = Canvas::new(200, 40);
        canvas.clear(r, t.c.bg);
        draw(
            &mut canvas,
            &t,
            &lay.lines,
            0,
            0,
            r,
            false,
            None,
            None,
            &[Some(img)],
        );
        let px = icon.x + (INLINE_IMAGE_SIZE - 2) / 2;
        let py = (lay.lines[0].h - 2) / 2;
        assert_eq!(canvas.get(px, py), gh0st_app::gfx::color::rgb(255, 0, 0));
    }

    #[test]
    fn links_inside_table_cards_are_focusable_and_drawn_inverted() {
        let t = Theme::default();
        let doc = parse_markdown(
            "| Site | Note |\n| --- | --- |\n| [Example](https://example.com/) | Plain |",
            Some("https://example.com/"),
        );
        let lay = layout(&doc, &t, 260);
        let target = LinkTarget::Link(0);
        let r = Rect::new(0, 0, 260, 120);
        let hits = link_hits(&lay.lines, 0, 0, r);
        assert!(
            hits.iter().any(|(_, hit)| *hit == target),
            "table link has a click and focus hit: {hits:?}"
        );
        let mut plain = Canvas::new(260, 120);
        plain.clear(Rect::new(0, 0, 260, 120), t.c.bg);
        draw(&mut plain, &t, &lay.lines, 0, 0, r, false, None, None, &[]);
        let mut focused = Canvas::new(260, 120);
        focused.clear(Rect::new(0, 0, 260, 120), t.c.bg);
        draw(
            &mut focused,
            &t,
            &lay.lines,
            0,
            0,
            r,
            false,
            Some(target),
            None,
            &[],
        );
        let accent = |c: &Canvas| c.pixels().iter().filter(|p| **p == t.c.accent).count();
        assert!(
            accent(&focused) > accent(&plain),
            "table link focus is visible: plain={} focused={}",
            accent(&plain),
            accent(&focused)
        );
    }

    #[test]
    fn focused_links_are_drawn_inverted() {
        let t = Theme::default();
        let doc = parse_markdown("[link](https://example.com)", None);
        let lay = layout(&doc, &t, 200);
        let r = Rect::new(0, 0, 200, 40);
        let mut plain = Canvas::new(200, 40);
        plain.clear(r, t.c.bg);
        draw(&mut plain, &t, &lay.lines, 0, 0, r, false, None, None, &[]);
        let mut focused = Canvas::new(200, 40);
        focused.clear(r, t.c.bg);
        draw(
            &mut focused,
            &t,
            &lay.lines,
            0,
            0,
            r,
            false,
            Some(LinkTarget::Link(0)),
            None,
            &[],
        );
        let accent = |c: &Canvas| c.pixels().iter().filter(|p| **p == t.c.accent).count();
        assert!(
            accent(&focused) > accent(&plain) + 50,
            "plain={} focused={}",
            accent(&plain),
            accent(&focused)
        );
    }

    #[test]
    fn media_spans_draw_inline_framed_chips_with_fallback_labels() {
        let t = Theme::default();
        let doc = parse_markdown(
            "Before ![Photo](https://example.com/a.png) after ![](https://example.com/b.png) [](gh0st-video:https://example.com/v.mp4) [](gh0st-audio:https://example.com/s.mp3) end",
            Some("https://example.com/"),
        );
        let lay = layout(&doc, &t, 500);
        assert_eq!(lay.lines.len(), 1, "short media chips stay inline");
        assert!(lay.lines.iter().all(|l| l.card.is_none()));
        let runs: Vec<&Run> = lay.lines.iter().flat_map(|l| l.runs.iter()).collect();
        let chips: Vec<&&Run> = runs.iter().filter(|r| r.chip).collect();
        assert_eq!(chips.len(), 4);
        assert_eq!(chips[0].text, "Photo");
        assert_eq!(chips[0].icon, Some("file-image"));
        assert_eq!(chips[1].text, "Image");
        assert_eq!(chips[1].icon, Some("file-image"));
        assert_eq!(chips[2].text, "Video");
        assert_eq!(chips[2].icon, Some("file-video"));
        assert_eq!(chips[3].text, "Audio");
        assert_eq!(chips[3].icon, Some("file-music"));
        let line_text: String = runs.iter().map(|r| r.text.as_str()).collect();
        assert!(line_text.contains("Before"), "{line_text}");
        assert!(line_text.contains("after"), "{line_text}");
        assert!(line_text.contains("end"), "{line_text}");
        assert!(!line_text.contains('['), "{line_text}");

        let r = Rect::new(0, 0, 500, 60);
        let mut canvas = Canvas::new(500, 60);
        canvas.clear(r, t.c.bg);
        draw(&mut canvas, &t, &lay.lines, 0, 0, r, false, None, None, &[]);
        let chip = chips[0];
        assert_eq!(canvas.get(chip.x, 1), mix(t.c.surface, t.c.border, 170));
        assert_eq!(canvas.get(chip.x + 1, 3), t.c.surface);

        let mut focus_canvas = Canvas::new(500, 60);
        focus_canvas.clear(r, t.c.bg);
        draw(
            &mut focus_canvas,
            &t,
            &lay.lines,
            0,
            0,
            r,
            false,
            Some(LinkTarget::Media(0)),
            None,
            &[],
        );
        assert_eq!(focus_canvas.get(chip.x, 1), t.c.accent);
        assert_eq!(focus_canvas.get(chip.x + 1, 3), t.c.accent);

        let long =
            "A very long image description that has more words than fit in a narrow inline chip";
        let doc = parse_markdown(
            &format!("![{long}](https://example.com/a.png)"),
            Some("https://example.com/"),
        );
        let lay = layout(&doc, &t, 120);
        let cards = lay.lines.iter().filter(|l| l.card.is_some()).count();
        assert!(cards >= 2, "long labels wrap inside a framed block");
        let all: String = lay
            .lines
            .iter()
            .map(|l| l.runs.iter().map(|r| r.text.as_str()).collect::<String>())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(all.contains("narrow inline chip"), "{all}");
    }

    #[test]
    fn link_spaces_stay_part_of_the_link_for_underline_and_fill() {
        let t = Theme::default();
        let doc = parse_markdown("[alpha beta gamma](https://example.com)", None);
        let lay = layout(&doc, &t, 200);
        let line = lay
            .lines
            .iter()
            .find(|l| l.runs.iter().any(|r| r.target == Some(LinkTarget::Link(0))))
            .unwrap();
        let linked: Vec<&Run> = line
            .runs
            .iter()
            .filter(|r| r.target == Some(LinkTarget::Link(0)))
            .collect();
        assert!(linked.len() >= 5, "expected words and spaces");
        assert!(
            linked
                .iter()
                .filter(|r| r.text.trim().is_empty())
                .all(|r| r.color == t.c.accent),
            "link spaces must keep the accent colour"
        );
        let spaces = line
            .runs
            .iter()
            .filter(|r| r.text.trim().is_empty() && r.target == Some(LinkTarget::Link(0)))
            .count();
        assert_eq!(spaces, 2, "both spaces belong to the link");

        let r = Rect::new(0, 0, 200, 40);
        let mut focused = Canvas::new(200, 40);
        focused.clear(r, t.c.bg);
        draw(
            &mut focused,
            &t,
            &lay.lines,
            0,
            0,
            r,
            false,
            Some(LinkTarget::Link(0)),
            None,
            &[],
        );
        let space = line
            .runs
            .iter()
            .find(|run| run.text.trim().is_empty() && run.target == Some(LinkTarget::Link(0)))
            .unwrap();
        let x = space.x + space.font.measure(" ") / 2;
        let y = line.h / 2;
        assert_eq!(focused.get(x, y), t.c.accent, "fill covers the gap");
    }
}
