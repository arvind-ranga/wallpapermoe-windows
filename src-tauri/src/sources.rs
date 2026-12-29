use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::Path;

use crate::settings::{random_below, shuffled, Settings};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub id: String,
    pub title: String,
    pub source_id: String,
    pub source_name: String,
    pub url: String,
    pub thumb: String,
    #[serde(default)]
    pub thumb_local: Option<String>,
    pub local_path: Option<String>,
}

/// Target pixel size for the global quality setting ("auto" = 1920×1080 defaults).
pub fn quality_dims(s: &Settings) -> (u32, u32) {
    match s.quality.as_str() {
        "1440p" => (2560, 1440),
        "2160p" => (3840, 2160),
        _ => (1920, 1080),
    }
}

pub fn known_source(id: &str) -> bool {
    source_catalog().iter().any(|src| src.id == id)
}

fn id_for(key: &str) -> String {
    let mut h = DefaultHasher::new();
    key.hash(&mut h);
    format!("{:x}", h.finish())
}

fn cand(
    source_id: &str,
    source_name: &str,
    title: &str,
    url: &str,
    thumb: &str,
) -> Option<Candidate> {
    if !url.starts_with("https://") {
        return None;
    }
    Some(Candidate {
        id: id_for(url),
        title: if title.trim().is_empty() {
            source_name.to_string()
        } else {
            title.trim().to_string()
        },
        source_id: source_id.into(),
        source_name: source_name.into(),
        url: url.into(),
        thumb: if thumb.starts_with("https://") {
            thumb.into()
        } else {
            url.into()
        },
        thumb_local: None,
        local_path: None,
    })
}

pub fn http_client() -> reqwest::blocking::Client {
    match reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .user_agent("WallpaperMoe/2.0 (Windows desktop app)")
        .build()
    {
        Ok(c) => c,
        Err(_) => reqwest::blocking::Client::new(),
    }
}

fn get_json(client: &reqwest::blocking::Client, url: &str) -> Result<Value, String> {
    let resp = client
        .get(url)
        .send()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status();
    let text = resp.text().map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("HTTP {status}"));
    }
    serde_json::from_str(&text).map_err(|e| format!("Bad response: {e}"))
}

fn get_text(client: &reqwest::blocking::Client, url: &str) -> Result<String, String> {
    let resp = client
        .get(url)
        .send()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status();
    let text = resp.text().map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("HTTP {status}"));
    }
    Ok(text)
}

fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn collect_strings(v: &Value, keys: &[&str], out: &mut Vec<String>) {
    match v {
        Value::Object(map) => {
            for (k, val) in map {
                if keys.contains(&k.as_str()) {
                    if let Some(s) = val.as_str() {
                        out.push(s.to_string());
                    }
                }
                collect_strings(val, keys, out);
            }
        }
        Value::Array(arr) => {
            for item in arr {
                collect_strings(item, keys, out);
            }
        }
        _ => {}
    }
}

fn strings_named(v: &Value, keys: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    collect_strings(v, keys, &mut out);
    out
}

type FetchFn = fn(&reqwest::blocking::Client, &Settings) -> Result<Vec<Candidate>, String>;

pub struct SourceInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub needs_key: bool,
    pub fetch: FetchFn,
}

