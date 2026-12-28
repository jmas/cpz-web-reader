//! Web Reader's one page: address, article, links and downloads.

use crate::cache::DiskCache;
use crate::forms::{Form, Kind as FieldKind, Method, encode as encode_form, extract_forms};
use crate::google_news;
use crate::html::{html_to_markdown, readable_or_fallback, visible_page_markdown};
use crate::images::{ImageInfo, ImageRef, decode_image, extract_images, image_info};
use crate::layout::{self, Layout, LinkTarget};
use crate::markdown::{Doc, MediaKind, parse_markdown};
use crate::url::{disposition_filename, download_name, host, is_file_link, normalize_input};
use crate::videos::{VideoRef, extract_audios, extract_videos};
use gh0st_app::codes;
use gh0st_app::gfx::theme::Theme;
use gh0st_app::gfx::{Image, Rect};
use gh0st_app::prelude::*;
use gh0st_app::{KeyState, Pick, PickSpec, RawKey};
use std::cell::{Cell, RefCell};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const APP_ICON: &str = "globe";
const KEY_ADDRESS: &str = "cpz-web-reader.address";
const KEY_LANGUAGE: &str = "cpz-web-reader.language";
const KEY_CONTENT: &str = "cpz-web-reader.content";
const KEY_TEXT_SIZE: &str = "cpz-web-reader.text_size";
const TEXT_SIZE_NAMES: [&str; 3] = ["Small", "Normal", "Large"];
const TEXT_SIZE_CODES: [&str; 3] = ["small", "normal", "large"];
const DEFAULT_TEXT_SIZE_INDEX: usize = 1;
const CONTENT_NAMES: [&str; 2] = ["Reader", "Full page"];
const CONTENT_CODES: [&str; 2] = ["reader", "full"];
const DEFAULT_CONTENT_INDEX: usize = 1;
const DEFAULT_LANGUAGE_INDEX: usize = 1;
const LANGUAGES: [(&str, &str); 38] = [
    ("Ukrainian", "uk-UA,uk;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("English", "en-US,en;q=0.9,uk;q=0.8"),
    ("German", "de-DE,de;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("French", "fr-FR,fr;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Spanish", "es-ES,es;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Italian", "it-IT,it;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Portuguese (Brazil)", "pt-BR,pt;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Polish", "pl-PL,pl;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Dutch", "nl-NL,nl;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Czech", "cs-CZ,cs;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Slovak", "sk-SK,sk;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Romanian", "ro-RO,ro;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Bulgarian", "bg-BG,bg;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Serbian", "sr-RS,sr;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Croatian", "hr-HR,hr;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Hungarian", "hu-HU,hu;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Greek", "el-GR,el;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Turkish", "tr-TR,tr;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Russian", "ru-RU,ru;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Arabic", "ar-SA,ar;q=0.9,en;q=0.8"),
    ("Hebrew", "he-IL,he;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Persian", "fa-IR,fa;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Hindi", "hi-IN,hi;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Indonesian", "id-ID,id;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Vietnamese", "vi-VN,vi;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Thai", "th-TH,th;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Japanese", "ja-JP,ja;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Korean", "ko-KR,ko;q=0.9,en-US;q=0.8,en;q=0.7"),
    (
        "Chinese (Simplified)",
        "zh-CN,zh;q=0.9,en-US;q=0.8,en;q=0.7",
    ),
    (
        "Chinese (Traditional)",
        "zh-TW,zh;q=0.9,en-US;q=0.8,en;q=0.7",
    ),
    ("Swedish", "sv-SE,sv;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Norwegian", "nb-NO,nb;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Danish", "da-DK,da;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Finnish", "fi-FI,fi;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Lithuanian", "lt-LT,lt;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Latvian", "lv-LV,lv;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Estonian", "et-EE,et;q=0.9,en-US;q=0.8,en;q=0.7"),
    ("Swahili", "sw-KE,sw;q=0.9,en;q=0.8"),
];
const ASK_ADDRESS: u32 = 1;
const ASK_FIELD: u32 = 2;
const ASK_CLEAR_HISTORY: u32 = 3;
const ASK_DELETE_DOWNLOAD: u32 = 4;
const ASK_FIND: u32 = 5;
const ASK_CLEAR_CACHE: u32 = 6;
const ASK_SEARCH: u32 = 7;
const ASK_SAVE_IMAGE: u32 = 8;

const CMD_ADDRESS: u32 = 10;
const CMD_DOWNLOADS: u32 = 11;
const CMD_LINKS: u32 = 12;
const CMD_ARTICLE: u32 = 13;
const CMD_RELOAD: u32 = 14;
const CMD_BACK: u32 = 15;
const CMD_FORWARD: u32 = 16;
const CMD_HOME: u32 = 17;
const CMD_FORMS: u32 = 18;
const CMD_BOOKMARK: u32 = 26;
const CMD_BOOKMARKS: u32 = 27;
const CMD_HISTORY: u32 = 28;
const CMD_OPEN_FILE: u32 = 29;
const CMD_OPTION: u32 = 30;
const CMD_SAVE_PAGE: u32 = 31;
const CMD_COPY_URL: u32 = 32;
const CMD_OPEN_CLIPBOARD: u32 = 33;
const CMD_IMAGES: u32 = 34;
const CMD_IMAGE_PREV: u32 = 35;
const CMD_IMAGE_NEXT: u32 = 36;
const CMD_IMAGE_LINK: u32 = 37;
const CMD_ZOOM_IN: u32 = 38;
const CMD_ZOOM_OUT: u32 = 39;
const CMD_ZOOM_FIT: u32 = 40;
const CMD_VIDEOS: u32 = 41;
const CMD_CLEAR_HISTORY: u32 = 42;
const CMD_DELETE_DOWNLOAD: u32 = 43;
const CMD_FIND: u32 = 44;
const CMD_FIND_NEXT: u32 = 45;
const CMD_FIND_PREV: u32 = 46;
const CMD_CLEAR_FIND: u32 = 47;
const CMD_REMOVE_HISTORY: u32 = 48;
const CMD_CLEAR_CACHE: u32 = 49;
const CMD_OPEN_FOLDER: u32 = 50;
const CMD_CANCEL_DOWNLOAD: u32 = 51;
const CMD_NEXT_LINK: u32 = 52;
const CMD_OPEN_FOCUSED_LINK: u32 = 53;
const CMD_COPY_TEXT: u32 = 54;
const CMD_LANGUAGE: u32 = 55;
const CMD_CONTENT: u32 = 56;
const CMD_PREV_LINK: u32 = 57;
const CMD_TEXT_SIZE: u32 = 58;

/// Zoom steps relative to the fitted size.
const ZOOMS: [f32; 8] = [1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0];
const PAN_STEP: i32 = 32;
const CMD_SCROLL_UP: u32 = 20;
const CMD_SCROLL_DOWN: u32 = 21;
const CMD_PAGE_UP: u32 = 22;
const CMD_PAGE_DOWN: u32 = 23;
const CMD_TOP: u32 = 24;
const CMD_BOTTOM: u32 = 25;

/// A page bigger than this is not read as text.
pub const MAX_PAGE_BYTES: usize = 3 * 1024 * 1024;
const MAX_PAGE_SIZE: &str = "3145728";
/// A single download stops past this.
const MAX_DOWNLOAD: &str = "268435456";
const CURL_MAX_TIME: &str = "25";
const CURL_DOWNLOAD_TIME: &str = "300";
const UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const SCROLL_LINES: i32 = 1;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug)]
enum View {
    Start,
    Loading,
    Article,
    Links,
    Forms,
    Form(usize),
    Bookmarks,
    History,
    Images,
    Image,
    Videos,
    Downloads,
    Error(String),
}

enum Place {
    Start,
    Article(Box<Article>),
}

struct Article {
    url: Option<String>,
    title: String,
    host: String,
    markdown: String,
    doc: Doc,
    forms: Vec<Form>,
    images: Vec<ImageRef>,
    videos: Vec<VideoRef>,
    audios: Vec<VideoRef>,
    inline_images: Vec<Option<Image>>,
    cached: bool,
    scroll: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PickAction {
    Open,
    Save,
    SaveImage,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct LinkEntry {
    url: String,
    title: String,
    at: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NavMode {
    Page,
    GoogleNewsResolve,
}

struct NavJob {
    id: Job,
    url: String,
    temp: PathBuf,
    lines: Vec<String>,
    push_old: bool,
    reload: bool,
    cacheable: bool,
    mode: NavMode,
}

struct PendingSearch {
    original_url: String,
    ddg_url: String,
    push_old: bool,
    reload: bool,
    post: Option<String>,
}

struct LinkHold {
    timer: Timer,
    wait: u8,
}

struct PageMeta {
    final_url: String,
    ctype: String,
    push_old: bool,
    reload: bool,
    cache_key: Option<String>,
    cached: bool,
}

#[derive(Default)]
struct ResponseHeaders {
    ctype: String,
    filename: Option<String>,
    attachment: bool,
}

struct DownloadJob {
    id: Job,
    url: String,
    name: String,
    temp: PathBuf,
    lines: Vec<String>,
    open_after: bool,
}

struct ImageJob {
    id: Job,
    url: String,
    title: String,
    temp: PathBuf,
}

struct IconJob {
    id: Job,
    url: String,
    temp: PathBuf,
}

#[derive(Clone, Debug)]
struct DownloadItem {
    name: String,
    path: PathBuf,
    size: String,
    icon: &'static str,
    modified: u64,
}

pub struct WebReader {
    home: PathBuf,
    cache: DiskCache,
    curl: String,
    view: View,
    article: Option<Article>,
    history: Vec<Place>,
    forward: Vec<Place>,
    view_stack: Vec<View>,
    address: String,
    language: usize,
    content_mode: usize,
    text_size: usize,
    scroll: Cell<usize>,
    visible_h: Cell<i32>,
    layout: RefCell<Option<(i32, Layout)>>,
    link_rects: RefCell<Vec<(Rect, LinkTarget)>>,
    article_focus_link: Option<LinkTarget>,
    link_hold: Option<LinkHold>,
    pending_search: Option<PendingSearch>,
    pending_image_save: Option<String>,
    find_query: String,
    find_matches: Vec<usize>,
    find_pos: usize,
    find_label: String,
    theme: Theme,
    width: i32,
    nav_job: Option<NavJob>,
    orphan_jobs: Vec<(Job, Option<PathBuf>)>,
    dl_job: Option<DownloadJob>,
    dl_size: u64,
    dl_total: u64,
    progress_timer: Option<Timer>,
    phase: u8,
    nav_size: u64,
    nav_total: u64,
    img_size: u64,
    img_total: u64,
    downloads: Vec<DownloadItem>,
    dl_list: List,
    link_list: List,
    forms_list: List,
    field_list: List,
    editing: Option<(usize, usize)>,
    choosing: Option<(usize, usize)>,
    bookmarks: Vec<LinkEntry>,
    history_log: Vec<LinkEntry>,
    bookmarks_list: List,
    history_list: List,
    picking: Option<(Pick, PickAction)>,
    images_list: List,
    videos_list: List,
    image: Option<Image>,
    image_title: String,
    image_index: usize,
    image_source: Option<PathBuf>,
    image_link: Option<String>,
    image_unlisted: bool,
    image_error: Option<String>,
    image_meta: String,
    image_job: Option<ImageJob>,
    icon_jobs: Vec<IconJob>,
    image_zoom: usize,
    image_pan: (i32, i32),
    image_drag: Option<(i32, i32)>,
    zoom_text: String,
    links_heading: String,
    forms_heading: String,
    images_heading: String,
    videos_heading: String,
}

impl WebReader {
    pub fn new() -> WebReader {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"));
        WebReader::with_home(home)
    }

    pub fn with_home(home: PathBuf) -> WebReader {
        let cache = DiskCache::new(&home);
        WebReader {
            home,
            cache,
            curl: "curl".to_string(),
            view: View::Start,
            article: None,
            history: Vec::new(),
            forward: Vec::new(),
            view_stack: Vec::new(),
            address: String::new(),
            language: DEFAULT_LANGUAGE_INDEX,
            content_mode: DEFAULT_CONTENT_INDEX,
            text_size: DEFAULT_TEXT_SIZE_INDEX,
            scroll: Cell::new(0),
            visible_h: Cell::new(120),
            layout: RefCell::new(None),
            link_rects: RefCell::new(Vec::new()),
            article_focus_link: None,
            link_hold: None,
            pending_search: None,
            pending_image_save: None,
            find_query: String::new(),
            find_matches: Vec::new(),
            find_pos: 0,
            find_label: String::new(),
            theme: Theme::default(),
            width: content_width(&Theme::default()),
            nav_job: None,
            orphan_jobs: Vec::new(),
            dl_job: None,
            dl_size: 0,
            dl_total: 0,
            progress_timer: None,
            phase: 0,
            nav_size: 0,
            nav_total: 0,
            img_size: 0,
            img_total: 0,
            downloads: Vec::new(),
            dl_list: List::stopping(),
            link_list: List::stopping(),
            forms_list: List::stopping(),
            field_list: List::stopping(),
            editing: None,
            choosing: None,
            bookmarks: Vec::new(),
            history_log: Vec::new(),
            bookmarks_list: List::stopping(),
            history_list: List::stopping(),
            picking: None,
            images_list: List::stopping(),
            videos_list: List::stopping(),
            image: None,
            image_title: String::new(),
            image_index: 0,
            image_source: None,
            image_link: None,
            image_unlisted: false,
            image_error: None,
            image_meta: String::new(),
            image_job: None,
            icon_jobs: Vec::new(),
            image_zoom: 0,
            image_pan: (0, 0),
            image_drag: None,
            zoom_text: String::new(),
            links_heading: "Links".into(),
            forms_heading: "Forms".into(),
            images_heading: "Images".into(),
            videos_heading: "Videos".into(),
        }
    }

    /// A curl program to run instead of the system one, for tests and mockups.
    pub fn with_curl(mut self, curl: impl Into<String>) -> WebReader {
        self.curl = curl.into();
        self
    }

    fn downloads_dir(&self) -> PathBuf {
        self.home.join("Downloads")
    }

    fn work_dir(&self) -> PathBuf {
        self.home.join(".cache/cpz-web-reader")
    }

    fn data_dir(&self) -> PathBuf {
        self.home.join(".local/share/cpz-web-reader")
    }

    fn load_entries(&self, file: &str) -> Vec<LinkEntry> {
        let path = self.data_dir().join(file);
        let Ok(text) = fs::read_to_string(path) else {
            return Vec::new();
        };
        text.lines()
            .filter_map(|line| {
                let mut parts = line.splitn(3, '\t');
                let url = parts.next()?.trim();
                let title = parts.next()?;
                let at = parts.next().and_then(|t| t.trim().parse::<u64>().ok());
                if !(url.starts_with("http://") || url.starts_with("https://")) {
                    return None;
                }
                let title = clean_title_text(title)
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| host(url));
                Some(LinkEntry {
                    url: url.to_string(),
                    title,
                    at,
                })
            })
            .take(500)
            .collect()
    }

    fn save_entries(&self, file: &str, entries: &[LinkEntry]) {
        let dir = self.data_dir();
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        let mut out = String::new();
        for e in entries {
            let title = clean_title_text(&e.title).unwrap_or_else(|| e.url.clone());
            out.push_str(&e.url);
            out.push('\t');
            out.push_str(&title);
            if let Some(at) = e.at {
                out.push('\t');
                out.push_str(&at.to_string());
            }
            out.push('\n');
        }
        let _ = fs::write(dir.join(file), out);
    }

    fn record_history(&mut self, title: &str, url: &str) {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return;
        }
        let title = clean_title_text(title)
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| host(url));
        self.history_log.retain(|e| e.url != url);
        self.history_log.insert(
            0,
            LinkEntry {
                url: url.to_string(),
                title,
                at: Some(now_secs()),
            },
        );
        self.history_log.truncate(200);
        self.save_entries("history.txt", &self.history_log);
    }

    fn current_bookmarked(&self) -> bool {
        self.article
            .as_ref()
            .and_then(|a| a.url.as_deref())
            .is_some_and(|u| self.bookmarks.iter().any(|b| b.url == u))
    }

