//! Tests for the level editor: keys to state, painting and its errors,
//! find, undo, saving (always into temporary folders, never `data/`),
//! drawing at 80 × 24, and how the app opens, leaves and play-tests it.

use std::fs;
use std::path::{Path, PathBuf};

use nighthawk_sim::{Dir, LoadedMap, Pos, Vertical};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};
use ratatui::style::Color;
use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::app::{App, Screen};
use crate::help::{HelpContext, HelpTab, key_lines};
use crate::keys::{EDITOR_KEYS, editor_action};
use crate::saves::SaveSlot;

/// A floor tile with nothing on it, beside nothing that's in the way,
/// that isn't where the player starts: somewhere anything can be put.
pub(crate) fn free_floor(map: &LoadedMap) -> Pos {
    let clear = |p: Pos| {
        map.map.get(p).is_some_and(|t| t.is_walkable())
            && map.furniture_at(p).is_none()
            && !map.floor_items.iter().any(|f| f.at == p)
            && p != map.player_start
    };
    let around =
        |p: Pos| (-1..=1).all(|dy| (-1..=1).all(|dx| clear(Pos::new(p.x + dx, p.y + dy, p.z))));
    map.map
        .positions()
        .find(|&p| around(p))
        .expect("a ship has open floor")
}

/// The shipped starting ship's file.
fn start_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/maps/aft_ring.json")
}

/// The big ship's file.
fn big_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/maps/nighthawk.json")
}

/// An editor on a copy of `file` in a fresh temporary folder, so saving
/// never touches `data/`. Keep the folder alive while the editor's used.
fn editor_on(file: &Path) -> (Editor, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("ship.json");
    fs::copy(file, &copy).unwrap();
    let content = crate::content::load_start_map(None).unwrap().content;
    (Editor::open(&copy, &content).unwrap(), dir)
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn ctrl_c() -> KeyEvent {
    KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)
}

fn press(editor: &mut Editor, code: KeyCode) -> Outcome {
    editor.handle_key(key(code))
}

/// Types `keys` one character at a time.
fn type_keys(editor: &mut Editor, keys: &str) {
    for c in keys.chars() {
        press(editor, KeyCode::Char(c));
    }
}

/// Picks the brush whose palette line is exactly `line`'s kind and id:
/// `p`, the id typed as the filter, then Down until it's highlighted.
fn pick(editor: &mut Editor, brush: Brush) {
    let content = editor.map.content.clone();
    press(editor, KeyCode::Char('p'));
    let filter = palette::name(&content, brush);
    type_keys(editor, &filter);
    let shown = palette::filtered(&content, &filter);
    let at = shown.iter().position(|&b| b == brush).unwrap();
    for _ in 0..at {
        press(editor, KeyCode::Down);
    }
    press(editor, KeyCode::Enter);
    assert_eq!(editor.brush, Some(brush), "{}", editor.message);
}

/// The number of `id` in a content list, as a `u16`.
fn number(index: Option<u16>) -> u16 {
    index.expect("the shipped content has it")
}

fn structure(editor: &Editor, id: &str) -> Brush {
    Brush::Structure(number(editor.map.content.structure_index(id)))
}

fn furniture(editor: &Editor, id: &str) -> Brush {
    Brush::Furniture(number(editor.map.content.furniture_index(id)))
}

fn item(editor: &Editor, id: &str) -> Brush {
    Brush::Item(number(editor.map.content.item_type_index(id)))
}

/// The editor with its cursor on a free floor tile.
fn at_free_floor(file: &Path) -> (Editor, tempfile::TempDir) {
    let (mut editor, dir) = editor_on(file);
    editor.cursor = free_floor(&editor.map);
    (editor, dir)
}

// --- Keys ----------------------------------------------------------------

#[test]
fn editor_keys_are_letters_first_then_jumps_then_moves() {
    let action = |code| editor_action(key(code));
    assert_eq!(action(KeyCode::Char('u')), Some(EditorAction::Undo));
    assert_eq!(action(KeyCode::Char('n')), Some(EditorAction::NextMatch));
    assert_eq!(action(KeyCode::Char(' ')), Some(EditorAction::Paint));
    assert_eq!(action(KeyCode::Enter), Some(EditorAction::Paint));
    assert_eq!(
        action(KeyCode::Char('J')),
        Some(EditorAction::Jump(Dir::South))
    );
    assert_eq!(action(KeyCode::Left), Some(EditorAction::Move(Dir::West)));
    assert_eq!(
        action(KeyCode::Char('>')),
        Some(EditorAction::Deck(Vertical::Up))
    );
    assert_eq!(action(KeyCode::Char('Z')), None);
    assert_eq!(editor_action(ctrl_c()), Some(EditorAction::Exit));
    let release = KeyEvent {
        kind: KeyEventKind::Release,
        state: KeyEventState::NONE,
        ..key(KeyCode::Char('u'))
    };
    assert_eq!(editor_action(release), None);
}

