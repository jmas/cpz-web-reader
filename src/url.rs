//! Addresses: what the user types, relative links, and file links.

/// Why an address can't be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddressError {
    Empty,
    Scheme,
    Spaces,
    Host,
}

impl AddressError {
    pub fn text(&self) -> &'static str {
        match self {
            AddressError::Empty => "Type a web address or search.",
            AddressError::Scheme => "Only http and https links open here.",
            AddressError::Spaces => "A web address has no spaces.",
            AddressError::Host => "That address has no site name.",
        }
    }
}

/// Adds `https://` when the user typed a bare host, and refuses what the
/// reader can't fetch.
pub fn normalize_input(input: &str) -> Result<String, AddressError> {
    let s = input.trim();
    if s.is_empty() {
        return Err(AddressError::Empty);
    }
    if s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(AddressError::Spaces);
    }
    let lower = s.to_ascii_lowercase();
    let full = if lower.starts_with("http://") || lower.starts_with("https://") {
        s.to_string()
    } else if lower.contains("://") {
        return Err(AddressError::Scheme);
    } else {
        format!("https://{s}")
    };
    let (scheme, rest) = split_scheme(&full).ok_or(AddressError::Scheme)?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return Err(AddressError::Scheme);
    }
    let authority = authority(rest);
    if authority.is_empty() || host_only(authority).is_empty() {
        return Err(AddressError::Host);
    }
    Ok(full)
}

fn scheme_end(url: &str) -> Option<usize> {
    let i = url.find("://")?;
    let scheme = &url[..i];
    if scheme.is_empty()
        || !scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    {
        return None;
    }
    Some(i)
}

fn split_scheme(url: &str) -> Option<(&str, &str)> {
    let i = scheme_end(url)?;
    Some((&url[..i], &url[i + 3..]))
}

fn authority(rest: &str) -> &str {
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    &rest[..end]
}

fn host_only(authority: &str) -> &str {
    authority
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(authority)
}

/// The site named by `url`, for the page header and loading card.
pub fn host(url: &str) -> String {
    let Some((_, rest)) = split_scheme(url) else {
        return String::new();
    };
    let h = host_only(authority(rest));
    let h = h.split(':').next().unwrap_or(h);
    h.to_ascii_lowercase()
}

fn strip_fragment(s: &str) -> &str {
    s.split(['?', '#']).next().unwrap_or(s)
}

/// Resolves `href` against `base`. Only http and https links survive;
/// `mailto:`, `javascript:` and fragments return None.
pub fn resolve_url(base: &str, href: &str) -> Option<String> {
    let href = href.trim();
    if href.is_empty() || href.starts_with('#') {
        return None;
    }
    if let Some(after) = href.strip_prefix("//") {
        let (scheme, _) = split_scheme(base)?;
        return http_scheme_only(&format!("{scheme}://{after}"));
    }
    if let Some(i) = href.find(':') {
        let before = &href[..i];
        if !before.is_empty()
            && before
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
            && !before.contains('/')
        {
            return http_scheme_only(href);
        }
    }
    let (scheme, rest) = split_scheme(base)?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let auth = authority(rest);
    let origin = format!("{scheme}://{auth}");
    if let Some(path) = href.strip_prefix('/') {
        return Some(format!("{origin}/{}", normalize_path(path)));
    }
    if href.starts_with('?') {
        let base_path = strip_fragment(
            rest[authority(rest).len()..]
                .split(['?', '#'])
                .next()
                .unwrap_or(""),
        );
        let p = if base_path.is_empty() { "/" } else { base_path };
        return Some(format!("{origin}{p}{href}"));
    }
    let base_path = strip_fragment(&rest[auth.len()..]);
    let dir = match base_path.rfind('/') {
        Some(i) => &base_path[..=i],
        None => "/",
    };
    let joined = format!("{dir}{href}");
    Some(format!("{origin}/{}", normalize_path(&joined)))
}

fn http_scheme_only(url: &str) -> Option<String> {
    let (scheme, rest) = split_scheme(url)?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    if host_only(authority(rest)).is_empty() {
        return None;
    }
    Some(url.to_string())
}

