//! What every Nighthawk front-end shares.
//!
//! The rules are in `nighthawk-sim`, which knows nothing of files, words or
//! players' screens. This crate sits between it and the front-ends (the
//! terminal, the browser pages), so each of them says and saves things the
//! same way:
//!
//! | Module | What it does |
//! |---|---|
//! | `content` | Finding `data/` and loading content and maps |
//! | `saves` | Finding the save folder and reading and writing saves |
//! | `text` | The words for events, and why something can't be done |
//! | `describe` | The words for what things are |
//! | `log` | The message log |
//! | `scene` | The API's answers: what you can see and do, as plain data |
//! | `session` | The API's door: ask for the scene, send a request |

pub mod content;
pub mod describe;
pub mod log;
pub mod saves;
pub mod scene;
pub mod session;
pub mod text;
