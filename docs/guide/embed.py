#!/usr/bin/env python3
"""Build the user guide's look into `Drone Box User Guide.html`, which ships as one self-contained file.

    python3 docs/guide/embed.py

- The stylesheet is `style.css` (the TAW Graphite look), with the fonts from this folder (Hanken Grotesk
  and Chivo Mono, the panel's own, subset to Latin) built in as WOFF2: it replaces the guide's <style>.
- Every `<img data-shot="NAME" …>` gets `NAME.webp` from this folder as its picture, with its size.

The screenshots are the app in the TAW Graphite look at 1920 × 900 (Look › TAW Graphite, Colours ›
Graphite), under Xvfb as in docs/ARCHITECTURE.md ("Testing"), cropped and saved as WebP at 80 % quality,
at most 1600 pixels wide. Retake them when the panel changes, then run this again.
"""
import base64, pathlib, re, struct

here = pathlib.Path(__file__).resolve().parent
guide = here.parent.parent / 'Drone Box User Guide.html'
b64 = lambda p: base64.b64encode(p.read_bytes()).decode()

FONTS = [('Hanken Grotesk', 400, 'HankenGrotesk-Regular'), ('Hanken Grotesk', 600, 'HankenGrotesk-SemiBold'),
         ('Hanken Grotesk', 700, 'HankenGrotesk-Bold'), ('Chivo Mono', 400, 'ChivoMono-Regular')]


def webp_size(data):
    """Width and height of a WebP picture (lossy VP8, lossless VP8L or extended VP8X)."""
    kind = data[12:16]
    if kind == b'VP8 ':
        w, h = struct.unpack('<HH', data[26:30])
        return w & 0x3FFF, h & 0x3FFF
    if kind == b'VP8L':
        b = int.from_bytes(data[21:25], 'little')
        return (b & 0x3FFF) + 1, ((b >> 14) & 0x3FFF) + 1
    if kind == b'VP8X':
        return int.from_bytes(data[24:27], 'little') + 1, int.from_bytes(data[27:30], 'little') + 1
    raise ValueError('not a WebP picture')


s = guide.read_text()
faces = ''.join(
    f"@font-face{{font-family:'{fam}';font-style:normal;font-weight:{w};font-display:block;"
    f"src:url(data:font/woff2;base64,{b64(here / (f + '.woff2'))}) format('woff2')}}\n" for fam, w, f in FONTS)
css = faces + (here / 'style.css').read_text()
s = re.sub(r'<style>.*?</style>', lambda _: f'<style>\n{css}</style>', s, count=1, flags=re.S)


def shot(m):
    name = m.group(1)
    data = (here / f'{name}.webp').read_bytes()
    w, h = webp_size(data)
    rest = re.sub(r'\s(src|width|height)="[^"]*"', '', m.group(2))
    return f'<img data-shot="{name}" src="data:image/webp;base64,{base64.b64encode(data).decode()}" width="{w}" height="{h}"{rest}>'


s, n = re.subn(r'<img data-shot="([a-z0-9-]+)"([^>]*)>', shot, s)
guide.write_text(s)
print(f'{guide.name}: {n} screenshots, {len(s) // 1024} KB')
