//! The level editor: change a ship's map file from inside the game.
//!
//! Started with `--edit <ship or path>`, or `e` on the title menu (which
//! edits the ship new games start on). It holds the map as the sim loads
//! it (a `LoadedMap`), changes it with the sim's own edit operations
//! (`LoadedMap::set_structure`, `add_furniture`…), which check what the
//! map loader checks, and saves it with the sim's `write_map`. The sim
//! stays pure: reading and writing the file happens in `file.rs` here.
//!
//! What the editor shows is the whole deck, with no darkness or field of
//! view, a cursor, and a panel describing the tile under it. See
//! [`crate::keys::EDITOR_KEYS`] for the keys.
//!
//! Every change keeps the map before it on an undo stack. Maps are small
//! (the big ship is five 64 × 32 decks), so keeping whole copies is
//! simpler than recording how to reverse each kind of change.

mod draw;
mod file;
mod find;
mod palette;

use std::path::{Path, PathBuf};

use nighthawk_sim::{Content, DeckAir, EditError, LoadedMap, Piece, Pos};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

pub use draw::render;
pub use file::ship_path;
pub use palette::Brush;

use crate::keys::{self, EditorAction};
use crate::ui::capitalised;

/// How many changes `u` can undo. Older ones are forgotten, so a long
/// session can't fill the memory with copies of the map.
const UNDO_LIMIT: usize = 50;

/// How far the capital movement keys jump.
const JUMP: i32 = 8;

/// What the editor's keys are doing: editing, choosing from the palette,
/// or typing an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Editing,
    Picking(Picker),
    Typing(Prompt),
}

/// The palette while it's open: what's typed to narrow it, and which
/// line of what's left is highlighted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Picker {
    pub filter: String,
    pub selected: usize,
}

/// What a typed answer is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asking {
    /// Text to find, matched as it's typed.
    Find,
    /// The deck's starting air: pressure in % and temperature in °C.
    Air,
}

/// A question at the bottom of the screen, and the answer so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub asking: Asking,
    pub text: String,
}

/// What the app should do after a key: stay in the editor, leave it for
/// the title menu, play a game on the map, or close the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Leave,
    PlayTest,
    Exit,
}

/// The editor's state.
#[derive(Debug)]
pub struct Editor {
    /// The map as it is now, edits and all.
    pub map: LoadedMap,
    /// The file's text as last loaded or saved. `write_map` keeps its
    /// legend characters, so a save changes only the rows that changed.
    original: String,
    /// The file it came from, which saving overwrites.
    pub path: PathBuf,
    pub cursor: Pos,
    /// What painting puts down, once something's picked.
    pub brush: Option<Brush>,
    /// Whether moving paints each tile the cursor lands on.
    pub pen: bool,
    /// Whether the map shows the cable under everything.
    pub wiring: bool,
    /// The map before each change, the newest last.
    undo: Vec<LoadedMap>,
    pub mode: Mode,
    /// What's being found, and every tile on the ship it finds.
    pub query: String,
    pub matches: Vec<Pos>,
    /// The line telling what just happened, or why it couldn't.
    pub message: String,
    /// Whether there are changes since the last save.
    pub unsaved: bool,
}

impl Editor {
    /// Opens the map file at `path`, made of `content`, with the cursor
    /// where the player starts.
    pub fn open(path: &Path, content: &Content) -> Result<Editor, String> {
        let (original, map) = file::open(path, content)?;
        Ok(Editor {
            cursor: map.player_start,
            message: format!("Editing {}. ? lists the keys.", file_name(path)),
            map,
            original,
            path: path.to_path_buf(),
            brush: None,
            pen: false,
            wiring: false,
            undo: Vec::new(),
            mode: Mode::Editing,
            query: String::new(),
            matches: Vec::new(),
            unsaved: false,
        })
    }

    /// Whether the editor is waiting for typing (a filter or an answer),
    /// so keys like `?` are text rather than commands.
    pub fn is_typing(&self) -> bool {
        self.mode != Mode::Editing
    }

    /// Reacts to a key press.
    pub fn handle_key(&mut self, key: KeyEvent) -> Outcome {
        if !keys::is_press(key) {
            return Outcome::Stay;
        }
        match self.mode {
            Mode::Editing => {
                if let Some(action) = keys::editor_action(key) {
                    return self.act(action);
                }
            }
            Mode::Picking(_) => self.on_picker_key(key),
            Mode::Typing(_) => self.on_prompt_key(key),
        }
        Outcome::Stay
    }

