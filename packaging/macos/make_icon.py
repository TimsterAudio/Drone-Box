"""The Drone Box icon (`src/icon.rs`, the window icon) redrawn at any size with crisp edges, as a PNG.

`icon.png` in this folder came from it, with Apple's margin (the badge at 824 of 1024 pixels):

    python3 make_icon.py 824 inner.png
    convert inner.png -background none -gravity center -extent 1024x1024 icon.png

`bundle.sh` turns icon.png into the app's .icns on the Mac.
"""
import math, struct, sys, zlib
N = int(sys.argv[1]); out = sys.argv[2]; k = N / 64.0
stripe = [(0xd8,0x43,0x2a),(0xec,0x7b,0x24),(0xef,0xc2,0x3b),(0xe7,0xe0,0xc9)]
bg = (0x17,0x17,0x17); red = (0xff,0x5b,0x36)
rows = []
for Y in range(N):
    v = (Y + 0.5) / k
    row = bytearray([0])
    for X in range(N):
        u = (X + 0.5) / k
        dx, dy = abs(u - 32) - 24, abs(v - 32) - 24
        outside = math.hypot(max(dx,0), max(dy,0)) - 7.5
        a = min(max(0.5 - outside * k, 0), 1)
        if a <= 0:
            row += b"\0\0\0\0"; continue
        c = bg
        if 46 <= v < 50 and 8 <= u < 56:
            c = stripe[min(int((u - 8) // 12), 3)]
        if 6 <= u < 58 and 14 <= v < 43:
            # distance to the nearest point of the curve (round ends)
            d = 9.9
            uu = max(8.0, u - 2.5)
            while uu <= min(56.0, u + 2.5):
                cy = 28.5 - 10 * math.sin((uu - 8) / 48 * 6 * math.pi) * (0.6 + 0.4 * math.cos((uu - 8) / 48 * 1.5 * math.pi))
                d = min(d, math.hypot(u - uu, v - cy))
                uu += 0.04
            w = min(max((1.7 - d) * k, 0), 1)
            c = tuple(int(b + (f - b) * w) for b, f in zip(c, red))
        row += bytes(c) + bytes([int(a * 255)])
    rows.append(bytes(row))
def chunk(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", N, N, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b"")
open(out, "wb").write(png)