/// Collapses `.` and `..` in an absolute path, keeping the query and
/// fragment at the end.
fn normalize_path(path: &str) -> String {
    let cut = path.find(['?', '#']).unwrap_or(path.len());
    let (p, tail) = path.split_at(cut);
    let mut parts: Vec<&str> = Vec::new();
    let trailing = p.ends_with('/');
    for seg in p.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    let mut out = parts.join("/");
    if trailing && !out.is_empty() {
        out.push('/');
    }
    format!("{out}{tail}")
}

fn ext_of(url: &str) -> Option<String> {
    let path = strip_fragment(url);
    let seg = path.rsplit('/').next().unwrap_or(path);
    if seg.is_empty() {
        return None;
    }
    let i = seg.rfind('.')?;
    if i + 1 >= seg.len() {
        return None;
    }
    Some(seg[i + 1..].to_ascii_lowercase())
}

const PAGES: [&str; 12] = [
    "html", "htm", "xhtml", "shtml", "php", "asp", "aspx", "jsp", "cfm", "cgi", "do", "action",
];

/// Whether a link points at a file to download rather than a page to read.
/// A path with no extension, or one ending in a page extension, is a page.
pub fn is_file_link(url: &str) -> bool {
    match ext_of(url) {
        None => false,
        Some(ext) => !PAGES.contains(&ext.as_str()),
    }
}

fn percent_bytes(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(h), Some(l)) = (
                (b[i + 1] as char).to_digit(16),
                (b[i + 2] as char).to_digit(16),
            )
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    String::from_utf8_lossy(&percent_bytes(s)).into_owned()
}

/// A safe file name, or empty when nothing usable is left.
fn sanitize_file_name(name: &str) -> String {
    let mut clean = String::new();
    for ch in name.chars() {
        let bad =
            ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|');
        clean.push(if bad { '_' } else { ch });
    }
    let mut name = clean.trim().trim_matches('.').trim().to_string();
    if name.is_empty() || name == "." || name == ".." {
        return String::new();
    }
    // Keep the extension when shortening a long name.
    let ext = name
        .rfind('.')
        .map(|i| name[i..].to_string())
        .filter(|e| e.len() <= 16);
    let max = 100usize;
    if name.chars().count() > max {
        if let Some(ext) = ext {
            let keep = max.saturating_sub(ext.chars().count());
            let stem: String = name[..name.len() - ext.len()].chars().take(keep).collect();
            name = format!("{stem}{ext}");
        } else {
            name = name.chars().take(max).collect();
        }
    }
    name
}

/// A safe file name for a download from `url`.
pub fn download_name(url: &str) -> String {
    let path = strip_fragment(url);
    let seg = path.rsplit('/').next().unwrap_or("");
    let name = sanitize_file_name(&percent_decode(seg));
    if name.is_empty() {
        "download".into()
    } else {
        name
    }
}

/// The `filename` or `filename*` parameter from a Content-Disposition header.
pub fn disposition_filename(value: &str) -> Option<String> {
    let mut plain = None;
    let mut extended = None;
    let mut start = None;
    let mut quoted = false;
    let mut escaped = false;
    for (i, ch) in value.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ';' if !quoted => {
                if let Some(s) = start {
                    disposition_param(&value[s..i], &mut plain, &mut extended);
                }
                start = Some(i + 1);
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        disposition_param(&value[s..], &mut plain, &mut extended);
    }
    extended
        .or(plain)
        .map(|name| sanitize_file_name(&name))
        .filter(|name| !name.is_empty())
}

