# Captures the four main app screens into docs/screenshots/ for the README.
# Launches a throwaway copy of the portable EXE (keeping its warm cache in
# %TEMP%\opencode\wm-shots between runs), clicks through the nav, and captures
# each page with PrintWindow (PW_RENDERFULLCONTENT avoids DPI clipping).
# Run from a desktop session:  .\tools\capture-screenshots.ps1
$ErrorActionPreference = "Stop"

$root = Split-Path $PSScriptRoot -Parent
$srcExe = Join-Path $root "dist\WallpaperMoe-Portable.exe"
if (-not (Test-Path $srcExe)) { throw "Build first: .\build-release.ps1 (dist\WallpaperMoe-Portable.exe missing)" }

$tmp = Join-Path $env:TEMP "opencode\wm-shots"
New-Item -ItemType Directory -Force $tmp | Out-Null
Copy-Item $srcExe "$tmp\WallpaperMoe.exe" -Force
$outDir = Join-Path $root "docs\screenshots"
New-Item -ItemType Directory -Force $outDir | Out-Null

Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class Win {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int ht, bool repaint);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, int d, IntPtr e);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
"@

function Get-Rect($h) {
    $r = New-Object Win+RECT
    [Win]::GetWindowRect($h, [ref]$r) | Out-Null
    return $r
}
function Capture($h, $name) {
    $r = Get-Rect $h
    $w = $r.Right - $r.Left; $ht = $r.Bottom - $r.Top
    $bmp = New-Object System.Drawing.Bitmap($w, $ht)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $dc = $g.GetHdc()
    [Win]::PrintWindow($h, $dc, 2) | Out-Null   # PW_RENDERFULLCONTENT
    $g.ReleaseHdc($dc); $g.Dispose()
    $path = Join-Path $outDir $name
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    Write-Host "saved $path ($w x $ht)"
}
function Click-Nav($h, $fracY) {
    $r = Get-Rect $h
    $x = [int]($r.Left + ($r.Right - $r.Left) * 0.088)
    $y = [int]($r.Top + ($r.Bottom - $r.Top) * $fracY)
    [Win]::SetCursorPos($x, $y) | Out-Null
    Start-Sleep -Milliseconds 150
    [Win]::mouse_event(0x02, 0, 0, 0, [IntPtr]::Zero)
    Start-Sleep -Milliseconds 80
    [Win]::mouse_event(0x04, 0, 0, 0, [IntPtr]::Zero)
    Start-Sleep -Seconds 3
}

$p = Start-Process -FilePath "$tmp\WallpaperMoe.exe" -PassThru
try {
    for ($i = 0; $i -lt 30 -and $p.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 500; $p.Refresh() }
    if ($p.MainWindowHandle -eq 0) { throw "App window never appeared" }
    [Win]::ShowWindow($p.MainWindowHandle, 9) | Out-Null   # SW_RESTORE (default 1280x840 size)
    [Win]::MoveWindow($p.MainWindowHandle, 8, 8, 1280, 860, $true) | Out-Null
    [Win]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
    Start-Sleep -Seconds 14   # cached gallery paints instantly; give background refresh time

    Capture $p.MainWindowHandle "1-discover.png"
    Click-Nav $p.MainWindowHandle 0.224
    Capture $p.MainWindowHandle "2-sources.png"
    Click-Nav $p.MainWindowHandle 0.278
    Capture $p.MainWindowHandle "3-auto-rotate.png"
    Click-Nav $p.MainWindowHandle 0.391
    Capture $p.MainWindowHandle "4-settings.png"
}
finally {
    if (-not $p.HasExited) { $p.CloseMainWindow() | Out-Null; Start-Sleep -Seconds 2 }
    if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
}
