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
const ES_NUMBER: u32 = 0x2000;
const CB_ADDSTRING: u32 = 0x0143;
const CB_SETCURSEL: u32 = 0x014e;
const CB_GETCURSEL: u32 = 0x0147;
const SPI_SETDESKWALLPAPER: u32 = 20;
const SPIF_UPDATEINIFILE: u32 = 1;
const SPIF_SENDCHANGE: u32 = 2;
const TIMER_ID: usize = 7;
const MAX_RESPONSE_BYTES: usize = 24 * 1024 * 1024;
const MAX_FEED_BYTES: usize = 2 * 1024 * 1024;
const MAX_ROTATION_MINUTES: u32 = 10_080;
const USER_AGENT: &str = "WallpaperMoeDesktop/0.2.0";

const ID_SOURCE: usize = 100;
const ID_INTERVAL: usize = 101;
const ID_INPUT: usize = 102;
const ID_NEXT: usize = 103;
const ID_START: usize = 104;
const ID_STOP: usize = 105;
const ID_STATUS: usize = 106;
const ID_API_KEY: usize = 107;
const ID_SAVE_FAVORITE: usize = 108;
const ID_SAVE_LATER: usize = 109;
const SOURCE_NAMES: [&str; 20] = [
    "Bing Daily",
    "Wallhaven (SFW)",
    "NASA APOD",
    "Custom HTTPS URL or JSON feed",
    "Local folder",
    "Windows Spotlight",
    "Wikipedia Picture of the Day",
    "Unsplash",
    "Nekos.best",
    "Picsum",
    "Google Pixel Wallpapers",
    "OWalls",
    "Lemmy community",
    "Pixabay (API key)",
    "Pexels Photos (API key)",
    "Xiaomi Pandora",
    "Spotlight archive",
    "Any public source (random)",
    "Favorites",
    "Saved for later",
];

