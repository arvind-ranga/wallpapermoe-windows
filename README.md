# WallpaperMoe for Windows

**Beautiful wallpapers for Windows 10/11 laptops — one small EXE, no installer required, and 0 MB of RAM used while it's closed.**

Download it, double-click it, pick a picture. That's the whole setup.

## Screenshots

<p align="center"><img src="docs/screenshots/1-discover.png" alt="WallpaperMoe Discover — mixed-source gallery with hero preview" width="100%"></p>

<p align="center"><strong>Discover</strong> — every enabled source mixed into one gallery; click to preview, Apply / Favorite / Save / Download hi-res</p>

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/2-sources.png" alt="Wallpaper sources with per-source toggles"></td>
    <td width="50%"><img src="docs/screenshots/3-auto-rotate.png" alt="Auto-rotate schedule via Task Scheduler, zero idle RAM"></td>
  </tr>
  <tr>
    <td align="center"><strong>Sources</strong> — toggle many, mix them all; browse one at a time</td>
    <td align="center"><strong>Auto-rotate</strong> — Task Scheduler powered, 0 MB idle RAM</td>
  </tr>
</table>

<p align="center"><img src="docs/screenshots/4-settings.png" alt="Settings — fit modes, download quality, cache management" width="100%"></p>

<p align="center"><strong>Settings</strong> — fit modes, global quality (Auto/1080p/2K/4K), cache size + cleanup</p>

---

## Get it

Every GitHub Release contains two files — the same app, two formats:

| File | What it is |
|---|---|
| **`WallpaperMoe-Setup.exe`** | Installer (per-user, no admin rights). Adds Start-menu shortcuts, uninstalls cleanly. |
| **`WallpaperMoe-Portable.exe`** | Single-file portable build. Run from anywhere — Desktop, USB stick, any folder. Nothing to install. |

Your settings, Favorites, Saved pictures and download cache are stored **beside the EXE** (`settings.json`, `favorites/`, `saved/`, `cache/`), so the portable build carries everything with it. One exception: after *moving* the EXE, turn Auto-rotate off/on once so the scheduled task points at the new location.

> Needs the Microsoft WebView2 runtime (already present on Windows 11 and most Windows 10 machines). The installer can fetch it if missing.

---

## What it does