#[test]
fn the_help_lists_every_editor_key() {
    let lines = key_lines(
        None,
        &crate::skin::Skin::shipped().keys,
        HelpContext::Editing,
    );
    for &(c, _, what) in EDITOR_KEYS {
        let shown = if c == ' ' {
            "Space".into()
        } else {
            c.to_string()
        };
        assert!(lines.contains(&(shown, what.to_string())), "{c:?}");
    }
    assert!(lines.iter().any(|(k, _)| k == "HJKL"));
    assert!(lines.iter().any(|(k, _)| k == "?"));
    // Every list screen still lists its own keys.
    let building = key_lines(
        None,
        &crate::skin::Skin::shipped().keys,
        HelpContext::Building,
    );
    assert!(building.contains(&("Esc B q".into(), "close".into())));
}

#[test]
fn keys_the_editor_doesnt_use_do_nothing() {
    let (mut editor, _dir) = editor_on(&start_file());
    let before = (editor.cursor, editor.message.clone());
    assert_eq!(press(&mut editor, KeyCode::Char('Z')), Outcome::Stay);
    assert_eq!((editor.cursor, editor.message.clone()), before);
}

#[test]
fn key_releases_do_nothing() {
    let (mut editor, _dir) = editor_on(&start_file());
    let before = editor.cursor;
    let release = KeyEvent {
        kind: KeyEventKind::Release,
        state: KeyEventState::NONE,
        ..key(KeyCode::Right)
    };
    assert_eq!(editor.handle_key(release), Outcome::Stay);
    assert_eq!(editor.cursor, before);
}

// --- Moving --------------------------------------------------------------

#[test]
fn the_editor_opens_with_the_cursor_on_the_players_start() {
    let (editor, _dir) = editor_on(&start_file());
    assert_eq!(editor.cursor, editor.map.player_start);
    assert!(!editor.unsaved && !editor.is_typing());
    assert!(editor.message.contains("ship.json"));
}

#[test]
fn the_cursor_moves_and_jumps_but_never_leaves_the_map() {
    let (mut editor, _dir) = editor_on(&big_file());
    editor.cursor = Pos::new(0, 0, 0);
    press(&mut editor, KeyCode::Char('h'));
    press(&mut editor, KeyCode::Char('k'));
    assert_eq!(editor.cursor, Pos::new(0, 0, 0));
    press(&mut editor, KeyCode::Char('L'));
    press(&mut editor, KeyCode::Char('J'));
    assert_eq!(editor.cursor, Pos::new(JUMP, JUMP, 0));
    for _ in 0..20 {
        press(&mut editor, KeyCode::Char('L'));
        press(&mut editor, KeyCode::Char('J'));
    }
    assert_eq!(editor.cursor, Pos::new(63, 31, 0));
    press(&mut editor, KeyCode::Char('l'));
    assert_eq!(editor.cursor, Pos::new(63, 31, 0));
}

#[test]
fn the_deck_keys_go_up_and_down_and_stop_at_the_ends() {
    let (mut editor, _dir) = editor_on(&start_file());
    let z = editor.cursor.z;
    press(&mut editor, KeyCode::Char('>'));
    assert_eq!(editor.cursor.z, z + 1);
    assert!(editor.message.contains(&editor.map.deck_names[1]));
    press(&mut editor, KeyCode::Char('>'));
    assert_eq!(editor.cursor.z, 1, "aft_ring has two decks");
    press(&mut editor, KeyCode::Char('<'));
    press(&mut editor, KeyCode::Char('<'));
    assert_eq!(editor.cursor.z, 0);
}

// --- The palette ---------------------------------------------------------

#[test]
fn the_palette_narrows_as_you_type_and_enter_takes_the_highlight() {
    let (mut editor, _dir) = editor_on(&start_file());
    press(&mut editor, KeyCode::Char('p'));
    assert!(editor.is_typing());
    type_keys(&mut editor, "lockerx");
    press(&mut editor, KeyCode::Backspace);
    let Mode::Picking(picker) = &editor.mode else {
        panic!("the palette is open");
    };
    assert_eq!(picker.filter, "locker");
    press(&mut editor, KeyCode::Up);
    press(&mut editor, KeyCode::Enter);
    let locker = furniture(&editor, "locker");
    assert_eq!(editor.brush, Some(locker));
    assert!(editor.message.contains("locker"), "{}", editor.message);
    assert!(!editor.is_typing());
}

