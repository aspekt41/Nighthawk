//! What each key does, on each screen.
//!
//! Plain keys only, so everything works in tmux over SSH with no special
//! terminal setup (D16). Keys are turned into *actions* here, and the app
//! decides what an action does. That keeps this file a simple lookup that is
//! easy to test and, later, to make remappable.

use nighthawk_sim::{Action, Command, Dir, PowerAct, Vertical};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::skin::ActionKeys;
use crate::title::MenuItem;
use crate::ui::Overlay;

/// Something the player wants while playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameAction {
    /// Do something in the world: move, wait.
    Sim(Command),
    Save,
    /// Save, then go back to the title menu.
    ToTitle,
    /// Back to the title menu without saving.
    ToTitleWithoutSaving,
    /// Save, then close the program (Ctrl-C).
    Exit,
    /// Ask which way to do action number `.0`, a shortcut action (`c` to
    /// close a door); the next key answers.
    BeginShortcut(u16),
    /// Show or hide an overlay (`a` air, `t` heat). Only changes the view;
    /// no time passes.
    ToggleOverlay(Overlay),
    /// Start look mode (`V`): a cursor to inspect any tile.
    Look,
    /// Start the interact menu (`e`): the same cursor, listing what you
    /// can do to the tile under it.
    Interact,
    /// Show what you're wearing and carrying (`i`).
    Inventory,
    /// Show what you know how to make (`C`).
    Crafting,
    /// Show what you know how to build (`B`, decision D75).
    Building,
    /// Show what you wear and what you could put on (`W`).
    Wear,
    /// Show what's around you beside what's in your pockets, to move
    /// items between them (`/`, decision D81).
    Haul,
    /// Show how your body is doing against what's around you (`@`, D83).
    Character,
}

/// Something the player wants on the inventory screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryAction {
    /// Highlight the item above or below.
    Up,
    Down,
    /// Drop the highlighted item.
    Drop,
    /// Put the highlighted item into a container within reach.
    PutAway,
    /// Load a cell into the highlighted item, take its cell out, or
    /// switch it on or off.
    Power(PowerAct),
    /// Look closer at the highlighted item: everything about it, and what
    /// you can do with it (decision D62).
    Examine,
    /// Move the highlighted item to another of your pockets.
    MovePocket,
    /// Put the highlighted item on, or take it off if you're wearing it.
    Dress,
    /// Close the inventory, or go back from a closer look to the list.
    Close,
}

/// The inventory's letter keys, each with what it does for the help
/// screen (decision D72). A table, not a long `match`, keeps
/// `inventory_action` simple however many there are, and the help can't
/// miss one.
pub(crate) const INVENTORY_KEYS: &[(char, InventoryAction, &str)] = &[
    ('e', InventoryAction::Examine, "look closer at it"),
    ('d', InventoryAction::Drop, "drop it"),
    (
        'p',
        InventoryAction::PutAway,
        "put it in a locker beside you",
    ),
    (
        'i',
        InventoryAction::MovePocket,
        "move it to another pocket",
    ),
    ('W', InventoryAction::Dress, "put it on or take it off"),
    (
        'r',
        InventoryAction::Power(PowerAct::Reload),
        "load a cell (or a canister) into it",
    ),
    (
        'u',
        InventoryAction::Power(PowerAct::Unload),
        "take its cell (or canister) out",
    ),
    (
        'a',
        InventoryAction::Power(PowerAct::Switch),
        "switch a lamp on or off",
    ),
    ('q', InventoryAction::Close, "close"),
];

/// The action for a key pressed on the inventory screen: up and down
/// movement keys choose, Esc closes, and the letters in
/// [`INVENTORY_KEYS`]. The letters come first, so `u` means unload here,
/// not north-east.
pub fn inventory_action(key: KeyEvent) -> Option<InventoryAction> {
    if !is_press(key) {
        return None;
    }
    if key.code == KeyCode::Esc {
        return Some(InventoryAction::Close);
    }
    let letter = INVENTORY_KEYS
        .iter()
        .find(|&&(c, _, _)| key.code == KeyCode::Char(c))
        .map(|&(_, action, _)| action);
    letter.or(match direction(key) {
        Some(Dir::North) => Some(InventoryAction::Up),
        Some(Dir::South) => Some(InventoryAction::Down),
        _ => None,
    })
}

/// Something the player wants from the box shown while they're blacked
/// out (decision D63).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlackoutAction {
    Up,
    Down,
    /// Do the highlighted option.
    Choose,
    /// Wake up, if anything can still revive you.
    Wake,
    /// Save and go back to the title menu.
    Quit,
}

/// The action for a key pressed while blacked out: up and down choose,
/// Enter does the highlighted option, `w` wakes up and `q` quits.
pub fn blackout_action(key: KeyEvent) -> Option<BlackoutAction> {
    if !is_press(key) {
        return None;
    }
    match (key.code, direction(key)) {
        (KeyCode::Enter, _) => Some(BlackoutAction::Choose),
        (KeyCode::Char('w'), _) => Some(BlackoutAction::Wake),
        (KeyCode::Char('q'), _) => Some(BlackoutAction::Quit),
        (_, Some(Dir::North)) => Some(BlackoutAction::Up),
        (_, Some(Dir::South)) => Some(BlackoutAction::Down),
        _ => None,
    }
}