#[derive(Default)]
struct AppState {
    window: usize,
    source: usize,
    interval: usize,
    input: usize,
    input_label: usize,
    api_key: usize,
    status: usize,
    current_image: String,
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
            640,
            390,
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
            let notification_code = (w_param >> 16) & 0xffff;
            match control_id {
                ID_NEXT => apply_next(),
                ID_START => start_rotation(),
                ID_STOP => stop_rotation(),
                ID_SAVE_FAVORITE => save_favorite(),
                ID_SAVE_LATER => save_for_later(),
                ID_SOURCE if notification_code == 1 => {
                    update_input_label();
                    save_settings();
                }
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
    for source in SOURCE_NAMES {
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

    state.input_label = create_control(
        window,
        "STATIC",
        "Options: query, country, community, URL, or folder",
        WS_CHILD | WS_VISIBLE,
        (24, 88, 500, 22),
        0,
    ) as usize;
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
        "Interval in minutes (1-10080)",
        WS_CHILD | WS_VISIBLE,
        (24, 154, 260, 22),
        0,
    );
    state.interval = create_control(
        window,
        "EDIT",
        "60",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL | ES_NUMBER,
        (24, 178, 110, 28),
        ID_INTERVAL,
    ) as usize;

    create_control(
        window,
        "BUTTON",
        "Set next wallpaper",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        (160, 176, 150, 34),
        ID_NEXT,
    );
    create_control(
        window,
        "BUTTON",
        "Start rotation",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        (320, 176, 130, 34),
        ID_START,
    );
    create_control(
        window,
        "BUTTON",
        "Stop",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        (460, 176, 90, 34),
        ID_STOP,
    );
    create_control(
        window,
        "STATIC",
        "API key (Pixabay or Pexels; kept only in memory)",
        WS_CHILD | WS_VISIBLE,
        (24, 220, 420, 22),
        0,
    );
    state.api_key = create_control(
        window,
        "EDIT",
        "",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
        (24, 244, 550, 28),
        ID_API_KEY,
    ) as usize;
    create_control(
        window,
        "BUTTON",
        "Save current to favorites",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        (24, 288, 180, 34),
        ID_SAVE_FAVORITE,
    );
    create_control(
        window,
        "BUTTON",
        "Save for later",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        (220, 288, 150, 34),
        ID_SAVE_LATER,
    );
    state.status = create_control(
        window,
        "STATIC",
        "Ready. Current online image uses one temporary cache file.",
        WS_CHILD | WS_VISIBLE,
        (24, 335, 580, 32),
        ID_STATUS,
    ) as usize;
    load_settings(state);
    let source =
        unsafe { SendMessageW(state.source as Handle, CB_GETCURSEL, 0, 0) }.max(0) as usize;
    set_input_label(state.input_label as Handle, source);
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
    let (source, custom, api_key) = read_inputs();
    match choose_image(source, &custom, &api_key) {
        Ok(image) => match apply_image(image) {
            Ok((title, path)) => {
                if let Some(state) = STATE.get()
                    && let Ok(mut state) = state.lock()
                {
                    state.current_image = path;
                }
                set_status(&format!("Applied: {title}"));
            }
            Err(error) => set_status(&format!("Could not apply wallpaper: {error}")),
        },
        Err(error) => set_status(&format!("Could not get a wallpaper: {error}")),
    }
}

fn read_inputs() -> (usize, String, String) {
    let Some(state) = STATE.get() else {
        return (0, String::new(), String::new());
    };
    let Ok(state) = state.lock() else {
        return (0, String::new(), String::new());
    };
    let source =
        unsafe { SendMessageW(state.source as Handle, CB_GETCURSEL, 0, 0) }.max(0) as usize;
    let custom = get_text(state.input as Handle);
    let api_key = get_text(state.api_key as Handle);
    (source, custom, api_key)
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
    let Some(state) = STATE.get() else { return };
    let Ok(state) = state.lock() else { return };
    let interval_text = get_text(state.interval as Handle);
    let Ok(minutes) = parse_interval(&interval_text) else {
        drop(state);
        set_status("Enter a rotation interval from 1 to 10080 minutes.");
        return;
    };
    drop(state);
    save_settings();
    let Some(state) = STATE.get() else { return };
    let Ok(state) = state.lock() else { return };
    let milliseconds = minutes.saturating_mul(60 * 1000);
    if unsafe { SetTimer(state.window as Handle, TIMER_ID, milliseconds, null_mut()) } == 0 {
        drop(state);
        set_status("Windows could not start the rotation timer.");
        return;
    }
    drop(state);
    set_status(&format!(
        "Rotation is on. Next change in {minutes} minute(s)."
    ));
}

fn stop_rotation() {
    if let Some(state) = STATE.get()
        && let Ok(state) = state.lock()
    {
        unsafe { KillTimer(state.window as Handle, TIMER_ID) };
    }
    set_status("Rotation is off.");
}

fn set_status(message: &str) {
    let Some(state) = STATE.get() else { return };
    let Ok(state) = state.lock() else { return };
    let message = wide(message);
    unsafe { SetWindowTextW(state.status as Handle, message.as_ptr()) };
}

fn update_input_label() {
    let Some(state) = STATE.get() else { return };
    let Ok(state) = state.lock() else { return };
    let source =
        unsafe { SendMessageW(state.source as Handle, CB_GETCURSEL, 0, 0) }.max(0) as usize;
    set_input_label(state.input_label as Handle, source);
}

fn set_input_label(label: Handle, source: usize) {
    let hint = match source {
        0 => "Bing market code (for example en-US; blank uses en-US)",
        1 => "Wallhaven search query (blank uses a safe random search)",
        2 | 6 | 9 | 15 | 16 | 17 | 18 | 19 => "No option needed for this source",
        3 => "HTTPS image URL or JSON/text feed URL",
        4 => "Local image folder path",
        5 => "Spotlight country code (for example US)",
        7 => "Unsplash search terms (blank uses wallpaper photos)",
        8 => "Nekos.best category (blank uses neko)",
        10 => "Google Pixel category (blank uses all categories)",
        11 => "OWalls style: all, light, or dark",
        12 => "Lemmy community (for example pics@lemmy.world)",
        13 | 14 => "Search terms",
        _ => "Source options",
    };
    let hint = wide(hint);
    unsafe { SetWindowTextW(label, hint.as_ptr()) };
}

fn save_favorite() {
    save_current_to("favorites", "Saved to Favorites.");
}

fn save_for_later() {
    save_current_to("saved-for-later", "Saved for later.");
}

fn save_current_to(folder: &str, success: &str) {
    let current = STATE
        .get()
        .and_then(|state| state.lock().ok())
        .map(|state| state.current_image.clone())
        .filter(|path| !path.is_empty());
    let Some(current) = current else {
        set_status("Set a wallpaper before saving it to favorites.");
        return;
    };
    let Some(directory) = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .map(|path| path.join(folder))
    else {
        set_status("Could not locate the portable app folder.");
        return;
    };
    if let Err(error) = fs::create_dir_all(&directory) {
        set_status(&format!("Could not create the favorites folder: {error}"));
        return;
    }
    let extension = Path::new(&current)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("jpg");
    let name = format!(
        "favorite-{}.{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default(),
        extension
    );
    if let Err(error) = fs::copy(current, directory.join(name)) {
        set_status(&format!("Could not save this wallpaper: {error}"));
        return;
    }
    set_status(success);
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
            get_text(state.interval as Handle),
        )
    };
    let Some(path) = settings_path() else { return };
    let content = format!("v2\n{source}\n{interval}\n{custom}");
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
    let first = lines.next().unwrap_or_default();
    let versioned = first == "v2";
    let source_line = if versioned { lines.next() } else { Some(first) };
    if let Some(source) = source_line
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value < SOURCE_NAMES.len())
    {
        unsafe { SendMessageW(state.source as Handle, CB_SETCURSEL, source, 0) };
    }
    let interval = if versioned {
        lines.next().and_then(|value| parse_interval(value).ok())
    } else {
        lines
            .next()
            .and_then(|value| value.parse::<usize>().ok())
            .and_then(legacy_interval_minutes)
    };
    if let Some(interval) = interval {
        let interval = wide(&interval.to_string());
        unsafe { SetWindowTextW(state.interval as Handle, interval.as_ptr()) };
    }
    if let Some(custom) = lines.next() {
        let custom = wide(custom);
        unsafe { SetWindowTextW(state.input as Handle, custom.as_ptr()) };
    }
}