#[test]
fn down_stops_at_the_last_line_and_esc_closes_without_choosing() {
    let (mut editor, _dir) = editor_on(&start_file());
    press(&mut editor, KeyCode::Char('p'));
    type_keys(&mut editor, "no such thing");
    press(&mut editor, KeyCode::Down);
    press(&mut editor, KeyCode::Tab);
    press(&mut editor, KeyCode::Enter);
    assert_eq!(editor.brush, None, "nothing matched, so nothing is picked");
    press(&mut editor, KeyCode::Char('p'));
    for _ in 0..1000 {
        press(&mut editor, KeyCode::Down);
    }
    let Mode::Picking(picker) = &editor.mode else {
        panic!("the palette is open");
    };
    assert_eq!(picker.selected, palette::all(&editor.map.content).len() - 1);
    press(&mut editor, KeyCode::Esc);
    assert_eq!((editor.brush, editor.is_typing()), (None, false));
}

// --- Painting, erasing and undoing ---------------------------------------

#[test]
fn painting_without_a_brush_asks_for_one() {
    let (mut editor, _dir) = editor_on(&start_file());
    press(&mut editor, KeyCode::Char(' '));
    assert!(editor.message.contains("Pick something"));
    assert!(!editor.unsaved);
}

#[test]
fn painting_changes_the_tile_and_undo_puts_it_back() {
    let (mut editor, _dir) = at_free_floor(&start_file());
    let before = editor.map.clone();
    let bulkhead = structure(&editor, "bulkhead");
    pick(&mut editor, bulkhead);
    press(&mut editor, KeyCode::Char(' '));
    let Brush::Structure(n) = bulkhead else {
        unreachable!()
    };
    assert_eq!(editor.map.map.structure_index(editor.cursor), Some(n));
    assert_eq!(editor.message, "Painted bulkhead.");
    assert!(editor.unsaved);
    press(&mut editor, KeyCode::Char('u'));
    assert_eq!(editor.map, before);
    assert_eq!(editor.message, "Undone.");
    press(&mut editor, KeyCode::Char('u'));
    assert_eq!(editor.message, "There's nothing to undo.");
}

#[test]
fn a_refused_edit_says_why_and_changes_nothing() {
    let (mut editor, _dir) = editor_on(&start_file());
    let before = editor.map.clone();
    let bulkhead = structure(&editor, "bulkhead");
    pick(&mut editor, bulkhead);
    // The cursor starts on the player's start: no wall can go there.
    press(&mut editor, KeyCode::Enter);
    assert!(editor.message.contains("in the way"), "{}", editor.message);
    assert_eq!(editor.map, before);
    press(&mut editor, KeyCode::Char('u'));
    assert_eq!(editor.message, "There's nothing to undo.");
}

#[test]
fn the_undo_stack_keeps_only_the_newest_changes() {
    let (mut editor, _dir) = at_free_floor(&start_file());
    let plating = structure(&editor, "deck_plating");
    pick(&mut editor, plating);
    for _ in 0..UNDO_LIMIT + 3 {
        press(&mut editor, KeyCode::Char(' '));
    }
    for _ in 0..UNDO_LIMIT {
        press(&mut editor, KeyCode::Char('u'));
        assert_eq!(editor.message, "Undone.");
    }
    press(&mut editor, KeyCode::Char('u'));
    assert_eq!(editor.message, "There's nothing to undo.");
}

#[test]
fn with_the_pen_down_every_step_paints() {
    let (mut editor, _dir) = at_free_floor(&start_file());
    let scrap = item(&editor, "scrap");
    pick(&mut editor, scrap);
    let start = editor.cursor;
    press(&mut editor, KeyCode::Char('d'));
    assert!(editor.pen);
    press(&mut editor, KeyCode::Char('l'));
    let on = |editor: &Editor, p: Pos| editor.map.floor_items.iter().filter(|f| f.at == p).count();
    assert_eq!(
        (on(&editor, start), on(&editor, start.step(Dir::East))),
        (1, 1)
    );
    press(&mut editor, KeyCode::Char('d'));
    assert_eq!(editor.message, "Pen up.");
    press(&mut editor, KeyCode::Char('l'));
    assert_eq!(on(&editor, editor.cursor), 0);
}

