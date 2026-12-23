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
//! | `making` | Crafts and constructions, and choosing what to make them from |
//! | `hauling` | Moving things between your pockets and what's around you |
//! | `needs` | How your body is doing against what's around you |
//! | `ingredients` | Where to find what the crafts you know use |
//! | `log` | The message log |
//! | `scene` | The API's answers: what you can see and do, as plain data |
//! | `panel` | More answers: what you carry, can make, build and so on |
//! | `overlay` | More answers: the air, heat or wiring of a deck |
//! | `session` | The API's door: ask for the scene, send a request |

pub mod content;
pub mod describe;
pub mod hauling;
pub mod ingredients;
pub mod log;
pub mod making;
pub mod needs;
pub mod overlay;
pub mod panel;
pub mod saves;
pub mod scene;
pub mod session;
pub mod text;