fn parse_interval(value: &str) -> Result<u32, ()> {
    value
        .parse::<u32>()
        .ok()
        .filter(|minutes| (1..=MAX_ROTATION_MINUTES).contains(minutes))
        .ok_or(())
}

fn legacy_interval_minutes(index: usize) -> Option<u32> {
    [60, 180, 360, 720, 1440].get(index).copied()
}

#[derive(Debug)]
struct ImageCandidate {
    location: String,
    title: String,
    downloaded: Option<(Vec<u8>, String)>,
}

fn choose_image(source: usize, custom: &str, api_key: &str) -> Result<ImageCandidate, String> {
    let candidates = match source {
        0 => fetch_bing(custom)?,
        1 => fetch_wallhaven(custom)?,
        2 => fetch_nasa()?,
        3 => fetch_custom(custom)?,
        4 => fetch_local_folder(custom)?,
        5 => fetch_spotlight(custom)?,
        6 => fetch_wikipedia()?,
        7 => fetch_unsplash(custom)?,
        8 => fetch_nekos(custom)?,
        9 => fetch_picsum()?,
        10 => fetch_pixel(custom)?,
        11 => fetch_owalls(custom)?,
        12 => fetch_lemmy(custom)?,
        13 => fetch_pixabay(custom, api_key)?,
        14 => fetch_pexels(custom, api_key)?,
        15 => fetch_pandora()?,
        16 => fetch_peapix()?,
        17 => {
            let sources = [0usize, 1, 2, 5, 6, 7, 8, 9, 10, 11, 12, 15, 16];
            let selected = sources[random_index(sources.len())];
            return choose_image(selected, "", "");
        }
        18 | 19 => {
            let folder = if source == 18 {
                "favorites"
            } else {
                "saved-for-later"
            };
            let directory = std::env::current_exe()
                .map_err(|error| error.to_string())?
                .parent()
                .ok_or("Could not locate the portable app folder.")?
                .join(folder);
            fetch_local_folder(&directory.to_string_lossy())?
        }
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

fn fetch_bing(market: &str) -> Result<Vec<ImageCandidate>, String> {
    let market = if market.trim().is_empty() {
        "en-US"
    } else {
        market.trim()
    };
    let market_bytes = market.as_bytes();
    if market_bytes.len() != 5
        || !market_bytes[..2].iter().all(u8::is_ascii_alphabetic)
        || market_bytes[2] != b'-'
        || !market_bytes[3..].iter().all(u8::is_ascii_alphabetic)
    {
        return Err("Enter a Bing market code such as en-US.".into());
    }
    let url = format!("https://www.bing.com/HPImageArchive.aspx?format=js&idx=0&n=8&mkt={market}");
    let (body, _) = http_get(&url)?;
    let text = String::from_utf8_lossy(&body);
    let mut urls = json_strings(&text, &["url"]);
    for url in &mut urls {
        if url.starts_with('/') {
            *url = format!("https://www.bing.com{url}");
        } else if !url.starts_with("https://") {
            *url = format!("https://www.bing.com/{url}");
        }
    }
    Ok(to_candidates(urls, "Bing"))
}

fn fetch_wallhaven(query: &str) -> Result<Vec<ImageCandidate>, String> {
    let query = if query.trim().is_empty() {
        "nature"
    } else {
        query.trim()
    };
    let url = format!(
        "https://wallhaven.cc/api/v1/search?q={}&categories=100&purity=100&sorting=random&atleast=1920x1080",
        url_encode(query)
    );
    let (body, _) = http_get(&url)?;
    Ok(to_candidates(
        json_strings(&String::from_utf8_lossy(&body), &["path"]),
        "Wallhaven",
    ))
}

fn fetch_nasa() -> Result<Vec<ImageCandidate>, String> {
    let (body, _) = http_get("https://api.nasa.gov/planetary/apod?api_key=DEMO_KEY&count=30")?;
    let text = String::from_utf8_lossy(&body);
    let mut urls = json_strings(&text, &["hdurl", "url"]);
    urls.retain(|url| {
        url.starts_with("https://")
            && !url.to_ascii_lowercase().contains("youtube.com")
            && !url.to_ascii_lowercase().contains("youtu.be")
    });
    Ok(to_candidates(urls, "NASA APOD"))
}

fn fetch_spotlight(country: &str) -> Result<Vec<ImageCandidate>, String> {
    let country = if country.trim().is_empty() {
        "US"
    } else {
        country.trim()
    };
    if country.len() != 2
        || !country
            .chars()
            .all(|character| character.is_ascii_alphabetic())
    {
        return Err("Enter a two-letter Spotlight country code such as US.".into());
    }
    let country = country.to_ascii_uppercase();
    let url = format!(
        "https://fd.api.iris.microsoft.com/v4/api/selection?country={country}&locale=en-{country}&fmt=json&placement=88000820&bcnt=12"
    );
    let (body, _) = http_get(&url)?;
    let outer = String::from_utf8_lossy(&body);
    let mut urls = Vec::new();
    for item in json_strings(&outer, &["item"]) {
        urls.extend(json_strings(&item, &["asset"]));
    }
    Ok(to_candidates(urls, "Windows Spotlight"))
}

fn fetch_peapix() -> Result<Vec<ImageCandidate>, String> {
    let url = format!(
        "https://peapix.com/spotlight/feed?n=24&_={}",
        random_index(1_000_000_000)
    );
    let (body, _) = http_get(&url)?;
    Ok(to_candidates(
        json_strings(&String::from_utf8_lossy(&body), &["fullUrl"]),
        "Spotlight archive",
    ))
}

fn fetch_wikipedia() -> Result<Vec<ImageCandidate>, String> {
    let days_ago = random_index(30) as i64;
    let (year, month, day) = civil_date(unix_days_now() - days_ago);
    let url = format!(
        "https://api.wikimedia.org/feed/v1/wikipedia/en/featured/{year:04}/{month:02}/{day:02}"
    );
    let (body, _) = http_get(&url)?;
    Ok(to_candidates(
        json_strings(&String::from_utf8_lossy(&body), &["source"]),
        "Wikipedia Picture of the Day",
    ))
}

fn fetch_unsplash(query: &str) -> Result<Vec<ImageCandidate>, String> {
    let query = if query.trim().is_empty() {
        "wallpaper"
    } else {
        query.trim()
    };
    let url = format!(
        "https://unsplash.com/napi/photos/random?count=30&content_filter=high&query={}",
        url_encode(query)
    );
    let (body, _) = http_get(&url)?;
    Ok(to_candidates(
        json_strings(&String::from_utf8_lossy(&body), &["raw"]),
        "Unsplash",
    ))
}

fn fetch_nekos(category: &str) -> Result<Vec<ImageCandidate>, String> {
    let category = if category.trim().is_empty() {
        "neko"
    } else {
        category.trim()
    };
    if !category
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-'))
    {
        return Err("Nekos.best category may contain only letters, numbers, - and _.".into());
    }
    let url = format!("https://nekos.best/api/v2/{category}?amount=20");
    let (body, _) = http_get(&url)?;
    Ok(to_candidates(
        json_strings(&String::from_utf8_lossy(&body), &["url"]),
        "Nekos.best",
    ))
}

fn fetch_picsum() -> Result<Vec<ImageCandidate>, String> {
    let page = random_index(100) + 1;
    let url = format!("https://picsum.photos/v2/list?page={page}&limit=100");
    let (body, _) = http_get(&url)?;
    let ids = json_strings(&String::from_utf8_lossy(&body), &["id"]);
    Ok(to_candidates(
        ids.into_iter()
            .filter(|id| id.chars().all(|character| character.is_ascii_digit()))
            .map(|id| format!("https://picsum.photos/id/{id}/1920/1080"))
            .collect(),
        "Picsum",
    ))
}

fn fetch_pixel(category: &str) -> Result<Vec<ImageCandidate>, String> {
    let (body, _) = http_get(
        "https://api.github.com/repos/wacko1805/Pixel-Wallpapers/git/trees/main?recursive=1",
    )?;
    let category = category.trim();
    let urls = json_strings(&String::from_utf8_lossy(&body), &["path"])
        .into_iter()
        .filter(|path| {
            (path.to_ascii_lowercase().ends_with(".jpg")
                || path.to_ascii_lowercase().ends_with(".png"))
                && (category.is_empty() || path.starts_with(category))
        })
        .map(|path| {
            format!(
                "https://raw.githubusercontent.com/wacko1805/Pixel-Wallpapers/main/{}",
                path.split('/')
                    .map(url_encode)
                    .collect::<Vec<_>>()
                    .join("/")
            )
        })
        .collect();
    Ok(to_candidates(urls, "Google Pixel Wallpapers"))
}

fn fetch_owalls(style: &str) -> Result<Vec<ImageCandidate>, String> {
    let (body, _) = http_get(
        "https://gist.githubusercontent.com/tanujnotes/85e2d0343ace71e76615ac346fbff82b/raw",
    )?;
    let style = style.trim().to_ascii_lowercase();
    let keys: &[&str] = match style.as_str() {
        "" | "all" => &["light", "dark"],
        "light" => &["light"],
        "dark" => &["dark"],
        _ => return Err("OWalls style must be all, light, or dark.".into()),
    };
    Ok(to_candidates(
        json_strings(&String::from_utf8_lossy(&body), keys),
        "OWalls",
    ))
}

fn fetch_lemmy(community: &str) -> Result<Vec<ImageCandidate>, String> {
    let community = if community.trim().is_empty() {
        "pics@lemmy.world"
    } else {
        community.trim()
    };
    let url = format!(
        "https://lemmy.ml/api/v3/post/list?community_name={}&limit=50&sort=New",
        url_encode(community)
    );
    let (body, _) = http_get(&url)?;
    let urls = json_strings(&String::from_utf8_lossy(&body), &["url", "thumbnail_url"])
        .into_iter()
        .filter(|url| is_image_url(url) || url.contains("/api/v3/image_proxy?"))
        .collect();
    Ok(to_candidates(urls, "Lemmy"))
}

fn fetch_pixabay(query: &str, api_key: &str) -> Result<Vec<ImageCandidate>, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Enter a Pixabay API key in the API key field.".into());
    }
    if !key
        .chars()
        .all(|character| character.is_ascii_alphanumeric())
    {
        return Err("Pixabay API key may contain only letters and numbers.".into());
    }
    let query = if query.trim().is_empty() {
        "wallpaper"
    } else {
        query.trim()
    };
    let url = format!(
        "https://pixabay.com/api/?key={key}&q={}&image_type=photo&safesearch=true&per_page=50",
        url_encode(query)
    );
    let (body, _) = http_get(&url)?;
    Ok(to_candidates(
        json_strings(&String::from_utf8_lossy(&body), &["largeImageURL"]),
        "Pixabay",
    ))
}