#[test]
fn erase_takes_furniture_then_items_then_cable() {
    let (mut editor, _dir) = at_free_floor(&start_file());
    let at = editor.cursor;
    editor.map.set_cable(at, Some(0)).unwrap();
    let scrap = number(editor.map.content.item_type_index("scrap"));
    editor
        .map
        .put_item(at, palette::new_item(&editor.map.content, scrap))
        .unwrap();
    let locker = number(editor.map.content.furniture_index("locker"));
    editor.map.add_furniture(locker, at, false).unwrap();
    let said = [
        "Took the furniture away.",
        "Took the items away.",
        "Took the cable out.",
        "There's nothing here to take away.",
    ];
    for says in said {
        press(&mut editor, KeyCode::Char('x'));
        assert_eq!(editor.message, says);
    }
    assert_eq!(editor.map.map.cable_at(at), None);
    assert!(editor.map.furniture_at(at).is_none());
}

#[test]
fn turning_furniture_keeps_what_it_holds_and_checks_it_fits() {
    let (mut editor, _dir) = at_free_floor(&start_file());
    let at = editor.cursor;
    press(&mut editor, KeyCode::Char('t'));
    assert_eq!(editor.message, "There's no furniture here to turn.");
    let bunk = number(editor.map.content.furniture_index("bunk"));
    editor.map.add_furniture(bunk, at, false).unwrap();
    let scrap = number(editor.map.content.item_type_index("scrap"));
    let n = editor.map.furniture_at(at).unwrap();
    let one = palette::new_item(&editor.map.content, scrap);
    editor.map.furniture[n].contents.push(one);
    press(&mut editor, KeyCode::Char('t'));
    assert_eq!(editor.message, "Turned it.");
    let piece = &editor.map.furniture[editor.map.furniture_at(at).unwrap()];
    assert!(piece.turned);
    assert_eq!(piece.contents.len(), 1);
    // Turned, the bunk runs down from its corner, not across.
    assert!(editor.map.furniture_at(at.step(Dir::South)).is_some());
    assert!(editor.map.furniture_at(at.step(Dir::East)).is_none());
    // Turned back, it runs across again, unless a wall is in the way.
    let bulkhead = number(editor.map.content.structure_index("bulkhead"));
    editor
        .map
        .set_structure(at.step(Dir::East), bulkhead)
        .unwrap();
    press(&mut editor, KeyCode::Char('t'));
    assert!(editor.message.contains("isn't floor"), "{}", editor.message);
    assert!(editor.map.furniture[editor.map.furniture_at(at).unwrap()].turned);
}

#[test]
fn i_puts_the_picked_item_in_the_furniture_here() {
    let (mut editor, _dir) = at_free_floor(&start_file());
    let at = editor.cursor;
    press(&mut editor, KeyCode::Char('i'));
    assert!(editor.message.contains("Pick an item"));
    let cutter = item(&editor, "basic_laser_cutter");
    pick(&mut editor, cutter);
    press(&mut editor, KeyCode::Char('i'));
    assert!(
        editor.message.contains("can hold things"),
        "{}",
        editor.message
    );
    let locker = number(editor.map.content.furniture_index("locker"));
    editor.map.add_furniture(locker, at, false).unwrap();
    press(&mut editor, KeyCode::Char('i'));
    assert_eq!(editor.message, "Put a basic laser cutter in.");
    let piece = &editor.map.furniture[editor.map.furniture_at(at).unwrap()];
    assert_eq!(piece.contents.len(), 1);
}

#[test]
fn at_moves_the_players_start_onto_floor_only() {
    let (mut editor, _dir) = at_free_floor(&start_file());
    let at = editor.cursor;
    press(&mut editor, KeyCode::Char('@'));
    assert_eq!(editor.map.player_start, at);
    assert_eq!(editor.message, "The player starts here now.");
    let bulkhead = number(editor.map.content.structure_index("bulkhead"));
    editor.cursor = at.step(Dir::East);
    editor.map.set_structure(editor.cursor, bulkhead).unwrap();
    press(&mut editor, KeyCode::Char('@'));
    assert_eq!(editor.map.player_start, at);
    assert!(editor.message.contains("isn't floor"));
}

#[test]
fn w_shows_and_hides_the_cable() {
    let (mut editor, _dir) = editor_on(&start_file());
    press(&mut editor, KeyCode::Char('w'));
    assert!(editor.wiring);
    assert_eq!(editor.message, "Cable shown.");
    press(&mut editor, KeyCode::Char('w'));
    assert_eq!(editor.message, "Cable hidden.");
}

// --- The deck's air --------------------------------------------------------

