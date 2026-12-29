# Wallpaper Moe Desktop

A small, portable Windows wallpaper changer inspired by Wallpaper Moe.

The app is a single Rust executable. It uses Windows APIs directly. It does not
need an installer, a browser runtime, or a background service.

## What it does

- Selects random images from Bing Daily, Wallhaven SFW, NASA APOD, a custom
  HTTPS image or JSON feed, or a local folder.
- Changes the desktop wallpaper now or on a 1, 3, 6, 12, or 24 hour timer.
- Saves the source, custom URL or folder, and interval beside the executable.
- Keeps the current image in the Windows temporary directory. It does not add
  the image to a library or save a collection of downloaded wallpapers.
- Uses only the Windows API and Rust standard library.

Windows needs an image file to set a desktop wallpaper. The app writes one
replaceable image to `%TEMP%\WallpaperMoeDesktop` and points Windows at it.
This is not remote streaming. The timer runs only while the app is open.

## Custom sources

Choose **Custom URL or JSON feed** and enter an HTTPS URL. The URL can return an
image directly, a JSON response with image URL fields such as `url`, `image_url`,
`imageUrl`, `src`, `path`, or `hdurl`, or a plain-text list with one HTTPS image
URL per line.

Choose **Local folder** and enter a folder path to select among its image files.
The first version supports JPG, PNG, BMP, GIF, and WebP files up to 24 MiB.

## Run and build

Download `wallpapermoe.exe` from the latest workflow artifact, then run it. The
executable is portable. Keep it in a writable folder if you want the app to
remember its settings in `wallpapermoe.ini` next to the executable.

To build on Windows:

```powershell
cargo test
cargo build --release
```

The release executable is `target\release\wallpapermoe.exe`. GitHub Actions
builds and uploads the portable executable for each push and pull request.

## Current scope

This is an initial Windows edition. It does not include every Android source or
feature from Wallpaper Moe. It does not support video wallpapers, lock-screen
wallpapers, per-monitor sources, or rotation while the app is closed.

Online sources and images are provided by their owners. Their terms and image
licenses apply.
