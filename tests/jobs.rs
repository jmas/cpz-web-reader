//! Web Reader's curl jobs, alone in their own test binary: the SDK reaps
//! every child of the process, so job tests never share a binary.

use cpz_web_reader::app::WebReader;
use gh0st_app::testing::Driver;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// One Driver with children at a time: the SDK reaps every child of the
/// process, so two test threads must not run jobs together.
static ONE: Mutex<()> = Mutex::new(());

fn home(name: &str) -> PathBuf {
    let h = std::env::temp_dir().join(format!("cpz-web-reader-jobs-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&h);
    fs::create_dir_all(&h).unwrap();
    h
}

fn write_page(home: &Path) -> PathBuf {
    let p = home.join("page.html");
    fs::write(
        &p,
        r#"<!doctype html><html><head><title>Test Page</title></head>
        <body><article>
        <h1>Test Page</h1>
        <p><a href="https://example.com/report.pdf">Download report</a></p>
        </article></body></html>"#,
    )
    .unwrap();
    p
}

/// A curl stand-in: scans `-o PATH` and writes `CONTENT` there.
fn fake_curl(home: &Path, content: &str) -> PathBuf {
    let p = home.join("fake-curl");
    fs::write(
        &p,
        format!(
            "#!/bin/sh\nout=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  shift\ndone\n[ -n \"$out\" ] && printf '%s' '{content}' > \"$out\"\nexit 0\n"
        ),
    )
    .unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

/// A curl stand-in for a page fetch: writes `BODY` to `-o PATH` and prints
/// the `-w` metadata line.
fn fake_page_curl(home: &Path, body: &str, ctype: &str, url: &str) -> PathBuf {
    let p = home.join("fake-page-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  shift\ndone\n[ -n \"$out\" ] && cat > \"$out\" <<'EOF'\n{body}\nEOF\nprintf '200\\t{ctype}\\t{url}\\n'\nexit 0\n"
    );
    fs::write(&p, script).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

#[test]
fn file_link_downloads_to_downloads_and_opens_with_enter() {
    let _one = ONE.lock().unwrap();
    let h = home("download");
    let path = write_page(&h);
    let curl = fake_curl(&h, "PDF DATA");
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[path.as_path()]);
    d.frame();
    d.keys("l");
    d.frame();
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    let saved = h.join("Downloads/report.pdf");
    assert!(saved.is_file(), "the file is saved under its URL name");
    assert_eq!(fs::read(&saved).unwrap(), b"PDF DATA");
    assert_eq!(d.title(), "Downloads");
    assert!(d.lint().is_empty(), "{:?}", d.lint());

    d.keys("enter");
    let opened = d.opened_requests();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].1, saved);
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn typed_address_fetches_and_renders_a_page() {
    let _one = ONE.lock().unwrap();
    let h = home("fetch");
    let body = r#"<!doctype html><html><head><title>Example Article</title></head><body><article><h1>Example Article</h1><p>Readable text from a site.</p></article></body></html>"#;
    let curl = fake_page_curl(
        &h,
        body,
        "text/html; charset=utf-8",
        "https://example.com/article",
    );
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type example.com/article");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Example Article");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn a_binary_response_is_saved_to_downloads() {
    let _one = ONE.lock().unwrap();
    let h = home("binary");
    let curl = fake_page_curl(
        &h,
        "PDF DATA",
        "application/pdf",
        "https://example.com/report.pdf",
    );
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type example.com/report");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Downloads");
    let saved = h.join("Downloads/report.pdf");
    assert_eq!(fs::read(&saved).unwrap(), b"PDF DATA\n");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn back_and_forward_move_between_pages() {
    let _one = ONE.lock().unwrap();
    let h = home("history");
    let page = h.join("page.html");
    fs::write(
        &page,
        r#"<!doctype html><html><head><title>First Page</title></head><body><article>
        <h1>First Page</h1>
        <p>Some text before the link. <a href="https://example.com/next.html">Next page</a></p>
        </article></body></html>"#,
    )
    .unwrap();
    let curl = fake_page_curl(
        &h,
        "<!doctype html><html><head><title>Next Page</title></head><body><article><h1>Next Page</h1><p>The second page has enough text to be readable by the extractor.</p></article></body></html>",
        "text/html; charset=utf-8",
        "https://example.com/next.html",
    );
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    assert_eq!(d.title(), "First Page");
    d.keys("l");
    d.frame();
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Next Page");
    // Back and forward, as browser keys and menu items do.
    d.keys("z");
    d.frame();
    assert_eq!(d.title(), "First Page");
    d.keys("c");
    d.frame();
    assert_eq!(d.title(), "Next Page");
    d.keys("z");
    d.frame();
    assert_eq!(d.title(), "First Page");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn fills_and_submits_a_form() {
    let _one = ONE.lock().unwrap();
    let h = home("forms");
    let page = h.join("form.html");
    fs::write(
        &page,
        r#"<!doctype html><html><head><title>Search Page</title></head><body><article>
        <h1>Search Page</h1>
        <p>Some article text so the page is readable. Use the form below to search.</p>
        <form action="https://example.com/search" method="post" name="site-search">
          <label for="q">Query</label><input id="q" name="q" value="rust">
          <label><input type="checkbox" name="exact" value="1"> Exact match</label>
          <label for="lang">Language</label>
          <select id="lang" name="lang"><option value="en">English</option><option value="uk">Ukrainian</option></select>
          <input type="hidden" name="token" value="abc">
          <input type="submit" value="Search">
        </form>
        </article></body></html>"#,
    )
    .unwrap();
    let log = h.join("body.txt");
    let curl = h.join("fake-post-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  shift\ndone\ncat > '{log}'\ncat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>Search Results</title></head><body><article><h1>Search Results</h1><p>Results for the query are shown here in enough words for Readability.</p></article></body></html>\nEOF\nprintf '200\\ttext/html; charset=utf-8\\thttps://example.com/search\\n'\nexit 0\n",
        log = log.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    assert_eq!(d.title(), "Search Page");
    d.keys("m");
    d.frame();
    assert_eq!(d.title(), "Forms (1)");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("enter");
    d.frame();
    assert_eq!(d.title(), "site-search");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    // Edit the query text in a dialog.
    d.keys("enter");
    d.keys("type devices");
    d.keys("enter");
    // Toggle the checkbox.
    d.keys("down\nenter");
    // Choose Ukrainian from the select.
    d.keys("down\nenter");
    d.keys("down\nenter");
    // Submit on the last row.
    d.keys("down\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Search Results");
    assert_eq!(
        fs::read_to_string(&log).unwrap(),
        "q=rustdevices&exact=1&lang=uk&token=abc"
    );
    // Back returns to the form with its values.
    d.keys("z");
    d.frame();
    assert_eq!(d.title(), "Search Page");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn bookmarks_and_history_survive_restart() {
    let _one = ONE.lock().unwrap();
    let h = home("saved");
    let curl = fake_page_curl(
        &h,
        "<!doctype html><html><head><title>Saved Page</title></head><body><article><h1>Saved Page</h1><p>Enough text for the article reader to keep this page in history and bookmarks.</p></article></body></html>",
        "text/html; charset=utf-8",
        "https://example.com/saved",
    );
    {
        let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
        d.frame();
        d.keys("enter");
        d.keys("type example.com/saved");
        d.keys("enter");
        d.jobs(3000);
        d.frame();
        assert_eq!(d.title(), "Saved Page");
        d.keys("k");
        assert_eq!(d.toast(), Some("Bookmark added"));
        d.keys("j");
        d.frame();
        assert_eq!(d.title(), "Bookmarks");
        assert!(d.lint().is_empty(), "{:?}", d.lint());
        d.keys("esc");
        assert_eq!(d.title(), "Saved Page");
        d.keys("h");
        d.frame();
        assert_eq!(d.title(), "History");
        assert!(d.lint().is_empty(), "{:?}", d.lint());
    }
    // A fresh run loads both lists from the app's data folder.
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("j");
    d.frame();
    assert_eq!(d.title(), "Bookmarks");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Saved Page");
    d.keys("h");
    d.frame();
    assert_eq!(d.title(), "History");
    // Removing the only bookmark empties the list.
    d.keys("esc");
    d.keys("j");
    d.keys("k");
    assert_eq!(d.toast(), Some("Bookmark removed"));
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn start_address_is_empty_even_after_a_page_was_opened() {
    let _one = ONE.lock().unwrap();
    let h = home("start-address");
    let log = h.join("args.txt");
    let curl = h.join("fake-log-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nlast=''\nfor a in \"$@\"; do\n  if [ \"$prev\" = '-o' ]; then out=\"$a\"; fi\n  prev=\"$a\"\n  last=\"$a\"\ndone\nprintf '%s\\n' \"$last\" >> '{log}'\ncat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>Example Article</title></head><body><article><h1>Example Article</h1><p>Enough text for the article reader to keep this page.</p></article></body></html>\nEOF\nprintf '200\\ttext/html; charset=utf-8\\thttps://example.com/page\\n'\nexit 0\n",
        log = log.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type example.com/one");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Example Article");
    // Start page has no page open; Address starts empty, not with /one.
    d.keys("b");
    d.frame();
    assert_eq!(d.title(), "Web Reader");
    d.keys("enter");
    d.keys("type example.com/two");
    d.keys("enter");
    d.jobs(3000);
    let args = fs::read_to_string(&log).unwrap();
    let urls: Vec<&str> = args.lines().filter(|l| l.starts_with("https://")).collect();
    assert_eq!(urls, ["https://example.com/one", "https://example.com/two"]);
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn copies_the_url_and_opens_the_clipboard_url() {
    let _one = ONE.lock().unwrap();
    let h = home("clipboard-url");
    let log = h.join("args.txt");
    let curl = h.join("fake-url-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nlast=''\nfor a in \"$@\"; do\n  if [ \"$prev\" = '-o' ]; then out=\"$a\"; fi\n  prev=\"$a\"\n  last=\"$a\"\ndone\nprintf '%s\\n' \"$last\" >> '{log}'\ncat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>Clip Page</title></head><body><article><h1>Clip Page</h1><p>Enough text for the article reader to keep this page in the test.</p></article></body></html>\nEOF\nprintf '200\\ttext/html; charset=utf-8\\thttps://example.com/clip\\n'\nexit 0\n",
        log = log.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type example.com/clip");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Clip Page");
    d.keys("u");
    assert_eq!(d.clipboard(), Some(b"https://example.com/clip".as_slice()));
    assert_eq!(d.toast(), Some("URL copied"));
    d.set_clipboard(b"open https://example.com/from-clip");
    d.keys("v");
    d.jobs(3000);
    d.frame();
    let args = fs::read_to_string(&log).unwrap();
    assert!(args.contains("https://example.com/from-clip"), "{args}");
    d.set_clipboard(b"no address here");
    d.keys("v");
    assert_eq!(d.toast(), Some("The clipboard has no web address."));
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn lists_and_views_an_image() {
    let _one = ONE.lock().unwrap();
    let h = home("images");
    let page = h.join("pics.html");
    fs::write(
        &page,
        r#"<!doctype html><html><head><title>Pics</title></head><body><article>
        <h1>Pics</h1>
        <p>Some text around the picture so this page is readable by the extractor.</p>
        <img src="https://example.com/pic.png" alt="A picture">
        <img src="https://example.com/two.png" alt="Second picture">
        <img src="https://example.com/broken" alt="Broken picture">
        </article></body></html>"#,
    )
    .unwrap();
    let icon = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("icon.png");
    let curl = h.join("fake-image-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nlast=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  last=\"$1\"\n  shift\ndone\ncase \"$last\" in\n  *broken*) printf 'not an image' > \"$out\" ;;\n  *) cp '{}' \"$out\" ;;\nesac\nexit 0\n",
        icon.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    assert_eq!(d.title(), "Pics");
    d.keys("i");
    d.frame();
    assert_eq!(d.title(), "Images (3)");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "A picture");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    // Zoom in, pan and fit without leaving the viewer.
    d.keys("2");
    d.frame();
    assert_eq!(d.title(), "A picture");
    d.keys("e\nq\nx\nf");
    d.frame();
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("3");
    d.frame();
    assert_eq!(d.title(), "A picture");
    // Next and previous move through the gallery.
    d.keys("right");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Second picture");
    // An unsupported or broken image stays in the gallery with a message and
    // offers to save the file.
    d.keys("right");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Broken picture");
    assert_eq!(d.dialog().map(|x| x.0), Some("Save image?"));
    d.keys("esc");
    d.frame();
    assert_eq!(d.title(), "Broken picture");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("left");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Second picture");
    d.keys("left");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "A picture");
    // Save the original image bytes through the file chooser.
    d.keys("s");
    let picks = d.picks();
    assert_eq!(picks.len(), 1);
    assert_eq!(picks[0].mode, gh0st_app::PickMode::Save);
    assert_eq!(picks[0].name, "pic.png");
    let out = h.join("saved-picture.png");
    d.answer_pick(Some(vec![out.clone()]));
    d.frame();
    assert_eq!(fs::read(&out).unwrap(), fs::read(&icon).unwrap());
    assert_eq!(d.toast(), Some("Saved saved-picture.png"));
    d.keys("esc");
    assert_eq!(d.title(), "Images (3)");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn opens_the_link_wrapping_an_image() {
    let _one = ONE.lock().unwrap();
    let h = home("image-link");
    let page = h.join("linked.html");
    fs::write(
        &page,
        r#"<!doctype html><html><head><title>Linked image</title></head><body><article>
        <h1>Linked image</h1>
        <p>Some text around the linked picture so the reader keeps this page.</p>
        <a href="https://example.com/link-page"><img src="https://example.com/thumb.png" alt="Thumb"></a>
        </article></body></html>"#,
    )
    .unwrap();
    let icon = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("icon.png");
    let curl = h.join("fake-link-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nlast=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  last=\"$1\"\n  shift\ndone\ncase \"$last\" in\n  *link-page*) cat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>Linked Page</title></head><body><article><h1>Linked Page</h1><p>The linked page has enough words for the article reader to extract it.</p></article></body></html>\nEOF\n    printf '200\\ttext/html; charset=utf-8\\thttps://example.com/link-page\\n' ;;\n  *) cp '{}' \"$out\" ;;\nesac\nexit 0\n",
        icon.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    d.keys("i");
    d.frame();
    assert_eq!(d.title(), "Images (1)");
    d.keys("4");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Linked Page");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn lists_a_video_and_opens_it_in_media_after_downloading() {
    let _one = ONE.lock().unwrap();
    let h = home("videos");
    let page = h.join("clip.html");
    fs::write(
        &page,
        r#"<!doctype html><html><head><title>Video page</title></head><body><article>
        <h1>Video page</h1>
        <p>Some text around the clip so the page is readable by the extractor.</p>
        <video src="https://example.com/clip.mp4" title="Demo clip"></video>
        </article></body></html>"#,
    )
    .unwrap();
    let curl = h.join("fake-video-curl");
    let script = "#!/bin/sh\nout=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  shift\ndone\nprintf 'video-bytes' > \"$out\"\nexit 0\n";
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    assert_eq!(d.title(), "Video page");
    d.keys("t");
    d.frame();
    assert_eq!(d.title(), "Videos (1)");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    let saved = h.join("Downloads/clip.mp4");
    assert_eq!(fs::read(&saved).unwrap(), b"video-bytes");
    let opened = d.opened_requests();
    assert_eq!(opened.last().unwrap().1, saved);
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn clears_history_after_confirmation() {
    let _one = ONE.lock().unwrap();
    let h = home("clear-history");
    let curl = fake_page_curl(
        &h,
        "<!doctype html><html><head><title>Stored Page</title></head><body><article><h1>Stored Page</h1><p>Enough text for the article reader to record this visit in history.</p></article></body></html>",
        "text/html; charset=utf-8",
        "https://example.com/stored",
    );
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type example.com/stored");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Stored Page");
    d.keys("h");
    d.frame();
    assert_eq!(d.title(), "History");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("4");
    d.frame();
    assert_eq!(d.dialog().map(|x| x.0), Some("Clear history?"));
    d.keys("enter");
    d.frame();
    assert_eq!(d.toast(), Some("History cleared"));
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let saved = h.join(".local/share/cpz-web-reader/history.txt");
    assert_eq!(fs::read_to_string(&saved).unwrap(), "");
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("h");
    d.frame();
    assert_eq!(d.title(), "History");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn deletes_a_download_after_holding_to_confirm() {
    let _one = ONE.lock().unwrap();
    let h = home("delete-download");
    let downloads = h.join("Downloads");
    fs::create_dir_all(&downloads).unwrap();
    let file = downloads.join("note.txt");
    fs::write(&file, "saved text").unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()));
    d.frame();
    d.keys("d");
    d.frame();
    assert_eq!(d.title(), "Downloads");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("delete");
    d.frame();
    assert_eq!(d.dialog().map(|x| x.0), Some("Delete download?"));
    d.keys("enter");
    assert!(
        d.dialog().is_some(),
        "Enter does not delete a file for good"
    );
    d.keys("down 7").wait(800).keys("up 7");
    d.frame();
    assert!(!file.exists(), "the download is removed");
    assert_eq!(d.toast(), Some("Deleted note.txt"));
    assert_eq!(d.title(), "Downloads");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn fetches_online_pages_and_falls_back_to_cache_only_offline() {
    let _one = ONE.lock().unwrap();
    let h = home("cache");
    let log = h.join("calls.txt");
    let offline = h.join("offline");
    let icon = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("icon.png");
    let curl = h.join("fake-cache-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nlast=''\nprev=''\nfor a in \"$@\"; do\n  if [ \"$prev\" = '-o' ]; then out=\"$a\"; fi\n  prev=\"$a\"\n  last=\"$a\"\ndone\nprintf '%s\\n' \"$last\" >> '{log}'\nif [ -f '{offline}' ] && [ \"$last\" = 'https://example.com/cached' ]; then\n  exit 7\nfi\ncase \"$last\" in\n  *pic.png) cp '{icon}' \"$out\" ;;\n  *) cat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>Cached Page</title></head><body><article><h1>Cached Page</h1><p>Enough text for the article reader to keep this cached page.</p><img src=\"https://example.com/pic.png\" alt=\"Pic\"></article></body></html>\nEOF\n  printf '200\\ttext/html; charset=utf-8\\thttps://example.com/cached\\n' ;;\nesac\nexit 0\n",
        log = log.display(),
        offline = offline.display(),
        icon = icon.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type example.com/cached");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Cached Page");
    let calls = || -> Vec<String> {
        fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    };
    assert_eq!(calls(), ["https://example.com/cached"]);
    // Online, opening the same address fetches fresh instead of using cache.
    d.keys("b");
    d.keys("enter");
    d.keys("type example.com/cached");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Cached Page");
    assert_eq!(calls().len(), 2);
    // The image is served from its own cache once fetched.
    d.keys("i");
    d.frame();
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Pic");
    let pic_calls = calls().iter().filter(|c| c.ends_with("pic.png")).count();
    assert_eq!(pic_calls, 1);
    assert_eq!(calls().len(), 3);
    d.keys("esc");
    d.frame();
    assert_eq!(d.title(), "Images (1)");
    d.keys("enter");
    d.frame();
    assert_eq!(d.title(), "Pic");
    assert_eq!(calls().len(), 3);
    // Offline, the cached page opens with an explanation.
    fs::write(&offline, b"1").unwrap();
    d.keys("b");
    d.keys("enter");
    d.keys("type example.com/cached");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Cached Page");
    assert_eq!(d.toast(), Some("Offline. Opened from cache"));
    assert_eq!(d.status().as_deref(), Some("OFFLINE"));
    assert_eq!(calls().len(), 4);
    // Reload offline still falls back to the cache.
    d.keys("r");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Cached Page");
    assert_eq!(d.toast(), Some("Offline. Opened from cache"));
    assert_eq!(calls().len(), 5);
    // Back online, Reload fetches fresh and clears the cached marker.
    fs::remove_file(&offline).unwrap();
    d.keys("r");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Cached Page");
    assert_ne!(d.status().as_deref(), Some("OFFLINE"));
    assert_eq!(calls().len(), 6);
    let cache_dir = h.join(".cache/cpz-web-reader/cache");
    assert!(fs::read_dir(&cache_dir).unwrap().next().is_some());
    // Clearing the cache removes the offline copy.
    d.keys("ctrl+shift+c");
    d.frame();
    assert_eq!(d.dialog().map(|x| x.0), Some("Clear cache?"));
    d.keys("enter");
    d.frame();
    assert_eq!(d.toast(), Some("Cache cleared"));
    assert!(!cache_dir.exists());
    d.keys("b");
    d.keys("enter");
    d.keys("type example.com/cached");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Cached Page");
    assert_eq!(calls().len(), 7);
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn article_links_open_by_tab_enter_and_click() {
    let _one = ONE.lock().unwrap();
    let h = home("article-links");
    let page = h.join("pick.md");
    fs::write(
        &page,
        "# Pick one\n\n[Go A](https://example.com/a)\n\nSecond paragraph with [Go B](https://example.com/b) inside it.\n",
    )
    .unwrap();
    let curl = h.join("fake-link-pages");
    let script = "#!/bin/sh\nout=''\nlast=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  last=\"$1\"\n  shift\ndone\ncase \"$last\" in\n  */a) title='Page A';;\n  *) title='Page B';;\nesac\ncat > \"$out\" <<EOF\n<!doctype html><html><head><title>$title</title></head><body><article><h1>$title</h1><p>Enough readable text for the article extractor to keep this page in the test.</p></article></body></html>\nEOF\nprintf '200\\ttext/html; charset=utf-8\\t%s\\n' \"$last\"\nexit 0\n";
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    assert_eq!(d.title(), "Pick one");
    // Tab focuses the first link and Enter opens it.
    d.keys("tab\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Page A");
    // Back, then click the first link in the article.
    d.keys("z");
    d.frame();
    assert_eq!(d.title(), "Pick one");
    d.click(20, 62);
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Page A");
    // Back and use the Links list; its selection survives a trip to a page.
    d.keys("z");
    d.frame();
    d.keys("l");
    d.frame();
    d.keys("down\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Page B");
    d.keys("z");
    d.frame();
    assert_eq!(d.title(), "Pick one");
    d.keys("l");
    d.frame();
    assert_eq!(d.title(), "Links (2)");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Page B");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn back_restores_the_reading_position() {
    let _one = ONE.lock().unwrap();
    let h = home("scroll-back");
    let page = h.join("long.md");
    let mut body = String::from("# Long page\n\n[Next](https://example.com/two)\n\n");
    for i in 1..=30 {
        body.push_str(&format!(
            "Paragraph {i} has enough words to make the article scroll on the small panel.\n\n"
        ));
    }
    fs::write(&page, body).unwrap();
    let curl = h.join("fake-two");
    let script = "#!/bin/sh\nout=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  shift\ndone\ncat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>Page Two</title></head><body><article><h1>Page Two</h1><p>Enough text for the second page of the reading position test.</p></article></body></html>\nEOF\nprintf '200\\ttext/html; charset=utf-8\\thttps://example.com/two\\n'\nexit 0\n";
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    d.keys("x\nx\nx\nx\nx\nx");
    d.frame();
    let scrolled = d.frame().pixels().to_vec();
    d.keys("l\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Page Two");
    d.keys("z");
    d.frame();
    assert_eq!(d.title(), "Long page");
    assert_eq!(d.frame().pixels(), scrolled.as_slice());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn cancels_a_page_load_and_retries_after_an_error() {
    let _one = ONE.lock().unwrap();
    let h = home("cancel-retry");
    let log = h.join("calls.txt");
    let curl = h.join("fake-cancel-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nlast=''\nprev=''\nfor a in \"$@\"; do\n  if [ \"$prev\" = '-o' ]; then out=\"$a\"; fi\n  prev=\"$a\"\n  last=\"$a\"\ndone\nprintf '%s\\n' \"$last\" >> '{log}'\ncase \"$last\" in\n  *slow*) sleep 1; printf 'Late Page' > \"$out\"; printf '200\\ttext/html\\thttps://example.com/slow\\n' ;;\n  *retry*)\n    n=$(cat '{count}' 2>/dev/null || echo 0)\n    n=$((n + 1))\n    echo \"$n\" > '{count}'\n    if [ \"$n\" = 1 ]; then\n      printf '500\\ttext/html\\thttps://example.com/retry\\n'\n    else\n      cat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>Retried Page</title></head><body><article><h1>Retried Page</h1><p>Enough readable text to show the retried page after the error.</p></article></body></html>\nEOF\n      printf '200\\ttext/html; charset=utf-8\\thttps://example.com/retry\\n'\n    fi ;;\nesac\nexit 0\n",
        log = log.display(),
        count = h.join("retry-count").display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type example.com/slow");
    d.keys("enter");
    d.frame();
    assert_eq!(d.title(), "Web Reader");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("esc");
    d.frame();
    assert_eq!(d.toast(), Some("Loading cancelled"));
    assert_eq!(d.title(), "Web Reader");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.jobs(1500);
    d.keys("enter");
    d.keys("type example.com/retry");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Couldn't open");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("r");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Retried Page");
    let calls = fs::read_to_string(&log).unwrap();
    assert_eq!(
        calls.lines().filter(|l| l.ends_with("/retry")).count(),
        2,
        "{calls}"
    );
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn cancels_a_download_and_reports_a_running_duplicate() {
    let _one = ONE.lock().unwrap();
    let h = home("cancel-download");
    let page = write_page(&h);
    let curl = h.join("fake-slow-curl");
    let script = "#!/bin/sh\nout=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  shift\ndone\nsleep 1\nprintf 'PDF' > \"$out\"\nexit 0\n";
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    d.keys("l\nenter");
    d.frame();
    assert_eq!(d.title(), "Downloads");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("esc");
    d.frame();
    d.keys("l\nenter");
    d.frame();
    assert_eq!(d.toast(), Some("Already downloading report.pdf"));
    d.keys("d");
    d.frame();
    d.keys("4");
    d.frame();
    assert_eq!(d.toast(), Some("Download cancelled"));
    assert_eq!(d.title(), "Downloads");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    assert!(!h.join("Downloads/report.pdf").exists());
    d.jobs(1500);
    assert!(!h.join("Downloads/report.pdf").exists());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn renames_a_duplicate_download_and_opens_the_folder() {
    let _one = ONE.lock().unwrap();
    let h = home("duplicate-download");
    let page = write_page(&h);
    let downloads = h.join("Downloads");
    fs::create_dir_all(&downloads).unwrap();
    fs::write(downloads.join("report.pdf"), "OLD").unwrap();
    let curl = fake_curl(&h, "NEW");
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    d.keys("l\nenter");
    d.jobs(3000);
    d.frame();
    let renamed = downloads.join("report (1).pdf");
    assert_eq!(fs::read(&renamed).unwrap(), b"NEW");
    assert_eq!(
        d.toast(),
        Some("Saved as report (1).pdf. A file with that name already existed.")
    );
    d.keys("ctrl+o");
    let opened = d.opened_requests();
    let last = opened.last().unwrap();
    assert_eq!(last.0.as_deref(), Some("files"));
    assert_eq!(last.1, downloads);
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn removes_one_history_entry() {
    let _one = ONE.lock().unwrap();
    let h = home("remove-history");
    let curl = fake_page_curl(
        &h,
        "<!doctype html><html><head><title>Stored Page</title></head><body><article><h1>Stored Page</h1><p>Enough text for the article reader to record this visit in history.</p></article></body></html>",
        "text/html; charset=utf-8",
        "https://example.com/stored",
    );
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type example.com/stored");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    d.keys("h");
    d.frame();
    assert_eq!(d.title(), "History");
    d.keys("delete");
    d.frame();
    assert_eq!(d.toast(), Some("Removed from history"));
    assert_eq!(d.title(), "History");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let saved = h.join(".local/share/cpz-web-reader/history.txt");
    assert_eq!(fs::read_to_string(&saved).unwrap(), "");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn tab_starts_at_a_link_on_screen_or_after_the_scroll() {
    let _one = ONE.lock().unwrap();
    let h = home("tab-scroll");
    let page = h.join("long.md");
    let mut body = String::from("# Top\n\n[First](https://example.com/a)\n\n");
    for i in 1..=12 {
        body.push_str(&format!(
            "Filler paragraph {i} has enough words to take one or two lines on the small panel.\n\n"
        ));
    }
    body.push_str("[Second](https://example.com/b)\n");
    fs::write(&page, body).unwrap();
    let curl = h.join("fake-tab-pages");
    let script = "#!/bin/sh\nout=''\nlast=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  last=\"$1\"\n  shift\ndone\ncase \"$last\" in\n  */b) title='Page B';;\n  *) title='Page A';;\nesac\ncat > \"$out\" <<EOF\n<!doctype html><html><head><title>$title</title></head><body><article><h1>$title</h1><p>Enough readable text for the article extractor to keep this page in the test.</p></article></body></html>\nEOF\nprintf '200\\ttext/html; charset=utf-8\\t%s\\n' \"$last\"\nexit 0\n";
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    // With no link on screen, Tab starts from the next link after the scroll.
    d.keys("x\nx\nx\nx\nx\nx\nx\nx");
    d.frame();
    d.keys("tab\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Page B");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn article_images_and_videos_open_from_their_text_placeholders() {
    let _one = ONE.lock().unwrap();
    let h = home("media-text");
    let log = h.join("calls.txt");
    let icon = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("icon.png");
    let curl = h.join("fake-media-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nlast=''\nprev=''\nfor a in \"$@\"; do\n  if [ \"$prev\" = '-o' ]; then out=\"$a\"; fi\n  prev=\"$a\"\n  last=\"$a\"\ndone\nprintf '%s\\n' \"$last\" >> '{log}'\ncase \"$last\" in\n  *pic.png) cp '{icon}' \"$out\" ;;\n  *clip.mp4) printf 'clip-bytes' > \"$out\" ;;\n  *) cat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>Gallery</title></head><body><article>\n<h1>Gallery</h1>\n<p>Some readable text around the pictures and the clip on this page.</p>\n<img src=\"https://example.com/pic.png\" alt=\"A nice photo\">\n<video title=\"Demo clip\" src=\"https://example.com/clip.mp4\"></video>\n<p>The end of the page has enough words for the article extractor.</p>\n</article></body></html>\nEOF\n  printf '200\\ttext/html; charset=utf-8\\thttps://example.com/gallery\\n' ;;\nesac\nexit 0\n",
        log = log.display(),
        icon = icon.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type example.com/gallery");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Gallery");
    // The first media placeholder opens the image viewer.
    d.keys("tab\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "A nice photo");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    // Back to the article: the next placeholder downloads and opens the clip.
    d.keys("esc");
    d.frame();
    assert_eq!(d.title(), "Gallery");
    d.keys("tab\ntab\nenter");
    d.jobs(3000);
    d.frame();
    let saved = h.join("Downloads/clip.mp4");
    assert_eq!(fs::read(&saved).unwrap(), b"clip-bytes");
    let opened = d.opened_requests();
    assert_eq!(opened.last().unwrap().1, saved);
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn tab_resumes_from_the_scroll_when_the_focused_link_scrolls_away() {
    let _one = ONE.lock().unwrap();
    let h = home("tab-lost-focus");
    let page = h.join("three.md");
    let mut body = String::from("# Top\n\n[A](https://example.com/a)\n\n");
    for i in 1..=12 {
        body.push_str(&format!(
            "Filler paragraph {i} has enough words to take one or two lines on the small panel.\n\n"
        ));
    }
    body.push_str("[B](https://example.com/b)\n\n");
    for i in 1..=12 {
        body.push_str(&format!(
            "More filler paragraph {i} has enough words to take one or two lines on the panel.\n\n"
        ));
    }
    body.push_str("[C](https://example.com/c)\n");
    fs::write(&page, body).unwrap();
    let curl = h.join("fake-three-pages");
    let script = "#!/bin/sh\nout=''\nlast=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  last=\"$1\"\n  shift\ndone\ncase \"$last\" in\n  */b) title='Page B';;\n  */c) title='Page C';;\n  *) title='Page A';;\nesac\ncat > \"$out\" <<EOF\n<!doctype html><html><head><title>$title</title></head><body><article><h1>$title</h1><p>Enough readable text for the article extractor to keep this page in the test.</p></article></body></html>\nEOF\nprintf '200\\ttext/html; charset=utf-8\\t%s\\n' \"$last\"\nexit 0\n";
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    // Focus A while it is on screen, then scroll to the bottom where only C is visible.
    d.keys("tab");
    d.frame();
    d.keys("end");
    d.frame();
    d.keys("tab\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Page C");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn start_and_bookmarks_return_to_start_and_clearing_history_resets_navigation() {
    let _one = ONE.lock().unwrap();
    let h = home("navigation");
    let log = h.join("calls.txt");
    let curl = h.join("fake-nav-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nlast=''\nprev=''\nfor a in \"$@\"; do\n  if [ \"$prev\" = '-o' ]; then out=\"$a\"; fi\n  prev=\"$a\"\n  last=\"$a\"\ndone\nprintf '%s\\n' \"$last\" >> '{log}'\ncat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>Page A</title></head><body><article><h1>Page A</h1><p>Enough readable text for the article reader to keep this page in history.</p></article></body></html>\nEOF\nprintf '200\\ttext/html; charset=utf-8\\thttps://example.com/page\\n'\nexit 0\n",
        log = log.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type example.com/page");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Page A");
    // Start, then Bookmarks, then Back returns to Start, not the page.
    d.keys("b");
    d.frame();
    assert_eq!(d.title(), "Web Reader");
    d.keys("j");
    d.frame();
    assert_eq!(d.title(), "Bookmarks");
    d.keys("esc");
    d.frame();
    assert_eq!(d.title(), "Web Reader");
    // Start is a fresh root: Back on it stays on Start, not the last page.
    d.keys("esc");
    d.frame();
    assert_eq!(d.title(), "Web Reader");
    // Clear history and cache, then Back from Start stays on Start.
    d.keys("h");
    d.frame();
    assert_eq!(d.title(), "History");
    d.keys("4");
    d.frame();
    assert_eq!(d.dialog().map(|x| x.0), Some("Clear history?"));
    d.keys("enter");
    d.frame();
    assert_eq!(d.toast(), Some("History cleared"));
    d.keys("ctrl+shift+c");
    d.frame();
    assert_eq!(d.dialog().map(|x| x.0), Some("Clear cache?"));
    d.keys("enter");
    d.frame();
    assert_eq!(d.toast(), Some("Cache cleared"));
    d.keys("esc");
    d.frame();
    assert_eq!(d.title(), "Web Reader");
    d.keys("esc");
    d.frame();
    assert_eq!(d.title(), "Web Reader");
    // The cache is empty, so the next open fetches the page again.
    d.keys("enter");
    d.keys("type example.com/page");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Page A");
    let calls = fs::read_to_string(&log).unwrap();
    assert_eq!(calls.lines().count(), 2, "{calls}");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn a_bookmark_opened_from_start_backs_to_start_and_forward_returns() {
    let _one = ONE.lock().unwrap();
    let h = home("start-bookmark");
    let data = h.join(".local/share/cpz-web-reader");
    fs::create_dir_all(&data).unwrap();
    fs::write(
        data.join("bookmarks.txt"),
        "https://example.com/b\tExample B\n",
    )
    .unwrap();
    let curl = fake_page_curl(
        &h,
        "<!doctype html><html><head><title>Page B</title></head><body><article><h1>Page B</h1><p>Enough readable text for the bookmarked page in the navigation test.</p></article></body></html>",
        "text/html; charset=utf-8",
        "https://example.com/b",
    );
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("j");
    d.frame();
    assert_eq!(d.title(), "Bookmarks");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Page B");
    d.keys("z");
    d.frame();
    assert_eq!(d.title(), "Web Reader");
    d.keys("c");
    d.frame();
    assert_eq!(d.title(), "Page B");
    // Nested screens unwind one step at a time.
    d.keys("j");
    d.frame();
    assert_eq!(d.title(), "Bookmarks");
    d.keys("h");
    d.frame();
    assert_eq!(d.title(), "History");
    d.keys("esc");
    assert_eq!(d.title(), "Bookmarks");
    d.keys("esc");
    assert_eq!(d.title(), "Page B");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn views_webp_and_opens_the_link_around_an_unsupported_image() {
    use image_webp::{ColorType, WebPEncoder};
    let _one = ONE.lock().unwrap();
    let h = home("webp-linked");
    let mut webp = Vec::new();
    WebPEncoder::new(&mut webp)
        .encode(
            &[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0],
            2,
            2,
            ColorType::Rgb8,
        )
        .unwrap();
    let webp_path = h.join("pic.webp");
    fs::write(&webp_path, &webp).unwrap();
    let curl = h.join("fake-webp-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nlast=''\nprev=''\nfor a in \"$@\"; do\n  if [ \"$prev\" = '-o' ]; then out=\"$a\"; fi\n  prev=\"$a\"\n  last=\"$a\"\ndone\ncase \"$last\" in\n  *pic.webp) cp '{webp}' \"$out\" ;;\n  *page-two*) cat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>Page Two</title></head><body><article><h1>Page Two</h1><p>Enough readable text for the linked page after the unsupported picture.</p></article></body></html>\nEOF\n    printf '200\\ttext/html; charset=utf-8\\thttps://example.com/page-two\\n' ;;\n  *) cat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>Pics</title></head><body><article>\n<h1>Pics</h1>\n<p>Some readable text around the pictures so this page is extracted cleanly.</p>\n<img src=\"https://example.com/pic.webp\" alt=\"Webp picture\">\n<a href=\"https://example.com/page-two\"><img src=\"https://example.com/vector.avif\" alt=\"Vector\"></a>\n<p>The end of the page has enough words for the article reader.</p>\n</article></body></html>\nEOF\n  printf '200\\ttext/html; charset=utf-8\\thttps://example.com/page\\n' ;;\nesac\nexit 0\n",
        webp = webp_path.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type example.com/page");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Pics");
    // The WebP placeholder opens in the viewer.
    d.keys("tab\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Webp picture");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("esc");
    d.frame();
    assert_eq!(d.title(), "Pics");
    // The unsupported image opens an unavailable viewer with a Link button.
    d.keys("tab\ntab\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Vector");
    assert_eq!(d.dialog().map(|x| x.0), Some("Save image?"));
    d.keys("esc");
    d.frame();
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("4");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Page Two");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn a_card_image_opens_in_the_viewer_with_its_article_link() {
    let _one = ONE.lock().unwrap();
    let h = home("card-link");
    let mut cards = String::new();
    for i in 1..=5 {
        cards.push_str(&format!(
            r#"<div class="card"><div class="media"><img src="https://example.com/thumb{i}.jpg" alt="Card title {i}"></div><div class="body"><div class="title"><a href="https://example.com/post{i}">Card title {i}</a></div><div class="meta">News Author {i}</div><p>Some readable text for card {i} with enough words for Readability to keep this block.</p></div></div>"#
        ));
    }
    let body = format!(
        "<html><head><title>Home</title></head><body><main><div class=\"section\">{cards}</div></main></body></html>"
    );
    let icon = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("icon.png");
    let curl = h.join("fake-card-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nlast=''\nprev=''\nfor a in \"$@\"; do\n  if [ \"$prev\" = '-o' ]; then out=\"$a\"; fi\n  prev=\"$a\"\n  last=\"$a\"\ndone\ncase \"$last\" in\n  *post1*) cat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>Card Article</title></head><body><article><h1>Card Article</h1><p>Enough readable text for the linked article page in the test.</p></article></body></html>\nEOF\n    printf '200\\ttext/html; charset=utf-8\\thttps://example.com/post1\\n' ;;\n  *thumb1.jpg) cp '{icon}' \"$out\" ;;\n  *) cat > \"$out\" <<'EOF'\n{body}\nEOF\n    printf '200\\ttext/html; charset=utf-8\\thttps://example.com/home\\n' ;;\nesac\nexit 0\n",
        body = body,
        icon = icon.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type example.com/home");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Home");
    d.keys("tab\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Card title 1");
    // The viewer opens first; Link on key 4 follows the wrapping article link.
    d.keys("4");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Card Article");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn history_arrows_move_selection_without_clearing() {
    let _one = ONE.lock().unwrap();
    let h = home("history-arrows");
    let data = h.join(".local/share/cpz-web-reader");
    fs::create_dir_all(&data).unwrap();
    fs::write(
        data.join("history.txt"),
        "https://example.com/a\tPage A\nhttps://example.com/b\tPage B\n",
    )
    .unwrap();
    let curl = h.join("fake-history-arrow-curl");
    let script = "#!/bin/sh\nout=''\nlast=''\nprev=''\nfor a in \"$@\"; do\n  if [ \"$prev\" = '-o' ]; then out=\"$a\"; fi\n  prev=\"$a\"\n  last=\"$a\"\ndone\ncase \"$last\" in\n  */b) title='Page B';;\n  *) title='Page A';;\nesac\ncat > \"$out\" <<EOF\n<!doctype html><html><head><title>$title</title></head><body><article><h1>$title</h1><p>Enough readable text for the history arrow test page.</p></article></body></html>\nEOF\nprintf '200\\ttext/html; charset=utf-8\\t%s\\n' \"$last\"\nexit 0\n";
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("h");
    d.frame();
    assert_eq!(d.title(), "History");
    // x is the Down arrow here; it moves to the second row, not Clear history.
    d.keys("x");
    d.frame();
    assert_eq!(d.dialog(), None);
    assert_eq!(d.title(), "History");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Page B");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn language_setting_changes_the_accept_language_header() {
    let _one = ONE.lock().unwrap();
    let h = home("language-header");
    let log = h.join("args.txt");
    let curl = h.join("fake-lang-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nlast=''\nprev=''\nfor a in \"$@\"; do\n  if [ \"$prev\" = '-o' ]; then out=\"$a\"; fi\n  printf '%s\\n' \"$a\" >> '{log}'\n  prev=\"$a\"\n  last=\"$a\"\ndone\ncat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>Language Page</title></head><body><article><h1>Language Page</h1><p>Enough readable text for the Accept Language test page.</p></article></body></html>\nEOF\nprintf '200\\ttext/html; charset=utf-8\\thttps://example.com/lang\\n'\nexit 0\n",
        log = log.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("ctrl+l");
    assert_eq!(d.toast(), Some("Language: German"));
    d.keys("enter");
    d.keys("type example.com/lang");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Language Page");
    let args = fs::read_to_string(&log).unwrap();
    assert!(
        args.contains("Accept-Language: de-DE,de;q=0.9,en-US;q=0.8,en;q=0.7"),
        "{args}"
    );
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn google_news_links_resolve_to_the_publisher() {
    let _one = ONE.lock().unwrap();
    let h = home("google-news");
    let body_log = h.join("batch-body.txt");
    let curl = h.join("fake-gnews-curl");
    let script = r#"#!/bin/sh
out=''
prev=''
last=''
for a in "$@"; do
  if [ "$prev" = '-o' ]; then out="$a"; fi
  prev="$a"
  last="$a"
done
case "$last" in
  *batchexecute*)
    cat > '{log}'
    cat > "$out" <<'EOF'
)]}'

[["wrb.fr","Fbv4je","[\"garturlres\",\"https://publisher.example/story\",1]",null]]
EOF
    printf '200\tapplication/json\thttps://news.google.com/_/DotsSplashUi/data/batchexecute\n'
    ;;
  *news.google.com/read/FAKEID*)
    cat > "$out" <<'EOF'
<!doctype html><html><head><title>Google News</title></head><body><div data-n-a-id="FAKEID" data-n-a-sg="SIG" data-n-a-ts="1798393805"></div></body></html>
EOF
    printf '200\ttext/html; charset=utf-8\thttps://news.google.com/read/FAKEID?hl=uk\n'
    ;;
  *)
    cat > "$out" <<'EOF'
<!doctype html><html><head><title>Publisher Story</title></head><body><article><h1>Publisher Story</h1><p>Resolved article body text from the publisher.</p></article></body></html>
EOF
    printf '200\ttext/html; charset=utf-8\thttps://publisher.example/story\n'
    ;;
esac
exit 0
"#
    .replace("{log}", &body_log.to_string_lossy());
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type news.google.com/read/FAKEID?hl=uk");
    d.keys("enter");
    d.jobs(5000);
    d.frame();
    assert_eq!(d.title(), "Publisher Story");
    let body = fs::read_to_string(&body_log).unwrap();
    assert!(body.starts_with("f.req="), "{body}");
    assert!(body.contains("Fbv4je"), "{body}");
    assert!(body.contains("FAKEID"), "{body}");
    assert!(body.contains("SIG"), "{body}");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn back_restores_scroll_after_opening_a_link_inside_the_article() {
    let _one = ONE.lock().unwrap();
    let h = home("scroll-link-back");
    let page = h.join("long-link.md");
    let mut body = String::from("# Long page\n\n");
    for i in 1..=35 {
        body.push_str(&format!(
            "Paragraph {i} has enough words to make the article scroll on the small panel.\n\n"
        ));
    }
    body.push_str("A final paragraph with [Next](https://example.com/two) inside it.\n");
    fs::write(&page, body).unwrap();
    let curl = h.join("fake-two");
    let script = "#!/bin/sh\nout=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  shift\ndone\ncat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>Page Two</title></head><body><article><h1>Page Two</h1><p>Enough text for the second page of the reading position test.</p></article></body></html>\nEOF\nprintf '200\\ttext/html; charset=utf-8\\thttps://example.com/two\\n'\nexit 0\n";
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    d.keys("end");
    let before = d.frame().pixels().to_vec();
    d.keys("tab\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Page Two");
    d.keys("z");
    d.frame();
    assert_eq!(d.title(), "Long page");
    assert_eq!(d.frame().pixels(), before.as_slice());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn known_search_engines_offer_duckduckgo_and_forward_the_query() {
    let _one = ONE.lock().unwrap();
    let h = home("ddg-search-offer");
    let log = h.join("requests.txt");
    let curl = h.join("fake-search-curl");
    let script = format!(
        r#"#!/bin/sh
out=''
last=''
prev=''
for a in "$@"; do
  if [ "$prev" = '-o' ]; then out="$a"; fi
  prev="$a"
  last="$a"
done
printf '%s\n' "$last" >> '{log}'
cat > "$out" <<'EOF'
<!doctype html><html><head><title>DuckDuckGo Results</title></head><body><article><h1>DuckDuckGo Results</h1><p>Results from the HTML endpoint.</p></article></body></html>
EOF
printf '200\ttext/html; charset=utf-8\t%s\n' "$last"
exit 0
"#,
        log = log.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type google.com/search?q=cardputerzero");
    d.keys("enter");
    assert_eq!(d.dialog().map(|x| x.0), Some("Use DuckDuckGo?"));
    assert!(!log.exists(), "the engine request waits for the answer");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "DuckDuckGo Results");
    let requests = fs::read_to_string(&log).unwrap();
    assert_eq!(
        requests.lines().collect::<Vec<_>>(),
        vec!["https://html.duckduckgo.com/html/?q=cardputerzero"]
    );
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn declining_duckduckgo_uses_the_original_search_engine() {
    let _one = ONE.lock().unwrap();
    let h = home("search-decline");
    let log = h.join("requests.txt");
    let curl = h.join("fake-search-decline-curl");
    let script = format!(
        r#"#!/bin/sh
out=''
last=''
prev=''
for a in "$@"; do
  if [ "$prev" = '-o' ]; then out="$a"; fi
  prev="$a"
  last="$a"
done
printf '%s\n' "$last" >> '{log}'
cat > "$out" <<'EOF'
<!doctype html><html><head><title>Original Engine</title></head><body><article><h1>Original Engine</h1><p>Original engine response.</p></article></body></html>
EOF
printf '200\ttext/html; charset=utf-8\t%s\n' "$last"
exit 0
"#,
        log = log.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type bing.com/search?q=cardputerzero");
    d.keys("enter");
    assert_eq!(d.dialog().map(|x| x.0), Some("Use DuckDuckGo?"));
    d.keys("esc");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Original Engine");
    let requests = fs::read_to_string(&log).unwrap();
    assert_eq!(
        requests.lines().collect::<Vec<_>>(),
        vec!["https://bing.com/search?q=cardputerzero"]
    );
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn failed_image_offers_to_save_the_file_to_downloads() {
    let _one = ONE.lock().unwrap();
    let h = home("image-save-offer");
    let page = h.join("pics.html");
    fs::write(
        &page,
        r#"<!doctype html><html><head><title>Pics</title></head><body><article>
        <h1>Pics</h1>
        <p>Some readable text around the pictures so this page stays in the reader.</p>
        <img src="https://example.com/tiny.png" alt="Tiny picture" width="16" height="16">
        <img src="https://example.com/anim.gif" alt="Animation">
        </article></body></html>"#,
    )
    .unwrap();
    let icon = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("icon.png");
    let curl = h.join("fake-save-offer-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nlast=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  last=\"$1\"\n  shift\ndone\ncase \"$last\" in\n  *tiny.png*) cp '{}' \"$out\" ;;\n  *anim.gif*) printf 'GIF89a' > \"$out\" ;;\n  *) printf 'x' > \"$out\" ;;\nesac\nexit 0\n",
        icon.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    assert_eq!(d.title(), "Pics");
    // A small image in the content still opens even though the Images list
    // would normally skip icons.
    d.keys("tab\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Tiny picture");
    assert_eq!(d.dialog(), None);
    d.keys("esc");
    d.frame();
    // The unsupported GIF asks whether to save the file.
    d.keys("tab\ntab\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Animation");
    assert_eq!(d.dialog().map(|x| x.0), Some("Save image?"));
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Downloads");
    assert_eq!(fs::read(h.join("Downloads/anim.gif")).unwrap(), b"GIF89a");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn shift_tab_moves_focus_backwards_through_links() {
    let _one = ONE.lock().unwrap();
    let h = home("tab-back");
    let page = h.join("links.md");
    fs::write(
        &page,
        "# Links\n\n[A](https://example.com/a) [B](https://example.com/b) [C](https://example.com/c)\n",
    )
    .unwrap();
    let curl = h.join("fake-tab-back-curl");
    let script = "#!/bin/sh\nout=''\nlast=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  last=\"$1\"\n  shift\ndone\ncase \"$last\" in\n  */a) title='Page A';;\n  */b) title='Page B';;\n  *) title='Page C';;\nesac\ncat > \"$out\" <<EOF\n<!doctype html><html><head><title>$title</title></head><body><article><h1>$title</h1><p>Enough readable text for the article extractor to keep this page in the test.</p></article></body></html>\nEOF\nprintf '200\\ttext/html; charset=utf-8\\t%s\\n' \"$last\"\nexit 0\n";
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    // With no focus, Shift+Tab starts at the last link on screen.
    d.keys("shift+tab\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Page C");
    d.keys("z");
    d.frame();
    assert_eq!(d.title(), "Links");
    // Tab to B, then Shift+Tab back to A instead of moving towards C.
    d.keys("tab\ntab\nshift+tab\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Page A");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn article_chips_and_menu_keys_work_after_navigation() {
    let _one = ONE.lock().unwrap();
    let h = home("article-bars");
    let page = h.join("page.html");
    fs::write(
        &page,
        r#"<!doctype html><html><head><title>Article Page</title></head><body><article>
        <h1>Article Page</h1>
        <p>Some readable text with <a href="https://example.com/next">a link</a>.</p>
        <form action="https://example.com/search" method="get" name="site-search">
          <label for="q">Query</label><input id="q" name="q">
          <input type="submit" value="Search">
        </form>
        </article></body></html>"#,
    )
    .unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()));
    d.open(&[page.as_path()]);
    d.frame();
    assert_eq!(d.title(), "Article Page");
    // Bottom chip 4 opens Forms.
    d.keys("4");
    d.frame();
    assert_eq!(d.title(), "Forms (1)");
    d.keys("esc");
    d.frame();
    assert_eq!(d.title(), "Article Page");
    // Bottom chip 7 opens Address.
    d.keys("7");
    assert_eq!(d.dialog().map(|x| x.0), Some("Address"));
    d.keys("esc");
    d.frame();
    // Key 8 opens the app menu.
    d.keys("8");
    assert!(d.menu_open(), "the app menu opens from an article");
    d.keys("esc");
    d.frame();
    assert!(!d.menu_open());
    assert_eq!(d.title(), "Article Page");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn address_words_search_duckduckgo_html() {
    let _one = ONE.lock().unwrap();
    let h = home("address-search");
    let log = h.join("args.txt");
    let curl = h.join("fake-address-search-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nprev=''\nlast=''\nfor a in \"$@\"; do\n  if [ \"$prev\" = '-o' ]; then out=\"$a\"; fi\n  printf '%s\\n' \"$a\" >> '{log}'\n  prev=\"$a\"\n  last=\"$a\"\ndone\ncat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>DuckDuckGo Results</title></head><body><article><h1>DuckDuckGo Results</h1><p>Results from the HTML endpoint are readable.</p></article></body></html>\nEOF\nprintf '200\\ttext/html; charset=utf-8\\t%s\\n' \"$last\"\nexit 0\n",
        log = log.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type cardputer zero");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "DuckDuckGo Results");
    let args = fs::read_to_string(&log).unwrap();
    assert!(
        args.lines()
            .any(|a| a == "https://html.duckduckgo.com/html/?q=cardputer+zero"),
        "{args}"
    );
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn cancelling_an_image_load_keeps_the_viewer_open() {
    let _one = ONE.lock().unwrap();
    let h = home("image-cancel");
    let page = h.join("pic.html");
    fs::write(
        &page,
        r#"<!doctype html><html><head><title>Pics</title></head><body><article>
        <h1>Pics</h1><p>Some readable text around the slow picture.</p>
        <img src="https://example.com/slow.png" alt="Slow picture">
        </article></body></html>"#,
    )
    .unwrap();
    let curl = h.join("fake-slow-image-curl");
    let script = "#!/bin/sh\nout=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  shift\ndone\nsleep 1\nprintf 'late' > \"$out\"\nexit 0\n";
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    d.keys("tab\nenter");
    d.frame();
    assert_eq!(d.title(), "Slow picture");
    d.keys("esc");
    d.frame();
    assert_eq!(d.title(), "Slow picture");
    assert_eq!(d.toast(), Some("Image loading cancelled"));
    d.jobs(1500);
    assert_eq!(d.dialog(), None);
    d.keys("esc");
    d.frame();
    assert_eq!(d.title(), "Pics");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn required_form_fields_block_an_empty_submit() {
    let _one = ONE.lock().unwrap();
    let h = home("required-form");
    let page = h.join("form.html");
    fs::write(
        &page,
        r#"<!doctype html><html><head><title>Contact</title></head><body><article>
        <h1>Contact</h1><p>Some readable text around the required form.</p>
        <form action="https://example.com/search" method="post" name="contact">
          <label for="q">Query</label><input id="q" name="q" required>
          <input type="submit" value="Send">
        </form>
        </article></body></html>"#,
    )
    .unwrap();
    let log = h.join("body.txt");
    let curl = h.join("fake-required-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  shift\ndone\ncat > '{log}'\ncat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>Sent</title></head><body><article><h1>Sent</h1><p>The required form was sent with enough text for the reader.</p></article></body></html>\nEOF\nprintf '200\\ttext/html; charset=utf-8\\thttps://example.com/search\\n'\nexit 0\n",
        log = log.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    d.keys("m\nenter");
    d.frame();
    assert_eq!(d.title(), "contact");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    // Move from the empty required field to Send and press Enter.
    d.keys("down\nenter");
    d.frame();
    assert_eq!(d.toast(), Some("Required field: Query"));
    assert!(!log.exists(), "nothing was submitted");
    // Fill it, then submit.
    d.keys("up\nenter");
    d.keys("type rust");
    d.keys("enter");
    d.keys("down\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Sent");
    assert_eq!(fs::read_to_string(&log).unwrap(), "q=rust");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn holding_tab_repeats_without_breaking_the_menu() {
    let _one = ONE.lock().unwrap();
    let h = home("tab-hold-safe");
    let page = h.join("links.md");
    fs::write(
        &page,
        "# Links\n\n[A](https://example.com/a) [B](https://example.com/b) [C](https://example.com/c)\n",
    )
    .unwrap();
    let curl = h.join("fake-tab-hold-safe-curl");
    let script = "#!/bin/sh\nout=''\nlast=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  last=\"$1\"\n  shift\ndone\ncase \"$last\" in\n  */a) title='Page A';;\n  */b) title='Page B';;\n  *) title='Page C';;\nesac\ncat > \"$out\" <<EOF\n<!doctype html><html><head><title>$title</title></head><body><article><h1>$title</h1><p>Enough readable text for the article extractor to keep this page in the test.</p></article></body></html>\nEOF\nprintf '200\\ttext/html; charset=utf-8\\t%s\\n' \"$last\"\nexit 0\n";
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.frame();
    // First press focuses A; the timer moves on to B while Tab stays down.
    d.keys("down tab").wait(520).keys("up tab");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Page B");
    d.keys("z");
    d.frame();
    assert_eq!(d.title(), "Links");
    // After release the app menu still works.
    d.keys("8");
    assert!(d.menu_open());
    d.keys("esc");
    d.frame();
    assert!(!d.menu_open());
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn duckduckgo_result_links_open_the_real_site() {
    let _one = ONE.lock().unwrap();
    let h = home("ddg-result");
    let log = h.join("args.txt");
    let curl = h.join("fake-ddg-result-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nlast=''\nprev=''\nfor a in \"$@\"; do\n  if [ \"$prev\" = '-o' ]; then out=\"$a\"; fi\n  printf '%s\\n' \"$a\" >> '{log}'\n  prev=\"$a\"\n  last=\"$a\"\ndone\ncat > \"$out\" <<'EOF'\n<!doctype html><html><head><title>Hacker News</title></head><body><article><h1>Hacker News</h1><p>Enough readable text from Hacker News to stay in the reader.</p></article></body></html>\nEOF\nprintf '200\\ttext/html; charset=utf-8\\t%s\\n' \"$last\"\nexit 0\n",
        log = log.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type https://duckduckgo.com/l/?uddg=https%3A%2F%2Fnews.ycombinator.com%2F&rut=abc");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Hacker News");
    let args = fs::read_to_string(&log).unwrap();
    assert!(
        args.lines().any(|a| a == "https://news.ycombinator.com/"),
        "{args}"
    );
    assert!(
        !args.lines().any(|a| a.contains("duckduckgo.com/l/")),
        "{args}"
    );
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn ico_images_preload_and_render_inline_in_content() {
    let _one = ONE.lock().unwrap();
    let h = home("inline-ico");
    let page = h.join("pics.html");
    fs::write(
        &page,
        r#"<!doctype html><html><head><title>Pics</title></head><body><article>
        <h1>Pics</h1><p>Some readable text around the site icon.</p>
        <img src="https://example.com/icon.ico" alt="Site icon">
        </article></body></html>"#,
    )
    .unwrap();
    let ico_path = h.join("icon.ico");
    let mut ico = vec![0u8, 0, 1, 0, 1, 0];
    ico.extend_from_slice(&[2, 2, 0, 0, 1, 0, 32, 0]);
    ico.extend_from_slice(&56u32.to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(&40u32.to_le_bytes());
    ico.extend_from_slice(&2i32.to_le_bytes());
    ico.extend_from_slice(&4i32.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&32u16.to_le_bytes());
    ico.extend_from_slice(&0u32.to_le_bytes());
    ico.extend_from_slice(&[0u8; 20]);
    ico.extend_from_slice(&[255, 0, 0, 255, 0, 0, 0, 0]);
    ico.extend_from_slice(&[0, 0, 255, 255, 0, 255, 0, 255]);
    fs::write(&ico_path, &ico).unwrap();
    let log = h.join("calls.txt");
    let curl = h.join("fake-ico-curl");
    let script = format!(
        "#!/bin/sh\nout=''\nlast=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = '-o' ]; then shift; out=\"$1\"; fi\n  last=\"$1\"\n  shift\ndone\nprintf '%s\\n' \"$last\" >> '{log}'\ncp '{ico}' \"$out\"\nexit 0\n",
        log = log.display(),
        ico = ico_path.display()
    );
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.open(&[page.as_path()]);
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Pics");
    let calls = fs::read_to_string(&log).unwrap();
    assert!(
        calls.lines().any(|l| l == "https://example.com/icon.ico"),
        "{calls}"
    );
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    // The cached ICO still opens in the viewer.
    d.keys("tab\nenter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Site icon");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn a_torrent_response_uses_the_disposition_name_and_type() {
    let _one = ONE.lock().unwrap();
    let h = home("torrent");
    let curl = h.join("fake-torrent-curl");
    let script = r#"#!/bin/sh
out=''
hdr=''
prev=''
for a in "$@"; do
  if [ "$prev" = '-o' ]; then out="$a"; fi
  if [ "$prev" = '-D' ]; then hdr="$a"; fi
  prev="$a"
done
if [ -n "$hdr" ]; then
  printf 'HTTP/2 200 \r\ncontent-type: application/x-bittorrent\r\ncontent-disposition: attachment; filename="Harry Potter 2160p H265 SDR.torrent"\r\ncontent-length: 17\r\n\r\n' > "$hdr"
fi
if [ -n "$out" ]; then printf 'd8:announce:test' > "$out"; fi
printf '200\tapplication/x-bittorrent\thttps://toloka.to/download.php?id=717825\n'
exit 0
"#;
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type toloka.to/download.php?id=717825");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Downloads");
    let saved = h.join("Downloads/Harry Potter 2160p H265 SDR.torrent");
    assert!(
        saved.is_file(),
        "saved with the Content-Disposition name: {:?}",
        fs::read_dir(h.join("Downloads"))
            .map(|rd| rd.flatten().map(|e| e.file_name()).collect::<Vec<_>>())
    );
    assert_eq!(fs::read(&saved).unwrap(), b"d8:announce:test");
    assert!(!h.join("Downloads/download.php").exists());
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn an_attachment_named_download_uses_headers_and_mime_extension() {
    let _one = ONE.lock().unwrap();
    let h = home("torrent-no-disposition");
    let curl = h.join("fake-torrent-curl2");
    let script = r#"#!/bin/sh
out=''
hdr=''
prev=''
for a in "$@"; do
  if [ "$prev" = '-o' ]; then out="$a"; fi
  if [ "$prev" = '-D' ]; then hdr="$a"; fi
  prev="$a"
done
if [ -n "$hdr" ]; then
  printf 'HTTP/2 200 \r\ncontent-type: application/x-bittorrent\r\ncontent-disposition: attachment\r\ncontent-length: 17\r\n\r\n' > "$hdr"
fi
if [ -n "$out" ]; then printf 'd8:announce:test' > "$out"; fi
printf '200\tapplication/x-bittorrent\thttps://example.com/download.php?id=717825\n'
exit 0
"#;
    fs::write(&curl, script).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()).with_curl(curl.to_string_lossy()));
    d.frame();
    d.keys("enter");
    d.keys("type example.com/download.php?id=717825");
    d.keys("enter");
    d.jobs(3000);
    d.frame();
    assert_eq!(d.title(), "Downloads");
    let saved = h.join("Downloads/download.torrent");
    assert!(saved.is_file(), "the MIME type gives the extension");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let _ = fs::remove_dir_all(&h);
}