#[test]
fn a_asks_for_the_decks_air_and_sets_it() {
    let (mut editor, _dir) = editor_on(&start_file());
    press(&mut editor, KeyCode::Char('a'));
    let Mode::Typing(prompt) = &editor.mode else {
        panic!("a question is open");
    };
    let air = editor.map.deck_air(0);
    assert_eq!(
        prompt.text,
        format!("{} {}", air.pressure_percent, air.celsius)
    );
    for _ in 0..prompt.text.len() {
        press(&mut editor, KeyCode::Backspace);
    }
    type_keys(&mut editor, "80 15");
    press(&mut editor, KeyCode::Enter);
    let want = DeckAir {
        pressure_percent: 80,
        celsius: 15,
    };
    assert_eq!(editor.map.deck_air(0), want);
    assert!(editor.message.contains("80%"), "{}", editor.message);
}

#[test]
fn air_that_isnt_two_numbers_or_is_out_of_range_is_refused() {
    let (mut editor, _dir) = editor_on(&start_file());
    let before = editor.map.deck_air(0);
    for (typed, says) in [(" x", "Type the pressure"), ("9999 20", "pressure is 0")] {
        press(&mut editor, KeyCode::Char('a'));
        // Clear what's there first: it starts as the deck's air now.
        for _ in 0..10 {
            press(&mut editor, KeyCode::Backspace);
        }
        type_keys(&mut editor, typed);
        press(&mut editor, KeyCode::Enter);
        assert!(editor.message.contains(says), "{typed}: {}", editor.message);
    }
    press(&mut editor, KeyCode::Char('a'));
    press(&mut editor, KeyCode::Esc);
    assert_eq!(editor.map.deck_air(0), before);
}

#[test]
fn air_is_typed_as_two_whole_numbers() {
    let air = |p, c| {
        Some(DeckAir {
            pressure_percent: p,
            celsius: c,
        })
    };
    assert_eq!(parse_air("100 20"), air(100, 20));
    assert_eq!(parse_air("  0   -40 "), air(0, -40));
    for bad in ["", "100", "100 20 3", "a 20", "100 b", "-1 20"] {
        assert_eq!(parse_air(bad), None, "{bad:?}");
    }
}

// --- Finding -------------------------------------------------------------

#[test]
fn finding_laser_cutters_lights_up_their_lockers_and_n_jumps_between_them() {
    let (mut editor, _dir) = editor_on(&big_file());
    press(&mut editor, KeyCode::Char('/'));
    type_keys(&mut editor, "laser_cutter");
    // Found as it's typed, before Enter.
    assert!(!editor.matches.is_empty());
    press(&mut editor, KeyCode::Enter);
    assert!(editor.message.contains("tiles match \"laser_cutter\""));
    let first = editor.matches[0];
    editor.cursor = Pos::new(0, 0, 0);
    press(&mut editor, KeyCode::Char('n'));
    assert_eq!(editor.cursor, first);
    assert!(editor.message.starts_with("Match 1 of"));
    press(&mut editor, KeyCode::Char('N'));
    assert_eq!(
        editor.cursor,
        *editor.matches.last().unwrap(),
        "wraps round"
    );
    press(&mut editor, KeyCode::Char('n'));
    assert_eq!(editor.cursor, first, "and back again");
}

#[test]
fn esc_stops_finding_and_n_then_has_nowhere_to_go() {
    let (mut editor, _dir) = editor_on(&start_file());
    press(&mut editor, KeyCode::Char('n'));
    assert!(editor.message.contains("Nothing to jump to"));
    press(&mut editor, KeyCode::Char('/'));
    type_keys(&mut editor, "locker");
    assert!(!editor.matches.is_empty());
    press(&mut editor, KeyCode::Esc);
    assert!(editor.matches.is_empty() && editor.query.is_empty());
    assert_eq!(editor.message, "Not finding anything.");
}

#[test]
fn what_is_found_follows_the_edits() {
    let (mut editor, _dir) = at_free_floor(&start_file());
    press(&mut editor, KeyCode::Char('/'));
    type_keys(&mut editor, "locker");
    press(&mut editor, KeyCode::Enter);
    let before = editor.matches.len();
    let locker = furniture(&editor, "locker");
    pick(&mut editor, locker);
    press(&mut editor, KeyCode::Char(' '));
    assert_eq!(editor.matches.len(), before + 1);
    press(&mut editor, KeyCode::Char('u'));
    assert_eq!(editor.matches.len(), before);
}

// --- Saving and leaving --------------------------------------------------

#[test]
fn saving_writes_a_file_that_loads_as_the_edited_map() {
    let (mut editor, _dir) = at_free_floor(&start_file());
    let locker = furniture(&editor, "locker");
    pick(&mut editor, locker);
    press(&mut editor, KeyCode::Char(' '));
    press(&mut editor, KeyCode::Char('S'));
    assert!(editor.message.starts_with("Saved"), "{}", editor.message);
    assert!(!editor.unsaved);
    let again = Editor::open(&editor.path, &editor.map.content).unwrap();
    assert_eq!(again.map, editor.map);
}

