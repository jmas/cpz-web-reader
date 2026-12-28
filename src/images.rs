//! Images on a page: which ones it has, and decoding them for the panel.

use crate::url::resolve_url;
use dom_smoothie::dom_query::{Document, NodeId};
use gh0st_app::gfx::Image;
use gh0st_app::gfx::color::rgb;
use gh0st_app::gfx::geom::Rect;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageRef {
    pub url: String,
    pub alt: String,
    /// The `<a href>` wrapping this image, resolved to http(s), if any.
    pub link: Option<String>,
}

impl ImageRef {
    pub fn label(&self) -> String {
        if !self.alt.trim().is_empty() {
            return self.alt.trim().to_string();
        }
        self.url.clone()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageInfo {
    pub format: &'static str,
    pub width: u32,
    pub height: u32,
    pub alpha: bool,
}

/// Format and original pixel dimensions from an image's bytes.
pub fn image_info(bytes: &[u8]) -> Option<ImageInfo> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let (width, height) = png_size(bytes)?;
        let alpha = bytes.get(25).is_some_and(|kind| matches!(kind, 4 | 6));
        Some(ImageInfo {
            format: "PNG",
            width,
            height,
            alpha,
        })
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        let (width, height) = jpeg_size(bytes)?;
        Some(ImageInfo {
            format: "JPEG",
            width,
            height,
            alpha: false,
        })
    } else if is_webp(bytes) {
        let dec = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).ok()?;
        let (width, height) = dec.dimensions();
        Some(ImageInfo {
            format: "WebP",
            width,
            height,
            alpha: dec.has_alpha(),
        })
    } else if is_ico(bytes) {
        let (width, height) = ico_size(bytes)?;
        Some(ImageInfo {
            format: "ICO",
            width,
            height,
            alpha: false,
        })
    } else {
        None
    }
}

fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2usize;
    while i + 4 <= bytes.len() {
        if bytes[i] != 0xff {
            i += 1;
            continue;
        }
        let marker = bytes[i + 1];
        if marker == 0xff {
            i += 1;
            continue;
        }
        i += 2;
        if marker == 0xd8 || marker == 0xd9 || marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            continue;
        }
        if marker == 0xda {
            break;
        }
        let len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
        if len < 2 || i + len > bytes.len() {
            break;
        }
        if matches!(
            marker,
            0xc0 | 0xc1
                | 0xc2
                | 0xc3
                | 0xc5
                | 0xc6
                | 0xc7
                | 0xc9
                | 0xca
                | 0xcb
                | 0xcd
                | 0xce
                | 0xcf
        ) {
            if len < 7 {
                return None;
            }
            let height = u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]) as u32;
            let width = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
            return (width > 0 && height > 0).then_some((width, height));
        }
        i += len - 2;
    }
    None
}

fn ico_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if !is_ico(bytes) || bytes.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    if count == 0 || bytes.len() < 6 + count * 16 {
        return None;
    }
    let mut best: Option<(u32, u32, u32)> = None;
    for i in 0..count {
        let e = 6 + i * 16;
        let w = if bytes[e] == 0 {
            256u32
        } else {
            bytes[e] as u32
        };
        let h = if bytes[e + 1] == 0 {
            256u32
        } else {
            bytes[e + 1] as u32
        };
        let area = w * h;
        if best.is_none_or(|(_, _, a)| area > a) {
            best = Some((w, h, area));
        }
    }
    best.map(|(w, h, _)| (w, h))
}

