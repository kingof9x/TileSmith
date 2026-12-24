//! TileSmith's design: settings, LED walls, canvases, the built-in catalogues and the engineering figures.
//! Ported from tilesmith-desktop/app/index.html. Settings are kept as JSON values under the same key names as the
//! web app, so projects (.tilesmith) open and save the same way in both apps.
pub mod actions;
pub mod cable;
pub mod catalog;
pub mod distro;
pub mod ds;
pub mod edit;
pub mod eng;
pub mod export;
pub mod fmt;
pub mod half;
pub mod info;
pub mod labels;
pub mod power;
pub mod proccfg;
pub mod project;
pub mod pull;
pub mod rc;
pub mod rig;
pub mod sets;
pub mod undo;
pub mod ut;
pub mod view;
pub mod wiring;

pub use catalog::{tables, Tables};
pub use project::{Canvas, Project};
