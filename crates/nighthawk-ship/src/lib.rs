//! The ship database: a Nighthawk map or saved game as SQLite tables, so
//! you can ask it questions ("where is every laser cutter?") and edit it,
//! then write it back out as a map file the game loads.
//!
//! This is an experiment (see `docs/experiments/ship-database.md`). The
//! game itself never uses it: the sim stays pure (no files, no database),
//! and this crate sits beside the front-end, reading and writing files.
//!
//! - [`export`] writes a ship (a map or a world) into the tables of
//!   `schema.sql`.
//! - [`files`] reads content, maps, saves and databases from disk.

pub mod cli;
pub mod export;
pub mod files;
pub mod ship;

pub use ship::{Ship, Source};
