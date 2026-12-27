//! Resolves the article links Google News serves as encoded reader shells.
//!
//! A link such as `news.google.com/read/CBMi...` returns a small HTML shell
//! instead of a redirect. The shell carries an id, timestamp and signature;
//! posting those to Google News's batch endpoint returns the publisher URL.

use crate::forms::encode;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArticleMeta {
    pub id: String,
    pub signature: String,
    pub timestamp: String,
}

/// Reads the shell's decoding parameters, if this is a Google News article
/// shell.
pub fn article_meta(html: &str) -> Option<ArticleMeta> {
    let id = attr_value(html, "data-n-a-id")?;
    let signature = attr_value(html, "data-n-a-sg")?;
    let timestamp = attr_value(html, "data-n-a-ts")?;
    if timestamp.chars().all(|c| c.is_ascii_digit()) && !timestamp.is_empty() {
        Some(ArticleMeta {
            id,
            signature,
            timestamp,
        })
    } else {
        None
    }
}

fn attr_value(html: &str, name: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let pat = format!("{name}={quote}");
        if let Some(i) = html.find(&pat) {
            let rest = &html[i + pat.len()..];
            let end = rest.find(quote)?;
            let value = rest[..end].trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// The batch endpoint URL for one shell's parameters.
pub fn batch_url(meta: &ArticleMeta) -> String {
    let prefix: String = meta.id.chars().take(20).collect();
    format!(
        "https://news.google.com/_/DotsSplashUi/data/batchexecute?rpcids=Fbv4je&source-path=%2Fread%2F{}&hl=en-US&gl=US&soc-app=1&soc-platform=1&soc-device=1",
        encode(&prefix)
    )
}

/// The form body for Google News's batch endpoint.
pub fn batch_body(meta: &ArticleMeta) -> String {
    let inner = format!(
        r#"["garturlreq",[["X","X",["X","X"],null,null,1,1,"US:en",null,1,null,null,null,null,null,0,1],"X","X",1,[1,1,1],1,1,null,0,0,null,0],"{}",{},"{}"]"#,
        meta.id, meta.timestamp, meta.signature
    );
    let freq = format!(r#"[[["Fbv4je","{}"]]]"#, json_escape(&inner));
    format!("f.req={}", encode(&freq))
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 32);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// The publisher URL from the batch endpoint's response.
pub fn decode_response(body: &str) -> Option<String> {
    let i = body.find("garturlres")?;
    // The response is JSON whose payload is itself a JSON string, so
    // unescape one layer before reading the URL string inside it.
    let outer = unescape_json(&body[i..]);
    let start = outer.find("https://").or_else(|| outer.find("http://"))?;
    let mut out = String::new();
    let mut chars = outer[start..].chars();
    while let Some(c) = chars.next() {
        if c == '"' {
            break;
        }
        if c == '\\' {
            match chars.next()? {
                '"' => break,
                '/' => out.push('/'),
                '\\' => out.push('\\'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if hex.len() == 4
                        && let Ok(v) = u32::from_str_radix(&hex, 16)
                        && let Some(ch) = char::from_u32(v)
                    {
                        out.push(ch);
                    }
                }
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
        } else {
            out.push(c);
        }
    }
    let url = out.trim().to_string();
    if url.starts_with("http://") || url.starts_with("https://") {
        Some(url)
    } else {
        None
    }
}

fn unescape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('"') => out.push('"'),
            Some('/') => out.push('/'),
            Some('\\') => out.push('\\'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                if hex.len() == 4
                    && let Ok(v) = u32::from_str_radix(&hex, 16)
                    && let Some(ch) = char::from_u32(v)
                {
                    out.push(ch);
                }
            }
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_shell_metadata_and_builds_the_batch_request() {
        let html =
            r#"<div data-n-a-ts="1798393805" data-n-a-sg="AcrgZTDo" data-n-a-id="CBMiabc"></div>"#;
        let meta = article_meta(html).unwrap();
        assert_eq!(meta.id, "CBMiabc");
        assert_eq!(meta.signature, "AcrgZTDo");
        assert_eq!(meta.timestamp, "1798393805");
        let url = batch_url(&meta);
        assert!(url.starts_with("https://news.google.com/_/DotsSplashUi/data/batchexecute?"));
        assert!(url.contains("source-path=%2Fread%2FCBMiabc"));
        let body = batch_body(&meta);
        assert!(body.starts_with("f.req="));
        assert!(body.contains("Fbv4je"));
        assert!(body.contains("CBMiabc"));
        assert!(body.contains("AcrgZTDo"));
    }

    #[test]
    fn decodes_the_publisher_url_from_the_response() {
        let body = ")]}'\n\n[[\"wrb.fr\",\"Fbv4je\",\"[\\\"garturlres\\\",\\\"https://nv.ua/ukr/story.html?a=1\\\\u0026b=2\\\",1]\",null]]";
        assert_eq!(
            decode_response(body).as_deref(),
            Some("https://nv.ua/ukr/story.html?a=1&b=2")
        );
        assert_eq!(decode_response("bad"), None);
    }
}
