//! The app's state and what each action does.
//!
//! The app is always on one of three screens: the title menu, playing a
//! game, or the level editor. Keys become actions (`keys.rs`), and this
//! file decides what each action means on the current screen. There's no
//! terminal code here, so all of it can be tested directly.

use std::path::PathBuf;

use nighthawk_sim::{
    ActionOption, Blocked, Command, Dress, Gear, ItemAt, ItemPath, LoadedMap, Picks, Place, Pos,
    World, options_at,
};
use ratatui::crossterm::event::KeyEvent;

use crate::choose::{self, Choosing, Making, Next};
use crate::editor::{Editor, Outcome};
use crate::haul::{self, HaulView, Side};
use crate::help::{self, HelpContext, HelpView};
use crate::keys::{
    self, BlackoutAction, CursorAction, GameAction, HaulAction, HelpAction, InventoryAction,
    ListAction, TitleAction,
};
use crate::saves::SaveSlot;
use crate::skin::Skin;
use crate::text;
use crate::title::{MenuItem, TitleMenu};
use crate::ui::{self, BlackoutOption, Cursor, CursorMode, InvEntry, InventoryMode, Overlay};

/// How many log lines to keep. The log panel shows as many as fit.
pub const LOG_LIMIT: usize = 100;

/// Which screen is showing. Each variant holds that screen's state, so a
/// game in progress only exists while you're playing it.
#[derive(Debug)]
pub enum Screen {
    Title(TitleMenu),
    /// Boxed (kept on the heap) because a `World` is much bigger than a
    /// title menu, and an enum is always as big as its biggest variant.
    /// The box keeps `Screen` itself small either way.
    Playing(Box<World>),
    /// The level editor, boxed for the same reason: it holds a whole map.
    Editing(Box<Editor>),
}

/// A question the game is waiting for a direction key to answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asking {
    /// Which way to do action number `.0`, after its shortcut key.
    Action(u16),
    /// Which container to put the carried item at `.0` in, when more than
    /// one is within reach.
    PutAway(ItemPath),
    /// Where to build construction number `.0`, chosen on the build
    /// screen (decision D75), from `.1` (D84).
    Build(u16, Picks),
}

pub struct App {
    pub screen: Screen,
    /// The message log of the current game.
    pub log: Vec<String>,
    /// Set when the program should close.
    pub quit: bool,
    /// Where the game is saved, or `None` if this machine has no save folder.
    slot: Option<SaveSlot>,
    /// The map every new game starts on, loaded once at startup.
    start_map: LoadedMap,
    /// How things look and which keys do the actions (`data/tui/`),
    /// loaded with the map.
    pub skin: Skin,
    /// Picks the seed for a new game. In the real game it reads the clock;
    /// tests pass a function that returns a fixed number.
    new_seed: fn() -> u64,
    /// What the game is asking a direction for, if anything: after a
    /// shortcut key (`c` to close a door), or which container to put
    /// something in.
    asking_direction: Option<Asking>,
    /// Which overlay the map shows, if any. A view setting, not part of
    /// the game, so it isn't saved.
    pub overlay: Option<Overlay>,
    /// The look (`V`) or interact (`e`) cursor, while it's up. Moving it
    /// never changes the world or spends time; only choosing an action does.
    pub cursor: Option<Cursor>,
    /// While the inventory screen is open (`i`), which carried item is
    /// highlighted, counting from 0.
    pub inventory: Option<usize>,
    /// Whether the inventory shows its list, a closer look at the
    /// highlighted line, or the pocket chooser.
    pub inventory_mode: InventoryMode,
    /// While the crafting screen is open (`C`), which of the crafts you
    /// know is highlighted.
    pub crafting: Option<usize>,
    /// While the build screen is open (`B`), which of the constructions
    /// you know is highlighted.
    pub building: Option<usize>,
    /// While the wear screen is open (`W`), which line is highlighted
    /// (see [`ui::wear_entries`]).
    pub wearing: Option<usize>,
    /// While the move-items screen is open (`/`, decision D81), which
    /// side has the keys and what's highlighted on each.
    pub hauling: Option<HaulView>,
    /// Whether the character screen is open (`@`, decision D83).
    pub character: bool,
    /// While the crafting screen asks what to make something from (D84),
    /// the question.
    pub choosing: Option<Choosing>,
    /// While you're blacked out, which option of the box is highlighted
    /// (see [`ui::blackout_options`]).
    pub blackout: usize,
    /// While the help screen is open (`?`), its tab and scroll, and where
    /// you opened it from. What was open underneath stays open, for when
    /// the help closes.
    pub help: Option<HelpView>,
    /// The file the ship new games start on came from, which `e` on the
    /// title menu opens in the editor. `None` if there isn't one.
    pub ship_file: Option<PathBuf>,
    /// While play-testing a map from the editor (`T`), the editor, to go
    /// back to when the game ends. A play-test is never saved.
    play_test: Option<Box<Editor>>,
    /// The seed play-tests use, from `--seed`; without it, a new one
    /// each time.
    pub test_seed: Option<u64>,
}

impl App {
    /// The app as it opens, drawing with `skin`. With `seed` (from
    /// `--seed`), it goes straight into a new game on that seed; otherwise
    /// it shows the title menu.
    pub fn new(
        start_map: LoadedMap,
        skin: Skin,
        slot: Option<SaveSlot>,
        seed: Option<u64>,
        new_seed: fn() -> u64,
    ) -> Self {
        let mut app = Self {
            screen: Screen::Title(TitleMenu::new(false)),
            log: Vec::new(),
            quit: false,
            slot,
            start_map,
            skin,
            new_seed,
            asking_direction: None,
            overlay: None,
            cursor: None,
            inventory: None,
            inventory_mode: InventoryMode::List,
            crafting: None,
            building: None,
            wearing: None,
            hauling: None,
            character: false,
            choosing: None,
            blackout: 0,
            help: None,
            ship_file: None,
            play_test: None,
            test_seed: None,
        };
        match seed {
            Some(seed) => app.start_new_game(seed),
            None => app.show_title(None),
        }
        app
    }

    /// Reacts to a key press on whichever screen is showing.
    pub fn handle_key(&mut self, key: KeyEvent) {
        // Releases and repeats never count, so they can't answer a question.
        if !keys::is_press(key) || self.on_open_screen(key) {
            return;
        }
        match self.screen {
            Screen::Title(_) => {
                if let Some(action) = keys::title_action(key) {
                    self.on_title(action);
                }
            }
            Screen::Playing(_) => {
                if let Some(action) = keys::game_action(key, self.actions(), &self.skin.keys) {
                    self.on_game(action);
                }
            }
            Screen::Editing(_) => self.on_editor_key(key),
        }
    }

    /// Opens the level editor on `editor`'s map.
    pub fn edit(&mut self, editor: Editor) {
        self.screen = Screen::Editing(Box::new(editor));
    }

    /// Sends a key to the level editor, then leaves it, starts a
    /// play-test or closes the program if it says so.
    fn on_editor_key(&mut self, key: KeyEvent) {
        let Screen::Editing(editor) = &mut self.screen else {
            return;
        };
        match editor.handle_key(key) {
            Outcome::Stay => {}
            Outcome::Leave => self.show_title(None),
            Outcome::PlayTest => self.play_test(),
            Outcome::Exit => self.quit = true,
        }
    }

    /// Opens the editor on the file new games' ship came from, or says
    /// on the title menu why it can't.
    fn open_editor(&mut self) {
        let opened = match &self.ship_file {
            Some(path) => Editor::open(path, &self.start_map.content),
            None => Err("There's no ship file to edit.".into()),
        };
        match opened {
            Ok(editor) => self.edit(editor),
            Err(message) => self.show_title(Some(message)),
        }
    }

    /// Starts a new game on the editor's map as it is now, keeping the
    /// editor to come back to.
    fn play_test(&mut self) {
        let seed = self.test_seed.unwrap_or_else(self.new_seed);
        let title = Screen::Title(TitleMenu::new(false));
        let Screen::Editing(editor) = std::mem::replace(&mut self.screen, title) else {
            return;
        };
        let map = editor.map.clone();
        self.play_test = Some(editor);
        self.begin_game(map, seed);
        self.push_log("Play-testing: q goes back to the editor. Nothing is saved.".into());
    }

    /// Sends `key` to whatever is open over the game, if anything: a
    /// question waiting for a direction, the inventory or crafting screen,
    /// or a cursor. Returns whether something was open, and so took the
    /// key (even a key it does nothing with).
    fn on_open_screen(&mut self, key: KeyEvent) -> bool {
        // `||` stops at the first that takes the key, so they're tried in
        // order: the blacked-out box first, since it takes every key.
        self.on_blackout_key(key)
            || self.on_question_key(key)
            || self.on_help_key(key)
            || self.on_haul_key(key)
            || self.on_character_key(key)
            || self.on_list_screen_key(key)
            || self.on_cursor_key(key)
    }

    /// A key for the help screen, if it's open, or `?` to open it in a
    /// game (decision D72). Returns whether the help took the key.
    fn on_help_key(&mut self, key: KeyEvent) -> bool {
        if let Some(help) = self.help {
            if let Some(action) = keys::help_action(key) {
                self.on_help(help, action);
            }
            return true;
        }
        let context = match &self.screen {
            Screen::Playing(_) => self.help_context(),
            // While typing in the editor, `?` is just a character.
            Screen::Editing(editor) if !editor.is_typing() => HelpContext::Editing,
            _ => return false,
        };
        if !keys::is_help(key) {
            return false;
        }
        self.help = Some(HelpView::new(context));
        true
    }

    /// Where you are, for the help's Keys tab: the screen or cursor
    /// that's open, else playing.
    fn help_context(&self) -> HelpContext {
        let cursor = self.cursor.map(|c| c.mode);
        if self.hauling.is_some() {
            HelpContext::Hauling
        } else if self.character {
            HelpContext::Character
        } else if self.inventory.is_some() {
            HelpContext::Inventory
        } else if self.crafting.is_some() {
            HelpContext::Crafting
        } else if self.building.is_some() {
            HelpContext::Building
        } else if self.wearing.is_some() {
            HelpContext::Wearing
        } else if cursor == Some(CursorMode::Look) {
            HelpContext::Looking
        } else if cursor == Some(CursorMode::Interact) {
            HelpContext::Interacting
        } else {
            HelpContext::Playing
        }
    }

    /// Changes the help's tab or scroll, or closes it, back to whatever
    /// was open before. A new tab starts at its top; scrolling stops at
    /// the tab's last line.
    fn on_help(&mut self, help: HelpView, action: HelpAction) {
        // The editor has no world, so its help has no game to describe.
        let world = match &self.screen {
            Screen::Playing(world) => Some(world.as_ref()),
            Screen::Editing(_) => None,
            Screen::Title(_) => return,
        };
        let last = help::last_scroll(world, &self.skin.keys, help);
        let tab = |tab| {
            Some(HelpView {
                tab,
                scroll: 0,
                ..help
            })
        };
        let scroll = |scroll: u16| Some(HelpView { scroll, ..help });
        self.help = match action {
            HelpAction::Close => None,
            // With two tabs, the one before is the one after.
            HelpAction::NextTab | HelpAction::PreviousTab => tab(help.tab.next()),
            HelpAction::Up => scroll(help.scroll.saturating_sub(1)),
            HelpAction::Down => scroll((help.scroll + 1).min(last)),
        };
    }

    /// While you're blacked out, the box asking to wake up or quit takes
    /// every key. Returns whether it's up.
    fn on_blackout_key(&mut self, key: KeyEvent) -> bool {
        let out_cold = matches!(&self.screen, Screen::Playing(world) if !world.is_conscious());
        if out_cold && let Some(action) = keys::blackout_action(key) {
            self.on_blackout(action);
        }
        out_cold
    }

    /// The key that answers a question waiting for a direction, if one is.
    fn on_question_key(&mut self, key: KeyEvent) -> bool {
        let Some(asking) = self.asking_direction else {
            return false;
        };
        self.answer_direction(key, asking);
        true
    }

    /// A key for the character screen, if it's open: only closing it does
    /// anything. Returns whether it took the key.
    fn on_character_key(&mut self, key: KeyEvent) -> bool {
        if !self.character {
            return false;
        }
        if keys::character_action(key).is_some() {
            self.character = false;
        }
        true
    }

    /// A key for the move-items screen, if it's open. Returns whether it
    /// took the key.
    fn on_haul_key(&mut self, key: KeyEvent) -> bool {
        let Some(view) = self.hauling else {
            return false;
        };
        if let Some(action) = keys::haul_action(key) {
            self.on_haul(view, action);
        }
        true
    }