pub fn source_catalog() -> Vec<SourceInfo> {
    vec![
        SourceInfo { id: "bing", name: "Bing Daily", desc: "Microsoft's daily photo, full-screen 1920×1080+", needs_key: false, fetch: fetch_bing },
        SourceInfo { id: "spotlight", name: "Windows Spotlight", desc: "Curated Spotlight photos from Microsoft's feed", needs_key: false, fetch: fetch_spotlight },
        SourceInfo { id: "wallhaven", name: "Wallhaven", desc: "Huge SFW wallpaper archive — uses your search box", needs_key: false, fetch: fetch_wallhaven },
        SourceInfo { id: "picsum", name: "Picsum", desc: "Beautiful stock photography, always 1920×1080", needs_key: false, fetch: fetch_picsum },
        SourceInfo { id: "nekos", name: "Nekos.best", desc: "Anime wallpapers — moe approved", needs_key: false, fetch: fetch_nekos },
        SourceInfo { id: "wikipedia", name: "Wikipedia POTD", desc: "Featured picture of the day from Wikimedia", needs_key: false, fetch: fetch_wikipedia },
        SourceInfo { id: "unsplash", name: "Unsplash", desc: "Pro photography — uses your search box", needs_key: false, fetch: fetch_unsplash },
        SourceInfo { id: "pixel", name: "Google Pixel", desc: "Stock wallpapers from Pixel phones", needs_key: false, fetch: fetch_pixel },
        SourceInfo { id: "owalls", name: "OWalls", desc: "Minimal light & dark abstract wallpapers", needs_key: false, fetch: fetch_owalls },
        SourceInfo { id: "lemmy", name: "Lemmy pics", desc: "Community-shared photos from lemmy.world", needs_key: false, fetch: fetch_lemmy },
        SourceInfo { id: "peapix", name: "Spotlight Archive", desc: "Years of past Windows Spotlight images", needs_key: false, fetch: fetch_peapix },
        SourceInfo { id: "pixabay", name: "Pixabay", desc: "Free stock photos — needs a free API key", needs_key: true, fetch: fetch_pixabay },
        SourceInfo { id: "pexels", name: "Pexels", desc: "Free stock photos — needs a free API key", needs_key: true, fetch: fetch_pexels },
        SourceInfo { id: "custom", name: "Custom HTTPS feed", desc: "Your own image URL, JSON feed or text list", needs_key: false, fetch: fetch_custom },
        SourceInfo { id: "local", name: "Local folders", desc: "Images from folders you add", needs_key: false, fetch: fetch_local },
    ]
}

pub fn fetch_source(
    client: &reqwest::blocking::Client,
    settings: &Settings,
    source_id: &str,
) -> Result<Vec<Candidate>, String> {
    for info in source_catalog() {
        if info.id == source_id {
            return (info.fetch)(client, settings);
        }
    }
    Err(format!("Unknown source: {source_id}"))
}

/// Fetches candidates from every enabled source IN PARALLEL (for the Discover
/// gallery). Each source runs on its own thread with its own HTTP client, so a
/// slow source can never block the others. Errors are collected, never fatal.
pub fn discover(settings: &Settings) -> (Vec<Candidate>, Vec<(String, String)>) {
    // Silently drop ids that are no longer in the catalog (e.g. removed sources
    // still present in an older settings.json).
    let enabled: Vec<String> = settings
        .enabled_sources
        .iter()
        .filter(|id| known_source(id))
        .cloned()
        .collect();
    let ids = shuffled(&enabled);
    let results: Vec<(String, Result<Vec<Candidate>, String>)> = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for id in &ids {
            let settings_ref = settings;
            handles.push(scope.spawn(move || {
                let client = http_client();
                let mut cands = fetch_source(&client, settings_ref, id).map(|mut v| {
                    // shuffle within source for variety
                    for i in (1..v.len()).rev() {
                        v.swap(i, random_below(i + 1));
                    }
                    // 1) Landscape filter first (cheap header-only dimension
                    //    probes): this is a laptop/desktop app, so portrait
                    //    images are dropped before any thumbnail work.
                    //    Cap probes at 24/source — some providers return hundreds.
                    v.truncate(24);
                    v.retain(|c| candidate_is_landscape(c, &client));
                    v.truncate(12);
                    // 2) Local cached thumbnails only for survivors whose
                    //    provider gave no cheap thumbnail (thumb == full image),
                    //    plus local files. Persisted on disk for fast browsing.
                    for c in v.iter_mut() {
                        prepare_thumb(c, &client);
                    }
                    v
                });
                (id.clone(), cands)
            }));
        }
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| ("unknown".into(), Err("thread panicked".into()))))
            .collect()
    });

    let mut all = Vec::new();
    let mut errors = Vec::new();
    for (id, res) in results {
        match res {
            Ok(cands) => all.extend(cands),
            Err(e) => errors.push((id, e)),
        }
    }
    // Interleave by source round-robin so the grid mixes sources.
    (interleave(all), errors)
}

