# cpz-web-reader

Web Reader for the **M5Stack CardputerZero**, written in Rust on **Gh0st SDK
v1**. It fetches web pages with `curl` using normal browser headers, extracts
the main article with Firefox Readability (`dom_smoothie`, on the device),
renders the text in the OS palette, saves file links to Downloads and lets
you fill and submit simple HTML forms.

![Web Reader reading an article](store/article.png)
![Links](store/links.png)
![Downloads](store/downloads.png)
![Forms](store/form.png)

## What it does

- Enter an address or search words. A URL gets `https://` when the scheme is
  missing and only `http` and `https` open; ordinary words run a DuckDuckGo
  HTML search. Address starts empty on the start screen; past URLs are in
  History.
- Page content defaults to `Full page`: every visible part of the page is
  rendered, including its header, navigation, sidebars and footer, while
  hidden elements, scripts, styles and controls stay out. The `Page content`
  menu row switches to `Reader`, which uses Readability to keep the article
  and drop page chrome; a thin Readability pick falls back to the page
  converter. Headings keep their levels and stay attached to what follows;
  quotes sit on a surface block with an accent bar; code blocks are framed
  in monospace; tables render as framed rows with a bold header. Paragraph,
  list, heading and quote spacing have their own rhythm. Markdown hard line
  breaks and escaped numbered list markers split listing pages such as
  Hacker News into separate rows instead of one paragraph.
- Browser-like requests: desktop User-Agent, `Accept`, `Accept-Language`,
  `Upgrade-Insecure-Requests`, `Sec-Fetch-*`, referer on links and a cookie
  jar in `~/.cache/cpz-web-reader/cookies.txt`. The `Accept Language`
  menu row opens a list of 38 languages for `Accept-Language`, and
  `Ctrl+L` steps through them. `Text size` switches reading text between
  Small, Normal and Large. Both choices are kept.
- Back and Forward history, Start page and Reload, in the menu and on
  Left/Right (`z`/`c`). Back and Forward return to the reading position on
  that page. Opening a page from Start keeps Start in history; the Start
  page command resets to a fresh home screen. Lists and detail screens
  unwind the way they were opened, so Start, Bookmarks, Back returns to
  Start. Clearing history clears the session Back and Forward stack too.
  Esc cancels a page load, and an error screen retries with `r`.
- Links in the article can be clicked, or focused with Tab and opened with
  Enter; Shift+Tab moves the focus backwards. Holding Tab repeats forward
  through the links. The focused link is drawn inverted so the current link
  is clear. Esc goes straight back even while a link is focused. Listing cards keep their links: images open
  in the viewer with the Link button pointing at their wrapping link, and
  titles dropped by Readability are restored as links. Tab starts at the first item on the current
  screen, or after the current scroll when none are visible, and does the
  same when the focused item has scrolled away. Images, videos and audio
  render as inline framed chips in the text: an image, video or music icon
  with the alt/title in smaller text, or `Image`, `Video` or `Audio` when
  there is no label. ICO images render inline as small icons without a frame
  or alt text, and stay clickable. A label too long for one line wraps inside
  a framed block. They are highlighted like links and open by click or Tab and
  Enter. Links lists every link. File links download
  to `~/Downloads`; binary responses to page links are saved there too.
  Downloads lists the folder, newest first, and Enter opens a file in its
  app; a moving progress bar shows loading and saving, with a percentage
  when `Content-Length` is known, and the download label shows bytes saved.
  `Ctrl+c` or Cancel on key 4 stops a running download, `Ctrl+o` opens the
  folder in Files, and Delete (`Fn+Bksp`) or the Delete chip on key 4 removes
  the selected file after a hold-to-confirm dialog. A
  duplicate name is saved with a numbered suffix and the toast explains it.