/// The action for a key pressed while choosing a pocket to move an item
/// to: up and down choose, Enter moves it, Esc, `i` or `q` cancel.
pub fn pocket_action(key: KeyEvent) -> Option<ListAction> {
    list_action(key, 'i')
}

/// Something the player wants on a screen that's a list to choose from:
/// the crafting, build and wear screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListAction {
    /// Highlight the line above or below.
    Up,
    Down,
    /// Do the highlighted line: make the craft, put on or take off.
    Choose,
    Close,
}

/// The action for a key pressed on the crafting screen: up and down
/// movement keys choose, Enter makes, Esc, `C` or `q` close.
pub fn crafting_action(key: KeyEvent) -> Option<ListAction> {
    list_action(key, 'C')
}

/// The action for a key pressed on the build screen: up and down
/// movement keys choose, Enter builds (then asks which way), Esc, `B` or
/// `q` close.
pub fn building_action(key: KeyEvent) -> Option<ListAction> {
    list_action(key, 'B')
}

/// The action for a key pressed on the character screen (`@`): Esc, `@`
/// or `q` close it (it has nothing to choose).
pub fn character_action(key: KeyEvent) -> Option<ListAction> {
    list_action(key, '@').filter(|&a| a == ListAction::Close)
}

/// The action for a key pressed on the wear screen: up and down movement
/// keys choose, Enter puts on or takes off, Esc, `W` or `q` close.
pub fn wear_action(key: KeyEvent) -> Option<ListAction> {
    list_action(key, 'W')
}

/// The keys every list screen shares; `own` (the key that opened it)
/// closes it again.
fn list_action(key: KeyEvent, own: char) -> Option<ListAction> {
    if !is_press(key) {
        return None;
    }
    match (key.code, direction(key)) {
        (KeyCode::Esc | KeyCode::Char('q'), _) => Some(ListAction::Close),
        (KeyCode::Char(c), _) if c == own => Some(ListAction::Close),
        (KeyCode::Enter, _) => Some(ListAction::Choose),
        (_, Some(Dir::North)) => Some(ListAction::Up),
        (_, Some(Dir::South)) => Some(ListAction::Down),
        _ => None,
    }
}

/// Something the player wants on the move-items screen (`/`, D81).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HaulAction {
    /// Highlight the line above or below, on the active side.
    Up,
    Down,
    /// Give the keys to the other side.
    Switch,
    /// Move the highlighted item to the other side.
    Move,
    /// Move every item in the highlighted stack.
    MoveAll,
    Close,
}

/// The action for a key pressed on the move-items screen: up and down
/// choose, Tab, `h`, `l` or the left and right arrows switch sides, Enter
/// moves one, `,` the whole stack, and Esc, `/` or `q` close.
pub fn haul_action(key: KeyEvent) -> Option<HaulAction> {
    if !is_press(key) {
        return None;
    }
    match (key.code, direction(key)) {
        (KeyCode::Esc | KeyCode::Char('q' | '/'), _) => Some(HaulAction::Close),
        (KeyCode::Tab | KeyCode::BackTab, _) => Some(HaulAction::Switch),
        (_, Some(Dir::West | Dir::East)) => Some(HaulAction::Switch),
        (KeyCode::Enter, _) => Some(HaulAction::Move),
        (KeyCode::Char(','), _) => Some(HaulAction::MoveAll),
        (_, Some(Dir::North)) => Some(HaulAction::Up),
        (_, Some(Dir::South)) => Some(HaulAction::Down),
        _ => None,
    }
}

/// Something the player wants while the look or interact cursor is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorAction {
    /// Move the cursor one tile.
    Move(Dir),
    /// Put the cursor away.
    Stop,
    /// Do action number `.0` to the tile under the cursor (interact only).
    Do(u16),
    /// Do the first action on the list that can be done (Enter).
    DoFirst,
}

/// The number of the action in `actions` whose key (in `keys`) is
/// `code`, if any.
fn action_for(code: KeyCode, actions: &[Action], keys: &ActionKeys) -> Option<u16> {
    match code {
        KeyCode::Char(c) => keys.action_for(c, actions),
        _ => None,
    }
}

/// Checks the actions' keys (from `data/tui/keys.json`) can't be confused
/// with the game's own: none may be a movement key or one that puts the
/// cursor away, and a shortcut action's key, which also works while
/// playing, may not be one of the other keys used then. (Two actions
/// sharing a key is checked as the keys are read.)
pub fn check_action_keys(actions: &[Action], keys: &ActionKeys) -> Result<(), String> {
    for action in actions {
        let Some(key) = keys.key(&action.id) else {
            continue;
        };
        let code = KeyCode::Char(key);
        let taken = if KEYMAP.iter().any(|&(bound, _)| bound == code) {
            Some("a movement key")
        } else if CURSOR_STOP_KEYS.contains(&key) {
            Some("a key that puts the cursor away")
        } else if key == HELP_KEY {
            Some("the help key")
        } else if action.shortcut && GAME_KEYS.iter().any(|&(c, _, _)| c == key) {
            Some("already used while playing")
        } else {
            None
        };
        if let Some(why) = taken {
            return Err(format!(
                "action {:?} uses the key {key:?}, which is {why}",
                action.id
            ));
        }
    }
    Ok(())
}

