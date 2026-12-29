# Build the portable WallpaperMoe EXE (no installer needed).
# Requires: Rust (https://rustup.rs) + Visual Studio C++ Build Tools.
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "cargo not found. Install Rust from https://rustup.rs first."
}

# Load the MSVC environment (linker + Windows SDK) so cargo can find link.exe/kernel32.lib
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
if (Test-Path $vswhere) {
    $vsPath = & $vswhere -latest -products * -property installationPath
    if (-not $vsPath) { $vsPath = "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools" }
    $vcvars = Join-Path $vsPath "VC\Auxiliary\Build\vcvars64.bat"
    if (Test-Path $vcvars) {
        cmd /c "`"$vcvars`" > nul 2>&1 && set" | ForEach-Object {
            if ($_ -match '^(.*?)=(.*)$') { Set-Item -Path "env:$($matches[1])" -Value $matches[2] }
        }
        $env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
    }
}

Write-Host "Building WallpaperMoe (release)..." -ForegroundColor Cyan
# PowerShell 5.1 turns cargo's stderr progress into errors under "Stop"; relax just for cargo.
$ErrorActionPreference = "Continue"
cargo build --release --manifest-path src-tauri\Cargo.toml
$buildCode = $LASTEXITCODE
$ErrorActionPreference = "Stop"
if ($buildCode -ne 0) { throw "Build failed." }

$src = "src-tauri\target\release\wallpaper-moe.exe"
$dist = "dist"
New-Item -ItemType Directory -Force $dist | Out-Null
$dest = Join-Path $dist "WallpaperMoe-Portable.exe"
Copy-Item $src $dest -Force

# Also drop a plain-named copy next to the sources for quick use.
try { Copy-Item $src "WallpaperMoe.exe" -Force } catch { Write-Host "Note: root WallpaperMoe.exe is running; close the app and re-copy if needed." -ForegroundColor Yellow }

$size = [math]::Round((Get-Item $dest).Length / 1MB, 2)
Write-Host "`nDone: $dest  ($size MB)" -ForegroundColor Green
Write-Host "Portable: copy WallpaperMoe-Portable.exe anywhere and run it. No installer required."
Write-Host "Settings, favorites and cache are stored beside the EXE."

# Installer (optional): if tauri-cli is available, also build the NSIS setup EXE.
$ErrorActionPreference = "Continue"
cargo tauri --version *> $null
$hasTauriCli = ($LASTEXITCODE -eq 0)
if ($hasTauriCli) {
    Write-Host "`nBuilding NSIS installer (cargo tauri build)..." -ForegroundColor Cyan
    cargo tauri build
    $setup = Get-ChildItem "src-tauri\target\release\bundle\nsis\*.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($setup) {
        Copy-Item $setup.FullName "dist\WallpaperMoe-Setup.exe" -Force
        $ssize = [math]::Round((Get-Item "dist\WallpaperMoe-Setup.exe").Length / 1MB, 2)
        Write-Host "Installer: dist\WallpaperMoe-Setup.exe ($ssize MB)" -ForegroundColor Green
    }
} else {
    Write-Host "`nTip: install tauri-cli (cargo install tauri-cli --locked) to also build WallpaperMoe-Setup.exe (NSIS installer)."
}
$ErrorActionPreference = "Stop"
