# Wallpaper Moe Desktop

A small, portable Windows wallpaper changer inspired by Wallpaper Moe,
AutoScape, and Wallnetic.

The app is a single Rust executable. It uses Windows APIs directly. It does not
need an installer, a browser runtime, or a background service.

## What it does

- Randomly selects images from Bing, Wallhaven SFW, NASA APOD, Windows
  Spotlight, the Spotlight archive, Wikipedia, Unsplash, Nekos.best, Picsum,
  Google Pixel Wallpapers, OWalls, Lemmy, Pixabay, Pexels, Xiaomi Pandora, a
  custom HTTPS feed, or a local folder.
- Changes the wallpaper immediately or on a custom interval from 1 minute to
  7 days (10,080 minutes).
- Saves the source, options, and interval beside the executable. API keys stay
  in memory and must be entered again after restarting.
- Has separate **Favorites** and **Saved for later** folders. These folders
  contain copies saved by the user; ordinary online rotation only keeps one
  replaceable image in the Windows temporary directory.
- Uses only the Windows API and Rust standard library.

Windows needs an image file to set a desktop wallpaper. The app writes one
replaceable image to `%TEMP%\WallpaperMoeDesktop` and points Windows at it.
This is not remote streaming. The timer runs only while the app is open.

## Custom sources

Choose **Custom HTTPS URL or JSON feed** and enter an HTTPS URL. The URL can
return an image directly, a JSON response with image URL fields such as `url`,
`image_url`, `imageUrl`, `src`, `path`, or `hdurl`, or a plain-text list with
one HTTPS image URL per line. The selected candidate is downloaded temporarily
so Windows can set it as the desktop background.

Choose **Local folder** and enter a folder path to select among its image files.
JPG, PNG, BMP, GIF, and WebP files are supported (online images up to 24 MiB).

## Source notes

Pixabay and Pexels require API keys from their respective services; paste one in
the API key field when using either provider. Keys are not written to the
settings file. Bing accepts a market code, Wallhaven and Unsplash accept search
terms, Spotlight accepts a country code, Lemmy accepts a community, and the
other sources use their default/random selection unless their label indicates
otherwise.

The Android app's Pixiv provider requires Pixiv account authentication and is
not included. Wallnetic's MyLiveWallpapers, DesktopHut, MoeWalls, MotionBGs,
and Steam Workshop sources are interactive/video-oriented sites rather than
static-image feeds; this Windows edition does not support video wallpapers.
The **Any public source** option randomly chooses among the implemented
unauthenticated providers (it skips Pixabay and Pexels, which require API keys).

## Run and build

Download `wallpapermoe.exe` from the [latest GitHub Release](https://github.com/arvind-ranga/wallpapermoe-windows/releases/latest)
and run it. The executable is portable. Keep it in a writable folder if you
want the app to remember settings and save favorites beside the executable.

To build on Windows:

```powershell
cargo test
cargo build --release
```

The release executable is `target\release\wallpapermoe.exe`. GitHub Actions
builds the portable executable for each push and pull request.

## Current scope

Rotation runs only while the app is open. It does not support video wallpapers,
lock-screen wallpapers, per-monitor sources, Pixiv account authorization, or
rotation while the app is closed. Source providers are third-party services and
may change availability, rate limits, API behavior, or terms without notice.

Online sources and images are provided by their owners. Their terms and image
licenses apply.
