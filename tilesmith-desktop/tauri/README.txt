TILESMITH ON TAURI (TRIAL)
==========================
A trial of TileSmith on Tauri instead of Electron, to find out how much memory it saves and whether NDI® output keeps
up. It runs the SAME app page as every other build (../app/index.html). The Electron app is unchanged and is still
the one that gets released.

HOW IT FITS TOGETHER
  scripts/prepare.js     copies ../app into dist/ and loads src/tauri-bridge.js in front of the app's own script
  src/tauri-bridge.js    gives the page window.TSM (the same interface the phone apps use) backed by Rust commands
  src-tauri/src/main.rs  the window, saving files (system Save dialog), recordings, links, keeping the computer awake
  src-tauri/src/ndi.rs   real NDI® output: loads the NDI® runtime and sends the frames the page hands over as raw bytes

WHAT WORKS IN THIS TRIAL
  The whole page: walls, engineering, patterns, animation, translations, autosave (kept by the web view).
  Exports (PNG, PDF, binder, CSV, labels, Resolume XML ...): the system Save dialog asks where to put each file.
  Web and mail links open in the system browser / mail app.
  Real NDI® output, one source per canvas, using the installed NDI® Runtime or NDI® Tools.
  Export video records an MP4 the way the phone apps do (the web view's own encoder), then asks where to save it.

NOT IN THE TRIAL YET (Electron only for now)
  Spout and Syphon, sending a canvas to a display, HAP / ProRes / DVD loop video (ffmpeg), Check for updates,
  add-ons, the bug-report screenshot, saving straight into Resolume's preset folder, the built-in NDI® runtime.

BUILD IT
  Needs Node.js 22+ and Rust (https://rustup.rs). Linux also needs the WebKitGTK libraries
  (Ubuntu: sudo apt install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev libxdo-dev).
     npm install
     npm start          (runs it straight from the source)
     npm run dist       (makes the installer in src-tauri/target/release/bundle)
  Or download a ready build from GitHub: Actions > Tauri trial builds > the latest run > Artifacts.

SIDE BY SIDE WITH THE ELECTRON APP
  The trial is called "TileSmith Tauri Trial" everywhere (program, window title, Task Manager, Start menu) and keeps
  its own settings, so it can run at the same time as the normal TileSmith to compare them.
