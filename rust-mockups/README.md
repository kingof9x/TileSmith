# Rust interface mock-ups

The same TileSmith screen (left menus, toolbar, wall preview, Engineering data) built twice, once with
[Slint](https://slint.dev) and once with [egui](https://github.com/emilk/egui), to choose the toolkit for the Rust
rewrite. Not part of the app. Windows under 900 px wide switch to the stacked phone layout, like today.

- `cargo run --release -p slint-mock` / `cargo run --release -p egui-mock`
- `MOCK_SIZE=412x880` opens a phone-sized window.
- Windows .exe files and Android APKs: Actions › Rust UI mock-ups.

Fonts: JetBrains Mono (SIL Open Font License), the same font the app uses.
