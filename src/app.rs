use crate::parsing::{json_strings, parse_https_url};
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

type Handle = *mut c_void;
type WndProc = Option<unsafe extern "system" fn(Handle, u32, usize, isize) -> isize>;

const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_COMMAND: u32 = 0x0111;
const WM_TIMER: u32 = 0x0113;
const WS_OVERLAPPEDWINDOW: u32 = 0x00cf0000;
const WS_VISIBLE: u32 = 0x10000000;
const WS_CHILD: u32 = 0x40000000;
const WS_TABSTOP: u32 = 0x00010000;
const CBS_DROPDOWNLIST: u32 = 0x0003;
const ES_AUTOHSCROLL: u32 = 0x0080;
const CB_ADDSTRING: u32 = 0x0143;
const CB_SETCURSEL: u32 = 0x014e;
const CB_GETCURSEL: u32 = 0x0147;
const SPI_SETDESKWALLPAPER: u32 = 20;
const SPIF_UPDATEINIFILE: u32 = 1;
const SPIF_SENDCHANGE: u32 = 2;
const TIMER_ID: usize = 7;
const MAX_RESPONSE_BYTES: usize = 24 * 1024 * 1024;
const MAX_FEED_BYTES: usize = 2 * 1024 * 1024;
const USER_AGENT: &str = "WallpaperMoeDesktop/0.1";

const ID_SOURCE: usize = 100;
const ID_INTERVAL: usize = 101;
const ID_INPUT: usize = 102;
const ID_NEXT: usize = 103;
const ID_START: usize = 104;
const ID_STOP: usize = 105;
const ID_STATUS: usize = 106;

#[derive(Default)]
struct AppState {
    window: usize,
    source: usize,
    interval: usize,
    input: usize,
    status: usize,
    active: bool,
}

static STATE: OnceLock<Mutex<AppState>> = OnceLock::new();

#[repr(C)]
struct WndClassW {
    style: u32,
    wnd_proc: WndProc,
    class_extra: i32,
    window_extra: i32,
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu_name: *const u16,
    class_name: *const u16,
}

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Message {
    window: Handle,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    point: Point,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Handle,
        menu: Handle,
        instance: Handle,
        param: Handle,
    ) -> Handle;
    fn DefWindowProcW(window: Handle, message: u32, w_param: usize, l_param: isize) -> isize;
    fn ShowWindow(window: Handle, command: i32) -> i32;
    fn UpdateWindow(window: Handle) -> i32;
    fn GetMessageW(message: *mut Message, window: Handle, first: u32, last: u32) -> i32;
    fn TranslateMessage(message: *const Message) -> i32;
    fn DispatchMessageW(message: *const Message) -> isize;
    fn PostQuitMessage(exit_code: i32);
    fn SetTimer(window: Handle, id: usize, interval: u32, callback: Handle) -> usize;
    fn KillTimer(window: Handle, id: usize) -> i32;
    fn SendMessageW(window: Handle, message: u32, w_param: usize, l_param: isize) -> isize;
    fn SetWindowTextW(window: Handle, text: *const u16) -> i32;
    fn GetWindowTextW(window: Handle, text: *mut u16, max_count: i32) -> i32;
    fn LoadCursorW(instance: Handle, cursor_name: *const u16) -> Handle;
    fn SystemParametersInfoW(action: u32, param: u32, value: *const u16, flags: u32) -> i32;
    fn MessageBoxW(window: Handle, text: *const u16, caption: *const u16, kind: u32) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(module_name: *const u16) -> Handle;
}

