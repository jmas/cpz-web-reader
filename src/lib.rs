//! Web Reader: reads web pages as clean text on the CardputerZero panel.
//!
//! Pages are fetched with curl, stripped to their readable content and
//! converted to a small Markdown subset. Links to files are saved in
//! `~/Downloads` and can be opened from the Downloads page.

pub mod app;
pub mod cache;
pub mod forms;
pub mod google_news;
pub mod html;
pub mod images;
pub mod layout;
pub mod markdown;
pub mod url;
pub mod videos;
