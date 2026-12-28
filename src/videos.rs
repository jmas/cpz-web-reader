//! Video players and video files on a page.

use crate::url::resolve_url;
use dom_smoothie::dom_query::Document;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoRef {
    pub url: String,
    pub title: String,
}

impl VideoRef {
    pub fn label(&self) -> String {
        if !self.title.trim().is_empty() {
            self.title.trim().to_string()
        } else {
            self.url.clone()
        }
    }

    /// Whether this is a video file the Media app can play once downloaded.
    pub fn direct(&self) -> bool {
        is_direct_video(&self.url)
    }
}

/// The prefix used inside converted Markdown for a video reference.
pub const VIDEO_SCHEME: &str = "gh0st-video:";
/// The prefix used inside converted Markdown for an audio reference.
pub const AUDIO_SCHEME: &str = "gh0st-audio:";

/// Encodes a video URL so it survives Markdown and HTML attributes as one
/// token, then decoding it restores the exact address.
pub fn encode_video_ref(url: &str) -> String {
    encode_media_ref(VIDEO_SCHEME, url)
}

pub fn encode_audio_ref(url: &str) -> String {
    encode_media_ref(AUDIO_SCHEME, url)
}

fn encode_media_ref(scheme: &str, url: &str) -> String {
    let mut out = String::from(scheme);
    for b in url.bytes() {
        if b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'-' | b'.' | b'_' | b'~' | b':' | b'/' | b'?' | b'=' | b'+'
            )
        {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn decode_video_ref(raw: &str) -> Option<String> {
    decode_media_ref(VIDEO_SCHEME, raw)
}

pub fn decode_audio_ref(raw: &str) -> Option<String> {
    decode_media_ref(AUDIO_SCHEME, raw)
}

fn decode_media_ref(scheme: &str, raw: &str) -> Option<String> {
    let rest = raw.strip_prefix(scheme)?;
    let b = rest.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok()?;
            let v = u8::from_str_radix(hex, 16).ok()?;
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Extensions the Media app can play as a downloaded video.
pub fn is_direct_video(url: &str) -> bool {
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .to_ascii_lowercase();
    let ext = path.rsplit('.').next().unwrap_or("");
    matches!(ext, "mp4" | "m4v" | "webm" | "ogv" | "mov" | "mkv")
}

pub fn is_direct_audio(url: &str) -> bool {
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .to_ascii_lowercase();
    let ext = path.rsplit('.').next().unwrap_or("");
    matches!(
        ext,
        "mp3" | "flac" | "ogg" | "oga" | "wav" | "m4a" | "aac" | "opus" | "weba"
    )
}

fn resolve(base: Option<&str>, src: &str) -> Option<String> {
    let src = src.trim();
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

/// Recognizes YouTube and Vimeo embed URLs and returns their page URL and
/// a short name.
pub fn player_link(src: &str) -> Option<(String, String)> {
    let lower = src.to_ascii_lowercase();
    let after = |marker: &str| -> Option<String> {
        let i = lower.find(marker)? + marker.len();
        let rest = &src[i..];
        let end = rest.find(['/', '?', '#', '&']).unwrap_or(rest.len());
        let id = &rest[..end];
        if id.is_empty() || id.len() > 128 {
            None
        } else {
            Some(id.to_string())
        }
    };
    if lower.contains("youtube.com")
        || lower.contains("youtu.be")
        || lower.contains("youtube-nocookie.com")
    {
        let id = if lower.contains("/embed/") {
            after("/embed/")
        } else if lower.contains("/shorts/") {
            after("/shorts/")
        } else if lower.contains("youtu.be/") {
            after("youtu.be/")
        } else if lower.contains("watch?v=") {
            after("watch?v=")
        } else {
            None
        };
        if let Some(id) = id {
            return Some((
                format!("https://www.youtube.com/watch?v={id}"),
                "YouTube video".into(),
            ));
        }
        return None;
    }
    if lower.contains("vimeo.com") {
        let id = if lower.contains("/video/") {
            after("/video/")
        } else {
            after("vimeo.com/")
        };
        if let Some(id) = id
            && id.chars().all(|c| c.is_ascii_digit())
        {
            return Some((format!("https://vimeo.com/{id}"), "Vimeo video".into()));
        }
    }
    None
}

pub fn is_video_player_url(src: &str) -> bool {
    player_link(src).is_some()
}

/// Reads `<video>`, its `<source>` tags, OpenGraph video metadata and
/// YouTube or Vimeo iframes.
pub fn extract_videos(html: &str, base: Option<&str>) -> Vec<VideoRef> {
    let doc = Document::from(html.to_string());
    doc.select("script, style, noscript, template, svg, canvas, nav, footer, aside")
        .remove();
    let mut out: Vec<VideoRef> = Vec::new();
    let push = |url: String, title: String, out: &mut Vec<VideoRef>| {
        if out.iter().any(|v| v.url == url) {
            return;
        }
        out.push(VideoRef { url, title });
    };
    for node in doc.select("meta").nodes() {
        let prop = node
            .attr("property")
            .or_else(|| node.attr("name"))
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if matches!(
            prop.as_str(),
            "og:video" | "og:video:url" | "og:video:secure_url" | "twitter:player:stream"
        ) && let Some(content) = node.attr("content")
            && let Some(url) = resolve(base, content.as_ref())
        {
            push(url, String::new(), &mut out);
        }
    }
    for node in doc.select("video").nodes() {
        let title = node
            .attr("title")
            .or_else(|| node.attr("aria-label"))
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
        if let Some(src) = node.attr("src")
            && let Some(url) = resolve(base, src.as_ref())
        {
            push(url, title.clone(), &mut out);
        }
        for child in node.descendants() {
            if child
                .node_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("source"))
                && let Some(src) = child.attr("src")
                && let Some(url) = resolve(base, src.as_ref())
            {
                push(url, title.clone(), &mut out);
            }
        }
    }
    for node in doc.select("iframe").nodes() {
        let Some(src) = node.attr("src") else {
            continue;
        };
        let Some(url) = resolve(base, src.as_ref()) else {
            continue;
        };
        if let Some((url, default_title)) = player_link(&url) {
            let title = node
                .attr("title")
                .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|s| !s.is_empty())
                .unwrap_or(default_title);
            push(url, title, &mut out);
        } else if is_direct_video(&url) {
            let title = node
                .attr("title")
                .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
                .unwrap_or_default();
            push(url, title, &mut out);
        }
        if out.len() >= 40 {
            break;
        }
    }
    out
}

/// Reads `<audio>`, its `<source>` tags and `og:audio` metadata.
pub fn extract_audios(html: &str, base: Option<&str>) -> Vec<VideoRef> {
    let doc = Document::from(html.to_string());
    doc.select("script, style, noscript, template, svg, canvas, nav, footer, aside")
        .remove();
    let mut out: Vec<VideoRef> = Vec::new();
    let push = |url: String, title: String, out: &mut Vec<VideoRef>| {
        if out.iter().any(|v| v.url == url) {
            return;
        }
        out.push(VideoRef { url, title });
    };
    for node in doc.select("meta").nodes() {
        let prop = node
            .attr("property")
            .or_else(|| node.attr("name"))
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if matches!(
            prop.as_str(),
            "og:audio" | "og:audio:url" | "og:audio:secure_url"
        ) && let Some(content) = node.attr("content")
            && let Some(url) = resolve(base, content.as_ref())
        {
            push(url, String::new(), &mut out);
        }
    }
    for node in doc.select("audio").nodes() {
        let title = node
            .attr("title")
            .or_else(|| node.attr("aria-label"))
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
        if let Some(src) = node.attr("src")
            && let Some(url) = resolve(base, src.as_ref())
        {
            push(url, title.clone(), &mut out);
        }
        for child in node.descendants() {
            if child
                .node_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("source"))
                && let Some(src) = child.attr("src")
                && let Some(url) = resolve(base, src.as_ref())
            {
                push(url, title.clone(), &mut out);
            }
        }
        if out.len() >= 40 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_direct_sources_meta_and_players() {
        let html = r#"<html><head>
            <meta property="og:video" content="https://cdn.example/a.webm">
            </head><body><nav><video src="/nav.mp4"></video></nav>
            <article>
            <video title="Demo clip" src="/v/clip.mp4">
              <source src="/v/clip.webm" type="video/webm">
            </video>
            <iframe src="https://www.youtube.com/embed/dQw4w9WgXcQ" title="Song"></iframe>
            <iframe src="https://player.vimeo.com/video/12345"></iframe>
            <video src="/v/clip.mp4"></video>
            </article></body></html>"#;
        let vids = extract_videos(html, Some("https://example.com/page"));
        assert_eq!(vids.len(), 5, "{vids:?}");
        assert_eq!(vids[0].url, "https://cdn.example/a.webm");
        assert_eq!(vids[1].url, "https://example.com/v/clip.mp4");
        assert_eq!(vids[1].label(), "Demo clip");
        assert_eq!(vids[2].url, "https://example.com/v/clip.webm");
        assert_eq!(vids[3].url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert_eq!(vids[3].label(), "Song");
        assert_eq!(vids[4].url, "https://vimeo.com/12345");
        assert_eq!(vids[4].label(), "Vimeo video");
        assert!(vids[1].direct());
        assert!(!vids[3].direct());
    }

    #[test]
    fn video_refs_round_trip_through_markdown() {
        let url = "https://example.com/watch?v=1&x=(2) #a";
        let enc = encode_video_ref(url);
        assert!(enc.starts_with(VIDEO_SCHEME));
        assert_eq!(decode_video_ref(&enc).as_deref(), Some(url));
        assert!(decode_video_ref("https://example.com/v.mp4").is_none());
        let audio = encode_audio_ref("https://example.com/song.mp3");
        assert!(audio.starts_with(AUDIO_SCHEME));
        assert_eq!(
            decode_audio_ref(&audio).as_deref(),
            Some("https://example.com/song.mp3")
        );
        assert!(is_direct_audio("https://example.com/song.mp3"));
        assert!(!is_direct_audio("https://example.com/clip.mp4"));
    }

    #[test]
    fn extracts_audio_sources() {
        let html = r#"<html><body><article>
            <audio title="Theme" src="/song.mp3"><source src="/song.ogg"></audio>
            <audio src="/other.wav"></audio>
            </article></body></html>"#;
        let audio = extract_audios(html, Some("https://example.com/page"));
        assert_eq!(audio.len(), 3, "{audio:?}");
        assert_eq!(audio[0].url, "https://example.com/song.mp3");
        assert_eq!(audio[0].label(), "Theme");
        assert_eq!(audio[1].url, "https://example.com/song.ogg");
        assert_eq!(audio[2].url, "https://example.com/other.wav");
    }
}