/// Something the owner wants in the level editor (`--edit`, or `e` on the
/// title menu). Its keys are its own: it edits a map, not a game, so
/// nothing here sends a `Command` to a world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorAction {
    /// Move the cursor one tile, or (`Jump`) eight.
    Move(Dir),
    Jump(Dir),
    /// Show the deck above or below.
    Deck(Vertical),
    /// Put what's picked down at the cursor.
    Paint,
    /// Paint every tile the cursor moves onto, or stop.
    Pen,
    /// Take away the top thing at the cursor: furniture, else items, else
    /// cable.
    Erase,
    /// Turn the furniture under the cursor.
    Turn,
    /// Put the picked item in the furniture under the cursor.
    PutIn,
    /// Start the player at the cursor.
    Start,
    /// Choose what to paint.
    Pick,
    /// Type something to find, and jump between what matches.
    Find,
    NextMatch,
    PreviousMatch,
    /// Type the deck's starting air.
    Air,
    /// Show or hide the cable under everything.
    Wiring,
    Undo,
    Save,
    /// Play a new game on the map as it is now.
    PlayTest,
    /// Back to the title menu (only once the changes are saved).
    Leave,
    LeaveWithoutSaving,
    /// Close the program (Ctrl-C), only once the changes are saved.
    Exit,
}

/// The editor's letter keys, each with what it does for the help screen.
/// Letters come before movement, so `u` undoes and `n` finds the next
/// match here rather than moving diagonally.
pub(crate) const EDITOR_KEYS: &[(char, EditorAction, &str)] = &[
    ('p', EditorAction::Pick, "pick what to paint"),
    (' ', EditorAction::Paint, "paint it here (or Enter)"),
    ('d', EditorAction::Pen, "pen: paint wherever you move"),
    ('x', EditorAction::Erase, "erase furniture, items, cable"),
    ('t', EditorAction::Turn, "turn the furniture here"),
    ('i', EditorAction::PutIn, "put the picked item in here"),
    ('@', EditorAction::Start, "start the player here"),
    ('/', EditorAction::Find, "find: type part of a name"),
    ('n', EditorAction::NextMatch, "next match"),
    ('N', EditorAction::PreviousMatch, "previous match"),
    ('a', EditorAction::Air, "the deck's air"),
    ('w', EditorAction::Wiring, "show or hide the cable"),
    ('>', EditorAction::Deck(Vertical::Up), "the deck above"),
    ('<', EditorAction::Deck(Vertical::Down), "the deck below"),
    ('u', EditorAction::Undo, "undo"),
    ('S', EditorAction::Save, "save the map file"),
    ('T', EditorAction::PlayTest, "play-test it (q comes back)"),
    ('q', EditorAction::Leave, "back to the menu"),
    (
        'Q',
        EditorAction::LeaveWithoutSaving,
        "back, without saving",
    ),
];

/// The capitals that move the cursor eight tiles at a time.
const JUMP_KEYS: [(char, Dir); 4] = [
    ('K', Dir::North),
    ('J', Dir::South),
    ('H', Dir::West),
    ('L', Dir::East),
];

/// The action for a key pressed in the editor: Ctrl-C, then Enter (which
/// paints, like Space), the letters in [`EDITOR_KEYS`], the capitals that
/// jump, and the movement keys.
pub fn editor_action(key: KeyEvent) -> Option<EditorAction> {
    if !is_press(key) {
        return None;
    }
    if is_ctrl_c(key) {
        return Some(EditorAction::Exit);
    }
    if key.code == KeyCode::Enter {
        return Some(EditorAction::Paint);
    }
    let letter = EDITOR_KEYS
        .iter()
        .find(|&&(c, _, _)| key.code == KeyCode::Char(c))
        .map(|&(_, action, _)| action);
    let jump = || {
        JUMP_KEYS
            .iter()
            .find(|&&(c, _)| key.code == KeyCode::Char(c))
            .map(|&(_, d)| EditorAction::Jump(d))
    };
    letter
        .or_else(jump)
        .or_else(|| direction(key).map(EditorAction::Move))
}

/// Something the player wants on the title menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleAction {
    Up,
    Down,
    /// Choose the highlighted item.
    Choose,
    /// Choose an item directly by its hotkey.
    Pick(MenuItem),
    /// Close the program (Ctrl-C).
    Exit,
}