    /// Does what `action` asks, in groups so no one `match` grows long.
    fn act(&mut self, action: EditorAction) -> Outcome {
        use EditorAction as A;
        match action {
            A::Move(_) | A::Jump(_) | A::Deck(_) => self.travel(action),
            A::PlayTest => return Outcome::PlayTest,
            A::Leave | A::LeaveWithoutSaving | A::Exit => return self.leave(action),
            A::Pick | A::Find | A::Air => self.ask(action),
            A::Paint | A::Erase | A::Turn | A::PutIn | A::Start => self.edit(action),
            A::Pen | A::Wiring | A::NextMatch | A::PreviousMatch | A::Undo | A::Save => {
                self.tool(action);
            }
        }
        Outcome::Stay
    }

    /// Moves the cursor a step, a jump or a deck, staying on the map;
    /// with the pen down, a step paints where it lands.
    fn travel(&mut self, action: EditorAction) {
        let c = self.cursor;
        let to = match action {
            EditorAction::Move(dir) => c.step(dir),
            EditorAction::Jump(dir) => {
                let (dx, dy) = dir.delta();
                Pos::new(c.x + dx * JUMP, c.y + dy * JUMP, c.z)
            }
            EditorAction::Deck(way) => Pos::new(c.x, c.y, c.z + way.dz()),
            _ => return,
        };
        let tiles = &self.map.map;
        self.cursor = Pos::new(
            to.x.clamp(0, tiles.width() - 1),
            to.y.clamp(0, tiles.height() - 1),
            to.z.clamp(0, tiles.depth() - 1),
        );
        if self.cursor.z != c.z {
            self.message = format!("Deck {}: {}.", self.cursor.z, self.deck_name());
        }
        if self.pen && self.cursor != c && matches!(action, EditorAction::Move(_)) {
            self.paint();
        }
    }

    /// The name of the deck the cursor is on.
    pub fn deck_name(&self) -> &str {
        let z = usize::try_from(self.cursor.z).unwrap_or(0);
        self.map.deck_names.get(z).map_or("", String::as_str)
    }

    /// Opens the palette, or a question at the bottom of the screen.
    fn ask(&mut self, action: EditorAction) {
        self.mode = match action {
            EditorAction::Find => Mode::Typing(Prompt {
                asking: Asking::Find,
                text: self.query.clone(),
            }),
            EditorAction::Air => {
                let air = self.map.deck_air(self.cursor.z);
                Mode::Typing(Prompt {
                    asking: Asking::Air,
                    text: format!("{} {}", air.pressure_percent, air.celsius),
                })
            }
            _ => Mode::Picking(Picker::default()),
        };
    }

    /// Changes the map at the cursor.
    fn edit(&mut self, action: EditorAction) {
        let at = self.cursor;
        match action {
            EditorAction::Paint => self.paint(),
            EditorAction::Erase => self.erase(),
            EditorAction::Turn => self.turn(),
            EditorAction::PutIn => self.put_in(),
            _ => self.change("The player starts here now.", |m| m.move_start(at)),
        }
    }

    /// The keys that aren't edits: the pen, the wiring view, jumping
    /// between matches, undoing and saving.
    fn tool(&mut self, action: EditorAction) {
        match action {
            EditorAction::Pen => {
                self.pen = !self.pen;
                self.message = format!("Pen {}.", if self.pen { "down" } else { "up" });
                if self.pen {
                    self.paint();
                }
            }
            EditorAction::Wiring => {
                self.wiring = !self.wiring;
                let shown = if self.wiring { "shown" } else { "hidden" };
                self.message = format!("Cable {shown}.");
            }
            EditorAction::NextMatch => self.jump_to_match(true),
            EditorAction::PreviousMatch => self.jump_to_match(false),
            EditorAction::Undo => self.undo(),
            _ => self.save(),
        }
    }

