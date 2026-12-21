//! The terminal front-end for Nighthawk.
//!
//! This file only starts things up and runs the loop that reads keys and
//! draws frames. The rest lives in modules:
//!
//! | Module | What it does |
//! |---|---|
//! | `app` | The screens (title menu, playing, editing) and what each action does |
//! | `editor` | The level editor: change a map file, save it, play-test it |
//! | `keys` | Which key means which action |
//! | `title` | The title menu's state |
//! | `ui` | Drawing everything |
//! | `content` | Loading maps, with the tile set and keys to show them |
//! | `skin` | The tile set and action keys: how content looks and is used |
//! | `args` | Command-line options |
//!
//! The words, the saves and the loading of `data/` are shared with the other
//! front-ends, in the `nighthawk-api` crate.
//!
//! The loop blocks waiting for the next key, so it uses no CPU while idle and
//! the game never moves on its own (decision D7).

use std::fs::File;
use std::io;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use ratatui::crossterm::event::{self, Event as TermEvent};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate};
use ratatui::{DefaultTerminal, Frame};

use app::App;
use args::{Parsed, USAGE};
// Shared with the other front-ends. Importing them here, at the crate's
// root, lets every module still say `crate::text` and `crate::saves`.
use nighthawk_api::{describe, saves, text};
use saves::SaveSlot;

mod app;
mod args;
mod character;
mod choose;
mod content;
mod editor;
mod haul;
mod help;
mod keys;
mod skin;
mod title;
mod ui;

fn main() -> ExitCode {
    let options = match args::parse_args(std::env::args().skip(1)) {
        Ok(Parsed::Run(options)) => options,
        Ok(Parsed::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("nighthawk: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    // Load content, and the tile set and keys that show it, before
    // touching the terminal, so a bad map file prints a normal error
    // message instead of garbling the screen.
    let (start_map, skin) = match content::load_start(options.ship.as_deref()) {
        Ok(loaded) => loaded,
        Err(e) => {
            eprintln!("nighthawk: {e}");
            return ExitCode::FAILURE;
        }
    };
    // `--edit` opens the editor, also before touching the terminal so a
    // bad map file is a plain error message.
    let editor = options.edit.as_deref().map(|target| {
        let path = content::ship_file(target);
        editor::Editor::open(&path, &start_map.content)
    });
    let editor = match editor.transpose() {
        Ok(editor) => editor,
        Err(e) => {
            eprintln!("nighthawk: {e}");
            return ExitCode::FAILURE;
        }
    };
    // Held until the game closes, so a server can't use the same saves.
    let (slot, _claim) = match claim_saves(editor.is_some()) {
        Ok(claimed) => claimed,
        Err(e) => {
            eprintln!("nighthawk: {e}");
            return ExitCode::FAILURE;
        }
    };
    // In the editor, `--seed` is the seed its play-tests use.
    let seed = options.seed.filter(|_| editor.is_none());
    let mut app = App::new(start_map, skin, slot, seed, seed_from_clock);
    let start = options.ship.as_deref().unwrap_or(content::START_MAP);
    app.ship_file = Some(content::ship_file(start));
    app.test_seed = options.seed;
    if let Some(editor) = editor {
        app.edit(editor);
    }

    // `ratatui::run` switches the terminal into raw mode and the alternate
    // screen, runs our closure, and restores the terminal afterwards, even if
    // the game panics.
    match ratatui::run(|terminal| run(app, terminal)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("nighthawk: terminal error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The save slot, claimed for this program. If another game has it, that's
/// an error, except in the level editor, which only edits maps: it opens
/// without a save slot.
fn claim_saves(editing: bool) -> Result<(Option<SaveSlot>, Option<File>), saves::SaveFileError> {
    let Some(dir) = saves::default_save_dir() else {
        return Ok((None, None));
    };
    let slot = SaveSlot::in_dir(&dir);
    match slot.claim() {
        Ok(claim) => Ok((Some(slot), Some(claim))),
        // A folder that can't be made: saving will say so when it's tried.
        Err(saves::SaveFileError::Io { .. }) => Ok((Some(slot), None)),
        Err(_) if editing => Ok((None, None)),
        Err(e) => Err(e),
    }
}

/// Draw, wait for a key, react; until the app says to quit.
fn run(mut app: App, terminal: &mut DefaultTerminal) -> io::Result<()> {
    while !app.quit {
        draw(terminal, |frame| ui::render(&app, frame))?;
        // `event::read` blocks until something happens. A resize just falls
        // through to the next loop pass, which redraws at the new size.
        if let TermEvent::Key(key) = event::read()? {
            app.handle_key(key);
        }
    }
    Ok(())
}

/// Draws one frame inside a synchronized update (DEC mode 2026), so terminals
/// that support it show the whole frame at once instead of tearing. Terminals
/// that don't support it ignore the two escape codes.
fn draw(terminal: &mut DefaultTerminal, render: impl FnOnce(&mut Frame)) -> io::Result<()> {
    execute!(terminal.backend_mut(), BeginSynchronizedUpdate)?;
    terminal.draw(render)?;
    execute!(terminal.backend_mut(), EndSynchronizedUpdate)?;
    Ok(())
}

/// A seed for a new game when the player didn't pick one: the current time
/// in seconds. Reading the clock is fine here in the front-end. The sim never
/// does it (D18), it just receives the number.
fn seed_from_clock() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_seed_is_a_plausible_time() {
        // Any time after 2025 means the clock was read, not defaulted to 0.
        assert!(seed_from_clock() > 1_735_689_600);
    }
}