/// Movement, waiting and climbing while playing. Arrows, vi keys (hjkl +
/// yubn) and the numpad all move; `>` climbs up and `<` climbs down, the
/// same characters the map draws ladders with (decision D31).
///
/// It's a table rather than a big `match`, so adding a key is one line, and
/// later the table can be loaded from a settings file to make keys remappable.
const KEYMAP: &[(KeyCode, Command)] = &[
    (KeyCode::Up, Command::Move(Dir::North)),
    (KeyCode::Char('k'), Command::Move(Dir::North)),
    (KeyCode::Char('8'), Command::Move(Dir::North)),
    (KeyCode::Down, Command::Move(Dir::South)),
    (KeyCode::Char('j'), Command::Move(Dir::South)),
    (KeyCode::Char('2'), Command::Move(Dir::South)),
    (KeyCode::Left, Command::Move(Dir::West)),
    (KeyCode::Char('h'), Command::Move(Dir::West)),
    (KeyCode::Char('4'), Command::Move(Dir::West)),
    (KeyCode::Right, Command::Move(Dir::East)),
    (KeyCode::Char('l'), Command::Move(Dir::East)),
    (KeyCode::Char('6'), Command::Move(Dir::East)),
    (KeyCode::Char('y'), Command::Move(Dir::NorthWest)),
    (KeyCode::Char('7'), Command::Move(Dir::NorthWest)),
    (KeyCode::Char('u'), Command::Move(Dir::NorthEast)),
    (KeyCode::Char('9'), Command::Move(Dir::NorthEast)),
    (KeyCode::Char('b'), Command::Move(Dir::SouthWest)),
    (KeyCode::Char('1'), Command::Move(Dir::SouthWest)),
    (KeyCode::Char('n'), Command::Move(Dir::SouthEast)),
    (KeyCode::Char('3'), Command::Move(Dir::SouthEast)),
    (KeyCode::Char('.'), Command::Wait),
    (KeyCode::Char('5'), Command::Wait),
    (KeyCode::Char('>'), Command::Climb(Vertical::Up)),
    (KeyCode::Char('<'), Command::Climb(Vertical::Down)),
];

/// The keys that aren't moves, while playing, each with what it does for
/// the help screen (decision D72). `S` saves, `q` saves and returns to the
/// menu, `Q` returns without saving. The saving keys are capitals so
/// they're hard to hit by accident. A table, like `KEYMAP`, so adding a
/// key is one line, and the help lists it.
pub(crate) const GAME_KEYS: &[(char, GameAction, &str)] = &[
    (
        'e',
        GameAction::Interact,
        "interact: open, cut, repair, take out...",
    ),
    ('V', GameAction::Look, "look at any tile"),
    ('i', GameAction::Inventory, "inventory"),
    ('C', GameAction::Crafting, "craft"),
    ('B', GameAction::Building, "build"),
    (
        'Z',
        GameAction::Sim(Command::Sleep),
        "sleep until rested (faster beside a bunk)",
    ),
    ('W', GameAction::Wear, "wear: put on and take off"),
    ('/', GameAction::Haul, "move items: pick out or put down"),
    (
        '@',
        GameAction::Character,
        "you: your needs against the air and heat",
    ),
    (
        'a',
        GameAction::ToggleOverlay(Overlay::Air),
        "show or hide the air overlay",
    ),
    (
        't',
        GameAction::ToggleOverlay(Overlay::Heat),
        "show or hide the heat overlay",
    ),
    (
        'P',
        GameAction::ToggleOverlay(Overlay::Power),
        "show or hide the power overlay (wiring)",
    ),
    ('S', GameAction::Save, "save"),
    ('q', GameAction::ToTitle, "save and return to the menu"),
    (
        'Q',
        GameAction::ToTitleWithoutSaving,
        "return to the menu without saving",
    ),
];

/// The action for a key pressed while playing, if any: the game's own
/// keys, then a shortcut action's key (one of `actions`, its key in
/// `keys`), then moving. Ctrl-C saves and exits.
pub fn game_action(key: KeyEvent, actions: &[Action], keys: &ActionKeys) -> Option<GameAction> {
    if !is_press(key) {
        return None;
    }
    if is_ctrl_c(key) {
        return Some(GameAction::Exit);
    }
    let other = GAME_KEYS
        .iter()
        .find(|&&(c, _, _)| key.code == KeyCode::Char(c))
        .map(|&(_, action, _)| action);
    let shortcut = || {
        action_for(key.code, actions, keys)
            .filter(|&n| actions[usize::from(n)].shortcut)
            .map(GameAction::BeginShortcut)
    };
    other.or_else(shortcut).or_else(|| {
        KEYMAP
            .iter()
            .find(|(bound, _)| *bound == key.code)
            .map(|&(_, command)| GameAction::Sim(command))
    })
}

/// The action for a key pressed on the title menu, if any.
pub fn title_action(key: KeyEvent) -> Option<TitleAction> {
    if !is_press(key) {
        return None;
    }
    if is_ctrl_c(key) {
        return Some(TitleAction::Exit);
    }
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => Some(TitleAction::Up),
        KeyCode::Down | KeyCode::Char('j') => Some(TitleAction::Down),
        KeyCode::Enter => Some(TitleAction::Choose),
        code => MenuItem::ALL
            .into_iter()
            .find(|item| code == KeyCode::Char(item.hotkey()))
            .map(TitleAction::Pick),
    }
}