#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access_type: u32,
        proxy_name: *const u16,
        proxy_bypass: *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpConnect(session: Handle, server: *const u16, port: u16, reserved: u32) -> Handle;
    fn WinHttpOpenRequest(
        connect: Handle,
        verb: *const u16,
        object_name: *const u16,
        version: *const u16,
        referrer: *const u16,
        accept_types: *const *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpSendRequest(
        request: Handle,
        headers: *const u16,
        headers_length: u32,
        optional: Handle,
        optional_length: u32,
        total_length: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: Handle, reserved: Handle) -> i32;
    fn WinHttpQueryHeaders(
        request: Handle,
        info_level: u32,
        name: *const u16,
        buffer: Handle,
        buffer_length: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpQueryDataAvailable(request: Handle, available: *mut u32) -> i32;
    fn WinHttpReadData(
        request: Handle,
        buffer: Handle,
        bytes_to_read: u32,
        bytes_read: *mut u32,
    ) -> i32;
    fn WinHttpSetTimeouts(
        session: Handle,
        resolve: i32,
        connect: i32,
        send: i32,
        receive: i32,
    ) -> i32;
    fn WinHttpSetOption(request: Handle, option: u32, buffer: Handle, buffer_length: u32) -> i32;
    fn WinHttpCloseHandle(handle: Handle) -> i32;
}

pub fn run() {
    STATE.set(Mutex::new(AppState::default())).ok();
    let class_name = wide("WallpaperMoeDesktopWindow");
    let title = wide("Wallpaper Moe Desktop");
    let instance = unsafe { GetModuleHandleW(null()) };
    let class = WndClassW {
        style: 0,
        wnd_proc: Some(window_proc),
        class_extra: 0,
        window_extra: 0,
        instance,
        icon: null_mut(),
        cursor: unsafe { LoadCursorW(null_mut(), 32512usize as *const u16) },
        background: 6usize as Handle,
        menu_name: null(),
        class_name: class_name.as_ptr(),
    };

    if unsafe { RegisterClassW(&class) } == 0 {
        show_error("Could not register the application window.");
        return;
    }

    let window = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            100,
            100,
            620,
            350,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        )
    };
    if window.is_null() {
        show_error("Could not create the application window.");
        return;
    }

    unsafe {
        ShowWindow(window, 5);
        UpdateWindow(window);
    }
    let mut message = Message {
        window: null_mut(),
        message: 0,
        w_param: 0,
        l_param: 0,
        time: 0,
        point: Point { x: 0, y: 0 },
    };
    loop {
        let result = unsafe { GetMessageW(&mut message, null_mut(), 0, 0) };
        if result <= 0 {
            break;
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn window_proc(
    window: Handle,
    message: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    match message {
        WM_CREATE => {
            if let Some(state) = STATE.get()
                && let Ok(mut state) = state.lock()
            {
                state.window = window as usize;
                create_controls(window, &mut state);
            }
            0
        }
        WM_COMMAND => {
            let control_id = w_param & 0xffff;
            match control_id {
                ID_NEXT => apply_next(),
                ID_START => start_rotation(),
                ID_STOP => stop_rotation(),
                ID_SOURCE | ID_INTERVAL => save_settings(),
                _ => {}
            }
            0
        }
        WM_TIMER if w_param == TIMER_ID => {
            apply_next();
            0
        }
        WM_DESTROY => {
            unsafe {
                KillTimer(window, TIMER_ID);
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(window, message, w_param, l_param) },
    }
}

fn create_controls(window: Handle, state: &mut AppState) {
    create_control(
        window,
        "STATIC",
        "Source",
        WS_CHILD | WS_VISIBLE,
        (24, 24, 140, 22),
        0,
    );
    state.source = create_control(
        window,
        "COMBOBOX",
        "",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | CBS_DROPDOWNLIST,
        (24, 48, 550, 180),
        ID_SOURCE,
    ) as usize;
    for source in [
        "Bing Daily",
        "Wallhaven (SFW random)",
        "NASA Picture of the Day",
        "Custom URL or JSON feed",
        "Local folder",
    ] {
        let item = wide(source);
        unsafe {
            SendMessageW(
                state.source as Handle,
                CB_ADDSTRING,
                0,
                item.as_ptr() as isize,
            )
        };
    }
    unsafe { SendMessageW(state.source as Handle, CB_SETCURSEL, 0, 0) };

    create_control(
        window,
        "STATIC",
        "Custom feed URL or local folder (optional)",
        WS_CHILD | WS_VISIBLE,
        (24, 88, 500, 22),
        0,
    );
    state.input = create_control(
        window,
        "EDIT",
        "",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
        (24, 112, 550, 28),
        ID_INPUT,
    ) as usize;

    create_control(
        window,
        "STATIC",
        "Change wallpaper every",
        WS_CHILD | WS_VISIBLE,
        (24, 158, 200, 22),
        0,
    );
    state.interval = create_control(
        window,
        "COMBOBOX",
        "",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | CBS_DROPDOWNLIST,
        (24, 182, 200, 150),
        ID_INTERVAL,
    ) as usize;
    for interval in ["1 hour", "3 hours", "6 hours", "12 hours", "Daily"] {
        let item = wide(interval);
        unsafe {
            SendMessageW(
                state.interval as Handle,
                CB_ADDSTRING,
                0,
                item.as_ptr() as isize,
            )
        };
    }
    unsafe { SendMessageW(state.interval as Handle, CB_SETCURSEL, 0, 0) };

    create_control(
        window,
        "BUTTON",
        "Set next wallpaper",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        (250, 178, 150, 34),
        ID_NEXT,
    );
    create_control(
        window,
        "BUTTON",
        "Start rotation",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        (410, 178, 120, 34),
        ID_START,
    );
    create_control(
        window,
        "BUTTON",
        "Stop",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        (250, 222, 90, 32),
        ID_STOP,
    );
    state.status = create_control(
        window,
        "STATIC",
        "Ready. Online wallpapers are cached only for the current desktop image.",
        WS_CHILD | WS_VISIBLE,
        (24, 275, 550, 32),
        ID_STATUS,
    ) as usize;
    load_settings(state);
}

fn create_control(
    parent: Handle,
    class: &str,
    text: &str,
    style: u32,
    rect: (i32, i32, i32, i32),
    id: usize,
) -> Handle {
    let class = wide(class);
    let text = wide(text);
    let (x, y, width, height) = rect;
    unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            text.as_ptr(),
            style,
            x,
            y,
            width,
            height,
            parent,
            id as Handle,
            GetModuleHandleW(null()),
            null_mut(),
        )
    }
}

fn apply_next() {
    save_settings();
    set_status("Finding a wallpaper...");
    let (source, custom) = read_inputs();
    match choose_image(source, &custom) {
        Ok(image) => match apply_image(image) {
            Ok(title) => set_status(&format!("Applied: {title}")),
            Err(error) => set_status(&format!("Could not apply wallpaper: {error}")),
        },
        Err(error) => set_status(&format!("Could not get a wallpaper: {error}")),
    }
}

fn read_inputs() -> (usize, String) {
    let Some(state) = STATE.get() else {
        return (0, String::new());
    };
    let Ok(state) = state.lock() else {
        return (0, String::new());
    };
    let source =
        unsafe { SendMessageW(state.source as Handle, CB_GETCURSEL, 0, 0) }.max(0) as usize;
    let custom = get_text(state.input as Handle);
    (source, custom)
}

fn get_text(window: Handle) -> String {
    if window.is_null() {
        return String::new();
    }
    let mut buffer = vec![0u16; 4096];
    let count = unsafe { GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..count.max(0) as usize])
        .trim()
        .to_string()
}