/// Reads the page's `<img>` elements, resolving relative URLs.
pub fn extract_images(html: &str, base: Option<&str>) -> Vec<ImageRef> {
    let doc = Document::from(html.to_string());
    // Drop chrome so its icons and logos do not fill the image list.
    doc.select(
        "script, style, noscript, template, svg, canvas, iframe, form, button, input, select, textarea, nav, footer, aside",
    )
    .remove();
    let anchors: Vec<(String, String, Vec<NodeId>)> = doc
        .select("a")
        .nodes()
        .iter()
        .filter_map(|a| {
            let href = a.attr("href")?;
            let href = href.trim();
            if href.starts_with('#') || href.starts_with("javascript:") {
                return None;
            }
            let url = match base {
                Some(b) => resolve_url(b, href)?,
                None => {
                    if href.starts_with("http://") || href.starts_with("https://") {
                        href.to_string()
                    } else {
                        return None;
                    }
                }
            };
            let text = a.text().split_whitespace().collect::<Vec<_>>().join(" ");
            let mut ancestors: Vec<NodeId> = a.ancestors(None).into_iter().map(|p| p.id).collect();
            ancestors.push(a.id);
            Some((text, url, ancestors))
        })
        .collect();
    let mut out: Vec<ImageRef> = Vec::new();
    for node in doc.select("img").nodes() {
        let src = [
            "src",
            "data-src",
            "data-lazy-src",
            "data-original",
            "data-lazy",
            "data-url",
        ]
        .iter()
        .find_map(|a| {
            let v = node.attr(a)?;
            let v = v.trim();
            let usable = !v.is_empty()
                && !v.starts_with("data:")
                && !v.starts_with("blob:")
                && !v.starts_with("javascript:");
            usable.then(|| v.to_string())
        })
        .unwrap_or_default();
        if src.is_empty() {
            continue;
        }
        let url = if let Some(b) = base {
            match resolve_url(b, &src) {
                Some(u) => u,
                None => continue,
            }
        } else if src.starts_with("http://") || src.starts_with("https://") {
            src.clone()
        } else {
            continue;
        };
        let lower = url.to_ascii_lowercase();
        let path = lower.split(['?', '#']).next().unwrap_or(&lower);
        let ext = path.rsplit('.').next().unwrap_or("");
        if matches!(
            ext,
            "svg" | "gif" | "avif" | "bmp" | "tif" | "tiff" | "heic" | "heif" | "jxl" | "apng"
        ) {
            continue;
        }
        let small = ["width", "height"].iter().all(|a| {
            node.attr(a)
                .and_then(|v| v.trim().parse::<u32>().ok())
                .is_some_and(|n| n > 0 && n <= 32)
        });
        if small {
            continue;
        }
        let alt = node
            .attr("alt")
            .or_else(|| node.attr("title"))
            .or_else(|| node.attr("aria-label"))
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
        let link_id = node
            .ancestors(Some(4))
            .into_iter()
            .find(|a| a.node_name().is_some_and(|n| n.eq_ignore_ascii_case("a")))
            .map(|a| a.id);
        let mut link = link_id.and_then(|id| {
            anchors
                .iter()
                .find(|(_, _, anc)| anc.contains(&id))
                .map(|(_, url, _)| url.clone())
        });
        // Card images often sit beside their title link instead of inside it.
        if link.is_none() && !alt.is_empty() {
            let ancestors: Vec<NodeId> =
                node.ancestors(Some(5)).into_iter().map(|p| p.id).collect();
            'outer: for anc in ancestors {
                let mut best: Option<(&str, u32)> = None;
                for (text, url, anchor_anc) in &anchors {
                    if !anchor_anc.contains(&anc) {
                        continue;
                    }
                    let score = crate::html::title_similarity(&alt, text);
                    if score >= 60 && best.is_none_or(|(_, b)| score > b) {
                        best = Some((url, score));
                    }
                }
                if let Some((url, _)) = best {
                    link = Some(url.to_string());
                    break 'outer;
                }
            }
        }
        if out.iter().any(|i| i.url == url) {
            continue;
        }
        out.push(ImageRef { url, alt, link });
        if out.len() >= 200 {
            break;
        }
    }
    out
}

/// Decodes a PNG, JPEG or WebP into an RGB565 image that fits `max_w` x `max_h`.
pub fn decode_image(bytes: &[u8], max_w: i32, max_h: i32) -> Result<Image, String> {
    if max_w <= 0 || max_h <= 0 {
        return Err("no room for the image".into());
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        decode_png(bytes, max_w, max_h)
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        decode_jpeg(bytes, max_w, max_h)
    } else if is_webp(bytes) {
        decode_webp(bytes, max_w, max_h)
    } else if is_ico(bytes) {
        decode_ico(bytes, max_w, max_h)
    } else {
        Err("This image format isn't supported yet.".into())
    }
}

fn is_webp(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP"
}

fn is_ico(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0, 0, 1, 0])
}