    /// Makes one change to the map with `edit`. If it works, the map
    /// before it goes on the undo stack and `done` is the message; if
    /// not, the map is put back as it was and the message says why.
    fn change(&mut self, done: &str, edit: impl FnOnce(&mut LoadedMap) -> Result<(), EditError>) {
        let before = self.map.clone();
        match edit(&mut self.map) {
            Ok(()) => {
                self.undo.push(before);
                if self.undo.len() > UNDO_LIMIT {
                    self.undo.remove(0);
                }
                self.unsaved = true;
                self.matches = find::matches(&self.map, &self.query);
                self.message = done.to_string();
            }
            Err(error) => {
                self.map = before;
                self.message = format!("{}.", capitalised(&error.to_string()));
            }
        }
    }

    /// Paints the brush at the cursor.
    fn paint(&mut self) {
        let Some(brush) = self.brush else {
            self.message = "Pick something to paint first (p).".into();
            return;
        };
        let at = self.cursor;
        let done = format!("Painted {}.", palette::name(&self.map.content, brush));
        self.change(&done, |m| palette::paint(m, brush, at));
    }

    /// Takes away the top thing at the cursor: furniture (with what's in
    /// it), else the items on the floor, else the cable.
    fn erase(&mut self) {
        let at = self.cursor;
        let map = &self.map;
        let done = if map.furniture_at(at).is_some() {
            "Took the furniture away."
        } else if map.floor_items.iter().any(|f| f.at == at) {
            "Took the items away."
        } else if map.map.cable_at(at).is_some() {
            "Took the cable out."
        } else {
            self.message = "There's nothing here to take away.".into();
            return;
        };
        self.change(done, |m| {
            if m.remove_furniture(at).is_none() && m.take_items(at).is_empty() {
                m.set_cable(at, None)?;
            }
            Ok(())
        });
    }

    /// Turns the furniture under the cursor a quarter, keeping what's in
    /// it: it's taken away and stood again, turned, from the same corner,
    /// so the sim checks the turned piece fits.
    fn turn(&mut self) {
        let at = self.cursor;
        if self.map.furniture_at(at).is_none() {
            self.message = "There's no furniture here to turn.".into();
            return;
        }
        self.change("Turned it.", |m| {
            let piece = m.remove_furniture(at).ok_or(EditError::NoContainer(at))?;
            m.add_furniture(piece.kind, piece.at, !piece.turned)?;
            let n = m.furniture_at(piece.at).ok_or(EditError::NoContainer(at))?;
            m.furniture[n] = Piece {
                turned: !piece.turned,
                ..piece
            };
            Ok(())
        });
    }

    /// Puts one of the picked item in the furniture under the cursor.
    fn put_in(&mut self) {
        let Some(Brush::Item(kind)) = self.brush else {
            self.message = "Pick an item first (p), then i puts one in.".into();
            return;
        };
        let at = self.cursor;
        let item = palette::new_item(&self.map.content, kind);
        let name = palette::name(&self.map.content, Brush::Item(kind));
        self.change(&format!("Put a {name} in."), |m| {
            m.put_in_furniture(at, item)
        });
    }

    /// Goes back to the map before the last change.
    fn undo(&mut self) {
        let Some(before) = self.undo.pop() else {
            self.message = "There's nothing to undo.".into();
            return;
        };
        self.map = before;
        self.unsaved = true;
        self.matches = find::matches(&self.map, &self.query);
        self.message = "Undone.".into();
    }

    /// Moves the cursor to the next match after it in reading order (or
    /// the one before), round to the first (or last) again.
    fn jump_to_match(&mut self, forward: bool) {
        let here = find::reading(self.cursor);
        let after = |p: &&Pos| find::reading(**p) > here;
        let before = |p: &&Pos| find::reading(**p) < here;
        let found = match forward {
            true => self.matches.iter().find(after).or(self.matches.first()),
            false => self
                .matches
                .iter()
                .rev()
                .find(before)
                .or(self.matches.last()),
        };
        let Some(&to) = found else {
            self.message = "Nothing to jump to: / finds things.".into();
            return;
        };
        let number = self.matches.iter().position(|&p| p == to).unwrap_or(0) + 1;
        self.cursor = to;
        self.message = format!("Match {number} of {}.", self.matches.len());
    }

    /// Saves the map over its file, if it checks out.
    fn save(&mut self) {
        match file::save(&self.map, &self.original, &self.path) {
            Ok(text) => {
                self.original = text;
                self.unsaved = false;
                self.message = format!("Saved {}.", file_name(&self.path));
            }
            Err(why) => self.message = why,
        }
    }