fn fetch_pexels(query: &str, api_key: &str) -> Result<Vec<ImageCandidate>, String> {
    let key = api_key.trim();
    if key.is_empty() || key.contains(['\r', '\n']) {
        return Err("Enter a valid Pexels API key in the API key field.".into());
    }
    let query = if query.trim().is_empty() {
        "wallpaper"
    } else {
        query.trim()
    };
    let url = format!(
        "https://api.pexels.com/v1/search?query={}&orientation=landscape&per_page=50",
        url_encode(query)
    );
    let (body, _) = http_get_with_headers(&url, &[("Authorization", key)])?;
    Ok(to_candidates(
        json_strings(
            &String::from_utf8_lossy(&body),
            &["large2x", "original", "large"],
        ),
        "Pexels",
    ))
}

fn fetch_pandora() -> Result<Vec<ImageCandidate>, String> {
    let seed = random_index(1_000_000_000);
    let (index, _) = http_get("https://w.pandora.xiaomi.com/api/a1/gallery/index")?;
    let channels = json_strings(&String::from_utf8_lossy(&index), &["tagId"]);
    if channels.is_empty() {
        return Err("Xiaomi Pandora did not return any wallpaper channels.".into());
    }
    let channel = channels
        .get(random_index(channels.len()))
        .expect("index is in range");
    let url = format!(
        "https://w.pandora.xiaomi.com/api/a1/lock/lock_view?page_size=30&channel_id={}&_vcode=1&_vname=0.2.0&_fver=20160831&_locale=en_US&_res=1920&_devid=wallpapermoe-{seed}&_nonce={seed}&_ts={}",
        url_encode(channel),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or_default()
    );
    let (body, _) = http_get(&url)?;
    let text = String::from_utf8_lossy(&body);
    let roots = json_strings(&text, &["url_root"]);
    let locators = json_strings(&text, &["locator"]);
    let urls = roots
        .into_iter()
        .zip(locators)
        .map(|(root, locator)| {
            let root = root.replacen("http://", "https://", 1);
            format!(
                "{}webp/w4096/{locator}",
                root.trim_end_matches('/').to_string() + "/"
            )
        })
        .collect();
    Ok(to_candidates(urls, "Xiaomi Pandora"))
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

fn is_image_url(url: &str) -> bool {
    let path = url.split('?').next().unwrap_or("").to_ascii_lowercase();
    [".jpg", ".jpeg", ".png", ".webp", ".bmp", ".gif"]
        .iter()
        .any(|extension| path.ends_with(extension))
}

fn url_encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn unix_days_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| (duration.as_secs() / 86_400) as i64)
        .unwrap_or_default()
}