fn decode_ico(bytes: &[u8], max_w: i32, max_h: i32) -> Result<Image, String> {
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    if count == 0 || bytes.len() < 6 + count * 16 {
        return Err("Couldn't decode the icon.".into());
    }
    let mut entries: Vec<(u32, usize, usize)> = Vec::new();
    for i in 0..count {
        let e = 6 + i * 16;
        let w = if bytes[e] == 0 {
            256u32
        } else {
            bytes[e] as u32
        };
        let h = if bytes[e + 1] == 0 {
            256u32
        } else {
            bytes[e + 1] as u32
        };
        let size =
            u32::from_le_bytes(bytes[e + 8..e + 12].try_into().ok().unwrap_or([0; 4])) as usize;
        let off =
            u32::from_le_bytes(bytes[e + 12..e + 16].try_into().ok().unwrap_or([0; 4])) as usize;
        if size > 0 && off <= bytes.len() && size <= bytes.len() - off {
            entries.push((w.saturating_mul(h), off, size));
        }
    }
    entries.sort_by_key(|a| std::cmp::Reverse(a.0));
    let mut last_err = "Couldn't decode the icon.".to_string();
    for (_, off, size) in entries {
        let data = &bytes[off..off + size];
        let result = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            decode_png(data, max_w, max_h)
        } else {
            decode_ico_dib(data, max_w, max_h)
        };
        match result {
            Ok(img) => return Ok(img),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

fn decode_ico_dib(data: &[u8], max_w: i32, max_h: i32) -> Result<Image, String> {
    if data.len() < 40 {
        return Err("Couldn't decode the icon.".into());
    }
    let header = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
    if !(40..=data.len()).contains(&header) {
        return Err("Couldn't decode the icon.".into());
    }
    let width_i = i32::from_le_bytes(data[4..8].try_into().unwrap());
    let height_i = i32::from_le_bytes(data[8..12].try_into().unwrap());
    if width_i <= 0 || height_i == 0 {
        return Err("Couldn't decode the icon.".into());
    }
    let width = width_i as usize;
    let height = if height_i > 0 {
        (height_i as usize / 2).max(1)
    } else {
        (-height_i) as usize
    };
    if width > 512 || height > 512 || width.saturating_mul(height) > 16_000_000 {
        return Err("The image is too large.".into());
    }
    let bpp = u16::from_le_bytes([data[14], data[15]]) as usize;
    let compression = u32::from_le_bytes(data[16..20].try_into().unwrap());
    if compression != 0 || !matches!(bpp, 1 | 4 | 8 | 24 | 32) {
        return Err("Couldn't decode the icon.".into());
    }
    let colors = u32::from_le_bytes(data[32..36].try_into().unwrap()) as usize;
    let palette_len = if bpp <= 8 {
        if colors == 0 {
            1usize << bpp
        } else {
            colors.min(256)
        }
    } else {
        0
    };
    let palette_off = header;
    let pixel_off = palette_off
        .checked_add(palette_len.saturating_mul(4))
        .ok_or("Couldn't decode the icon.")?;
    let row_bytes = (width * bpp).div_ceil(8);
    let stride = row_bytes.div_ceil(4) * 4;
    let pixel_len = stride
        .checked_mul(height)
        .ok_or("Couldn't decode the icon.")?;
    if pixel_off.saturating_add(pixel_len) > data.len() {
        return Err("Couldn't decode the icon.".into());
    }
    let mask_off = pixel_off.saturating_add(pixel_len);
    let mask_stride = width.div_ceil(32) * 4;
    let has_mask = mask_off.saturating_add(mask_stride.saturating_mul(height)) <= data.len();
    let palette = &data[palette_off..palette_off + palette_len * 4];
    let mut rgba = vec![0u8; width * height * 4];
    let mut any_alpha = false;
    for y in 0..height {
        let src_row = height - 1 - y;
        let row = pixel_off + src_row * stride;
        let mask_row = mask_off + src_row * mask_stride;
        for x in 0..width {
            let (r, g, b, mut a) = match bpp {
                32 => {
                    let i = row + x * 4;
                    (data[i + 2], data[i + 1], data[i], data[i + 3])
                }
                24 => {
                    let i = row + x * 3;
                    let a = if has_mask && mask_bit(data, mask_row, x) {
                        0
                    } else {
                        255
                    };
                    (data[i + 2], data[i + 1], data[i], a)
                }
                _ => {
                    let bit = x * bpp;
                    let byte = data[row + bit / 8];
                    let shift = 8 - bpp - (bit % 8);
                    let idx = (byte >> shift) & ((1u8 << bpp) - 1);
                    let p = idx as usize * 4;
                    let a = if has_mask && mask_bit(data, mask_row, x) {
                        0
                    } else {
                        255
                    };
                    let (r, g, b) = if p + 3 <= palette.len() {
                        (palette[p + 2], palette[p + 1], palette[p])
                    } else {
                        (0, 0, 0)
                    };
                    (r, g, b, a)
                }
            };
            if bpp == 32 {
                if a != 0 {
                    any_alpha = true;
                }
                if has_mask && mask_bit(data, mask_row, x) {
                    a = 0;
                }
            }
            let i = (y * width + x) * 4;
            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = a;
        }
    }
    if bpp == 32 && !any_alpha {
        for y in 0..height {
            let src_row = height - 1 - y;
            let mask_row = mask_off + src_row * mask_stride;
            for x in 0..width {
                let a = if has_mask && mask_bit(data, mask_row, x) {
                    0
                } else {
                    255
                };
                rgba[(y * width + x) * 4 + 3] = a;
            }
        }
    }
    let (tw, th) = fit_dims(width as u32, height as u32, max_w, max_h);
    Ok(scale_rgba(&rgba, width, height, tw as usize, th as usize))
}

fn mask_bit(data: &[u8], row: usize, x: usize) -> bool {
    let byte = data.get(row + x / 8).copied().unwrap_or(0);
    byte & (0x80 >> (x % 8)) != 0
}

fn decode_webp(bytes: &[u8], max_w: i32, max_h: i32) -> Result<Image, String> {
    use image_webp::WebPDecoder;
    let mut dec =
        WebPDecoder::new(std::io::Cursor::new(bytes)).map_err(|_| "Couldn't decode the WebP.")?;
    let (w, h) = dec.dimensions();
    if w == 0 || h == 0 || w as u64 * h as u64 > 16_000_000 {
        return Err("The image is too large.".into());
    }
    dec.set_memory_limit(64 * 1024 * 1024);
    let size = dec.output_buffer_size().ok_or("The image is too large.")?;
    if size > 96 * 1024 * 1024 {
        return Err("The image is too large.".into());
    }
    let mut buf = vec![0u8; size];
    dec.read_image(&mut buf)
        .map_err(|_| "Couldn't decode the WebP.")?;
    let (tw, th) = fit_dims(w, h, max_w, max_h);
    if dec.has_alpha() {
        if buf.len() != (w as usize).saturating_mul(h as usize).saturating_mul(4) {
            return Err("Short WebP frame.".into());
        }
        Ok(scale_rgba(
            &buf,
            w as usize,
            h as usize,
            tw as usize,
            th as usize,
        ))
    } else {
        if buf.len() != (w as usize).saturating_mul(h as usize).saturating_mul(3) {
            return Err("Short WebP frame.".into());
        }
        Ok(scale_rgb_bytes(
            &buf,
            w as usize,
            h as usize,
            tw as usize,
            th as usize,
        ))
    }
}

fn scale_rgb_bytes(src: &[u8], sw: usize, sh: usize, tw: usize, th: usize) -> Image {
    let mut px = Vec::with_capacity(tw * th);
    for ty in 0..th {
        let y0 = ty * sh / th;
        let y1 = (((ty + 1) * sh / th).max(y0 + 1)).min(sh);
        for tx in 0..tw {
            let x0 = tx * sw / tw;
            let x1 = (((tx + 1) * sw / tw).max(x0 + 1)).min(sw);
            let mut acc = [0u32; 3];
            let mut n = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = (y * sw + x) * 3;
                    if let Some(p) = src.get(i..i + 3) {
                        acc[0] += p[0] as u32;
                        acc[1] += p[1] as u32;
                        acc[2] += p[2] as u32;
                        n += 1;
                    }
                }
            }
            let d = n.max(1);
            px.push(rgb(
                (acc[0] / d) as u8,
                (acc[1] / d) as u8,
                (acc[2] / d) as u8,
            ));
        }
    }
    Image {
        w: tw as i32,
        h: th as i32,
        px,
        alpha: vec![255; tw * th],
    }
}

