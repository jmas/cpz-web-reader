//! Turns an HTML page into a small Markdown document.
//!
//! It keeps the page's main content, drops navigation, scripts, styles and
//! forms, and maps the tags Markdown can show to their Markdown form. Tags
//! with no Markdown meaning are unwrapped, so their text stays.

use crate::url::resolve_url;
use crate::videos::{encode_audio_ref, encode_video_ref, is_direct_video, player_link};
use dom_smoothie::dom_query::NodeId;
use std::collections::HashMap;

const MAX_NODES: usize = 60_000;
const MAX_DEPTH: usize = 128;

#[derive(Clone, Debug)]
struct Node {
    tag: String,
    text: Option<String>,
    href: Option<String>,
    src: Option<String>,
    alt: Option<String>,
    title: Option<String>,
    aria_label: Option<String>,
    hidden: bool,
    children: Vec<usize>,
}

#[derive(Default)]
struct Attrs {
    href: Option<String>,
    src: Option<String>,
    lazy_src: Option<String>,
    alt: Option<String>,
    title: Option<String>,
    aria_label: Option<String>,
    hidden: bool,
}

struct Dom {
    nodes: Vec<Node>,
}

impl Dom {
    fn new() -> Dom {
        Dom {
            nodes: vec![Node {
                tag: String::new(),
                text: None,
                href: None,
                src: None,
                alt: None,
                title: None,
                aria_label: None,
                hidden: false,
                children: Vec::new(),
            }],
        }
    }

    fn element(tag: &str, attrs: Attrs) -> Node {
        Node {
            tag: tag.to_string(),
            text: None,
            href: attrs.href,
            src: attrs.src,
            alt: attrs.alt,
            title: attrs.title,
            aria_label: attrs.aria_label,
            hidden: attrs.hidden,
            children: Vec::new(),
        }
    }

    fn text(&self, id: usize, out: &mut String, depth: usize) {
        if depth > MAX_DEPTH || self.nodes.len() <= id {
            return;
        }
        let n = &self.nodes[id];
        if n.hidden {
            return;
        }
        if let Some(t) = &n.text {
            out.push_str(t);
            return;
        }
        if n.tag == "br" {
            out.push('\n');
            return;
        }
        for &c in &n.children {
            self.text(c, out, depth + 1);
        }
    }

    fn text_of(&self, id: usize) -> String {
        let mut s = String::new();
        self.text(id, &mut s, 0);
        s
    }

    fn text_len(&self, id: usize, depth: usize) -> usize {
        if depth > MAX_DEPTH || self.nodes.len() <= id {
            return 0;
        }
        let n = &self.nodes[id];
        if n.hidden {
            return 0;
        }
        if let Some(t) = &n.text {
            return t.chars().count();
        }
        let mut total = 0usize;
        for &c in &n.children {
            total = total.saturating_add(self.text_len(c, depth + 1));
            if total > 200_000 {
                break;
            }
        }
        total
    }

    fn find_tag(&self, tag: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.tag == tag && !n.hidden)
    }

    fn main_root(&self, full: bool) -> usize {
        let mut best: Option<(usize, usize)> = None;
        for (i, n) in self.nodes.iter().enumerate() {
            if (n.tag == "article" || n.tag == "main") && !n.hidden {
                let len = self.text_len(i, 0);
                if len > 60 && best.is_none_or(|(_, b)| len > b) {
                    best = Some((i, len));
                }
            }
        }
        if !full && let Some((i, _)) = best {
            return i;
        }
        self.find_tag("body")
            .or_else(|| self.find_tag("html"))
            .unwrap_or(0)
    }

    fn title(&self) -> String {
        if let Some(i) = self
            .nodes
            .iter()
            .position(|n| n.tag == "title" && !n.hidden)
        {
            let t = collapse(&self.text_of(i));
            if !t.is_empty() {
                return t;
            }
        }
        if let Some(i) = self.nodes.iter().position(|n| n.tag == "h1" && !n.hidden) {
            let t = collapse(&self.text_of(i));
            if !t.is_empty() {
                return t;
            }
        }
        String::new()
    }
}

/// Converts an HTML page, keeping the article content and dropping page
/// chrome. `base` resolves relative links.
pub fn html_to_markdown(html: &str, base: Option<&str>) -> (String, String) {
    convert_html(html, base, false)
}

/// Converts every visible part of an HTML page, including its header,
/// navigation, sidebars and footer. Hidden elements and scripts stay out.
pub fn visible_page_markdown(html: &str, base: Option<&str>) -> (String, String) {
    convert_html(html, base, true)
}

fn convert_html(html: &str, base: Option<&str>, full: bool) -> (String, String) {
    let dom = parse_html(html);
    let root = dom.main_root(full);
    let title = dom.title();
    let mut r = Render {
        dom: &dom,
        base,
        out: String::new(),
        full,
        chrome: false,
    };
    for &c in &dom.nodes[root].children {
        r.node(c);
    }
    let mut md = r.out.trim().to_string();
    md = tidy(&md);
    if !title.is_empty() {
        let first_heading = md.lines().find_map(|l| {
            l.trim()
                .strip_prefix("# ")
                .or_else(|| l.trim().strip_prefix("## "))
        });
        let duplicate = first_heading.is_some_and(|h| {
            h.trim()
                .trim_end_matches('#')
                .trim()
                .eq_ignore_ascii_case(title.trim())
        });
        if !duplicate {
            md = format!("# {}\n\n{md}", escape_inline(&title));
        }
    }
    (title, md)
}

