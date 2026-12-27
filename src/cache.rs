//! A small fixed-size disk cache for fetched pages and images.
//!
//! Entries are keyed by URL and evicted least-recently-used first once the
//! folder reaches its byte budget. Reads touch the entry so recently opened
//! pages and shown images stay.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Fixed budget shared by cached pages and images.
pub const BUDGET: u64 = 32 * 1024 * 1024;

pub struct DiskCache {
    dir: PathBuf,
    budget: u64,
}

impl DiskCache {
    pub fn new(home: &Path) -> DiskCache {
        DiskCache::with_budget(home.join(".cache/cpz-web-reader/cache"), BUDGET)
    }

    pub fn with_budget(dir: PathBuf, budget: u64) -> DiskCache {
        DiskCache { dir, budget }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Bytes currently stored in the cache folder.
    pub fn size(&self) -> u64 {
        let Ok(rd) = fs::read_dir(&self.dir) else {
            return 0;
        };
        rd.flatten()
            .filter_map(|e| e.metadata().ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .sum()
    }

    /// Removes every cached page and image.
    pub fn clear(&self) {
        let _ = fs::remove_dir_all(&self.dir);
    }

    pub fn get_page(&self, url: &str) -> Option<(String, String, Vec<u8>)> {
        let base = self.entry(url, "page");
        let meta_path = base.with_extension("meta");
        let page_path = base.with_extension("page");
        let meta = fs::read_to_string(&meta_path).ok()?;
        let (final_url, ctype) = meta.split_once('\t')?;
        let bytes = fs::read(&page_path).ok()?;
        touch(&page_path);
        touch(&meta_path);
        Some((final_url.to_string(), ctype.to_string(), bytes))
    }

    pub fn put_page(&self, url: &str, final_url: &str, ctype: &str, bytes: &[u8]) {
        if bytes.len() as u64 > self.budget {
            return;
        }
        let base = self.entry(url, "page");
        if fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let meta = format!("{}\t{}", clean(final_url), clean(ctype));
        if fs::write(base.with_extension("meta"), meta).is_err() {
            return;
        }
        if fs::write(base.with_extension("page"), bytes).is_err() {
            let _ = fs::remove_file(base.with_extension("meta"));
            return;
        }
        self.evict();
    }

    pub fn get_image(&self, url: &str) -> Option<Vec<u8>> {
        let path = self.entry(url, "img").with_extension("img");
        let bytes = fs::read(&path).ok()?;
        touch(&path);
        Some(bytes)
    }

    pub fn put_image(&self, url: &str, bytes: &[u8]) {
        if bytes.len() as u64 > self.budget {
            return;
        }
        if fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let path = self.entry(url, "img").with_extension("img");
        if fs::write(&path, bytes).is_err() {
            return;
        }
        self.evict();
    }

    fn entry(&self, url: &str, kind: &str) -> PathBuf {
        let h = fnv(format!("{kind}\0{url}").as_bytes());
        self.dir.join(format!("{h:016x}"))
    }

    fn evict(&self) {
        let Ok(rd) = fs::read_dir(&self.dir) else {
            return;
        };
        let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        let mut total = 0u64;
        for e in rd.flatten() {
            let Ok(meta) = e.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let size = meta.len();
            total = total.saturating_add(size);
            files.push((mtime, size, e.path()));
        }
        if total <= self.budget {
            return;
        }
        files.sort_by_key(|(t, _, _)| *t);
        for (_, size, path) in files {
            if total <= self.budget {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(size);
            }
        }
    }
}

fn touch(path: &Path) {
    if let Ok(f) = fs::OpenOptions::new().write(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
}

fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| *c != '\t' && *c != '\n' && *c != '\r')
        .collect()
}

fn fnv(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cpz-web-reader-cache-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn pages_round_trip_with_metadata() {
        let d = dir("page");
        let c = DiskCache::with_budget(d.clone(), 1024);
        c.put_page(
            "https://e.test/a",
            "https://e.test/final",
            "text/html; charset=utf-8",
            b"<p>hi</p>",
        );
        let (url, ctype, bytes) = c.get_page("https://e.test/a").unwrap();
        assert_eq!(url, "https://e.test/final");
        assert_eq!(ctype, "text/html; charset=utf-8");
        assert_eq!(bytes, b"<p>hi</p>");
        assert!(c.get_page("https://e.test/other").is_none());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn evicts_the_oldest_entry_when_over_budget() {
        let d = dir("evict");
        let c = DiskCache::with_budget(d.clone(), 100);
        c.put_image("https://e.test/one", &[1u8; 60]);
        std::thread::sleep(std::time::Duration::from_millis(15));
        c.put_image("https://e.test/two", &[2u8; 60]);
        assert!(
            c.get_image("https://e.test/one").is_none(),
            "oldest evicted"
        );
        assert!(c.get_image("https://e.test/two").is_some());
        // Touching the newer one keeps it when the next arrives.
        std::thread::sleep(std::time::Duration::from_millis(15));
        c.put_image("https://e.test/three", &[3u8; 40]);
        assert!(c.get_image("https://e.test/two").is_some());
        assert!(c.get_image("https://e.test/three").is_some());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn reports_its_size_and_can_be_cleared() {
        let d = dir("size");
        let c = DiskCache::with_budget(d.clone(), 1024);
        assert_eq!(c.size(), 0);
        c.put_image("https://e.test/a", &[1u8; 40]);
        assert_eq!(c.size(), 40);
        c.clear();
        assert_eq!(c.size(), 0);
        assert!(c.get_image("https://e.test/a").is_none());
        let _ = fs::remove_dir_all(&d);
    }
}