/// The keys (besides Esc) that put the look or interact cursor away.
pub(crate) const CURSOR_STOP_KEYS: [char; 3] = ['V', 'e', 'q'];

/// The key that opens the help screen (decision D72), wherever you are in
/// a game: playing, looking, or on the inventory, crafting or wear screen.
pub(crate) const HELP_KEY: char = '?';

/// Whether `key` is a press of [`HELP_KEY`].
pub fn is_help(key: KeyEvent) -> bool {
    is_press(key) && key.code == KeyCode::Char(HELP_KEY)
}

/// Something the player wants on the help screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpAction {
    /// Go to the next tab (or the one before).
    NextTab,
    PreviousTab,
    /// Scroll the tab up or down a line.
    Up,
    Down,
    Close,
}

/// The action for a key pressed on the help screen: Tab or a right
/// movement key goes to the next tab, Shift-Tab or a left one to the one
/// before; up and down scroll; Esc, `q` or `?` close.
pub fn help_action(key: KeyEvent) -> Option<HelpAction> {
    if !is_press(key) {
        return None;
    }
    match (key.code, direction(key)) {
        (KeyCode::Esc | KeyCode::Char('q' | HELP_KEY), _) => Some(HelpAction::Close),
        (KeyCode::Tab, _) | (_, Some(Dir::East)) => Some(HelpAction::NextTab),
        (KeyCode::BackTab, _) | (_, Some(Dir::West)) => Some(HelpAction::PreviousTab),
        (_, Some(Dir::North)) => Some(HelpAction::Up),
        (_, Some(Dir::South)) => Some(HelpAction::Down),
        _ => None,
    }
}

/// The action for a key pressed while the cursor is up: a movement key
/// moves it; Esc, `V`, `e` or `q` put it away; an action's key (one of
/// `actions`, its key in `keys`) or Enter chooses. Other keys do nothing,
/// so a stray key can't spend time.
pub fn cursor_action(key: KeyEvent, actions: &[Action], keys: &ActionKeys) -> Option<CursorAction> {
    if !is_press(key) {
        return None;
    }
    match key.code {
        KeyCode::Esc => Some(CursorAction::Stop),
        KeyCode::Char(c) if CURSOR_STOP_KEYS.contains(&c) => Some(CursorAction::Stop),
        KeyCode::Enter => Some(CursorAction::DoFirst),
        code => action_for(code, actions, keys)
            .map(CursorAction::Do)
            .or_else(|| direction(key).map(CursorAction::Move)),
    }
}

/// The direction a key means when the game asks "which way?": any of the
/// movement keys (arrows, vi keys, numpad).
pub fn direction(key: KeyEvent) -> Option<Dir> {
    KEYMAP.iter().find_map(|&(code, command)| match command {
        Command::Move(dir) if code == key.code => Some(dir),
        _ => None,
    })
}

/// Some terminals also report key releases and repeats. Only presses count.
pub fn is_press(key: KeyEvent) -> bool {
    key.kind == KeyEventKind::Press
}