/// Extracts the page's main article with Firefox Readability and returns
/// its title and Markdown body. None when Readability can't pick an article.
pub fn readable_markdown(html: &str, url: &str) -> Option<(String, String)> {
    let cfg = dom_smoothie::Config {
        max_elements_to_parse: 30_000,
        text_mode: dom_smoothie::TextMode::Markdown,
        strict_visibility: true,
        ..Default::default()
    };
    let doc = dom_smoothie::dom_query::Document::from(html.to_string());
    let cards = card_image_links(&doc, url);
    for node in doc.select("video").nodes() {
        let title = node
            .attr("title")
            .or_else(|| node.attr("aria-label"))
            .map(|s| collapse(&s))
            .unwrap_or_default();
        let src = node
            .attr("src")
            .and_then(|s| resolve_src(Some(url), s.as_ref()))
            .or_else(|| {
                node.descendants().into_iter().find_map(|c| {
                    c.node_name()
                        .is_some_and(|n| n.eq_ignore_ascii_case("source"))
                        .then(|| c.attr("src"))
                        .flatten()
                        .and_then(|s| resolve_src(Some(url), s.as_ref()))
                })
            });
        let rep = match src {
            Some(src) => video_anchor(&src, &title),
            None => String::new(),
        };
        node.replace_with_html(rep);
    }
    for node in doc.select("audio").nodes() {
        let title = node
            .attr("title")
            .or_else(|| node.attr("aria-label"))
            .map(|s| collapse(&s))
            .unwrap_or_default();
        let src = node
            .attr("src")
            .and_then(|s| resolve_src(Some(url), s.as_ref()))
            .or_else(|| {
                node.descendants().into_iter().find_map(|c| {
                    c.node_name()
                        .is_some_and(|n| n.eq_ignore_ascii_case("source"))
                        .then(|| c.attr("src"))
                        .flatten()
                        .and_then(|s| resolve_src(Some(url), s.as_ref()))
                })
            });
        let rep = match src {
            Some(src) => audio_anchor(&src, &title),
            None => String::new(),
        };
        node.replace_with_html(rep);
    }
    let iframes: Vec<_> = doc.select("iframe").nodes().to_vec();
    for node in iframes {
        let Some(src) = node
            .attr("src")
            .and_then(|s| resolve_src(Some(url), s.as_ref()))
        else {
            continue;
        };
        let title = node
            .attr("title")
            .or_else(|| node.attr("aria-label"))
            .map(|s| collapse(&s))
            .unwrap_or_default();
        if let Some((watch, _)) = player_link(&src) {
            node.replace_with_html(video_anchor(&watch, &title));
        } else if is_direct_video(&src) {
            node.replace_with_html(video_anchor(&src, &title));
        }
    }
    // Menus, infoboxes and edit controls are chrome, not readable text.
    for sel in [
        "script, style, noscript, template, svg, canvas, iframe, form, button, input, select, textarea, nav, footer, aside",
        ".infobox, .navbox, .vertical-navbox, .sidebar, .mw-editsection, .reference, .reflist, .references, .toc, #toc, .catlinks, .metadata, .mw-jump-link, .printfooter, .ambox, .sistersitebox, .mw-authority-control, .shortdescription, .hatnote",
    ] {
        doc.select(sel).remove();
    }
    let mut r = dom_smoothie::Readability::with_document(doc, Some(url), Some(cfg)).ok()?;
    let a = r
        .parse_with_policy(dom_smoothie::ParsePolicy::Moderate)
        .ok()?;
    let md = a.text_content.trim().to_string();
    if md.is_empty() {
        return None;
    }
    Some((clean_title(a.title.trim()), restore_card_links(&md, &cards)))
}

/// An anchor whose text and URL describe one of the page's unwrapped images,
/// usually a card image and its title link in the same container.
struct CardLink {
    text: String,
    url: String,
}

fn card_image_links(
    doc: &dom_smoothie::dom_query::Document,
    base: &str,
) -> HashMap<String, CardLink> {
    let mut anchors: Vec<(String, String, Vec<NodeId>)> = Vec::new();
    for node in doc.select("a").nodes() {
        let Some(href) = node.attr("href") else {
            continue;
        };
        let Some(url) = resolve_src(Some(base), href.as_ref()) else {
            continue;
        };
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            continue;
        }
        let text = collapse(&node.text());
        if text.is_empty() {
            continue;
        }
        let ancestors = node.ancestors(None);
        if ancestors.iter().any(|p| {
            p.node_name().is_some_and(|n| {
                matches!(
                    n.to_ascii_lowercase().as_str(),
                    "nav" | "header" | "footer" | "aside" | "script" | "style" | "form"
                )
            })
        }) {
            continue;
        }
        anchors.push((text, url, ancestors.into_iter().map(|p| p.id).collect()));
    }
    let mut out: HashMap<String, CardLink> = HashMap::new();
    for node in doc.select("img").nodes() {
        if node
            .ancestors(Some(4))
            .iter()
            .any(|p| p.node_name().is_some_and(|n| n.eq_ignore_ascii_case("a")))
        {
            continue;
        }
        let src = [
            "src",
            "data-src",
            "data-lazy-src",
            "data-original",
            "data-lazy",
            "data-url",
        ]
        .iter()
        .find_map(|a| node.attr(a))
        .map(|s| s.to_string())
        .unwrap_or_default();
        let Some(url) = resolve_src(Some(base), &src) else {
            continue;
        };
        let alt = collapse(
            node.attr("alt")
                .or_else(|| node.attr("title"))
                .or_else(|| node.attr("aria-label"))
                .as_deref()
                .unwrap_or(""),
        );
        if alt.is_empty() {
            continue;
        }
        let ancestors: Vec<NodeId> = node.ancestors(Some(5)).into_iter().map(|p| p.id).collect();
        let mut best: Option<(&str, &str, u32)> = None;
        for anc in ancestors {
            for (text, href, anchor_anc) in &anchors {
                if !anchor_anc.contains(&anc) {
                    continue;
                }
                let score = title_similarity(&alt, text);
                if score >= 60 && best.is_none_or(|(_, _, b)| score > b) {
                    best = Some((text, href, score));
                }
            }
            if best.is_some() {
                break;
            }
        }
        if let Some((text, href, _)) = best {
            out.entry(url_key(&url)).or_insert_with(|| CardLink {
                text: text.to_string(),
                url: href.to_string(),
            });
        }
    }
    out
}

fn url_key(url: &str) -> String {
    decode_entities(url)
}

fn title_tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            for l in ch.to_lowercase() {
                cur.push(l);
            }
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub(crate) fn title_similarity(a: &str, b: &str) -> u32 {
    let ta = title_tokens(a);
    let tb = title_tokens(b);
    if ta.is_empty() || tb.is_empty() {
        return 0;
    }
    let common = ta.iter().filter(|t| tb.iter().any(|u| u == *t)).count() as u32;
    let total = ta.len().max(tb.len()) as u32;
    common * 100 / total
}

fn parse_md_image(line: &str) -> Option<(String, String)> {
    let t = line.trim();
    if !t.starts_with("![") || !t.ends_with(')') {
        return None;
    }
    let close = t.find("](")?;
    Some((
        decode_entities(&t[2..close]),
        decode_entities(&t[close + 2..t.len() - 1]),
    ))
}