fn civil_date(days_since_epoch: i64) -> (i64, u32, u32) {
    let days = days_since_epoch + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    (year, month as u32, day as u32)
}

fn random_index(length: usize) -> usize {
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as usize)
        .unwrap_or(1);
    seed.wrapping_mul(0x9e3779b97f4a7c15usize) % length
}

fn apply_image(candidate: ImageCandidate) -> Result<(String, String), String> {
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
    Ok((candidate.title, path.to_string_lossy().to_string()))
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
    http_get_with_headers(url, &[])
}

fn http_get_with_headers(url: &str, headers: &[(&str, &str)]) -> Result<(Vec<u8>, String), String> {
    let (host, path) = parse_https_url(url)?;
    let agent = wide(USER_AGENT);
    let host_wide = wide(&host);
    let path_wide = wide(&path);
    let header_text = headers
        .iter()
        .map(|(name, value)| format!("{name}: {value}\r\n"))
        .collect::<String>();
    let header_text = wide(&header_text);
    let (header_pointer, header_length) = if headers.is_empty() {
        (null(), 0)
    } else {
        (header_text.as_ptr(), (header_text.len() - 1) as u32)
    };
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

    let sent =
        unsafe { WinHttpSendRequest(request, header_pointer, header_length, null_mut(), 0, 0, 0) };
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

#[cfg(test)]
mod tests {
    use super::{civil_date, legacy_interval_minutes, parse_interval, url_encode};

    #[test]
    fn accepts_custom_intervals_from_one_minute_to_seven_days() {
        assert_eq!(parse_interval("1"), Ok(1));
        assert_eq!(parse_interval("10080"), Ok(10080));
        assert!(parse_interval("0").is_err());
        assert!(parse_interval("10081").is_err());
        assert!(parse_interval("1h").is_err());
        assert_eq!(legacy_interval_minutes(0), Some(60));
        assert_eq!(legacy_interval_minutes(4), Some(1440));
        assert_eq!(legacy_interval_minutes(5), None);
    }

    #[test]
    fn encodes_query_values_and_github_path_segments() {
        assert_eq!(url_encode("wallpaper nature"), "wallpaper%20nature");
        assert_eq!(
            url_encode("Flowers & Plants/Blue"),
            "Flowers%20%26%20Plants%2FBlue"
        );
    }

    #[test]
    fn converts_unix_epoch_to_calendar_date() {
        assert_eq!(civil_date(0), (1970, 1, 1));
    }
}