fn scale_rgba(src: &[u8], sw: usize, sh: usize, tw: usize, th: usize) -> Image {
    let mut px = Vec::with_capacity(tw * th);
    let mut alpha = Vec::with_capacity(tw * th);
    for ty in 0..th {
        let y0 = ty * sh / th;
        let y1 = (((ty + 1) * sh / th).max(y0 + 1)).min(sh);
        for tx in 0..tw {
            let x0 = tx * sw / tw;
            let x1 = (((tx + 1) * sw / tw).max(x0 + 1)).min(sw);
            let mut acc = [0u32; 4];
            let mut n = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = (y * sw + x) * 4;
                    if let Some(p) = src.get(i..i + 4) {
                        let a = p[3] as u32;
                        acc[0] += p[0] as u32 * a;
                        acc[1] += p[1] as u32 * a;
                        acc[2] += p[2] as u32 * a;
                        acc[3] += a;
                        n += 1;
                    }
                }
            }
            let a = acc[3];
            if let (Some(r), Some(g), Some(b)) = (
                acc[0].checked_div(a),
                acc[1].checked_div(a),
                acc[2].checked_div(a),
            ) {
                px.push(rgb(r as u8, g as u8, b as u8));
                alpha.push((a / n.max(1)) as u8);
            } else {
                px.push(rgb(0, 0, 0));
                alpha.push(0);
            }
        }
    }
    Image {
        w: tw as i32,
        h: th as i32,
        px,
        alpha,
    }
}