fn start_rotation() {
    save_settings();
    let Some(state) = STATE.get() else { return };
    let Ok(mut state) = state.lock() else { return };
    let selection =
        unsafe { SendMessageW(state.interval as Handle, CB_GETCURSEL, 0, 0) }.max(0) as usize;
    let hours = [1u32, 3, 6, 12, 24].get(selection).copied().unwrap_or(1);
    let milliseconds = hours.saturating_mul(60 * 60 * 1000);
    if unsafe { SetTimer(state.window as Handle, TIMER_ID, milliseconds, null_mut()) } == 0 {
        drop(state);
        set_status("Windows could not start the rotation timer.");
        return;
    }
    state.active = true;
    drop(state);
    set_status(&format!("Rotation is on. Next change in {hours} hour(s)."));
}

fn stop_rotation() {
    if let Some(state) = STATE.get()
        && let Ok(mut state) = state.lock()
    {
        unsafe { KillTimer(state.window as Handle, TIMER_ID) };
        state.active = false;
    }
    set_status("Rotation is off.");
}

fn set_status(message: &str) {
    let Some(state) = STATE.get() else { return };
    let Ok(state) = state.lock() else { return };
    let message = wide(message);
    unsafe { SetWindowTextW(state.status as Handle, message.as_ptr()) };
}