    fn toggle_current_bookmark(&mut self, cx: &mut Cx) {
        let Some((url, title)) = self
            .article
            .as_ref()
            .and_then(|a| a.url.as_ref().map(|u| (u.clone(), a.title.clone())))
        else {
            return;
        };
        if let Some(pos) = self.bookmarks.iter().position(|b| b.url == url) {
            self.bookmarks.remove(pos);
            cx.toast("Bookmark removed");
        } else {
            let title = clean_title_text(&title)
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| host(&url));
            self.bookmarks.insert(
                0,
                LinkEntry {
                    url,
                    title,
                    at: Some(now_secs()),
                },
            );
            self.bookmarks.truncate(100);
            cx.toast("Bookmark added");
        }
        self.save_entries("bookmarks.txt", &self.bookmarks);
        self.bookmarks_list.set_len(self.bookmarks.len());
    }

    fn remove_selected_bookmark(&mut self, cx: &mut Cx) {
        self.bookmarks_list.set_len(self.bookmarks.len());
        let i = self.bookmarks_list.selected();
        if i < self.bookmarks.len() {
            self.bookmarks.remove(i);
            self.save_entries("bookmarks.txt", &self.bookmarks);
            self.bookmarks_list.set_len(self.bookmarks.len());
            cx.toast("Bookmark removed");
        }
    }

    fn show_bookmarks(&mut self) {
        self.bookmarks_list.set_len(self.bookmarks.len());
        if self.bookmarks.is_empty() {
            self.bookmarks_list.select(0);
        }
        self.enter_view(View::Bookmarks);
    }

    fn show_history(&mut self) {
        self.history_list.set_len(self.history_log.len());
        if self.history_log.is_empty() {
            self.history_list.select(0);
        }
        self.enter_view(View::History);
    }

    fn ask_clear_history(&mut self, cx: &mut Cx) {
        if self.history_log.is_empty() {
            return;
        }
        cx.ask(
            ASK_CLEAR_HISTORY,
            Dialog::confirm("Clear history?", "The page list goes. Bookmarks stay.")
                .yes("clear")
                .danger(),
        );
    }

    fn ask_delete_download(&mut self, cx: &mut Cx) {
        let i = self.dl_list.selected();
        let Some(item) = self.downloads.get(i).cloned() else {
            return;
        };
        cx.ask(
            ASK_DELETE_DOWNLOAD,
            Dialog::confirm(
                "Delete download?",
                &format!("{}. This can't be undone.", item.name),
            )
            .yes("delete")
            .danger()
            .hold(),
        );
    }

    fn delete_selected_download(&mut self, cx: &mut Cx) {
        let i = self.dl_list.selected();
        let Some(item) = self.downloads.get(i).cloned() else {
            return;
        };
        match fs::remove_file(&item.path) {
            Ok(()) => {
                self.reload_downloads();
                cx.toast(&format!("Deleted {}", item.name));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.reload_downloads();
                cx.toast("That file is gone.");
            }
            Err(e) => {
                cx.toast_tone(
                    Tone::Critical,
                    &format!("Couldn't delete {}: {e}", item.name),
                );
            }
        }
    }

    fn open_entry(&mut self, entry: LinkEntry, cx: &mut Cx) {
        if !(entry.url.starts_with("http://") || entry.url.starts_with("https://")) {
            cx.toast_tone(Tone::Critical, "Only web links open here.");
            return;
        }
        self.begin_navigate(entry.url, true, false, cx);
    }

    fn temp_path(&self, tag: &str) -> PathBuf {
        let n = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        self.work_dir()
            .join(format!("{tag}-{}-{n}.part", std::process::id()))
    }

    fn save_address(&self, cx: &mut Cx) {
        cx.settings().set_str(KEY_ADDRESS, &self.address);
    }

    fn ensure_layout(&self) {
        let stale = self
            .layout
            .borrow()
            .as_ref()
            .is_none_or(|(w, _)| *w != self.width);
        if !stale {
            return;
        }
        let mut cache = self.layout.borrow_mut();
        if let Some(a) = &self.article {
            let theme = self.reading_theme();
            *cache = Some((self.width, layout::layout(&a.doc, &theme, self.width)));
        } else {
            *cache = None;
        }
    }

    fn max_first(&self) -> usize {
        self.ensure_layout();
        let cache = self.layout.borrow();
        if let Some((_, lay)) = &*cache {
            layout::clamp_first(&lay.lines, self.visible_h.get(), usize::MAX)
        } else {
            0
        }
    }

    fn scroll_by(&mut self, delta: isize) {
        let cur = self.scroll.get();
        let next = if delta < 0 {
            cur.saturating_sub(delta.unsigned_abs())
        } else {
            cur.saturating_add(delta as usize)
        };
        self.scroll_to(next);
    }

    fn page_lines(&self) -> usize {
        (self.visible_h.get() / self.reading_theme().m.text_h.max(1)).max(1) as usize
    }

    fn reload_downloads(&mut self) {
        let dir = self.downloads_dir();
        let mut items = Vec::new();
        if let Ok(rd) = fs::read_dir(&dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                let path = e.path();
                let Ok(meta) = e.metadata() else { continue };
                if !meta.is_file() {
                    continue;
                }
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                items.push(DownloadItem {
                    icon: icon_for(&name),
                    size: format_size(meta.len()),
                    name,
                    path,
                    modified,
                });
            }
        }
        items.sort_by(|a, b| {
            b.modified
                .cmp(&a.modified)
                .then_with(|| a.name.cmp(&b.name))
        });
        self.downloads = items;
        self.dl_list.set_len(self.downloads.len());
    }

    fn back_chip(&self) -> Chip {
        if self.article.is_some() {
            Chip::new("file-text", "Page").runs(CMD_ARTICLE)
        } else {
            Chip::new("house", "Start").runs(CMD_HOME)
        }
    }

    fn article_links(&self) -> usize {
        self.article.as_ref().map_or(0, |a| a.doc.links.len())
    }

    fn article_forms(&self) -> usize {
        self.article.as_ref().map_or(0, |a| a.forms.len())
    }

    fn article_images(&self) -> usize {
        self.article.as_ref().map_or(0, |a| a.images.len())
    }

    fn article_videos(&self) -> usize {
        self.article.as_ref().map_or(0, |a| a.videos.len())
    }

    fn show_videos(&mut self) {
        let n = self.article_videos();
        if n == 0 {
            return;
        }
        self.videos_list.set_len(n);
        self.videos_heading = format!("Videos ({n})");
        self.enter_view(View::Videos);
    }

    fn open_video(&mut self, idx: usize, cx: &mut Cx) {
        let Some(v) = self
            .article
            .as_ref()
            .and_then(|a| a.videos.get(idx))
            .cloned()
        else {
            return;
        };
        if v.direct() {
            self.start_download_mode(v.url, true, cx);
        } else {
            cx.toast_tone(Tone::Warning, "This video player needs JavaScript.");
        }
    }

    fn show_images(&mut self) {
        let n = self.article_images();
        if n == 0 {
            return;
        }
        self.images_list.set_len(n);
        self.images_heading = format!("Images ({n})");
        self.enter_view(View::Images);
    }

    fn show_links(&mut self) {
        let n = self.article_links();
        if n == 0 {
            return;
        }
        self.link_list.set_len(n);
        self.links_heading = format!("Links ({n})");
        self.enter_view(View::Links);
    }

    fn focus_link(&mut self, dir: isize) {
        self.ensure_layout();
        let (target, line) = {
            let cache = self.layout.borrow();
            let Some((_, lay)) = &*cache else {
                return;
            };
            let visible = self.visible_h.get().max(1);
            let first = layout::clamp_first(&lay.lines, visible, self.scroll.get());
            let end = first + layout::rows_on_screen(&lay.lines, first, visible);
            let targets = layout::interactive_targets(&lay.lines);
            if targets.is_empty() {
                return;
            }
            let current = self
                .article_focus_link
                .filter(|t| layout::target_on_screen(&lay.lines, first, end, *t));
            let idx = match current {
                Some(cur) => targets
                    .iter()
                    .position(|(_, t)| *t == cur)
                    .map(|i| {
                        let n = targets.len() as isize;
                        (i as isize + dir).rem_euclid(n) as usize
                    })
                    .unwrap_or(0),
                None if dir >= 0 => targets
                    .iter()
                    .position(|(l, _)| *l >= first && *l < end)
                    .or_else(|| targets.iter().position(|(l, _)| *l >= first))
                    .unwrap_or(0),
                None => targets
                    .iter()
                    .rposition(|(l, _)| *l >= first && *l < end)
                    .or_else(|| targets.iter().rposition(|(l, _)| *l <= first))
                    .unwrap_or(targets.len() - 1),
            };
            (targets[idx].1, targets[idx].0)
        };
        self.article_focus_link = Some(target);
        self.reveal_line(line);
    }

    fn start_tab_hold(&mut self, cx: &mut Cx) {
        self.focus_link(1);
        if self.link_hold.is_none() {
            let timer = cx.every(50);
            self.link_hold = Some(LinkHold { timer, wait: 9 });
        }
        cx.redraw();
    }

    fn stop_link_hold(&mut self, cx: &mut Cx) {
        if let Some(hold) = self.link_hold.take() {
            cx.cancel(hold.timer);
        }
    }

    fn preload_ico_images(&mut self, cx: &mut Cx) {
        let Some(article) = self.article.as_ref() else {
            return;
        };
        let referer = article.url.clone();
        let urls: Vec<String> = article
            .doc
            .media
            .iter()
            .filter(|m| m.kind == MediaKind::Image && is_ico_url(&m.url))
            .map(|m| m.url.clone())
            .collect();
        if urls.is_empty() {
            return;
        }
        let _ = fs::create_dir_all(self.work_dir());
        for url in urls {
            let have = self.article.as_ref().is_some_and(|a| {
                a.doc.media.iter().enumerate().any(|(i, m)| {
                    m.kind == MediaKind::Image
                        && m.url == url
                        && a.inline_images.get(i).is_some_and(|x| x.is_some())
                })
            });
            if have || self.icon_jobs.iter().any(|j| j.url == url) {
                continue;
            }
            if let Some(bytes) = self.cache.get_image(&url) {
                let mut changed = false;
                if let Some(a) = self.article.as_mut() {
                    let indices: Vec<usize> = a
                        .doc
                        .media
                        .iter()
                        .enumerate()
                        .filter(|(_, m)| m.kind == MediaKind::Image && m.url == url)
                        .map(|(i, _)| i)
                        .collect();
                    for i in indices {
                        if let Ok(img) = decode_image(&bytes, 16, 16) {
                            a.inline_images[i] = Some(img);
                            changed = true;
                        }
                    }
                }
                if changed {
                    self.layout.replace(None);
                    continue;
                }
            }
            if self.icon_jobs.len() >= 32 {
                continue;
            }
            let temp = self.temp_path("ico");
            let temp_s = temp.to_string_lossy().into_owned();
            let mut args = self.request_args(
                referer.as_deref(),
                false,
                Some("image/x-icon,image/vnd.microsoft.icon,image/*,*/*;q=0.8"),
            );
            args.extend([
                "--max-time".into(),
                "15".into(),
                "--max-filesize".into(),
                "1048576".into(),
                "-o".into(),
                temp_s,
                "--".into(),
                url.clone(),
            ]);
            let argv: Vec<&str> = args.iter().map(String::as_str).collect();
            let id = cx.spawn(&argv);
            self.icon_jobs.push(IconJob { id, url, temp });
        }
    }

    fn activate_target(&mut self, target: LinkTarget, cx: &mut Cx) {
        match target {
            LinkTarget::Link(i) => self.open_link(i, cx),
            LinkTarget::Media(i) => self.open_media(i, cx),
        }
    }

    fn open_media(&mut self, media: usize, cx: &mut Cx) {
        self.article_focus_link = None;
        let Some((kind, url, link)) = self
            .article
            .as_ref()
            .and_then(|a| a.doc.media.get(media))
            .map(|m| (m.kind, m.url.clone(), m.link.clone()))
        else {
            return;
        };
        match kind {
            MediaKind::Image => {
                let found = self
                    .article
                    .as_ref()
                    .and_then(|a| a.images.iter().position(|i| i.url == url));
                if let Some(idx) = found {
                    self.start_image(idx, cx);
                } else {
                    let title = self
                        .article
                        .as_ref()
                        .and_then(|a| a.doc.media.get(media))
                        .map(|m| m.label.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "Image".into());
                    self.clear_image();
                    self.enter_view(View::Image);
                    self.image_title = title;
                    self.image_error = Some("This image isn't available.".into());
                    self.image_link = link;
                    self.image_unlisted = true;
                    self.offer_save_image(&url, cx);
                }
            }
            MediaKind::Video => {
                let idx = self
                    .article
                    .as_ref()
                    .and_then(|a| a.videos.iter().position(|v| v.url == url));
                if let Some(idx) = idx {
                    self.open_video(idx, cx);
                } else {
                    cx.toast_tone(Tone::Warning, "This video isn't available.");
                }
            }
            MediaKind::Audio => {
                let found = self
                    .article
                    .as_ref()
                    .and_then(|a| a.audios.iter().find(|x| x.url == url))
                    .cloned();
                if let Some(audio) = found {
                    self.start_download_mode(audio.url, true, cx);
                } else {
                    cx.toast_tone(Tone::Warning, "This audio isn't available.");
                }
            }
        }
    }

    fn open_focused_link(&mut self, cx: &mut Cx) {
        if let Some(t) = self.article_focus_link {
            self.activate_target(t, cx);
        }
    }

    fn offer_save_image(&mut self, url: &str, cx: &mut Cx) {
        self.pending_image_save = Some(url.to_string());
        cx.ask(
            ASK_SAVE_IMAGE,
            Dialog::confirm(
                "Save image?",
                "Couldn't show the image here. Save the file to Downloads?",
            )
            .yes("save"),
        );
    }

    fn ask_find(&mut self, cx: &mut Cx) {
        let mut d = Dialog::text("Find in page", "text").yes("find");
        if !self.find_query.is_empty() {
            d = d.value(&self.find_query);
        }
        cx.ask(ASK_FIND, d);
    }

    fn update_find_label(&mut self) {
        if self.find_matches.is_empty() {
            self.find_label = if self.find_query.is_empty() {
                String::new()
            } else {
                "0/0".into()
            };
        } else {
            self.find_label = format!(
                "{}/{}",
                self.find_pos.min(self.find_matches.len() - 1) + 1,
                self.find_matches.len()
            );
        }
    }

    fn run_find(&mut self, query: String, cx: &mut Cx) {
        let q = query.trim().to_string();
        if q.is_empty() {
            self.clear_find();
            return;
        }
        self.find_query = q;
        self.ensure_layout();
        self.find_matches = {
            let cache = self.layout.borrow();
            cache
                .as_ref()
                .map(|(_, lay)| layout::find_matches(&lay.lines, &self.find_query))
                .unwrap_or_default()
        };
        self.find_pos = 0;
        self.update_find_label();
        if self.find_matches.is_empty() {
            cx.toast("No matches");
        } else {
            let line = self.find_matches[0];
            self.reveal_line(line);
        }
    }

    fn step_find(&mut self, by: isize) {
        if self.find_matches.is_empty() {
            return;
        }
        let n = self.find_matches.len() as isize;
        self.find_pos = (self.find_pos as isize + by).rem_euclid(n) as usize;
        self.update_find_label();
        let line = self.find_matches[self.find_pos];
        self.reveal_line(line);
    }

    fn clear_find_command(&mut self) {
        self.clear_find();
    }

    fn remove_selected_history(&mut self, cx: &mut Cx) {
        self.history_list.set_len(self.history_log.len());
        let i = self.history_list.selected();
        if i < self.history_log.len() {
            self.history_log.remove(i);
            self.save_entries("history.txt", &self.history_log);
            self.history_list.set_len(self.history_log.len());
            cx.toast("Removed from history");
        }
    }

    fn clear_cache_dialog(&mut self, cx: &mut Cx) {
        let size = self.cache.size();
        if size == 0 {
            cx.toast("Cache is empty");
            return;
        }
        cx.ask(
            ASK_CLEAR_CACHE,
            Dialog::confirm(
                "Clear cache?",
                &format!(
                    "Cached pages and images use {}. They download again when opened.",
                    format_size(size)
                ),
            )
            .yes("clear")
            .danger(),
        );
    }

    fn open_downloads_folder(&mut self, cx: &mut Cx) {
        let dir = self.downloads_dir();
        if let Err(e) = fs::create_dir_all(&dir) {
            cx.toast_tone(Tone::Critical, &format!("Couldn't open Downloads: {e}"));
            return;
        }
        cx.open_with("files", &dir);
    }

    fn cancel_download(&mut self, cx: &mut Cx) {
        if let Some(j) = self.dl_job.take() {
            self.orphan_jobs.push((j.id, Some(j.temp)));
            self.dl_size = 0;
            self.dl_total = 0;
            self.reload_downloads();
            cx.toast("Download cancelled");
            self.sync_progress(cx);
        }
    }

    fn sync_progress(&mut self, cx: &mut Cx) {
        let want = cx.in_front()
            && (self.nav_job.is_some() || self.image_job.is_some() || self.dl_job.is_some());
        match (want, self.progress_timer) {
            (true, None) => self.progress_timer = Some(cx.every(60)),
            (false, Some(t)) => {
                cx.cancel(t);
                self.progress_timer = None;
            }
            _ => {}
        }
    }

    fn refresh_progress(&mut self) {
        if let Some(j) = &self.nav_job {
            self.nav_size = file_len(&j.temp);
            self.nav_total = content_length(&header_path(&j.temp));
        }
        if let Some(j) = &self.image_job {
            self.img_size = file_len(&j.temp);
            self.img_total = content_length(&header_path(&j.temp));
        }
        if let Some(j) = &self.dl_job {
            self.dl_size = file_len(&j.temp);
            self.dl_total = content_length(&header_path(&j.temp));
        }
    }

    fn nav_percent(&self) -> Option<u8> {
        percent_of(self.nav_size, self.nav_total)
    }

    fn image_percent(&self) -> Option<u8> {
        percent_of(self.img_size, self.img_total)
    }

    fn download_percent(&self) -> Option<u8> {
        percent_of(self.dl_size, self.dl_total)
    }

    fn cancel_nav(&mut self, cx: &mut Cx) {
        if let Some(j) = self.nav_job.take() {
            self.orphan_jobs.push((j.id, Some(j.temp)));
        }
        self.nav_size = 0;
        self.nav_total = 0;
        if let Some(prev) = self.view_stack.pop() {
            self.view = prev;
            if matches!(self.view, View::Start) {
                self.article = None;
                self.layout.replace(None);
                self.scroll.set(0);
            } else if matches!(self.view, View::Article)
                && let Some(a) = self.article.as_ref()
            {
                self.scroll.set(a.scroll);
            }
        } else if self.article.is_some() {
            self.restore_article();
        } else {
            self.show_start();
        }
        cx.toast("Loading cancelled");
        self.sync_progress(cx);
    }

    fn start_image(&mut self, idx: usize, cx: &mut Cx) {
        if self.image_job.is_some() {
            cx.toast("Still loading the image");
            return;
        }
        let Some(img) = self
            .article
            .as_ref()
            .and_then(|a| a.images.get(idx))
            .cloned()
        else {
            return;
        };
        let work = self.work_dir();
        if let Err(e) = fs::create_dir_all(&work) {
            cx.toast_tone(Tone::Critical, &format!("Couldn't prepare the image: {e}"));
            return;
        }
        if let Some(old) = self.image_source.take() {
            let _ = fs::remove_file(old);
        }
        let temp = self.temp_path("img");
        let title = img.label();
        let link = self.image_link_for(idx);
        self.enter_view(View::Image);
        self.show_image_loading(title.clone(), idx);
        self.image_link = link;
        self.image_unlisted = false;
        if let Some(bytes) = self.cache.get_image(&img.url)
            && fs::write(&temp, &bytes).is_ok()
        {
            self.present_image(temp, &img.url, title, cx);
            return;
        }
        let temp_s = temp.to_string_lossy().into_owned();
        let referer = self.article.as_ref().and_then(|a| a.url.clone());
        let mut args = self.request_args(
            referer.as_deref(),
            false,
            Some("image/avif,image/webp,image/png,image/jpeg,image/*;q=0.9,*/*;q=0.8"),
        );
        let headers_s = header_path(&temp).to_string_lossy().into_owned();
        args.push("-D".into());
        args.push(headers_s);
        args.extend([
            "--max-time".into(),
            "30".into(),
            "--max-filesize".into(),
            "10485760".into(),
            "-o".into(),
            temp_s,
            "--".into(),
            img.url.clone(),
        ]);
        let argv: Vec<&str> = args.iter().map(String::as_str).collect();
        let job = cx.spawn(&argv);
        self.img_size = 0;
        self.img_total = 0;
        self.image_job = Some(ImageJob {
            id: job,
            url: img.url.clone(),
            title,
            temp,
        });
        self.sync_progress(cx);
    }

    fn show_image_loading(&mut self, title: String, idx: usize) {
        self.image = None;
        self.image_error = None;
        self.image_meta.clear();
        self.image_zoom = 0;
        self.image_pan = (0, 0);
        self.image_drag = None;
        self.zoom_text.clear();
        self.image_title = title;
        self.image_index = idx;
        self.view = View::Image;
    }

    fn finish_image(&mut self, j: ImageJob, code: Option<i32>, cx: &mut Cx) {
        let _ = fs::remove_file(header_path(&j.temp));
        self.img_size = 0;
        self.img_total = 0;
        if code != Some(0) {
            remove_job_file(&j.temp);
            self.image = None;
            self.image_source = None;
            self.image_error = Some("Couldn't load this image.".into());
            self.offer_save_image(&j.url, cx);
            self.sync_progress(cx);
            return;
        }
        self.present_image(j.temp, &j.url, j.title, cx);
        self.sync_progress(cx);
    }

    fn present_image(&mut self, temp: PathBuf, url: &str, title: String, cx: &mut Cx) {
        let bytes = match read_capped(&temp, 10 * 1024 * 1024) {
            Ok(b) => b,
            Err(_) => {
                remove_job_file(&temp);
                self.image = None;
                self.image_source = None;
                self.image_meta.clear();
                self.image_error = Some("The image is too large.".into());
                self.offer_save_image(url, cx);
                return;
            }
        };
        let info = image_info(&bytes);
        let max_w = self.theme.m.width.saturating_sub(2 * self.theme.m.margin);
        let max_h = (self.theme.m.height
            - self.theme.m.bar_h
            - self.theme.m.hint_h
            - 2 * self.theme.m.margin_v)
            .max(20);
        match decode_image(&bytes, max_w, max_h) {
            Ok(img) => {
                let alpha = img.alpha.iter().any(|&a| a < 255);
                self.cache.put_image(url, &bytes);
                self.image_meta = image_meta_text(info, img.w, img.h, alpha);
                self.image = Some(img);
                self.image_title = title;
                self.image_source = Some(temp);
                self.image_error = None;
            }
            Err(why) => {
                remove_job_file(&temp);
                self.image = None;
                self.image_source = None;
                self.image_meta.clear();
                self.image_error = Some(why);
                self.offer_save_image(url, cx);
            }
        }
    }

    fn form_title(&self, i: usize) -> &str {
        self.article
            .as_ref()
            .and_then(|a| a.forms.get(i))
            .map(|f| f.title.as_str())
            .unwrap_or("Form")
    }

    fn open_form(&mut self, i: usize) {
        if self.article_forms() == 0 {
            return;
        }
        let i = i.min(self.article_forms() - 1);
        self.enter_view(View::Form(i));
        self.field_list.select(0);
    }

    fn show_forms(&mut self) {
        let n = self.article_forms();
        if n == 0 {
            return;
        }
        self.forms_list.set_len(n);
        self.forms_heading = format!("Forms ({n})");
        self.enter_view(View::Forms);
    }

    fn shown_field_index(&self, form: usize, row: usize) -> Option<usize> {
        let a = self.article.as_ref()?;
        let f = a.forms.get(form)?;
        f.shown_fields().nth(row).map(|(i, _)| i)
    }

    fn field_rows(&self, form: usize) -> usize {
        self.article
            .as_ref()
            .and_then(|a| a.forms.get(form))
            .map_or(0, |f| f.shown_count() + 1)
    }

    fn edit_field_row(&mut self, form: usize, row: usize, cx: &mut Cx) {
        let Some(fi) = self.shown_field_index(form, row) else {
            self.submit_form(form, cx);
            return;
        };
        let Some(field) = self
            .article
            .as_ref()
            .and_then(|a| a.forms.get(form))
            .and_then(|f| f.fields.get(fi))
            .cloned()
        else {
            return;
        };
        match field.kind {
            FieldKind::Checkbox => {
                if let Some(f) = self
                    .article
                    .as_mut()
                    .and_then(|a| a.forms.get_mut(form))
                    .and_then(|f| f.fields.get_mut(fi))
                {
                    f.checked = !f.checked;
                }
            }
            FieldKind::Choice => {
                let labels: Vec<String> = field
                    .options
                    .iter()
                    .map(|(_, l)| {
                        if l.is_empty() {
                            field.label.clone()
                        } else {
                            l.clone()
                        }
                    })
                    .collect();
                if labels.is_empty() {
                    return;
                }
                let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
                let cur = field.options.iter().position(|(v, _)| *v == field.value);
                self.choosing = Some((form, fi));
                cx.choose(CMD_OPTION, &field.label, &refs, cur.or(Some(0)));
            }
            FieldKind::Password => {
                self.editing = Some((form, fi));
                let d = Dialog::password(&field.label)
                    .value(&field.value)
                    .yes("save");
                cx.ask(ASK_FIELD, d);
            }
            FieldKind::Text | FieldKind::Textarea => {
                self.editing = Some((form, fi));
                let d = Dialog::text(&field.label, "value")
                    .value(&field.value)
                    .yes("save");
                cx.ask(ASK_FIELD, d);
            }
            FieldKind::Hidden => {}
        }
    }

    fn submit_form(&mut self, form: usize, cx: &mut Cx) {
        let Some(f) = self.article.as_ref().and_then(|a| a.forms.get(form)) else {
            return;
        };
        if let Some(missing) = f.missing_required() {
            let label = if missing.label.trim().is_empty() {
                missing.name.as_str()
            } else {
                missing.label.trim()
            };
            cx.toast_tone(Tone::Critical, &format!("Required field: {label}"));
            return;
        }
        let Some((method, url, body)) = f.request() else {
            cx.toast_tone(Tone::Critical, "This form has no web address.");
            return;
        };
        match method {
            Method::Get => self.begin_navigate(url, true, false, cx),
            Method::Post => self.begin_navigate_post(url, body, true, cx),
        }
    }

    fn enter_view(&mut self, view: View) {
        if std::mem::discriminant(&self.view) != std::mem::discriminant(&view) {
            self.view_stack.push(self.view.clone());
            if self.view_stack.len() > 32 {
                self.view_stack.remove(0);
            }
        }
        self.view = view;
    }

    fn set_article(&mut self, article: Article) {
        if let Some(url) = &article.url {
            self.address = url.clone();
        }
        self.scroll.set(article.scroll);
        self.article = Some(article);
        self.editing = None;
        self.choosing = None;
        self.article_focus_link = None;
        self.view_stack.clear();
        self.clear_find();
        self.view = View::Article;
        self.layout.replace(None);
    }

    fn show_start(&mut self) {
        self.article = None;
        self.scroll.set(0);
        self.layout.replace(None);
        self.article_focus_link = None;
        self.view_stack.clear();
        self.clear_find();
        self.view = View::Start;
    }

    fn go_start(&mut self, cx: &mut Cx) {
        if let Some(j) = self.nav_job.take() {
            self.orphan_jobs.push((j.id, Some(j.temp)));
            self.nav_size = 0;
            self.nav_total = 0;
        }
        self.history.clear();
        self.forward.clear();
        self.show_start();
        self.sync_progress(cx);
    }

    /// Scrolls only when the line is not comfortably inside the screen,
    /// leaving it about a third of a screen from the top instead of jumping
    /// everything to the first row.
    fn reveal_line(&mut self, line: usize) {
        self.ensure_layout();
        let visible = self.visible_h.get().max(1);
        let (first, end) = {
            let cache = self.layout.borrow();
            let Some((_, lay)) = &*cache else {
                return;
            };
            let first = layout::clamp_first(&lay.lines, visible, self.scroll.get());
            let end = first + layout::rows_on_screen(&lay.lines, first, visible);
            (first, end)
        };
        if line > first && line + 1 < end {
            return;
        }
        let rows = (visible / self.reading_theme().m.text_h.max(1)).max(1) as usize;
        let offset = (rows / 3).max(1);
        self.scroll_to(line.saturating_sub(offset));
    }

    fn scroll_to(&mut self, v: usize) {
        let v = v.min(self.max_first());
        self.scroll.set(v);
        if let Some(a) = self.article.as_mut() {
            a.scroll = v;
        }
    }

    fn clear_find(&mut self) {
        self.find_query.clear();
        self.find_matches.clear();
        self.find_pos = 0;
        self.find_label.clear();
    }

    /// Back to the page under an error or a cancelled load, at its place.
    fn restore_article(&mut self) {
        if let Some(a) = self.article.as_ref() {
            self.scroll.set(a.scroll);
        }
        self.view_stack.clear();
        self.view = View::Article;
    }

    fn has_back(&self) -> bool {
        match &self.view {
            View::Start | View::Article => !self.history.is_empty(),
            View::Loading => false,
            _ => true,
        }
    }

    fn has_forward(&self) -> bool {
        matches!(self.view, View::Article | View::Start) && !self.forward.is_empty()
    }

    /// Browser Back: previous place, or the screen that opened this one.
    fn go_back(&mut self) -> bool {
        match &self.view {
            View::Article => {
                let Some(prev) = self.history.pop() else {
                    return false;
                };
                if let Some(mut cur) = self.article.take() {
                    cur.scroll = self.scroll.get();
                    self.forward.push(Place::Article(Box::new(cur)));
                }
                match prev {
                    Place::Article(a) => self.set_article(*a),
                    Place::Start => self.show_start(),
                }
                true
            }
            View::Start => {
                let Some(prev) = self.history.pop() else {
                    return false;
                };
                self.forward.push(Place::Start);
                match prev {
                    Place::Article(a) => self.set_article(*a),
                    Place::Start => self.show_start(),
                }
                true
            }
            View::Loading => false,
            View::Error(_) => {
                if self.article.is_some() {
                    self.restore_article();
                } else if let Some(prev) = self.view_stack.pop() {
                    match prev {
                        View::Start => self.show_start(),
                        View::Article => self.restore_article(),
                        other => self.view = other,
                    }
                } else {
                    self.show_start();
                }
                true
            }
            _ => {
                if matches!(self.view, View::Image) {
                    self.clear_image();
                }
                let fallback = if self.article.is_some() {
                    View::Article
                } else {
                    View::Start
                };
                self.view = self.view_stack.pop().unwrap_or(fallback);
                if matches!(self.view, View::Start) {
                    self.article = None;
                    self.layout.replace(None);
                    self.scroll.set(0);
                } else if matches!(self.view, View::Article)
                    && let Some(a) = self.article.as_ref()
                {
                    self.scroll.set(a.scroll);
                }
                true
            }
        }
    }

    /// Browser Forward: the place Back left behind.
    fn go_forward(&mut self) -> bool {
        if !matches!(self.view, View::Article | View::Start) {
            return false;
        }
        let Some(next) = self.forward.pop() else {
            return false;
        };
        if let Some(mut cur) = self.article.take() {
            cur.scroll = self.scroll.get();
            self.history.push(Place::Article(Box::new(cur)));
        } else {
            self.history.push(Place::Start);
        }
        match next {
            Place::Article(a) => self.set_article(*a),
            Place::Start => self.show_start(),
        }
        true
    }

    fn files_folder(&self) -> PathBuf {
        let docs = self.home.join("Documents");
        if docs.is_dir() {
            docs
        } else {
            self.home.clone()
        }
    }

    fn save_default_name(&self) -> String {
        let title = self
            .article
            .as_ref()
            .map(|a| a.title.as_str())
            .unwrap_or("page");
        let mut clean = String::new();
        for ch in title.chars() {
            if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            {
                clean.push(' ');
            } else {
                clean.push(ch);
            }
        }
        let name = clean.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut name = name.trim_matches('.').trim().to_string();
        if name.is_empty() {
            name = "page".into();
        }
        if name.chars().count() > 60 {
            name = name.chars().take(60).collect();
        }
        if !(name.to_ascii_lowercase().ends_with(".md")
            || name.to_ascii_lowercase().ends_with(".markdown"))
        {
            name.push_str(".md");
        }
        name
    }

    fn ask_open_file(&mut self, cx: &mut Cx) {
        let spec = PickSpec::open()
            .filter(
                "Pages and text",
                &[
                    "text/html",
                    "application/xhtml+xml",
                    "text/markdown",
                    "text/plain",
                    "*.html",
                    "*.htm",
                    "*.xhtml",
                    "*.md",
                    "*.markdown",
                    "*.txt",
                ],
            )
            .starting_in(&self.files_folder());
        let pick = cx.pick(spec);
        self.picking = Some((pick, PickAction::Open));
    }

    fn cancel_image_load(&mut self, cx: &mut Cx) {
        if let Some(j) = self.image_job.take() {
            self.orphan_jobs.push((j.id, Some(j.temp)));
        }
        self.image = None;
        self.image_source = None;
        self.image_meta.clear();
        self.img_size = 0;
        self.img_total = 0;
        self.image_error = Some("Loading cancelled.".into());
        cx.toast("Image loading cancelled");
        self.sync_progress(cx);
    }

    fn clear_image(&mut self) {
        if let Some(p) = self.image_source.take() {
            let _ = fs::remove_file(p);
        }
        if let Some(j) = self.image_job.take() {
            self.orphan_jobs.push((j.id, Some(j.temp)));
        }
        self.image = None;
        self.image_error = None;
        self.image_meta.clear();
        self.image_link = None;
        self.image_unlisted = false;
        self.image_zoom = 0;
        self.image_pan = (0, 0);
        self.image_drag = None;
        self.zoom_text.clear();
        self.image_title.clear();
        self.img_size = 0;
        self.img_total = 0;
    }

    fn image_area(&self) -> (i32, i32) {
        (
            self.theme.m.width.max(1),
            (self.theme.m.height
                - self.theme.m.bar_h
                - self.theme.m.hint_h
                - self.theme.m.margin_v)
                .max(20),
        )
    }

    fn pan_by(&mut self, dx: i32, dy: i32) {
        let Some(img) = &self.image else {
            return;
        };
        let (aw, ah) = self.image_area();
        let max_x = ((img.w - aw) / 2).max(0);
        let max_y = ((img.h - ah) / 2).max(0);
        self.image_pan.0 = (self.image_pan.0 + dx).clamp(-max_x, max_x);
        self.image_pan.1 = (self.image_pan.1 + dy).clamp(-max_y, max_y);
    }

    fn set_zoom(&mut self, idx: usize, cx: &mut Cx) {
        let idx = idx.min(ZOOMS.len() - 1);
        if idx == self.image_zoom {
            return;
        }
        let Some(src) = self.image_source.clone() else {
            return;
        };
        let bytes = match read_capped(&src, 10 * 1024 * 1024) {
            Ok(b) => b,
            Err(_) => return,
        };
        let (aw, ah) = self.image_area();
        let zoom = ZOOMS[idx];
        let max_w = ((aw as f32 * zoom).round() as i32).max(1);
        let max_h = ((ah as f32 * zoom).round() as i32).max(1);
        match decode_image(&bytes, max_w, max_h) {
            Ok(img) => {
                self.image = Some(img);
                self.image_zoom = idx;
                self.image_error = None;
                self.image_pan = (0, 0);
                self.zoom_text = if idx == 0 {
                    String::new()
                } else {
                    format!("{}x", zoom as i32)
                };
            }
            Err(why) => cx.toast_tone(Tone::Critical, &why),
        }
    }

    fn can_prev_image(&self) -> bool {
        matches!(self.view, View::Image) && !self.image_unlisted && self.image_index > 0
    }

    fn can_next_image(&self) -> bool {
        matches!(self.view, View::Image)
            && !self.image_unlisted
            && self.image_index + 1 < self.article_images()
    }

    fn image_link_for(&self, idx: usize) -> Option<String> {
        let a = self.article.as_ref()?;
        let img = a.images.get(idx)?;
        img.link.clone().or_else(|| {
            a.doc
                .media
                .iter()
                .find(|m| m.kind == MediaKind::Image && m.url == img.url)
                .and_then(|m| m.link.clone())
        })
    }

    fn current_image_link(&self) -> Option<String> {
        match &self.view {
            View::Image => self.image_link.clone(),
            View::Images => self.image_link_for(self.images_list.selected()),
            _ => None,
        }
    }

    fn open_image_link(&mut self, cx: &mut Cx) {
        let Some(url) = self.current_image_link() else {
            cx.toast("This image has no link.");
            return;
        };
        self.begin_navigate(url, true, false, cx);
    }

    fn step_image(&mut self, by: isize, cx: &mut Cx) {
        if !matches!(self.view, View::Image) || self.image_job.is_some() || self.image_unlisted {
            return;
        }
        let n = self.article_images();
        if n == 0 {
            return;
        }
        let cur = self.image_index as isize;
        let next = (cur + by).clamp(0, n as isize - 1) as usize;
        if next != self.image_index {
            self.start_image(next, cx);
        }
    }

    fn pictures_folder(&self) -> PathBuf {
        let pics = self.home.join("Pictures");
        if pics.is_dir() {
            pics
        } else {
            self.home.clone()
        }
    }

    fn image_ext(&self) -> &'static str {
        let Some(src) = &self.image_source else {
            return "img";
        };
        let Ok(mut f) = fs::File::open(src) else {
            return "img";
        };
        let mut head = [0u8; 12];
        if f.read_exact(&mut head).is_err() {
            return "img";
        }
        if head.starts_with(b"\x89PNG\r\n\x1a\n") {
            "png"
        } else if head.starts_with(&[0xff, 0xd8]) {
            "jpg"
        } else if &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
            "webp"
        } else {
            "img"
        }
    }

    fn image_default_name(&self) -> String {
        let url = self
            .article
            .as_ref()
            .and_then(|a| a.images.get(self.image_index))
            .map(|i| i.url.as_str())
            .unwrap_or("");
        let mut name = download_name(url);
        let lower = name.to_ascii_lowercase();
        if !(lower.ends_with(".png")
            || lower.ends_with(".jpg")
            || lower.ends_with(".jpeg")
            || lower.ends_with(".webp"))
        {
            name = format!("{name}.{}", self.image_ext());
        }
        name
    }

    fn ask_save_image(&mut self, cx: &mut Cx) {
        if self.image_source.is_none() {
            cx.toast("No image to save");
            return;
        }
        let spec = PickSpec::save(&self.image_default_name())
            .filter(
                "Images",
                &[
                    "image/png",
                    "image/jpeg",
                    "image/webp",
                    "*.png",
                    "*.jpg",
                    "*.jpeg",
                    "*.webp",
                ],
            )
            .starting_in(&self.pictures_folder());
        let pick = cx.pick(spec);
        self.picking = Some((pick, PickAction::SaveImage));
    }

    fn save_image_to(&mut self, path: &Path, cx: &mut Cx) {
        let Some(src) = self.image_source.clone() else {
            return;
        };
        let mut path = path.to_path_buf();
        if path.extension().is_none() && self.image_ext() != "img" {
            path.set_extension(self.image_ext());
        }
        match fs::copy(&src, &path) {
            Ok(_) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                cx.toast_tone(Tone::Ok, &format!("Saved {name}"));
                cx.recent(&path);
            }
            Err(_) => cx.toast_tone(
                Tone::Critical,
                "Couldn't save the image. Pick another folder.",
            ),
        }
    }

    fn ask_save_page(&mut self, cx: &mut Cx) {
        if self.article.as_ref().is_none_or(|a| a.markdown.is_empty()) {
            cx.toast("No page to save");
            return;
        }
        let spec = PickSpec::save(&self.save_default_name())
            .filter("Markdown", &["text/markdown", "*.md"])
            .starting_in(&self.files_folder());
        let pick = cx.pick(spec);
        self.picking = Some((pick, PickAction::Save));
    }

    fn save_to(&mut self, path: &Path, cx: &mut Cx) {
        let Some(markdown) = self.article.as_ref().map(|a| a.markdown.clone()) else {
            return;
        };
        let mut path = path.to_path_buf();
        if path.extension().is_none() {
            path.set_extension("md");
        }
        match fs::write(&path, markdown) {
            Ok(()) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                cx.toast_tone(Tone::Ok, &format!("Saved {name}"));
                cx.recent(&path);
            }
            Err(_) => cx.toast_tone(
                Tone::Critical,
                "Couldn't save the file. Pick another folder.",
            ),
        }
    }

    fn current_url(&self) -> Option<String> {
        match &self.view {
            View::Links => self
                .article
                .as_ref()
                .and_then(|a| a.doc.links.get(self.link_list.selected()))
                .map(|l| l.url.clone()),
            View::Bookmarks => self
                .bookmarks
                .get(self.bookmarks_list.selected())
                .map(|b| b.url.clone()),
            View::History => self
                .history_log
                .get(self.history_list.selected())
                .map(|e| e.url.clone()),
            View::Videos => self
                .article
                .as_ref()
                .and_then(|a| a.videos.get(self.videos_list.selected()))
                .map(|v| v.url.clone()),
            _ => self.article.as_ref().and_then(|a| a.url.clone()),
        }
    }

    fn copy_url(&mut self, cx: &mut Cx) {
        let Some(url) = self.current_url() else {
            cx.toast("This page has no web address.");
            return;
        };
        if cx.copy(url.as_bytes()) {
            cx.toast("URL copied");
        } else {
            cx.toast_tone(Tone::Critical, "Couldn't copy the URL.");
        }
    }

    fn change_language(&mut self, step: Step, cx: &mut Cx) {
        let n = LANGUAGES.len();
        let next = match step {
            Step::Prev => (self.language + n - 1) % n,
            Step::Next | Step::Run => (self.language + 1) % n,
            Step::Nth(i) => i.min(n - 1),
            _ => self.language,
        };
        if next != self.language {
            self.language = next;
            cx.settings().set_str(KEY_LANGUAGE, LANGUAGES[next].1);
            cx.toast(&format!("Language: {}", LANGUAGES[next].0));
        }
    }

    fn change_content(&mut self, step: Step, cx: &mut Cx) {
        let n = CONTENT_NAMES.len();
        let next = match step {
            Step::Prev => (self.content_mode + n - 1) % n,
            Step::Next | Step::Run => (self.content_mode + 1) % n,
            Step::Nth(i) => i.min(n - 1),
            _ => self.content_mode,
        };
        if next != self.content_mode {
            self.content_mode = next;
            cx.settings().set_str(KEY_CONTENT, CONTENT_CODES[next]);
            cx.toast(&format!("Page content: {}", CONTENT_NAMES[next]));
            if let Some(url) = self.article.as_ref().and_then(|a| a.url.clone()) {
                self.begin_navigate(url, false, true, cx);
            }
        }
    }

    fn change_text_size(&mut self, step: Step, cx: &mut Cx) {
        let n = TEXT_SIZE_NAMES.len();
        let next = match step {
            Step::Prev => (self.text_size + n - 1) % n,
            Step::Next | Step::Run => (self.text_size + 1) % n,
            Step::Nth(i) => i.min(n - 1),
            _ => self.text_size,
        };
        if next != self.text_size {
            self.text_size = next;
            cx.settings().set_str(KEY_TEXT_SIZE, TEXT_SIZE_CODES[next]);
            self.layout.replace(None);
            cx.toast(&format!("Text size: {}", TEXT_SIZE_NAMES[next]));
        }
    }

    fn reading_theme(&self) -> Theme {
        let mut t = self.theme;
        match self.text_size {
            0 => {
                t.f.body = &gh0st_ui::font::SANS_15;
                t.f.body_bold = &gh0st_ui::font::SANS_15_BOLD;
                t.f.title = &gh0st_ui::font::SANS_17_BOLD;
                t.m.text_h = 18;
                t.m.head_h = 22;
                t.m.note_h = 16;
            }
            2 => {
                t.f.body = &gh0st_ui::font::SANS_19_BOLD;
                t.f.body_bold = &gh0st_ui::font::SANS_19_BOLD;
                t.f.title = &gh0st_ui::font::SANS_26_BOLD;
                t.m.text_h = 25;
                t.m.head_h = 30;
                t.m.note_h = 22;
            }
            _ => {}
        }
        t
    }

    fn copy_page_text(&mut self, cx: &mut Cx) {
        let Some(text) = self
            .article
            .as_ref()
            .map(|a| a.doc.plain_text())
            .filter(|t| !t.trim().is_empty())
        else {
            cx.toast("No page text to copy");
            return;
        };
        if cx.copy(text.as_bytes()) {
            cx.toast("Page text copied");
        } else {
            cx.toast_tone(Tone::Critical, "Couldn't copy the page text.");
        }
    }

    fn open_clipboard_url(&mut self, cx: &mut Cx) {
        let Some(bytes) = cx.paste() else {
            cx.toast("The clipboard has no web address.");
            return;
        };
        let text = String::from_utf8_lossy(&bytes);
        let Some(url) = clipboard_url(&text) else {
            cx.toast("The clipboard has no web address.");
            return;
        };
        self.begin_navigate(url, true, false, cx);
    }

    fn ask_address(&mut self, cx: &mut Cx) {
        let mut d = Dialog::text("Address", "example.com or words").yes("open");
        if !matches!(self.view, View::Start)
            && (self.article.is_some() || matches!(self.view, View::Error(_)))
        {
            d = d.value(&self.address);
        }
        cx.ask(ASK_ADDRESS, d);
    }

    fn show_downloads(&mut self, cx: &mut Cx) {
        self.reload_downloads();
        self.enter_view(View::Downloads);
        let _ = cx;
    }

    /// curl arguments that look like a browser navigation: standard
    /// headers, a cookie jar in the cache folder, and a referer when a link
    /// is followed.
    fn request_args(&self, referer: Option<&str>, nav: bool, accept: Option<&str>) -> Vec<String> {
        let mut a: Vec<String> = vec![
            self.curl.clone(),
            "-sS".into(),
            "-L".into(),
            "--compressed".into(),
            "--max-time".into(),
            if nav { CURL_MAX_TIME.into() } else { CURL_DOWNLOAD_TIME.into() },
            "--max-filesize".into(),
            if nav { MAX_PAGE_SIZE.into() } else { MAX_DOWNLOAD.into() },
            "--proto".into(),
            "=http,https".into(),
            "--proto-redir".into(),
            "=http,https".into(),
            "-A".into(),
            UA.into(),
            "-H".into(),
            format!(
                "Accept: {}",
                accept.unwrap_or("text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8")
            ),
            "-H".into(),
            format!("Accept-Language: {}", LANGUAGES[self.language].1),
            "-H".into(),
            "Upgrade-Insecure-Requests: 1".into(),
            "-H".into(),
            "Sec-Fetch-Dest: document".into(),
            "-H".into(),
            "Sec-Fetch-Mode: navigate".into(),
            "-H".into(),
            "Sec-Fetch-Site: none".into(),
            "-H".into(),
            "Sec-Fetch-User: ?1".into(),
        ];
        if let Some(r) = referer.filter(|r| !r.is_empty()) {
            a.push("--referer".into());
            a.push(r.to_string());
        }
        let cookies = self.work_dir().join("cookies.txt");
        if cookies.is_file() {
            a.push("-b".into());
            a.push(cookies.to_string_lossy().into_owned());
        }
        a.push("-c".into());
        a.push(cookies.to_string_lossy().into_owned());
        a
    }

    fn begin_navigate(&mut self, url: String, push_old: bool, reload: bool, cx: &mut Cx) {
        self.begin_request(url, push_old, reload, None, cx);
    }

    fn begin_navigate_post(&mut self, url: String, body: String, push_old: bool, cx: &mut Cx) {
        self.begin_request(url, push_old, false, Some(body), cx);
    }

    fn begin_request(
        &mut self,
        url: String,
        push_old: bool,
        reload: bool,
        post: Option<String>,
        cx: &mut Cx,
    ) {
        if self.nav_job.is_some() {
            cx.toast("Still loading the page");
            return;
        }
        let url = unwrap_search_redirect(&url).unwrap_or(url);
        if let Some(prompt) = search_prompt(&url, post.as_deref()) {
            let line = match &prompt.query {
                Some(query) if !query.trim().is_empty() => format!(
                    "{} may not work here. Search “{}” with DuckDuckGo HTML?",
                    prompt.engine,
                    short_query(query)
                ),
                _ => format!(
                    "{} may not work here. Open DuckDuckGo HTML instead?",
                    prompt.engine
                ),
            };
            self.pending_search = Some(PendingSearch {
                original_url: url,
                ddg_url: prompt.ddg_url,
                push_old,
                reload,
                post,
            });
            cx.ask(
                ASK_SEARCH,
                Dialog::confirm("Use DuckDuckGo?", &line).yes("search"),
            );
            return;
        }
        self.start_request(url, push_old, reload, post, cx);
    }

    fn start_request(
        &mut self,
        url: String,
        push_old: bool,
        reload: bool,
        post: Option<String>,
        cx: &mut Cx,
    ) {
        if let Some(a) = self.article.as_mut() {
            a.scroll = self.scroll.get();
        }
        let work = self.work_dir();
        if let Err(e) = fs::create_dir_all(&work) {
            cx.toast_tone(
                Tone::Critical,
                &format!("Couldn't prepare the request: {e}"),
            );
            return;
        }
        let temp = self.temp_path("page");
        let temp_s = temp.to_string_lossy().into_owned();
        let referer = if reload {
            None
        } else {
            self.article.as_ref().and_then(|a| a.url.clone())
        };
        let fmt = "%{http_code}\t%{content_type}\t%{url_effective}\n";
        let mut args = self.request_args(referer.as_deref(), true, None);
        if post.is_some() {
            args.push("-H".into());
            args.push("Content-Type: application/x-www-form-urlencoded".into());
            if let Some(r) = &referer
                && let Some(origin) = origin_of(r)
            {
                args.push("-H".into());
                args.push(format!("Origin: {origin}"));
            }
            args.push("--data-binary".into());
            args.push("@-".into());
        }
        let headers_s = header_path(&temp).to_string_lossy().into_owned();
        args.push("-D".into());
        args.push(headers_s);
        args.push("-o".into());
        args.push(temp_s);
        args.push("-w".into());
        args.push(fmt.into());
        args.push("--".into());
        args.push(url.clone());
        let argv: Vec<&str> = args.iter().map(String::as_str).collect();
        let job = match &post {
            Some(body) => cx.spawn_with_input(&argv, body.as_bytes()),
            None => cx.spawn(&argv),
        };
        self.address = url.clone();
        self.save_address(cx);
        self.nav_job = Some(NavJob {
            id: job,
            url,
            temp,
            lines: Vec::new(),
            push_old,
            reload,
            cacheable: post.is_none(),
            mode: NavMode::Page,
        });
        self.nav_size = 0;
        self.nav_total = 0;
        if matches!(self.view, View::Error(_)) {
            self.view = View::Loading;
        } else {
            let previous = std::mem::replace(&mut self.view, View::Loading);
            self.view_stack.push(previous);
            if self.view_stack.len() > 32 {
                self.view_stack.remove(0);
            }
        }
        self.sync_progress(cx);
    }

    fn start_download(&mut self, url: String, cx: &mut Cx) {
        self.start_download_mode(url, false, cx);
    }

    fn start_download_mode(&mut self, url: String, open_after: bool, cx: &mut Cx) {
        if let Some(j) = &self.dl_job {
            if j.url == url {
                cx.toast(&format!("Already downloading {}", j.name));
            } else {
                cx.toast("A download is already running");
            }
            return;
        }
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            cx.toast_tone(Tone::Critical, "Only web links open here.");
            return;
        }
        let work = self.work_dir();
        if let Err(e) = fs::create_dir_all(&work) {
            cx.toast_tone(
                Tone::Critical,
                &format!("Couldn't prepare the download: {e}"),
            );
            return;
        }
        let temp = self.temp_path("dl");
        let temp_s = temp.to_string_lossy().into_owned();
        let referer = self.article.as_ref().and_then(|a| a.url.clone());
        let mut args = self.request_args(referer.as_deref(), false, None);
        let headers_s = header_path(&temp).to_string_lossy().into_owned();
        args.push("-D".into());
        args.push(headers_s);
        args.push("-o".into());
        args.push(temp_s);
        args.push("-w".into());
        args.push("%{http_code}\t%{content_type}\t%{url_effective}\n".into());
        args.push("--".into());
        args.push(url.clone());
        let argv: Vec<&str> = args.iter().map(String::as_str).collect();
        let job = cx.spawn(&argv);
        let name = download_name(&url);
        self.dl_job = Some(DownloadJob {
            id: job,
            url,
            name,
            temp,
            lines: Vec::new(),
            open_after,
        });
        self.dl_size = 0;
        self.dl_total = 0;
        self.reload_downloads();
        self.enter_view(View::Downloads);
        self.sync_progress(cx);
    }

    fn open_link(&mut self, idx: usize, cx: &mut Cx) {
        self.article_focus_link = None;
        let Some(url) = self
            .article
            .as_ref()
            .and_then(|a| a.doc.links.get(idx))
            .map(|l| l.url.clone())
        else {
            return;
        };
        if is_file_link(&url) {
            self.start_download(url, cx);
        } else if url.starts_with("http://") || url.starts_with("https://") {
            self.begin_navigate(url, true, false, cx);
        } else {
            cx.toast_tone(Tone::Critical, "Only web links open here.");
        }
    }

    fn open_download(&mut self, idx: usize, cx: &mut Cx) {
        let Some(item) = self.downloads.get(idx).cloned() else {
            return;
        };
        if !item.path.is_file() {
            cx.toast_tone(Tone::Critical, "That file is gone.");
            self.reload_downloads();
            return;
        }
        cx.open_file(&item.path);
    }

    fn load_local(&mut self, path: &Path, cx: &mut Cx) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let stem = path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| name.clone());
        let bytes = match read_capped(path, MAX_PAGE_BYTES) {
            Ok(b) => b,
            Err(why) => {
                cx.toast_tone(Tone::Critical, &why);
                return;
            }
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let is_html = matches!(ext.as_str(), "html" | "htm" | "xhtml") || looks_like_html(&bytes);
        let forms = if is_html {
            extract_forms(&text, None)
        } else {
            Vec::new()
        };
        let mut images = if is_html {
            extract_images(&text, None)
        } else {
            Vec::new()
        };
        let videos = if is_html {
            extract_videos(&text, None)
        } else {
            Vec::new()
        };
        let audios = if is_html {
            extract_audios(&text, None)
        } else {
            Vec::new()
        };
        let (title, markdown) = if is_html {
            let (t, md) = if self.content_mode == 1 {
                visible_page_markdown(&text, None)
            } else {
                html_to_markdown(&text, None)
            };
            (if t.is_empty() { stem.clone() } else { t }, md)
        } else {
            (stem.clone(), text)
        };
        let mut doc = parse_markdown(&markdown, None);
        add_content_images(&mut images, &doc);
        if doc.title.is_none() {
            doc.title = Some(title.clone());
        }
        if doc.is_empty() && forms.is_empty() {
            cx.toast_tone(Tone::Critical, "No readable text in this file.");
            return;
        }
        let title = doc.title.clone().unwrap_or(title);
        let prev = if let Some(mut cur) = self.article.take() {
            cur.scroll = self.scroll.get();
            Place::Article(Box::new(cur))
        } else {
            Place::Start
        };
        self.history.push(prev);
        self.forward.clear();
        let inline_images: Vec<Option<Image>> = (0..doc.media.len()).map(|_| None).collect();
        self.article = Some(Article {
            url: None,
            title,
            host: String::new(),
            markdown,
            doc,
            forms,
            images,
            videos,
            audios,
            inline_images,
            cached: false,
            scroll: 0,
        });
        self.scroll.set(0);
        self.layout.replace(None);
        self.article_focus_link = None;
        self.view_stack.clear();
        self.clear_find();
        self.view = View::Article;
        cx.recent(path);
        self.preload_ico_images(cx);
    }

    /// Google News article links answer with a script shell. Post its id,
    /// timestamp and signature to the batch endpoint to get the publisher URL.
    fn start_google_news_resolve(
        &mut self,
        shell_url: &str,
        meta: google_news::ArticleMeta,
        push_old: bool,
        reload: bool,
        cx: &mut Cx,
    ) {
        let work = self.work_dir();
        if let Err(e) = fs::create_dir_all(&work) {
            cx.toast_tone(
                Tone::Critical,
                &format!("Couldn't prepare the request: {e}"),
            );
            return;
        }
        let temp = self.temp_path("resolve");
        let temp_s = temp.to_string_lossy().into_owned();
        let headers_s = header_path(&temp).to_string_lossy().into_owned();
        let fmt = "%{http_code}\t%{content_type}\t%{url_effective}\n";
        let mut args = self.request_args(Some(shell_url), true, None);
        args.push("-H".into());
        args.push("Content-Type: application/x-www-form-urlencoded;charset=UTF-8".into());
        args.push("--data-binary".into());
        args.push("@-".into());
        args.push("-D".into());
        args.push(headers_s);
        args.push("-o".into());
        args.push(temp_s);
        args.push("-w".into());
        args.push(fmt.into());
        args.push("--".into());
        args.push(google_news::batch_url(&meta));
        let body = google_news::batch_body(&meta);
        let argv: Vec<&str> = args.iter().map(String::as_str).collect();
        let job = cx.spawn_with_input(&argv, body.as_bytes());
        self.nav_job = Some(NavJob {
            id: job,
            url: shell_url.to_string(),
            temp,
            lines: Vec::new(),
            push_old,
            reload,
            cacheable: false,
            mode: NavMode::GoogleNewsResolve,
        });
        self.nav_size = 0;
        self.nav_total = 0;
        self.sync_progress(cx);
    }

    fn finish_nav(&mut self, j: NavJob, code: Option<i32>, cx: &mut Cx) {
        let header_file = header_path(&j.temp);
        let cloudflare = cloudflare_challenge(&j.temp, &header_file);
        let headers = response_headers(&header_file);
        let _ = fs::remove_file(&header_file);
        self.nav_size = 0;
        self.nav_total = 0;
        let meta = j.lines.iter().rev().find_map(|l| {
            let mut p = l.splitn(3, '\t');
            let status = p.next()?.trim().parse::<u32>().ok()?;
            let ctype = p.next()?.trim().to_ascii_lowercase();
            let url = p.next()?.trim().to_string();
            Some((status, ctype, url))
        });
        let ok = code == Some(0)
            && meta
                .as_ref()
                .is_some_and(|(s, _, _)| (200..300).contains(s));
        if !ok {
            let _ = fs::remove_file(&j.temp);
            if j.mode == NavMode::Page
                && j.cacheable
                && network_error(code)
                && let Some((final_url, ctype, bytes)) = self.cache.get_page(&j.url)
            {
                self.address = j.url.clone();
                self.present_page(
                    PageMeta {
                        final_url,
                        ctype,
                        push_old: j.push_old,
                        reload: j.reload,
                        cache_key: None,
                        cached: true,
                    },
                    &bytes,
                    cx,
                );
                if matches!(self.view, View::Article) {
                    cx.toast("Offline. Opened from cache");
                }
                return;
            }
            let status = meta.as_ref().map(|(s, _, _)| *s);
            let why = if cloudflare && code == Some(0) && matches!(status, Some(403) | Some(503)) {
                "This site is behind a Cloudflare browser check. It needs JavaScript.".to_string()
            } else {
                curl_error(&j.lines, code, status)
            };
            if self.article.is_some() {
                self.restore_article();
                cx.toast_tone(Tone::Critical, &why);
            } else {
                self.view = View::Error(why);
            }
            return;
        }
        let (status, ctype, final_url) = meta.unwrap_or((200, String::new(), j.url.clone()));
        let ctype = if ctype.is_empty() {
            headers.ctype.clone()
        } else {
            ctype
        };
        let _ = status;
        if j.mode == NavMode::GoogleNewsResolve {
            let bytes = match read_capped(&j.temp, MAX_PAGE_BYTES) {
                Ok(b) => b,
                Err(why) => {
                    let _ = fs::remove_file(&j.temp);
                    if self.article.is_some() {
                        self.restore_article();
                        cx.toast_tone(Tone::Critical, &why);
                    } else {
                        self.view = View::Error(why);
                    }
                    return;
                }
            };
            let _ = fs::remove_file(&j.temp);
            let body = String::from_utf8_lossy(&bytes);
            if let Some(url) = google_news::decode_response(&body) {
                self.begin_navigate(url, j.push_old, j.reload, cx);
            } else if self.article.is_some() {
                self.restore_article();
                cx.toast_tone(Tone::Critical, "Couldn't resolve the Google News link.");
            } else {
                self.view = View::Error("Couldn't resolve the Google News link.".into());
            }
            return;
        }
        let textual = ctype.is_empty()
            || ctype.contains("html")
            || ctype.starts_with("text/")
            || ctype.contains("xml")
            || ctype.contains("json")
            || ctype.contains("markdown");
        if headers.attachment || !textual {
            let html_like = !headers.attachment && looks_like_html(&read_head(&j.temp, 1024));
            if !html_like {
                // A link that looked like a page answered with a file: save it
                // under the name and type the response headers give it.
                let name =
                    download_filename(headers.filename.as_deref(), &final_url, &ctype, &j.temp);
                match self.save_temp_as(&j.temp, &name) {
                    Ok(path) => {
                        let saved = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| name.clone());
                        self.reload_downloads();
                        self.view = View::Downloads;
                        if saved != name {
                            cx.toast_tone(
                                Tone::Ok,
                                &format!(
                                    "Saved as {saved}. A file with that name already existed."
                                ),
                            );
                        } else {
                            cx.toast_tone(Tone::Ok, &format!("Saved {saved} to Downloads"));
                        }
                    }
                    Err(why) => {
                        let _ = fs::remove_file(&j.temp);
                        if self.article.is_some() {
                            self.restore_article();
                            cx.toast_tone(Tone::Critical, &why);
                        } else {
                            self.view = View::Error(why);
                        }
                    }
                }
                return;
            }
        }
        let bytes = match read_capped(&j.temp, MAX_PAGE_BYTES) {
            Ok(b) => b,
            Err(why) => {
                let _ = fs::remove_file(&j.temp);
                if self.article.is_some() {
                    self.restore_article();
                    cx.toast_tone(Tone::Critical, &why);
                } else {
                    self.view = View::Error(why);
                }
                return;
            }
        };
        if host(&final_url) == "news.google.com"
            && let Ok(text) = std::str::from_utf8(&bytes)
            && let Some(meta) = google_news::article_meta(text)
        {
            let _ = fs::remove_file(&j.temp);
            self.address = j.url.clone();
            self.start_google_news_resolve(&final_url, meta, j.push_old, j.reload, cx);
            return;
        }
        let _ = fs::remove_file(&j.temp);
        self.present_page(
            PageMeta {
                final_url,
                ctype,
                push_old: j.push_old,
                reload: j.reload,
                cache_key: j.cacheable.then(|| j.url.clone()),
                cached: false,
            },
            &bytes,
            cx,
        );
    }

    fn present_page(&mut self, meta: PageMeta, bytes: &[u8], cx: &mut Cx) {
        let PageMeta {
            final_url,
            ctype,
            push_old,
            reload,
            cache_key,
            cached,
        } = meta;
        let text = String::from_utf8_lossy(bytes).into_owned();
        let html_like = looks_like_html(bytes);
        let is_html = ctype.contains("html") || html_like;
        if is_html && google_needs_js(&text, &final_url) {
            let why = "Google Search needs JavaScript. Try Bing or DuckDuckGo.";
            if self.article.is_some() {
                self.restore_article();
                cx.toast_tone(Tone::Critical, why);
            } else {
                self.view = View::Error(why.into());
            }
            return;
        }
        let forms = if is_html {
            extract_forms(&text, Some(&final_url))
        } else {
            Vec::new()
        };
        let mut images = if is_html {
            extract_images(&text, Some(&final_url))
        } else {
            Vec::new()
        };
        let videos = if is_html {
            extract_videos(&text, Some(&final_url))
        } else {
            Vec::new()
        };
        let audios = if is_html {
            extract_audios(&text, Some(&final_url))
        } else {
            Vec::new()
        };
        let (html_title, mut markdown) = if is_html {
            if self.content_mode == 1 {
                visible_page_markdown(&text, Some(&final_url))
            } else {
                readable_or_fallback(&text, &final_url)
            }
        } else {
            (String::new(), text)
        };
        let host_name = host(&final_url);
        let fallback_title = if html_title.trim().is_empty() {
            if host_name.is_empty() {
                "Web Reader".to_string()
            } else {
                host_name.clone()
            }
        } else {
            html_title.trim().to_string()
        };
        // Readability keeps the page body; put its title at the top when the
        // body did not start with a heading. Drop a bare repeated title line
        // (Wikipedia starts with the h1 text outside the article heading).
        let mut lines: Vec<&str> = markdown.lines().collect();
        while lines.first().is_some_and(|l| l.trim().is_empty()) {
            lines.remove(0);
        }
        if let Some(first) = lines.first().copied() {
            let t = first.trim();
            let bare = !t.is_empty()
                && !t.starts_with('#')
                && !t.starts_with('*')
                && !t.starts_with('-')
                && !t.starts_with('[');
            if bare && fallback_title.starts_with(t) && !t.contains(' ') {
                lines.remove(0);
                markdown = lines.join("\n");
            }
        }
        let first_heading = markdown
            .lines()
            .find(|l| !l.trim().is_empty())
            .is_some_and(|l| l.trim_start().starts_with('#'));
        if !first_heading && !html_title.trim().is_empty() {
            let clean: String = html_title
                .trim()
                .chars()
                .map(|c| if matches!(c, '[' | ']') { ' ' } else { c })
                .collect();
            markdown = format!("# {clean}\n\n{markdown}");
        }
        let mut doc = parse_markdown(&markdown, Some(&final_url));
        add_content_images(&mut images, &doc);
        if doc.title.is_none() {
            doc.title = Some(fallback_title);
        }
        if doc.is_empty() {
            if self.article.is_some() {
                self.restore_article();
                cx.toast_tone(Tone::Critical, "No readable text on this page.");
            } else {
                self.view = View::Error("No readable text on this page.".into());
            }
            return;
        }
        let title = doc.title.clone().unwrap_or_else(|| final_url.clone());
        if let Some(key) = cache_key.as_deref() {
            self.cache.put_page(key, &final_url, &ctype, bytes);
        }
        let inline_images: Vec<Option<Image>> = (0..doc.media.len()).map(|_| None).collect();
        let article = Article {
            url: Some(final_url.clone()),
            title: title.clone(),
            host: host_name,
            markdown,
            doc,
            forms,
            images,
            videos,
            audios,
            inline_images,
            cached,
            scroll: 0,
        };
        if push_old {
            if let Some(old) = self.article.take() {
                self.history.push(Place::Article(Box::new(old)));
            } else {
                self.history.push(Place::Start);
            }
        }
        if !reload {
            self.forward.clear();
        }
        self.record_history(&title, &final_url);
        self.set_article(article);
        self.address = final_url;
        self.ensure_layout();
        self.preload_ico_images(cx);
    }

    fn save_temp_as(&self, temp: &Path, name: &str) -> Result<PathBuf, String> {
        let dir = self.downloads_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create Downloads: {e}"))?;
        let final_path = unique_path(&dir, name);
        move_file(temp, &final_path).map_err(|e| format!("Couldn't save the file: {e}"))?;
        Ok(final_path)
    }

    fn finish_download(&mut self, j: DownloadJob, code: Option<i32>, cx: &mut Cx) {
        let header_file = header_path(&j.temp);
        let headers = response_headers(&header_file);
        let _ = fs::remove_file(&header_file);
        self.dl_size = 0;
        self.dl_total = 0;
        if code == Some(0) && j.temp.is_file() {
            let meta = j.lines.iter().rev().find_map(|l| {
                let mut p = l.splitn(3, '\t');
                let status = p.next()?.trim().parse::<u32>().ok()?;
                let ctype = p.next()?.trim().to_ascii_lowercase();
                let url = p.next()?.trim().to_string();
                Some((status, ctype, url))
            });
            let (ctype, final_url) = match meta {
                Some((_, ctype, url)) => {
                    let ctype = if ctype.is_empty() {
                        headers.ctype.clone()
                    } else {
                        ctype
                    };
                    (ctype, url)
                }
                None => (headers.ctype.clone(), j.url.clone()),
            };
            let name = download_filename(headers.filename.as_deref(), &final_url, &ctype, &j.temp);
            match self.save_temp_as(&j.temp, &name) {
                Ok(path) => {
                    let saved = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| name.clone());
                    self.reload_downloads();
                    if saved != name {
                        cx.toast_tone(
                            Tone::Ok,
                            &format!("Saved as {saved}. A file with that name already existed."),
                        );
                    } else {
                        cx.toast_tone(Tone::Ok, &format!("Saved {saved} to Downloads"));
                    }
                    if j.open_after {
                        cx.open_file(&path);
                    }
                }
                Err(why) => {
                    remove_job_file(&j.temp);
                    cx.toast_tone(Tone::Critical, &why);
                }
            }
        } else {
            remove_job_file(&j.temp);
            let mut why = curl_error(&j.lines, code, None);
            if code == Some(0) {
                why = "The download didn't save a file.".into();
            }
            cx.toast_tone(Tone::Critical, &why);
        }
    }

    fn draw_article(&self, ui: &mut Ui) {
        let area = ui.rest();
        let t = *ui.theme();
        let (x, _) = ui.column();
        let r = Rect::new(x, area.y, self.width, (area.h - t.m.margin_v).max(1));
        self.visible_h.set(r.h);
        self.ensure_layout();
        let cache = self.layout.borrow();
        let Some((_, lay)) = &*cache else {
            return;
        };
        let first = layout::clamp_first(&lay.lines, r.h, self.scroll.get());
        *self.link_rects.borrow_mut() = layout::link_hits(&lay.lines, first, x, r);
        let find_line = self
            .find_matches
            .get(self.find_pos)
            .copied()
            .unwrap_or(usize::MAX);
        let find = (!self.find_query.is_empty()).then_some((self.find_query.as_str(), find_line));
        let inline = self
            .article
            .as_ref()
            .map(|a| a.inline_images.as_slice())
            .unwrap_or(&[]);
        layout::draw(
            ui.canvas(),
            &t,
            &lay.lines,
            first,
            x,
            r,
            true,
            self.article_focus_link,
            find,
            inline,
        );
    }

    fn draw_forms(&self, ui: &mut Ui) {
        let Some(article) = &self.article else {
            return;
        };
        if article.forms.is_empty() {
            ui.message("list", "No forms on this page.");
            return;
        }
        let counts: Vec<String> = article
            .forms
            .iter()
            .map(|f| {
                let n = f.shown_count();
                if n == 1 {
                    "1 field".into()
                } else {
                    format!("{n} fields")
                }
            })
            .collect();
        let rows: Vec<Row> = article
            .forms
            .iter()
            .zip(&counts)
            .map(|(f, n)| Row::link(&f.title).value(n).icon("list"))
            .collect();
        ui.list(&self.forms_list, &rows);
    }

    fn draw_form(&self, fi: usize, ui: &mut Ui) {
        let Some(form) = self.article.as_ref().and_then(|a| a.forms.get(fi)) else {
            return;
        };
        let displays: Vec<String> = form.fields.iter().map(|f| f.display()).collect();
        let fields: Vec<(usize, &crate::forms::Field)> = form.shown_fields().collect();
        let labels: Vec<String> = fields
            .iter()
            .map(|(_, f)| {
                if f.required {
                    format!("{} *", f.label)
                } else {
                    f.label.clone()
                }
            })
            .collect();
        let values: Vec<String> = fields
            .iter()
            .map(|(i, f)| {
                if f.missing_required() {
                    "Required".to_string()
                } else {
                    displays.get(*i).cloned().unwrap_or_default()
                }
            })
            .collect();
        let mut rows: Vec<Row> = Vec::new();
        for (j, (_, f)) in fields.iter().enumerate() {
            let label = labels[j].as_str();
            let value = values[j].as_str();
            let missing = f.missing_required();
            let row = match f.kind {
                FieldKind::Checkbox => Row::toggle(label, f.checked).icon("check"),
                FieldKind::Choice => Row::choice(label, value).icon("list"),
                FieldKind::Password => Row::link(label).value(value).icon("lock"),
                _ => Row::link(label).value(value).icon("pencil"),
            };
            let row = if missing {
                row.icon("triangle-alert").danger()
            } else {
                row
            };
            rows.push(row);
        }
        let submit = if form.submit_label.trim().is_empty()
            || form.submit_label.eq_ignore_ascii_case("submit")
        {
            "Submit form".to_string()
        } else {
            form.submit_label.clone()
        };
        rows.push(Row::link(&submit).icon("check-check"));
        ui.list(&self.field_list, &rows);
    }

    fn draw_bookmarks(&self, ui: &mut Ui) {
        if self.bookmarks.is_empty() {
            ui.message("pin", "No bookmarks yet.");
            return;
        }
        let values: Vec<String> = self
            .bookmarks
            .iter()
            .map(|b| entry_value(&host(&b.url), b.at))
            .collect();
        let rows: Vec<Row> = self
            .bookmarks
            .iter()
            .zip(&values)
            .map(|(b, v)| Row::link(&b.title).value(v).icon("pin"))
            .collect();
        ui.list(&self.bookmarks_list, &rows);
    }

    fn draw_history(&self, ui: &mut Ui) {
        if self.history_log.is_empty() {
            ui.message("clock", "No history yet.");
            return;
        }
        let values: Vec<String> = self
            .history_log
            .iter()
            .map(|e| entry_value(&host(&e.url), e.at))
            .collect();
        let rows: Vec<Row> = self
            .history_log
            .iter()
            .zip(&values)
            .map(|(e, v)| Row::link(&e.title).value(v).icon("clock"))
            .collect();
        ui.list(&self.history_list, &rows);
    }

    fn draw_images(&self, ui: &mut Ui) {
        let Some(article) = &self.article else {
            return;
        };
        if article.images.is_empty() {
            ui.message("file-image", "No images on this page.");
            return;
        }
        let labels: Vec<String> = article.images.iter().map(|i| i.label()).collect();
        let hosts: Vec<String> = article.images.iter().map(|i| host(&i.url)).collect();
        let rows: Vec<Row> = article
            .images
            .iter()
            .zip(&labels)
            .zip(&hosts)
            .map(|((_, label), h)| Row::link(label).value(h).icon("file-image"))
            .collect();
        ui.list(&self.images_list, &rows);
    }

    fn draw_image(&self, ui: &mut Ui) {
        let area = ui.rest();
        if let Some(img) = &self.image {
            let (mut x, mut y) = crate::images::centre(area, img);
            let max_x = ((img.w - area.w) / 2).max(0);
            let max_y = ((img.h - area.h) / 2).max(0);
            x += self.image_pan.0.clamp(-max_x, max_x);
            y += self.image_pan.1.clamp(-max_y, max_y);
            ui.canvas().image(x, y, img);
        } else if let Some(why) = &self.image_error {
            ui.notice(
                "triangle-alert",
                Some(Tone::Critical),
                "Image unavailable",
                why,
                &[],
            );
        } else {
            let label = if self.img_size > 0 {
                format!("Opening image · {}", format_size(self.img_size))
            } else if self.img_total > 0 {
                format!("Opening image · {}", format_size(self.img_total))
            } else {
                "Opening the image".to_string()
            };
            ui.progress(&label, self.image_percent(), self.phase);
            ui.keys(&[KeyHint::new("Esc", "cancel")]);
        }
    }

    fn draw_videos(&self, ui: &mut Ui) {
        let Some(article) = &self.article else {
            return;
        };
        if article.videos.is_empty() {
            ui.message("play", "No videos on this page.");
            return;
        }
        let labels: Vec<String> = article.videos.iter().map(|v| v.label()).collect();
        let hosts: Vec<String> = article.videos.iter().map(|v| host(&v.url)).collect();
        let rows: Vec<Row> = article
            .videos
            .iter()
            .zip(&labels)
            .zip(&hosts)
            .map(|((_, label), h)| Row::link(label).value(h).icon("play"))
            .collect();
        ui.list(&self.videos_list, &rows);
    }

    fn draw_downloads(&self, ui: &mut Ui) {
        if let Some(dl) = &self.dl_job {
            let pct = self.download_percent();
            let label = if self.dl_total > 0 {
                format!("Saving {}", dl.name)
            } else if self.dl_size > 0 {
                format!("Saving {} · {}", dl.name, format_size(self.dl_size))
            } else {
                format!("Saving {}", dl.name)
            };
            ui.progress(&label, pct, self.phase);
        }
        if self.downloads.is_empty() {
            if self.dl_job.is_none() {
                ui.message("download", "No downloads yet.");
            }
            return;
        }
        let rows: Vec<Row> = self
            .downloads
            .iter()
            .map(|d| Row::link(&d.name).value(&d.size).icon(d.icon))
            .collect();
        ui.list(&self.dl_list, &rows);
    }

    fn draw_links(&self, ui: &mut Ui) {
        let Some(article) = &self.article else {
            ui.message("link", "No links on this page.");
            return;
        };
        if article.doc.links.is_empty() {
            ui.message("link", "No links on this page.");
            return;
        }
        let rows: Vec<Row> = article
            .doc
            .links
            .iter()
            .map(|l| {
                let label = if l.text.trim().is_empty() {
                    l.url.as_str()
                } else {
                    l.text.trim()
                };
                let icon = if is_file_link(&l.url) {
                    "download"
                } else {
                    "link"
                };
                Row::link(label).icon(icon)
            })
            .collect();
        ui.list(&self.link_list, &rows);
    }
}

