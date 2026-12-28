//! Web Reader's local flow: opening a page, its links list, and the
//! Downloads list. Job tests live in tests/jobs.rs, alone in their binary.

use cpz_web_reader::app::WebReader;
use gh0st_app::testing::Driver;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

fn home(name: &str) -> PathBuf {
    let h = std::env::temp_dir().join(format!("cpz-web-reader-flow-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&h);
    fs::create_dir_all(&h).unwrap();
    h
}

fn write_page(home: &Path) -> PathBuf {
    let p = home.join("page.html");
    fs::write(
        &p,
        r#"<!doctype html><html><head><title>Test Page</title></head>
        <body><nav>Menu</nav><article>
        <h1>Test Page</h1>
        <p>Hello <strong>reader</strong>. <a href="https://example.com/report.pdf">Download report</a></p>
        <p><a href="https://example.com/next.html">Next</a></p>
        </article></body></html>"#,
    )
    .unwrap();
    p
}

#[test]
fn opens_a_local_page_and_shows_its_links() {
    let h = home("page");
    let path = write_page(&h);
    let mut d = Driver::new(WebReader::with_home(h.clone()));
    d.open(&[path.as_path()]);
    d.frame();
    assert_eq!(d.title(), "Test Page");
    assert!(d.lint().is_empty(), "{:?}", d.lint());

    d.keys("x");
    d.keys("f");

    d.keys("l");
    d.frame();
    assert_eq!(d.title(), "Links (2)");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("esc");
    assert_eq!(d.title(), "Test Page");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn downloads_list_files_newest_first_and_can_reload() {
    let h = home("list");
    let dl = h.join("Downloads");
    fs::create_dir_all(&dl).unwrap();
    let old = dl.join("old.txt");
    let new = dl.join("new.pdf");
    fs::write(&old, b"old").unwrap();
    fs::write(&new, b"new file").unwrap();
    fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(100))
        .unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()));
    d.keys("6");
    d.frame();
    assert_eq!(d.title(), "Downloads");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("enter");
    let opened = d.opened_requests();
    assert_eq!(opened[0].1, new);
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn address_dialog_refuses_a_bad_address_and_keeps_typing() {
    let h = home("address");
    let mut d = Driver::new(WebReader::with_home(h.clone()));
    d.frame();
    d.keys("enter");
    d.keys("type ftp://example.com");
    d.keys("enter");
    assert!(d.frame_due(), "the dialog stays open with its error");
    assert!(!d.toast().is_some());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn start_opens_bookmarks_and_history_without_a_page() {
    let h = home("start-lists");
    let data = h.join(".local/share/cpz-web-reader");
    fs::create_dir_all(&data).unwrap();
    fs::write(
        data.join("bookmarks.txt"),
        "https://example.com/a\tExample A\n",
    )
    .unwrap();
    fs::write(
        data.join("history.txt"),
        "https://example.com/b\tExample B\n",
    )
    .unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()));
    d.frame();
    assert_eq!(d.title(), "Web Reader");
    d.keys("j");
    d.frame();
    assert_eq!(d.title(), "Bookmarks");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("esc");
    assert_eq!(d.title(), "Web Reader");
    d.keys("h");
    d.frame();
    assert_eq!(d.title(), "History");
    d.keys("esc");
    d.keys("5");
    assert_eq!(d.title(), "Bookmarks");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn saves_a_page_to_disk_and_opens_it_again() {
    let h = home("save-open");
    let path = write_page(&h);
    let mut d = Driver::new(WebReader::with_home(h.clone()));
    d.open(&[path.as_path()]);
    d.frame();
    assert_eq!(d.title(), "Test Page");
    d.keys("s");
    let picks = d.picks();
    assert_eq!(picks.len(), 1);
    assert_eq!(picks[0].mode, gh0st_app::PickMode::Save);
    assert_eq!(picks[0].name, "Test Page.md");
    let out = h.join("saved.md");
    d.answer_pick(Some(vec![out.clone()]));
    d.frame();
    let text = fs::read_to_string(&out).unwrap();
    assert!(text.contains("# Test Page"), "{text}");
    assert!(text.contains("Hello **reader**"), "{text}");
    d.keys("esc");
    assert_eq!(d.title(), "Web Reader");
    d.keys("o");
    let picks = d.picks();
    assert_eq!(picks.len(), 1);
    assert_eq!(picks[0].mode, gh0st_app::PickMode::Open);
    d.answer_pick(Some(vec![out.clone()]));
    d.frame();
    assert_eq!(d.title(), "Test Page");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn finds_text_and_steps_through_matches() {
    let h = home("find");
    let page = h.join("notes.md");
    let mut body = String::from("# Notes\n\n");
    body.push_str(
        "First line has needle here and enough other words to fill a row on the panel.\n\n",
    );
    for i in 1..=10 {
        body.push_str(&format!(
            "Paragraph {i} is plain filler text that takes up room in the article layout.\n\n"
        ));
    }
    body.push_str("Another needle appears near the end of the page.\n");
    fs::write(&page, body).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()));
    d.open(&[page.as_path()]);
    d.frame();
    let before = d.frame().pixels().to_vec();
    d.keys("ctrl+f");
    assert_eq!(d.dialog().map(|x| x.0), Some("Find in page"));
    d.keys("type needle");
    d.keys("enter");
    d.frame();
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    assert_ne!(
        d.frame().pixels(),
        before.as_slice(),
        "the first match scrolls into view"
    );
    d.keys("n");
    d.frame();
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("p");
    d.frame();
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("ctrl+f");
    d.keys("type zzzzz");
    d.keys("enter");
    assert_eq!(d.toast(), Some("No matches"));
    d.keys("ctrl+shift+f");
    d.frame();
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn copies_the_page_as_plain_text() {
    let h = home("copy-text");
    let page = h.join("notes.md");
    fs::write(
        &page,
        "# Notes\n\nRead the [article](https://example.com/a) and **rest**.\n\n- one\n- two\n",
    )
    .unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()));
    d.open(&[page.as_path()]);
    d.frame();
    d.keys("y");
    assert_eq!(
        d.clipboard(),
        Some(
            b"Notes\n\nRead the article and rest.\n\n\xe2\x80\xa2 one\n\n\xe2\x80\xa2 two"
                .as_slice()
        )
    );
    assert_eq!(d.toast(), Some("Page text copied"));
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn start_address_chip_opens_the_address_dialog() {
    let h = home("start-address-chip");
    let mut d = Driver::new(WebReader::with_home(h.clone()));
    d.frame();
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("4");
    assert_eq!(d.dialog().map(|x| x.0), Some("Address"));
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn bookmarks_remove_the_selected_row_with_delete_or_chip() {
    let h = home("bookmark-remove");
    let data = h.join(".local/share/cpz-web-reader");
    fs::create_dir_all(&data).unwrap();
    fs::write(
        data.join("bookmarks.txt"),
        "https://example.com/a\tExample A\nhttps://example.com/b\tExample B\n",
    )
    .unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()));
    d.frame();
    d.keys("j");
    d.frame();
    assert_eq!(d.title(), "Bookmarks");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    d.keys("delete");
    d.frame();
    assert_eq!(d.toast(), Some("Bookmark removed"));
    assert_eq!(d.title(), "Bookmarks");
    d.keys("4");
    d.frame();
    assert_eq!(d.toast(), Some("Bookmark removed"));
    assert_eq!(d.title(), "Bookmarks");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let saved = fs::read_to_string(data.join("bookmarks.txt")).unwrap();
    assert_eq!(saved, "");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn full_page_mode_keeps_visible_page_content_and_drops_hidden_text() {
    let h = home("full-page");
    let page = h.join("whole.html");
    fs::write(
        &page,
        r#"<!doctype html><html><head><title>Whole Page</title></head>
        <body>
        <header>Site header</header>
        <nav>Menu</nav>
        <main><article><h1>Whole Page</h1><p>Article text.</p></article></main>
        <aside>Sidebar note</aside>
        <footer>Footer note</footer>
        <div style="display:none">Hidden note</div>
        </body></html>"#,
    )
    .unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()));
    d.open(&[page.as_path()]);
    d.frame();
    assert_eq!(d.title(), "Whole Page");
    d.keys("y");
    let text = String::from_utf8(d.clipboard().unwrap().to_vec()).unwrap();
    for want in [
        "Site header",
        "Menu",
        "Article text.",
        "Sidebar note",
        "Footer note",
    ] {
        assert!(text.contains(want), "missing {want}: {text}");
    }
    assert!(!text.contains("Hidden note"), "{text}");
    assert!(d.lint().is_empty(), "{:?}", d.lint());
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn esc_goes_back_even_when_a_link_is_focused() {
    let h = home("esc-focused-back");
    let page = h.join("page.html");
    fs::write(
        &page,
        r#"<!doctype html><html><head><title>Test Page</title></head>
        <body><article><h1>Test Page</h1>
        <p><a href="https://example.com/next">Next</a></p>
        </article></body></html>"#,
    )
    .unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()));
    d.open(&[page.as_path()]);
    d.frame();
    d.keys("tab");
    d.frame();
    assert_eq!(d.title(), "Test Page");
    d.keys("esc");
    d.frame();
    assert_eq!(d.title(), "Web Reader");
    let _ = fs::remove_dir_all(&h);
}

