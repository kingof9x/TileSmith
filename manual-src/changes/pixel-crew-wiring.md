# Pixel crew and Wiring animation (2026-12-03)

Callum asked for pixel-style LED techs (as an option for the LED build and Fix glitch) and new animations for data and
power wiring, using pixelfx (github.com/patch-gg/pixelfx, MIT). Preview first: https://claude.ai/artifact/Bc67urYw5dZexpYRbWeGy7.
He picked tech style B (detailed, about 56 px tall, smooth timing), kept both data styles and both power styles, and asked
for a third power style that looks like fire, called Firecon.

- Technicians › Character style › Pixel (TSTY). CX.drawPixel poses the same skeleton as Backlit / Hand-drawn, draws it in
  colour with drawFig() into a small canvas (PXART 56 px), snaps alpha and colour, adds a 1 px ink outline, ink between
  dark and light parts and a top-left light, then scales it up without smoothing. Build and Fix glitch use it unchanged.
- Animation Options › Wiring animation: S.wfxD (Off | Signal packets | Run the cable), S.wfxP (Off | Electric arc |
  Power up | Firecon). wfxDraw() runs after repDraw in render(), on a pixel layer of about 20 px per tile, only over
  installed tiles. Run the cable / Power up darken tiles not reached yet and flash each tile as it is reached (0.32 s a
  tile, 4.5 s hold, repeating). wfxOn() keeps animNow() true. wfxUI() explains what is missing (processor / distro).
- Credits in COPYRIGHT-AND-ARTWORK.txt; manual and spec updated.
- Test: tests/pixelcrew_test.py. Prints ALL OK.
- Not yet checked by Callum in the app.
- 2026-12-03 later: Callum asked for more styles; preview added Data C-E and Power D-F, and he asked for all of them in
  PR #69: Light pulse, Data snake, Binary stream (data); Plasma, Spark shower, Overload (power).