    /// Leaves, unless that would lose changes: then says how to keep or
    /// lose them.
    fn leave(&mut self, action: EditorAction) -> Outcome {
        match (action, self.unsaved) {
            (EditorAction::LeaveWithoutSaving, _) | (EditorAction::Leave, false) => Outcome::Leave,
            (EditorAction::Exit, false) => Outcome::Exit,
            _ => {
                self.message = "There are unsaved changes: S saves, Q leaves without them.".into();
                Outcome::Stay
            }
        }
    }

    /// A key while the palette is open: type to narrow it, up and down
    /// to choose, Enter to take the highlighted brush, Esc to close.
    fn on_picker_key(&mut self, key: KeyEvent) {
        let Mode::Picking(picker) = &mut self.mode else {
            return;
        };
        let shown = palette::filtered(&self.map.content, &picker.filter);
        match key.code {
            KeyCode::Esc => self.mode = Mode::Editing,
            KeyCode::Up => picker.selected = picker.selected.saturating_sub(1),
            KeyCode::Down => picker.selected = (picker.selected + 1).min(shown.len().max(1) - 1),
            KeyCode::Enter => {
                if let Some(&brush) = shown.get(picker.selected) {
                    self.brush = Some(brush);
                    let name = palette::name(&self.map.content, brush);
                    self.message = format!("Painting {name}: Space puts it down.");
                }
                self.mode = Mode::Editing;
            }
            _ => {
                if type_into(&mut picker.filter, key) {
                    picker.selected = 0;
                }
            }
        }
    }

    /// A key while a question is open: type the answer, Enter to give it,
    /// Esc to give up (which also stops finding).
    fn on_prompt_key(&mut self, key: KeyEvent) {
        let Mode::Typing(prompt) = &mut self.mode else {
            return;
        };
        let finding = prompt.asking == Asking::Find;
        match key.code {
            KeyCode::Esc => {
                if finding {
                    self.find("");
                }
                self.mode = Mode::Editing;
            }
            KeyCode::Enter => {
                let prompt = prompt.clone();
                self.mode = Mode::Editing;
                self.answer(&prompt);
            }
            _ => {
                if type_into(&mut prompt.text, key) && finding {
                    let text = prompt.text.clone();
                    self.find(&text);
                }
            }
        }
    }

    /// Finds `query` across the whole ship, and says how much it found.
    fn find(&mut self, query: &str) {
        self.query = query.to_string();
        self.matches = find::matches(&self.map, query);
        let here = self.matches.iter().filter(|p| p.z == self.cursor.z).count();
        self.message = match query.is_empty() {
            true => "Not finding anything.".into(),
            false => format!(
                "{} tiles match \"{query}\", {here} on this deck. n and N jump to them.",
                self.matches.len()
            ),
        };
    }

    /// Acts on a question's answer.
    fn answer(&mut self, prompt: &Prompt) {
        if prompt.asking == Asking::Find {
            self.find(&prompt.text);
            return;
        }
        let Some(air) = parse_air(&prompt.text) else {
            self.message = "Type the pressure in % and the temperature in °C, like 100 20.".into();
            return;
        };
        let z = self.cursor.z;
        let done = format!(
            "This deck starts at {}% pressure and {} °C.",
            air.pressure_percent, air.celsius
        );
        self.change(&done, |m| m.set_deck_air(z, air));
    }
}

/// The last part of `path`, like `aft_ring.json`: short enough for the
/// message line, where a whole path would be cut off.
fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// Types `key` into `text`: a character is added, Backspace takes the
/// last one off. Returns whether the text changed.
fn type_into(text: &mut String, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Char(c) => text.push(c),
        KeyCode::Backspace => return text.pop().is_some(),
        _ => return false,
    }
    true
}

/// A deck's air typed as "pressure celsius", like "100 20".
fn parse_air(text: &str) -> Option<DeckAir> {
    let mut words = text.split_whitespace();
    let pressure_percent = words.next()?.parse().ok()?;
    let celsius = words.next()?.parse().ok()?;
    match words.next() {
        Some(_) => None,
        None => Some(DeckAir {
            pressure_percent,
            celsius,
        }),
    }
}

#[cfg(test)]
pub(crate) mod tests;
