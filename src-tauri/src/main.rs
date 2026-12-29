#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod scheduler;
mod settings;
mod sources;
mod wallpaper;

use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use settings::Settings;
use sources::Candidate;

pub struct AppState {
    pub settings: Mutex<Settings>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverResult {
    pub candidates: Vec<Candidate>,
    pub errors: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyInfo {
    pub title: String,
    pub source_name: String,
    pub path: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryItem {
    pub name: String,
    pub path: String,
    pub thumb_path: Option<String>,
    pub folder: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceMeta {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub needs_key: bool,
}

#[tauri::command]
fn get_settings(state: tauri::State<'_, AppState>) -> Settings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
fn save_settings(state: tauri::State<'_, AppState>, new_settings: Settings) -> Result<(), String> {
    *state.settings.lock().unwrap() = new_settings.clone();
    settings::save(&new_settings)
}

fn gallery_fingerprint(s: &Settings) -> String {
    settings::hash_str(&format!(
        "{:?}|{}|{}|{}",
        s.enabled_sources, s.query, s.bing_market, s.quality
    ))
}

fn gallery_cache_path() -> std::path::PathBuf {
    settings::cache_dir().join("gallery.json")
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct GalleryCacheFile {
    fingerprint: String,
    result: DiscoverResult,
}

fn effective_settings(s: &Settings, only: &Option<String>) -> Settings {
    let mut s = s.clone();
    if let Some(id) = only {
        if !id.is_empty() {
            s.enabled_sources = vec![id.clone()];
        }
    }
    s
}

#[tauri::command]
async fn discover(
    state: tauri::State<'_, AppState>,
    only: Option<String>,
) -> Result<DiscoverResult, String> {
    let base = state.settings.lock().unwrap().clone();
    let s = effective_settings(&base, &only);
    let fingerprint = gallery_fingerprint(&s);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let (candidates, errors) = sources::discover(&s);
        DiscoverResult { candidates, errors }
    })
    .await
    .map_err(|e| e.to_string())?;
    // Persist for instant next launch (the frontend decides when to re-fetch).
    let cache = GalleryCacheFile {
        fingerprint,
        result: result.clone(),
    };
    if let Ok(text) = serde_json::to_string(&cache) {
        let _ = std::fs::create_dir_all(settings::cache_dir());
        let _ = std::fs::write(gallery_cache_path(), text);
    }
    Ok(result)
}

/// Returns the last fetched gallery instantly if it still matches the current
/// settings (enabled sources / query / quality); the frontend then re-fetches
/// in the background. This is what makes launching the app feel instant.
#[tauri::command]
fn cached_discover(state: tauri::State<'_, AppState>, only: Option<String>) -> Option<DiscoverResult> {
    let base = state.settings.lock().unwrap().clone();
    let expected = gallery_fingerprint(&effective_settings(&base, &only));
    let text = std::fs::read_to_string(gallery_cache_path()).ok()?;
    let cache: GalleryCacheFile = serde_json::from_str(&text).ok()?;
    if cache.fingerprint == expected {
        Some(cache.result)
    } else {
        None
    }
}

#[tauri::command]
async fn apply_candidate(
    state: tauri::State<'_, AppState>,
    candidate: Candidate,
) -> Result<ApplyInfo, String> {
    let s = state.settings.lock().unwrap().clone();
    let info = tauri::async_runtime::spawn_blocking(move || apply_inner(&s, &candidate))
        .await
        .map_err(|e| e.to_string())??;
    // Remember last applied for the UI header.
    {
        let mut guard = state.settings.lock().unwrap();
        guard.last_applied_title = info.title.clone();
        guard.last_applied_source = info.source_name.clone();
        guard.last_applied_url = info.url.clone();
        let _ = settings::save(&guard.clone());
    }
    Ok(info)
}

fn apply_inner(s: &Settings, candidate: &Candidate) -> Result<ApplyInfo, String> {
    let path = if let Some(local) = &candidate.local_path {
        Path::new(local).to_path_buf()
    } else if !candidate.url.is_empty() {
        let client = sources::http_client();
        wallpaper::download_to_cache(&client, &candidate.url)?
    } else {
        return Err("This item has no image location.".into());
    };
    wallpaper::apply_file(&path, &s.fit)?;
    Ok(ApplyInfo {
        title: candidate.title.clone(),
        source_name: candidate.source_name.clone(),
        path: path.to_string_lossy().to_string(),
        url: candidate.url.clone(),
    })
}

#[tauri::command]
async fn next_random(state: tauri::State<'_, AppState>) -> Result<ApplyInfo, String> {
    let s = state.settings.lock().unwrap().clone();
    let info = tauri::async_runtime::spawn_blocking(move || {
        let cand = sources::pick_random(&s)?;
        apply_inner(&s, &cand)
    })
    .await
    .map_err(|e| e.to_string())??;
    {
        let mut guard = state.settings.lock().unwrap();
        guard.last_applied_title = info.title.clone();
        guard.last_applied_source = info.source_name.clone();
        guard.last_applied_url = info.url.clone();
        let _ = settings::save(&guard.clone());
    }
    Ok(info)
}

fn sanitize_file_base(title: &str) -> String {
    let safe: String = title
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' })
        .collect::<String>()
        .trim()
        .chars()
        .take(70)
        .collect();
    let safe = safe.trim_matches('.').to_string();
    if safe.is_empty() { "wallpaper".into() } else { safe }
}

/// Downloads the full-quality image into a user-chosen folder (the "Download hi-res" button).
#[tauri::command]
async fn save_to_folder(candidate: Candidate, folder: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = Path::new(&folder);
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let (bytes, ext) = if let Some(local) = &candidate.local_path {
            let p = Path::new(local);
            let ext = p
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_else(|| "jpg".into());
            (std::fs::read(p).map_err(|e| e.to_string())?, ext)
        } else if !candidate.url.is_empty() {
            // Reuse the persistent image cache when we already have this exact URL.
            let client = sources::http_client();
            let cached = wallpaper::download_to_cache(&client, &candidate.url)?;
            let ext = cached
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_else(|| wallpaper::ext_for_url(&candidate.url));
            (std::fs::read(&cached).map_err(|e| e.to_string())?, ext)
        } else {
            return Err("Nothing to download for this item.".into());
        };
        let base = sanitize_file_base(&candidate.title);
        let mut dest = dir.join(format!("{base}.{ext}"));
        let mut n = 1;
        while dest.exists() {
            dest = dir.join(format!("{base}-{n}.{ext}"));
            n += 1;
        }
        std::fs::write(&dest, &bytes).map_err(|e| e.to_string())?;
        Ok(dest.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn save_to_library(
    candidate: Candidate,
    kind: String,
) -> Result<String, String> {
    if kind != "favorites" && kind != "saved" {
        return Err("Unknown library folder.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let dir = settings::library_dir(&kind);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let (bytes, ext) = if let Some(local) = &candidate.local_path {
            let p = Path::new(local);
            let ext = p
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_else(|| "jpg".into());
            (std::fs::read(p).map_err(|e| e.to_string())?, ext)
        } else if !candidate.url.is_empty() {
            let client = sources::http_client();
            let resp = client
                .get(&candidate.url)
                .send()
                .map_err(|e| format!("Download failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("Download failed: HTTP {}", resp.status()));
            }
            let clean = candidate.url.split(['?', '#']).next().unwrap_or("");
            let ext = ["jpg", "jpeg", "png", "webp", "bmp", "gif"]
                .iter()
                .find(|e| clean.to_ascii_lowercase().ends_with(&format!(".{e}")))
                .map(|e| e.to_string())
                .unwrap_or_else(|| "jpg".into());
            (resp.bytes().map_err(|e| e.to_string())?.to_vec(), ext)
        } else {
            return Err("Nothing to save for this item.".into());
        };
        let safe = candidate
            .title
            .chars()
            .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' })
            .collect::<String>()
            .trim()
            .chars()
            .take(60)
            .collect::<String>();
        let name = format!("{}.{}", if safe.is_empty() { "wallpaper".into() } else { safe.clone() }, ext);
        let mut dest = dir.join(&name);
        let mut n = 1;
        while dest.exists() {
            dest = dir.join(format!(
                "{}-{}.{}",
                safe.trim_end_matches('.'),
                n,
                ext
            ));
            n += 1;
        }
        std::fs::write(&dest, &bytes).map_err(|e| e.to_string())?;
        Ok(dest.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_library(
    state: tauri::State<'_, AppState>,
    kind: String,
) -> Result<Vec<LibraryItem>, String> {
    // Runs off the UI thread: thumbnail generation for Favorites/Saved can
    // take a moment on first visit (then it's disk-cached forever).
    let folders = state.settings.lock().unwrap().local_folders.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut items = Vec::new();
        // Favorites/Saved are small managed sets the user curated — generate
        // lightweight cached thumbs for them. "My folders" can be huge, so
        // those stream lazily as originals (thumb_path stays None).
        let make_thumbs = kind == "favorites" || kind == "saved";
        let mut push_dir = |dir: &Path, label: &str, items: &mut Vec<LibraryItem>| {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_file() && sources::is_supported_image(&p) {
                        let thumb_path = if make_thumbs {
                            wallpaper::ensure_local_thumb(&p)
                                .map(|t| t.to_string_lossy().to_string())
                        } else {
                            None
                        };
                        items.push(LibraryItem {
                            name: p
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default(),
                            path: p.to_string_lossy().to_string(),
                            thumb_path,
                            folder: label.to_string(),
                        });
                    }
                }
            }
        };
        match kind.as_str() {
            "favorites" => push_dir(&settings::library_dir("favorites"), "Favorites", &mut items),
            "saved" => push_dir(&settings::library_dir("saved"), "Saved for later", &mut items),
            "folders" => {
                for f in &folders {
                    push_dir(Path::new(f), f, &mut items);
                }
            }
            _ => return Err("Unknown library.".into()),
        }
        items.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(items)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Lazily generates (and caches) a small thumbnail for one library image.
/// Called by the frontend only for cards actually scrolled into view.
#[tauri::command]
async fn library_thumb(path: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        wallpaper::ensure_local_thumb(Path::new(&path))
            .map(|t| t.to_string_lossy().to_string())
    })
    .await
    .ok()
    .flatten()
}

/// Deletes a file from Favorites/Saved. Refuses to delete the wallpaper
/// currently on the desktop, and only operates inside the managed folders.
#[tauri::command]
fn delete_library_file(path: String, kind: String) -> Result<(), String> {
    if kind != "favorites" && kind != "saved" {
        return Err("Only Favorites and Saved-for-later files can be removed here.".into());
    }
    if let Some(current) = wallpaper::current_wallpaper_path() {
        if current.to_string_lossy().to_lowercase() == path.to_lowercase() {
            return Err("This is your current wallpaper â€” apply a different one first.".into());
        }
    }
    let dir = settings::library_dir(&kind);
    let target = Path::new(&path);
    let parent_ok = target
        .parent()
        .map(|p| {
            p.to_string_lossy().to_lowercase() == dir.to_string_lossy().to_lowercase()
        })
        .unwrap_or(false);
    if !parent_ok {
        return Err("Refusing to delete outside the app's library folder.".into());
    }
    std::fs::remove_file(target).map_err(|e| format!("Could not remove file: {e}"))
}

#[tauri::command]
async fn pick_folder(initial: Option<String>) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new().set_title("Choose a wallpaper folder");
        if let Some(init) = initial {
            let p = Path::new(&init);
            if p.is_dir() {
                dialog = dialog.set_directory(p);
            }
        }
        dialog
            .pick_folder()
            .map(|p| p.to_string_lossy().to_string())
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
fn source_list() -> Vec<SourceMeta> {
    sources::source_catalog()
        .iter()
        .map(|s| SourceMeta {
            id: s.id.to_string(),
            name: s.name.to_string(),
            desc: s.desc.to_string(),
            needs_key: s.needs_key,
        })
        .collect()
}

#[tauri::command]
fn set_schedule(state: tauri::State<'_, AppState>, enabled: bool, minutes: u32) -> Result<String, String> {
    let result = if enabled && minutes > 0 {
        scheduler::set_schedule(minutes)
    } else {
        scheduler::remove_schedule()
    }?;
    {
        let mut guard = state.settings.lock().unwrap();
        guard.auto_enabled = enabled && minutes > 0;
        guard.interval_minutes = if guard.auto_enabled { minutes } else { 0 };
        let _ = settings::save(&guard.clone());
    }
    Ok(result)
}

#[tauri::command]
fn schedule_status(state: tauri::State<'_, AppState>) -> String {
    let _ = &state;
    scheduler::schedule_status()
}

#[tauri::command]
fn open_data_dir() -> Result<(), String> {
    let dir = settings::base_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer")
        .arg(&dir)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
async fn clear_cache() -> Result<(), String> {
    // Clears everything except the wallpaper currently on screen.
    tauri::async_runtime::spawn_blocking(wallpaper::clear_cache)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cache_info() -> wallpaper::CacheStats {
    // Directory walk off the UI thread so opening Settings never stutters.
    tauri::async_runtime::spawn_blocking(wallpaper::cache_stats)
        .await
        .unwrap_or(wallpaper::CacheStats {
            files: 0,
            size_mb: 0.0,
            images_mb: 0.0,
            thumbs_mb: 0.0,
        })
}

#[tauri::command]
async fn prune_cache_old(hours: u32) -> Result<(usize, f64), String> {
    tauri::async_runtime::spawn_blocking(move || wallpaper::prune_cache(hours))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn open_external(target: String) -> Result<(), String> {
    // ShellExecute-style open via rundll32 for URLs, Explorer for local files.
    if target.starts_with("https://") || target.starts_with("http://") {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", &target])
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    } else {
        std::process::Command::new("explorer")
            .arg(&target)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

#[tauri::command]
fn data_dir() -> String {
    settings::base_dir().to_string_lossy().to_string()
}

/// Silent mode used by Task Scheduler: pick a random enabled source, apply, exit.
/// No window is created in this path.
fn run_next_and_exit() {
    let mut s = settings::load();
    let result = (|| -> Result<ApplyInfo, String> {
        let cand = sources::pick_random(&s)?;
        apply_inner(&s, &cand)
    })();
    if let Ok(info) = &result {
        s.last_applied_title = info.title.clone();
        s.last_applied_source = info.source_name.clone();
        s.last_applied_url = info.url.clone();
        let _ = settings::save(&s);
    }
    let log_path = settings::base_dir().join("next.log");
    let _ = std::fs::create_dir_all(settings::base_dir());
    let line = match &result {
        Ok(info) => format!(
            "{} OK  {} ({})\n",
            timestamp(), info.title, info.source_name
        ),
        Err(e) => format!("{} FAIL {}\n", timestamp(), e),
    };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log_path) {
        use std::io::Write;
        let _ = f.write_all(line.as_bytes());
    }
}

fn timestamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86400) as i64;
    let (y, m, d) = sources::civil_date(days);
    let rem = secs % 86400;
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Diagnostic mode: `WallpaperMoe.exe --probe` fetches every enabled source,
/// writes per-source counts/timings to probe.log beside the EXE, and exits.
/// No window is opened and the wallpaper is NOT changed.
fn run_probe_and_exit() {
    let s = settings::load();
    let started = std::time::Instant::now();
    let (cands, errors) = sources::discover(&s);
    let elapsed = started.elapsed();
    let mut by_source: Vec<(String, usize)> = Vec::new();
    for c in &cands {
        if let Some(entry) = by_source.iter_mut().find(|(id, _)| *id == c.source_name) {
            entry.1 += 1;
        } else {
            by_source.push((c.source_name.clone(), 1));
        }
    }
    let mut lines = format!(
        "{} probe: {} candidates in {:?} ({} sources enabled)\n",
        timestamp(),
        cands.len(),
        elapsed,
        s.enabled_sources.len()
    );
    for (name, n) in &by_source {
        lines.push_str(&format!("  {name}: {n}\n"));
    }
    for (id, e) in &errors {
        lines.push_str(&format!("  ERROR {id}: {e}\n"));
    }
    if cands.is_empty() {
        lines.push_str("  RESULT: no candidates â€” check network or enable other sources.\n");
    } else {
        lines.push_str("  RESULT: OK â€” gallery should load in the app.\n");
    }
    let dir = settings::base_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("probe.log"), lines);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // Auto-rotation entry point: `WallpaperMoe.exe --next` (Task Scheduler).
    if args.iter().any(|a| a == "--next") {
        run_next_and_exit();
        return;
    }
    // Diagnostic entry point: `WallpaperMoe.exe --probe`.
    if args.iter().any(|a| a == "--probe") {
        run_probe_and_exit();
        return;
    }

    let initial = settings::load();

    tauri::Builder::default()
        .manage(AppState {
            settings: Mutex::new(initial),
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            discover,
            cached_discover,
            apply_candidate,
            next_random,
            save_to_library,
            save_to_folder,
            list_library,
            library_thumb,
            delete_library_file,
            pick_folder,
            source_list,
            set_schedule,
            schedule_status,
            open_data_dir,
            open_external,
            clear_cache,
            cache_info,
            prune_cache_old,
            data_dir
        ])
        .run(tauri::generate_context!())
        .expect("error while running WallpaperMoe");
}