### Discover — a mixed gallery from many sources
Enable as many sources as you like and they are **automatically mixed** into one gallery (this is WallpaperMoe's main difference from AutoScape, which only allows one source at a time). Click a picture to preview it big, then **Apply**, **♥ Favorite**, **Save for later**, or **⬇ Download hi-res** into a folder of your choice (the folder is remembered).

- **Browse one source only:** the dropdown in the toolbar ("All enabled sources" or a single source), or the *"Browse only this source"* button on each source card.
- **Search box** applies to Wallhaven / Unsplash / Pixabay / Pexels.
- **⚄ Surprise me** applies a random wallpaper from your enabled sources.
- **Landscape only:** this is a laptop app, so portrait/phone-shaped images are filtered out automatically (e.g. most Nekos.best and Pixel stock art). You never see a tall phone picture on your desktop.

### Sources (15, all verified working)
Toggle any of them in **Sources**. Defaults (8) are on:
Bing Daily (any market code), Windows Spotlight, Wallhaven, Picsum, Nekos.best, Wikipedia Picture of the Day, Unsplash, Google Pixel wallpapers.
Also available: OWalls, Lemmy pics, Spotlight Archive (Peapix), custom HTTPS/JSON feed, your local folders (add several), Pixabay and Pexels.

> **API keys:** only **Pixabay** and **Pexels** need a (free) key — everything else works with no key at all. Keys are labelled in the app with sign-up instructions and stored only in `settings.json` beside the EXE on your PC.
> Removed earlier: Xiaomi Pandora (endpoint dead) and NASA APOD (its free demo key is permanently rate-limited).

### Auto-rotate — really 0 MB idle
Pick an interval (15 min → weekly, or any custom minutes) and WallpaperMoe registers a Windows **Task Scheduler** job (`WallpaperMoeNext`) that runs the app headlessly for a second — `WallpaperMoe.exe --next` — changes the wallpaper from your enabled sources (never repeating the current picture twice in a row), logs to `next.log`, and exits. No tray icon, no background service, nothing resident in RAM while closed.

### Quality — one setting for every source
**Auto / 1080p / 2K / 4K** (toolbar + Settings). Applies wherever the source supports it: Picsum exact sizes, Wallhaven minimum resolution, Unsplash/Pexels/Pixabay renditions, Bing size variants. Fixed-resolution sources keep their native size.

### Library
**Favorites** and **Saved for later** are folders beside the EXE holding copies you chose to keep. **My folders** shows your local source folders. Every item has **Apply** and (for Favorites/Saved) **Remove (✕)** — your own folder files are never deletable from the app, and it refuses to delete the picture currently on your desktop. Thumbnails are generated lazily as you scroll and cached on disk, so the Library opens instantly.

### Cache — fast browsing, no re-downloads
Full images are cached on disk keyed by URL, plus resized thumbnails and a dimension cache. Re-opening the app or auto-rotating does not re-download pictures you already have. Manage it in **Settings → Cache**:

- **Keep only last 24 hours** — prunes older cached files.
- **Clear all cache** — everything goes, *except* the wallpaper currently on your desktop.

### Fit modes
Fill (recommended), Fit, Stretch, Center, Tile, Span (multi-monitor) — applied via the Windows registry + `SystemParametersInfo`.

---

## Checking that everything works

No window needed — run these from a terminal in the EXE's folder:

```powershell
.\WallpaperMoe.exe --probe   # fetches every enabled source, writes probe.log with per-source counts + errors
.\WallpaperMoe.exe --next    # applies one random wallpaper headlessly (what the scheduler runs), logs to next.log
```

If a source fails (network, rate limit), the app shows it in a yellow bar under the gallery with the reason — other sources keep working.

---

## How it's built (and why)

| Layer | Choice | Why |
|---|---|---|
| Backend | **Rust** | Fast, tiny memory, single static EXE; direct Win32 calls for wallpaper/registry/scheduler |
| GUI | **Tauri 2 + WebView2** (system browser engine) | Real HTML/CSS UI (the pretty part) without shipping Chromium — portable EXE is ~5 MB vs Electron's ~150 MB |
| Frontend | Vanilla HTML/CSS/JS in `ui/` | No framework build step; embedded into the EXE |
| HTTP | reqwest (rustls) | HTTPS to all sources, parallel fetching |
| Images | `image` crate | Thumbnail resizing, dimension probing |
| Installer | NSIS via Tauri bundler | `WallpaperMoe-Setup.exe`, per-user install |

That combination is deliberate: the *user-visible* speed of the app is dominated by network fetches from the wallpaper sources, not by the UI toolkit. A Python rewrite (PyInstaller + Tkinter/custom drawing) would be a heavier, slower-starting EXE with a worse-looking UI, and a C++ rewrite would take far longer to reach this feature set — that's also why AutoScape (PowerShell) feels simple: it fetches **one** image from **one** source per run. WallpaperMoe fetches a mixed gallery, which is exactly the extra work you asked for; the two-phase design (fast header-only portrait filtering, then thumbnails only for survivors, all cached on disk) keeps it snappy after the first load.

### Project layout
```
ui/                 frontend (index.html, style.css, app.js)
src-tauri/src/
  main.rs           Tauri commands, local-image protocol, --next/--probe modes
  sources.rs        15 wallpaper providers + landscape filter + quality mapping
  wallpaper.rs      Win32 wallpaper/registry, disk cache, thumbnails, cache admin
  scheduler.rs      Task Scheduler registration (schtasks)
  settings.rs       portable settings beside the EXE
tools/make_icon.py  generated app icon
build-release.ps1   builds portable EXE + NSIS installer into dist/
.github/workflows/  CI: builds both release files and attaches them to tagged releases
```

### Build it yourself
Prerequisites: [Rust](https://rustup.rs), Visual Studio Build Tools (C++ workload + Windows SDK), then optionally the Tauri CLI for the installer:
```powershell
winget install --id Rustlang.Rustup
winget install --id Microsoft.VisualStudio.2022.BuildTools   # add the VCTools workload
cargo install tauri-cli --locked                              # only needed for the NSIS installer
.\build-release.ps1                                           # -> dist\WallpaperMoe-Portable.exe (+ WallpaperMoe-Setup.exe)
```
Note: the compiler toolchain is **build-time only** — the finished EXE doesn't contain or need any of it, and you can uninstall Rust/VS afterwards (≈7 GB) and rebuild later via GitHub Actions instead.

---

## WallpaperMoe vs AutoScape vs the old Copilot build

| | AutoScape | Old `wallpapermoe-windows` | WallpaperMoe 2.0 (this) |
|---|---|---|---|
| Technology | PowerShell scripts | Rust + raw Win32 controls | Rust + Tauri |
| Look | Nice installer UI | Plain grey buttons | Modern dark UI, hero preview |
| Sources at once | **One** (pick per run) | One (dropdown) | **Many, mixed automatically** |
| Auto when closed | Task Scheduler | No (app must stay open) | Task Scheduler, 0 MB idle |
| Size | Installer + scripts | ~1 MB EXE | 5 MB portable / 2 MB installer |
| Browse gallery | Per-source grids | None | Mixed grid, search, 1-source browse |

## Credits & license notes
Sources and images belong to their respective owners (Bing/Microsoft, Wallhaven, NASA… — see each provider's terms). This app is a personal-use tool (MIT-style reuse of the code is fine; wallpaper copyright stays with the artists). Inspired by [WallpaperMoe](https://github.com/arvind-ranga/WallpaperMoe) (Android), [AutoScape](https://github.com/Hamisoptimistic/AutoScape) and [Wallnetic](https://github.com/fatihkan/wallnetic).