impl Default for WebReader {
    fn default() -> Self {
        WebReader::new()
    }
}

impl Page for WebReader {
    fn title(&self) -> &str {
        match &self.view {
            View::Start | View::Loading => "Web Reader",
            View::Article => self
                .article
                .as_ref()
                .map(|a| a.title.as_str())
                .unwrap_or("Web Reader"),
            View::Links => self.links_heading.as_str(),
            View::Forms => self.forms_heading.as_str(),
            View::Form(i) => self.form_title(*i),
            View::Bookmarks => "Bookmarks",
            View::History => "History",
            View::Images => self.images_heading.as_str(),
            View::Image => {
                if self.image_title.trim().is_empty() {
                    "Image"
                } else {
                    self.image_title.as_str()
                }
            }
            View::Videos => self.videos_heading.as_str(),
            View::Downloads => "Downloads",
            View::Error(_) => "Couldn't open",
        }
    }

    fn icon(&self) -> &str {
        match &self.view {
            View::Links => "link",
            View::Forms => "list",
            View::Form(_) => "pencil",
            View::Bookmarks => "pin",
            View::History => "clock",
            View::Images | View::Image => "file-image",
            View::Videos => "play",
            View::Downloads => "download",
            _ => APP_ICON,
        }
    }

    fn context(&self) -> Option<&str> {
        match self.view {
            View::Article => {
                if !self.find_label.is_empty() {
                    Some(self.find_label.as_str())
                } else {
                    self.article
                        .as_ref()
                        .map(|a| a.host.as_str())
                        .filter(|h| !h.is_empty())
                }
            }
            View::Links
            | View::Forms
            | View::Form(_)
            | View::Bookmarks
            | View::History
            | View::Images
            | View::Videos => self
                .article
                .as_ref()
                .map(|a| a.host.as_str())
                .filter(|h| !h.is_empty()),
            View::Image => {
                if !self.zoom_text.is_empty() {
                    Some(self.zoom_text.as_str())
                } else if !self.image_meta.is_empty() {
                    Some(self.image_meta.as_str())
                } else {
                    self.article
                        .as_ref()
                        .map(|a| a.host.as_str())
                        .filter(|h| !h.is_empty())
                }
            }
            View::Error(_) => {
                let h = host(&self.address);
                if h.is_empty() { None } else { Some("error") }
            }
            _ => None,
        }
    }

