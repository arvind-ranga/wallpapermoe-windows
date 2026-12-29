"""Generate a gradient mountain icon (PNG + ICO) with no dependencies."""
import math, struct, zlib, os

S = 256
def lerp(a, b, t): return a + (b - a) * t

def pixel(x, y):
    # Diagonal gradient violet -> magenta -> cyan
    t = (x + y) / (2 * S)
    if t < 0.52:
        r = int(lerp(124, 224, t / 0.52)); g = int(lerp(92, 77, t / 0.52)); b = int(lerp(255, 255, t / 0.52))
    else:
        u = (t - 0.52) / 0.48
        r = int(lerp(224, 34, u)); g = int(lerp(77, 211, u)); b = int(lerp(255, 238, u))
    # sun (circle top right)
    if (x - 182) ** 2 + (y - 64) ** 2 < 30 ** 2:
        return (255, 255, 255, 255)
    # mountains: two ridges
    def ridge(cx_list, base):
        # piecewise linear ridge height
        pts = cx_list
        for i in range(len(pts) - 1):
            x0, y0 = pts[i]; x1, y1 = pts[i + 1]
            if x0 <= x <= x1:
                yy = y0 + (y1 - y0) * (x - x0) / max(1, (x1 - x0))
                return y >= yy
        return False
    back = [(0, 150), (60, 92), (110, 138), (150, 104), (196, 132), (256, 96)]
    front = [(0, 196), (78, 128), (128, 172), (176, 138), (256, 186)]
    if ridge(front, 0):
        return (255, 255, 255, 242)
    if ridge(back, 0):
        return (255, 255, 255, 150)
    return (r, g, b, 255)

rows = []
for y in range(S):
    row = bytearray(b"\x00")
    for x in range(S):
        row += bytes(pixel(x, y))
    rows.append(bytes(row))
raw = b"".join(rows)

def chunk(kind, data):
    c = kind + data
    return struct.pack(">I", len(data)) + c + struct.pack(">I", zlib.crc32(c) & 0xFFFFFFFF)

png = (b"\x89PNG\r\n\x1a\n"
       + chunk(b"IHDR", struct.pack(">IIBBBBB", S, S, 8, 6, 0, 0, 0))
       + chunk(b"IDAT", zlib.compress(raw, 9))
       + chunk(b"IEND", b""))

os.makedirs("src-tauri/icons", exist_ok=True)
open("src-tauri/icons/icon.png", "wb").write(png)

# ICO containing the 256x256 PNG
ico = struct.pack("<HHH", 0, 1, 1) + struct.pack("<BBBBHHII", 0, 0, 0, 0, 1, 32, len(png), 22) + png
open("src-tauri/icons/icon.ico", "wb").write(ico)
print("icon written:", len(png), "bytes png")
