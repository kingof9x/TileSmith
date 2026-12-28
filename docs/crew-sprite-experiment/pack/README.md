# Crew sprite pack (template character for TileSmith)

Two body types (`f`, `m`), 32 frames each, drawn with marker colours so the app can
set skin, hair and vest colour per crew member and paint a logo on the vest.

## Files
- `crew-f-atlas.png`, `crew-m-atlas.png`: transparent atlases, 8 columns x 4 rows.
- `crew-sprites.json`: cell size, anchor, animation rows, logo panel.
- `demo-recolour.gif`: three recoloured crew members playing the whole build sequence.

## Layout
Every cell is the same size (`cell.w` x `cell.h` in the JSON). In each cell the
character's torso centre is at `anchor.x` and the feet stand on `anchor.y`.
The figure is 360 px from feet to the top of the hair. All frames face RIGHT;
flip horizontally for the other direction.

| Row | Name | Frames | Use in the build animation |
|---|---|---|---|
| 0 | `walk_carry` | 8, loops | `walkin`, `move`: three-quarter front, hands in carry pose (no tile drawn) |
| 1 | `walk_empty` | 8, loops | `walkout`: three-quarter front, arms swinging |
| 2 | `place` | 8, once | `place`: 0-1 turn to side view, 2-5 lift, 6-7 `lock` pose (alternate for the shake) |
| 3 | `turn` | 8, once | `walkout` start: 0 arms up, 1 lowering, 2 side view, 3 three-quarter back, 4 full back (vest logo), 5 three-quarter back other way, 6 side view facing LEFT, 7 front view idle |

The carried tile is not in the art. Draw it in code at the hands, as the app does now.

## Recolouring
Marker colours (approximate, the art has one shadow tone per colour):
skin `#D9A066`, hair `#1E50FF`, vest `#B6FF00`. Select pixels by HSV range and
keep the shading by scaling the new colour by the pixel's brightness:

```js
// d = ImageData.data of one frame; skin/hair/vest = [r,g,b] 0..255
function recolour(d, skin, hair, vest) {
  for (let i = 0; i < d.length; i += 4) {
    if (d[i + 3] < 8) continue;
    const r = d[i] / 255, g = d[i + 1] / 255, b = d[i + 2] / 255;
    const mx = Math.max(r, g, b), mn = Math.min(r, g, b), dl = mx - mn;
    if (dl < 1e-6) continue;
    let h = mx === r ? ((g - b) / dl) % 6 : mx === g ? (b - r) / dl + 2 : (r - g) / dl + 4;
    h = (h * 60 + 360) % 360; const s = dl / mx, v = mx;
    let c = null, ref = 1;
    if (h > 200 && h < 262 && s > 0.38 && v > 0.25) c = hair;
    else if (h > 55 && h < 105 && s > 0.45 && v > 0.45) c = vest;
    else if (h > 14 && h < 46 && s > 0.25 && s < 0.8 && v > 0.5) { c = skin; ref = 0.85; }
    if (!c) continue;
    const k = Math.min(1.15, v / ref);
    d[i] = Math.min(255, c[0] * k); d[i + 1] = Math.min(255, c[1] * k); d[i + 2] = Math.min(255, c[2] * k);
  }
}
```
Recolour once per crew member into an offscreen canvas and cache it; do not recolour every frame.

## Vest logo
`logoPanel` in the JSON is a rectangle (cell coordinates) on the full back view,
`turn` frame 4. Draw the logo there after recolouring. It is an estimate of the plain
area between the shoulder bands; on the `f` body the ponytail hangs over its top.
Only that frame shows the whole back. Do not bake logos into the art: a flipped
sprite would mirror them.

## Known limits
- Frames are about 360 px tall; they will look soft if the tech is drawn much larger.
- Hands are in fixed poses, so they only roughly meet the tile's corners.
- The art comes from separate generated sheets: face and boots differ slightly
  between rows (most visible on `f` `walk_empty`).
- No hard hat. No Fix glitch poses.
- Each walk is 8 frames, but frames 4-7 closely repeat frames 0-3.