fn is_ctrl_c(key: KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c')
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::KeyEventState;

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn ctrl_c() -> KeyEvent {
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)
    }

    fn release(code: KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Release,
            state: KeyEventState::NONE,
        }
    }

    /// The shipped actions, from `data/actions/`.
    fn actions() -> Vec<Action> {
        let map = crate::content::load_start_map(Some("aft_ring")).unwrap();
        map.content.actions().to_vec()
    }

    /// The number of the shipped action with this id.
    fn number(id: &str) -> u16 {
        let map = crate::content::load_start_map(Some("aft_ring")).unwrap();
        map.content.action_index(id).unwrap()
    }

    /// The shipped action keys, from `data/tui/keys.json`.
    fn shipped_keys() -> &'static ActionKeys {
        &crate::skin::Skin::shipped().keys
    }

    fn game(key: KeyEvent) -> Option<GameAction> {
        game_action(key, &actions(), shipped_keys())
    }

    fn cursor(key: KeyEvent) -> Option<CursorAction> {
        cursor_action(key, &actions(), shipped_keys())
    }

    fn command_for(code: KeyCode) -> Option<Command> {
        match game(press(code)) {
            Some(GameAction::Sim(c)) => Some(c),
            _ => None,
        }
    }

    #[test]
    fn arrows_vi_keys_and_numpad_agree() {
        for code in [KeyCode::Up, KeyCode::Char('k'), KeyCode::Char('8')] {
            assert_eq!(command_for(code), Some(Command::Move(Dir::North)));
        }
        assert_eq!(
            command_for(KeyCode::Char('y')),
            Some(Command::Move(Dir::NorthWest))
        );
        assert_eq!(
            command_for(KeyCode::Char('3')),
            Some(Command::Move(Dir::SouthEast))
        );
    }

    #[test]
    fn every_direction_has_a_vi_key() {
        let keys = ['k', 'u', 'l', 'n', 'j', 'b', 'h', 'y'];
        let dirs: Vec<_> = keys
            .iter()
            .filter_map(|&c| command_for(KeyCode::Char(c)))
            .collect();
        assert_eq!(dirs.len(), 8);
    }

    #[test]
    fn no_key_is_bound_twice() {
        for (i, (code, _)) in KEYMAP.iter().enumerate() {
            let dupes = KEYMAP[i + 1..].iter().filter(|(c, _)| c == code).count();
            assert_eq!(dupes, 0, "{code:?} is bound more than once");
        }
    }

    #[test]
    fn greater_than_climbs_up_and_less_than_climbs_down() {
        assert_eq!(
            command_for(KeyCode::Char('>')),
            Some(Command::Climb(Vertical::Up))
        );
        assert_eq!(
            command_for(KeyCode::Char('<')),
            Some(Command::Climb(Vertical::Down))
        );
    }

    #[test]
    fn period_and_numpad_five_wait() {
        assert_eq!(command_for(KeyCode::Char('.')), Some(Command::Wait));
        assert_eq!(command_for(KeyCode::Char('5')), Some(Command::Wait));
    }

    #[test]
    fn game_keys_for_saving_and_leaving() {
        assert_eq!(game(press(KeyCode::Char('S'))), Some(GameAction::Save));
        assert_eq!(game(press(KeyCode::Char('q'))), Some(GameAction::ToTitle));
        assert_eq!(
            game(press(KeyCode::Char('Q'))),
            Some(GameAction::ToTitleWithoutSaving)
        );
        assert_eq!(game(ctrl_c()), Some(GameAction::Exit));
    }

    #[test]
    fn unbound_game_keys_do_nothing() {
        assert_eq!(game(press(KeyCode::Char('z'))), None);
        assert_eq!(game(press(KeyCode::Tab)), None);
    }

    #[test]
    fn plain_c_starts_closing_a_door_and_is_not_ctrl_c() {
        // `c` is the shipped close action's key, and it's a shortcut.
        assert_eq!(
            game(press(KeyCode::Char('c'))),
            Some(GameAction::BeginShortcut(number("close")))
        );
        assert_eq!(
            game(press(KeyCode::Char('x'))),
            None,
            "cutting isn't a shortcut: only the menu does it"
        );
    }

    #[test]
    fn capital_v_starts_looking() {
        assert_eq!(game(press(KeyCode::Char('V'))), Some(GameAction::Look));
    }

    #[test]
    fn with_the_cursor_up_movement_keys_move_and_esc_v_e_q_stop() {
        assert_eq!(
            cursor(press(KeyCode::Char('l'))),
            Some(CursorAction::Move(Dir::East))
        );
        assert_eq!(
            cursor(press(KeyCode::Char('y'))),
            Some(CursorAction::Move(Dir::NorthWest))
        );
        for code in [
            KeyCode::Esc,
            KeyCode::Char('V'),
            KeyCode::Char('e'),
            KeyCode::Char('q'),
        ] {
            assert_eq!(cursor(press(code)), Some(CursorAction::Stop), "{code:?}");
        }
        assert_eq!(cursor(press(KeyCode::Char('.'))), None, "no waiting");
        assert_eq!(cursor(release(KeyCode::Esc)), None);
    }

    #[test]
    fn e_starts_interacting_and_o_c_x_enter_choose() {
        assert_eq!(game(press(KeyCode::Char('e'))), Some(GameAction::Interact));
        assert_eq!(
            cursor(press(KeyCode::Char('o'))),
            Some(CursorAction::Do(number("open")))
        );
        assert_eq!(
            cursor(press(KeyCode::Char('c'))),
            Some(CursorAction::Do(number("close")))
        );
        assert_eq!(
            cursor(press(KeyCode::Char('x'))),
            Some(CursorAction::Do(number("cut")))
        );
        assert_eq!(cursor(press(KeyCode::Enter)), Some(CursorAction::DoFirst));
        assert_eq!(cursor(press(KeyCode::F(1))), None, "not a character");
    }

    #[test]
    fn the_shipped_action_keys_are_the_agreed_ones_and_clash_with_nothing() {
        let actions = actions();
        let keys: Vec<char> = actions.iter().map(|a| shipped_keys().shown(a)).collect();
        assert_eq!(
            keys,
            vec![
                'o', 'c', 'x', 'r', 'g', 't', 's', 'd', 'p', 'w', 'f', 'm', 'M'
            ]
        );
        assert_eq!(check_action_keys(&actions, shipped_keys()), Ok(()));
    }

    #[test]
    fn action_keys_may_not_be_movement_cursor_or_playing_keys() {
        let with_key = |key: char, shortcut: bool| {
            let mut actions = actions();
            let mut keys = shipped_keys().clone();
            keys.set(&actions[2].id, key);
            actions[2].shortcut = shortcut;
            check_action_keys(&actions, &keys)
        };
        assert_eq!(
            with_key('h', false),
            Err(r#"action "cut" uses the key 'h', which is a movement key"#.into())
        );
        assert!(
            with_key('V', false)
                .unwrap_err()
                .contains("puts the cursor away")
        );
        assert_eq!(with_key('S', false), Ok(()), "the menu doesn't save");
        assert!(
            with_key('S', true)
                .unwrap_err()
                .contains("already used while playing")
        );
        assert!(with_key('?', false).unwrap_err().contains("the help key"));
    }

    #[test]
    fn an_action_with_no_key_is_left_out_of_the_check() {
        // A saved game's content can have an action the keys don't know.
        let keys = ActionKeys::default();
        assert_eq!(check_action_keys(&actions(), &keys), Ok(()));
        assert_eq!(
            cursor_action(press(KeyCode::Char('x')), &actions(), &keys),
            None
        );
    }

    #[test]
    fn on_the_help_screen_tab_or_left_and_right_change_tabs_and_up_and_down_scroll() {
        let cases = [
            (KeyCode::Tab, Some(HelpAction::NextTab)),
            (KeyCode::Char('l'), Some(HelpAction::NextTab)),
            (KeyCode::BackTab, Some(HelpAction::PreviousTab)),
            (KeyCode::Left, Some(HelpAction::PreviousTab)),
            (KeyCode::Char('k'), Some(HelpAction::Up)),
            (KeyCode::Down, Some(HelpAction::Down)),
            (KeyCode::Esc, Some(HelpAction::Close)),
            (KeyCode::Char('q'), Some(HelpAction::Close)),
            (KeyCode::Char('?'), Some(HelpAction::Close)),
            (KeyCode::Char('x'), None),
        ];
        for (code, action) in cases {
            assert_eq!(help_action(press(code)), action, "{code:?}");
        }
        assert_eq!(help_action(release(KeyCode::Esc)), None);
        assert!(is_help(press(KeyCode::Char('?'))));
        assert!(!is_help(release(KeyCode::Char('?'))) && !is_help(press(KeyCode::Char('/'))));
    }

    #[test]
    fn a_t_and_capital_p_toggle_the_air_heat_and_power_overlays() {
        assert_eq!(
            game(press(KeyCode::Char('a'))),
            Some(GameAction::ToggleOverlay(Overlay::Air))
        );
        assert_eq!(
            game(press(KeyCode::Char('P'))),
            Some(GameAction::ToggleOverlay(Overlay::Power))
        );
        assert_eq!(
            game(press(KeyCode::Char('t'))),
            Some(GameAction::ToggleOverlay(Overlay::Heat))
        );
    }

    #[test]
    fn every_movement_key_is_also_a_direction() {
        for &(code, command) in KEYMAP {
            if let Command::Move(dir) = command {
                assert_eq!(direction(press(code)), Some(dir), "{code:?}");
            }
        }
    }

    #[test]
    fn non_movement_keys_are_not_directions() {
        for code in [
            KeyCode::Char('.'),
            KeyCode::Char('<'),
            KeyCode::Char('z'),
            KeyCode::Esc,
        ] {
            assert_eq!(direction(press(code)), None, "{code:?}");
        }
    }

    #[test]
    fn title_menu_keys() {
        assert_eq!(title_action(press(KeyCode::Up)), Some(TitleAction::Up));
        assert_eq!(
            title_action(press(KeyCode::Char('k'))),
            Some(TitleAction::Up)
        );
        assert_eq!(title_action(press(KeyCode::Down)), Some(TitleAction::Down));
        assert_eq!(
            title_action(press(KeyCode::Char('j'))),
            Some(TitleAction::Down)
        );
        assert_eq!(
            title_action(press(KeyCode::Enter)),
            Some(TitleAction::Choose)
        );
        assert_eq!(title_action(ctrl_c()), Some(TitleAction::Exit));
    }

    #[test]
    fn every_menu_item_has_a_working_hotkey() {
        for item in MenuItem::ALL {
            let key = press(KeyCode::Char(item.hotkey()));
            assert_eq!(title_action(key), Some(TitleAction::Pick(item)));
        }
    }

    #[test]
    fn unbound_title_keys_do_nothing() {
        assert_eq!(title_action(press(KeyCode::Char('z'))), None);
        assert_eq!(title_action(press(KeyCode::Left)), None);
    }

    #[test]
    fn key_releases_are_ignored_everywhere() {
        // Terminals with the kitty keyboard protocol also send releases.
        assert_eq!(game(release(KeyCode::Char('q'))), None);
        assert_eq!(title_action(release(KeyCode::Enter)), None);
    }

    #[test]
    fn i_opens_the_inventory_where_up_down_choose_and_d_drops() {
        assert_eq!(game(press(KeyCode::Char('i'))), Some(GameAction::Inventory));
        let cases = [
            (KeyCode::Char('k'), Some(InventoryAction::Up)),
            (KeyCode::Up, Some(InventoryAction::Up)),
            (KeyCode::Char('j'), Some(InventoryAction::Down)),
            (KeyCode::Down, Some(InventoryAction::Down)),
            (KeyCode::Char('d'), Some(InventoryAction::Drop)),
            (KeyCode::Char('p'), Some(InventoryAction::PutAway)),
            (
                KeyCode::Char('r'),
                Some(InventoryAction::Power(PowerAct::Reload)),
            ),
            (
                KeyCode::Char('u'),
                Some(InventoryAction::Power(PowerAct::Unload)),
            ),
            (
                KeyCode::Char('a'),
                Some(InventoryAction::Power(PowerAct::Switch)),
            ),
            (KeyCode::Esc, Some(InventoryAction::Close)),
            (KeyCode::Char('i'), Some(InventoryAction::MovePocket)),
            (KeyCode::Char('e'), Some(InventoryAction::Examine)),
            (KeyCode::Char('W'), Some(InventoryAction::Dress)),
            (KeyCode::Char('q'), Some(InventoryAction::Close)),
            (KeyCode::Char('l'), None),
            (KeyCode::Char('.'), None),
        ];
        for (code, action) in cases {
            assert_eq!(inventory_action(press(code)), action, "{code:?}");
        }
        assert_eq!(inventory_action(release(KeyCode::Char('d'))), None);
    }

    #[test]
    fn capital_c_opens_crafting_where_up_down_choose_and_enter_makes() {
        assert_eq!(game(press(KeyCode::Char('C'))), Some(GameAction::Crafting));
        let cases = [
            (KeyCode::Char('k'), Some(ListAction::Up)),
            (KeyCode::Up, Some(ListAction::Up)),
            (KeyCode::Char('j'), Some(ListAction::Down)),
            (KeyCode::Down, Some(ListAction::Down)),
            (KeyCode::Enter, Some(ListAction::Choose)),
            (KeyCode::Esc, Some(ListAction::Close)),
            (KeyCode::Char('C'), Some(ListAction::Close)),
            (KeyCode::Char('q'), Some(ListAction::Close)),
            (KeyCode::Char('l'), None),
            (KeyCode::Char('d'), None),
        ];
        for (code, action) in cases {
            assert_eq!(crafting_action(press(code)), action, "{code:?}");
        }
        assert_eq!(crafting_action(release(KeyCode::Enter)), None);
    }

    #[test]
    fn the_move_items_screen_has_its_own_keys() {
        let cases = [
            (KeyCode::Char('/'), Some(HaulAction::Close)),
            (KeyCode::Esc, Some(HaulAction::Close)),
            (KeyCode::Char('q'), Some(HaulAction::Close)),
            (KeyCode::Tab, Some(HaulAction::Switch)),
            (KeyCode::BackTab, Some(HaulAction::Switch)),
            (KeyCode::Char('h'), Some(HaulAction::Switch)),
            (KeyCode::Right, Some(HaulAction::Switch)),
            (KeyCode::Enter, Some(HaulAction::Move)),
            (KeyCode::Char(','), Some(HaulAction::MoveAll)),
            (KeyCode::Char('k'), Some(HaulAction::Up)),
            (KeyCode::Down, Some(HaulAction::Down)),
            (KeyCode::Char('y'), None),
        ];
        for (code, action) in cases {
            assert_eq!(haul_action(press(code)), action, "{code:?}");
        }
        assert_eq!(haul_action(release(KeyCode::Enter)), None);
        assert_eq!(game(press(KeyCode::Char('/'))), Some(GameAction::Haul));
    }

    #[test]
    fn capital_z_sleeps() {
        assert_eq!(
            game(press(KeyCode::Char('Z'))),
            Some(GameAction::Sim(Command::Sleep))
        );
    }

    #[test]
    fn capital_b_opens_the_build_screen_which_b_closes() {
        assert_eq!(game(press(KeyCode::Char('B'))), Some(GameAction::Building));
        let cases = [
            (KeyCode::Char('k'), Some(ListAction::Up)),
            (KeyCode::Char('j'), Some(ListAction::Down)),
            (KeyCode::Enter, Some(ListAction::Choose)),
            (KeyCode::Char('B'), Some(ListAction::Close)),
            (KeyCode::Char('C'), None),
        ];
        for (code, action) in cases {
            assert_eq!(building_action(press(code)), action, "{code:?}");
        }
    }

    #[test]
    fn blacked_out_you_choose_with_the_movement_keys_and_enter_or_w_and_q() {
        let cases = [
            (KeyCode::Char('k'), Some(BlackoutAction::Up)),
            (KeyCode::Down, Some(BlackoutAction::Down)),
            (KeyCode::Enter, Some(BlackoutAction::Choose)),
            (KeyCode::Char('w'), Some(BlackoutAction::Wake)),
            (KeyCode::Char('q'), Some(BlackoutAction::Quit)),
            (KeyCode::Esc, None),
            (KeyCode::Char('l'), None),
        ];
        for (code, action) in cases {
            assert_eq!(blackout_action(press(code)), action, "{code:?}");
        }
        assert_eq!(blackout_action(release(KeyCode::Enter)), None);
    }

    #[test]
    fn capital_w_opens_the_wear_screen_which_w_also_closes() {
        assert_eq!(game(press(KeyCode::Char('W'))), Some(GameAction::Wear));
        assert_eq!(
            wear_action(press(KeyCode::Char('W'))),
            Some(ListAction::Close)
        );
        assert_eq!(wear_action(press(KeyCode::Char('C'))), None);
        assert_eq!(wear_action(press(KeyCode::Enter)), Some(ListAction::Choose));
        assert_eq!(
            wear_action(press(KeyCode::Char('j'))),
            Some(ListAction::Down)
        );
    }
}