    /// Moves a highlight, switches sides, closes the screen, or moves the
    /// highlighted item (or its whole stack) to the other side. The
    /// screen stays open after moving things, so you can move more.
    fn on_haul(&mut self, view: HaulView, action: HaulAction) {
        let Screen::Playing(world) = &self.screen else {
            return;
        };
        let rows = match view.side {
            Side::Around => haul::around_rows(world).len(),
            Side::OnYou => haul::on_you_rows(world).len(),
        };
        let line = match view.side {
            Side::Around => view.around,
            Side::OnYou => view.on_you,
        };
        let moved = |line: usize| match view.side {
            Side::Around => HaulView {
                around: line,
                ..view
            },
            Side::OnYou => HaulView {
                on_you: line,
                ..view
            },
        };
        self.hauling = match action {
            HaulAction::Close => None,
            HaulAction::Up => Some(moved(line.saturating_sub(1))),
            HaulAction::Down => Some(moved((line + 1).min(rows.saturating_sub(1)))),
            HaulAction::Switch => Some(HaulView {
                side: match view.side {
                    Side::Around => Side::OnYou,
                    Side::OnYou => Side::Around,
                },
                ..view
            }),
            HaulAction::Move | HaulAction::MoveAll => {
                let all = action == HaulAction::MoveAll;
                self.haul(haul::moves(world, view, all));
                return;
            }
        };
    }

    /// Sends each of `moves` to the world in turn, stopping at the first
    /// that's refused (it takes no time; its reason is in the log) or if
    /// you black out, then keeps the screen's highlights on their lists.
    fn haul(&mut self, moves: Vec<Command>) {
        if moves.is_empty() {
            self.push_log("There's nothing there to move.".into());
        }
        for command in moves {
            let before = self.seconds();
            self.apply(command);
            if self.seconds() == before || self.hauling.is_none() {
                break;
            }
        }
        if let (Screen::Playing(world), Some(view)) = (&self.screen, self.hauling) {
            self.hauling = Some(haul::clamped(world, view));
        }
    }

    /// The game clock, while playing.
    fn seconds(&self) -> Option<u64> {
        match &self.screen {
            Screen::Playing(world) => Some(world.seconds()),
            Screen::Title(_) | Screen::Editing(_) => None,
        }
    }

    /// A key for the inventory, crafting, build or wear screen, whichever
    /// is open.
    fn on_list_screen_key(&mut self, key: KeyEvent) -> bool {
        if self.inventory.is_some() {
            self.on_inventory_key(key);
        } else if self.crafting.is_some() {
            if let Some(action) = keys::crafting_action(key) {
                self.on_crafting(action);
            }
        } else if self.building.is_some() {
            if let Some(action) = keys::building_action(key) {
                self.on_building(action);
            }
        } else if self.wearing.is_some() {
            if let Some(action) = keys::wear_action(key) {
                self.on_wear(action);
            }
        } else {
            return false;
        }
        true
    }

    /// A key for the look or interact cursor, if it's up.
    fn on_cursor_key(&mut self, key: KeyEvent) -> bool {
        if self.cursor.is_none() {
            return false;
        }
        if let Some(action) = keys::cursor_action(key, self.actions(), &self.skin.keys) {
            self.on_cursor(action);
        }
        true
    }

    /// The actions of the game being played (from `data/actions/`), or
    /// none on the title menu.
    fn actions(&self) -> &[nighthawk_sim::Action] {
        match &self.screen {
            Screen::Playing(world) => world.content().actions(),
            Screen::Title(_) | Screen::Editing(_) => &[],
        }
    }

    pub fn on_title(&mut self, action: TitleAction) {
        let Screen::Title(menu) = &mut self.screen else {
            return;
        };
        match action {
            TitleAction::Up => menu.up(),
            TitleAction::Down => menu.down(),
            TitleAction::Choose => {
                let item = menu.selected();
                self.choose(item);
            }
            // A hotkey for a greyed-out item does nothing.
            TitleAction::Pick(item) if menu.is_enabled(item) => self.choose(item),
            TitleAction::Pick(_) => {}
            TitleAction::Exit => self.quit = true,
        }
    }

    pub fn on_game(&mut self, action: GameAction) {
        match action {
            GameAction::Sim(command) => self.apply(command),
            GameAction::Save => {
                self.save_game();
            }
            GameAction::ToTitle => self.quit_to_title(),
            GameAction::ToTitleWithoutSaving => self.show_title(None),
            GameAction::Exit => self.exit_game(),
            GameAction::ToggleOverlay(_)
            | GameAction::Look
            | GameAction::Interact
            | GameAction::Inventory
            | GameAction::Crafting
            | GameAction::Building
            | GameAction::Haul
            | GameAction::Character
            | GameAction::Wear => self.change_view(action),
            GameAction::BeginShortcut(action) => {
                let name = match &self.screen {
                    Screen::Playing(world) => text::action_name(world, action).to_string(),
                    Screen::Title(_) | Screen::Editing(_) => return,
                };
                self.asking_direction = Some(Asking::Action(action));
                self.push_log(format!(
                    "{name} which way? (a direction key; anything else cancels)"
                ));
            }
        }
    }

    /// The actions that only change what's shown: overlays, the look and
    /// interact cursors, the inventory, crafting and wear screens. None of
    /// them spends any time. `fn on_game` sends only those here, so the
    /// last arm is the wear screen.
    fn change_view(&mut self, action: GameAction) {
        match action {
            GameAction::ToggleOverlay(overlay) => self.toggle_overlay(overlay),
            GameAction::Look => self.raise_cursor(CursorMode::Look),
            GameAction::Interact => self.raise_cursor(CursorMode::Interact),
            GameAction::Inventory => {
                if let Screen::Playing(world) = &self.screen {
                    self.inventory = Some(ui::first_carried(world));
                }
                self.inventory_mode = InventoryMode::List;
            }
            GameAction::Crafting => self.crafting = Some(0),
            GameAction::Building => self.building = Some(0),
            GameAction::Haul => self.hauling = Some(HaulView::default()),
            GameAction::Character => self.character = true,
            _ => self.open_wear(),
        }
    }

    /// Opens the wear screen on the first thing you could put on (see
    /// [`ui::first_wear_entry`]).
    fn open_wear(&mut self) {
        if let Screen::Playing(world) = &self.screen {
            self.wearing = Some(ui::first_wear_entry(world));
        }
    }

    /// Moves the wear screen's highlight, puts on or takes off the
    /// highlighted thing, or closes the screen, which stays open after
    /// dressing so you can do more.
    fn on_wear(&mut self, action: ListAction) {
        let (Screen::Playing(world), Some(selected)) = (&self.screen, self.wearing) else {
            return;
        };
        let entries = ui::wear_entries(world);
        let last = entries.len().saturating_sub(1);
        match action {
            ListAction::Close => self.wearing = None,
            ListAction::Up => self.wearing = Some(selected.saturating_sub(1)),
            ListAction::Down => self.wearing = Some((selected + 1).min(last)),
            ListAction::Choose => match entries.get(selected) {
                Some(&dress) => self.dress(dress),
                None => self.push_log("You have nothing to put on or take off.".into()),
            },
        }
    }

    /// Puts something on or takes it off, keeping the wear screen's
    /// highlight on its list.
    fn dress(&mut self, dress: Dress) {
        self.apply(Command::Dress(dress));
        if let (Screen::Playing(world), Some(selected)) = (&self.screen, self.wearing) {
            let last = ui::wear_entries(world).len().saturating_sub(1);
            self.wearing = Some(selected.min(last));
        }
    }

    /// Moves the crafting highlight, makes the highlighted craft, or
    /// closes the screen. The screen stays open after making something, so
    /// you can make another.
    fn on_crafting(&mut self, action: ListAction) {
        if let Some(choosing) = self.choosing {
            self.on_choosing(choosing, action);
            return;
        }
        let (Screen::Playing(world), Some(selected)) = (&self.screen, self.crafting) else {
            return;
        };
        let known = world.known_crafts();
        let last = known.len().saturating_sub(1);
        match action {
            ListAction::Close => self.crafting = None,
            ListAction::Up => self.crafting = Some(selected.saturating_sub(1)),
            ListAction::Down => self.crafting = Some((selected + 1).min(last)),
            ListAction::Choose => match known.get(selected) {
                Some(&craft) => {
                    let next = choose::start(world, Making::Craft(craft));
                    self.on_next(next);
                }
                None => self.push_log("You don't know how to make anything yet.".into()),
            },
        }
    }

    /// A key while the crafting screen asks what to make something from
    /// (decision D84): choose an answer, go back to the list, or answer.
    fn on_choosing(&mut self, choosing: Choosing, action: ListAction) {
        let Screen::Playing(world) = &self.screen else {
            return;
        };
        let last = choose::options(world, choosing).len().saturating_sub(1);
        let at = |selected| {
            Some(Choosing {
                selected,
                ..choosing
            })
        };
        match action {
            ListAction::Close => self.choosing = None,
            ListAction::Up => self.choosing = at(choosing.selected.saturating_sub(1)),
            ListAction::Down => self.choosing = at((choosing.selected + 1).min(last)),
            ListAction::Choose => {
                let next = choose::answer(world, choosing);
                self.on_next(next);
            }
        }
    }

    /// Asks the next question about what to make or build something
    /// from, or goes ahead: makes the craft, back on the crafting list, or
    /// asks which way to build the construction.
    fn on_next(&mut self, next: Next) {
        let Next::Done(making, picks) = next else {
            if let Next::Ask(choosing) = next {
                self.choosing = Some(choosing);
            }
            return;
        };
        self.choosing = None;
        match making {
            Making::Craft(craft) => self.apply(Command::CraftWith { craft, picks }),
            Making::Build(number) => self.ask_build_direction(number, picks),
        }
    }

    /// Moves the build screen's highlight, closes it, or chooses the
    /// highlighted construction. Choosing one that can't be built anywhere
    /// says why; otherwise the screen closes, so the map shows, and the
    /// game asks which way to build it.
    fn on_building(&mut self, action: ListAction) {
        if let Some(choosing) = self.choosing {
            self.on_choosing(choosing, action);
            return;
        }
        let (Screen::Playing(world), Some(selected)) = (&self.screen, self.building) else {
            return;
        };
        let known = world.known_constructions();
        let last = known.len().saturating_sub(1);
        match action {
            ListAction::Close => self.building = None,
            ListAction::Up => self.building = Some(selected.saturating_sub(1)),
            ListAction::Down => self.building = Some((selected + 1).min(last)),
            ListAction::Choose => match known.get(selected) {
                Some(&number) => self.begin_building(number),
                None => self.push_log("You don't know how to build anything yet.".into()),
            },
        }
    }

    /// Asks which way to build construction number `number`, unless
    /// something stops it wherever it goes; then the log says what.
    fn begin_building(&mut self, number: u16) {
        let Screen::Playing(world) = &self.screen else {
            return;
        };
        let event = world
            .build_blocked(number)
            .map(|blocked| nighthawk_sim::Event::CannotBuild {
                construction: number,
                blocked,
            });
        if let Some(line) = event.and_then(|e| text::describe_in(world, e)) {
            self.push_log(line);
            return;
        }
        // What to build it from first, if there's a choice (D84).
        let next = choose::start(world, Making::Build(number));
        self.on_next(next);
    }

    /// Asks which way to build construction number `number`, from `picks`.
    fn ask_build_direction(&mut self, number: u16, picks: Picks) {
        let Screen::Playing(world) = &self.screen else {
            return;
        };
        let name = text::construction_name(world, number);
        self.building = None;
        self.asking_direction = Some(Asking::Build(number, picks));
        self.push_log(format!(
            "Build the {name} which way? (a direction key; anything else cancels)"
        ));
    }

    /// A key on the inventory screen: for the pocket chooser while it's
    /// up, else for the list or the closer look.
    fn on_inventory_key(&mut self, key: KeyEvent) {
        if matches!(self.inventory_mode, InventoryMode::Moving { .. }) {
            if let Some(action) = keys::pocket_action(key) {
                self.on_pocket_choice(action);
            }
        } else if let Some(action) = keys::inventory_action(key) {
            self.on_inventory(action);
        }
    }

