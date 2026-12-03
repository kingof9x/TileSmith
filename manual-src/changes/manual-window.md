# 📖 Manual button: the manual in its own window (2026-12-02)

Callum: "Can you add the manual to the app? I think a button at the top to open a window in the app with the manual
would be great."
- Top bar, bottom row: **📖 Manual** between ⓘ Info and Report a bug / feedback (action `manual`, `openManual()`).
  TR group "// User manual" (a new key, because "Manual" already means "by hand" in the wiring menus).
- Desktop: main.js `ts-manual` opens tilesmith-desktop/TileSmith-Manual.pdf in a second window (title "TileSmith
  Manual", 1100 × 900) with Chromium's built-in PDF viewer: page list, search (Ctrl+F), zoom, print. Offline.
  The window is sandboxed with no Node.js, only shows the PDF, and web links in it go to the system browser. A second
  press brings the open window to the front instead of opening another one.
- package.json build.files now includes TileSmith-Manual.pdf (about 3.5 MB), loaded from inside app.asar.
- Web version, or a desktop build without the PDF: opens
  https://github.com/kingof9x/TileSmith/releases/latest/download/TileSmith-Manual.pdf (Mobile-Manual on the mobile app).
- The PDF in the repo is the one Build documentation commits after each release, so an app build carries the manual
  of the release before it (a 3.13 build shows the 3.12 manual) until the docs are rebuilt. Not changed: building
  the manual inside Build and release would mean editing the shared release workflow.
- Checked in real Electron 44 on Linux (from the folder and from a packed app.asar): button opens the PDF window,
  second press keeps one window, the ndi.video link in the PDF went to shell.openExternal, `require` is undefined in
  the manual window. Not checked on Windows or Mac.
