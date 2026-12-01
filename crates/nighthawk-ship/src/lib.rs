//! The ship database: a Nighthawk map or saved game as SQLite tables, so
//! you can ask it questions ("where is every laser cutter?"). It only
//! reads: maps are changed with the level editor.
//!
//! See `docs/scoping/06-map-storage-experiment.md` (D92). The game itself
//! never uses it: the sim stays pure (no files, no database), and this
//! crate sits beside the front-end, reading files.
//!
//! - [`export`] writes a ship (a map or a world) into the tables of
//!   `schema.sql`.
//! - [`files`] reads content, maps, saves and databases from disk.

pub mod cli;
pub mod export;
pub mod files;
pub mod ship;

pub use ship::{Ship, Source};
