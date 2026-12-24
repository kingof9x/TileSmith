# TileSmith in Rust

The full rewrite of TileSmith in Rust, with a [Slint](https://slint.dev) interface: one codebase for Windows, Mac,
Linux, Android and iOS, with no web page or Electron inside. It lives next to the Electron app until it does
everything that app does; nothing here changes the Electron app or its releases.

| Folder | What it is |
| --- | --- |
| `core/` | the design: settings, walls, canvases, tile catalogue, project files, engineering figures |
| `render/` | draws the canvas at full LED resolution (test patterns, overlays) |
| `app/` | the window (`app/ui/app.slint`) and everything that talks to the system |
| `data/` | tables copied from today's app by `tools/extract.js` (tile models, processors, defaults, translations) |
| `fonts/` | JetBrains Mono (interface) and Liberation Sans (canvas text, same widths as Arial), both SIL OFL |

- Run: `cargo run --release -p tilesmith` · Test: `cargo test --release`
- After the Electron app's tables change: `node tools/extract.js` (needs Playwright with Chromium).
- Builds for every system: Actions › Rust app.
- Its autosave is `state-rust.json` in the TileSmith settings folder, so it never overwrites the Electron app's session.

Rules for the port: every feature behaves like today's app (same figures, same test patterns pixel for pixel, same
project files). Nothing new is added while porting; feature ideas wait until the port is done.
