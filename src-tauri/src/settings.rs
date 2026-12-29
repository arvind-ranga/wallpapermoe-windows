use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub enabled_sources: Vec<String>,
    pub query: String,
    pub bing_market: String,
    pub custom_url: String,
    pub local_folders: Vec<String>,
    pub pixabay_key: String,
    pub pexels_key: String,
    pub interval_minutes: u32,
    pub fit: String,
    pub auto_enabled: bool,
    pub last_applied_title: String,
    pub last_applied_source: String,
    pub last_applied_url: String,
    #[serde(default = "default_quality")]
    pub quality: String,
    pub last_download_folder: String,
}

fn default_quality() -> String {
    "auto".into()
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            enabled_sources: vec![
                "bing".into(),
                "spotlight".into(),
                "wallhaven".into(),
                "picsum".into(),
                "nekos".into(),
                "wikipedia".into(),
                "unsplash".into(),
                "pixel".into(),
            ],
            query: String::new(),
            bing_market: "en-US".into(),
            custom_url: String::new(),
            local_folders: Vec::new(),
            pixabay_key: String::new(),
            pexels_key: String::new(),
            interval_minutes: 0,
            fit: "fill".into(),
            auto_enabled: false,
            last_applied_title: String::new(),
            last_applied_source: String::new(),
            last_applied_url: String::new(),
            quality: "auto".into(),
            last_download_folder: String::new(),
        }
    }
}

/// Portable data dir: beside the exe when writable, else %LOCALAPPDATA%\WallpaperMoe.
pub fn base_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let probe = dir.join(".wallpapermoe-write-test");
            if std::fs::write(&probe, b"ok").is_ok() {
                let _ = std::fs::remove_file(&probe);
                return dir.to_path_buf();
            }
        }
    }
    let local = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(local).join("WallpaperMoe")
}

pub fn settings_path() -> PathBuf {
    base_dir().join("settings.json")
}

pub fn load() -> Settings {
    match std::fs::read(settings_path()) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(_) => Settings::default(),
    }
}

pub fn save(settings: &Settings) -> Result<(), String> {
    let dir = base_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(settings_path(), text).map_err(|e| e.to_string())
}

pub fn library_dir(kind: &str) -> PathBuf {
    base_dir().join(kind)
}

pub fn cache_dir() -> PathBuf {
    base_dir().join("cache")
}

/// Small fast RNG seeded from time + pid (no extra crate needed).
pub fn random_below(n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e3779b97f4a7c15);
    let mut x = nanos ^ ((std::process::id() as u64) << 32) ^ 0x2545F4914F6CDD1D;
    // xorshift64*
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    let v = x.wrapping_mul(0x2545F4914F6CDD1D);
    (v % n as u64) as usize
}

pub fn hash_str(s: &str) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    format!("{:016x}", h.finish())
}

pub fn shuffled<T: Clone>(items: &[T]) -> Vec<T> {
    let mut v: Vec<T> = items.to_vec();
    for i in (1..v.len()).rev() {
        let j = random_below(i + 1);
        v.swap(i, j);
    }
    v
}