    fn about(&self) -> &str {
        "Reads web pages as clean text. Links to files save in Downloads, where Enter opens them."
    }

    fn status(&self) -> Option<(&str, Tone)> {
        if self.dl_job.is_some() {
            Some(("SAVE", Tone::Info))
        } else if (self.nav_job.is_some() && !matches!(self.view, View::Loading))
            || self.image_job.is_some()
        {
            Some(("LOAD", Tone::Info))
        } else if matches!(self.view, View::Article)
            && self.article.as_ref().is_some_and(|a| a.cached)
        {
            Some(("OFFLINE", Tone::Warning))
        } else {
            None
        }
    }

    fn start(&mut self, cx: &mut Cx) {
        self.theme = *cx.theme();
        self.width = content_width(&self.theme);
        let h = (self.theme.m.height
            - self.theme.m.bar_h
            - self.theme.m.hint_h
            - 2 * self.theme.m.margin_v)
            .max(20);
        self.visible_h.set(h);
        if let Some(a) = cx.settings().get_str(KEY_ADDRESS) {
            self.address = a.to_string();
        }
        if let Some(code) = cx.settings().get_str(KEY_LANGUAGE) {
            self.language = match code {
                "uk" => 0,
                "en" => 1,
                other => LANGUAGES
                    .iter()
                    .position(|(_, header)| *header == other)
                    .unwrap_or(DEFAULT_LANGUAGE_INDEX),
            };
        }
        if let Some(code) = cx.settings().get_str(KEY_CONTENT)
            && let Some(i) = CONTENT_CODES.iter().position(|c| *c == code)
        {
            self.content_mode = i;
        }
        if let Some(code) = cx.settings().get_str(KEY_TEXT_SIZE)
            && let Some(i) = TEXT_SIZE_CODES.iter().position(|c| *c == code)
        {
            self.text_size = i;
        }
        self.bookmarks = self.load_entries("bookmarks.txt");
        self.history_log = self.load_entries("history.txt");
        self.bookmarks_list.set_len(self.bookmarks.len());
        self.history_list.set_len(self.history_log.len());
        self.reload_downloads();
    }