    /// Moves the inventory highlight, opens or closes a closer look, or
    /// does something to the highlighted line (decision D62).
    fn on_inventory(&mut self, action: InventoryAction) {
        let (Screen::Playing(world), Some(selected)) = (&self.screen, self.inventory) else {
            return;
        };
        let entries = ui::inventory_entries(world);
        let last = entries.len().saturating_sub(1);
        match action {
            InventoryAction::Close if self.inventory_mode == InventoryMode::Examine => {
                self.inventory_mode = InventoryMode::List;
            }
            InventoryAction::Close => self.inventory = None,
            InventoryAction::Up => self.inventory = Some(selected.saturating_sub(1)),
            InventoryAction::Down => self.inventory = Some((selected + 1).min(last)),
            InventoryAction::Examine if !entries.is_empty() => {
                self.inventory_mode = InventoryMode::Examine;
            }
            _ => match entries.get(selected) {
                Some(&entry) => self.act_on(entry, action),
                None => self.push_log("You have nothing on or with you.".into()),
            },
        }
    }

    /// Does `action` to the inventory line `entry`, then shows the list
    /// again, keeping the highlight on it as it changes.
    fn act_on(&mut self, entry: InvEntry, action: InventoryAction) {
        self.inventory_mode = InventoryMode::List;
        match (entry, action) {
            (InvEntry::Worn(i), InventoryAction::Dress) => {
                self.apply(Command::Dress(Dress::TakeOff(i)));
            }
            (InvEntry::Worn(i), InventoryAction::Power(act)) if self.worn_has_slot(i) => {
                self.apply(Command::Power {
                    item: Gear::Worn(i),
                    act,
                });
            }
            (InvEntry::Worn(_), _) => {
                self.push_log("You're wearing that. Take it off first (W).".into());
            }
            (InvEntry::Carried(path), action) => self.act_on_carried(path, action),
        }
        self.keep_highlight_on_list();
    }

    /// Equipment with a cell or canister slot can be operated while worn.
    fn worn_has_slot(&self, i: usize) -> bool {
        let Screen::Playing(world) = &self.screen else {
            return false;
        };
        let worn = world.worn().get(i);
        worn.is_some_and(|w| {
            world.item_types()[usize::from(w.kind)]
                .slot_takes()
                .is_some()
        })
    }

    /// Does `action` to the carried item at `path`. `on_inventory` handles
    /// the rest first, so the last arm is moving it to another pocket.
    fn act_on_carried(&mut self, path: ItemPath, action: InventoryAction) {
        match action {
            InventoryAction::Drop => self.apply(Command::Drop(path)),
            InventoryAction::PutAway => {
                if let Screen::Playing(world) = &self.screen {
                    let containers = world.containers_in_reach();
                    self.begin_put_away(path, &containers);
                }
            }
            InventoryAction::Power(act) => self.apply(Command::Power {
                item: Gear::Carried(path),
                act,
            }),
            InventoryAction::Dress => {
                self.apply(Command::Dress(Dress::PutOn(ItemAt::Carried(path))));
            }
            _ => {
                self.inventory_mode = InventoryMode::Moving {
                    item: path,
                    chosen: 0,
                };
            }
        }
    }

    /// Moves the pocket chooser's highlight, moves the item into the
    /// highlighted pocket, or goes back to the list.
    fn on_pocket_choice(&mut self, action: ListAction) {
        let (Screen::Playing(world), InventoryMode::Moving { item: path, chosen }) =
            (&self.screen, self.inventory_mode)
        else {
            return;
        };
        let pockets = ui::pockets_to_move_to(world, path);
        let last = pockets.len().saturating_sub(1);
        let moving = |chosen| InventoryMode::Moving { item: path, chosen };
        match action {
            ListAction::Close => self.inventory_mode = InventoryMode::List,
            ListAction::Up => self.inventory_mode = moving(chosen.saturating_sub(1)),
            ListAction::Down => self.inventory_mode = moving((chosen + 1).min(last)),
            ListAction::Choose => {
                self.inventory_mode = InventoryMode::List;
                if let Some(&(worn, pocket)) = pockets.get(chosen) {
                    let into = Place::Pocket { worn, pocket };
                    self.apply(Command::Store { item: path, into });
                }
            }
        }
    }

    /// Moves the inventory highlight up onto the list, if it has shrunk
    /// under it.
    fn keep_highlight_on_list(&mut self) {
        if let (Screen::Playing(world), Some(selected)) = (&self.screen, self.inventory) {
            let last = ui::inventory_entries(world).len().saturating_sub(1);
            self.inventory = Some(selected.min(last));
        }
    }

    /// Puts the carried item at `path` into the only one of `containers`
    /// (those within reach), or, with more than one, asks which way.
    fn begin_put_away(&mut self, path: ItemPath, containers: &[Pos]) {
        // A slice pattern matches on the list's length: none, exactly one
        // (named `into`), or anything else.
        match *containers {
            [] => self.push_log("There's nothing within reach to put things in.".into()),
            [into] => self.put_away(path, into),
            _ => {
                self.asking_direction = Some(Asking::PutAway(path));
                self.push_log("Put it in which? (a direction key; anything else cancels)".into());
            }
        }
    }

    /// Puts the carried item at `path` into the furniture at `into`, and
    /// keeps the inventory highlight on the list as it shrinks.
    fn put_away(&mut self, path: ItemPath, into: Pos) {
        let into = Place::Furniture(into);
        self.apply(Command::Store { item: path, into });
        self.keep_highlight_on_list();
    }

    /// Puts the cursor up on the player, for looking or interacting.
    fn raise_cursor(&mut self, mode: CursorMode) {
        if let Screen::Playing(world) = &self.screen {
            self.cursor = Some(Cursor {
                at: world.player(),
                mode,
            });
        }
    }

    /// Moves the cursor (staying on the map), puts it away, or chooses an
    /// action in the interact menu.
    fn on_cursor(&mut self, action: CursorAction) {
        let (Screen::Playing(world), Some(cursor)) = (&self.screen, self.cursor) else {
            return;
        };
        match action {
            CursorAction::Stop => self.cursor = None,
            CursorAction::Move(dir) => {
                let next = cursor.at.step(dir);
                if world.map().in_bounds(next) {
                    self.cursor = Some(Cursor { at: next, ..cursor });
                }
            }
            CursorAction::Do(_) | CursorAction::DoFirst if cursor.mode == CursorMode::Look => {}
            CursorAction::Do(chosen) => self.choose_action(cursor.at, Some(chosen)),
            CursorAction::DoFirst => self.choose_action(cursor.at, None),
        }
    }

    /// Does `chosen` (or, for `None`, the first action that can be done)
    /// to the tile at `at`, and puts the cursor away. If it can't be done,
    /// says why and leaves the cursor up, so you can pick something else.
    fn choose_action(&mut self, at: Pos, chosen: Option<u16>) {
        let Screen::Playing(world) = &self.screen else {
            return;
        };
        let options = options_at(world, at);
        let pick = match chosen {
            Some(action) => options.iter().find(|o| o.action == action),
            None => options
                .iter()
                .find(|o| o.blocked.is_none())
                .or(options.first()),
        };
        // Work out what to say first: `world` borrows `self`, and logging
        // needs to change `self`, so the borrow has to end before logging.
        let refusal = match pick {
            None if !world.is_visible(at) => {
                Some(text::blocked_text(Blocked::CantSee, 0, Some(world)))
            }
            None => Some("There's nothing to do with that here.".to_string()),
            Some(&ActionOption {
                action,
                blocked: Some(blocked),
            }) => Some(text::blocked_text(blocked, action, Some(world))),
            Some(_) => None,
        };
        match (refusal, pick) {
            (Some(line), _) => self.push_log(line),
            (None, Some(&ActionOption { action, .. })) => {
                self.cursor = None;
                self.apply(Command::Interact { at, action });
            }
            (None, None) => {}
        }
    }

    /// Shows `overlay`, or hides it if it's already showing. Asking for a
    /// different overlay swaps to it.
    fn toggle_overlay(&mut self, overlay: Overlay) {
        self.overlay = if self.overlay == Some(overlay) {
            None
        } else {
            Some(overlay)
        };
    }

    /// The key after a question that wants a direction: it does the
    /// action to the tile that way (`c` then `l` closes the door to the
    /// east), or puts the item in the container that way; any other key
    /// cancels, costing nothing.
    fn answer_direction(&mut self, key: KeyEvent, asking: Asking) {
        self.asking_direction = None;
        let at = match (&self.screen, keys::direction(key)) {
            (Screen::Playing(world), Some(dir)) => world.player().step(dir),
            _ => {
                self.push_log("Never mind.".into());
                return;
            }
        };
        match asking {
            Asking::Action(action) => self.apply(Command::Interact { at, action }),
            Asking::PutAway(item) => self.put_away(item, at),
            Asking::Build(construction, picks) => self.apply(Command::BuildWith {
                construction,
                at,
                picks,
            }),
        }
    }

    fn choose(&mut self, item: MenuItem) {
        match item {
            MenuItem::NewGame => self.start_new_game((self.new_seed)()),
            MenuItem::Continue => self.continue_game(),
            MenuItem::Edit => self.open_editor(),
            MenuItem::Quit => self.quit = true,
        }
    }

    fn start_new_game(&mut self, seed: u64) {
        self.begin_game(self.start_map.clone(), seed);
    }

    /// Starts a game on `map` with `seed`.
    fn begin_game(&mut self, map: LoadedMap, seed: u64) {
        // The map's own opening lines (D66) follow the seed.
        let seed_line = format!("Seed {seed}. Run with --seed {seed} to replay this ship.");
        self.log = std::iter::once(seed_line)
            .chain(map.intro.iter().cloned())
            .collect();
        self.warn_if_unsaved();
        self.screen = Screen::Playing(Box::new(World::new(map, seed)));
    }

    /// Ctrl-C in a game: save and close the program, or end a play-test
    /// and go back to the editor, so unsaved edits are never lost.
    fn exit_game(&mut self) {
        match self.play_test {
            Some(_) => self.show_title(None),
            None => self.quit = self.save_game(),
        }
    }

    /// Loads the save. If that fails, stays on the title menu and says why,
    /// so a damaged save never stops you from starting a new game.
    fn continue_game(&mut self) {
        let loaded = match &self.slot {
            None => Err("This machine has no save folder.".to_string()),
            Some(slot) => slot.load().map_err(|e| format!("Could not load: {e}")),
        };
        match loaded {
            Ok(Some(world)) => {
                self.log = vec![format!(
                    "Game loaded: {}, seed {}. The ship is as you left it.",
                    world.now(),
                    world.seed()
                )];
                self.screen = Screen::Playing(Box::new(world));
            }
            Ok(None) => self.show_title(Some("There's no saved game yet.".into())),
            Err(message) => self.show_title(Some(message)),
        }
    }

    fn show_title(&mut self, message: Option<String>) {
        self.help = None;
        self.cursor = None;
        self.inventory = None;
        self.crafting = None;
        self.building = None;
        self.wearing = None;
        self.inventory_mode = InventoryMode::List;
        // A play-test ends back in the editor, not on the menu.
        if let Some(mut editor) = self.play_test.take() {
            editor.message = "Back from the play-test.".into();
            self.screen = Screen::Editing(editor);
            return;
        }
        let can_continue = self.slot.as_ref().is_some_and(SaveSlot::exists);
        self.screen = Screen::Title(TitleMenu::new(can_continue).with_message(message));
    }

    fn warn_if_unsaved(&mut self) {
        if self.slot.is_none() && self.play_test.is_none() {
            self.push_log(
                "No save folder found (set NIGHTHAWK_SAVE_DIR): this game won't be saved.".into(),
            );
        }
    }

    fn apply(&mut self, command: Command) {
        let Screen::Playing(world) = &mut self.screen else {
            return;
        };
        // Keep only the events worth a log line, then log them.
        let events = world.apply(command);
        let lines: Vec<String> = events
            .into_iter()
            .filter_map(|event| text::describe_in(world, event))
            .collect();
        for line in lines {
            self.push_log(line);
        }
        self.close_screens_if_blacked_out();
    }

    /// Blacked out, nothing else stays open: the box asking to wake up or
    /// quit takes over (decision D63), its first option highlighted.
    fn close_screens_if_blacked_out(&mut self) {
        if let Screen::Playing(world) = &self.screen
            && !world.is_conscious()
        {
            self.inventory = None;
            self.inventory_mode = InventoryMode::List;
            self.crafting = None;
            self.building = None;
            self.wearing = None;
            self.hauling = None;
            self.character = false;
            self.choosing = None;
            self.cursor = None;
            self.asking_direction = None;
            self.blackout = 0;
        }
    }