fn settings_path() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(|directory| directory.join("wallpapermoe.ini"))
}

fn save_settings() {
    let (source, custom, interval) = {
        let Some(state) = STATE.get() else { return };
        let Ok(state) = state.lock() else { return };
        (
            unsafe { SendMessageW(state.source as Handle, CB_GETCURSEL, 0, 0) }.max(0),
            get_text(state.input as Handle),
            unsafe { SendMessageW(state.interval as Handle, CB_GETCURSEL, 0, 0) }.max(0),
        )
    };
    let Some(path) = settings_path() else { return };
    let content = format!("{source}\n{interval}\n{custom}");
    if fs::write(path, content).is_err() {
        set_status("Settings could not be saved beside the app. The app can still run.");
    }
}

fn load_settings(state: &mut AppState) {
    let Some(path) = settings_path() else { return };
    let Ok(content) = fs::read_to_string(path) else {
        return;
    };
    let mut lines = content.lines();
    if let Some(source) = lines
        .next()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value < 5)
    {
        unsafe { SendMessageW(state.source as Handle, CB_SETCURSEL, source, 0) };
    }
    if let Some(interval) = lines
        .next()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value < 5)
    {
        unsafe { SendMessageW(state.interval as Handle, CB_SETCURSEL, interval, 0) };
    }
    if let Some(custom) = lines.next() {
        let custom = wide(custom);
        unsafe { SetWindowTextW(state.input as Handle, custom.as_ptr()) };
    }
}

#[derive(Debug)]
struct ImageCandidate {
    location: String,
    title: String,
    downloaded: Option<(Vec<u8>, String)>,
}

fn choose_image(source: usize, custom: &str) -> Result<ImageCandidate, String> {
    let candidates = match source {
        0 => fetch_bing()?,
        1 => fetch_wallhaven()?,
        2 => fetch_nasa()?,
        3 => fetch_custom(custom)?,
        4 => fetch_local_folder(custom)?,
        _ => return Err("Unknown source.".into()),
    };
    if candidates.is_empty() {
        return Err("The source returned no usable image URLs.".into());
    }
    let index = random_index(candidates.len());
    Ok(candidates
        .into_iter()
        .nth(index)
        .expect("index is in range"))
}

fn fetch_bing() -> Result<Vec<ImageCandidate>, String> {
    let (body, _) =
        http_get("https://www.bing.com/HPImageArchive.aspx?format=js&idx=0&n=8&mkt=en-US")?;
    let text = String::from_utf8_lossy(&body);
    let mut urls = json_strings(&text, &["url"]);
    for url in &mut urls {
        if url.starts_with('/') {
            *url = format!("https://www.bing.com{url}");
        } else if url.starts_with("https://") {
        } else {
            *url = format!("https://www.bing.com/{url}");
        }
    }
    Ok(to_candidates(urls, "Bing"))
}

fn fetch_wallhaven() -> Result<Vec<ImageCandidate>, String> {
    let url = "https://wallhaven.cc/api/v1/search?categories=100&purity=100&sorting=random&atleast=1920x1080";
    let (body, _) = http_get(url)?;
    Ok(to_candidates(
        json_strings(&String::from_utf8_lossy(&body), &["path"]),
        "Wallhaven",
    ))
}

fn fetch_nasa() -> Result<Vec<ImageCandidate>, String> {
    let (body, _) = http_get("https://api.nasa.gov/planetary/apod?api_key=DEMO_KEY")?;
    let text = String::from_utf8_lossy(&body);
    let mut urls = json_strings(&text, &["hdurl", "url"]);
    urls.retain(|url| !url.to_ascii_lowercase().contains("youtube.com"));
    Ok(to_candidates(urls, "NASA APOD"))
}

