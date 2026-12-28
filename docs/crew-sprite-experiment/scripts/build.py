import json, os, sys, colorsys, numpy as np
from PIL import Image, ImageDraw, ImageFont
OUT = 'ts/pack'; os.makedirs(OUT, exist_ok=True)
SHEETS = {'f': [('walk_carry', 'a'), ('walk_empty', 'b'), ('place', 'a'), ('turn', 'a')],
          'm': [('walk_carry', 'a'), ('walk_empty', 'b'), ('place', 'a'), ('turn', 'a')]}
TARGET_H = 360  # feet to top of hair, px

def hsv(a):
    r, g, b = [a[..., i].astype(float) / 255 for i in range(3)]
    mx = np.maximum(np.maximum(r, g), b); mn = np.minimum(np.minimum(r, g), b); d = mx - mn
    h = np.zeros_like(mx); nz = d > 1e-6
    i = nz & (mx == r); h[i] = ((g - b)[i] / d[i]) % 6
    i = nz & (mx == g) & (mx != r); h[i] = (b - r)[i] / d[i] + 2
    i = nz & (mx == b) & (mx != r) & (mx != g); h[i] = (r - g)[i] / d[i] + 4
    return h * 60, np.where(mx > 0, d / np.maximum(mx, 1e-6), 0), mx

def masks(a):
    h, s, v = hsv(a)
    return {'hair': (h > 200) & (h < 262) & (s > .38) & (v > .25),
            'vest': (h > 55) & (h < 105) & (s > .45) & (v > .45),
            'skin': (h > 14) & (h < 46) & (s > .25) & (s < .8) & (v > .5)}

def runs(p, gap, minlen):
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

def cut(path):
    a = np.asarray(Image.open(path).convert('RGB')).astype(int)
    r, g, b = a[..., 0], a[..., 1], a[..., 2]
    key = np.minimum(r, b) - g                      # magenta-ness
    alpha = np.clip((110 - key) / 70.0, 0, 1)
    spill = np.clip(key - 10, 0, None)
    rgb = a.copy(); rgb[..., 0] = r - spill * (alpha < 1); rgb[..., 2] = b - spill * (alpha < 1)
    mask = alpha > 0.5
    H, W = mask.shape
    # wipe drawn grid lines (long straight dark runs)
    dark = a.max(2) < 120
    def thin(p):
        n = len(p); return [i for i in range(n) if p[i] > 0.5 and p[max(0, i - 9)] < 0.25 and p[min(n - 1, i + 9)] < 0.25]
    for y in thin(dark.mean(1)): mask[max(0, y - 3):y + 4] = False; alpha[max(0, y - 3):y + 4] = 0
    for x in thin(dark.mean(0)): mask[:, max(0, x - 3):x + 4] = False; alpha[:, max(0, x - 3):x + 4] = 0
    rgba = np.dstack([np.clip(rgb, 0, 255), alpha * 255]).astype(np.uint8)
    fr = []
    for y0, y1 in runs(mask.sum(1) > 2, 6, 60):
        for x0, x1 in runs(mask[y0:y1].sum(0) > 1, 2, 25):
            sub = rgba[y0:y1, x0:x1]; m = sub[..., 3] > 128
            ys = np.where(m.any(1))[0]; sub = sub[ys.min():ys.max() + 1]
            mk = masks(sub[..., :3]); op = sub[..., 3] > 128
            if (mk['hair'] & op).sum() < 80 or (mk['vest'] & op).sum() < 300:
                print('  dropped fragment', path, x0, y0, sub.shape); continue
            fr.append(sub)
    return fr

def measure(sub):
    mk = masks(sub[..., :3]); op = sub[..., 3] > 128
    hair = mk['hair'] & op; vest = mk['vest'] & op
    top = np.where(hair.any(1))[0].min()
    return sub.shape[0] - top, np.where(vest)[1].mean()

meta = {'targetHeight': TARGET_H, 'characters': {}}
allf = {}
for g, sheets in SHEETS.items():
    allf[g] = {}
    for act, tag in sheets:
        fr = cut('ts/raw/%s_%s_%s.jpg' % (g, act, tag))
        ms = [measure(f) for f in fr]
        sc = TARGET_H / float(np.median([m[0] for m in ms]))
        out = []
        for f, (h, cx) in zip(fr, ms):
            im = Image.fromarray(f).resize((max(1, round(f.shape[1] * sc)), max(1, round(f.shape[0] * sc))), Image.LANCZOS)
            out.append((im, cx * sc))
        allf[g][act] = out
        print(g, act, 'frames', len(fr), 'scale %.2f' % sc)
half = int(max(max(cx, im.width - cx) for g in allf for a in allf[g] for im, cx in allf[g][a])) + 6
CH = max(im.height for g in allf for a in allf[g] for im, cx in allf[g][a]) + 10
CW = half * 2; BASE = CH - 5
ORDER = ['walk_carry', 'walk_empty', 'place', 'turn']
for g in allf:
    atlas = Image.new('RGBA', (CW * 8, CH * len(ORDER)), (0, 0, 0, 0))
    anims = {}
    for ri, act in enumerate(ORDER):
        fl = allf[g][act][:8]
        anims[act] = {'row': ri, 'frames': len(fl)}
        for i, (im, cx) in enumerate(fl):
            cell = Image.new('RGBA', (CW, CH), (0, 0, 0, 0))
            cell.paste(im, (int(round(half - cx)), BASE - im.height))
            allf[g][act][i] = cell
            atlas.paste(cell, (i * CW, ri * CH))
    atlas.save('%s/crew-%s-atlas.png' % (OUT, g))
    # logo panel on the back view (turn frame 5 = index 4)
    back = np.asarray(allf[g]['turn'][4]); v = masks(back[..., :3])['vest'] & (back[..., 3] > 128)
    ys, xs = np.where(v); x0, x1 = xs.min(), xs.max()
    y0, y1 = ys.min(), ys.max(); w = x1 - x0; h = y1 - y0
    meta['characters'][g] = {'atlas': 'crew-%s-atlas.png' % g, 'animations': anims,
                             'logoPanel': {'animation': 'turn', 'frame': 4, 'x': int(x0 + w * .30), 'y': int(y0 + h * .16), 'w': int(w * .40), 'h': int(h * .40)}}
meta.update({'cell': {'w': CW, 'h': CH}, 'anchor': {'x': half, 'y': BASE},
             'keyColors': {'skin': '#D9A066', 'hair': '#1E50FF', 'vest': '#B6FF00', 'note': 'approximate; select by hue range, see README'}})
json.dump(meta, open(OUT + '/crew-sprites.json', 'w'), indent=1)
json.dump({'CW': CW, 'CH': CH}, open('ts/dims.json', 'w'))
print('cell', CW, CH, json.dumps(meta['characters']['f']['logoPanel']), json.dumps(meta['characters']['m']['logoPanel']))
