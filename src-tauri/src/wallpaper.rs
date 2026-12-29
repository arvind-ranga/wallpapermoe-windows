use std::ffi::{c_void, OsString};
use std::io::Cursor;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::settings;

extern "system" {
    fn SystemParametersInfoW(action: u32, param: u32, value: *const u16, flags: u32) -> i32;
    fn RegOpenKeyExW(
        key: *mut c_void,
        sub_key: *const u16,
        options: u32,
        sam: u32,
        result: *mut *mut c_void,
    ) -> i32;
    fn RegSetValueExW(
        key: *mut c_void,
        name: *const u16,
        reserved: u32,
        kind: u32,
        data: *const u8,
        bytes: u32,
    ) -> i32;
    fn RegQueryValueExW(
        key: *mut c_void,
        name: *const u16,
        reserved: *mut u32,
        kind: *mut u32,
        data: *mut u8,
        bytes: *mut u32,
    ) -> i32;
    fn RegCloseKey(key: *mut c_void) -> i32;
}

const HKCU: *mut c_void = 0x8000_0001 as *mut c_void;
const SPI_SETDESKWALLPAPER: u32 = 20;
const SPIF_UPDATEINIFILE: u32 = 0x01;
const SPIF_SENDCHANGE: u32 = 0x02;
const KEY_SET_VALUE: u32 = 0x0002;
const KEY_QUERY_VALUE: u32 = 0x0001;
const REG_SZ: u32 = 1;

fn wide(s: &str) -> Vec<u16> {
    OsString::from(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn open_desktop_key(sam: u32) -> *mut c_void {
    let sub = wide(r"Control Panel\Desktop");
    let mut key: *mut c_void = std::ptr::null_mut();
    let rc = unsafe { RegOpenKeyExW(HKCU, sub.as_ptr(), 0, sam, &mut key) };
    if rc == 0 { key } else { std::ptr::null_mut() }
}

fn set_reg_sz(hkey: *mut c_void, name: &str, value: &str) {
    let name_w = wide(name);
    let val: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = unsafe { std::slice::from_raw_parts(val.as_ptr() as *const u8, val.len() * 2) };
    unsafe { RegSetValueExW(hkey, name_w.as_ptr(), 0, REG_SZ, bytes.as_ptr(), bytes.len() as u32) };
}

fn apply_fit(fit: &str) {
    let (style, tile) = match fit {
        "fill" => ("10", "0"),
        "fit" => ("6", "0"),
        "stretch" => ("2", "0"),
        "tile" => ("0", "1"),
        "center" => ("0", "0"),
        "span" => ("22", "0"),
        _ => ("10", "0"),
    };
    let key = open_desktop_key(KEY_SET_VALUE);
    if !key.is_null() {
        set_reg_sz(key, "WallpaperStyle", style);
        set_reg_sz(key, "TileWallpaper", tile);
        unsafe { RegCloseKey(key) };
    }
}

/// Path of the wallpaper Windows is currently showing (so cache cleanup never deletes it).
pub fn current_wallpaper_path() -> Option<PathBuf> {
    let key = open_desktop_key(KEY_QUERY_VALUE);
    if key.is_null() {
        return None;
    }
    let name = wide("Wallpaper");
    let mut buf = vec![0u16; 1024];
    let mut bytes = (buf.len() * 2) as u32;
    let mut kind: u32 = 0;
    let rc = unsafe {
        RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            buf.as_mut_ptr() as *mut u8,
            &mut bytes,
        )
    };
    unsafe { RegCloseKey(key) };
    if rc != 0 {
        return None;
    }
    let units = (bytes as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..units]).trim_end_matches('\0').to_string();
    if s.is_empty() { None } else { Some(PathBuf::from(s)) }
}

pub fn apply_file(path: &Path, fit: &str) -> Result<(), String> {
    apply_fit(fit);
    let path_w = wide(&path.to_string_lossy());
    let rc = unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            path_w.as_ptr(),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    };
    if rc == 0 {
        return Err("Windows refused to set the wallpaper (SystemParametersInfo failed).".into());
    }
    Ok(())
}

