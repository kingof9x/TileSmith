# Pixel crew and wiring: detail sliders and depth (2026-12-03)

Callum: "For the crew, can both be added and made accessible with a detail slider? For the wiring animations. They all
look good but need more detail because they will be drawn on very large screens. Same goes to the crew."
"Both" = the Sculpted and Splat-painted looks from the pixel-splats depth preview.

- Technicians › Pixel shading (pxShade): Flat | Sculpted | Splat-painted. Sculpted/Splat build the figure from SDF round
  cones and ellipsoids on the skeleton and ray-march them in a WebGL2 fragment shader (pxGL, pxShapes, pxSculpt), then
  ink the outline and depth edges on the CPU. No WebGL2 → Flat, and the crew note says so.
- Technicians › Pixel detail (pxDetail, 32-240, default 56): art pixels a tech is tall, capped at their screen height.
- Wiring animation › Detail (wfxDet, 1-6): the wfx layer canvas is DQ times finer; wfx.q(DQ) makes every effect step
  and snap at 1/DQ layer pixels. Capped at the layer scale g so a fine pixel is never below one screen pixel.
- Wiring animation › Depth (wfxDepth): tile bevels, drop shadow, half-resolution blurred glow scaled up blocky.
- Speed (headless, software GL): Sculpted ~14 ms a frame at detail 56, ~110 ms at 200. A real GPU is much faster, but
  readPixels stalls, so very high detail with many techs may drop frames on weak machines.
- Test: tests/pixelcrew_test.py (shading/detail combos draw differently, options only for Pixel, wiring Detail/Depth,
  cap at 6). Prints ALL OK.
- Not yet checked by Callum.
