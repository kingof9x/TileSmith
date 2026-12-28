import sys, numpy as np
from PIL import Image
src, out, cols, rows = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
im = Image.open(src).convert('RGB'); a = np.asarray(im).astype(int)
r, g, b = a[..., 0], a[..., 1], a[..., 2]
green = g - np.maximum(r, b)                      # how "key green" a pixel is
alpha = np.clip((90 - green) / 60.0, 0, 1)        # soft edge
rgb = a.copy(); rgb[..., 1] = np.minimum(g, np.maximum(r, b) + 12)  # despill
mask = alpha > 0.5
def runs(p, gap=10, minlen=40):
    out = []; st = None; last = None
    for i, v in enumerate(p):
        if v:
            if st is None: st = i
            last = i
        elif st is not None and i - last > gap:
            if last - st >= minlen: out.append((st, last + 1))
            st = None
    if st is not None and last - st >= minlen: out.append((st, last + 1))
    return out
H, W = mask.shape
objs = []
for y0, y1 in runs(mask.sum(1) > 2):
    for x0, x1 in runs(mask[y0:y1].sum(0) > 2):
        objs.append((slice(y0, y1), slice(x0, x1)))
print('figures found:', len(objs))
rgba = np.dstack([rgb, alpha * 255]).astype(np.uint8)
frames = []
for i, s in enumerate(objs):
    sub = rgba[s].copy()
    m = sub[..., 3] > 128
    ys, xs = np.where(m)
    sub = sub[ys.min():ys.max() + 1, xs.min():xs.max() + 1]; m = sub[..., 3] > 128
    top = m[: int(m.shape[0] * .45)]
    cx = np.where(top)[1].mean()                  # torso/head centre = anchor
    frames.append((sub, cx))
ch = max(f.shape[0] for f, _ in frames) + 16
half = int(max(max(cx, f.shape[1] - cx) for f, cx in frames)) + 12
cw = half * 2
cells = []
for f, cx in frames:
    c = Image.new('RGBA', (cw, ch), (0, 0, 0, 0))
    c.paste(Image.fromarray(f), (int(half - cx), ch - 8 - f.shape[0]))
    cells.append(c)
sheet = Image.new('RGBA', (cw * len(cells), ch), (0, 0, 0, 0))
for i, c in enumerate(cells): sheet.paste(c, (i * cw, 0))
sheet.save(out + '-sheet.png')
for i, c in enumerate(cells): c.save('%s-f%d.png' % (out, i + 1))
prev = Image.new('RGB', sheet.size, (236, 228, 210)); prev.paste(sheet, (0, 0), sheet); prev.save(out + '-preview.png')
print('cell', cw, ch, 'frames', len(cells))