    /// Moves the blacked-out box's highlight, wakes up beside your stasis
    /// chamber, or saves and goes back to the title menu.
    fn on_blackout(&mut self, action: BlackoutAction) {
        let Screen::Playing(world) = &self.screen else {
            return;
        };
        let options = ui::blackout_options(world);
        let last = options.len().saturating_sub(1);
        let chosen = match action {
            BlackoutAction::Up => {
                self.blackout = self.blackout.saturating_sub(1);
                return;
            }
            BlackoutAction::Down => {
                self.blackout = (self.blackout + 1).min(last);
                return;
            }
            BlackoutAction::Choose => options.get(self.blackout).copied(),
            BlackoutAction::Wake => options
                .first()
                .copied()
                .filter(|&o| o == BlackoutOption::WakeUp),
            BlackoutAction::Quit => Some(BlackoutOption::Quit),
        };
        match chosen {
            Some(BlackoutOption::WakeUp) => self.apply(Command::WakeUp),
            Some(BlackoutOption::Quit) => self.quit_to_title(),
            None => {}
        }
    }

    /// Saves, then goes back to the title menu; if the save fails, stays
    /// in the game (the log says why).
    fn quit_to_title(&mut self) {
        if self.save_game() {
            self.show_title(None);
        }
    }

    /// Saves the current game and logs the result. Returns `false` only if a
    /// save was attempted and failed; with no game or no save folder there's
    /// nothing to do, which counts as success.
    fn save_game(&mut self) -> bool {
        if self.play_test.is_some() {
            self.push_log("A play-test isn't saved.".into());
            return true;
        }
        let (Screen::Playing(world), Some(slot)) = (&self.screen, &self.slot) else {
            return true;
        };
        // Build the message first: `slot` borrows `self`, and `push_log`
        // needs to change `self`, so the borrow has to end before logging.
        let result = match slot.save(world) {
            Ok(()) => Ok(format!("Game saved to {}.", slot.path().display())),
            Err(e) => Err(format!("Could not save: {e}")),
        };
        match result {
            Ok(line) => {
                self.push_log(line);
                true
            }
            Err(line) => {
                self.push_log(line);
                self.push_log("Press Q to leave without saving.".into());
                false
            }
        }
    }

    /// Adds a line to the log. The same line twice in a row becomes one
    /// line with a count ("You wait. (×3)"), so picking up four pieces of
    /// scrap doesn't push everything else off the screen.
    pub fn push_log(&mut self, line: String) {
        if let Some(last) = self.log.last_mut()
            && let Some(times) = repeats(last, &line)
        {
            *last = format!("{line} (×{})", times + 1);
            return;
        }
        self.log.push(line);
        if self.log.len() > LOG_LIMIT {
            self.log.remove(0);
        }
    }
}