fn ext_for(url: &str, content_type: &str) -> String {
    let ct = content_type.to_ascii_lowercase();
    for (needle, ext) in [("png", "png"), ("webp", "webp"), ("bmp", "bmp"), ("gif", "gif"), ("jpeg", "jpg"), ("jpg", "jpg")] {
        if ct.contains(needle) {
            return ext.into();
        }
    }
    let clean = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    for cand in ["jpg", "jpeg", "png", "webp", "bmp", "gif"] {
        if clean.ends_with(&format!(".{cand}")) {
            return cand.into();
        }
    }
    "jpg".into()
}

pub fn ext_for_url(url: &str) -> String {
    ext_for(url, "")
}

fn images_dir() -> PathBuf {
    settings::cache_dir().join("images")
}
fn thumbs_dir() -> PathBuf {
    settings::cache_dir().join("thumbs")
}

/// Downloads an image into the persistent cache (keyed by URL hash).
/// Repeat requests for the same URL are served from disk — no re-download.
pub fn download_to_cache(client: &reqwest::blocking::Client, url: &str) -> Result<PathBuf, String> {
    let dir = images_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let hash = settings::hash_str(url);
    // Cache hit? (any known extension)
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with(&hash) {
                if let Ok(m) = std::fs::metadata(e.path()) {
                    if m.len() > 10_000 {
                        return Ok(e.path());
                    }
                }
            }
        }
    }
    let resp = client.get(url).send().map_err(|e| format!("Download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Download failed: HTTP {}", resp.status()));
    }
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let bytes = resp.bytes().map_err(|e| e.to_string())?;
    if bytes.len() < 1024 {
        return Err("Downloaded file is too small to be an image.".into());
    }
    if bytes.len() > 60 * 1024 * 1024 {
        return Err("Image is larger than 60 MiB; refusing to download.".into());
    }
    let path = dir.join(format!("{}.{}", hash, ext_for(url, &ct)));
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

fn save_thumb(bytes: &[u8], dest: &Path) -> Option<PathBuf> {
    // Grid thumbnails only need ~480px wide; encoding at modest JPEG quality
    // keeps each thumb at a few tens of KB so browsing stays light.
    let img = image::load_from_memory(bytes).ok()?;
    let thumb = img.resize(480, 480, image::imageops::FilterType::Triangle);
    let mut out: Vec<u8> = Vec::new();
    {
        use image::ImageEncoder;
        let mut cursor = Cursor::new(&mut out);
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, 70);
        enc.encode_image(&thumb).ok()?;
    }
    std::fs::create_dir_all(dest.parent()?).ok()?;
    std::fs::write(dest, &out).ok()?;
    Some(dest.to_path_buf())
}

/// Cheap dimension probe: downloads only the first 256 KB (image headers carry
/// the size) and reads width/height from the header. Used for the landscape
/// filter so portrait images can be dropped without downloading them fully.
/// Falls back to a cached thumbnail's dimensions when one already exists.
pub fn remote_dims(client: &reqwest::blocking::Client, url: &str) -> Option<(u32, u32)> {
    use std::io::Read;
    let _ = std::fs::create_dir_all(thumbs_dir());
    let dims_file = thumbs_dir().join(format!("dims-{}.txt", settings::hash_str(url)));
    if let Ok(text) = std::fs::read_to_string(&dims_file) {
        let mut parts = text.trim().split('x');
        if let (Some(w), Some(h)) = (parts.next(), parts.next()) {
            if let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>()) {
                return Some((w, h));
            }
        }
    }
    let cached = thumbs_dir().join(format!("{}.jpg", settings::hash_str(url)));
    if cached.exists() {
        if let Some(d) = dims_of(&cached) {
            return Some(d);
        }
    }
    let resp = client.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let mut buf: Vec<u8> = Vec::new();
    resp.take(512 * 1024).read_to_end(&mut buf).ok()?;
    let dims = dims_from_head(&buf).or_else(|| {
        image::ImageReader::new(Cursor::new(&buf))
            .with_guessed_format()
            .ok()?
            .into_dimensions()
            .ok()
    })?;
    let _ = std::fs::write(&dims_file, format!("{}x{}", dims.0, dims.1));
    Some(dims)
}