    fn bars(&self) -> Bars {
        let chip = |_key, icon, word, cmd| Chip::new(icon, word).runs(cmd);
        match &self.view {
            View::Start => Bars::top()
                .chip(4, Chip::new("globe", "Address").runs(CMD_ADDRESS))
                .chip(5, chip(5, "pin", "Bookmarks", CMD_BOOKMARKS))
                .chip(6, chip(6, "download", "Saved", CMD_DOWNLOADS))
                .chip(7, chip(7, "clock", "History", CMD_HISTORY)),
            View::Loading => Bars::top(),
            View::Error(_) => Bars::top()
                .chip(5, chip(5, "pin", "Bookmarks", CMD_BOOKMARKS))
                .chip(6, chip(6, "download", "Saved", CMD_DOWNLOADS))
                .chip(7, chip(7, "clock", "History", CMD_HISTORY)),
            View::Article => Bars::top()
                .chip(
                    4,
                    Chip::new("list", "Forms")
                        .runs(CMD_FORMS)
                        .disabled(self.article_forms() == 0),
                )
                .chip(
                    5,
                    Chip::new("link", "Links")
                        .runs(CMD_LINKS)
                        .disabled(self.article_links() == 0),
                )
                .chip(6, chip(6, "download", "Saved", CMD_DOWNLOADS))
                .chip(7, chip(7, "globe", "Address", CMD_ADDRESS)),
            View::Links => Bars::top()
                .chip(
                    5,
                    Chip::new("file-text", "Page")
                        .runs(CMD_ARTICLE)
                        .disabled(self.article.is_none()),
                )
                .chip(6, chip(6, "download", "Saved", CMD_DOWNLOADS))
                .chip(7, chip(7, "globe", "Address", CMD_ADDRESS)),
            View::Forms => Bars::top()
                .chip(
                    5,
                    Chip::new("file-text", "Page")
                        .runs(CMD_ARTICLE)
                        .disabled(self.article.is_none()),
                )
                .chip(6, chip(6, "download", "Saved", CMD_DOWNLOADS))
                .chip(7, chip(7, "globe", "Address", CMD_ADDRESS)),
            View::Form(_) => Bars::top()
                .chip(5, Chip::new("list", "Forms").runs(CMD_FORMS))
                .chip(6, chip(6, "download", "Saved", CMD_DOWNLOADS))
                .chip(7, chip(7, "globe", "Address", CMD_ADDRESS)),
            View::Images => Bars::top()
                .chip(
                    4,
                    Chip::new("link", "Link")
                        .runs(CMD_IMAGE_LINK)
                        .disabled(self.current_image_link().is_none()),
                )
                .chip(5, self.back_chip())
                .chip(6, chip(6, "link", "Links", CMD_LINKS))
                .chip(7, chip(7, "globe", "Address", CMD_ADDRESS)),
            View::Image => Bars::top()
                .chip(
                    4,
                    Chip::new("link", "Link")
                        .runs(CMD_IMAGE_LINK)
                        .disabled(self.current_image_link().is_none()),
                )
                .chip(
                    5,
                    Chip::new("chevron-left", "Prev")
                        .runs(CMD_IMAGE_PREV)
                        .disabled(!self.can_prev_image()),
                )
                .chip(
                    6,
                    Chip::new("download", "Save")
                        .runs(CMD_SAVE_PAGE)
                        .disabled(self.image_source.is_none() || self.image_job.is_some()),
                )
                .chip(
                    7,
                    Chip::new("chevron-right", "Next")
                        .runs(CMD_IMAGE_NEXT)
                        .disabled(!self.can_next_image()),
                ),
            View::Bookmarks => Bars::top()
                .chip(
                    4,
                    Chip::new("trash-2", "Remove")
                        .danger()
                        .runs(CMD_BOOKMARK)
                        .disabled(self.bookmarks.is_empty()),
                )
                .chip(5, self.back_chip())
                .chip(6, chip(6, "clock", "History", CMD_HISTORY))
                .chip(7, chip(7, "globe", "Address", CMD_ADDRESS)),
            View::History => Bars::top()
                .chip(
                    4,
                    Chip::new("trash-2", "Clear")
                        .danger()
                        .runs(CMD_CLEAR_HISTORY)
                        .disabled(self.history_log.is_empty()),
                )
                .chip(5, self.back_chip())
                .chip(6, chip(6, "pin", "Bookmarks", CMD_BOOKMARKS))
                .chip(7, chip(7, "globe", "Address", CMD_ADDRESS)),
            View::Videos => Bars::top()
                .chip(5, self.back_chip())
                .chip(6, chip(6, "download", "Saved", CMD_DOWNLOADS))
                .chip(7, chip(7, "globe", "Address", CMD_ADDRESS)),
            View::Downloads => Bars::top()
                .chip(
                    4,
                    if self.dl_job.is_some() {
                        Chip::new("x", "Cancel").danger().runs(CMD_CANCEL_DOWNLOAD)
                    } else {
                        Chip::new("trash-2", "Delete")
                            .danger()
                            .runs(CMD_DELETE_DOWNLOAD)
                            .disabled(self.downloads.is_empty())
                    },
                )
                .chip(5, self.back_chip())
                .chip(6, chip(6, "refresh-cw", "Reload", CMD_RELOAD))
                .chip(7, chip(7, "globe", "Address", CMD_ADDRESS)),
        }
    }