#[test]
fn a_map_rows_alone_cant_draw_is_saved_in_layers() {
    let (mut editor, _dir) = at_free_floor(&start_file());
    // A two-tile bunk with scrap on only one of its tiles can't be drawn
    // one character per tile, so the file switches to layers.
    let bunk = furniture(&editor, "bunk");
    pick(&mut editor, bunk);
    press(&mut editor, KeyCode::Char(' '));
    let scrap = item(&editor, "scrap");
    pick(&mut editor, scrap);
    press(&mut editor, KeyCode::Char(' '));
    press(&mut editor, KeyCode::Char('S'));
    assert!(editor.message.starts_with("Saved"), "{}", editor.message);
    let text = fs::read_to_string(&editor.path).unwrap();
    assert!(text.contains("\"furniture_legend\""), "{text}");
    let again = Editor::open(&editor.path, &editor.map.content).unwrap();
    assert_eq!(again.map, editor.map);
}

#[test]
fn a_file_that_cant_be_written_is_reported() {
    let (mut editor, dir) = editor_on(&start_file());
    editor.path = dir.path().join("no/such/folder/ship.json");
    press(&mut editor, KeyCode::Char('S'));
    assert!(
        editor.message.starts_with("Could not save"),
        "{}",
        editor.message
    );
}

#[test]
fn leaving_with_unsaved_changes_asks_first() {
    let (mut editor, _dir) = at_free_floor(&start_file());
    assert_eq!(press(&mut editor, KeyCode::Char('q')), Outcome::Leave);
    assert_eq!(editor.handle_key(ctrl_c()), Outcome::Exit);
    assert_eq!(press(&mut editor, KeyCode::Char('T')), Outcome::PlayTest);
    press(&mut editor, KeyCode::Char('@'));
    assert_eq!(press(&mut editor, KeyCode::Char('q')), Outcome::Stay);
    assert!(editor.message.contains("unsaved changes"));
    assert_eq!(editor.handle_key(ctrl_c()), Outcome::Stay);
    assert_eq!(press(&mut editor, KeyCode::Char('Q')), Outcome::Leave);
    press(&mut editor, KeyCode::Char('S'));
    assert_eq!(press(&mut editor, KeyCode::Char('q')), Outcome::Leave);
}

// --- Drawing -------------------------------------------------------------