fn fit_dims(w: u32, h: u32, max_w: i32, max_h: i32) -> (u32, u32) {
    let w = w.max(1);
    let h = h.max(1);
    let scale = (max_w as f64 / w as f64).min(max_h as f64 / h as f64);
    let tw = ((w as f64 * scale).round() as u32).clamp(1, max_w as u32);
    let th = ((h as f64 * scale).round() as u32).clamp(1, max_h as u32);
    (tw, th)
}

fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
    let h = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
    Some((w, h))
}

fn decode_png(bytes: &[u8], max_w: i32, max_h: i32) -> Result<Image, String> {
    let (w, h) = png_size(bytes).ok_or("not a PNG")?;
    if w == 0 || h == 0 || w as u64 * h as u64 > 2048 * 2048 {
        return Err("The image is too large.".into());
    }
    let (tw, th) = fit_dims(w, h, max_w, max_h);
    // Image::from_png fits the longer side to a square size; choosing the
    // fitted longer side gives the exact box fit for this aspect ratio.
    let size = tw.max(th);
    let img = Image::from_png(bytes, size)?;
    if img.w <= max_w && img.h <= max_h {
        Ok(img)
    } else {
        Err("The image did not fit.".into())
    }
}

fn decode_jpeg(bytes: &[u8], max_w: i32, max_h: i32) -> Result<Image, String> {
    use jpeg_decoder::{Decoder, PixelFormat};
    let mut dec = Decoder::new(std::io::Cursor::new(bytes));
    dec.set_max_decoding_buffer_size(64 * 1024 * 1024);
    dec.read_info().map_err(|_| "Couldn't decode the JPEG.")?;
    let info = dec.info().ok_or("No JPEG header.")?;
    let (w, h) = (info.width as u32, info.height as u32);
    if w == 0 || h == 0 || w as u64 * h as u64 > 40_000_000 {
        return Err("The image is too large.".into());
    }
    let (tw, th) = fit_dims(w, h, max_w, max_h);
    if tw < w || th < h {
        let _ = dec.scale(tw as u16, th as u16);
    }
    let data = dec.decode().map_err(|_| "Couldn't decode the JPEG.")?;
    let info = dec.info().ok_or("No JPEG image.")?;
    let (sw, sh) = (info.width as usize, info.height as usize);
    let expected = sw.saturating_mul(sh);
    let mut pixels: Vec<[u8; 3]> = Vec::with_capacity(expected);
    match info.pixel_format {
        PixelFormat::RGB24 => {
            if data.len() < expected * 3 {
                return Err("Short JPEG frame.".into());
            }
            pixels.extend(data.as_chunks::<3>().0.iter().map(|p| [p[0], p[1], p[2]]));
        }
        PixelFormat::L8 => {
            if data.len() < expected {
                return Err("Short JPEG frame.".into());
            }
            pixels.extend(data.iter().take(expected).map(|&g| [g, g, g]));
        }
        PixelFormat::L16 => {
            if data.len() < expected * 2 {
                return Err("Short JPEG frame.".into());
            }
            pixels.extend(
                data.as_chunks::<2>()
                    .0
                    .iter()
                    .take(expected)
                    .map(|p| [p[0], p[0], p[0]]),
            );
        }
        PixelFormat::CMYK32 => {
            if data.len() < expected * 4 {
                return Err("Short JPEG frame.".into());
            }
            pixels.extend(data.as_chunks::<4>().0.iter().take(expected).map(|p| {
                let k = p[3] as u32;
                let ch = |c: u8| (((255 - c as u32) * (255 - k)) / 255) as u8;
                [ch(p[0]), ch(p[1]), ch(p[2])]
            }));
        }
    }
    if pixels.len() < sw * sh {
        return Err("Short JPEG frame.".into());
    }
    Ok(scale_rgb(&pixels, sw, sh, tw as usize, th as usize))
}

