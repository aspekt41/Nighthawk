//! Play Nighthawk in a browser.
//!
//! This program holds one game and answers browsers over HTTP: the API
//! from `nighthawk-api` as JSON, and the pages that use it.
//!
//! | Module | What it does |
//! |---|---|
//! | `args` | Command-line options |
//! | `art` | The browser's tile set and pictures, from `data/web/` |
//! | `guard` | Which requests to answer, so other websites can't play |
//! | `pages` | The desktop and phone pages, and which one to send |
//! | `web` | The addresses, and what each answers |

use std::fs::File;
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nighthawk_api::content;
use nighthawk_api::saves::{self, SaveFileError, SaveSlot};
use nighthawk_api::session::Session;

use args::{Options, Parsed, USAGE};
use web::Shared;

mod args;
mod art;
mod guard;
mod pages;
mod web;

/// How often a changed game is saved. A closed browser tab doesn't say
/// goodbye, so the server can't wait to be told.
const SAVE_EVERY: Duration = Duration::from_secs(5);

fn main() -> ExitCode {
    let options = match args::parse_args(std::env::args().skip(1)) {
        Ok(Parsed::Run(options)) => options,
        Ok(Parsed::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("nighthawk-server: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match serve(&options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("nighthawk-server: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Loads everything, then answers requests until it's told to stop.
///
/// `#[tokio::main]` starts Tokio, which runs `async` code: functions that
/// can wait (for a request, a timer, Ctrl-C) without holding up others.
/// `Box<dyn Error>` is any kind of error, since this only prints them.
#[tokio::main]
async fn serve(options: &Options) -> Result<(), Box<dyn std::error::Error>> {
    let data = content::data_dir()?;
    let ship = options.ship.as_deref().unwrap_or(content::START_MAP);
    let map = content::load_map(&data, ship)?;
    let art = art::load(&data, &map.content)?;
    // Held until the server stops, so a terminal game can't use the same
    // saves.
    let (slot, _claim) = claim_saves()?;
    let seed = options.seed;
    let session = Session::new(map, slot, move || seed.unwrap_or_else(seed_from_clock));
    let shared = Shared::new(session, art);

    let listener = tokio::net::TcpListener::bind((options.listen, options.port))
        .await
        .map_err(|e| format!("can't listen on {}:{}: {e}", options.listen, options.port))?;
    println!("{}", args::welcome(listener.local_addr()?));
    let saving = tokio::spawn(save_often(shared.clone()));
    axum::serve(listener, web::routes(shared.clone()))
        .with_graceful_shutdown(asked_to_stop())
        .await?;
    saving.abort();
    match shared.session().save() {
        true => println!("Saved. Goodbye."),
        false => eprintln!("nighthawk-server: the game could not be saved"),
    }
    Ok(())
}

/// The save slot, claimed for this server.
fn claim_saves() -> Result<(Option<SaveSlot>, Option<File>), SaveFileError> {
    let Some(dir) = saves::default_save_dir() else {
        return Ok((None, None));
    };
    let slot = SaveSlot::in_dir(&dir);
    let claim = slot.claim()?;
    Ok((Some(slot), Some(claim)))
}

/// Saves the game every few seconds while it changes.
async fn save_often(shared: Shared) {
    let mut ticks = tokio::time::interval(SAVE_EVERY);
    loop {
        ticks.tick().await;
        shared.session().save();
    }
}

/// Waits for Ctrl-C, or for being told to stop some other way (`kill`, or
/// the machine shutting down), so the game is saved either way.
async fn asked_to_stop() {
    let ctrl_c = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut told) = signal(SignalKind::terminate()) {
            // `select!` waits for whichever comes first.
            tokio::select! {
                _ = ctrl_c => {}
                _ = told.recv() => {}
            }
            return;
        }
    }
    // Nothing useful to do if even Ctrl-C can't be listened for.
    let _ = ctrl_c.await;
}

/// A seed for a new game when none was asked for: the time in seconds.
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
        assert!(seed_from_clock() > 1_735_689_600);
    }
}