/// The screen as text, and the buffer for colours.
fn draw(render: impl FnOnce(&mut ratatui::Frame)) -> (String, ratatui::buffer::Buffer) {
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(render).unwrap();
    let buf = terminal.backend().buffer().clone();
    let text = (0..24)
        .map(|y| (0..80).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
        .collect();
    (text, buf)
}

fn screen(editor: &Editor) -> (String, ratatui::buffer::Buffer) {
    draw(|frame| render(editor, crate::skin::Skin::shipped(), None, frame))
}

#[test]
fn the_view_shows_a_whole_small_deck_centred_or_follows_the_cursor_on_a_big_one() {
    assert_eq!(draw::origin(5, 38, 50), -6, "a small deck is centred");
    assert_eq!(draw::origin(0, 64, 50), 0);
    assert_eq!(draw::origin(32, 64, 50), 7, "the cursor in the middle");
    assert_eq!(draw::origin(63, 64, 50), 14, "never past the far edge");
}

#[test]
fn the_screen_shows_the_deck_the_tile_and_the_keys_at_80_by_24() {
    let (editor, _dir) = editor_on(&start_file());
    let (text, _) = screen(&editor);
    let deck = &editor.map.deck_names[0];
    assert!(text.contains(&format!("Edit · deck 0: {deck}")), "{text}");
    assert!(text.contains('@'));
    assert!(text.contains("The player starts here."), "{text}");
    assert!(text.contains("Brush: nothing (p)"));
    assert!(text.contains("p pick  Space paint"), "{text}");
    let c = editor.cursor;
    assert!(text.contains(&format!("At {}, {}", c.x, c.y)));
}

#[test]
fn the_cursor_stays_on_screen_in_the_big_ships_far_corner() {
    let (mut editor, _dir) = editor_on(&big_file());
    editor.cursor = Pos::new(63, 31, 4);
    let (text, buf) = screen(&editor);
    assert!(text.contains("At 63, 31"), "{text}");
    let reversed = (0..80)
        .flat_map(|x| (0..24).map(move |y| (x, y)))
        .any(|(x, y)| {
            let modifier = buf[(x, y)].modifier;
            modifier.contains(ratatui::style::Modifier::REVERSED)
        });
    assert!(reversed, "the cursor is drawn");
}

#[test]
fn matches_are_highlighted_and_counted_in_the_panel() {
    let (mut editor, _dir) = editor_on(&start_file());
    press(&mut editor, KeyCode::Char('/'));
    type_keys(&mut editor, "locker");
    let (text, _) = screen(&editor);
    assert!(
        text.contains("Find (part of an id or name): locker_"),
        "{text}"
    );
    press(&mut editor, KeyCode::Enter);
    press(&mut editor, KeyCode::Char('w'));
    press(&mut editor, KeyCode::Char('d'));
    let (text, buf) = screen(&editor);
    let n = editor.matches.len();
    assert!(text.contains(&format!("{n} found \"locker\"")), "{text}");
    assert!(text.contains("pen down") && text.contains("cable shown"));
    let magenta = (0..80).flat_map(|x| (0..24).map(move |y| (x, y)));
    let lit = magenta
        .filter(|&(x, y)| buf[(x, y)].bg == Color::Magenta)
        .count();
    let on_deck = editor.matches.iter().filter(|p| p.z == 0).count();
    assert_eq!(lit, on_deck);
}

#[test]
fn the_palette_takes_the_maps_place_with_the_highlight_reversed() {
    let (mut editor, _dir) = editor_on(&start_file());
    press(&mut editor, KeyCode::Char('p'));
    type_keys(&mut editor, "lock");
    let (text, _) = screen(&editor);
    assert!(text.contains("Pick what to paint"), "{text}");
    assert!(text.contains("Find: lock_"));
    assert!(text.contains("furniture { locker"), "{text}");
    assert!(text.contains("Enter take it"));
    type_keys(&mut editor, "zzz");
    let (text, _) = screen(&editor);
    assert!(text.contains("Nothing matches."));
}

#[test]
fn the_panel_shows_the_brush_and_unsaved_changes_and_the_bar_asks_for_air() {
    let (mut editor, _dir) = at_free_floor(&start_file());
    let locker = furniture(&editor, "locker");
    pick(&mut editor, locker);
    press(&mut editor, KeyCode::Char(' '));
    let (text, _) = screen(&editor);
    assert!(text.contains("Brush: furniture { locker"), "{text}");
    assert!(text.contains("unsaved"));
    press(&mut editor, KeyCode::Char('a'));
    let (text, _) = screen(&editor);
    assert!(
        text.contains("This deck's air: pressure % and °C"),
        "{text}"
    );
    assert!(text.contains("Enter done   Esc cancel"));
}

#[test]
fn the_panel_describes_furniture_its_contents_cable_and_floor_items() {
    let (mut editor, _dir) = at_free_floor(&start_file());
    let at = editor.cursor;
    let c = editor.map.content.clone();
    editor.map.set_cable(at, Some(0)).unwrap();
    let locker = number(c.furniture_index("locker"));
    editor.map.add_furniture(locker, at, false).unwrap();
    let scrap = number(c.item_type_index("scrap"));
    for _ in 0..2 {
        editor
            .map
            .put_in_furniture(at, palette::new_item(&c, scrap))
            .unwrap();
    }
    let cutter = number(c.item_type_index("basic_laser_cutter"));
    editor
        .map
        .put_in_furniture(at, palette::new_item(&c, cutter))
        .unwrap();
    let lines = draw::tile_lines(&editor.map, at);
    let cable = &c.cables()[0].name;
    assert!(lines.contains(&format!("Cable: {cable}")), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("Locker, ")), "{lines:?}");
    assert!(lines.contains(&"  2 × scrap".to_string()), "{lines:?}");
    assert!(lines.contains(&"  basic laser cutter".to_string()));
    let beside = at.step(Dir::East);
    editor
        .map
        .put_item(beside, palette::new_item(&c, scrap))
        .unwrap();
    let lines = draw::tile_lines(&editor.map, beside);
    assert!(
        lines.contains(&"On the floor: scrap".to_string()),
        "{lines:?}"
    );
    let turned = draw::tile_lines(&editor.map, Pos::new(-1, 0, 0));
    assert_eq!(turned, vec!["Off the map.".to_string()]);
}

// --- In the app ----------------------------------------------------------

/// An app on the title menu, with a save slot and a copy of the starting
/// ship to edit, both in a temporary folder.
fn app_with_ship() -> (App, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("ship.json");
    fs::copy(start_file(), &copy).unwrap();
    let map = crate::content::load_start_map(None).unwrap();
    let mut app = App::new(
        map,
        crate::skin::Skin::shipped().clone(),
        Some(SaveSlot::in_dir(dir.path())),
        None,
        || 7,
    );
    app.ship_file = Some(copy);
    (app, dir)
}