fn interleave(cands: Vec<Candidate>) -> Vec<Candidate> {
    let mut groups: Vec<Vec<Candidate>> = Vec::new();
    for c in cands {
        if let Some(g) = groups.iter_mut().find(|g| {
            g.first().map(|f| f.source_id.clone()).unwrap_or_default() == c.source_id
        }) {
            g.push(c);
        } else {
            groups.push(vec![c]);
        }
    }
    let mut out = Vec::new();
    loop {
        let mut progressed = false;
        for g in groups.iter_mut() {
            if !g.is_empty() {
                out.push(g.remove(0));
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }
    out
}

/// Phase 2 (survivors only): generate a disk-cached local thumbnail where the
/// provider gave no cheap thumbnail (thumb == full image) or for local files.
/// Providers with real thumbnails (Wallhaven, Picsum, Bing, Unsplash…) keep
/// using their CDN thumbnail — already fast after the first load.
fn prepare_thumb(c: &mut Candidate, client: &reqwest::blocking::Client) {
    if let Some(local) = &c.local_path {
        if let Some(t) = crate::wallpaper::ensure_local_thumb(Path::new(local)) {
            c.thumb_local = Some(t.to_string_lossy().to_string());
        }
        return;
    }
    if !c.url.is_empty() && c.thumb == c.url {
        if let Some((path, _)) = crate::wallpaper::cached_thumb(client, &c.url) {
            c.thumb_local = Some(path.to_string_lossy().to_string());
        }
    }
}

/// Desktop/laptop apps need landscape wallpapers. Cheap header-only dimension
/// probe (first 256 KB remotely; file header locally). Unknown dimensions
/// fail open (candidate kept).
fn candidate_is_landscape(c: &Candidate, client: &reqwest::blocking::Client) -> bool {
    if let Some(local) = &c.local_path {
        if let Some((w, h)) = crate::wallpaper::dims_of(Path::new(local)) {
            return w >= h;
        }
        return true;
    }
    let key = if c.thumb.starts_with("https://") && c.thumb != c.url {
        &c.thumb
    } else {
        &c.url
    };
    if key.is_empty() {
        return true;
    }
    match crate::wallpaper::remote_dims(client, key) {
        Some((w, h)) => w >= h,
        None => true,
    }
}

/// Picks ONE random candidate from a random enabled source (used by Auto mode / --next).
pub fn pick_random(settings: &Settings) -> Result<Candidate, String> {
    let enabled: Vec<String> = settings
        .enabled_sources
        .iter()
        .filter(|id| known_source(id))
        .cloned()
        .collect();
    if enabled.is_empty() {
        return Err("No sources are enabled. Turn on at least one source first.".into());
    }
    let client = http_client();
    let mut errors: Vec<String> = Vec::new();
    for id in shuffled(&enabled) {
        match fetch_source(&client, settings, &id) {
            Ok(cands) if !cands.is_empty() => {
                // Landscape only, and don't immediately repeat the current picture.
                let mut pool: Vec<Candidate> = shuffled(&cands)
                    .into_iter()
                    .take(24)
                    .filter(|c| candidate_is_landscape(c, &client))
                    .collect();
                if pool.is_empty() {
                    errors.push(format!("{id}: only portrait images right now"));
                    continue;
                }
                if pool.len() > 1 && !settings.last_applied_url.is_empty() {
                    pool.retain(|c| c.url != settings.last_applied_url || c.local_path.is_some());
                    if pool.is_empty() {
                        continue;
                    }
                }
                let idx = random_below(pool.len());
                return Ok(pool[idx].clone());
            }
            Ok(_) => errors.push(format!("{id}: no images returned")),
            Err(e) => errors.push(format!("{id}: {e}")),
        }
    }
    Err(format!("All sources failed. {}", errors.join(" · ")))
}

// ---------------------------------------------------------------- providers

fn fetch_bing(client: &reqwest::blocking::Client, s: &Settings) -> Result<Vec<Candidate>, String> {
    let market = {
        let m = s.bing_market.trim();
        if m.len() == 5 { m.to_string() } else { "en-US".into() }
    };
    let url = format!("https://www.bing.com/HPImageArchive.aspx?format=js&idx=0&n=16&mkt={market}");
    let v = get_json(client, &url)?;
    let mut out = Vec::new();
    if let Some(images) = v.get("images").and_then(|i| i.as_array()) {
        for img in images {
            let raw = img.get("url").and_then(|u| u.as_str()).unwrap_or("");
            let full = if raw.starts_with('/') {
                format!("https://www.bing.com{raw}")
            } else {
                raw.to_string()
            };
            let thumb = full.replace("1920x1080", "640x360");
            // Global quality: ask Bing for a bigger render when 2K/4K is selected
            // (falls back to the API's 1920×1080 if Bing has no such size).
            let full = match s.quality.as_str() {
                "1440p" => full.replace("1920x1080", "2560x1440"),
                "2160p" => full.replace("1920x1080", "3840x2160"),
                _ => full,
            };
            let title = img.get("copyright").and_then(|c| c.as_str()).unwrap_or("Bing daily");
            if let Some(c) = cand("bing", "Bing Daily", title, &full, &thumb) {
                out.push(c);
            }
        }
    }
    Ok(out)
}

fn fetch_spotlight(client: &reqwest::blocking::Client, _s: &Settings) -> Result<Vec<Candidate>, String> {
    let url = "https://fd.api.iris.microsoft.com/v4/api/selection?country=US&locale=en-US&fmt=json&placement=88000820&bcnt=16";
    let mut out = Vec::new();
    if let Ok(text) = get_text(client, url) {
        if let Ok(outer) = serde_json::from_str::<Value>(&text) {
            for item in strings_named(&outer, &["item"]) {
                if let Ok(parsed) = serde_json::from_str::<Value>(&item) {
                    for a in strings_named(&parsed, &["asset"]) {
                        if let Some(c) = cand("spotlight", "Windows Spotlight", "Windows Spotlight", &a, &a) {
                            out.push(c);
                        }
                    }
                }
            }
        }
    }
    if out.is_empty() {
        // Fallback: scan the local Spotlight asset cache that Windows already downloaded.
        out.extend(local_spotlight_assets());
    }
    Ok(out)
}

fn local_spotlight_assets() -> Vec<Candidate> {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let dir = Path::new(&base).join(r"Packages\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\LocalState\Assets");
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            let is_img = p
                .extension()
                .map(|x| ["jpg", "jpeg", "png"].contains(&x.to_string_lossy().to_lowercase().as_str()))
                .unwrap_or(false);
            let big = std::fs::metadata(&p).map(|m| m.len() > 80_000).unwrap_or(false);
            if p.is_file() && is_img && big {
                out.push(Candidate {
                    id: id_for(&p.to_string_lossy()),
                    title: "Windows Spotlight (on-device)".into(),
                    source_id: "spotlight".into(),
                    source_name: "Windows Spotlight".into(),
                    url: String::new(),
                    thumb: String::new(),
                    thumb_local: None,
                    local_path: Some(p.to_string_lossy().to_string()),
                });
            }
        }
    }
    out
}