fn fetch_custom(custom: &str) -> Result<Vec<ImageCandidate>, String> {
    let custom = custom.trim();
    if custom.is_empty() {
        return Err("Enter an HTTPS image URL or JSON feed URL.".into());
    }
    if !custom.starts_with("https://") {
        return Err("Custom source URLs must use HTTPS.".into());
    }
    let (body, content_type) = http_get(custom)?;
    if content_type.to_ascii_lowercase().starts_with("image/") {
        return Ok(vec![ImageCandidate {
            location: custom.to_string(),
            title: "Custom image".into(),
            downloaded: Some((body, content_type)),
        }]);
    }
    let text = String::from_utf8_lossy(&body);
    let mut urls = json_strings(
        &text,
        &["url", "image_url", "imageUrl", "src", "path", "hdurl"],
    );
    if urls.is_empty() {
        urls.extend(
            text.lines()
                .map(str::trim)
                .filter(|line| line.starts_with("https://"))
                .map(str::to_string),
        );
    }
    urls.retain(|url| url.starts_with("https://"));
    Ok(to_candidates(urls, "Custom source"))
}

fn fetch_local_folder(folder: &str) -> Result<Vec<ImageCandidate>, String> {
    let folder = folder.trim();
    if folder.is_empty() {
        return Err("Enter a folder path.".into());
    }
    let entries = fs::read_dir(folder).map_err(|error| error.to_string())?;
    let mut images = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && supported_image(&path) {
            images.push(ImageCandidate {
                title: path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string(),
                location: path.to_string_lossy().to_string(),
                downloaded: None,
            });
        }
    }
    Ok(images)
}

fn to_candidates(urls: Vec<String>, source: &str) -> Vec<ImageCandidate> {
    urls.into_iter()
        .filter(|url| url.starts_with("https://"))
        .map(|location| ImageCandidate {
            location,
            title: source.to_string(),
            downloaded: None,
        })
        .collect()
}

fn random_index(length: usize) -> usize {
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as usize)
        .unwrap_or(1);
    seed.wrapping_mul(0x9e3779b97f4a7c15usize) % length
}

fn apply_image(candidate: ImageCandidate) -> Result<String, String> {
    let (bytes, content_type) = if let Some(downloaded) = candidate.downloaded {
        downloaded
    } else if candidate.location.starts_with("https://") {
        http_get(&candidate.location)?
    } else {
        let path = Path::new(&candidate.location);
        let bytes = fs::read(path).map_err(|error| error.to_string())?;
        (
            bytes,
            format!(
                "image/{}",
                path.extension()
                    .and_then(|value| value.to_str())
                    .unwrap_or("jpg")
            ),
        )
    };
    let extension = match content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/png" => "png",
        "image/bmp" => "bmp",
        "image/gif" => "gif",
        "image/webp" => "webp",
        _ => return Err(format!("Unsupported image format: {content_type}")),
    };
    if bytes.is_empty() || bytes.len() > MAX_RESPONSE_BYTES {
        return Err("Image is empty or larger than 24 MiB.".into());
    }

    let cache_dir = std::env::temp_dir().join("WallpaperMoeDesktop");
    fs::create_dir_all(&cache_dir).map_err(|error| error.to_string())?;
    let file_name = format!(
        "wallpaper-{}.{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default(),
        extension
    );
    let path = cache_dir.join(&file_name);
    let temp_path = cache_dir.join("wallpaper.tmp");
    fs::write(&temp_path, bytes).map_err(|error| error.to_string())?;
    fs::rename(&temp_path, &path).map_err(|error| error.to_string())?;

    let wide_path = wide(&path.to_string_lossy());
    let applied = unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            wide_path.as_ptr(),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    };
    if applied == 0 {
        return Err("Windows rejected the desktop wallpaper image.".into());
    }
    if let Ok(entries) = fs::read_dir(&cache_dir) {
        for entry in entries.flatten() {
            let stale = entry.path();
            if stale != path
                && stale
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("wallpaper-"))
            {
                let _ = fs::remove_file(stale);
            }
        }
    }
    Ok(candidate.title)
}

fn supported_image(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(|extension| {
            ["jpg", "jpeg", "png", "bmp", "gif", "webp"]
                .contains(&extension.to_ascii_lowercase().as_str())
        })
        .unwrap_or(false)
}