    fn commands(&self, c: &mut Commands) {
        c.group("Web Reader");
        c.add(
            Command::action(CMD_ADDRESS, "Open address")
                .keys("g")
                .opens(),
        );
        c.add(
            Command::action(CMD_OPEN_FILE, "Open file")
                .keys("o")
                .opens()
                .enabled(!matches!(self.view, View::Loading)),
        );
        let saving_image = matches!(self.view, View::Image);
        c.add(
            Command::action(
                CMD_SAVE_PAGE,
                if saving_image {
                    "Save image"
                } else {
                    "Save page"
                },
            )
            .keys("s")
            .enabled(if saving_image {
                self.image_source.is_some()
            } else {
                self.article
                    .as_ref()
                    .is_some_and(|a| !a.markdown.is_empty())
            }),
        );
        c.add(
            Command::action(CMD_COPY_URL, "Copy URL")
                .keys("u")
                .enabled(self.current_url().is_some()),
        );
        c.add(
            Command::action(CMD_COPY_TEXT, "Copy page text")
                .keys("y")
                .enabled(
                    self.article
                        .as_ref()
                        .is_some_and(|a| !a.markdown.trim().is_empty()),
                ),
        );
        c.add(
            Command::choice(CMD_LANGUAGE, "Accept Language", LANGUAGES[self.language].0)
                .options(LANGUAGES.iter().map(|(name, _)| *name))
                .keys("Ctrl+l"),
        );
        c.add(
            Command::choice(
                CMD_CONTENT,
                "Page content",
                CONTENT_NAMES[self.content_mode],
            )
            .options(CONTENT_NAMES),
        );
        c.add(
            Command::choice(CMD_TEXT_SIZE, "Text size", TEXT_SIZE_NAMES[self.text_size])
                .options(TEXT_SIZE_NAMES),
        );
        c.add(
            Command::action(CMD_OPEN_CLIPBOARD, "Open clipboard URL")
                .keys("v")
                .enabled(!matches!(self.view, View::Loading)),
        );
        let gallery = matches!(self.view, View::Image);
        let mut back = Command::action(CMD_BACK, "Back")
            .opens()
            .enabled(self.has_back());
        let mut forward = Command::action(CMD_FORWARD, "Forward")
            .opens()
            .enabled(self.has_forward());
        if !gallery {
            back = back.keys("z");
            forward = forward.keys("c");
        }
        c.add(back);
        c.add(forward);
        c.add(
            Command::action(
                CMD_RELOAD,
                match self.view {
                    View::Downloads => "Reload downloads",
                    View::Error(_) => "Retry",
                    _ => "Reload page",
                },
            )
            .keys("r")
            .enabled(match &self.view {
                View::Article | View::Links => {
                    self.article.as_ref().is_some_and(|a| a.url.is_some())
                }
                View::Error(_) => {
                    self.article.as_ref().is_some_and(|a| a.url.is_some())
                        || self.address.starts_with("http://")
                        || self.address.starts_with("https://")
                }
                View::Downloads => true,
                _ => false,
            }),
        );
        c.add(
            Command::action(CMD_HOME, "Start page")
                .keys("b")
                .opens()
                .enabled(!matches!(self.view, View::Start)),
        );
        c.add(
            Command::action(CMD_DOWNLOADS, "Downloads")
                .keys("d")
                .opens(),
        );
        c.add(
            Command::action(CMD_LINKS, "Links")
                .keys("l")
                .opens()
                .enabled(self.article_links() > 0),
        );
        c.add(
            Command::action(CMD_CLEAR_CACHE, "Clear cache")
                .keys("Ctrl+Shift+c")
                .enabled(true),
        );
        c.add(
            Command::action(CMD_IMAGES, "Images")
                .keys("i")
                .opens()
                .enabled(self.article_images() > 0),
        );
        c.add(
            Command::action(CMD_VIDEOS, "Videos")
                .keys("t")
                .opens()
                .enabled(self.article_videos() > 0),
        );
        c.add(Command::action(CMD_ARTICLE, "Article").keys_only());
        c.add(
            Command::action(CMD_FORMS, "Forms")
                .keys("m")
                .opens()
                .enabled(self.article_forms() > 0 && !matches!(self.view, View::Forms)),
        );
        let bookmark_label = if matches!(self.view, View::Bookmarks) || self.current_bookmarked() {
            "Remove bookmark"
        } else {
            "Bookmark"
        };
        let can_bookmark = matches!(self.view, View::Bookmarks)
            || self.article.as_ref().is_some_and(|a| a.url.is_some());
        c.add(
            Command::action(CMD_BOOKMARK, bookmark_label)
                .keys("k")
                .enabled(can_bookmark),
        );
        c.add(
            Command::action(CMD_BOOKMARKS, "Bookmarks")
                .keys("j")
                .opens(),
        );
        c.add(Command::action(CMD_HISTORY, "History").keys("h").opens());
        c.add(
            Command::action(CMD_CLEAR_HISTORY, "Clear history")
                .enabled(matches!(self.view, View::History) && !self.history_log.is_empty()),
        );
        c.add(
            Command::action(CMD_DELETE_DOWNLOAD, "Delete download")
                .keys("del")
                .enabled(
                    matches!(self.view, View::Downloads)
                        && !self.downloads.is_empty()
                        && self.dl_job.is_none(),
                ),
        );
        c.add(
            Command::action(CMD_REMOVE_HISTORY, "Remove from history")
                .keys("del")
                .enabled(matches!(self.view, View::History) && !self.history_log.is_empty()),
        );
        c.add(
            Command::action(CMD_OPEN_FOLDER, "Open Downloads folder")
                .keys("Ctrl+o")
                .enabled(true),
        );
        c.add(
            Command::action(CMD_CANCEL_DOWNLOAD, "Cancel download")
                .keys("Ctrl+c")
                .enabled(self.dl_job.is_some()),
        );
        if let View::Article = self.view {
            c.add(
                Command::action(CMD_SCROLL_UP, "Scroll up")
                    .keys("f")
                    .keys_only()
                    .repeats(),
            );
            c.add(
                Command::action(CMD_SCROLL_DOWN, "Scroll down")
                    .keys("x")
                    .keys_only()
                    .repeats(),
            );
            c.add(
                Command::action(CMD_PAGE_UP, "A screen up")
                    .keys("pgup")
                    .keys_only(),
            );
            c.add(
                Command::action(CMD_PAGE_DOWN, "A screen down")
                    .keys("pgdn")
                    .keys_only(),
            );
            c.add(Command::action(CMD_TOP, "Top").keys("home").keys_only());
            c.add(
                Command::action(CMD_BOTTOM, "Bottom")
                    .keys("end")
                    .keys_only(),
            );
            c.add(
                Command::action(CMD_FIND, "Find in page")
                    .keys("Ctrl+f")
                    .opens(),
            );
            c.add(
                Command::action(CMD_FIND_NEXT, "Next match")
                    .keys("n")
                    .enabled(!self.find_matches.is_empty()),
            );
            c.add(
                Command::action(CMD_FIND_PREV, "Previous match")
                    .keys("p")
                    .enabled(!self.find_matches.is_empty()),
            );
            c.add(
                Command::action(CMD_CLEAR_FIND, "Clear find")
                    .keys("Ctrl+Shift+f")
                    .enabled(!self.find_query.is_empty()),
            );
            c.add(
                Command::action(CMD_PREV_LINK, "Previous link")
                    .keys("Shift+Tab")
                    .enabled(self.article_links() > 0),
            );
            c.add(Command::action(CMD_NEXT_LINK, "Next link").enabled(self.article_links() > 0));
            c.add(
                Command::action(CMD_OPEN_FOCUSED_LINK, "Open focused link or media")
                    .enabled(self.article_focus_link.is_some()),
            );
        }
        if matches!(self.view, View::Images | View::Image) {
            c.add(
                Command::action(CMD_IMAGE_LINK, "Open link")
                    .opens()
                    .enabled(self.current_image_link().is_some()),
            );
        }
        if matches!(self.view, View::Image) {
            let zoomed = self.image_zoom > 0;
            let mut prev =
                Command::action(CMD_IMAGE_PREV, "Previous image").enabled(self.can_prev_image());
            let mut next =
                Command::action(CMD_IMAGE_NEXT, "Next image").enabled(self.can_next_image());
            if !zoomed {
                prev = prev.keys("left");
                next = next.keys("right");
            }
            c.add(prev);
            c.add(next);
            c.add(
                Command::action(CMD_ZOOM_IN, "Zoom in")
                    .keys("2")
                    .enabled(self.image_source.is_some() && self.image_zoom + 1 < ZOOMS.len()),
            );
            c.add(
                Command::action(CMD_ZOOM_OUT, "Zoom out")
                    .keys("1")
                    .enabled(self.image_source.is_some() && self.image_zoom > 0),
            );
            c.add(
                Command::action(CMD_ZOOM_FIT, "Fit to screen")
                    .keys("3")
                    .enabled(self.image_source.is_some() && self.image_zoom > 0),
            );
        }
    }

    fn command(&mut self, id: u32, _step: Step, cx: &mut Cx) {
        match id {
            CMD_ADDRESS => self.ask_address(cx),
            CMD_OPEN_FILE => self.ask_open_file(cx),
            CMD_SAVE_PAGE => {
                if matches!(self.view, View::Image) {
                    self.ask_save_image(cx);
                } else {
                    self.ask_save_page(cx);
                }
            }
            CMD_IMAGE_PREV => self.step_image(-1, cx),
            CMD_IMAGE_NEXT => self.step_image(1, cx),
            CMD_IMAGE_LINK => self.open_image_link(cx),
            CMD_ZOOM_IN => self.set_zoom(self.image_zoom + 1, cx),
            CMD_ZOOM_OUT => self.set_zoom(self.image_zoom.saturating_sub(1), cx),
            CMD_ZOOM_FIT => self.set_zoom(0, cx),
            CMD_COPY_URL => self.copy_url(cx),
            CMD_COPY_TEXT => self.copy_page_text(cx),
            CMD_LANGUAGE => self.change_language(_step, cx),
            CMD_CONTENT => self.change_content(_step, cx),
            CMD_TEXT_SIZE => self.change_text_size(_step, cx),
            CMD_OPEN_CLIPBOARD => self.open_clipboard_url(cx),
            CMD_BACK => {
                self.go_back();
            }
            CMD_FORWARD => {
                self.go_forward();
            }
            CMD_HOME => self.go_start(cx),
            CMD_DOWNLOADS => self.show_downloads(cx),
            CMD_LINKS => self.show_links(),
            CMD_IMAGES => self.show_images(),
            CMD_VIDEOS => self.show_videos(),
            CMD_FORMS => self.show_forms(),
            CMD_BOOKMARK => {
                if matches!(self.view, View::Bookmarks) {
                    self.remove_selected_bookmark(cx);
                } else {
                    self.toggle_current_bookmark(cx);
                }
            }
            CMD_BOOKMARKS => self.show_bookmarks(),
            CMD_HISTORY => self.show_history(),
            CMD_CLEAR_HISTORY => self.ask_clear_history(cx),
            CMD_DELETE_DOWNLOAD => self.ask_delete_download(cx),
            CMD_FIND => self.ask_find(cx),
            CMD_FIND_NEXT => self.step_find(1),
            CMD_FIND_PREV => self.step_find(-1),
            CMD_CLEAR_FIND => self.clear_find_command(),
            CMD_REMOVE_HISTORY => self.remove_selected_history(cx),
            CMD_CLEAR_CACHE => self.clear_cache_dialog(cx),
            CMD_OPEN_FOLDER => self.open_downloads_folder(cx),
            CMD_CANCEL_DOWNLOAD => self.cancel_download(cx),
            CMD_PREV_LINK => self.focus_link(-1),
            CMD_NEXT_LINK => self.focus_link(1),
            CMD_OPEN_FOCUSED_LINK => self.open_focused_link(cx),
            CMD_OPTION => {
                if let Step::Nth(n) = _step
                    && let Some((form, fi)) = self.choosing.take()
                    && let Some(f) = self
                        .article
                        .as_mut()
                        .and_then(|a| a.forms.get_mut(form))
                        .and_then(|f| f.fields.get_mut(fi))
                    && let Some((value, _)) = f.options.get(n)
                {
                    f.value = value.clone();
                }
            }
            CMD_ARTICLE => {
                if self.article.is_some() {
                    self.view_stack.clear();
                    self.view = View::Article;
                }
            }
            CMD_RELOAD => match self.view {
                View::Article | View::Links => {
                    if let Some(url) = self.article.as_ref().and_then(|a| a.url.clone()) {
                        self.begin_navigate(url, false, true, cx);
                    } else {
                        cx.toast("This page came from a file.");
                    }
                }
                View::Error(_) => {
                    let url = if self.address.starts_with("http://")
                        || self.address.starts_with("https://")
                    {
                        Some(self.address.clone())
                    } else {
                        self.article.as_ref().and_then(|a| a.url.clone())
                    };
                    if let Some(url) = url {
                        self.begin_navigate(url, false, true, cx);
                    } else {
                        self.ask_address(cx);
                    }
                }
                View::Downloads => self.reload_downloads(),
                _ => {}
            },
            CMD_SCROLL_UP => self.scroll_by(-(SCROLL_LINES as isize)),
            CMD_SCROLL_DOWN => self.scroll_by(SCROLL_LINES as isize),
            CMD_PAGE_UP => self.scroll_by(-(self.page_lines() as isize)),
            CMD_PAGE_DOWN => self.scroll_by(self.page_lines() as isize),
            CMD_TOP => self.scroll_to(0),
            CMD_BOTTOM => self.scroll_to(self.max_first()),
            _ => {}
        }
        self.sync_progress(cx);
    }

    fn answer(&mut self, id: u32, answer: Answer, cx: &mut Cx) {
        match id {
            ASK_FIELD => match answer {
                Answer::Yes(text) => {
                    if let Some((form, fi)) = self.editing.take()
                        && let Some(f) = self
                            .article
                            .as_mut()
                            .and_then(|a| a.forms.get_mut(form))
                            .and_then(|f| f.fields.get_mut(fi))
                    {
                        f.value = text;
                    }
                }
                Answer::No | _ => self.editing = None,
            },
            ASK_ADDRESS => {
                if let Answer::Yes(text) = answer {
                    match typed_destination(&text) {
                        Ok(url) => {
                            self.begin_navigate(url, true, false, cx);
                        }
                        Err(e) => {
                            let d = Dialog::text("Address", "example.com or words")
                                .value(text.trim())
                                .error(e.text())
                                .yes("open");
                            cx.ask(ASK_ADDRESS, d);
                        }
                    }
                }
            }
            ASK_SEARCH => {
                if let Some(p) = self.pending_search.take() {
                    let url = if matches!(answer, Answer::Yes(_)) {
                        p.ddg_url
                    } else {
                        p.original_url
                    };
                    let post = if matches!(answer, Answer::Yes(_)) {
                        None
                    } else {
                        p.post
                    };
                    self.start_request(url, p.push_old, p.reload, post, cx);
                }
            }
            ASK_SAVE_IMAGE => {
                if let Some(url) = self.pending_image_save.take()
                    && matches!(answer, Answer::Yes(_))
                {
                    self.start_download(url, cx);
                }
            }
            ASK_CLEAR_HISTORY => {
                if matches!(answer, Answer::Yes(_)) {
                    self.history_log.clear();
                    self.history.clear();
                    self.forward.clear();
                    self.save_entries("history.txt", &self.history_log);
                    self.history_list.set_len(0);
                    self.history_list.select(0);
                    cx.toast("History cleared");
                }
            }
            ASK_DELETE_DOWNLOAD => {
                if matches!(answer, Answer::Yes(_)) {
                    self.delete_selected_download(cx);
                }
            }
            ASK_FIND => {
                if let Answer::Yes(text) = answer {
                    self.run_find(text, cx);
                }
            }
            ASK_CLEAR_CACHE => {
                if matches!(answer, Answer::Yes(_)) {
                    self.cache.clear();
                    cx.toast("Cache cleared");
                }
            }
            _ => {}
        }
    }

    fn raw_keys(&self) -> bool {
        self.link_hold.is_some()
    }

    fn raw(&mut self, key: &RawKey, cx: &mut Cx) {
        if key.code == codes::TAB && key.state == KeyState::Release {
            self.stop_link_hold(cx);
        }
    }

    fn covered(&mut self, cx: &mut Cx) {
        self.stop_link_hold(cx);
    }

    fn key(&mut self, key: Key, cx: &mut Cx) {
        match &self.view {
            View::Start => {
                if key == Key::Enter {
                    self.ask_address(cx);
                }
            }
            View::Error(_) => {
                if key == Key::Enter {
                    self.ask_address(cx);
                }
            }
            View::Article => match key {
                Key::Left => {
                    self.go_back();
                }
                Key::Right => {
                    self.go_forward();
                }
                Key::Up => self.scroll_by(-(SCROLL_LINES as isize)),
                Key::Down => self.scroll_by(SCROLL_LINES as isize),
                Key::Tab => self.start_tab_hold(cx),
                Key::Enter => self.open_focused_link(cx),
                Key::Other(codes::PAGEUP) => self.scroll_by(-(self.page_lines() as isize)),
                Key::Other(codes::PAGEDOWN) => self.scroll_by(self.page_lines() as isize),
                Key::Other(codes::HOME) => self.scroll_to(0),
                Key::Other(codes::END) => self.scroll_to(self.max_first()),
                _ => {}
            },
            View::Links => {
                self.link_list.set_len(self.article_links());
                if let Some(Action::Open(i)) = self.link_list.key(key) {
                    self.open_link(i, cx);
                }
            }
            View::Forms => {
                self.forms_list.set_len(self.article_forms());
                if let Some(Action::Open(i)) = self.forms_list.key(key) {
                    self.open_form(i);
                }
            }
            View::Form(fi) => {
                let fi = *fi;
                self.field_list.set_len(self.field_rows(fi));
                if let Some(Action::Open(i)) = self.field_list.key(key) {
                    self.edit_field_row(fi, i, cx);
                }
            }
            View::Bookmarks => {
                if key == Key::Delete {
                    self.remove_selected_bookmark(cx);
                } else {
                    self.bookmarks_list.set_len(self.bookmarks.len());
                    if let Some(Action::Open(i)) = self.bookmarks_list.key(key)
                        && let Some(entry) = self.bookmarks.get(i).cloned()
                    {
                        self.open_entry(entry, cx);
                    }
                }
            }
            View::History => {
                self.history_list.set_len(self.history_log.len());
                if let Some(Action::Open(i)) = self.history_list.key(key)
                    && let Some(entry) = self.history_log.get(i).cloned()
                {
                    self.open_entry(entry, cx);
                }
            }
            View::Images => {
                self.images_list.set_len(self.article_images());
                if let Some(Action::Open(i)) = self.images_list.key(key) {
                    self.start_image(i, cx);
                }
            }
            View::Videos => {
                self.videos_list.set_len(self.article_videos());
                if let Some(Action::Open(i)) = self.videos_list.key(key) {
                    self.open_video(i, cx);
                }
            }
            View::Image => {
                let zoomed = self.image_zoom > 0;
                match key {
                    Key::Left if zoomed => self.pan_by(PAN_STEP, 0),
                    Key::Right if zoomed => self.pan_by(-PAN_STEP, 0),
                    Key::Left => self.step_image(-1, cx),
                    Key::Right => self.step_image(1, cx),
                    Key::Up => self.pan_by(0, PAN_STEP),
                    Key::Down => self.pan_by(0, -PAN_STEP),
                    Key::Char('q') => self.pan_by(PAN_STEP, 0),
                    Key::Char('e') => self.pan_by(-PAN_STEP, 0),
                    _ => {}
                }
            }
            View::Downloads => {
                self.dl_list.set_len(self.downloads.len());
                if let Some(Action::Open(i)) = self.dl_list.key(key) {
                    self.open_download(i, cx);
                }
            }
            View::Loading => {}
        }
        self.sync_progress(cx);
    }

    fn back(&mut self, cx: &mut Cx) -> bool {
        self.stop_link_hold(cx);
        let out = match &self.view {
            View::Start => !self.go_back(),
            View::Loading => {
                self.cancel_nav(cx);
                false
            }
            View::Article => {
                self.article_focus_link = None;
                if !self.go_back() {
                    self.show_start();
                }
                false
            }
            View::Links
            | View::Forms
            | View::Form(_)
            | View::Bookmarks
            | View::History
            | View::Images
            | View::Image
            | View::Videos
            | View::Downloads
            | View::Error(_) => {
                if matches!(self.view, View::Image) && self.image_job.is_some() {
                    self.cancel_image_load(cx);
                } else {
                    self.go_back();
                }
                false
            }
        };
        self.sync_progress(cx);
        out
    }