fn disposition_param(param: &str, plain: &mut Option<String>, extended: &mut Option<String>) {
    let Some((key, value)) = param.split_once('=') else {
        return;
    };
    let key = key.trim().to_ascii_lowercase();
    let value = value.trim();
    if key == "filename*" {
        let mut parts = value.splitn(3, '\'');
        let charset = parts.next().unwrap_or("").trim();
        let _lang = parts.next();
        if let Some(encoded) = parts.next() {
            let bytes = percent_bytes(encoded);
            let decoded = if charset.eq_ignore_ascii_case("iso-8859-1")
                || charset.eq_ignore_ascii_case("latin1")
            {
                bytes.iter().map(|&b| char::from(b)).collect::<String>()
            } else if charset.is_empty() || charset.eq_ignore_ascii_case("utf-8") {
                String::from_utf8_lossy(&bytes).into_owned()
            } else {
                String::new()
            };
            if !decoded.is_empty() {
                *extended = Some(
                    decoded
                        .rsplit(['/', '\\'])
                        .next()
                        .unwrap_or(decoded.as_str())
                        .to_string(),
                );
            }
        }
    } else if key == "filename" {
        let raw = if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
            let mut out = String::new();
            let mut chars = value[1..value.len() - 1].chars();
            while let Some(ch) = chars.next() {
                if ch == '\\' {
                    if let Some(next) = chars.next() {
                        out.push(next);
                    }
                } else {
                    out.push(ch);
                }
            }
            out
        } else {
            value.to_string()
        };
        *plain = Some(
            raw.rsplit(['/', '\\'])
                .next()
                .unwrap_or(raw.as_str())
                .to_string(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_hosts_get_https_and_bad_addresses_are_refused() {
        assert_eq!(
            normalize_input(" example.com/a "),
            Ok("https://example.com/a".into())
        );
        assert_eq!(
            normalize_input("http://example.com"),
            Ok("http://example.com".into())
        );
        assert_eq!(normalize_input(""), Err(AddressError::Empty));
        assert_eq!(
            normalize_input("ftp://example.com"),
            Err(AddressError::Scheme)
        );
        assert_eq!(normalize_input("not a url"), Err(AddressError::Spaces));
        assert_eq!(normalize_input("https://"), Err(AddressError::Host));
    }

    #[test]
    fn relative_links_resolve_against_the_page() {
        let base = "https://example.com/news/item?x=1";
        assert_eq!(
            resolve_url(base, "../about.html").as_deref(),
            Some("https://example.com/about.html")
        );
        assert_eq!(
            resolve_url(base, "/docs/a.html").as_deref(),
            Some("https://example.com/docs/a.html")
        );
        assert_eq!(
            resolve_url(base, "photo.jpg").as_deref(),
            Some("https://example.com/news/photo.jpg")
        );
        assert_eq!(resolve_url(base, "mailto:a@b.c"), None);
        assert_eq!(resolve_url(base, "javascript:alert(1)"), None);
        assert_eq!(resolve_url(base, "#top"), None);
        assert_eq!(
            resolve_url("http://a/b", "//cdn.example/x").as_deref(),
            Some("http://cdn.example/x")
        );
    }

    #[test]
    fn links_with_file_extensions_are_downloads() {
        assert!(!is_file_link("https://example.com/"));
        assert!(!is_file_link("https://example.com/news"));
        assert!(!is_file_link("https://example.com/a/index.html"));
        assert!(!is_file_link("https://example.com/a/page.php?x=1"));
        assert!(is_file_link("https://example.com/a/report.pdf"));
        assert!(is_file_link("https://example.com/pic.JPG?raw=1"));
        assert!(is_file_link("https://example.com/archive.tar.gz"));
    }

    #[test]
    fn disposition_names_are_read_and_cleaned() {
        assert_eq!(
            disposition_filename(r#"attachment; filename="Harry Potter 2160p H265 SDR.torrent""#),
            Some("Harry Potter 2160p H265 SDR.torrent".into())
        );
        assert_eq!(
            disposition_filename(
                "attachment; filename*=UTF-8''%D0%A4%D1%96%D0%BB%D1%8C%D0%BC.torrent"
            ),
            Some("Фільм.torrent".into())
        );
        assert_eq!(
            disposition_filename(r#"attachment; filename="..\\evil/path.torrent""#),
            Some("path.torrent".into())
        );
        assert_eq!(disposition_filename("attachment"), None);
    }

    #[test]
    fn download_names_are_sanitized_and_decoded() {
        assert_eq!(download_name("https://x/a%20b.pdf"), "a b.pdf");
        assert_eq!(download_name("https://x/../evil"), "evil");
        assert_eq!(download_name("https://x/.hidden.txt"), "hidden.txt");
        assert_eq!(download_name("https://x/"), "download");
        assert_eq!(download_name("https://x/a%2Fb.txt"), "a_b.txt");
        assert_eq!(host("https://Example.COM:8080/x"), "example.com");
    }
}