fn http_get(url: &str) -> Result<(Vec<u8>, String), String> {
    let (host, path) = parse_https_url(url)?;
    let agent = wide(USER_AGENT);
    let host_wide = wide(&host);
    let path_wide = wide(&path);
    let get = wide("GET");
    let session = unsafe { WinHttpOpen(agent.as_ptr(), 0, null(), null(), 0) };
    if session.is_null() {
        return Err("Windows could not open an HTTPS session.".into());
    }
    unsafe { WinHttpSetTimeouts(session, 7000, 7000, 10000, 12000) };

    let connection = unsafe { WinHttpConnect(session, host_wide.as_ptr(), 443, 0) };
    if connection.is_null() {
        unsafe { WinHttpCloseHandle(session) };
        return Err("Could not connect to the wallpaper source.".into());
    }
    let request = unsafe {
        WinHttpOpenRequest(
            connection,
            get.as_ptr(),
            path_wide.as_ptr(),
            null(),
            null(),
            null(),
            0x00800000,
        )
    };
    if request.is_null() {
        unsafe {
            WinHttpCloseHandle(connection);
            WinHttpCloseHandle(session);
        }
        return Err("Could not create an HTTPS request.".into());
    }

    let mut redirect_policy = 0u32;
    if unsafe {
        WinHttpSetOption(
            request,
            88,
            &mut redirect_policy as *mut u32 as Handle,
            std::mem::size_of::<u32>() as u32,
        )
    } == 0
    {
        close_http(request, connection, session);
        return Err("Could not enforce HTTPS-only source requests.".into());
    }

    let sent = unsafe { WinHttpSendRequest(request, null(), 0, null_mut(), 0, 0, 0) };
    let received = sent != 0 && unsafe { WinHttpReceiveResponse(request, null_mut()) } != 0;
    if !received {
        unsafe {
            WinHttpCloseHandle(request);
            WinHttpCloseHandle(connection);
            WinHttpCloseHandle(session);
        }
        return Err("The source request failed. Check your connection and source URL.".into());
    }

    let status = query_status(request);
    if !(200..300).contains(&status) {
        close_http(request, connection, session);
        return Err(format!("The wallpaper source returned HTTP {status}."));
    }
    let content_type = query_content_type(request);
    let limit = if content_type.to_ascii_lowercase().starts_with("image/") {
        MAX_RESPONSE_BYTES
    } else {
        MAX_FEED_BYTES
    };
    let response = read_response(request, limit);
    close_http(request, connection, session);
    Ok((response?, content_type))
}

fn query_status(request: Handle) -> u32 {
    let mut status = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    unsafe {
        WinHttpQueryHeaders(
            request,
            19 | 0x20000000,
            null(),
            &mut status as *mut u32 as Handle,
            &mut size,
            null_mut(),
        );
    }
    status
}

fn query_content_type(request: Handle) -> String {
    let mut buffer = vec![0u16; 512];
    let mut size = (buffer.len() * 2) as u32;
    let queried = unsafe {
        WinHttpQueryHeaders(
            request,
            1,
            null(),
            buffer.as_mut_ptr() as Handle,
            &mut size,
            null_mut(),
        )
    };
    if queried != 0 {
        String::from_utf16_lossy(
            &buffer[..buffer
                .iter()
                .position(|value| *value == 0)
                .unwrap_or(buffer.len())],
        )
    } else {
        String::new()
    }
}

fn read_response(request: Handle, limit: usize) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    loop {
        let mut available = 0u32;
        if unsafe { WinHttpQueryDataAvailable(request, &mut available) } == 0 {
            return Err("Could not read the source response.".into());
        }
        if available == 0 {
            break;
        }
        if body.len().saturating_add(available as usize) > limit {
            return Err("The source response is too large.".into());
        }
        let mut chunk = vec![0u8; available as usize];
        let mut read = 0u32;
        if unsafe { WinHttpReadData(request, chunk.as_mut_ptr() as Handle, available, &mut read) }
            == 0
        {
            return Err("Could not read the source response.".into());
        }
        chunk.truncate(read as usize);
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn close_http(request: Handle, connection: Handle, session: Handle) {
    unsafe {
        WinHttpCloseHandle(request);
        WinHttpCloseHandle(connection);
        WinHttpCloseHandle(session);
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn show_error(message: &str) {
    let message = wide(message);
    let title = wide("Wallpaper Moe Desktop");
    unsafe { MessageBoxW(null_mut(), message.as_ptr(), title.as_ptr(), 0x10) };
}