fn fetch_wallhaven(client: &reqwest::blocking::Client, s: &Settings) -> Result<Vec<Candidate>, String> {
    let q = if s.query.trim().is_empty() { "nature" } else { s.query.trim() };
    let (qw, qh) = quality_dims(s);
    let url = format!(
        "https://wallhaven.cc/api/v1/search?q={}&categories=100&purity=100&sorting=random&atleast={qw}x{qh}&page={}",
        enc(q),
        random_below(20) + 1
    );
    let v = get_json(client, &url)?;
    let mut out = Vec::new();
    if let Some(data) = v.get("data").and_then(|d| d.as_array()) {
        for item in data {
            let full = item.get("path").and_then(|p| p.as_str()).unwrap_or("");
            let thumb = item
                .get("thumbs")
                .and_then(|t| t.get("large"))
                .and_then(|t| t.as_str())
                .unwrap_or(full);
            let title = item
                .get("id")
                .and_then(|i| i.as_str())
                .map(|id| format!("Wallhaven #{id}"))
                .unwrap_or_else(|| "Wallhaven".into());
            if let Some(c) = cand("wallhaven", "Wallhaven", &title, full, thumb) {
                out.push(c);
            }
        }
    }
    Ok(out)
}

fn fetch_picsum(_client: &reqwest::blocking::Client, s: &Settings) -> Result<Vec<Candidate>, String> {
    // Seed-based Picsum URLs always resolve (the /v2/list pagination is easy to
    // overshoot, which silently returned empty). Same seed = same photo at any size.
    let (w, h) = quality_dims(s);
    let base_seed = random_below(100_000);
    let mut out = Vec::new();
    for i in 0..12 {
        let seed = base_seed + i * 7919;
        let full = format!("https://picsum.photos/seed/{seed}/{w}/{h}");
        let thumb = format!("https://picsum.photos/seed/{seed}/640/360");
        if let Some(c) = cand("picsum", "Picsum", "Picsum photo", &full, &thumb) {
            out.push(c);
        }
    }
    Ok(out)
}