/// Minimal header parsers for PNG/JPEG/GIF/WebP/BMP dimensions from the first
/// bytes of a file. Robust on truncated downloads (unlike a full decoder).
pub fn dims_from_head(b: &[u8]) -> Option<(u32, u32)> {
    // PNG: 8-byte signature, then IHDR width/height (big-endian u32 at 16/20)
    if b.len() >= 24 && &b[0..8] == b"\x89PNG\r\n\x1a\n" {
        let w = u32::from_be_bytes([b[16], b[17], b[18], b[19]]);
        let h = u32::from_be_bytes([b[20], b[21], b[22], b[23]]);
        return Some((w, h));
    }
    // GIF: width/height little-endian u16 at 6/8
    if b.len() >= 10 && (&b[0..6] == b"GIF87a" || &b[0..6] == b"GIF89a") {
        let w = u16::from_le_bytes([b[6], b[7]]) as u32;
        let h = u16::from_le_bytes([b[8], b[9]]) as u32;
        return Some((w, h));
    }
    // JPEG: walk markers until SOF0/1/2…
    if b.len() >= 4 && b[0] == 0xFF && b[1] == 0xD8 {
        let mut i = 2usize;
        while i + 1 < b.len() {
            if b[i] != 0xFF {
                i += 1;
                continue;
            }
            let marker = b[i + 1];
            // standalone markers have no length field
            if marker == 0xD8 || marker == 0x01 || (0xD0..=0xD9).contains(&marker) {
                i += 2;
                continue;
            }
            if i + 3 >= b.len() {
                break;
            }
            let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
            let is_sof = matches!(
                marker,
                0xC0 | 0xC1 | 0xC2 | 0xC3 | 0xC5 | 0xC6 | 0xC7 | 0xC9 | 0xCA | 0xCB | 0xCD | 0xCE | 0xCF
            );
            if is_sof && i + 8 < b.len() {
                let h = u16::from_be_bytes([b[i + 5], b[i + 6]]) as u32;
                let w = u16::from_be_bytes([b[i + 7], b[i + 8]]) as u32;
                return Some((w, h));
            }
            if len < 2 {
                break;
            }
            i += 2 + len;
        }
        return None;
    }
    // WebP: RIFF....WEBP then a VP8X/VP8 /VP8L chunk
    if b.len() >= 21 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        let chunk = &b[12..16];
        if chunk == b"VP8X" && b.len() >= 30 {
            let w = (b[24] as u32) | ((b[25] as u32) << 8) | ((b[26] as u32) << 16);
            let h = (b[27] as u32) | ((b[28] as u32) << 8) | ((b[29] as u32) << 16);
            return Some((w + 1, h + 1));
        }
        if chunk == b"VP8 " && b.len() >= 30 {
            // lossy: 3-byte frame tag, start code 9d 01 2a, then 14-bit dims
            if b[23] == 0x9D && b[24] == 0x01 && b[25] == 0x2A {
                let w = (u16::from_le_bytes([b[26], b[27]]) & 0x3FFF) as u32;
                let h = (u16::from_le_bytes([b[28], b[29]]) & 0x3FFF) as u32;
                return Some((w, h));
            }
        }
        if chunk == b"VP8L" && b.len() >= 25 && b[20] == 0x2F {
            let v = u32::from_le_bytes([b[21], b[22], b[23], b[24]]);
            let w = (v & 0x3FFF) + 1;
            let h = ((v >> 14) & 0x3FFF) + 1;
            return Some((w, h));
        }
        return None;
    }
    // BMP: DIB header at 14, width/height i32 LE at 18/22
    if b.len() >= 26 && &b[0..2] == b"BM" {
        let w = i32::from_le_bytes([b[18], b[19], b[20], b[21]]).unsigned_abs();
        let h = i32::from_le_bytes([b[22], b[23], b[24], b[25]]).unsigned_abs();
        return Some((w, h));
    }
    None
}

