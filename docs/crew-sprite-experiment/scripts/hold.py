import json, math, numpy as np
from PIL import Image, ImageDraw, ImageFont
exec(open('ts/build.py').read().split("def cut(")[0])
exec(open('ts/demo.py').read().split("CREW = ")[0].split("meta = json.load")[1].join(["meta = json.load", ""]) if False else "")
meta = json.load(open('ts/pack/crew-sprites.json')); CW, CH = meta['cell']['w'], meta['cell']['h']; AX, AY = meta['anchor']['x'], meta['anchor']['y']
def hexrgb(h): h = h.lstrip('#'); return np.array([int(h[i:i + 2], 16) for i in (0, 2, 4)], float)
def recolor(cell, skin, hair, vest):
    a = np.asarray(cell).copy(); rgb = a[..., :3].astype(float); mk = masks(a[..., :3]); v = rgb.max(2) / 255
    for name, col, ref in (('skin', skin, .85), ('hair', hair, 1.0), ('vest', vest, 1.0)):
        m = mk[name]; k = np.clip(v[m] / ref, 0, 1.15)[:, None]; rgb[m] = np.clip(hexrgb(col)[None] * k, 0, 255)
    a[..., :3] = rgb.astype(np.uint8); return Image.fromarray(a)
def cell(g, row, i):
    at = Image.open('ts/pack/crew-%s-atlas.png' % g); return recolor(at.crop((i * CW, row * CH, (i + 1) * CW, (row + 1) * CH)), '#c68642', '#2b1d14', '#b6ff00')
SZ = 360 / 1.05
def tile(d, x, y, w, h, k):
    d.rectangle([x, y, x + w, y + h], fill='#1b2028', outline='#8ea0b0', width=max(1, round(2 * k)))
    c = max(2, round(7 * k))
    for cx, cy in ((x, y), (x + w - c, y), (x, y + h - c), (x + w - c, y + h - c)): d.rectangle([cx, cy, cx + c, cy + c], fill='#e8c11c')
    d.rectangle([x + w * .38, y + h / 2 - 4 * k, x + w * .62, y + h / 2 + 4 * k], fill='#000000')
def targets(d, x, y, w, h):
    ins = min(0.045 * SZ, w / 2 * .45, h * .45)
    for px in (x + ins, x + w - ins):
        d.ellipse([px - 9, y + ins - 9, px + 9, y + ins + 9], outline='#ff5a1f', width=4)
try:
    F = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf', 22); f = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf', 18)
except Exception: F = f = ImageFont.load_default()
CASES = [('Square tile, usual size', SZ / 2.4, SZ / 2.4), ('Wide tile (2:1)', SZ / 2.4 * 2, SZ / 2.4), ('Large tile on a small wall', SZ * 1.05 * .8, SZ * 1.05 * .8)]
PW, PH = 620, 520
img = Image.new('RGB', (PW * 3, PH * 2 + 70), '#232830'); d = ImageDraw.Draw(img)
for ci, (name, tw, th) in enumerate(CASES):
    d.text((ci * PW + 24, 14), name, fill='#ffffff', font=F)
    for ri, phase in enumerate(('Carrying', 'Placing / locking')):
        ox, oy = ci * PW, 60 + ri * PH; fx, fy = ox + 190, oy + PH - 60
        d.line([ox + 20, fy, ox + PW - 20, fy], fill='#3a424e', width=2)
        d.text((ox + 24, oy + 6), phase, fill='#9fb0c0', font=f)
        if ri == 0:
            cs = min(1, SZ / (2.4 * th), 0.45 * SZ / tw); w, h = tw * cs, th * cs
            x = fx + 0.27 * SZ * abs(math.cos(0.75)) - w / 2; y = fy - 0.5 * SZ - h / 2
            tile(d, x, y, w, h, cs); spr = cell('f' if ci != 1 else 'm', 0, 0)
        else:
            x = fx + 0.05 * SZ; y = fy + 0.05 * th - th; w, h = tw, th
            tile(d, x, y, w, h, 1); spr = cell('f' if ci != 1 else 'm', 2, 6)
        img.paste(spr, (int(fx - AX), int(fy - AY)), spr)
        targets(d, x, y, w, h)
        if ox + PW < img.width: d.line([ox + PW, 60, ox + PW, img.height], fill='#3a424e', width=1)
d.ellipse([24, img.height - 36, 42, img.height - 18], outline='#ff5a1f', width=4)
d.text((52, img.height - 38), 'Orange rings: where the app puts the hands today (the top corners of the tile)', fill='#ffb089', font=f)
img.save('ts/holding-a-tile.png'); print(img.size)