    fn can_back(&self) -> bool {
        !matches!(self.view, View::Start) || !self.history.is_empty()
    }

    fn draw(&self, ui: &mut Ui) {
        match &self.view {
            View::Start => {
                ui.notice(
                    "globe",
                    None,
                    "No page open",
                    "Enter opens Address. Links to files save in Downloads.",
                    &[("Enter", "address")],
                );
            }
            View::Loading => {
                let label = if self.address.is_empty() {
                    "Opening the page".to_string()
                } else {
                    format!("Opening {}", host(&self.address))
                };
                ui.progress(&label, self.nav_percent(), self.phase);
                ui.keys(&[KeyHint::new("Esc", "cancel")]);
            }
            View::Article => self.draw_article(ui),
            View::Links => self.draw_links(ui),
            View::Forms => self.draw_forms(ui),
            View::Form(i) => self.draw_form(*i, ui),
            View::Bookmarks => self.draw_bookmarks(ui),
            View::History => self.draw_history(ui),
            View::Images => self.draw_images(ui),
            View::Image => self.draw_image(ui),
            View::Videos => self.draw_videos(ui),
            View::Downloads => self.draw_downloads(ui),
            View::Error(why) => {
                let note = if self.address.is_empty() {
                    why.clone()
                } else {
                    format!("{why}\n{}", self.address)
                };
                ui.notice(
                    "triangle-alert",
                    Some(Tone::Critical),
                    "Couldn't open the page",
                    &note,
                    &[("Enter", "address"), ("r", "retry"), ("Esc", "back")],
                );
            }
        }
    }

    fn picked(&mut self, pick: Pick, paths: Option<Vec<PathBuf>>, cx: &mut Cx) {
        let Some((want, action)) = self.picking else {
            return;
        };
        if want != pick {
            return;
        }
        self.picking = None;
        let Some(path) = paths.and_then(|mut p| {
            if p.is_empty() {
                None
            } else {
                Some(p.remove(0))
            }
        }) else {
            return;
        };
        match action {
            PickAction::Open => self.load_local(&path, cx),
            PickAction::Save => self.save_to(&path, cx),
            PickAction::SaveImage => self.save_image_to(&path, cx),
        }
        cx.redraw();
    }

    fn opened(&mut self, paths: &[PathBuf], cx: &mut Cx) {
        if let Some(p) = paths.last() {
            self.load_local(p, cx);
        }
    }

    fn uncovered(&mut self, cx: &mut Cx) {
        if matches!(self.view, View::Downloads) {
            self.reload_downloads();
        }
        self.sync_progress(cx);
    }

    fn job(&mut self, job: Job, event: JobEvent, cx: &mut Cx) {
        if self.orphan_jobs.iter().any(|(j, _)| *j == job) {
            if matches!(event, JobEvent::Done(_))
                && let Some(pos) = self.orphan_jobs.iter().position(|(j, _)| *j == job)
            {
                let (_, temp) = self.orphan_jobs.remove(pos);
                if let Some(p) = temp {
                    remove_job_file(&p);
                }
            }
            return;
        }
        if let Some(pos) = self.icon_jobs.iter().position(|j| j.id == job) {
            if let JobEvent::Done(code) = event {
                let j = self.icon_jobs.remove(pos);
                let bytes = if code == Some(0) {
                    read_capped(&j.temp, 1024 * 1024).ok()
                } else {
                    None
                };
                remove_job_file(&j.temp);
                if let Some(bytes) = bytes {
                    let mut changed = false;
                    if let Some(a) = self.article.as_mut() {
                        let indices: Vec<usize> = a
                            .doc
                            .media
                            .iter()
                            .enumerate()
                            .filter(|(_, m)| m.kind == MediaKind::Image && m.url == j.url)
                            .map(|(i, _)| i)
                            .collect();
                        for i in indices {
                            if let Ok(img) = decode_image(&bytes, 16, 16) {
                                a.inline_images[i] = Some(img);
                                changed = true;
                            }
                        }
                    }
                    if changed {
                        self.cache.put_image(&j.url, &bytes);
                        self.layout.replace(None);
                        cx.redraw();
                    }
                }
            }
            return;
        }
        if self.image_job.as_ref().is_some_and(|j| j.id == job) {
            if let JobEvent::Done(code) = event
                && let Some(j) = self.image_job.take()
            {
                self.finish_image(j, code, cx);
                self.sync_progress(cx);
            }
            return;
        }
        if self.nav_job.as_ref().is_some_and(|j| j.id == job) {
            match event {
                JobEvent::Line(l) => {
                    if let Some(j) = self.nav_job.as_mut() {
                        j.lines.push(l);
                    }
                }
                JobEvent::Done(code) => {
                    if let Some(j) = self.nav_job.take() {
                        self.finish_nav(j, code, cx);
                    }
                    self.sync_progress(cx);
                }
                _ => {}
            }
            return;
        }
        if self.dl_job.as_ref().is_some_and(|j| j.id == job) {
            match event {
                JobEvent::Line(l) => {
                    if let Some(j) = self.dl_job.as_mut() {
                        j.lines.push(l);
                    }
                }
                JobEvent::Done(code) => {
                    if let Some(j) = self.dl_job.take() {
                        self.finish_download(j, code, cx);
                    }
                    self.sync_progress(cx);
                }
                _ => {}
            }
        }
    }

    fn pointer(&mut self, e: &Pointer, cx: &mut Cx) -> bool {
        if matches!(self.view, View::Image) {
            match e.kind {
                PointerKind::Press if self.image.is_some() => {
                    self.image_drag = Some((e.x, e.y));
                    return true;
                }
                PointerKind::Move => {
                    if let Some((lx, ly)) = self.image_drag {
                        self.pan_by(e.x - lx, e.y - ly);
                        self.image_drag = Some((e.x, e.y));
                        return true;
                    }
                }
                PointerKind::Release | PointerKind::Cancel => {
                    self.image_drag = None;
                    return true;
                }
                PointerKind::Wheel(n) if n != 0 && self.image_source.is_some() => {
                    if n > 0 {
                        self.set_zoom(self.image_zoom.saturating_sub(1), cx);
                    } else {
                        self.set_zoom(self.image_zoom + 1, cx);
                    }
                    return true;
                }
                _ => {}
            }
            return false;
        }
        if matches!(self.view, View::Article) {
            match e.kind {
                PointerKind::Press => {
                    let hit = self
                        .link_rects
                        .borrow()
                        .iter()
                        .rev()
                        .find(|(r, _)| r.contains(e.x, e.y))
                        .map(|(_, id)| *id);
                    if let Some(target) = hit {
                        self.article_focus_link = Some(target);
                        self.activate_target(target, cx);
                        return true;
                    }
                }
                PointerKind::Wheel(n) => {
                    self.scroll_by(n as isize);
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    fn low_memory(&mut self, _: u8, _: &mut Cx) {
        self.layout.replace(None);
        if !matches!(self.view, View::Image) {
            self.image = None;
        }
    }

    fn timer(&mut self, timer: Timer, cx: &mut Cx) {
        if self.link_hold.as_ref().is_some_and(|h| h.timer == timer) {
            if !matches!(self.view, View::Article) {
                self.stop_link_hold(cx);
                return;
            }
            let fire = if let Some(hold) = self.link_hold.as_mut() {
                if hold.wait > 0 {
                    hold.wait -= 1;
                    false
                } else {
                    true
                }
            } else {
                false
            };
            if fire {
                self.focus_link(1);
                cx.redraw();
            }
        }
        if self.progress_timer == Some(timer) {
            if self.nav_job.is_none() && self.image_job.is_none() && self.dl_job.is_none() {
                cx.cancel(timer);
                self.progress_timer = None;
                return;
            }
            self.phase = self.phase.wrapping_add(8);
            self.refresh_progress();
            cx.redraw();
        }
    }

    fn stop(&mut self, cx: &mut Cx) {
        self.stop_link_hold(cx);
        if let Some(t) = self.progress_timer.take() {
            cx.cancel(t);
        }
        if let Some(j) = self.nav_job.take() {
            remove_job_file(&j.temp);
        }
        if let Some(j) = self.dl_job.take() {
            remove_job_file(&j.temp);
        }
        if let Some(j) = self.image_job.take() {
            remove_job_file(&j.temp);
        }
        for j in self.icon_jobs.drain(..) {
            remove_job_file(&j.temp);
        }
        for (_, temp) in self.orphan_jobs.drain(..) {
            if let Some(p) = temp {
                remove_job_file(&p);
            }
        }
        self.clear_image();
    }
}

/// What the Address dialog opens: a web address or a DuckDuckGo HTML search
/// when the user typed ordinary words.
fn typed_destination(input: &str) -> Result<String, crate::url::AddressError> {
    let text = input.trim();
    if text.is_empty() {
        return Err(crate::url::AddressError::Empty);
    }
    if looks_like_address(text) {
        return normalize_input(text);
    }
    let query = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if query.is_empty() {
        return Err(crate::url::AddressError::Empty);
    }
    Ok(format!("{DDG_HTML}?q={}", encode_form(&query)))
}

fn looks_like_address(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return true;
    }
    if lower.contains("://") {
        return true;
    }
    if text.chars().any(char::is_whitespace) {
        return false;
    }
    let hostport = text.split(['/', '?', '#']).next().unwrap_or(text);
    if hostport.is_empty() || hostport.starts_with('.') || hostport.ends_with('.') {
        return false;
    }
    let hostport = hostport
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(hostport);
    if hostport.starts_with('[') {
        return true;
    }
    let host = hostport.split(':').next().unwrap_or(hostport);
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let Some((head, tld)) = host.rsplit_once('.') else {
        return false;
    };
    if head.is_empty() || tld.is_empty() {
        return false;
    }
    if tld.chars().all(|c| c.is_ascii_digit()) {
        let parts: Vec<&str> = host.split('.').collect();
        return parts.len() == 4 && parts.iter().all(|p| p.parse::<u8>().is_ok());
    }
    tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())
}

/// A web address on the clipboard: the whole text, or the first URL-looking
/// token in a sentence. Plain words are not turned into hosts.
fn clipboard_url(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if !text.chars().any(char::is_whitespace) {
        return candidate_url(text);
    }
    for token in text.split_whitespace() {
        if token.starts_with("http://") || token.starts_with("https://") {
            return candidate_url(token);
        }
    }
    None
}

fn candidate_url(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let trimmed = raw.trim_matches(|c: char| {
        matches!(
            c,
            '<' | '>' | '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';'
        )
    });
    let trimmed = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.trim_end_matches(['.', '!', '?', ':'])
    } else {
        trimmed.trim_end_matches('.')
    };
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return normalize_input(trimmed).ok();
    }
    // A bare host needs a dot and a plausible alphabetic TLD; "3.14" or
    // "notes.txt" are not addresses by themselves.
    if !trimmed.contains('.') || trimmed.starts_with('.') || trimmed.contains(char::is_control) {
        return None;
    }
    let host_part = trimmed.split(['/', '?', '#']).next().unwrap_or(trimmed);
    let host_no_port = host_part.split(':').next().unwrap_or(host_part);
    let tld = host_no_port
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    const FILES: [&str; 28] = [
        "txt", "md", "markdown", "html", "htm", "xhtml", "pdf", "png", "jpg", "jpeg", "gif",
        "webp", "svg", "mp3", "mp4", "zip", "tar", "gz", "deb", "apk", "doc", "docx", "xls",
        "xlsx", "csv", "json", "xml", "rs",
    ];
    if tld.len() < 2
        || !tld.chars().all(|c| c.is_ascii_alphabetic())
        || FILES.contains(&tld.as_str())
    {
        return None;
    }
    normalize_input(trimmed).ok()
}

fn image_meta_text(info: Option<ImageInfo>, w: i32, h: i32, alpha: bool) -> String {
    let (format, width, height) = match info {
        Some(info) => (info.format, info.width, info.height),
        None => ("Image", w.max(0) as u32, h.max(0) as u32),
    };
    if alpha {
        format!("{format} {width}x{height} alpha")
    } else {
        format!("{format} {width}x{height}")
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn entry_value(host: &str, at: Option<u64>) -> String {
    match at {
        Some(at) => {
            let local = gh0st_app::rt::local_at(at as i64);
            format!("{host} {:02}.{:02}", local.day, local.month + 1)
        }
        None => host.to_string(),
    }
}

fn is_ico_url(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.to_ascii_lowercase().ends_with(".ico")
}

fn add_content_images(images: &mut Vec<ImageRef>, doc: &Doc) {
    for m in &doc.media {
        if m.kind == MediaKind::Image && !images.iter().any(|i| i.url == m.url) {
            images.push(ImageRef {
                url: m.url.clone(),
                alt: m.label.clone(),
                link: m.link.clone(),
            });
        }
    }
}

struct SearchPrompt {
    engine: &'static str,
    query: Option<String>,
    ddg_url: String,
}

const DDG_HTML: &str = "https://html.duckduckgo.com/html/";

/// DuckDuckGo HTML result links go through `/l/?uddg=...`, which answers
/// with a tiny JavaScript and meta-refresh page. Open the real result URL
/// directly instead.
fn unwrap_search_redirect(url: &str) -> Option<String> {
    let h = host(url);
    if h != "duckduckgo.com" && !h.ends_with(".duckduckgo.com") {
        return None;
    }
    if !url_path(url).starts_with("/l") {
        return None;
    }
    let target = url_query(url, &["uddg"])?;
    let target = target.trim();
    if target.starts_with("http://") || target.starts_with("https://") {
        Some(target.to_string())
    } else {
        None
    }
}

fn search_prompt(url: &str, post: Option<&str>) -> Option<SearchPrompt> {
    let h = host(url);
    let engine = search_engine_name(&h)?;
    let path = url_path(url);
    if !search_page_path(engine, path) {
        return None;
    }
    let keys = engine_query_keys(engine);
    let query = url_query(url, keys).or_else(|| post.and_then(|body| form_query(body, keys)));
    let ddg_url = match query.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        Some(q) => format!("{DDG_HTML}?q={}", encode_form(q)),
        None => DDG_HTML.to_string(),
    };
    Some(SearchPrompt {
        engine,
        query,
        ddg_url,
    })
}

fn search_engine_name(host: &str) -> Option<&'static str> {
    let h = host.to_ascii_lowercase();
    if h == "google.com" || h.starts_with("www.google.") || h.starts_with("google.") {
        Some("Google")
    } else if h == "bing.com" || h.ends_with(".bing.com") {
        Some("Bing")
    } else if h == "search.brave.com" || h == "www.search.brave.com" {
        Some("Brave Search")
    } else if h == "startpage.com" || h.ends_with(".startpage.com") {
        Some("Startpage")
    } else if h == "ecosia.org" || h.ends_with(".ecosia.org") {
        Some("Ecosia")
    } else if h == "mojeek.com" || h.ends_with(".mojeek.com") {
        Some("Mojeek")
    } else if h == "yandex.com" || h.starts_with("www.yandex.") || h.starts_with("yandex.") {
        Some("Yandex")
    } else if h == "search.yahoo.com" {
        Some("Yahoo")
    } else {
        None
    }
}

fn search_page_path(engine: &str, path: &str) -> bool {
    let root_or_search = path.is_empty() || path == "/" || matches!(path, "/search" | "/search/");
    match engine {
        "Brave Search" => matches!(path, "/search" | "/search/"),
        "Startpage" => matches!(
            path,
            "/sp/search" | "/sp/search/" | "/do/search" | "/do/search/" | "/"
        ),
        "Ecosia" | "Mojeek" => matches!(path, "/search" | "/search/" | "/"),
        "Yahoo" => matches!(path, "/search" | "/search/" | "/"),
        _ => root_or_search,
    }
}

fn engine_query_keys(engine: &str) -> &'static [&'static str] {
    match engine {
        "Startpage" => &["q", "query"],
        "Yandex" => &["text", "q"],
        "Yahoo" => &["p", "q"],
        _ => &["q"],
    }
}

fn url_path(url: &str) -> &str {
    let Some(i) = url.find("://") else {
        return "";
    };
    let rest = &url[i + 3..];
    let Some(slash) = rest.find('/') else {
        return "/";
    };
    let path = &rest[slash..];
    path.split(['?', '#']).next().unwrap_or("/")
}

fn url_query(url: &str, keys: &[&str]) -> Option<String> {
    let query = url.split_once('?')?.1.split('#').next()?;
    query_value(query, keys)
}

fn form_query(body: &str, keys: &[&str]) -> Option<String> {
    query_value(body, keys)
}

fn query_value(query: &str, keys: &[&str]) -> Option<String> {
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if keys.contains(&key) {
            let value = decode_query(value);
            if !value.trim().is_empty() {
                return Some(value);
            }
        }
    }
    None
}