/// Reads pixel dimensions from an image file header (cheap; no full decode needed in practice).
pub fn dims_of(path: &Path) -> Option<(u32, u32)> {
    let reader = image::ImageReader::open(path).ok()?;
    let reader = reader.with_guessed_format().ok()?;
    reader.into_dimensions().ok()
}

/// Returns a cached thumbnail for a remote image URL plus its dimensions.
/// Downloads and caches on first use; later calls read the cached file's header.
pub fn cached_thumb(
    client: &reqwest::blocking::Client,
    key_url: &str,
) -> Option<(PathBuf, (u32, u32))> {
    let dest = thumbs_dir().join(format!("{}.jpg", settings::hash_str(key_url)));
    if dest.exists() {
        let dims = dims_of(&dest)?;
        return Some((dest, dims));
    }
    let resp = client.get(key_url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().ok()?;
    if bytes.len() > 60 * 1024 * 1024 {
        return None;
    }
    let decoded = image::load_from_memory(&bytes).ok()?;
    let dims = (decoded.width(), decoded.height());
    let saved = save_thumb(&bytes, &dest)?;
    Some((saved, dims))
}

/// Ensures a thumbnail exists for a local image file (keyed by path + size + mtime).
pub fn ensure_local_thumb(path: &Path) -> Option<PathBuf> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let key = format!("{}|{}|{}", path.to_string_lossy(), meta.len(), mtime);
    let dest = thumbs_dir().join(format!("local-{}.jpg", settings::hash_str(&key)));
    if dest.exists() {
        return Some(dest);
    }
    let bytes = std::fs::read(path).ok()?;
    save_thumb(&bytes, &dest)
}

// ------------------------------------------------------------------ cache admin

fn list_cache_files() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![settings::cache_dir()];
    while let Some(dir) = stack.pop() {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.is_file() {
                    out.push(p);
                }
            }
        }
    }
    out
}

fn is_current(path: &Path, current: &Option<PathBuf>) -> bool {
    match current {
        Some(c) => {
            path.to_string_lossy().to_lowercase() == c.to_string_lossy().to_lowercase()
        }
        None => false,
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStats {
    pub files: usize,
    pub size_mb: f64,
    pub images_mb: f64,
    pub thumbs_mb: f64,
}

pub fn cache_stats() -> CacheStats {
    let mut stats = CacheStats { files: 0, size_mb: 0.0, images_mb: 0.0, thumbs_mb: 0.0 };
    for f in list_cache_files() {
        let len = std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0) as f64;
        stats.files += 1;
        stats.size_mb += len;
        let s = f.to_string_lossy().to_lowercase();
        if s.contains("thumbs") {
            stats.thumbs_mb += len;
        } else {
            stats.images_mb += len;
        }
    }
    stats.size_mb /= 1_048_576.0;
    stats.images_mb /= 1_048_576.0;
    stats.thumbs_mb /= 1_048_576.0;
    stats
}

/// Deletes every cached file except the one Windows is currently showing.
pub fn clear_cache() -> Result<(), String> {
    let current = current_wallpaper_path();
    for f in list_cache_files() {
        if !is_current(&f, &current) {
            let _ = std::fs::remove_file(&f);
        }
    }
    Ok(())
}

/// Deletes cached files older than `hours` (the current wallpaper is always kept).
pub fn prune_cache(hours: u32) -> Result<(usize, f64), String> {
    let current = current_wallpaper_path();
    let cutoff = SystemTime::now() - std::time::Duration::from_secs(hours as u64 * 3600);
    let mut removed = 0usize;
    let mut freed: u64 = 0;
    for f in list_cache_files() {
        if is_current(&f, &current) {
            continue;
        }
        if let Ok(m) = std::fs::metadata(&f) {
            let old = m.modified().map(|t| t < cutoff).unwrap_or(false);
            if old {
                freed += m.len();
                if std::fs::remove_file(&f).is_ok() {
                    removed += 1;
                }
            }
        }
    }
    Ok((removed, freed as f64 / 1_048_576.0))
}
