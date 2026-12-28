import json, numpy as np, sys
from PIL import Image, ImageDraw, ImageFont
sys.path.insert(0, 'ts')
exec(open('ts/build.py').read().split("meta = {'targetHeight'")[0].split("def cut(")[0])  # hsv(), masks(), runs()
meta = json.load(open('ts/pack/crew-sprites.json')); CW, CH = meta['cell']['w'], meta['cell']['h']
def hexrgb(h): h = h.lstrip('#'); return np.array([int(h[i:i + 2], 16) for i in (0, 2, 4)], float)
def recolor(cell, skin, hair, vest):
    a = np.asarray(cell).copy(); rgb = a[..., :3].astype(float); mk = masks(a[..., :3]); v = rgb.max(2) / 255
    for name, col, ref in (('skin', skin, .85), ('hair', hair, 1.0), ('vest', vest, 1.0)):
        m = mk[name]; k = np.clip(v[m] / ref, 0, 1.15)[:, None]
        rgb[m] = np.clip(hexrgb(col)[None] * k, 0, 255)
    a[..., :3] = rgb.astype(np.uint8); return Image.fromarray(a)
def frames(g): 
    at = Image.open('ts/pack/' + meta['characters'][g]['atlas'])
    return {n: [at.crop((i * CW, d['row'] * CH, (i + 1) * CW, (d['row'] + 1) * CH)) for i in range(d['frames'])] for n, d in meta['characters'][g]['animations'].items()}
CREW = [('f', '#8d5524', '#2b1d14', '#b6ff00', 'TILESMITH'), ('m', '#ffdbac', '#b5532a', '#ff7a1a', 'CREW'), ('f', '#f1c27d', '#d8c690', '#00d0ff', 'LED')]
try: font = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf', 13)
except Exception: font = ImageFont.load_default()
seqs = []
for g, skin, hair, vest, logo in CREW:
    F = frames(g); lp = meta['characters'][g]['logoPanel']
    R = {n: [recolor(c, skin, hair, vest) for c in fl] for n, fl in F.items()}
    back = R['turn'][4]; d = ImageDraw.Draw(back)
    tw = d.textlength(logo, font=font); d.text((lp['x'] + (lp['w'] - tw) / 2, lp['y'] + lp['h'] / 2 - 8), logo, fill=(20, 20, 20, 255), font=font)
    mir = lambda im: im.transpose(Image.FLIP_LEFT_RIGHT)
    seq = [(c, 110) for c in R['walk_carry']] * 2 + [(c, 130) for c in R['place']] + [(R['place'][6], 90), (R['place'][7], 90)] * 2 + [(c, 150) for c in R['turn'][0:7]] + [(mir(c), 110) for c in R['walk_empty']] * 2
    seqs.append(seq)
n = max(len(s) for s in seqs); out = []; dur = []
for i in range(n):
    fr = Image.new('RGB', (CW * len(seqs), CH + 10), (40, 44, 52))
    for j, s in enumerate(seqs):
        c, d_ = s[i % len(s)]; fr.paste(c, (j * CW, 5), c)
    out.append(fr); dur.append(seqs[0][i % len(seqs[0])][1])
out[0].save('ts/pack/demo-recolour.gif', save_all=True, append_images=out[1:], duration=dur, loop=0)
strip = Image.new('RGB', (CW * 6, CH + 10), (40, 44, 52))
for k, (j, i) in enumerate([(0, 3), (0, 21), (0, 30), (1, 30), (1, 40), (2, 21)]):
    c = seqs[j][i][0]; strip.paste(c, (k * CW, 5), c)
strip.save('ts/demo_strip.png'); print('frames', n)