fn fetch_nekos(client: &reqwest::blocking::Client, _s: &Settings) -> Result<Vec<Candidate>, String> {
    let v = get_json(client, "https://nekos.best/api/v2/neko?amount=20")?;
    let mut out = Vec::new();
    for u in strings_named(&v, &["url"]) {
        if let Some(c) = cand("nekos", "Nekos.best", "Nekos.best anime", &u, &u) {
            out.push(c);
        }
    }
    Ok(out)
}

fn fetch_wikipedia(client: &reqwest::blocking::Client, _s: &Settings) -> Result<Vec<Candidate>, String> {
    // Walk back a few days until a featured feed with an image answers.
    let now_days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_secs() / 86400) as i64)
        .unwrap_or(0);
    for ago in 0..3 {
        let (y, m, d) = civil_date(now_days - ago);
        let url = format!("https://api.wikimedia.org/feed/v1/wikipedia/en/featured/{y:04}/{m:02}/{d:02}");
        if let Ok(v) = get_json(client, &url) {
            let mut urls = strings_named(&v, &["source"]);
            urls.retain(|u| u.starts_with("https://") && (u.contains(".jpg") || u.contains(".png") || u.contains(".webp")));
            let mut out = Vec::new();
            for u in urls {
                if let Some(c) = cand("wikipedia", "Wikipedia POTD", "Wikipedia Picture of the Day", &u, &u) {
                    out.push(c);
                }
            }
            if !out.is_empty() {
                return Ok(out);
            }
        }
    }
    Ok(Vec::new())
}