- Forms lists every HTML form and is on the article's main bar on key 4.
  Text, password and textarea fields open a dialog; checkboxes toggle;
  selects and radio groups open a picker; hidden fields are kept; required
  fields have a `*` and show `Required` in warning colour until filled, and
  an empty required field blocks submit with a toast. The last row submits
  the form (GET in the query, POST as `application/x-www-form-urlencoded`
  through curl's stdin). File uploads and JavaScript submissions are not
  supported.
- Bookmarks (`k` adds or removes the current page, `j` opens the list) and
  browser History (`h`) are kept in `~/.local/share/cpz-web-reader/`. The
  newest 200 pages stay in history, one per URL. Rows show the host and the
  date. Enter opens a row; in
  Bookmarks `k`, Delete (`Fn+Bksp`) or Remove on key 4 removes the selected
  one. In History, Delete (`Fn+Bksp`)
  removes the selected row and Clear on key 4 clears the whole list after
  confirmation. The start screen has Address on key 4, plus chips for
  Bookmarks (`5`), Saved (`6`) and History (`7`), so saved pages open
  before typing an address.
- Open file (`o`) asks Files for a page or text file and loads it into the
  reader; local `.html`, `.htm`, `.xhtml`, `.md` and text files open without
  a network fetch.
- Save page (`s`) asks Files where to save the current document, defaulting
  to the page title with `.md`, and writes its readable Markdown. Open it
  again with `o`, `gh0st open`, or the desktop entry.
- Copy page text (`y`) puts the readable page as plain text on the shared
  clipboard, without Markdown markers or link URLs.
- Find in page (`Ctrl+f`) marks the current match strongly and other
  matches softly, scrolls only when needed and keeps the match comfortably
  inside the screen; `n` and `p` step through matches and `Ctrl+Shift+f`
  clears it.
- DuckDuckGo HTML result links that go through its `uddg` redirect wrapper
  are opened at the target site directly, since that wrapper is only a
  tiny JavaScript page. Google News article links answer with a script-only
  shell; the app
  resolves them through Google News's own decoding endpoint and opens the
  publisher's page. Opening Google, Bing, Brave Search, Startpage, Ecosia,
  Mojeek, Yandex or Yahoo, or submitting their search form, first asks
  whether to search DuckDuckGo HTML instead. On yes the query is forwarded
  to `https://html.duckduckgo.com/html/?q=...`; on no the original URL
  opens. Google Search still needs JavaScript, so it shows the existing
  explanation when declined. Cloudflare's browser check also needs
  JavaScript, and the app says that instead of a bare 403.
- Images decode PNG, JPEG, WebP and ICO, including WebP and ICO alpha; an
  animated WebP shows its first frame. ICO files may hold PNG or BMP
  entries. WebP images up to 16 million pixels are accepted.
  Images in the rendered text load even when the page uses lazy `data-src`
  attributes or puts small images outside the usual image list. ICO images
  in the page content are fetched in the background, up to 32 at once, and
  drawn inline in place when decoded; until then a small fallback icon is
  shown. The viewer
  shows the format, original dimensions and `alpha` when the image is
  transparent. While loading it shows the size or percentage, and Esc
  cancels the load while staying in the viewer. When an image can't be
  shown, the viewer explains why and asks whether to save the file to
  Downloads.
- Fetched pages and decoded images are kept in a fixed 32 MiB disk cache at
  `~/.cache/cpz-web-reader/cache`. Least recently used entries are evicted
  first. Pages always try the web first while the network works; a cached
  page opens only when the network request fails offline, with a toast and
  the `OFFLINE` marker. HTTP errors never show stale cache. Reload fetches
  fresh and refreshes the entry. `Clear cache` (`Ctrl+Shift+c`) shows the
  size and asks first.
- Lists show counts in the top bar (`Links (12)`, `Images (5)`) and keep the
  selected row when returning to the list.

## Keys

| Key | Does |
|---|---|
| Enter | Open Address or search on start/error; open the focused article link, or a link, form, field or file |
| Left, Right (z, c) | Back and Forward through pages |
| Up, Down | Scroll the article; move in lists |
| Fn+L, Fn+M | A screen up or down |
| Fn+K, Fn+N | Top or bottom of the article |
| Tab, Shift+Tab, Enter | Focus the next or previous article link or media object, then open it |
| Ctrl+F, n, p, Ctrl+Shift+F | Find in page, next match, previous match, clear find |
| Ctrl+O, Ctrl+Shift+C | Open Downloads folder in Files; clear cache |
| Esc | Cancel a load, go back to the previous page or article, or the start screen |
| r | Reload, Retry after an error, or reload Downloads |
| Delete (Fn+Bksp) | Remove the selected bookmark or history entry, or delete a download |
| 4 | Forms on an article; Remove in Bookmarks; Clear in History; Cancel or Delete in Downloads |
| 5, 6, 7 | Links or Page, Saved or Reload, Address |
| y | Copy page text to the clipboard |
| Ctrl+L | Step through the Accept Language list |
| 8 | Menu: Open address, Open file, Save page, Copy URL, Copy page text, Accept Language, Page content, Text size, Open clipboard URL, Back, Forward, Reload, Start page, Bookmark, Bookmarks, History, Clear history, Remove from history, Downloads, Delete download, Open Downloads folder, Cancel download, Clear cache, Links, Images, Videos, Forms, Find in page, Next link |

## Build

Rust 1.98 or newer, as SDK v1 asks:

```sh
rustup target add aarch64-unknown-linux-musl
cargo build --release --target aarch64-unknown-linux-musl
./build-deb.sh
sudo apt install ./cpz-web-reader_0.2.1_arm64.deb
```

The package installs the app, its desktop entry, the icon and the licences
in `/usr/share/doc/cpz-web-reader/`. It depends on `curl` and asks for the
`network` permission in its desktop entry.

The mockups double as a design-lint test:

```sh
cargo run --example mockups   # writes mockups/cpz-web-reader/*.png
```

## Builds and releases

`.github/workflows/ci.yml` runs on every push to `main`, every pull request
and on demand. It formats, lints, tests, builds the static arm64 binary,
packages the `.deb` and uploads it as the `cpz-web-reader-arm64-deb`
artifact.

`.github/workflows/release.yml` runs on a `v*` tag or by manual dispatch. It
checks the version in `Cargo.toml`, `DEBIAN/control` and `app-builder.json`,
runs the tests, builds and packages the `.deb`, writes `SHA256SUMS` and
creates the GitHub Release with both assets.

Cut a release from clean `main` with:

```sh
python3 scripts/release.py 0.1.1 --push
```

A `-suffix` tag such as `v0.1.0-dev.1` is a prerelease.

## Publishing to the store

The store listing uses `app-builder.json` and the `.deb` from the release
workflow:

```sh
czdev publish --deb cpz-web-reader_0.2.1_arm64.deb
```

The first release of a new app is reviewed manually with a short video of
the app launching, operating and exiting on a real CardputerZero.

## Licences

The app is MIT. The Gh0st SDK fonts, icons and code are covered by
`gh0st-app-NOTICES.txt`. Readability extraction uses `dom_smoothie` (MIT),
see `dom_smoothie-LICENSE.txt`.