fn escape_md_label(s: &str) -> String {
    let mut out = String::new();
    for ch in collapse(s).chars() {
        match ch {
            '[' | ']' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn restore_card_links(md: &str, cards: &HashMap<String, CardLink>) -> String {
    if cards.is_empty() {
        return md.to_string();
    }
    let mut out = String::with_capacity(md.len() + 256);
    for line in md.lines() {
        let t = line.trim();
        if let Some((alt, img_url)) = parse_md_image(t)
            && let Some(card) = cards.get(&url_key(&img_url))
        {
            let same = title_tokens(&alt) == title_tokens(&card.text);
            out.push_str(&format!("[{t}]({})", card.url));
            if !same {
                out.push_str(&format!(
                    "\n\n[{}]({})",
                    escape_md_label(&card.text),
                    card.url
                ));
            }
            out.push('\n');
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

/// Longest prose line, number of substantial lines, and total prose size.
fn readable_stats(md: &str) -> (usize, usize, usize) {
    use crate::markdown::{Block, parse_markdown};
    let doc = parse_markdown(md, None);
    let mut longest = 0usize;
    let mut substantial = 0usize;
    let mut total = 0usize;
    for block in &doc.blocks {
        let spans = match block {
            Block::Heading { spans, .. } | Block::Paragraph(spans) | Block::Quote(spans) => spans,
            Block::ListItem { spans, .. } => spans,
            Block::Code(code) => {
                let n = code.trim().chars().count();
                if n > 0 {
                    longest = longest.max(n);
                    if n >= 90 {
                        substantial += 1;
                    }
                    total += n;
                }
                continue;
            }
            Block::Table { rows, .. } => {
                for row in rows {
                    let text: String = row
                        .iter()
                        .flatten()
                        .filter(|s| s.style.media.is_none())
                        .map(|s| s.text.as_str())
                        .collect();
                    let n = text.trim().chars().count();
                    if n > 0 {
                        longest = longest.max(n);
                        if n >= 90 {
                            substantial += 1;
                        }
                        total += n;
                    }
                }
                continue;
            }
            Block::Rule => continue,
        };
        let text: String = spans
            .iter()
            .filter(|s| s.style.media.is_none())
            .map(|s| s.text.as_str())
            .collect();
        let text = text.trim();
        let n = text.chars().count();
        if n == 0 {
            continue;
        }
        longest = longest.max(n);
        if n >= 90 {
            substantial += 1;
        }
        total += n;
    }
    (longest, substantial, total)
}

/// True when extracted Markdown has no real prose paragraphs, only image
/// placeholders or a few short captions. Readability sometimes picks such a
/// sidebar block on a listing page.
fn readable_is_thin(md: &str) -> bool {
    let (longest, substantial, total) = readable_stats(md);
    longest < 120 && substantial < 2 && total < 400
}

/// The readable article, falling back to the page converter when Readability
/// picks a tiny wrong block (often an author bio on a listing page).
pub fn readable_or_fallback(html: &str, url: &str) -> (String, String) {
    let readable = readable_markdown(html, url);
    let Some((title, md)) = readable else {
        return html_to_markdown(html, Some(url));
    };
    let stats = readable_stats(&md);
    let thin = readable_is_thin(&md);
    if !md.trim().is_empty() && !thin && stats.2 >= 3000 {
        return (title, md);
    }
    let (fallback_title, fallback_md) = html_to_markdown(html, Some(url));
    if !md.trim().is_empty() && !thin {
        let f_stats = readable_stats(&fallback_md);
        let clearly_richer =
            f_stats.2 > stats.2.saturating_mul(3) && f_stats.2 > stats.2.saturating_add(1000);
        if !clearly_richer {
            return (title, md);
        }
    }
    let title = if title.trim().is_empty() {
        fallback_title.clone()
    } else {
        title
    };
    // Drop the fallback title heading when the top bar already names it.
    let prefix = format!("# {}", fallback_title.trim());
    let body = fallback_md
        .strip_prefix(&prefix)
        .map(|rest| rest.trim_start_matches('\n').trim_start().to_string())
        .filter(|rest| !rest.is_empty())
        .unwrap_or(fallback_md);
    (title, body)
}

/// Strips a tab title's site suffix: "Rust - Wikipedia" gives "Rust".
fn clean_title(title: &str) -> String {
    let t = title.trim();
    for sep in [" - ", " | ", " — ", " – "] {
        if let Some((head, tail)) = t.rsplit_once(sep)
            && !head.trim().is_empty()
            && tail.trim().chars().count() <= 30
            && head.trim().chars().count() >= 2
        {
            return head.trim().to_string();
        }
    }
    t.to_string()
}

fn resolve_src(base: Option<&str>, raw: &str) -> Option<String> {
    let src = raw.trim();
    if src.is_empty()
        || src.starts_with("data:")
        || src.starts_with("blob:")
        || src.starts_with("javascript:")
    {
        return None;
    }
    match base {
        Some(b) => resolve_url(b, src),
        None => {
            (src.starts_with("http://") || src.starts_with("https://")).then(|| src.to_string())
        }
    }
}

fn clean_media_label(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        match ch {
            '[' | ']' | '\\' => out.push(' '),
            c if c.is_whitespace() => out.push(' '),
            c => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn video_anchor(url: &str, title: &str) -> String {
    let label = clean_media_label(title);
    let label = if label.is_empty() { "Video" } else { &label };
    format!(
        "<p><a href=\"{}\">{}</a></p>",
        encode_video_ref(url),
        escape_html(label)
    )
}

fn markdown_video(out: &mut String, url: &str, title: &str) {
    let label = clean_media_label(title);
    out.push('[');
    if label.is_empty() {
        out.push_str("Video");
    } else {
        out.push_str(&label);
    }
    out.push_str("](");
    out.push_str(&encode_video_ref(url));
    out.push(')');
}

fn audio_anchor(url: &str, title: &str) -> String {
    let label = clean_media_label(title);
    let label = if label.is_empty() { "Audio" } else { &label };
    format!(
        "<p><a href=\"{}\">{}</a></p>",
        encode_audio_ref(url),
        escape_html(label)
    )
}

fn markdown_audio(out: &mut String, url: &str, title: &str) {
    let label = clean_media_label(title);
    out.push('[');
    if label.is_empty() {
        out.push_str("Audio");
    } else {
        out.push_str(&label);
    }
    out.push_str("](");
    out.push_str(&encode_audio_ref(url));
    out.push(')');
}

/// Collapses runs of blank lines and trailing spaces, keeping code fences.
fn tidy(md: &str) -> String {
    let mut out = String::with_capacity(md.len());
    let mut blank = 0u8;
    let mut fence = false;
    for line in md.lines() {
        let t = line.trim_end();
        if t.trim_start().starts_with("```") {
            fence = !fence;
        }
        if !fence && t.trim().is_empty() {
            if blank < 2 {
                out.push('\n');
                blank += 1;
            }
            continue;
        }
        blank = 0;
        out.push_str(t);
        out.push('\n');
    }
    out.trim().to_string()
}

struct Render<'a> {
    dom: &'a Dom,
    base: Option<&'a str>,
    out: String,
    full: bool,
    chrome: bool,
}

impl Render<'_> {
    fn block(&mut self) {
        if self.out.is_empty() {
            return;
        }
        while self.out.ends_with(' ') || self.out.ends_with('\t') {
            self.out.pop();
        }
        if !self.out.ends_with('\n') {
            self.out.push_str("\n\n");
        } else if !self.out.ends_with("\n\n") {
            self.out.push('\n');
        }
    }

    fn push_text(&mut self, text: &str) {
        let leading = text.chars().next().is_some_and(char::is_whitespace);
        let trailing = text.chars().last().is_some_and(char::is_whitespace);
        let words: Vec<&str> = text.split_whitespace().collect();
        if words.is_empty() {
            if leading && !self.out.is_empty() && !self.out.ends_with(char::is_whitespace) {
                self.out.push(' ');
            }
            return;
        }
        if leading && !self.out.is_empty() && !self.out.ends_with(char::is_whitespace) {
            self.out.push(' ');
        }
        self.out.push_str(&words.join(" "));
        if trailing && !self.out.ends_with(char::is_whitespace) {
            self.out.push(' ');
        }
    }

    fn inline_children(&mut self, id: usize) {
        for &c in &self.dom.nodes[id].children.clone() {
            self.node(c);
        }
    }

    fn node(&mut self, id: usize) {
        if id >= self.dom.nodes.len() {
            return;
        }
        let n = &self.dom.nodes[id];
        if n.hidden {
            return;
        }
        if let Some(text) = &n.text {
            let text = text.clone();
            self.push_text(&text);
            return;
        }
        match n.tag.as_str() {
            "script" | "style" | "noscript" | "template" | "svg" | "canvas" | "head" | "source"
            | "track" | "map" | "object" | "embed" | "input" | "select" | "option" | "textarea" => {
            }
            "form" => {
                if self.full {
                    self.block();
                    self.inline_children(id);
                    self.block();
                }
            }
            "nav" | "header" | "footer" | "aside" => {
                if self.full && !self.chrome {
                    let mut sub = Render {
                        dom: self.dom,
                        base: self.base,
                        out: String::new(),
                        full: true,
                        chrome: true,
                    };
                    sub.inline_children(id);
                    let inner = sub.out.trim();
                    if !inner.is_empty() {
                        self.block();
                        for line in inner.lines() {
                            self.out.push_str("> ");
                            self.out.push_str(line.trim_end());
                            self.out.push('\n');
                        }
                        self.block();
                    }
                } else if self.full {
                    self.block();
                    self.inline_children(id);
                    self.block();
                }
            }
            "button" => {
                if self.full {
                    self.inline_children(id);
                }
            }
            "video" => {
                let src = n
                    .src
                    .as_deref()
                    .and_then(|s| resolve_src(self.base, s))
                    .or_else(|| {
                        self.dom.nodes[id].children.iter().find_map(|&c| {
                            let cn = &self.dom.nodes[c];
                            (cn.tag == "source")
                                .then_some(cn.src.as_deref())
                                .flatten()
                                .and_then(|s| resolve_src(self.base, s))
                        })
                    });
                let title = n.title.as_deref().or(n.aria_label.as_deref()).unwrap_or("");
                self.block();
                if let Some(url) = src {
                    markdown_video(&mut self.out, &url, title);
                }
                self.out.push('\n');
                self.block();
            }
            "audio" => {
                let src = n
                    .src
                    .as_deref()
                    .and_then(|s| resolve_src(self.base, s))
                    .or_else(|| {
                        self.dom.nodes[id].children.iter().find_map(|&c| {
                            let cn = &self.dom.nodes[c];
                            (cn.tag == "source")
                                .then_some(cn.src.as_deref())
                                .flatten()
                                .and_then(|s| resolve_src(self.base, s))
                        })
                    });
                let title = n.title.as_deref().or(n.aria_label.as_deref()).unwrap_or("");
                self.block();
                if let Some(url) = src {
                    markdown_audio(&mut self.out, &url, title);
                }
                self.out.push('\n');
                self.block();
            }
            "iframe" => {
                let src = n.src.as_deref().and_then(|s| resolve_src(self.base, s));
                let title = n.title.as_deref().or(n.aria_label.as_deref()).unwrap_or("");
                if let Some(src) = src {
                    if let Some((watch, _)) = player_link(&src) {
                        markdown_video(&mut self.out, &watch, title);
                    } else if is_direct_video(&src) {
                        markdown_video(&mut self.out, &src, title);
                    }
                }
            }
            "img" => {
                let src = n.src.as_deref().and_then(|s| resolve_src(self.base, s));
                let alt = clean_media_label(n.alt.as_deref().unwrap_or(""));
                match src {
                    Some(url) => {
                        self.out.push_str("![");
                        self.out.push_str(&alt);
                        self.out.push_str("](");
                        self.out.push_str(&url);
                        self.out.push(')');
                    }
                    None if !alt.is_empty() => self.out.push_str(&alt),
                    None => {}
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = n.tag[1..].parse::<usize>().unwrap_or(1).clamp(1, 6);
                self.block();
                self.out.push_str(&"#".repeat(level));
                self.out.push(' ');
                self.inline_children(id);
                self.out.push('\n');
                self.block();
            }
            "p" => {
                self.block();
                self.inline_children(id);
                self.block();
            }
            "br" => self.out.push('\n'),
            "hr" => {
                self.block();
                self.out.push_str("---\n");
                self.block();
            }
            "pre" => {
                let text = self.dom.text_of(id);
                self.block();
                self.out.push_str("```\n");
                self.out.push_str(text.trim_matches('\n'));
                self.out.push_str("\n```\n");
                self.block();
            }
            "code" => {
                let text = self.dom.text_of(id).replace('`', "'");
                self.out.push('`');
                self.out.push_str(&text);
                self.out.push('`');
            }
            "strong" | "b" | "em" | "i" => {
                let mut sub = Render {
                    dom: self.dom,
                    base: self.base,
                    out: String::new(),
                    full: self.full,
                    chrome: self.chrome,
                };
                sub.inline_children(id);
                let inner = sub.out.trim();
                if !inner.is_empty() {
                    let mark = if matches!(n.tag.as_str(), "strong" | "b") {
                        "**"
                    } else {
                        "*"
                    };
                    self.out.push_str(mark);
                    self.out.push_str(inner);
                    self.out.push_str(mark);
                }
            }
            "a" => {
                let href = n.href.clone();
                let url = href.as_deref().and_then(|h| match self.base {
                    Some(b) => resolve_url(b, h),
                    None => {
                        let h = h.trim();
                        if h.starts_with("http://") || h.starts_with("https://") {
                            Some(h.to_string())
                        } else {
                            None
                        }
                    }
                });
                match url {
                    Some(url) => {
                        // An anchor may wrap block elements (news cards do).
                        // Render its label flat so the Markdown link stays on
                        // one line and the parser can open it.
                        let mut sub = Render {
                            dom: self.dom,
                            base: self.base,
                            out: String::new(),
                            full: self.full,
                            chrome: self.chrome,
                        };
                        sub.inline_children(id);
                        let label = collapse(&sub.out);
                        if label.is_empty() {
                            return;
                        }
                        self.out.push('[');
                        self.out.push_str(&label);
                        self.out.push_str("](");
                        self.out.push_str(&url);
                        self.out.push(')');
                    }
                    None => self.inline_children(id),
                }
            }
            "blockquote" => {
                let mut sub = Render {
                    dom: self.dom,
                    base: self.base,
                    out: String::new(),
                    full: self.full,
                    chrome: self.chrome,
                };
                sub.inline_children(id);
                let inner = sub.out.trim().to_string();
                if !inner.is_empty() {
                    self.block();
                    for line in inner.lines() {
                        self.out.push_str("> ");
                        self.out.push_str(line.trim_end());
                        self.out.push('\n');
                    }
                    self.block();
                }
            }
            "ul" | "ol" => {
                self.block();
                let ordered = n.tag == "ol";
                self.list(id, ordered, 0);
                self.block();
            }
            "li" => {
                self.block();
                self.out.push_str("- ");
                self.inline_children(id);
                self.out.push('\n');
                self.block();
            }
            "table" => self.table(id),
            "div" | "section" | "article" | "main" | "figure" | "figcaption" | "details"
            | "summary" | "dl" | "dt" | "dd" | "address" | "fieldset" | "center" => {
                self.block();
                self.inline_children(id);
                self.block();
            }
            _ => self.inline_children(id),
        }
    }

    fn list(&mut self, id: usize, ordered: bool, depth: usize) {
        let children = self.dom.nodes[id].children.clone();
        let mut number = 0usize;
        for c in children {
            let n = &self.dom.nodes[c];
            if n.hidden {
                continue;
            }
            if n.tag == "li" {
                number += 1;
                if !self.out.is_empty() && !self.out.ends_with('\n') {
                    self.out.push('\n');
                }
                for _ in 0..depth.min(8) {
                    self.out.push_str("  ");
                }
                if ordered {
                    self.out.push_str(&format!("{number}. "));
                } else {
                    self.out.push_str("- ");
                }
                let li_children = n.children.clone();
                let mut nested = Vec::new();
                for lc in li_children {
                    let lt = self.dom.nodes[lc].tag.clone();
                    if lt == "ul" || lt == "ol" {
                        nested.push((lc, lt == "ol"));
                    } else {
                        self.node(lc);
                    }
                }
                while self.out.ends_with(' ') {
                    self.out.pop();
                }
                if !self.out.ends_with('\n') {
                    self.out.push('\n');
                }
                for (nid, ord) in nested {
                    self.list(nid, ord, depth + 1);
                }
            } else if n.tag == "ul" || n.tag == "ol" {
                let ord = n.tag == "ol";
                self.list(c, ord, depth);
            } else {
                self.node(c);
            }
        }
    }

    fn is_data_table(&self, id: usize) -> bool {
        let children = &self.dom.nodes[id].children;
        let mut rows = 0usize;
        let mut has_th = false;
        for &c in children {
            if self.dom.nodes[c].tag != "tr" {
                continue;
            }
            rows += 1;
            for &cell in &self.dom.nodes[c].children {
                let tag = self.dom.nodes[cell].tag.as_str();
                if tag == "th" {
                    has_th = true;
                }
                if (tag == "td" || tag == "th") && self.has_table_block_desc(cell) {
                    return false;
                }
            }
        }
        rows > 0 && has_th
    }

    fn has_table_block_desc(&self, id: usize) -> bool {
        for &c in &self.dom.nodes[id].children {
            let tag = self.dom.nodes[c].tag.as_str();
            if matches!(
                tag,
                "table"
                    | "div"
                    | "section"
                    | "article"
                    | "main"
                    | "form"
                    | "ul"
                    | "ol"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
                    | "blockquote"
                    | "pre"
                    | "nav"
                    | "header"
                    | "footer"
                    | "aside"
            ) || self.has_table_block_desc(c)
            {
                return true;
            }
        }
        false
    }

    fn layout_table(&mut self, id: usize) {
        let rows = self.dom.nodes[id].children.clone();
        self.block();
        for row in rows {
            if self.dom.nodes[row].tag != "tr" {
                continue;
            }
            let cells = self.dom.nodes[row].children.clone();
            let mut parts: Vec<String> = Vec::new();
            let mut blocky = false;
            for cell in cells {
                let tag = self.dom.nodes[cell].tag.as_str();
                if tag != "td" && tag != "th" {
                    continue;
                }
                let mut sub = Render {
                    dom: self.dom,
                    base: self.base,
                    out: String::new(),
                    full: self.full,
                    chrome: self.chrome,
                };
                sub.inline_children(cell);
                let text = sub.out.trim().to_string();
                if text.is_empty() {
                    continue;
                }
                if text.contains('\n') {
                    blocky = true;
                }
                parts.push(text);
            }
            if parts.is_empty() {
                continue;
            }
            if parts.len() == 1
                && (parts[0].contains('\n')
                    || parts[0].starts_with("- ")
                    || parts[0].starts_with("> "))
            {
                blocky = true;
            }
            if blocky {
                for part in parts {
                    self.block();
                    self.out.push_str(&part);
                    self.out.push('\n');
                    self.block();
                }
            } else {
                let line = parts
                    .iter()
                    .map(|p| collapse(p))
                    .filter(|p| !p.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                if !line.is_empty() {
                    if !self.out.is_empty() && !self.out.ends_with('\n') {
                        self.out.push('\n');
                    }
                    self.out.push_str("- ");
                    self.out.push_str(&line);
                    self.out.push('\n');
                }
            }
        }
        self.block();
    }

    fn table(&mut self, id: usize) {
        if !self.is_data_table(id) {
            self.layout_table(id);
            return;
        }
        let rows = self.dom.nodes[id].children.clone();
        let mut table: Vec<Vec<String>> = Vec::new();
        for c in rows {
            if self.dom.nodes[c].tag != "tr" {
                continue;
            }
            let cells = self.dom.nodes[c].children.clone();
            let mut row = Vec::new();
            for cell in cells {
                let tag = self.dom.nodes[cell].tag.as_str();
                if tag != "td" && tag != "th" {
                    continue;
                }
                let mut sub = Render {
                    dom: self.dom,
                    base: self.base,
                    out: String::new(),
                    full: self.full,
                    chrome: self.chrome,
                };
                sub.inline_children(cell);
                let text = collapse(&sub.out).replace('|', "\\|");
                row.push(text);
            }
            if !row.is_empty() {
                table.push(row);
            }
        }
        if table.is_empty() {
            return;
        }
        let cols = table.iter().map(Vec::len).max().unwrap_or(1).max(1);
        self.block();
        for (ri, row) in table.iter().enumerate() {
            self.out.push('|');
            for ci in 0..cols {
                self.out.push(' ');
                if let Some(cell) = row.get(ci) {
                    self.out.push_str(cell);
                }
                self.out.push_str(" |");
            }
            self.out.push('\n');
            if ri == 0 {
                self.out.push('|');
                for _ in 0..cols {
                    self.out.push_str(" --- |");
                }
                self.out.push('\n');
            }
        }
        self.block();
    }
}

fn parse_html(input: &str) -> Dom {
    let mut dom = Dom::new();
    let mut stack: Vec<usize> = vec![0];
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let Some(lt_rel) = input[i..].find('<') else {
            let text = decode_entities(&input[i..]);
            add_text(&mut dom, &stack, &text);
            break;
        };
        let lt = i + lt_rel;
        if lt > i {
            let text = decode_entities(&input[i..lt]);
            add_text(&mut dom, &stack, &text);
        }
        if input[lt..].starts_with("<!--") {
            i = input[lt + 4..]
                .find("-->")
                .map(|p| lt + 4 + p + 3)
                .unwrap_or(bytes.len());
            continue;
        }
        if input[lt..].starts_with("<![CDATA[") {
            let end = input[lt + 9..]
                .find("]]>")
                .map(|p| lt + 9 + p)
                .unwrap_or(bytes.len());
            add_text(&mut dom, &stack, &input[lt + 9..end]);
            i = (end + 3).min(bytes.len());
            continue;
        }
        if input[lt..].starts_with("<!") || input[lt..].starts_with("<?") {
            i = input[lt..]
                .find('>')
                .map(|p| lt + p + 1)
                .unwrap_or(bytes.len());
            continue;
        }
        if input[lt..].starts_with("</") {
            let Some(end_rel) = input[lt + 2..].find('>') else {
                break;
            };
            let end = lt + 2 + end_rel;
            let name = input[lt + 2..end]
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if let Some(pos) = stack.iter().rposition(|&id| dom.nodes[id].tag == name)
                && pos > 0
            {
                stack.truncate(pos);
            }
            i = end + 1;
            continue;
        }
        let Some(end) = tag_end(input, lt + 1) else {
            break;
        };
        let inside = &input[lt + 1..end];
        let trimmed = inside.trim();
        let self_closing = trimmed.ends_with('/');
        let body = trimmed.strip_suffix('/').unwrap_or(trimmed).trim_start();
        let mut cut = body.len();
        for (k, ch) in body.char_indices() {
            if ch.is_whitespace() {
                cut = k;
                break;
            }
        }
        let tag = body[..cut].to_ascii_lowercase();
        let attrs = &body[cut..];
        i = end + 1;
        if tag.is_empty()
            || !tag
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b':')
        {
            continue;
        }
        if tag == "script" || tag == "style" {
            let close = format!("</{tag}");
            if let Some(p) = find_ci(input, &close, i) {
                i = input[p..]
                    .find('>')
                    .map(|q| p + q + 1)
                    .unwrap_or(bytes.len());
            } else {
                i = bytes.len();
            }
            continue;
        }
        let mut parsed = attrs_of(attrs);
        parsed.hidden =
            parsed.hidden || stack.len() > 1 && dom.nodes[*stack.last().unwrap_or(&0)].hidden;
        if dom.nodes.len() >= MAX_NODES {
            continue;
        }
        let id = dom.nodes.len();
        dom.nodes.push(Dom::element(&tag, parsed));
        let parent = *stack.last().unwrap_or(&0);
        dom.nodes[parent].children.push(id);
        let void = matches!(
            tag.as_str(),
            "area"
                | "base"
                | "br"
                | "col"
                | "embed"
                | "hr"
                | "img"
                | "input"
                | "link"
                | "meta"
                | "param"
                | "source"
                | "track"
                | "wbr"
        );
        if !self_closing && !void && stack.len() < MAX_DEPTH {
            stack.push(id);
        }
    }
    dom
}

fn tag_end(input: &str, from: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut quote = 0u8;
    let mut i = from;
    while i < bytes.len() {
        let b = bytes[i];
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
        } else if b == b'"' || b == b'\'' {
            quote = b;
        } else if b == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn find_ci(hay: &str, needle: &str, from: usize) -> Option<usize> {
    let h = hay.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || from >= h.len() || h.len() - from < n.len() {
        return None;
    }
    for i in from..=h.len() - n.len() {
        if h[i..i + n.len()].eq_ignore_ascii_case(n) {
            return Some(i);
        }
    }
    None
}

/// Reads the attributes the converter keeps.
fn attrs_of(attrs: &str) -> Attrs {
    let b = attrs.as_bytes();
    let mut i = 0usize;
    let mut out = Attrs::default();
    while i < b.len() {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let start = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' && b[i] != b'/' {
            i += 1;
        }
        let name = attrs[start..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                i += 1;
                let vs = i;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                value = attrs[vs..i].to_string();
                if i < b.len() {
                    i += 1;
                }
            } else {
                let vs = i;
                while i < b.len() && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                value = attrs[vs..i].to_string();
            }
        }
        if name == "hidden" || (name == "aria-hidden" && value.eq_ignore_ascii_case("true")) {
            out.hidden = true;
        }
        let decoded = decode_entities(&value);
        if name == "style" && style_hides(&decoded) {
            out.hidden = true;
        }
        match name.as_str() {
            "href" if out.href.is_none() => out.href = Some(decoded),
            "src" if usable_src(&decoded) => out.src = Some(decoded),
            "data-src" | "data-lazy-src" | "data-original" | "data-lazy" | "data-url"
                if usable_src(&decoded) && out.lazy_src.is_none() =>
            {
                out.lazy_src = Some(decoded);
            }
            "alt" if out.alt.is_none() => out.alt = Some(decoded),
            "title" if out.title.is_none() => out.title = Some(decoded),
            "aria-label" if out.aria_label.is_none() => out.aria_label = Some(decoded),
            _ => {}
        }
    }
    if out.src.is_none() {
        out.src = out.lazy_src.take();
    }
    out
}

fn usable_src(s: &str) -> bool {
    let s = s.trim();
    !s.is_empty()
        && !s.starts_with("data:")
        && !s.starts_with("blob:")
        && !s.starts_with("javascript:")
}

fn style_hides(style: &str) -> bool {
    style.split(';').any(|decl| {
        let Some((name, value)) = decl.split_once(':') else {
            return false;
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim().to_ascii_lowercase();
        (name == "display" && value == "none")
            || (name == "visibility" && matches!(value.as_str(), "hidden" | "collapse"))
            || (name == "opacity" && value.parse::<f32>().is_ok_and(|v| v <= 0.0))
    })
}

fn add_text(dom: &mut Dom, stack: &[usize], text: &str) {
    if text.is_empty() || dom.nodes.len() >= MAX_NODES {
        return;
    }
    let parent = *stack.last().unwrap_or(&0);
    let id = dom.nodes.len();
    dom.nodes.push(Node {
        tag: String::new(),
        text: Some(text.to_string()),
        href: None,
        src: None,
        alt: None,
        title: None,
        aria_label: None,
        hidden: false,
        children: Vec::new(),
    });
    dom.nodes[parent].children.push(id);
}

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        let after = &rest[p + 1..];
        let Some(end) = after.find(';').filter(|&e| e <= 12) else {
            out.push('&');
            rest = after;
            continue;
        };
        let ent = &after[..end];
        let decoded = match ent {
            "amp" => Some("&".to_string()),
            "lt" => Some("<".to_string()),
            "gt" => Some(">".to_string()),
            "quot" => Some("\"".to_string()),
            "apos" => Some("'".to_string()),
            "nbsp" | "ensp" | "emsp" | "thinsp" => Some(" ".to_string()),
            "mdash" | "ndash" | "minus" => Some("-".to_string()),
            "hellip" => Some("...".to_string()),
            "lsquo" | "rsquo" | "sbquo" => Some("'".to_string()),
            "ldquo" | "rdquo" | "bdquo" => Some("\"".to_string()),
            "laquo" => Some("«".to_string()),
            "raquo" => Some("»".to_string()),
            "copy" => Some("©".to_string()),
            "reg" => Some("®".to_string()),
            "trade" => Some("™".to_string()),
            "bull" | "middot" => Some("·".to_string()),
            "times" => Some("×".to_string()),
            "divide" => Some("÷".to_string()),
            "deg" => Some("°".to_string()),
            "euro" => Some("€".to_string()),
            s if s.starts_with("#x") || s.starts_with("#X") => u32::from_str_radix(&s[2..], 16)
                .ok()
                .and_then(char::from_u32)
                .map(|c| c.to_string()),
            s if s.starts_with('#') => s[1..]
                .parse::<u32>()
                .ok()
                .and_then(char::from_u32)
                .map(|c| c.to_string()),
            _ => None,
        };
        if let Some(d) = decoded {
            out.push_str(&d);
        } else {
            out.push('&');
            out.push_str(ent);
            out.push(';');
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn escape_inline(s: &str) -> String {
    s.replace(['[', ']'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_article_content_and_drops_the_chrome() {
        let page = r#"<!doctype html><html><head><title>News &amp; Views</title>
            <style>p { color: red }</style><script>alert("x")</script></head>
            <body><nav>Home About Sign in</nav>
            <main><article><h1>First story</h1>
            <p>Hello <strong>world</strong> and <a href="/more/info.html">more</a>.</p>
            <ul><li>One</li><li>Two</li></ul>
            <pre><code>let x = 1;</code></pre>
            <table><tr><th>Name</th><th>Year</th></tr><tr><td>Rust</td><td>2015</td></tr></table>
            </article></main><footer>Copyright</footer>
            <form><input value="x"><button>Send</button></form></body></html>"#;
        let (title, md) = html_to_markdown(page, Some("https://example.com/news/item.html"));
        assert_eq!(title, "News & Views");
        assert!(md.contains("# First story"), "{md}");
        assert!(md.contains("Hello **world** and [more](https://example.com/more/info.html)."));
        assert!(md.contains("- One\n- Two"), "{md}");
        assert!(md.contains("```\nlet x = 1;\n```"));
        assert!(md.contains("| Name | Year |"), "{md}");
        assert!(md.contains("| Rust | 2015 |"), "{md}");
        assert!(!md.contains("Sign in"));
        assert!(!md.contains("alert"));
        assert!(!md.contains("Copyright"));
        assert!(!md.contains("Send"));
    }

    #[test]
    fn a_page_without_article_uses_body_and_drops_hidden_text() {
        let page = "<html><head><title>Doc</title></head><body>\
            <h2>Top</h2><p>Visible</p><p hidden>Secret</p></body></html>";
        let (title, md) = html_to_markdown(page, Some("https://example.com/"));
        assert_eq!(title, "Doc");
        assert!(md.contains("# Doc"));
        assert!(md.contains("## Top"));
        assert!(md.contains("Visible"));
        assert!(!md.contains("Secret"));
    }

    #[test]
    fn readability_keeps_the_article_and_drops_the_chrome() {
        let page = r#"<!doctype html><html><head><title>A Page</title></head><body>
            <nav><ul><li><a href="/">Home</a></li><li>Menu noise that is not the story</li></ul></nav>
            <main><article><h1>A Page</h1>
            <p>This is the real article body. It has enough text for Readability to
            pick it as the main content of the page, with a second sentence here.</p>
            <h2>Section</h2><p>More useful words in the second paragraph of the story.
            A third sentence keeps the body clearly longer than the menu around it.</p>
            <p>The last paragraph closes the article with even more words for the
            extractor to weigh against the navigation and footer outside.</p>
            </article></main><footer>Footer noise</footer></body></html>"#;
        let (title, md) = readable_markdown(page, "https://example.com/a").unwrap();
        assert_eq!(title, "A Page");
        assert!(md.contains("real article body"), "{md}");
        assert!(md.contains("Section"), "{md}");
        assert!(!md.contains("Menu noise"), "{md}");
        assert!(!md.contains("Footer noise"), "{md}");
    }

    #[test]
    fn lazy_images_keep_their_real_source() {
        let page = r#"<html><body><article><p>Text.</p>
            <img src="data:image/gif;base64,R0lGOD" data-src="/img/lazy.jpg" alt="Lazy">
            </article></body></html>"#;
        let (_, md) = html_to_markdown(page, Some("https://example.com/"));
        assert!(
            md.contains("![Lazy](https://example.com/img/lazy.jpg)"),
            "{md}"
        );
    }

    #[test]
    fn empty_icon_tags_leave_no_emphasis_markers_in_links() {
        let page = r#"<html><body><main><form>
            <p><a href="/story"><i class="ico-video"></i><i class="ico-photo"></i>Story <b>title</b></a></p>
            </form></main></body></html>"#;
        let (_, md) = visible_page_markdown(page, Some("https://example.com/"));
        assert!(
            md.contains("[Story **title**](https://example.com/story)"),
            "{md}"
        );
        assert!(!md.contains("****"), "{md}");
        assert!(!md.contains("> "), "the page form is not chrome: {md}");
        let doc = crate::markdown::parse_markdown(&md, Some("https://example.com/"));
        assert_eq!(doc.links.len(), 1);
        assert_eq!(doc.links[0].text, "Story title");
    }

    #[test]
    fn layout_tables_stay_as_blocks_instead_of_markdown_tables() {
        let page = r#"<html><body><table><tr><td>
            <table><tr><td>1.</td><td><a href="/story">Story title</a></td></tr>
            <tr><td></td><td>42 points by user</td></tr></table>
            </td></tr></table></body></html>"#;
        let (_, md) = html_to_markdown(page, Some("https://example.com/"));
        assert!(!md.contains("| ---"), "{md}");
        assert!(md.contains("Story title"), "{md}");
        assert!(md.contains("42 points by user"), "{md}");
        assert!(!md.contains("- - "), "{md}");
    }

    #[test]
    fn full_page_keeps_visible_chrome_and_skips_hidden_text() {
        let page = r#"<html><head><title>Whole Page</title><style>.x{display:none}</style></head><body>
            <header>Site header</header>
            <nav><a href="/a">Menu A</a></nav>
            <main><article><h1>Whole Page</h1><p>Article text.</p></article></main>
            <aside>Sidebar note</aside>
            <footer>Footer note</footer>
            <div hidden>Hidden attr</div>
            <div style="display: none">Hidden display</div>
            <div style="visibility:hidden">Hidden visibility</div>
            <div aria-hidden="true">Hidden aria</div>
            <script>alert("Hidden script")</script>
        </body></html>"#;
        let (title, full) = visible_page_markdown(page, Some("https://example.com/"));
        assert_eq!(title, "Whole Page");
        for want in [
            "Site header",
            "Menu A",
            "Article text.",
            "Sidebar note",
            "Footer note",
        ] {
            assert!(full.contains(want), "missing {want}: {full}");
        }
        for hidden in [
            "Hidden attr",
            "Hidden display",
            "Hidden visibility",
            "Hidden aria",
            "Hidden script",
        ] {
            assert!(!full.contains(hidden), "kept {hidden}: {full}");
        }
        let (_, reader) = html_to_markdown(page, Some("https://example.com/"));
        assert!(reader.contains("Article text."), "{reader}");
        assert!(!reader.contains("Site header"), "{reader}");
        assert!(!reader.contains("Sidebar note"), "{reader}");
        assert!(!reader.contains("Footer note"), "{reader}");
    }

    #[test]
    fn anchors_wrapping_blocks_become_one_line_links() {
        let page = r#"<html><body><main><a href="https://example.com/search?q=fog&amp;hl=uk"><div class="title">Fog warning</div><div class="body">Visibility 200 m.</div></a></main></body></html>"#;
        let (_, md) = html_to_markdown(page, Some("https://news.google.com/"));
        assert!(
            md.contains("[Fog warning Visibility 200 m.](https://example.com/search?q=fog&hl=uk)"),
            "{md}"
        );
        let doc = crate::markdown::parse_markdown(&md, Some("https://news.google.com/"));
        assert_eq!(doc.links.len(), 1, "{md}");
        assert_eq!(doc.links[0].url, "https://example.com/search?q=fog&hl=uk");
        assert_eq!(doc.links[0].text, "Fog warning Visibility 200 m.");
    }

    #[test]
    fn video_players_become_a_placeholder() {
        let page = r#"<html><body><article><h1>Watch</h1>
            <p>Text before the clip in enough words for readability.</p>
            <video title="Demo clip" src="/clip.mp4"></video>
            <iframe src="https://www.youtube.com/embed/abc"></iframe>
            <p>Text after the clip.</p></article></body></html>"#;
        let (_, md) = readable_markdown(page, "https://example.com/").unwrap();
        assert!(
            md.contains("gh0st-video:https://example.com/clip.mp4"),
            "{md}"
        );
        assert!(
            md.contains("gh0st-video:https://www.youtube.com/watch?v=abc"),
            "{md}"
        );
        let doc = crate::markdown::parse_markdown(&md, Some("https://example.com/"));
        assert_eq!(doc.media.len(), 2, "{md}");
        assert_eq!(doc.media[0].label, "Demo clip");
        let (_, md) = html_to_markdown(page, Some("https://example.com/"));
        let doc = crate::markdown::parse_markdown(&md, Some("https://example.com/"));
        assert_eq!(doc.media.len(), 2, "{md}");
        assert_eq!(doc.media[0].url, "https://example.com/clip.mp4");
    }

    #[test]
    fn card_images_keep_the_link_of_their_title() {
        let page = r#"<html><body><main><div class="section">
            <div class="card">
              <div class="media"><img src="/thumb1.jpg" alt="Card title 1"></div>
              <div class="body">
                <div class="title"><a href="/post1">Card title 1</a></div>
                <div class="meta">News Author 1</div>
                <p>Some readable text for card 1 with enough words for Readability to keep this block.</p>
              </div>
            </div>
            <div class="card">
              <div class="media"><img src="/thumb2.jpg" alt="Card title 2"></div>
              <div class="body">
                <div class="title"><a href="/post2">Card title 2</a></div>
                <div class="meta">News Author 2</div>
                <p>Some readable text for card 2 with enough words for Readability to keep this block.</p>
              </div>
            </div>
            <div class="card">
              <div class="media"><img src="/thumb3.jpg" alt="Card title 3"></div>
              <div class="body">
                <div class="title"><a href="/post3">Card title 3</a></div>
                <div class="meta">News Author 3</div>
                <p>Some readable text for card 3 with enough words for Readability to keep this block.</p>
              </div>
            </div>
            <div class="card">
              <div class="media"><img src="/thumb4.jpg" alt="Card title 4"></div>
              <div class="body">
                <div class="title"><a href="/post4">Card title 4</a></div>
                <div class="meta">News Author 4</div>
                <p>Some readable text for card 4 with enough words for Readability to keep this block.</p>
              </div>
            </div>
            <div class="card">
              <div class="media"><img src="/thumb5.jpg" alt="Card title 5"></div>
              <div class="body">
                <div class="title"><a href="/post5">Card title 5</a></div>
                <div class="meta">News Author 5</div>
                <p>Some readable text for card 5 with enough words for Readability to keep this block.</p>
              </div>
            </div>
            </div></main></body></html>"#;
        let (_, md) = readable_markdown(page, "https://example.com/").unwrap();
        assert!(
            md.contains(
                "[![Card title 1](https://example.com/thumb1.jpg)](https://example.com/post1)"
            ),
            "{md}"
        );
        let doc = crate::markdown::parse_markdown(&md, Some("https://example.com/"));
        assert_eq!(doc.media.len(), 5);
        assert_eq!(
            doc.media[0].link.as_deref(),
            Some("https://example.com/post1")
        );
    }

    #[test]
    fn thin_extractions_are_not_treated_as_articles() {
        assert!(readable_is_thin(
            "[Image: Story](https://e.test/a.jpg)\n\nAuthor name and role\n\n27 December"
        ));
        let real = "A real article paragraph that is far longer than a caption and keeps enough words to read as comfortable continuous prose for the panel.\n\nAnother substantial paragraph with plenty of text for the reader to keep after the first one.";
        assert!(!readable_is_thin(real));
    }

    #[test]
    fn a_page_with_a_tiny_readability_pick_falls_back_to_the_page() {
        let cards: String = (1..=8)
            .map(|i| format!(r#"<div class="card"><a href="/post{i}">Story number {i} with a useful headline</a><p>Summary text for story {i} with enough words to fill the listing.</p></div>"#))
            .collect();
        let page = format!(
            "<html><body><header><a href='/'>Site menu noise</a></header><main>{cards}</main></body></html>"
        );
        let (_, md) = readable_or_fallback(&page, "https://example.com/");
        assert!(md.contains("Story number 1"), "{md}");
        assert!(md.contains("Story number 8"), "{md}");
        assert!(!md.contains("Site menu noise"), "{md}");
    }

    #[test]
    fn entities_are_decoded() {
        assert_eq!(
            decode_entities("a &lt;b&gt; &#x41; &#66; &nbsp;ok"),
            "a <b> A B  ok"
        );
    }
}