pub(crate) fn civil_date(days_since_epoch: i64) -> (i64, u32, u32) {
    // Howard Hinnant's civil_from_days algorithm.
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn fetch_unsplash(client: &reqwest::blocking::Client, s: &Settings) -> Result<Vec<Candidate>, String> {
    let q = if s.query.trim().is_empty() { "wallpaper" } else { s.query.trim() };
    let url = format!("https://unsplash.com/napi/photos/random?count=24&content_filter=high&query={}", enc(q));
    let v = get_json(client, &url)?;
    let mut out = Vec::new();
    let items: Vec<Value> = v
        .as_array()
        .cloned()
        .unwrap_or_else(|| vec![v.clone()]);
    for item in &items {
        let raw = item
            .get("urls")
            .and_then(|u| u.get("raw"))
            .and_then(|r| r.as_str())
            .unwrap_or("");
        if raw.is_empty() {
            continue;
        }
        let (qw, _) = quality_dims(s);
        let full = format!("{raw}&w={qw}&q=85&fm=jpg&fit=crop");
        let thumb = format!("{raw}&w=640&q=70&fm=jpg&fit=crop");
        let title = item
            .get("alt_description")
            .and_then(|a| a.as_str())
            .unwrap_or("Unsplash");
        if let Some(c) = cand("unsplash", "Unsplash", title, &full, &thumb) {
            out.push(c);
        }
    }
    Ok(out)
}

fn fetch_pixel(client: &reqwest::blocking::Client, _s: &Settings) -> Result<Vec<Candidate>, String> {
    let v = get_json(client, "https://api.github.com/repos/wacko1805/Pixel-Wallpapers/git/trees/main?recursive=1")?;
    let mut out = Vec::new();
    for p in strings_named(&v, &["path"]) {
        let low = p.to_ascii_lowercase();
        if low.ends_with(".jpg") || low.ends_with(".png") {
            let encoded = p.split('/').map(enc).collect::<Vec<_>>().join("/");
            let full = format!("https://raw.githubusercontent.com/wacko1805/Pixel-Wallpapers/main/{encoded}");
            let name = p.rsplit('/').next().unwrap_or("Pixel wallpaper");
            if let Some(c) = cand("pixel", "Google Pixel", name, &full, &full) {
                out.push(c);
            }
        }
    }
    Ok(out)
}

fn fetch_owalls(client: &reqwest::blocking::Client, _s: &Settings) -> Result<Vec<Candidate>, String> {
    let text = get_text(client, "https://gist.githubusercontent.com/tanujnotes/85e2d0343ace71e76615ac346fbff82b/raw")?;
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for u in strings_named(&v, &["light", "dark"]) {
        if let Some(c) = cand("owalls", "OWalls", "OWalls minimal", &u, &u) {
            out.push(c);
        }
    }
    Ok(out)
}

fn fetch_lemmy(client: &reqwest::blocking::Client, _s: &Settings) -> Result<Vec<Candidate>, String> {
    let v = get_json(client, "https://lemmy.ml/api/v3/post/list?community_name=pics%40lemmy.world&limit=50&sort=New")?;
    let mut out = Vec::new();
    for u in strings_named(&v, &["thumbnail_url"]) {
        let full = u.replace("/api/v3/image_proxy?", "https://lemmy.ml/api/v3/image_proxy?");
        if let Some(c) = cand("lemmy", "Lemmy pics", "r/pics via Lemmy", &full, &full) {
            out.push(c);
        }
    }
    Ok(out)
}

fn fetch_peapix(client: &reqwest::blocking::Client, _s: &Settings) -> Result<Vec<Candidate>, String> {
    let url = format!("https://peapix.com/spotlight/feed?n=24&_={}", random_below(1_000_000_000));
    let v = get_json(client, &url)?;
    let mut out = Vec::new();
    for u in strings_named(&v, &["fullUrl"]) {
        if let Some(c) = cand("peapix", "Spotlight Archive", "Spotlight archive", &u, &u) {
            out.push(c);
        }
    }
    Ok(out)
}

fn fetch_pixabay(client: &reqwest::blocking::Client, s: &Settings) -> Result<Vec<Candidate>, String> {
    let key = s.pixabay_key.trim();
    if key.is_empty() {
        return Err("Add your free Pixabay API key in Sources.".into());
    }
    let q = if s.query.trim().is_empty() { "wallpaper" } else { s.query.trim() };
    let url = format!(
        "https://pixabay.com/api/?key={}&q={}&image_type=photo&safesearch=true&per_page=30",
        enc(key),
        enc(q)
    );
    let v = get_json(client, &url)?;
    let mut out = Vec::new();
    if let Some(hits) = v.get("hits").and_then(|h| h.as_array()) {
        for h in hits {
            // Quality: 1080p+ prefers Pixabay's full-HD rendition when available.
            let full = if s.quality == "auto" {
                h.get("largeImageURL").and_then(|u| u.as_str()).unwrap_or("")
            } else {
                h.get("fullHDURL")
                    .and_then(|u| u.as_str())
                    .filter(|u| !u.is_empty())
                    .or_else(|| h.get("largeImageURL").and_then(|u| u.as_str()))
                    .unwrap_or("")
            };
            let thumb = h.get("webformatURL").and_then(|u| u.as_str()).unwrap_or(full);
            if let Some(c) = cand("pixabay", "Pixabay", "Pixabay photo", full, thumb) {
                out.push(c);
            }
        }
    }
    Ok(out)
}

fn fetch_pexels(client: &reqwest::blocking::Client, s: &Settings) -> Result<Vec<Candidate>, String> {
    let key = s.pexels_key.trim();
    if key.is_empty() {
        return Err("Add your free Pexels API key in Sources.".into());
    }
    let q = if s.query.trim().is_empty() { "wallpaper" } else { s.query.trim() };
    let url = format!(
        "https://api.pexels.com/v1/search?query={}&orientation=landscape&per_page=30",
        enc(q)
    );
    let resp = client
        .get(&url)
        .header("Authorization", key)
        .send()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status();
    let text = resp.text().map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("HTTP {status}"));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    if let Some(photos) = v.get("photos").and_then(|p| p.as_array()) {
        for ph in photos {
            let src = ph.get("src");
            // Quality: 2K/4K picks Pexels' original file; Auto/1080p uses large2x.
            let full = if s.quality == "1440p" || s.quality == "2160p" {
                src.and_then(|x| x.get("original"))
                    .and_then(|u| u.as_str())
                    .filter(|u| !u.is_empty())
                    .or_else(|| src.and_then(|x| x.get("large2x")).and_then(|u| u.as_str()))
                    .unwrap_or("")
            } else {
                src.and_then(|x| x.get("large2x"))
                    .and_then(|u| u.as_str())
                    .unwrap_or("")
            };
            let thumb = src
                .and_then(|x| x.get("medium"))
                .and_then(|u| u.as_str())
                .unwrap_or(full);
            let title = ph.get("alt").and_then(|a| a.as_str()).unwrap_or("Pexels photo");
            if let Some(c) = cand("pexels", "Pexels", title, full, thumb) {
                out.push(c);
            }
        }
    }
    Ok(out)
}

