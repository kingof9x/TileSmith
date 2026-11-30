# Lower idle CPU (2026-11-30)

Callum: "Is there any further optimization or performance work that can be done to make things use resources more
efficiently and or use less system resources?"
- tick(): the still-picture safety-net redraw is once a second instead of 4 times (still 4 times while NDI®, Spout or
  Syphon run, so their "Save CPU" rate is unchanged).
- poke(): moving the mouse without a button pressed no longer counts as activity. It used to make the whole wall redraw
  at 60 fps for 1.2 s whenever the mouse moved anywhere over the window, including the side panels.
- loop(): naps when nothing moves, nobody is interacting and no output window or recording is running: it checks again
  every 200 ms with a timer instead of asking for every screen refresh. poke() wakes it at once.
- Measured in Electron 44 under Xvfb (software GPU), all TileSmith processes, % of one core:
  idle default 8.3 -> 2.3; mouse over panel 55.6 -> 8.9; 4K 4-wall show idle 27.3 -> 8.2; same with mouse over panel
  109 -> 13.4. Animations and outputs run as before.
- Test: manual-src/tests/idle_test.py.

## Part 2 (same day): "continue working on the other four"
- Layer cache (lay(), lcOn(), wallMoves()): while something animates, a finished wall whose picture does not move is
  copied in whole (W); a moving wall's borders, labels, shade footer and wiring paths are one layer (AB), or A and B
  around tile glitches. Key: JSON of S + walls, language, canvas, installed tile count, LAYGEN (forceRen, once a
  second). Emptied when nothing moves. All layers together stay under 2x the canvas's pixels.
- cvSwapCheck() (from outSync()): master canvases are GPU-backed and become willReadFrequently only while NDI®,
  Spout/Syphon, the desktop recording or the loop export read pixels back; the picture is copied across.
- main.js sends 'ts-minimized'; while minimised with no output, recording or export the loop draws nothing.
- Not done: drawing at screen size when no output runs. The exports read the master canvas directly, labels have
  minimum sizes in canvas pixels, and zooming in needs full resolution, so it would change what you check against.
- Measured in Electron under Xvfb (software GPU, so the GPU canvas cannot show its gain here): 4K 4-wall show with the
  DVD logo 13 -> 20 fps, with one sweep wall 10 -> 13 fps, at the same CPU; +60 to 75 MB while animating, back to
  normal when still. Tests: idle_test.py (cache matches direct drawing, canvas swap), electron_test.py (minimise.js).
