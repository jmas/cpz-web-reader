//! Web Reader's screens into mockups/cpz-web-reader. Run from the workspace
//! root:
//!
//!     cargo run -p cpz-web-reader --example mockups

use cpz_web_reader::app::WebReader;
use gh0st_app::testing::Driver;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

#[cfg_attr(test, allow(dead_code))]
fn main() {
    let out = PathBuf::from("mockups/cpz-web-reader");
    fs::create_dir_all(&out).unwrap();
    each_scene(|name, d| {
        d.save(&out.join(format!("{name}.png"))).unwrap();
    });
    println!("wrote {}", out.display());
}

#[test]
fn every_scene_keeps_the_design_rules() {
    let mut found = Vec::new();
    each_scene(|name, d| {
        for p in gh0st_app::gfx::theme::PALETTES {
            d.palette(p.name);
            found.extend(
                d.lint()
                    .into_iter()
                    .map(|f| format!("{name} {}: {f}", p.name)),
            );
        }
    });
    assert!(found.is_empty(), "{found:#?}");
}

fn each_scene(mut each: impl FnMut(&str, &mut Driver)) {
    let scenes: &[(&str, &str, u64)] = &[
        ("01-start", "", 100),
        ("02-article", "", 100),
        ("03-article-scrolled", "x\nx\nx\nx\nx\nx", 100),
        ("04-links", "l", 100),
        ("05-downloads", "6", 100),
        ("06-menu", "8", 100),
        ("07-forms", "m", 100),
        ("08-form", "m\nenter", 100),
        ("09-bookmarks", "j", 100),
        ("10-history", "h", 100),
        ("11-videos", "t", 100),
        ("12-find", "ctrl+f\ntype notes\nenter", 100),
    ];
    for &(name, keys, wait_ms) in scenes {
        let h = setup(name);
        let mut d = Driver::new(WebReader::with_home(h.clone()));
        if name != "01-start" {
            let data = h.join(".local/share/cpz-web-reader");
            fs::create_dir_all(&data).unwrap();
            fs::write(
        data.join("bookmarks.txt"),
        "https://en.wikipedia.org/wiki/Rust_(programming_language)\tRust (programming language)\nhttps://example.com/field-notes\tField Notes\n",
    )
    .unwrap();
            fs::write(
        data.join("history.txt"),
        "https://en.wikipedia.org/wiki/Rust_(programming_language)\tRust (programming language)\nhttps://example.com/more.html\tMore notes\nhttps://example.com/field-notes\tField Notes\n",
    )
    .unwrap();
            let page = h.join("page.html");
            d.open(&[page.as_path()]);
            d.frame();
        }
        if !keys.is_empty() {
            for k in keys.split('\n').filter(|k| !k.is_empty()) {
                d.keys(k);
            }
        }
        d.wait(wait_ms);
        d.frame();
        each(name, &mut d);
        let _ = fs::remove_dir_all(&h);
    }
}

fn setup(name: &str) -> PathBuf {
    let h = std::env::temp_dir().join(format!(
        "cpz-web-reader-mockups-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&h);
    let dl = h.join("Downloads");
    fs::create_dir_all(&dl).unwrap();
    let now = SystemTime::now();
    for (i, (file, bytes)) in [
        ("field-notes.pdf", 1_240_000u64),
        ("map-offline.zip", 8_400_000),
        ("photo.jpg", 2_100_000),
        ("guide.md", 14_000),
    ]
    .iter()
    .enumerate()
    {
        let p = dl.join(file);
        let f = fs::File::create(&p).unwrap();
        f.set_len(*bytes).unwrap();
        let _ = f.set_modified(now - Duration::from_secs((i as u64 + 1) * 3600));
    }
    let data = h.join(".local/share/cpz-web-reader");
    fs::create_dir_all(&data).unwrap();
    fs::write(
        data.join("bookmarks.txt"),
        "https://en.wikipedia.org/wiki/Rust_(programming_language)\tRust (programming language)\nhttps://example.com/field-notes\tField Notes\n",
    )
    .unwrap();
    fs::write(
        data.join("history.txt"),
        "https://en.wikipedia.org/wiki/Rust_(programming_language)\tRust (programming language)\nhttps://example.com/more.html\tMore notes\nhttps://example.com/field-notes\tField Notes\n",
    )
    .unwrap();
    let page = h.join("page.html");
    fs::write(
        &page,
        r#"<!doctype html><html><head><title>Field Notes</title></head>
        <body><nav>Home About</nav><article>
        <h1>Field Notes</h1>
        <p>A quiet reader for the CardputerZero. It fetches a page with curl, keeps the article, and turns the rest into clean text.</p>
        <h2>Links</h2>
        <p>Links to pages stay inside the reader. Links to files, like <a href="https://example.com/field-notes.pdf">this field guide</a>, are saved to Downloads.</p>
        <ul><li>Headings and paragraphs</li><li>Lists and quotes</li><li>Code and links</li></ul>
        <blockquote>Small screen, short lines, less noise.</blockquote>
        <pre><code>get the page
keep the text
drop the rest</code></pre>
        <p>Open <a href="https://example.com/more.html">the next page</a> or use Address from key 7.</p>
        <video src="https://example.com/field-demo.mp4" title="Field demo"></video>
        <form action="https://example.com/search" method="get" name="site-search">
          <label for="q">Search</label><input id="q" name="q" placeholder="Search the notes">
          <label><input type="checkbox" name="exact" value="1"> Exact match</label>
          <input type="submit" value="Search">
        </form>
        </article><footer>Copyright</footer></body></html>"#,
    )
    .unwrap();
    h
}