#[test]
fn scroll_stays_stable_after_forms_and_over_headings() {
    let h = home("scroll-stable");
    let page = h.join("long.html");
    let mut body = String::from(
        "<!doctype html><html><head><title>Long Page</title></head><body><article><h1>Long Page</h1><form action=\"https://example.com/search\" method=\"get\" name=\"search\"><input name=\"q\"><input type=\"submit\"></form>",
    );
    for i in 1..=18 {
        body.push_str(&format!(
            "<h2>Heading {i}</h2><p>Paragraph {i} has enough words to fill a line or two on the small panel and test scrolling.</p>"
        ));
    }
    body.push_str("</article></body></html>");
    fs::write(&page, &body).unwrap();
    let mut d = Driver::new(WebReader::with_home(h.clone()));
    d.open(&[page.as_path()]);
    d.frame();
    let top = d.frame().pixels().to_vec();
    // Every down step must be exactly reversible, including near headings.
    let mut moved = 0;
    for step in 0..20 {
        let before = d.frame().pixels().to_vec();
        d.keys("x");
        let down = d.frame().pixels().to_vec();
        if down == before {
            break;
        }
        d.keys("f");
        let up = d.frame().pixels().to_vec();
        assert_eq!(up, before, "scroll is not reversible at step {step}");
        moved += 1;
    }
    assert!(moved > 5, "the test page did not scroll");
    d.keys("x\nx\nx\nx\nx\nx\nx\nx");
    d.frame();
    let scrolled = d.frame().pixels().to_vec();
    d.keys("4");
    d.frame();
    assert_eq!(d.title(), "Forms (1)");
    d.keys("esc");
    d.frame();
    assert_eq!(d.title(), "Long Page");
    assert_eq!(d.frame().pixels(), scrolled.as_slice());
    // Scroll down, then back up past the return point and all the way to the top.
    d.keys("x\nx\nf\nf\nf\nf\nf\nf\nf\nf\nf\nf\nf");
    d.frame();
    assert_eq!(d.frame().pixels(), top.as_slice());
    let _ = fs::remove_dir_all(&h);
}
