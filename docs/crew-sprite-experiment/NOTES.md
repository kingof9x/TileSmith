# Crew sprite experiment (December 2026)

An experiment in replacing the drawn technician with generated sprite art. **It is paused and
nothing here is used by the app.** The sprites were rejected because the hands do not hold the
tile. A fix is proposed below but cannot be tried until the Rust rewrite is finished.

## What Callum asked for

A template crew character for the LED build animation:

- every crew member wears a hi-vis vest that a logo can be painted on;
- hair colour, skin colour and gender can be set per crew member.

## What was made

| Folder / file | What it is |
|---|---|
| `pack/` | The sprite pack: two atlases (woman `f`, man `m`), 32 frames each, with `crew-sprites.json` and a `README.md` that explains the layout, the recolour code and the logo panel. `demo-recolour.gif` shows three recoloured crew members playing the whole build sequence. |
| `holding-a-tile.png` | Mock-up of the sprites holding three tile sizes. Orange rings show where the app puts the hands today. **This is why the sprites were rejected.** |
| `raw-sheets/` | The ten generated sheets the pack was cut from (magenta background, marker colours). The `_a` walk_empty sheets were replaced by the `_b` ones. |
| `scripts/` | The scripts that made everything (see "Scripts" below). |
| `turnarounds/` | Earlier test: three characters drawn from five angles. Not used. |
| `walk-test/` | Earlier test: a first walk cycle. The poses were too extreme. Not used. |
| `scene/` | The first full-scene image of a crew building a wall, its prompt, and an earlier hand-coded SVG that Callum rejected. |

## How the sprites work

- All art faces right; flip it for the other direction.
- Skin, hair and vest are drawn in marker colours (tan, pure blue, lime). Code swaps them for any
  colour and keeps the shading. See `pack/README.md` for the code.
- The vest logo is painted by the app onto a marked rectangle on the back view, so it never
  appears mirrored.
- Four animations per body type: walk carrying, walk empty-handed, place/lock, and turn.

## Why it was rejected

In the app the hands reach the exact top corners of the tile, whatever its size and wherever the
slot is. A sprite has one fixed arm pose:

- **Carrying:** the hands are near the tile's top edge but bunched together, and miss on wide tiles.
- **Placing and locking:** the sprites reach overhead, but the tile slots in beside the tech between
  knee and waist height, so the arms point at empty air.

Callum's verdict: not acceptable, none of the three cases is close.

## Proposed fix (not tried)

1. **Arms drawn by the app (recommended).** Regenerate the carry and place frames without arms and
   let the app draw the arms with its existing reach-to-the-corners code, in the crew member's skin
   and glove colours. About four new images.
2. **Several fixed arm heights.** Draw the placing pose at low, middle and high reach and pick the
   nearest. About six new images; hands still miss on wide tiles.

Waiting on: the Rust rewrite, so the fix can be tested in the app.

## Other known limits

- Frames are about 360 px tall (the image model ignored requests for larger output), so they look
  soft if the tech is drawn much bigger.
- Each walk has 8 frames, but frames 4-7 closely repeat frames 0-3.
- The woman's empty-handed walk came from a separate image; her face and boots differ slightly.
- The logo rectangle is an estimate and is small; on the woman the ponytail hangs over its top.
- No hard hat and no Fix glitch poses.

## How the images were generated

- Model: Google `gemini-3-pro-image-preview`, called through the OpenAI-compatible endpoint
  `https://generativelanguage.googleapis.com/v1beta/openai/images/generations`.
- The key was never in a file or a command. In the Claude cloud session it was saved as a network
  secret and added to requests by the session's proxy, which is why the scripts send no key. To run
  them elsewhere, add an `Authorization: Bearer` header read from an environment variable.
- The project needs billing turned on; the free tier has an image quota of zero.
- Output is always 1376x768 whatever size is requested.
- Cost: about 17 images were billed over the whole experiment, estimated at $2.20-$4.10 in total.
  Check Google AI Studio for the real figure.
- The prompt vocabulary for the first scene came from the "Studio Ghibli Specialist" prompt skill in
  `0xzgbot/hermes-media-skill-pack` (MIT). That skill only writes prompts; it does not draw.

## Scripts

They were written in a temporary session folder and are saved as they were run. They expect to be
run from a folder that contains them in a `ts/` subfolder (`ts/gen.py`, `ts/raw/`, `ts/pack/`), so
adjust the paths before reusing them. They need Python 3 with Pillow and NumPy.

| Script | What it does |
|---|---|
| `gen.py` | Generates one sprite sheet: `python3 ts/gen.py <f or m> <walk_carry, walk_empty, place or turn> <tag>`. Holds the full prompts. |
| `build.py` | Cuts the raw sheets into frames, scales and aligns them, and writes the atlases and `crew-sprites.json`. |
| `demo.py` | Recolours the frames and writes `demo-recolour.gif`. |
| `hold.py` | Draws `holding-a-tile.png` from the tile positions in `manual-src/kit-docs/04-ANIMATIONS.md`. |
| `turnaround_sheet.py`, `walk_test.py`, `walk_test_cut.py` | The earlier turnaround and walk tests. |