/// How many times `line` is already said by the log line `last`: 1 if
/// they're the same, `n` if `last` is `line` followed by " (×n)", and
/// `None` if `last` is something else.
fn repeats(last: &str, line: &str) -> Option<u32> {
    if last == line {
        return Some(1);
    }
    let count = last
        .strip_prefix(line)?
        .strip_prefix(" (×")?
        .strip_suffix(')')?;
    count.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::load_start_map;
    use crate::keys::GameAction::{Exit, Save, Sim, ToTitle, ToTitleWithoutSaving};
    use nighthawk_sim::{Dir, Sound};

    const CLOCK_SEED: u64 = 1234;

    fn fixed_seed() -> u64 {
        CLOCK_SEED
    }

    /// An app with a save slot in a fresh temporary folder. Keep the
    /// returned `TempDir` alive: the folder is deleted when it's dropped.
    fn new_app(seed: Option<u64>) -> (App, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(
            load_start_map(Some("aft_ring")).unwrap(),
            crate::skin::Skin::shipped().clone(),
            Some(SaveSlot::in_dir(dir.path())),
            seed,
            fixed_seed,
        );
        (app, dir)
    }

    fn menu(app: &App) -> &TitleMenu {
        match &app.screen {
            Screen::Title(menu) => menu,
            _ => panic!("expected the title menu"),
        }
    }

    /// The game being played, if any.
    fn current_world(app: &App) -> Option<&World> {
        match &app.screen {
            Screen::Playing(world) => Some(world),
            Screen::Title(_) | Screen::Editing(_) => None,
        }
    }

    fn world(app: &App) -> &World {
        current_world(app).expect("expected a game in progress")
    }

    fn last_log(app: &App) -> &str {
        app.log.last().map(String::as_str).unwrap_or("")
    }

    /// The newest log line that isn't a ship noise: what the player did.
    fn last_said(app: &App) -> &str {
        let said = app.log.iter().rev().find(|l| !is_ambient_line(l));
        said.map_or("", String::as_str)
    }

    /// Whether `line` is a ship noise, counted ("… (×2)") or not.
    fn is_ambient_line(line: &str) -> bool {
        Sound::ALL
            .iter()
            .any(|&s| line.starts_with(text::sound_text(s)))
    }

    // --- Opening the app -------------------------------------------------

    #[test]
    fn without_a_seed_the_app_opens_on_the_title_menu() {
        let (app, _dir) = new_app(None);
        assert_eq!(menu(&app).selected(), MenuItem::NewGame);
        assert!(!menu(&app).can_continue(), "nothing saved yet");
    }

    #[test]
    fn with_a_seed_the_app_goes_straight_into_that_game() {
        let (app, _dir) = new_app(Some(42));
        assert_eq!(world(&app).seed(), 42);
        assert_eq!(
            app.log[0],
            "Seed 42. Run with --seed 42 to replay this ship."
        );
    }

    // --- The title menu ---------------------------------------------------

    #[test]
    fn new_game_starts_on_a_fresh_seed() {
        let (mut app, _dir) = new_app(None);
        app.on_title(TitleAction::Choose);
        assert_eq!(world(&app).seconds(), 0);
        assert_eq!(world(&app).seed(), CLOCK_SEED);
        // The log opens with the seed, then the map's own lines (D66).
        assert!(app.log[0].starts_with("Seed "));
        assert_eq!(app.log[1..], app.start_map.intro[..]);
        for line in &app.start_map.intro {
            assert!(line.chars().count() <= 78, "fits the log: {line}");
        }
        assert!(
            app.log
                .iter()
                .any(|line| line.starts_with("Emergency power offline.")),
            "{:?}",
            app.log
        );
    }

    #[test]
    fn hotkeys_pick_items_directly() {
        let (mut app, _dir) = new_app(None);
        app.on_title(TitleAction::Pick(MenuItem::NewGame));
        assert!(current_world(&app).is_some());

        let (mut app, _dir) = new_app(None);
        app.on_title(TitleAction::Pick(MenuItem::Quit));
        assert!(app.quit);
    }

    #[test]
    fn a_greyed_out_continue_hotkey_does_nothing() {
        let (mut app, _dir) = new_app(None);
        app.on_title(TitleAction::Pick(MenuItem::Continue));
        assert!(current_world(&app).is_none());
        assert_eq!(menu(&app).message(), None);
    }

    #[test]
    fn up_down_and_exit_work_on_the_menu() {
        let (mut app, _dir) = new_app(None);
        app.on_title(TitleAction::Down);
        assert_eq!(menu(&app).selected(), MenuItem::Edit, "Continue is skipped");
        app.on_title(TitleAction::Up);
        assert_eq!(menu(&app).selected(), MenuItem::NewGame);
        app.on_title(TitleAction::Exit);
        assert!(app.quit);
    }

    // --- Saving, leaving and coming back ------------------------------------

    #[test]
    fn q_saves_and_returns_to_a_menu_that_offers_continue() {
        let (mut app, _dir) = new_app(Some(7));
        app.on_game(Sim(Command::Move(Dir::East)));
        let played = world(&app).clone();

        app.on_game(ToTitle);

        assert_eq!(menu(&app).selected(), MenuItem::Continue);
        app.on_title(TitleAction::Choose);
        assert_eq!(world(&app), &played, "Continue brings back the same game");
        assert_eq!(
            app.log[0],
            "Game loaded: 25 Nov 2631 08:42:03, seed 7. The ship is as you left it."
        );
    }

    #[test]
    fn capital_q_leaves_without_saving() {
        let (mut app, dir) = new_app(Some(7));
        app.on_game(Sim(Command::Wait));
        app.on_game(ToTitleWithoutSaving);
        assert!(!SaveSlot::in_dir(dir.path()).exists());
        assert!(!menu(&app).can_continue());
    }

    #[test]
    fn capital_s_saves_and_keeps_playing() {
        let (mut app, dir) = new_app(Some(7));
        app.on_game(Sim(Command::Wait));

        app.on_game(Save);

        assert!(current_world(&app).is_some());
        assert!(
            last_log(&app).starts_with("Game saved to "),
            "{}",
            last_log(&app)
        );
        assert!(last_log(&app).ends_with("save.json."));
        let saved = SaveSlot::in_dir(dir.path()).load().unwrap().unwrap();
        assert_eq!(&saved, world(&app));
    }

    #[test]
    fn ctrl_c_saves_and_closes_the_program() {
        let (mut app, dir) = new_app(Some(7));
        app.on_game(Sim(Command::Wait));
        app.on_game(Exit);
        assert!(app.quit);
        assert!(SaveSlot::in_dir(dir.path()).exists());
    }

    #[test]
    fn a_failed_save_keeps_you_in_the_game_and_explains() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("file_not_folder");
        std::fs::write(&blocker, "").unwrap();
        let slot = SaveSlot::in_dir(&blocker);
        let mut app = App::new(
            load_start_map(Some("aft_ring")).unwrap(),
            crate::skin::Skin::shipped().clone(),
            Some(slot),
            Some(7),
            fixed_seed,
        );

        app.on_game(ToTitle);
        assert!(
            current_world(&app).is_some(),
            "must not leave when the save failed"
        );
        assert!(app.log.iter().any(|l| l.starts_with("Could not save:")));
        assert_eq!(last_log(&app), "Press Q to leave without saving.");

        app.on_game(Exit);
        assert!(!app.quit, "Ctrl-C also refuses to lose the game silently");

        app.on_game(ToTitleWithoutSaving);
        assert!(current_world(&app).is_none());
    }

    #[test]
    fn a_damaged_save_is_reported_on_the_menu_and_new_game_still_works() {
        let (mut app, dir) = new_app(None);
        std::fs::write(SaveSlot::in_dir(dir.path()).path(), "{ broken").unwrap();
        app.on_game(ToTitleWithoutSaving); // refresh the menu: a save file now exists

        app.on_title(TitleAction::Pick(MenuItem::Continue));

        let message = menu(&app).message().unwrap();
        assert!(
            message.starts_with("Could not load:") && message.contains("damaged"),
            "{message}"
        );
        app.on_title(TitleAction::Pick(MenuItem::NewGame));
        assert_eq!(world(&app).seconds(), 0);
    }

    #[test]
    fn a_save_that_disappears_is_reported_on_the_menu() {
        let (mut app, dir) = new_app(Some(7));
        app.on_game(ToTitle); // saves
        std::fs::remove_file(SaveSlot::in_dir(dir.path()).path()).unwrap();

        app.on_title(TitleAction::Pick(MenuItem::Continue));

        assert_eq!(menu(&app).message(), Some("There's no saved game yet."));
    }

    #[test]
    fn without_a_save_folder_you_can_still_play_and_leave() {
        let mut app = App::new(
            load_start_map(Some("aft_ring")).unwrap(),
            crate::skin::Skin::shipped().clone(),
            None,
            None,
            fixed_seed,
        );
        assert!(!menu(&app).can_continue());
        app.on_title(TitleAction::Choose);
        assert!(app.log.iter().any(|l| l.contains("won't be saved")));
        app.on_game(ToTitle);
        assert!(current_world(&app).is_none());
        app.on_title(TitleAction::Pick(MenuItem::Quit));
        assert!(app.quit);
    }

    #[test]
    fn continue_without_a_save_folder_explains() {
        // Can't normally be reached (Continue is greyed out), but `choose`
        // must still handle it.
        let mut app = App::new(
            load_start_map(Some("aft_ring")).unwrap(),
            crate::skin::Skin::shipped().clone(),
            None,
            None,
            fixed_seed,
        );
        app.choose(MenuItem::Continue);
        assert_eq!(
            menu(&app).message(),
            Some("This machine has no save folder.")
        );
    }

    // --- Playing --------------------------------------------------------------

    #[test]
    fn waiting_reaches_the_world_and_the_log() {
        let (mut app, _dir) = new_app(Some(7));
        let log_len = app.log.len();

        app.on_game(Sim(Command::Wait));

        assert_eq!(world(&app).seconds(), nighthawk_sim::WAIT_SECONDS);
        // "You wait." comes first; an ambient sound may follow it.
        assert_eq!(app.log[log_len], "You wait.");
        assert!(app.log[log_len + 1..].iter().all(|l| is_ambient_line(l)));
    }

    #[test]
    fn plain_steps_only_log_ambient_sounds() {
        let (mut app, _dir) = new_app(Some(7));
        let log_len = app.log.len();
        for _ in 0..3 {
            app.on_game(Sim(Command::Move(Dir::East)));
        }
        assert_eq!(world(&app).seconds(), 3 * nighthawk_sim::STEP_SECONDS);
        assert!(app.log[log_len..].iter().all(|l| is_ambient_line(l)));
    }

    #[test]
    fn a_new_game_gets_a_fresh_log() {
        let (mut app, _dir) = new_app(Some(7));
        app.on_game(Sim(Command::Wait));
        app.on_game(ToTitleWithoutSaving);
        app.on_title(TitleAction::Pick(MenuItem::NewGame));
        assert_eq!(app.log.len(), 3);
        assert!(app.log[0].starts_with("Seed 1234."));
    }

    #[test]
    fn log_keeps_only_the_newest_lines() {
        let (mut app, _dir) = new_app(Some(7));
        for i in 0..LOG_LIMIT + 10 {
            app.push_log(format!("line {i}"));
        }
        assert_eq!(app.log.len(), LOG_LIMIT);
        assert_eq!(last_log(&app), "line 109");
    }

    #[test]
    fn keys_reach_the_right_screen() {
        use ratatui::crossterm::event::{KeyCode, KeyModifiers};
        let press = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        let (mut app, _dir) = new_app(None);

        app.handle_key(press('n')); // title: New game
        assert!(current_world(&app).is_some());
        app.handle_key(press('.')); // game: wait
        assert_eq!(world(&app).seconds(), nighthawk_sim::WAIT_SECONDS);
        app.handle_key(press('Q')); // game: leave without saving
        app.handle_key(press('q')); // title: quit
        assert!(app.quit);
    }

    #[test]
    fn actions_meant_for_the_other_screen_are_ignored() {
        let (mut app, _dir) = new_app(None);
        app.on_game(Sim(Command::Wait)); // on the title: nothing to move
        assert!(current_world(&app).is_none());

        let (mut app, _dir) = new_app(Some(7));
        app.on_title(TitleAction::Exit); // in a game: not a menu
        assert!(!app.quit);
    }

    // --- Closing doors (the "which way?" prompt) ------------------------------

    use ratatui::crossterm::event::{KeyCode, KeyEventKind, KeyEventState, KeyModifiers};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    /// A game on the real map, standing just north of the crew deck's
    /// south-east door at (27, 7), with that door open.
    fn beside_an_open_door() -> (App, tempfile::TempDir) {
        let (mut app, dir) = new_app(Some(7));
        let route = std::iter::repeat_n('k', 5)
            .chain(std::iter::repeat_n('l', 23))
            .chain(['>', 'j', 'j', 'j', 'j', 'j']); // > climbs; the last j opens the door
        for c in route {
            app.handle_key(key(KeyCode::Char(c)));
        }
        let world = world(&app);
        assert_eq!(world.player(), nighthawk_sim::Pos::new(33, 6, 1));
        assert_eq!(
            world.structure_at(DOOR).map(|s| s.id.as_str()),
            Some("door_open")
        );
        (app, dir)
    }

    const DOOR: nighthawk_sim::Pos = nighthawk_sim::Pos::new(33, 7, 1);

    #[test]
    fn c_then_a_direction_closes_the_door() {
        let (mut app, _dir) = beside_an_open_door();
        let before = world(&app).seconds();

        app.handle_key(key(KeyCode::Char('c')));
        assert!(last_log(&app).starts_with("Close which way?"));
        app.handle_key(key(KeyCode::Char('j')));

        assert_eq!(
            world(&app).structure_at(DOOR).map(|s| s.id.as_str()),
            Some("door")
        );
        // The shipped close action takes 2 seconds.
        assert_eq!(world(&app).seconds(), before + 2);
        assert!(app.log.iter().any(|l| l == "You close the door."));
    }

    #[test]
    fn any_other_key_cancels_closing() {
        let (mut app, _dir) = beside_an_open_door();
        let before = world(&app).seconds();
        app.handle_key(key(KeyCode::Char('c')));
        app.handle_key(key(KeyCode::Char('x')));
        assert_eq!(last_log(&app), "Never mind.");
        assert_eq!(world(&app).seconds(), before);
        assert_eq!(
            world(&app).structure_at(DOOR).map(|s| s.id.as_str()),
            Some("door_open")
        );

        // And the prompt is over: the next key is an ordinary key again.
        app.handle_key(key(KeyCode::Char('.')));
        assert_eq!(world(&app).seconds(), before + nighthawk_sim::WAIT_SECONDS);
    }

    #[test]
    fn a_key_release_does_not_answer_the_prompt() {
        let (mut app, _dir) = beside_an_open_door();
        app.handle_key(key(KeyCode::Char('c')));
        let release = KeyEvent {
            code: KeyCode::Char('c'),
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Release,
            state: KeyEventState::NONE,
        };
        app.handle_key(release);
        app.handle_key(key(KeyCode::Char('j')));
        assert_eq!(
            world(&app).structure_at(DOOR).map(|s| s.id.as_str()),
            Some("door")
        );
    }

    #[test]
    fn a_toggles_the_air_overlay_without_spending_any_time() {
        let (mut app, _dir) = new_app(Some(7));
        assert_eq!(app.overlay, None);
        app.handle_key(key(KeyCode::Char('a')));
        assert_eq!(app.overlay, Some(Overlay::Air));
        app.handle_key(key(KeyCode::Char('a')));
        assert_eq!(app.overlay, None);
        assert_eq!(world(&app).seconds(), 0);
    }

    #[test]
    fn t_shows_the_heat_overlay_and_swaps_with_air() {
        let (mut app, _dir) = new_app(Some(7));
        app.handle_key(key(KeyCode::Char('t')));
        assert_eq!(app.overlay, Some(Overlay::Heat));
        app.handle_key(key(KeyCode::Char('a')));
        assert_eq!(app.overlay, Some(Overlay::Air), "swapped, not stacked");
        app.handle_key(key(KeyCode::Char('t')));
        app.handle_key(key(KeyCode::Char('t')));
        assert_eq!(app.overlay, None);
        app.handle_key(key(KeyCode::Char('P')));
        assert_eq!(app.overlay, Some(Overlay::Power), "and so does power");
        assert_eq!(world(&app).seconds(), 0);
    }

    // --- Blacking out ---------------------------------------------------------

    /// An app on a deck with no air, wearing a jumpsuit, two steps from
    /// your stasis chamber (`pod`) or with none, and already blacked out:
    /// with the crafting screen open, to show blacking out closes it.
    fn airless(pod: bool) -> (App, tempfile::TempDir) {
        let rows = if pod {
            ["HHHHHH", "H@.PPH", "HHHHHH"]
        } else {
            ["HHHHHH", "H@...H", "HHHHHH"]
        };
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "jumpsuit" }} ],
                 "legend": {{ "H": "hull_plating", ".": "deck_plating", "@": "deck_plating",
                     "P": {{ "structure": "deck_plating", "furniture": "your_stasis_chamber" }} }},
                 "decks": [ {{ "rows": {rows:?}, "pressure": 0 }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let map = nighthawk_sim::parse_map(&json, &content).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(
            map,
            crate::skin::Skin::shipped().clone(),
            Some(SaveSlot::in_dir(dir.path())),
            Some(1),
            fixed_seed,
        );
        app.crafting = Some(0);
        for _ in 0..50 {
            app.apply(Command::Wait);
        }
        assert!(!world(&app).is_conscious(), "out cold");
        (app, dir)
    }

    #[test]
    fn u_and_r_on_the_worn_rescue_suit_take_its_canister_out_and_put_it_back() {
        let json = r#"{ "id": "t", "name": "T",
            "player_wears": [ { "item": "jumpsuit" },
                              { "item": "rescue_suit", "charge_percent": 100 } ],
            "legend": { "H": "hull_plating", "@": "deck_plating" },
            "decks": [ { "rows": [ "HHH", "H@H", "HHH" ] } ] }"#;
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let map = nighthawk_sim::parse_map(json, &content).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(
            map,
            crate::skin::Skin::shipped().clone(),
            Some(SaveSlot::in_dir(dir.path())),
            Some(1),
            fixed_seed,
        );
        press_all(&mut app, "ij"); // the inventory, on the suit's line
        press_all(&mut app, "u");
        assert_eq!(
            last_said(&app),
            "You take the canister out of the rescue suit (Polyester)."
        );
        assert_eq!(world(&app).suit_o2(), None);
        let suit_line = ui::inventory_entries(world(&app))
            .iter()
            .position(|&e| e == InvEntry::Worn(1))
            .unwrap();
        app.inventory = Some(suit_line);
        press_all(&mut app, "r");
        assert_eq!(
            last_said(&app),
            "You fit an oxygen canister (8.0 L) into the rescue suit (Polyester)."
        );
        assert_eq!(
            world(&app).suit_o2(),
            Some((8000, 8000)),
            "in air: none used"
        );
    }

    #[test]
    fn blacking_out_opens_a_box_that_takes_every_key_and_wakes_you_by_the_chamber() {
        let (mut app, _dir) = airless(true);
        assert_eq!(
            (app.crafting, app.blackout),
            (None, 0),
            "the box, not crafting"
        );
        let before = world(&app).seconds();
        press_all(&mut app, "l.iCe");
        app.handle_key(key(KeyCode::Esc));
        assert_eq!(world(&app).seconds(), before, "nothing else happens");
        assert_eq!((app.inventory, app.cursor), (None, None));
        press_all(&mut app, "jj");
        assert_eq!(app.blackout, 1, "Quit, the last");
        press_all(&mut app, "k");
        assert_eq!(app.blackout, 0, "Wake up");
        app.handle_key(key(KeyCode::Enter));
        assert!(world(&app).is_conscious());
        assert_eq!(
            world(&app).player(),
            Pos::new(2, 1, 0),
            "beside the chamber"
        );
        assert!(
            last_said(&app).starts_with("You come to beside the stasis chamber"),
            "{}",
            last_said(&app)
        );
        press_all(&mut app, "....");
        assert!(world(&app).is_conscious(), "its air keeps you going");
    }

    #[test]
    fn quitting_while_blacked_out_saves_and_continue_brings_the_box_back() {
        let (mut app, dir) = airless(true);
        press_all(&mut app, "q");
        assert!(current_world(&app).is_none(), "on the title menu");
        assert!(SaveSlot::in_dir(dir.path()).exists(), "saved");
        press_all(&mut app, "c");
        assert!(!world(&app).is_conscious(), "still out cold");
        press_all(&mut app, "w");
        assert!(world(&app).is_conscious(), "w wakes you");
    }

    #[test]
    fn with_nothing_to_revive_you_only_quitting_is_offered() {
        let (mut app, dir) = airless(false);
        press_all(&mut app, "wj");
        assert!(!world(&app).is_conscious(), "w does nothing");
        assert_eq!(app.blackout, 0, "one option");
        app.handle_key(key(KeyCode::Enter));
        assert!(current_world(&app).is_none(), "Enter quits");
        assert!(SaveSlot::in_dir(dir.path()).exists());
        app.on_blackout(BlackoutAction::Up); // no game: ignored
    }

    // --- Look mode ------------------------------------------------------------

    #[test]
    fn capital_v_looks_from_where_you_stand_and_movement_moves_the_cursor() {
        let (mut app, _dir) = new_app(Some(7));
        let start = world(&app).player();
        app.handle_key(key(KeyCode::Char('V')));
        assert_eq!(app.cursor.map(|c| c.at), Some(start));
        app.handle_key(key(KeyCode::Char('l')));
        app.handle_key(key(KeyCode::Char('j')));
        assert_eq!(
            app.cursor.map(|c| c.at),
            Some(Pos::new(start.x + 1, start.y + 1, start.z))
        );
        assert_eq!(world(&app).player(), start, "only the cursor moved");
        assert_eq!(world(&app).seconds(), 0, "looking takes no time");
    }

    #[test]
    fn other_keys_do_nothing_while_looking_and_esc_stops() {
        let (mut app, _dir) = new_app(Some(7));
        app.handle_key(key(KeyCode::Char('V')));
        app.handle_key(key(KeyCode::Char('.')));
        app.handle_key(key(KeyCode::Char('S')));
        assert_eq!(world(&app).seconds(), 0, "no waiting");
        assert!(app.cursor.is_some());
        app.handle_key(key(KeyCode::Esc));
        assert_eq!(app.cursor, None);
        app.handle_key(key(KeyCode::Char('.')));
        assert!(world(&app).seconds() > 0, "keys play normally again");
    }

    #[test]
    fn the_look_cursor_stays_on_the_map() {
        let (mut app, _dir) = new_app(Some(7));
        app.handle_key(key(KeyCode::Char('V')));
        for c in ['h', 'k'] {
            for _ in 0..100 {
                app.handle_key(key(KeyCode::Char(c)));
            }
        }
        assert_eq!(
            app.cursor.map(|c| c.at),
            Some(Pos::new(0, 0, 0)),
            "stopped at the corner"
        );
    }

    #[test]
    fn leaving_the_game_stops_looking() {
        let (mut app, _dir) = new_app(Some(7));
        app.handle_key(key(KeyCode::Char('V')));
        app.show_title(None);
        assert_eq!(app.cursor, None);
        // Looking with no game is ignored rather than crashing.
        app.on_cursor(CursorAction::Move(nighthawk_sim::Dir::East));
        assert_eq!(app.cursor, None);
    }

    // --- Interact menu -----------------------------------------------------------

    /// A new game standing beside a crew-deck door with the hand lamp
    /// from the gear locker, so there's light to see by, but no cutter: at
    /// (22, 6) with the cabin door at (22, 7) just south, and another door
    /// at (22, 4) two tiles north.
    fn by_a_door() -> (App, tempfile::TempDir) {
        let (mut app, dir) = new_app(Some(7));
        // Two steps north-west to (8, 5), beside the gear locker at
        // (7, 4); `e`, the cursor north-west onto it, `t` to take out.
        // Then drop the cutter, the first thing in the inventory, go down
        // past the screwdriver and switch on the lamp.
        press_all(&mut app, "yyeyt");
        press_all(&mut app, "idja");
        app.handle_key(key(KeyCode::Esc));
        let route = std::iter::repeat_n('k', 3)
            .chain(std::iter::repeat_n('l', 25))
            .chain(['>'])
            .chain(std::iter::repeat_n('j', 4))
            .chain(std::iter::repeat_n('h', 11));
        for c in route {
            app.handle_key(key(KeyCode::Char(c)));
        }
        assert_eq!(world(&app).player(), Pos::new(22, 6, 1));
        (app, dir)
    }

    fn press_all(app: &mut App, keys: &str) {
        for c in keys.chars() {
            app.handle_key(key(KeyCode::Char(c)));
        }
    }

    #[test]
    fn e_starts_the_interact_cursor_on_you() {
        let (mut app, _dir) = by_a_door();
        press_all(&mut app, "e");
        let cursor = app.cursor.unwrap();
        assert_eq!(cursor.at, Pos::new(22, 6, 1));
        assert_eq!(cursor.mode, CursorMode::Interact);
    }

    #[test]
    fn choosing_open_opens_the_door_and_puts_the_cursor_away() {
        let (mut app, _dir) = by_a_door();
        let before = world(&app).seconds();
        press_all(&mut app, "ejo");
        let door = Pos::new(22, 7, 1);
        assert_eq!(
            world(&app).structure_at(door).map(|s| s.id.as_str()),
            Some("door_open")
        );
        assert_eq!(app.cursor, None);
        assert!(world(&app).seconds() > before, "opening takes time");
        press_all(&mut app, "ejc");
        assert_eq!(
            world(&app).structure_at(door).map(|s| s.id.as_str()),
            Some("door")
        );
    }

    #[test]
    fn a_blocked_choice_says_why_and_keeps_the_cursor_up() {
        let (mut app, _dir) = by_a_door();
        let before = world(&app).seconds();
        press_all(&mut app, "ejx");
        assert_eq!(last_log(&app), "You need a tool with LASER 1 for that.");
        assert!(app.cursor.is_some());
        press_all(&mut app, "kkko"); // from the south door to the one two tiles north of you
        assert_eq!(
            last_log(&app),
            "That's too far away: you need to be right beside it."
        );
        assert_eq!(world(&app).seconds(), before, "nothing happened");
    }

    #[test]
    fn enter_does_the_first_action_that_can_be_done() {
        let (mut app, _dir) = by_a_door();
        press_all(&mut app, "ej");
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(
            world(&app)
                .structure_at(Pos::new(22, 7, 1))
                .map(|s| s.id.as_str()),
            Some("door_open"),
            "Open, not the blocked Cut"
        );
    }

    #[test]
    fn enter_with_nothing_possible_explains_the_first_option() {
        let (mut app, _dir) = by_a_door();
        press_all(&mut app, "ekk");
        app.handle_key(key(KeyCode::Enter));
        assert!(last_log(&app).starts_with("That's too far away"));
    }

    #[test]
    fn choosing_on_open_floor_or_an_action_not_listed_says_so() {
        let (mut app, _dir) = by_a_door();
        press_all(&mut app, "el");
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(last_log(&app), "There's nothing to do with that here.");
        press_all(&mut app, "hjc"); // the door is shut: no Close on the list
        assert_eq!(
            last_log(&app),
            "There's nothing to do with that here. (×2)",
            "said twice in a row, so counted"
        );
    }

    #[test]
    fn choosing_something_out_of_sight_says_you_cannot_see_it() {
        let (mut app, _dir) = by_a_door();
        press_all(&mut app, "ekkk"); // into the cabin behind the shut door
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(last_log(&app), "You can't see there.");
        assert!(app.cursor.is_some(), "so you can pick something else");
    }

    #[test]
    fn action_keys_do_nothing_in_look_mode() {
        let (mut app, _dir) = by_a_door();
        press_all(&mut app, "Vjo");
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(
            world(&app)
                .structure_at(Pos::new(22, 7, 1))
                .map(|s| s.id.as_str()),
            Some("door")
        );
        assert_eq!(app.cursor.map(|c| c.mode), Some(CursorMode::Look));
    }

    // --- Log ------------------------------------------------------------------

    #[test]
    fn the_same_line_twice_in_a_row_is_counted_not_repeated() {
        let (mut app, _dir) = new_app(Some(7));
        let before = app.log.len();
        for _ in 0..3 {
            app.push_log("You wait.".into());
        }
        assert_eq!(app.log.len(), before + 1);
        assert_eq!(last_log(&app), "You wait. (×3)");
        app.push_log("You open the door.".into());
        app.push_log("You wait.".into());
        assert_eq!(last_log(&app), "You wait.", "only lines in a row count");
    }

    #[test]
    fn repeats_reads_its_own_counts() {
        assert_eq!(repeats("a", "a"), Some(1));
        assert_eq!(repeats("a (×4)", "a"), Some(4));
        assert_eq!(repeats("a (×x)", "a"), None);
        assert_eq!(repeats("b", "a"), None);
        assert_eq!(repeats("a (×4", "a"), None);
    }

    // --- Inventory --------------------------------------------------------------

    /// A new game having taken the cutter, lamp and screwdriver out of the
    /// gear locker at (7, 4), then picked up the four scraps at (9, 9). In
    /// the pockets: cutter, screwdriver; lamp and the four scraps.
    fn carrying_everything() -> (App, tempfile::TempDir) {
        let (mut app, dir) = new_app(Some(7));
        press_all(&mut app, "yyeyt"); // to (8, 5); take out of the locker
        press_all(&mut app, "jjjeng"); // to (8, 8); pick up the scrap at (9, 9)
        assert_eq!(world(&app).carried().len(), 7);
        (app, dir)
    }

    #[test]
    fn i_opens_the_inventory_on_the_first_item_and_takes_no_time() {
        // The lines: the jumpsuit, the seven things in its pockets, then
        // the deck shoes.
        let (mut app, _dir) = carrying_everything();
        let before = world(&app).seconds();
        press_all(&mut app, "i");
        assert_eq!(app.inventory, Some(1), "on the first thing carried");
        press_all(&mut app, "jjjjjjjjjj");
        assert_eq!(app.inventory, Some(8), "stops at the last line, the shoes");
        press_all(&mut app, "kkkkkkkkkk");
        assert_eq!(app.inventory, Some(0), "and at the first, the jumpsuit");
        press_all(&mut app, ".l");
        assert_eq!(world(&app).seconds(), before, "other keys do nothing");
        app.handle_key(key(KeyCode::Esc));
        assert_eq!(app.inventory, None);
    }

    #[test]
    fn d_drops_the_highlighted_item_where_you_stand() {
        let (mut app, _dir) = carrying_everything();
        let here = world(&app).player();
        press_all(&mut app, "ijjjjjjd"); // the last scrap
        assert_eq!(world(&app).carried().len(), 6);
        assert_eq!(world(&app).items_at(here).count(), 1);
        assert_eq!(app.inventory, Some(7), "the line below moves up: the shoes");
        assert_eq!(last_log(&app), "You drop the scrap (Steel).");
        // Up to the first thing carried, and drop the lot from the top.
        press_all(&mut app, "kkkkkkdddddd");
        assert!(world(&app).carried().is_empty());
        press_all(&mut app, "d");
        assert_eq!(
            last_log(&app),
            "You're wearing that. Take it off first (W).",
            "the shoes"
        );
    }

    #[test]
    fn p_puts_the_highlighted_item_in_the_only_container_within_reach() {
        let (mut app, _dir) = new_app(Some(7));
        press_all(&mut app, "yyeyt"); // to (8, 5); take out of the locker
        let (before, carried) = (world(&app).seconds(), world(&app).carried().len());
        press_all(&mut app, "ip"); // the cutter, first in the list
        assert_eq!(
            last_log(&app),
            "You put the basic laser cutter (Aluminium Alloy) in the locker."
        );
        assert_eq!(world(&app).carried().len(), carried - 1);
        assert_eq!(world(&app).seconds(), before + nighthawk_sim::STORE_SECONDS);
        // The jumpsuit, the screwdriver, the lamp, the shoes: put the lamp
        // away too, and the highlight moves onto the shoes below it.
        press_all(&mut app, "jp");
        assert_eq!(world(&app).carried().len(), carried - 2);
        assert_eq!(app.inventory, Some(2), "the highlight stays on the list");
    }

    #[test]
    fn a_switches_the_lamp_and_u_and_r_take_its_cell_out_and_put_it_back() {
        let (mut app, _dir) = new_app(Some(7));
        // Take out the gear: the cutter and screwdriver in one pocket, the
        // lamp in the next.
        press_all(&mut app, "yyeyt");
        press_all(&mut app, "ijja");
        assert_eq!(
            last_said(&app),
            "You switch the hand lamp (Aluminium Alloy) on."
        );
        let before = world(&app).carried().len();
        press_all(&mut app, "u");
        assert_eq!(
            last_said(&app),
            "You take the cell out of the hand lamp (Aluminium Alloy)."
        );
        assert_eq!(world(&app).carried().len(), before + 1, "the cell");
        press_all(&mut app, "r");
        assert_eq!(
            last_said(&app),
            "You load a cell (119 kJ) into the hand lamp (Aluminium Alloy)."
        );
        assert_eq!(world(&app).carried().len(), before);
        press_all(&mut app, "ka");
        assert_eq!(
            last_said(&app),
            "You can't do that with it.",
            "a screwdriver"
        );
    }

    /// A new game with the gear taken out of the locker. The inventory's
    /// lines: 0 the jumpsuit, 1 the cutter, 2 the screwdriver (both in the
    /// left hip pocket), 3 the lamp (right hip), 4 the deck shoes.
    fn with_the_gear() -> (App, tempfile::TempDir) {
        let (mut app, dir) = new_app(Some(7));
        press_all(&mut app, "yyeyt");
        (app, dir)
    }

    #[test]
    fn e_takes_a_closer_look_where_the_same_keys_act_and_esc_goes_back() {
        let (mut app, _dir) = with_the_gear();
        press_all(&mut app, "ie");
        assert_eq!(app.inventory_mode, InventoryMode::Examine);
        app.handle_key(key(KeyCode::Esc));
        assert_eq!(app.inventory_mode, InventoryMode::List, "back to the list");
        assert_eq!(app.inventory, Some(1), "still open, on the cutter");
        press_all(&mut app, "jjea"); // the lamp
        assert_eq!(
            last_said(&app),
            "You switch the hand lamp (Aluminium Alloy) on."
        );
        assert_eq!(app.inventory_mode, InventoryMode::List, "acting goes back");
        app.handle_key(key(KeyCode::Esc));
        assert_eq!(app.inventory, None, "Esc on the list closes it");
    }

    #[test]
    fn i_moves_the_highlighted_item_to_the_pocket_you_choose() {
        let (mut app, _dir) = with_the_gear();
        press_all(&mut app, "ii"); // the cutter, in the left hip pocket
        let cutter = world(&app).carried()[0].0;
        let moving = |chosen| InventoryMode::Moving {
            item: cutter,
            chosen,
        };
        assert_eq!(app.inventory_mode, moving(0));
        // The other pockets: right hip, left leg, right leg.
        press_all(&mut app, "jjjk");
        assert_eq!(app.inventory_mode, moving(1));
        let before = world(&app).seconds();
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(
            last_said(&app),
            "You put the basic laser cutter (Aluminium Alloy) in your left leg pocket."
        );
        assert_eq!(app.inventory_mode, InventoryMode::List);
        let took = world(&app).seconds() - before;
        assert_eq!(took, nighthawk_sim::POCKET_SECONDS);
        assert_eq!(world(&app).worn()[0].pockets[2].len(), 1);
        press_all(&mut app, "i");
        app.handle_key(key(KeyCode::Esc));
        assert_eq!(app.inventory_mode, InventoryMode::List, "Esc cancels");
        app.show_title(None);
        app.on_pocket_choice(ListAction::Down); // no game: ignored
        assert_eq!(app.inventory_mode, InventoryMode::List);
    }

    #[test]
    fn capital_w_in_the_inventory_takes_off_or_puts_on_the_highlighted_line() {
        let (mut app, _dir) = with_the_gear();
        press_all(&mut app, "ijjjW"); // the deck shoes
        assert_eq!(last_said(&app), "You take off the deck shoes (Polyester).");
        // They're in a pocket now: the last line, under the lamp.
        assert_eq!(app.inventory, Some(4));
        press_all(&mut app, "W");
        assert_eq!(last_said(&app), "You put on the deck shoes (Polyester).");
        press_all(&mut app, "kkkkd"); // the jumpsuit
        assert_eq!(
            last_said(&app),
            "You're wearing that. Take it off first (W)."
        );
    }

    #[test]
    fn with_nothing_carried_the_inventory_opens_on_what_you_wear() {
        let (mut app, _dir) = new_app(Some(7));
        press_all(&mut app, "ia");
        assert_eq!(app.inventory, Some(0), "the jumpsuit");
        assert_eq!(
            last_log(&app),
            "You're wearing that. Take it off first (W)."
        );
        assert_eq!(world(&app).seconds(), 0);
    }

    #[test]
    fn p_with_nowhere_to_put_it_says_so() {
        let (mut app, _dir) = carrying_everything(); // at (8, 8)
        press_all(&mut app, "ip");
        assert_eq!(
            last_log(&app),
            "There's nothing within reach to put things in."
        );
        assert_eq!(world(&app).carried().len(), 7);
    }

    /// An app on a small lit room with a locker on each side of you and
    /// two steel scraps at your feet:
    ///
    /// ```text
    /// ##E##
    /// #L@L#
    /// #####
    /// ```
    fn between_two_lockers() -> (App, tempfile::TempDir) {
        let rows = ["##E##", "#L@L#", "#####"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "jumpsuit" }} ],
                 "legend": {{ "#": "bulkhead", "E": "emergency_light",
                     "L": {{ "structure": "deck_plating", "furniture": "locker" }},
                     "@": {{ "structure": "deck_plating",
                             "items": [ {{ "item": "scrap", "count": 2 }} ] }} }},
                 "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let map = nighthawk_sim::parse_map(&json, &content).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let slot = Some(SaveSlot::in_dir(dir.path()));
        let mut app = App::new(
            map,
            crate::skin::Skin::shipped().clone(),
            slot,
            Some(1),
            fixed_seed,
        );
        press_all(&mut app, "eg"); // pick up the scraps at your feet
        assert_eq!(world(&app).carried().len(), 2);
        (app, dir)
    }

    #[test]
    fn with_two_containers_in_reach_p_asks_which_way() {
        let (mut app, _dir) = between_two_lockers();
        press_all(&mut app, "ip");
        assert_eq!(
            last_log(&app),
            "Put it in which? (a direction key; anything else cancels)"
        );
        assert_eq!(world(&app).carried().len(), 2, "nothing yet");
        press_all(&mut app, "h");
        assert_eq!(last_log(&app), "You put the scrap (Steel) in the locker.");
        let west = world(&app).furniture_at(Pos::new(1, 1, 0)).unwrap();
        assert_eq!(west.contents.len(), 1);
        assert_eq!(app.inventory, Some(1), "the inventory stays open");
        press_all(&mut app, "px");
        assert_eq!(last_log(&app), "Never mind.");
        assert_eq!(world(&app).carried().len(), 1);
        press_all(&mut app, "pk");
        assert_eq!(last_log(&app), "There's nothing there to put things in.");
    }

    // --- Crafting ---------------------------------------------------------------

    #[test]
    fn crafting_before_you_know_anything_says_so_and_takes_no_time() {
        let (mut app, _dir) = new_app(Some(7));
        press_all(&mut app, "C");
        assert_eq!(app.crafting, Some(0));
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(last_log(&app), "You don't know how to make anything yet.");
        assert_eq!(world(&app).seconds(), 0);
        press_all(&mut app, "jkC");
        assert_eq!(app.crafting, None, "C closes it again");
    }

    #[test]
    fn picking_up_scrap_gives_you_the_idea_of_a_shiv_and_enter_makes_one() {
        let (mut app, _dir) = new_app(Some(7));
        press_all(&mut app, "bejg"); // to (9, 8); pick up the scrap at (9, 9)
        press_all(&mut app, "C");
        let known = world(&app).known_crafts();
        let shiv = world(&app).content().crafts()[usize::from(known[0])]
            .id
            .clone();
        assert_eq!(shiv, "shiv");
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(last_log(&app), "You make a shiv (Steel).");
        assert_eq!(app.crafting, Some(0), "still open, to make another");
        // Every craft using scrap is known (D82): down five, up one.
        press_all(&mut app, "jjjjjk");
        assert_eq!(app.crafting, Some(4));
        let last = world(&app).known_crafts().len() - 1;
        press_all(&mut app, &"j".repeat(last + 3));
        assert_eq!(app.crafting, Some(last), "down past the last stops on it");
        app.handle_key(key(KeyCode::Esc));
        assert_eq!(app.crafting, None);
    }

    #[test]
    fn capital_w_opens_the_wear_screen_where_enter_takes_off_and_puts_on() {
        let (mut app, _dir) = new_app(Some(7));
        press_all(&mut app, "W");
        assert_eq!(app.wearing, Some(0));
        // The jumpsuit, then the deck shoes: take the shoes off. They go in
        // a pocket, and are next on the list, to put back on.
        press_all(&mut app, "j");
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(last_said(&app), "You take off the deck shoes (Polyester).");
        assert_eq!(world(&app).seconds(), nighthawk_sim::TAKE_OFF_SECONDS);
        assert_eq!(app.wearing, Some(1), "still open, on the shoes");
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(last_said(&app), "You put on the deck shoes (Polyester).");
        press_all(&mut app, "jjjkW");
        assert_eq!(app.wearing, None, "W closes it again");
    }

    #[test]
    fn the_wear_screen_opens_on_the_first_thing_to_put_on() {
        // A jumpsuit on, and work boots in the locker beside you: Enter
        // puts the boots on, rather than taking the jumpsuit off.
        let rows = ["####", "#@B#", "####"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "legend": {{ "#": "bulkhead", "@": "deck_plating",
                 "B": {{ "structure": "deck_plating", "furniture": "locker", "contents": [ {{ "item": "work_boots" }} ] }} }},
                 "player_wears": [ {{ "item": "jumpsuit" }} ], "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let map = nighthawk_sim::parse_map(&json, &content).unwrap();
        let skin = crate::skin::Skin::shipped().clone();
        let mut app = App::new(map, skin, None, Some(1), fixed_seed);
        press_all(&mut app, "W");
        assert_eq!(app.wearing, Some(1), "past the jumpsuit, on the boots");
        app.handle_key(key(KeyCode::Enter));
        assert!(
            last_said(&app).starts_with("You put on the work boots"),
            "{}",
            last_said(&app)
        );
    }

    #[test]
    fn with_nothing_on_and_nothing_to_hand_the_wear_screen_says_so() {
        let rows = ["###", "#@#", "###"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "legend": {{ "#": "bulkhead", "@": "deck_plating" }},
                 "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let map = nighthawk_sim::parse_map(&json, &content).unwrap();
        let mut app = App::new(
            map,
            crate::skin::Skin::shipped().clone(),
            None,
            Some(1),
            fixed_seed,
        );
        press_all(&mut app, "W");
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(last_log(&app), "You have nothing to put on or take off.");
        press_all(&mut app, "Wie");
        assert_eq!(last_log(&app), "You have nothing on or with you.");
        assert_eq!(
            app.inventory_mode,
            InventoryMode::List,
            "nothing to look at"
        );
        app.handle_key(key(KeyCode::Esc));
        app.show_title(None);
        assert_eq!(app.wearing, None, "leaving the game closes it");
        app.on_wear(ListAction::Down); // no game: ignored
        assert_eq!(app.wearing, None);
    }

    // --- Building ---------------------------------------------------------------

    /// A lit workshop, the player standing on a wrench, 5 metal plates, 2
    /// pipes and 8 fasteners, which they pick up: enough for a partition
    /// wall and a locker.
    ///
    /// ```text
    /// ##E##
    /// #.@.#
    /// #...#
    /// #####
    /// ```
    fn in_a_workshop(tools: &str) -> (App, tempfile::TempDir) {
        let rows = ["##E##", "#.@.#", "#...#", "#####"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "jumpsuit" }} ],
                 "legend": {{ "#": "bulkhead", "E": "emergency_light", ".": "deck_plating",
                     "@": {{ "structure": "deck_plating", "items": [ {tools}
                             {{ "item": "metal_plate", "count": 5 }},
                             {{ "item": "metal_pipe", "count": 2 }},
                             {{ "item": "fasteners", "count": 8 }} ] }} }},
                 "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let map = nighthawk_sim::parse_map(&json, &content).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let slot = Some(SaveSlot::in_dir(dir.path()));
        let mut app = App::new(
            map,
            crate::skin::Skin::shipped().clone(),
            slot,
            Some(1),
            fixed_seed,
        );
        press_all(&mut app, "eg");
        (app, dir)
    }

    #[test]
    fn b_lists_what_you_can_build_and_enter_then_a_direction_builds_it() {
        let (mut app, _dir) = in_a_workshop(r#"{ "item": "wrench" },"#);
        // Plates and fasteners teach several things to build, now the wall
        // light among them.
        assert!(
            app.log.iter().any(|l| l.ends_with("to build. Press B.")),
            "{:?}",
            app.log
        );
        press_all(&mut app, "B");
        assert_eq!(app.building, Some(0));
        assert_eq!(app.help_context(), HelpContext::Building);
        // Everything using plates, pipe or fasteners is known (D82).
        let known = world(&app).known_constructions();
        let ids = world(&app).content().constructions();
        let locker = known
            .iter()
            .position(|&n| ids[usize::from(n)].id == "locker");
        let locker = locker.expect("the locker is known");
        press_all(&mut app, &"j".repeat(known.len() + 1));
        assert_eq!(
            app.building,
            Some(known.len() - 1),
            "down stops at the last"
        );
        press_all(&mut app, &"k".repeat(known.len()));
        assert_eq!(app.building, Some(0), "up stops at the first");
        // Anything but a direction cancels.
        app.handle_key(key(KeyCode::Enter));
        press_all(&mut app, "x");
        assert_eq!(last_log(&app), "Never mind.");
        press_all(&mut app, &format!("B{}", "j".repeat(locker)));
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.building, None, "closed, so the map shows");
        assert_eq!(
            last_log(&app),
            "Build the locker which way? (a direction key; anything else cancels)"
        );
        let before = world(&app).seconds();
        press_all(&mut app, "j");
        assert_eq!(last_log(&app), "You finish building the locker.");
        assert_eq!(world(&app).seconds() - before, 900);
        assert!(world(&app).furniture_at(Pos::new(2, 2, 0)).is_some());
        // Only one plate is left, and a partition wall takes two.
        press_all(&mut app, "B");
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(
            last_log(&app),
            "You need 2 metal plate for that; you have 1."
        );
        press_all(&mut app, "B");
        assert_eq!(app.building, None, "B closes it again");
    }

    #[test]
    fn without_the_tool_the_build_screen_says_why_and_asks_nothing() {
        let (mut app, _dir) = in_a_workshop("");
        press_all(&mut app, "B");
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(last_log(&app), "You need a tool with WRENCH 1 for that.");
        assert_eq!(app.building, Some(0), "still open");
        assert_eq!(app.asking_direction, None);
    }

    #[test]
    fn knowing_nothing_to_build_the_screen_says_so_and_leaving_closes_it() {
        let (mut app, _dir) = new_app(Some(7));
        press_all(&mut app, "B");
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(last_log(&app), "You don't know how to build anything yet.");
        app.show_title(None);
        assert_eq!(app.building, None);
        app.on_building(ListAction::Down); // no game: ignored
        app.begin_building(0);
        assert_eq!(app.building, None);
    }

    #[test]
    fn leaving_the_game_closes_the_crafting_screen() {
        let (mut app, _dir) = new_app(Some(7));
        press_all(&mut app, "C");
        app.show_title(None);
        assert_eq!(app.crafting, None);
        app.on_crafting(ListAction::Down); // no game: ignored
        assert_eq!(app.crafting, None);
    }

    #[test]
    fn leaving_the_game_closes_the_inventory() {
        let (mut app, _dir) = new_app(Some(7));
        press_all(&mut app, "i");
        app.show_title(None);
        assert_eq!(app.inventory, None);
        app.on_inventory(InventoryAction::Down); // no game: ignored
        assert_eq!(app.inventory, None);
    }

    // --- Help -----------------------------------------------------------------

    #[test]
    fn question_mark_opens_the_help_on_the_keys_for_where_you_are() {
        let (mut app, _dir) = new_app(Some(7));
        let (seconds, at) = (world(&app).seconds(), world(&app).player());
        press_all(&mut app, "?");
        assert_eq!(app.help, Some(HelpView::new(HelpContext::Playing)));
        // While it's up it takes the keys: a movement key doesn't move you.
        press_all(&mut app, "k");
        assert_eq!((world(&app).seconds(), world(&app).player()), (seconds, at));
        press_all(&mut app, "?");
        assert_eq!(app.help, None, "? closes it again");
        // From the inventory, it's the inventory's keys; closing the help
        // goes back to it.
        press_all(&mut app, "i?");
        assert_eq!(app.help.map(|h| h.context), Some(HelpContext::Inventory));
        app.handle_key(key(KeyCode::Esc));
        assert_eq!(app.help, None);
        assert!(app.inventory.is_some(), "the inventory is still open");
    }

    #[test]
    fn each_screen_and_cursor_has_its_own_help() {
        let (mut app, _dir) = new_app(Some(7));
        let screens = [
            ("C", HelpContext::Crafting),
            ("W", HelpContext::Wearing),
            ("V", HelpContext::Looking),
            ("e", HelpContext::Interacting),
        ];
        for (open, context) in screens {
            press_all(&mut app, open);
            press_all(&mut app, "?");
            assert_eq!(app.help.map(|h| h.context), Some(context), "{open}");
            app.handle_key(key(KeyCode::Esc)); // the help
            app.handle_key(key(KeyCode::Esc)); // the screen or cursor
        }
        assert_eq!((app.help, app.crafting, app.cursor), (None, None, None));
    }

    #[test]
    fn tab_switches_the_help_tab_and_scrolling_stops_at_the_end() {
        use crate::help::HelpTab;
        let (mut app, _dir) = new_app(Some(7));
        press_all(&mut app, "?");
        app.handle_key(key(KeyCode::Tab));
        assert_eq!(app.help.map(|h| h.tab), Some(HelpTab::Ingredients));
        app.handle_key(key(KeyCode::BackTab));
        let keys = app.help.unwrap();
        assert_eq!(keys.tab, HelpTab::Keys);
        let last = help::last_scroll(Some(world(&app)), &app.skin.keys, keys);
        for _ in 0..last + 5 {
            press_all(&mut app, "j");
        }
        assert_eq!(app.help.map(|h| h.scroll), Some(last));
        press_all(&mut app, "k");
        assert_eq!(app.help.map(|h| h.scroll), Some(last - 1));
        press_all(&mut app, "l");
        assert_eq!(
            app.help.map(|h| h.scroll),
            Some(0),
            "a new tab starts at the top"
        );
        press_all(&mut app, "x"); // not a help key, and not the cut action either
        assert!(app.help.is_some());
        app.on_help(keys, HelpAction::Close);
        assert_eq!(app.help, None);
    }

    #[test]
    fn the_help_closes_with_the_game_and_the_title_menu_has_none() {
        let (mut app, _dir) = new_app(Some(7));
        press_all(&mut app, "?");
        app.on_game(ToTitle);
        assert_eq!(app.help, None);
        press_all(&mut app, "?");
        assert_eq!(app.help, None, "only in a game");
        app.on_help(HelpView::new(HelpContext::Playing), HelpAction::Down);
        assert_eq!(app.help, None, "no game: ignored");
    }

    // --- Moving items (/) --------------------------------------------

    /// An app playing the haul screen's pile world (see `haul::tests`).
    fn hauling_app() -> (App, tempfile::TempDir) {
        let (mut app, dir) = new_app(Some(1));
        app.screen = Screen::Playing(Box::new(crate::haul::tests::pile_world()));
        (app, dir)
    }

    fn press_codes(app: &mut App, codes: &[ratatui::crossterm::event::KeyCode]) {
        use ratatui::crossterm::event::KeyModifiers;
        for &code in codes {
            app.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
        }
    }

    #[test]
    fn slash_opens_the_move_items_screen_and_its_keys_move_things() {
        use ratatui::crossterm::event::KeyCode::{Char, Enter, Esc, Tab};
        let (mut app, _dir) = hauling_app();
        press_codes(&mut app, &[Char('/')]);
        assert_eq!(app.hauling, Some(HaulView::default()));
        assert_eq!(app.help_context(), HelpContext::Hauling);
        // Down to the steel stack, and take one.
        press_codes(&mut app, &[Char('j'), Enter]);
        let picked = "You pick up the scrap (Steel).".to_string();
        assert!(app.log.contains(&picked), "{:?}", app.log);
        assert_eq!(world(&app).floor_items().len(), 2);
        // Take the rest of the stack, then go up past the top.
        press_codes(&mut app, &[Char(','), Char('k'), Char('k')]);
        assert_eq!(world(&app).floor_items().len(), 1);
        assert_eq!(app.hauling.unwrap().around, 0);
        // To your pockets, then down past the bottom: one stack there.
        press_codes(&mut app, &[Tab, Char('j'), Char('j')]);
        let view = app.hauling.unwrap();
        assert_eq!((view.side, view.on_you), (Side::OnYou, 0));
        // Put the whole stack down at your feet (here is highlighted).
        press_codes(&mut app, &[Char(',')]);
        assert_eq!(world(&app).floor_items().len(), 3);
        press_codes(&mut app, &[Char('l'), Esc]);
        assert_eq!(app.hauling, None);
    }

    #[test]
    fn moving_a_stack_stops_at_the_first_refusal() {
        use ratatui::crossterm::event::KeyCode::{Char, Enter};
        let (mut app, _dir) = hauling_app();
        // Out of the jumpsuit, you have no pockets.
        app.apply(Command::Dress(Dress::TakeOff(0)));
        let seconds = world(&app).seconds();
        let lines = app.log.len();
        press_codes(
            &mut app,
            &[Char('/'), Char('j'), Char(','), Char('k'), Enter],
        );
        assert_eq!(world(&app).seconds(), seconds, "refused: no time");
        let said: Vec<&String> = app.log[lines..].iter().collect();
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[0].starts_with("There's no room in your pockets"));
        assert_eq!(said[1], "There's nothing there to move.");
    }

    #[test]
    fn blacking_out_closes_the_move_items_screen() {
        let (mut app, _dir) = airless(false);
        app.hauling = Some(HaulView::default());
        app.close_screens_if_blacked_out();
        assert_eq!(app.hauling, None);
        assert_eq!(app.seconds(), Some(world(&app).seconds()));
        app.screen = Screen::Title(TitleMenu::new(false));
        assert_eq!(app.seconds(), None);
        app.on_haul(HaulView::default(), HaulAction::Close);
        assert_eq!(app.hauling, None, "no game: nothing to do");
    }

    // --- The character screen (@) -----------------------------------

    #[test]
    fn at_opens_the_character_screen_and_only_closing_keys_do_anything() {
        use ratatui::crossterm::event::KeyCode::{Char, Esc};
        let (mut app, _dir) = new_app(Some(7));
        press_codes(&mut app, &[Char('@')]);
        assert!(app.character);
        assert_eq!(app.help_context(), HelpContext::Character);
        press_codes(&mut app, &[Char('j'), Char('.')]);
        assert!(app.character, "still open");
        assert_eq!(world(&app).seconds(), 0, "no time passes");
        press_codes(&mut app, &[Esc]);
        assert!(!app.character);
        press_codes(&mut app, &[Char('@'), Char('@')]);
        assert!(!app.character, "@ closes it too");
        let (mut app, _dir) = airless(false);
        app.character = true;
        app.close_screens_if_blacked_out();
        assert!(!app.character, "blacking out closes it");
    }

    // --- Choosing what to make something from (D84) -------------------

    #[test]
    fn making_a_shiv_with_several_scraps_at_hand_asks_which_to_use() {
        use ratatui::crossterm::event::KeyCode::{Char, Enter, Esc};
        let (mut app, _dir) = new_app(Some(1));
        let world = crate::choose::tests::mixed_world();
        let shiv = crate::choose::tests::craft(&world, "shiv");
        let line = world
            .known_crafts()
            .iter()
            .position(|&c| c == shiv)
            .unwrap();
        app.screen = Screen::Playing(Box::new(world));
        app.crafting = Some(line);
        let before = world_seconds(&app);
        press_codes(&mut app, &[Enter]);
        assert_eq!(app.choosing.map(|c| c.making), Some(Making::Craft(shiv)));
        assert_eq!(world_seconds(&app), before, "asking takes no time");
        // Past the last answer, then back to the list.
        press_codes(&mut app, &[Char('j'), Char('j'), Char('j'), Char('k')]);
        assert_eq!(app.choosing.unwrap().selected, 1);
        press_codes(&mut app, &[Esc]);
        assert_eq!((app.choosing, app.crafting), (None, Some(line)));
        // Ask again and choose the glass.
        press_codes(&mut app, &[Enter, Char('j'), Char('j'), Enter]);
        assert_eq!(app.choosing, None);
        assert!(
            app.log.contains(&"You make a shiv (Glass).".to_string()),
            "{:?}",
            app.log
        );
        let (mut app, _dir) = airless(false);
        app.choosing = Some(crate::choose::Choosing {
            making: Making::Craft(0),
            row: 0,
            picks: [None; nighthawk_sim::PICK_ROWS],
            selected: 0,
        });
        app.close_screens_if_blacked_out();
        assert_eq!(app.choosing, None, "blacking out closes the question");
    }

    fn world_seconds(app: &App) -> u64 {
        world(app).seconds()
    }

    #[test]
    fn building_from_two_kinds_of_plate_asks_which_then_which_way() {
        use ratatui::crossterm::event::KeyCode::{Char, Enter, Esc};
        let (mut app, _dir) = new_app(Some(1));
        let (playing, wall) = crate::choose::tests::plate_world();
        let line = playing
            .known_constructions()
            .iter()
            .position(|&c| c == wall);
        app.screen = Screen::Playing(Box::new(playing));
        app.building = line;
        press_codes(&mut app, &[Enter]);
        assert_eq!(app.choosing.map(|c| c.making), Some(Making::Build(wall)));
        // Esc goes back to the build list.
        press_codes(&mut app, &[Esc]);
        assert_eq!((app.choosing, app.building), (None, line));
        // Choose the aluminium, then build it to the south.
        press_codes(&mut app, &[Enter, Char('j'), Enter]);
        assert_eq!(app.building, None, "the map shows, to choose which way");
        assert!(last_log(&app).starts_with("Build the partition wall which way?"));
        press_codes(&mut app, &[Char('j')]);
        assert!(last_said(&app).contains("partition wall"), "{:?}", app.log);
        let south = world(&app).player().step(Dir::South);
        let built = world(&app).material_at(south).unwrap().id.clone();
        assert_eq!(built, "aluminium_alloy");
    }
}