fn decode_query(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0usize;
    while i < b.len() {
        match b[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < b.len() => {
                let hi = (b[i + 1] as char).to_digit(16);
                let lo = (b[i + 2] as char).to_digit(16);
                if let (Some(hi), Some(lo)) = (hi, lo) {
                    out.push((hi * 16 + lo) as u8);
                    i += 3;
                } else {
                    out.push(b[i]);
                    i += 1;
                }
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn short_query(query: &str) -> String {
    let clean = query.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() > 48 {
        format!("{}...", clean.chars().take(45).collect::<String>())
    } else {
        clean
    }
}

fn clean_title_text(s: &str) -> Option<String> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() { None } else { Some(t) }
}

/// Google Search answers non-JavaScript clients with a shell that never
/// shows results; say so instead of rendering its empty page.
fn google_needs_js(html: &str, url: &str) -> bool {
    let h = host(url);
    (h == "google.com" || h.ends_with(".google.com"))
        && (html.contains("enablejs") || html.contains("httpservice/retry/enablejs"))
}

fn origin_of(url: &str) -> Option<String> {
    let i = url.find("://")?;
    let rest = &url[i + 3..];
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    Some(format!("{}://{}", &url[..i], &rest[..end]))
}

fn content_width(t: &Theme) -> i32 {
    (t.m.width - 2 * (t.m.margin + 3) - t.m.scrollbar_w).max(40)
}

fn read_capped(path: &Path, max: usize) -> Result<Vec<u8>, String> {
    let f = fs::File::open(path).map_err(|e| format!("Couldn't open the file: {e}"))?;
    let mut buf = Vec::new();
    f.take(max as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Couldn't read the file: {e}"))?;
    if buf.len() > max {
        return Err("The file is too large to read.".into());
    }
    Ok(buf)
}

fn looks_like_html(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(1024)];
    let s = String::from_utf8_lossy(head).to_ascii_lowercase();
    let s = s.trim_start();
    s.starts_with("<!doctype html")
        || s.starts_with("<html")
        || s.contains("<body")
        || s.contains("<article")
}

/// True when the answer is Cloudflare's browser challenge rather than the page.
fn cloudflare_challenge(temp: &Path, headers: &Path) -> bool {
    if let Ok(h) = fs::read(headers)
        && String::from_utf8_lossy(&h)
            .to_ascii_lowercase()
            .contains("cf-mitigated: challenge")
    {
        return true;
    }
    let Ok(b) = fs::read(temp) else {
        return false;
    };
    let head = String::from_utf8_lossy(&b[..b.len().min(4096)]).to_ascii_lowercase();
    head.contains("just a moment...") || head.contains("challenges.cloudflare.com")
}

/// Curl exit codes that mean the network could not carry the request, rather
/// than the server answering with an error page.
fn network_error(code: Option<i32>) -> bool {
    matches!(code, Some(5 | 6 | 7 | 28 | 35 | 52 | 55 | 56))
}

fn curl_error(lines: &[String], code: Option<i32>, status: Option<u32>) -> String {
    if let Some(s) = status
        && s >= 400
    {
        return format!("The site answered with error {s}.");
    }
    for l in lines.iter().rev() {
        let lower = l.to_ascii_lowercase();
        if lower.contains("could not resolve") || lower.contains("name or service not known") {
            return "Couldn't find that site. Check the address.".into();
        }
        if lower.contains("timed out") || lower.contains("timeout") {
            return "The site took too long to answer.".into();
        }
        if lower.contains("connection refused") || lower.contains("failed to connect") {
            return "Couldn't connect to that site.".into();
        }
        if lower.contains("ssl") || lower.contains("certificate") {
            return "The site's secure connection failed.".into();
        }
        if lower.contains("too large") || lower.contains("maximum file size") {
            return "The page is too large to read.".into();
        }
        if let Some((_, msg)) = l.split_once("curl:") {
            let m = msg.trim();
            if let Some((_, after)) = m.split_once("returned error: ") {
                return format!("The site answered with error {}.", after.trim());
            }
            if !m.is_empty() {
                return format!("Couldn't open the page ({m}).");
            }
        }
    }
    if code.is_none() {
        "Couldn't start curl. Is it installed?".into()
    } else {
        "Couldn't open the page.".into()
    }
}

fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to)?;
    let _ = fs::remove_file(from);
    Ok(())
}

fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let name = name.trim_matches('.').trim();
    let name = if name.is_empty() { "download" } else { name };
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for n in 1..10_000 {
        let candidate = dir.join(format!("{stem} ({n}){ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}-{}", std::process::id()))
}

fn header_path(temp: &Path) -> PathBuf {
    temp.with_extension("hdr")
}

fn remove_job_file(temp: &Path) {
    let _ = fs::remove_file(temp);
    let _ = fs::remove_file(header_path(temp));
}

fn file_len(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// The final response's Content-Length from curl's header dump, or 0.
fn content_length(headers: &Path) -> u64 {
    let Ok(text) = fs::read_to_string(headers) else {
        return 0;
    };
    let mut total = 0u64;
    for line in text.lines() {
        let t = line.trim_end();
        if t.starts_with("HTTP/") {
            total = 0;
            continue;
        }
        let Some((key, value)) = t.split_once(':') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("content-length")
            && let Ok(n) = value.trim().parse::<u64>()
        {
            total = n;
        }
    }
    total
}

fn response_headers(headers: &Path) -> ResponseHeaders {
    let Ok(text) = fs::read_to_string(headers) else {
        return ResponseHeaders::default();
    };
    let mut out = ResponseHeaders::default();
    for line in text.lines() {
        let t = line.trim_end_matches('\r');
        if t.starts_with("HTTP/") {
            out = ResponseHeaders::default();
            continue;
        }
        let Some((key, value)) = t.split_once(':') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        match key.as_str() {
            "content-type" => out.ctype = value.to_ascii_lowercase(),
            "content-disposition" => {
                if let Some(name) = disposition_filename(value) {
                    out.filename = Some(name);
                }
                if value
                    .split(';')
                    .next()
                    .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("attachment"))
                {
                    out.attachment = true;
                }
            }
            _ => {}
        }
    }
    out
}

fn read_head(path: &Path, max: usize) -> Vec<u8> {
    let Ok(mut f) = fs::File::open(path) else {
        return Vec::new();
    };
    let mut buf = vec![0u8; max];
    match f.read(&mut buf) {
        Ok(n) => {
            buf.truncate(n);
            buf
        }
        Err(_) => Vec::new(),
    }
}

fn mime_extension(ctype: &str) -> Option<&'static str> {
    let base = ctype.split(';').next()?.trim().to_ascii_lowercase();
    match base.as_str() {
        "application/x-bittorrent" | "application/bittorrent" => Some("torrent"),
        "application/pdf" => Some("pdf"),
        "application/epub+zip" => Some("epub"),
        "application/zip" | "application/x-zip-compressed" => Some("zip"),
        "application/gzip" | "application/x-gzip" => Some("gz"),
        "application/x-tar" => Some("tar"),
        "application/x-bzip2" => Some("bz2"),
        "application/x-xz" => Some("xz"),
        "application/x-7z-compressed" => Some("7z"),
        "application/vnd.rar" | "application/x-rar-compressed" => Some("rar"),
        "application/x-msdownload"
        | "application/vnd.microsoft.portable-executable"
        | "application/x-dosexec" => Some("exe"),
        "application/vnd.debian.binary-package" | "application/x-debian-package" => Some("deb"),
        "application/vnd.android.package-archive" => Some("apk"),
        "application/java-archive" | "application/x-java-archive" => Some("jar"),
        "application/x-rpm" => Some("rpm"),
        "application/x-apple-diskimage" => Some("dmg"),
        "application/wasm" => Some("wasm"),
        "application/msword" => Some("doc"),
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => Some("docx"),
        "application/vnd.ms-excel" => Some("xls"),
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => Some("xlsx"),
        "application/vnd.ms-powerpoint" => Some("ppt"),
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => Some("pptx"),
        "application/vnd.oasis.opendocument.text" => Some("odt"),
        "application/vnd.oasis.opendocument.spreadsheet" => Some("ods"),
        "application/vnd.oasis.opendocument.presentation" => Some("odp"),
        "application/rtf" | "text/rtf" => Some("rtf"),
        "application/json" => Some("json"),
        "application/xml" | "text/xml" => Some("xml"),
        "application/javascript" | "text/javascript" => Some("js"),
        "text/html" => Some("html"),
        "text/plain" => Some("txt"),
        "text/csv" => Some("csv"),
        "text/css" => Some("css"),
        "text/markdown" => Some("md"),
        "image/png" => Some("png"),
        "image/jpeg" => Some("jpg"),
        "image/webp" => Some("webp"),
        "image/gif" => Some("gif"),
        "image/bmp" => Some("bmp"),
        "image/svg+xml" => Some("svg"),
        "image/tiff" => Some("tiff"),
        "image/heic" => Some("heic"),
        "image/avif" => Some("avif"),
        "image/x-icon" | "image/vnd.microsoft.icon" => Some("ico"),
        "audio/mpeg" => Some("mp3"),
        "audio/flac" => Some("flac"),
        "audio/ogg" => Some("ogg"),
        "audio/opus" => Some("opus"),
        "audio/wav" | "audio/x-wav" => Some("wav"),
        "audio/mp4" | "audio/x-m4a" => Some("m4a"),
        "audio/aac" => Some("aac"),
        "video/mp4" => Some("mp4"),
        "video/webm" => Some("webm"),
        "video/x-matroska" => Some("mkv"),
        "video/quicktime" => Some("mov"),
        "video/x-msvideo" | "video/vnd.avi" => Some("avi"),
        "video/mpeg" => Some("mpg"),
        "video/x-flv" => Some("flv"),
        "video/3gpp" => Some("3gp"),
        "font/ttf" | "application/x-font-ttf" => Some("ttf"),
        "font/otf" | "application/x-font-opentype" => Some("otf"),
        "font/woff" => Some("woff"),
        "font/woff2" => Some("woff2"),
        _ => None,
    }
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

fn zip_extension(head: &[u8]) -> &'static str {
    if contains_bytes(head, b"AndroidManifest.xml") {
        "apk"
    } else if contains_bytes(head, b"application/epub+zip") {
        "epub"
    } else if contains_bytes(head, b"application/vnd.oasis.opendocument.text") {
        "odt"
    } else if contains_bytes(head, b"application/vnd.oasis.opendocument.spreadsheet") {
        "ods"
    } else if contains_bytes(head, b"application/vnd.oasis.opendocument.presentation") {
        "odp"
    } else if contains_bytes(head, b"word/") {
        "docx"
    } else if contains_bytes(head, b"xl/") {
        "xlsx"
    } else if contains_bytes(head, b"ppt/") {
        "pptx"
    } else if contains_bytes(head, b"META-INF/MANIFEST.MF") {
        "jar"
    } else {
        "zip"
    }
}

fn sniff_extension(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"%PDF-") {
        return Some("pdf");
    }
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("png");
    }
    if head.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some("jpg");
    }
    if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        return Some("gif");
    }
    if head.len() >= 12 && &head[..4] == b"RIFF" {
        return match &head[8..12] {
            b"WEBP" => Some("webp"),
            b"WAVE" => Some("wav"),
            b"AVI " => Some("avi"),
            _ => None,
        };
    }
    if head.starts_with(b"\x1f\x8b") {
        return Some("gz");
    }
    if head.starts_with(b"BZh") {
        return Some("bz2");
    }
    if head.starts_with(b"\xfd7zXZ\x00") {
        return Some("xz");
    }
    if head.starts_with(b"7z\xbc\xaf\x27\x1c") {
        return Some("7z");
    }
    if head.starts_with(b"Rar!\x1a\x07") {
        return Some("rar");
    }
    if head.len() > 262 && &head[257..262] == b"ustar" {
        return Some("tar");
    }
    if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
        return Some(zip_extension(head));
    }
    if head.starts_with(b"d") && contains_bytes(&head[..head.len().min(1024)], b"8:announce") {
        return Some("torrent");
    }
    if head.starts_with(b"OggS") {
        return Some("ogg");
    }
    if head.starts_with(b"fLaC") {
        return Some("flac");
    }
    if head.starts_with(b"ID3") || (head.len() >= 2 && head[0] == 0xff && (head[1] & 0xe0) == 0xe0)
    {
        return Some("mp3");
    }
    if head.starts_with(b"\x00\x00\x01\x00") || head.starts_with(b"\x00\x00\x02\x00") {
        return Some("ico");
    }
    if head.starts_with(b"MZ") {
        return Some("exe");
    }
    if head.starts_with(b"{\\rtf") {
        return Some("rtf");
    }
    if head.starts_with(b"SQLite format 3\0") {
        return Some("sqlite");
    }
    None
}

fn is_page_extension(ext: &str) -> bool {
    matches!(
        ext,
        "html"
            | "htm"
            | "xhtml"
            | "shtml"
            | "php"
            | "php3"
            | "php4"
            | "php5"
            | "phtml"
            | "asp"
            | "aspx"
            | "ashx"
            | "asmx"
            | "jsp"
            | "jspx"
            | "cfm"
            | "cgi"
            | "do"
            | "action"
            | "pl"
            | "py"
            | "rb"
    )
}

fn with_extension(name: String, ext: Option<&str>) -> String {
    let Some(ext) = ext else {
        return name;
    };
    let lower = name.to_ascii_lowercase();
    if let Some(i) = lower.rfind('.') {
        let existing = &lower[i + 1..];
        if !existing.is_empty() {
            if existing == ext {
                return name;
            }
            if is_page_extension(existing) {
                return format!("{}.{ext}", &name[..i]);
            }
            return name;
        }
    }
    format!("{name}.{ext}")
}

fn download_filename(
    disposition_name: Option<&str>,
    final_url: &str,
    ctype: &str,
    path: &Path,
) -> String {
    let base = disposition_name
        .map(str::to_string)
        .unwrap_or_else(|| download_name(final_url));
    let sniffed = (mime_extension(ctype).is_none() || truthy_binary_type(ctype))
        .then(|| sniff_extension(&read_head(path, 4096)))
        .flatten();
    let ext = mime_extension(ctype).or(sniffed);
    with_extension(base, ext)
}

fn truthy_binary_type(ctype: &str) -> bool {
    let base = ctype.split(';').next().unwrap_or("").trim();
    base.is_empty()
        || base == "application/octet-stream"
        || base == "binary/octet-stream"
        || base == "application/download"
        || base == "application/force-download"
        || base == "application/unknown"
}

fn percent_of(size: u64, total: u64) -> Option<u8> {
    size.min(total)
        .saturating_mul(100)
        .checked_div(total)
        .map(|p| p.min(100) as u8)
}

fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn icon_for(name: &str) -> &'static str {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "heic" | "avif" => "file-image",
        "mp4" | "mkv" | "webm" | "mov" | "avi" => "file-video",
        "mp3" | "flac" | "ogg" | "wav" | "m4a" | "opus" => "file-music",
        "zip" | "tar" | "gz" | "xz" | "7z" | "rar" | "deb" | "apk" | "jar" => "file-archive",
        "torrent" => "download",
        _ => "file-text",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_headers_name_torrent_downloads() {
        let dir = std::env::temp_dir().join(format!("cpz-web-reader-disp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("d.hdr");
        fs::write(
            &file,
            "HTTP/2 302 \r\ncontent-type: text/html\r\n\r\nHTTP/2 200 \r\ncontent-type: application/x-bittorrent\r\ncontent-disposition: attachment; filename=\"Film 2160p.torrent\"\r\n\r\n",
        )
        .unwrap();
        let headers = response_headers(&file);
        assert!(headers.attachment);
        assert_eq!(headers.ctype, "application/x-bittorrent");
        assert_eq!(headers.filename.as_deref(), Some("Film 2160p.torrent"));
        let body = dir.join("body");
        fs::write(&body, b"d8:announce31:https://example.com/announce").unwrap();
        assert_eq!(
            download_filename(
                headers.filename.as_deref(),
                "https://toloka.to/download.php?id=1",
                &headers.ctype,
                &body
            ),
            "Film 2160p.torrent"
        );
        assert_eq!(
            download_filename(
                None,
                "https://toloka.to/download.php?id=1",
                "application/x-bittorrent",
                &body
            ),
            "download.torrent"
        );
        assert_eq!(
            download_filename(
                None,
                "https://example.com/download.php?id=1",
                "application/octet-stream",
                &body
            ),
            "download.torrent",
            "generic MIME type still sniffs the torrent body"
        );
        fs::write(&body, b"%PDF-1.7\n").unwrap();
        assert_eq!(
            download_filename(
                None,
                "https://example.com/get.php?id=1",
                "application/octet-stream",
                &body
            ),
            "get.pdf"
        );
        fs::write(&body, b"PK\x03\x04word/document.xml").unwrap();
        assert_eq!(
            download_filename(
                None,
                "https://example.com/download.php?id=1",
                "application/octet-stream",
                &body
            ),
            "download.docx"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn formats_sizes_and_icons() {
        assert_eq!(format_size(500), "500 B");
        assert_eq!(format_size(2048), "2 KB");
        assert_eq!(format_size(2 * 1024 * 1024), "2.0 MB");
        assert_eq!(icon_for("a.pdf"), "file-text");
        assert_eq!(icon_for("a.JPG"), "file-image");
        assert_eq!(icon_for("a.tar.gz"), "file-archive");
        assert_eq!(icon_for("a.torrent"), "download");
        assert_eq!(mime_extension("application/epub+zip"), Some("epub"));
        assert_eq!(
            mime_extension("application/vnd.android.package-archive; x=1"),
            Some("apk")
        );
        assert_eq!(mime_extension("video/x-matroska"), Some("mkv"));
        assert_eq!(mime_extension("text/csv"), Some("csv"));
    }

    #[test]
    fn recognizes_cloudflare_challenges() {
        let dir = std::env::temp_dir().join(format!("cpz-web-reader-cf-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let body = dir.join("body");
        let headers = dir.join("body.hdr");
        fs::write(&body, "<title>Just a moment...</title>").unwrap();
        fs::write(&headers, "").unwrap();
        assert!(cloudflare_challenge(&body, &headers));
        fs::write(&body, "<h1>Real page</h1>").unwrap();
        fs::write(&headers, "HTTP/2 403\r\nCF-Mitigated: challenge\r\n").unwrap();
        assert!(cloudflare_challenge(&body, &headers));
        fs::write(&headers, "HTTP/2 403\r\nServer: nginx\r\n").unwrap();
        assert!(!cloudflare_challenge(&body, &headers));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_content_length_and_percentages() {
        let dir =
            std::env::temp_dir().join(format!("cpz-web-reader-headers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("h.hdr");
        fs::write(
            &file,
            "HTTP/1.1 302 Found\r\nContent-Length: 999\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 200\r\n",
        )
        .unwrap();
        assert_eq!(content_length(&file), 200);
        assert_eq!(percent_of(50, 200), Some(25));
        assert_eq!(percent_of(250, 200), Some(100));
        assert_eq!(percent_of(10, 0), None);
        fs::write(&file, "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n").unwrap();
        assert_eq!(content_length(&file), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn offline_cache_falls_back_only_for_network_errors() {
        assert!(network_error(Some(6)));
        assert!(network_error(Some(7)));
        assert!(network_error(Some(28)));
        assert!(!network_error(Some(0)));
        assert!(!network_error(Some(60)));
        assert!(!network_error(None));
    }

    #[test]
    fn duckduckgo_result_redirects_are_unwrapped() {
        let url = "https://duckduckgo.com/l/?uddg=https%3A%2F%2Fnews.ycombinator.com%2F&rut=abc";
        assert_eq!(
            unwrap_search_redirect(url).as_deref(),
            Some("https://news.ycombinator.com/")
        );
        assert!(unwrap_search_redirect("https://news.ycombinator.com/").is_none());
        assert!(unwrap_search_redirect("https://example.com/l/?uddg=https%3A%2F%2Fx").is_none());
    }

    #[test]
    fn text_size_setting_changes_reading_metrics() {
        let mut w = WebReader::with_home(std::env::temp_dir());
        w.theme = Theme::default();
        let normal = w.reading_theme().m.text_h;
        w.text_size = 0;
        assert!(w.reading_theme().m.text_h < normal);
        w.text_size = 2;
        assert!(w.reading_theme().m.text_h > normal);
    }

    #[test]
    fn address_accepts_urls_and_searches_words() {
        assert_eq!(
            typed_destination("example.com/a").unwrap(),
            "https://example.com/a"
        );
        assert_eq!(
            typed_destination("192.168.1.10").unwrap(),
            "https://192.168.1.10"
        );
        assert_eq!(
            typed_destination("cardputer zero").unwrap(),
            "https://html.duckduckgo.com/html/?q=cardputer+zero"
        );
        assert_eq!(
            typed_destination("rust").unwrap(),
            "https://html.duckduckgo.com/html/?q=rust"
        );
        assert_eq!(
            typed_destination("https://example.com").unwrap(),
            "https://example.com"
        );
        assert!(typed_destination("ftp://example.com").is_err());
        assert!(typed_destination("   ").is_err());
    }

    #[test]
    fn known_search_engines_offer_duckduckgo_html() {
        let cases = [
            (
                "https://www.google.com/search?q=rust+lang&hl=uk",
                "Google",
                "rust lang",
                "https://html.duckduckgo.com/html/?q=rust+lang",
            ),
            (
                "https://google.co.uk/search?q=rust%20lang",
                "Google",
                "rust lang",
                "https://html.duckduckgo.com/html/?q=rust+lang",
            ),
            (
                "https://www.bing.com/search?q=cardputerzero",
                "Bing",
                "cardputerzero",
                "https://html.duckduckgo.com/html/?q=cardputerzero",
            ),
            (
                "https://search.brave.com/search?q=rust",
                "Brave Search",
                "rust",
                "https://html.duckduckgo.com/html/?q=rust",
            ),
            (
                "https://www.startpage.com/sp/search?query=rust",
                "Startpage",
                "rust",
                "https://html.duckduckgo.com/html/?q=rust",
            ),
            (
                "https://www.ecosia.org/search?q=rust",
                "Ecosia",
                "rust",
                "https://html.duckduckgo.com/html/?q=rust",
            ),
            (
                "https://www.mojeek.com/search?q=rust",
                "Mojeek",
                "rust",
                "https://html.duckduckgo.com/html/?q=rust",
            ),
            (
                "https://yandex.com/search/?text=rust",
                "Yandex",
                "rust",
                "https://html.duckduckgo.com/html/?q=rust",
            ),
            (
                "https://search.yahoo.com/search?p=rust",
                "Yahoo",
                "rust",
                "https://html.duckduckgo.com/html/?q=rust",
            ),
        ];
        for (url, engine, query, ddg) in cases {
            let p = search_prompt(url, None).unwrap_or_else(|| panic!("no prompt for {url}"));
            assert_eq!(p.engine, engine);
            assert_eq!(p.query.as_deref(), Some(query));
            assert_eq!(p.ddg_url, ddg);
        }
        let p = search_prompt("https://www.google.com/search", Some("q=hello+world"))
            .expect("post search form");
        assert_eq!(p.query.as_deref(), Some("hello world"));
        assert_eq!(p.ddg_url, "https://html.duckduckgo.com/html/?q=hello+world");
        let p = search_prompt("https://www.google.com/", None).expect("search home");
        assert_eq!(p.ddg_url, "https://html.duckduckgo.com/html/");
        assert!(search_prompt("https://news.google.com/read/CBMi", None).is_none());
        assert!(search_prompt("https://html.duckduckgo.com/html/?q=rust", None).is_none());
        assert!(search_prompt("https://example.com/search?q=rust", None).is_none());
    }

    #[test]
    fn clipboard_urls_are_recognized() {
        assert_eq!(
            clipboard_url("  https://example.com/a?b=1  ").as_deref(),
            Some("https://example.com/a?b=1")
        );
        assert_eq!(
            clipboard_url("see https://example.com/x.").as_deref(),
            Some("https://example.com/x")
        );
        assert_eq!(
            clipboard_url("example.com/page").as_deref(),
            Some("https://example.com/page")
        );
        assert_eq!(clipboard_url("just some words"), None);
        assert_eq!(clipboard_url("3.14"), None);
        assert_eq!(clipboard_url("notes.txt"), None);
    }

    #[test]
    fn unique_names_count_up() {
        let dir =
            std::env::temp_dir().join(format!("cpz-web-reader-unique-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let a = unique_path(&dir, "report.pdf");
        assert_eq!(a.file_name().unwrap(), "report.pdf");
        fs::write(&a, b"x").unwrap();
        let b = unique_path(&dir, "report.pdf");
        assert_eq!(b.file_name().unwrap(), "report (1).pdf");
        let _ = fs::remove_dir_all(&dir);
    }
}