fn scale_rgb(src: &[[u8; 3]], sw: usize, sh: usize, tw: usize, th: usize) -> Image {
    let mut px = Vec::with_capacity(tw * th);
    for ty in 0..th {
        let y0 = ty * sh / th;
        let y1 = (((ty + 1) * sh / th).max(y0 + 1)).min(sh);
        for tx in 0..tw {
            let x0 = tx * sw / tw;
            let x1 = (((tx + 1) * sw / tw).max(x0 + 1)).min(sw);
            let mut acc = [0u32; 3];
            let mut n = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    if let Some(p) = src.get(y * sw + x) {
                        acc[0] += p[0] as u32;
                        acc[1] += p[1] as u32;
                        acc[2] += p[2] as u32;
                        n += 1;
                    }
                }
            }
            let d = n.max(1);
            px.push(rgb(
                (acc[0] / d) as u8,
                (acc[1] / d) as u8,
                (acc[2] / d) as u8,
            ));
        }
    }
    Image {
        w: tw as i32,
        h: th as i32,
        px,
        alpha: vec![255; tw * th],
    }
}

/// Where to centre `img` inside `area`.
pub fn centre(area: Rect, img: &Image) -> (i32, i32) {
    (area.x + (area.w - img.w) / 2, area.y + (area.h - img.h) / 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_http_images_and_skips_icons() {
        let html = r#"<html><body><article>
            <img src="data:image/png;base64,aaa" alt="inline">
            <img src="logo.png" width="24" height="24" alt="tiny">
            <a href="/full/photo"><img src="/img/photo.jpg" alt="A photo"></a>
            <img src="images/chart.png">
            <img src="/img/photo.jpg" alt="duplicate">
            <img src="/icon.svg" alt="vector">
            <img src="/anim.gif" alt="gif">
            <img src="/pic.webp" alt="webp">
            </article><nav><img src="/nav.png" alt="nav"></nav></body></html>"#;
        let imgs = extract_images(html, Some("https://example.com/page"));
        assert_eq!(imgs.len(), 3, "{imgs:?}");
        assert_eq!(imgs[0].url, "https://example.com/img/photo.jpg");
        assert_eq!(imgs[0].label(), "A photo");
        assert_eq!(
            imgs[0].link.as_deref(),
            Some("https://example.com/full/photo")
        );
        assert_eq!(imgs[1].url, "https://example.com/images/chart.png");
        assert_eq!(imgs[1].label(), "https://example.com/images/chart.png");
        assert_eq!(imgs[1].link, None);
        assert_eq!(imgs[2].url, "https://example.com/pic.webp");
        assert_eq!(imgs[2].label(), "webp");
    }

    #[test]
    fn lazy_images_use_data_src_when_src_is_a_placeholder() {
        let html = r#"<html><body><article>
            <img src="data:image/gif;base64,R0lGOD" data-src="/img/lazy.jpg" alt="Lazy">
            <img src="data:image/gif;base64,R0lGOD" data-lazy-src="/img/other.png" alt="Other">
            </article></body></html>"#;
        let imgs = extract_images(html, Some("https://example.com/page"));
        assert_eq!(imgs.len(), 2, "{imgs:?}");
        assert_eq!(imgs[0].url, "https://example.com/img/lazy.jpg");
        assert_eq!(imgs[1].url, "https://example.com/img/other.png");
    }

    #[test]
    fn decodes_ico_dib_and_png_entries() {
        // 2x2 32-bit icon: red, green / blue, transparent.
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
        // Bottom-up rows: blue, transparent / red, green (BGRA).
        ico.extend_from_slice(&[255, 0, 0, 255, 0, 0, 0, 0]);
        ico.extend_from_slice(&[0, 0, 255, 255, 0, 255, 0, 255]);
        let img = decode_image(&ico, 2, 2).unwrap();
        assert_eq!((img.w, img.h), (2, 2));
        assert_eq!(img.px[0], rgb(255, 0, 0));
        assert_eq!(img.px[1], rgb(0, 255, 0));
        assert_eq!(img.px[2], rgb(0, 0, 255));
        assert_eq!(img.alpha, vec![255, 255, 255, 0]);

        let png = include_bytes!("../icon.png");
        let mut png_ico = vec![0u8, 0, 1, 0, 1, 0];
        png_ico.extend_from_slice(&[32, 32, 0, 0, 1, 0, 32, 0]);
        png_ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        png_ico.extend_from_slice(&22u32.to_le_bytes());
        png_ico.extend_from_slice(png);
        let decoded = decode_image(&png_ico, 32, 32).unwrap();
        assert!(decoded.w > 0 && decoded.h > 0);
    }

    #[test]
    fn reports_original_format_dimensions_and_alpha() {
        let png = include_bytes!("../icon.png");
        let info = image_info(png).unwrap();
        assert_eq!(info.format, "PNG");
        assert!(info.width > 0 && info.height > 0);

        let mut webp = Vec::new();
        use image_webp::{ColorType, WebPEncoder};
        WebPEncoder::new(&mut webp)
            .encode(
                &[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0],
                2,
                2,
                ColorType::Rgb8,
            )
            .unwrap();
        let info = image_info(&webp).unwrap();
        assert_eq!((info.format, info.width, info.height), ("WebP", 2, 2));
        assert!(!info.alpha);

        let mut ico = vec![0u8, 0, 1, 0, 1, 0];
        ico.extend_from_slice(&[2, 2, 0, 0, 1, 0, 32, 0]);
        ico.extend_from_slice(&56u32.to_le_bytes());
        ico.extend_from_slice(&22u32.to_le_bytes());
        let info = image_info(&ico).unwrap();
        assert_eq!((info.format, info.width, info.height), ("ICO", 2, 2));
    }

    #[test]
    fn decodes_webp_rgb_and_alpha_and_fits_the_box() {
        use image_webp::{ColorType, WebPEncoder};
        let mut rgb = Vec::new();
        WebPEncoder::new(&mut rgb)
            .encode(
                &[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0],
                2,
                2,
                ColorType::Rgb8,
            )
            .unwrap();
        let img = decode_image(&rgb, 1, 1).unwrap();
        assert_eq!((img.w, img.h), (1, 1));
        assert_eq!(img.alpha, vec![255]);
        let big = decode_image(&rgb, 10, 10).unwrap();
        assert_eq!((big.w, big.h), (10, 10));
        assert_eq!(big.alpha, vec![255; 100]);

        let mut rgba = Vec::new();
        WebPEncoder::new(&mut rgba)
            .encode(
                &[
                    255, 0, 0, 255, 0, 255, 0, 0, 0, 0, 255, 128, 255, 255, 255, 255,
                ],
                2,
                2,
                ColorType::Rgba8,
            )
            .unwrap();
        let img = decode_image(&rgba, 2, 2).unwrap();
        assert_eq!((img.w, img.h), (2, 2));
        assert_eq!(img.alpha[0], 255);
        assert_eq!(img.alpha[1], 0);
        assert_eq!(img.alpha[2], 128);
        assert_eq!(img.alpha[3], 255);
        assert!(decode_image(b"not an image", 80, 50).is_err());
    }

    #[test]
    fn decodes_the_app_icon_as_png_and_fits_the_box() {
        let bytes = include_bytes!("../icon.png");
        let img = decode_image(bytes, 80, 50).unwrap();
        assert!(img.w <= 80 && img.h <= 50 && img.w > 0 && img.h > 0);
        let img = decode_image(bytes, 300, 300).unwrap();
        assert_eq!(img.w, img.h);
        assert!(img.w > 0 && img.w <= 300);
        assert!(decode_image(b"not an image", 80, 50).is_err());
    }
}