fn fetch_custom(client: &reqwest::blocking::Client, s: &Settings) -> Result<Vec<Candidate>, String> {
    let custom = s.custom_url.trim();
    if custom.is_empty() {
        return Err("Add a custom HTTPS URL in Sources.".into());
    }
    if !custom.starts_with("https://") {
        return Err("Custom source URLs must use HTTPS.".into());
    }
    let resp = client
        .get(custom)
        .send()
        .map_err(|e| format!("Network error: {e}"))?;
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let body = resp.bytes().map_err(|e| e.to_string())?;
    if ct.to_ascii_lowercase().starts_with("image/") {
        let dir = crate::settings::cache_dir();
        let _ = std::fs::create_dir_all(&dir);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let ext = if ct.contains("png") { "png" } else if ct.contains("webp") { "webp" } else { "jpg" };
        let path = dir.join(format!("custom-{stamp}.{ext}"));
        std::fs::write(&path, &body).map_err(|e| e.to_string())?;
        return Ok(vec![Candidate {
            id: id_for(custom),
            title: "Custom image".into(),
            source_id: "custom".into(),
            source_name: "Custom source".into(),
            url: String::new(),
            thumb: String::new(),
            thumb_local: None,
            local_path: Some(path.to_string_lossy().to_string()),
        }]);
    }
    let text = String::from_utf8_lossy(&body).to_string();
    let mut urls = match serde_json::from_str::<Value>(&text) {
        Ok(v) => strings_named(&v, &["url", "image_url", "imageUrl", "src", "path", "hdurl"]),
        Err(_) => Vec::new(),
    };
    if urls.is_empty() {
        urls.extend(
            text.lines()
                .map(str::trim)
                .filter(|l| l.starts_with("https://"))
                .map(str::to_string),
        );
    }
    urls.retain(|u| u.starts_with("https://"));
    urls.dedup();
    let mut out = Vec::new();
    for u in urls {
        if let Some(c) = cand("custom", "Custom source", "Custom source", &u, &u) {
            out.push(c);
        }
    }
    Ok(out)
}

fn fetch_local(_client: &reqwest::blocking::Client, s: &Settings) -> Result<Vec<Candidate>, String> {
    if s.local_folders.is_empty() {
        return Err("Add a local folder in Sources.".into());
    }
    let mut out = Vec::new();
    for folder in &s.local_folders {
        out.extend(scan_folder(folder));
    }
    Ok(out)
}

pub fn scan_folder(folder: &str) -> Vec<Candidate> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(folder) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && is_supported_image(&p) {
                out.push(local_candidate(&p, "Local folder", "local"));
            }
        }
    }
    out.sort_by(|a, b| a.title.cmp(&b.title));
    out
}

pub fn local_candidate(path: &Path, source_name: &str, source_id: &str) -> Candidate {
    Candidate {
        id: id_for(&path.to_string_lossy()),
        title: path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Image".into()),
        source_id: source_id.into(),
        source_name: source_name.into(),
        url: String::new(),
        thumb: String::new(),
        thumb_local: None,
        local_path: Some(path.to_string_lossy().to_string()),
    }
}

pub fn is_supported_image(path: &Path) -> bool {
    path.extension()
        .map(|x| {
            let e = x.to_string_lossy().to_lowercase();
            ["jpg", "jpeg", "png", "webp", "bmp", "gif"].contains(&e.as_str())
        })
        .unwrap_or(false)
}