fn app_press(app: &mut App, code: KeyCode) {
    app.handle_key(key(code));
}

fn app_editor(app: &App) -> &Editor {
    match &app.screen {
        Screen::Editing(editor) => editor,
        _ => panic!("expected the editor"),
    }
}

#[test]
fn e_on_the_title_menu_opens_the_editor_and_q_comes_back() {
    let (mut app, _dir) = app_with_ship();
    app_press(&mut app, KeyCode::Char('e'));
    assert!(app_editor(&app).path.ends_with("ship.json"));
    app_press(&mut app, KeyCode::Char('q'));
    assert!(matches!(app.screen, Screen::Title(_)));
}

#[test]
fn the_editor_says_on_the_menu_when_theres_nothing_to_open() {
    let (mut app, dir) = app_with_ship();
    app.ship_file = None;
    app_press(&mut app, KeyCode::Char('e'));
    let Screen::Title(menu) = &app.screen else {
        panic!("still on the menu");
    };
    assert_eq!(menu.message(), Some("There's no ship file to edit."));
    app.ship_file = Some(dir.path().join("missing.json"));
    app_press(&mut app, KeyCode::Char('e'));
    let Screen::Title(menu) = &app.screen else {
        panic!("still on the menu");
    };
    assert!(menu.message().unwrap().contains("could not read"));
}

#[test]
fn a_play_test_plays_the_edited_map_and_q_goes_back_to_the_editor_unsaved() {
    let (mut app, dir) = app_with_ship();
    app_press(&mut app, KeyCode::Char('e'));
    let Screen::Editing(editor) = &mut app.screen else {
        panic!("editing");
    };
    let start = free_floor(&editor.map);
    editor.cursor = start;
    app_press(&mut app, KeyCode::Char('@'));
    app_press(&mut app, KeyCode::Char('T'));
    let Screen::Playing(world) = &app.screen else {
        panic!("play-testing");
    };
    assert_eq!(world.player(), start);
    assert!(app.log.last().unwrap().contains("Play-testing"));
    app_press(&mut app, KeyCode::Char('S'));
    assert_eq!(app.log.last().unwrap(), "A play-test isn't saved.");
    app_press(&mut app, KeyCode::Char('q'));
    let editor = app_editor(&app);
    assert_eq!(editor.map.player_start, start, "the edit is kept");
    assert!(editor.unsaved);
    assert_eq!(editor.message, "Back from the play-test.");
    assert!(!SaveSlot::in_dir(dir.path()).exists(), "nothing was saved");
    // Ctrl-C in a play-test comes back too, rather than closing the
    // program with the edits unsaved.
    app_press(&mut app, KeyCode::Char('T'));
    app.handle_key(ctrl_c());
    assert!(!app.quit);
    app_editor(&app);
    app_press(&mut app, KeyCode::Char('Q'));
    app.handle_key(ctrl_c());
    assert!(app.quit, "Ctrl-C on the menu closes the program");
}

#[test]
fn ctrl_c_in_the_editor_closes_the_program_once_saved() {
    let (mut app, _dir) = app_with_ship();
    app_press(&mut app, KeyCode::Char('e'));
    app.handle_key(ctrl_c());
    assert!(app.quit);
}

#[test]
fn the_help_opens_in_the_editor_but_not_while_typing() {
    let (mut app, _dir) = app_with_ship();
    app.test_seed = Some(3);
    app_press(&mut app, KeyCode::Char('e'));
    app_press(&mut app, KeyCode::Char('?'));
    let help = app.help.expect("the help is open");
    assert_eq!(help.context, HelpContext::Editing);
    let (text, _) = draw(|frame| crate::ui::render(&app, frame));
    assert!(text.contains("In the level editor:"), "{text}");
    app_press(&mut app, KeyCode::Down);
    app_press(&mut app, KeyCode::Tab);
    assert_eq!(app.help.unwrap().tab, HelpTab::Ingredients);
    let (text, _) = draw(|frame| crate::ui::render(&app, frame));
    assert!(text.contains("What the crafts you know use"), "{text}");
    app_press(&mut app, KeyCode::Esc);
    assert!(app.help.is_none());
    app_press(&mut app, KeyCode::Char('/'));
    app_press(&mut app, KeyCode::Char('?'));
    assert!(app.help.is_none());
    assert_eq!(app_editor(&app).query, "?");
    // With `--seed`, play-tests use it.
    app_press(&mut app, KeyCode::Enter);
    app_press(&mut app, KeyCode::Char('T'));
    let Screen::Playing(world) = &app.screen else {
        panic!("play-testing");
    };
    assert_eq!(world.seed(), 3);
}
