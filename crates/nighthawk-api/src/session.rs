//! A game as a front-end uses it: ask for the [`Scene`], send a
//! [`Request`], get the next scene.
//!
//! A `Session` holds everything that isn't the game's rules: which screen
//! you're on, the message log, and when to save. Any number of screens can
//! share one, since each scene carries a `revision`, and a request made
//! from an older scene is refused.

use nighthawk_sim::{Command, LoadedMap, Pos, World};
use serde::{Deserialize, Serialize};

use crate::log;
use crate::overlay::{self, Overlay, Shading};
use crate::panel::{self, Panel, Show};
use crate::saves::SaveSlot;
use crate::scene::{self, Look, Scene, Screen, Title};
use crate::text;

/// An answer about the game as it was at `revision`. A choice in it is sent
/// back with that revision, so one from an answer that's out of date (the
/// second of two quick clicks, say) is refused instead of being done to
/// whatever has taken that place in your pocket since.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Answer<T> {
    pub revision: u64,
    /// `flatten` writes the answer's own fields beside `revision`.
    #[serde(flatten)]
    pub about: T,
}

/// Something a front-end asks for, made from the scene (or other answer)
/// with `revision`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub revision: u64,
    pub act: Act,
}

/// What it asks for. In JSON: `"continue"`, `{ "commands": ["wait"] }`,
/// `{ "new_game": { "replace": true } }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    /// Do something in the game: a [`scene::Choice`]'s commands, or a step.
    /// Several are done in turn, up to the first that can't be.
    Commands(Vec<Command>),
    /// Start a new game. If there's a saved one, `replace` must say it may
    /// go, since the new game will be saved over it.
    NewGame { replace: bool },
    /// Go on with the saved game.
    Continue,
    /// Save and go back to the title menu.
    Leave,
}

/// The game and everything around it.
pub struct Session {
    /// The game being played, or `None` on the title menu.
    world: Option<Box<World>>,
    log: Vec<String>,
    /// What the title menu says, like why a save didn't load.
    message: Option<String>,
    revision: u64,
    slot: Option<SaveSlot>,
    start_map: LoadedMap,
    /// Picks the seed for a new game: from the clock in the real game, or
    /// a fixed number in tests.
    new_seed: Box<dyn Fn() -> u64 + Send>,
    /// Whether anything has changed since the last save.
    unsaved: bool,
    /// Whether the last save failed, so the log says so only once.
    save_failed: bool,
}

impl Session {
    /// A session on the title menu. New games start on `start_map`, and
    /// games are saved in `slot` (`None` if there's nowhere to save).
    pub fn new(
        start_map: LoadedMap,
        slot: Option<SaveSlot>,
        new_seed: impl Fn() -> u64 + Send + 'static,
    ) -> Session {
        Session {
            world: None,
            log: Vec::new(),
            message: None,
            revision: 0,
            slot,
            start_map,
            new_seed: Box::new(new_seed),
            unsaved: false,
            save_failed: false,
        }
    }

    /// How things stand.
    pub fn scene(&self) -> Scene {
        let screen = match &self.world {
            Some(world) => Screen::Playing(Box::new(scene::playing(world, &self.log))),
            None => Screen::Title(Title {
                can_continue: self.has_save(),
                message: self.message.clone(),
            }),
        };
        Scene {
            revision: self.revision,
            stale: false,
            screen,
        }
    }

    /// A closer look at the tile at `at`, or `None` on the title menu or
    /// off the map.
    pub fn look(&self, at: Pos) -> Option<Answer<Look>> {
        let world = self.world.as_ref()?;
        let on_map = world.map().in_bounds(at);
        on_map.then(|| self.answer(scene::look(world, at)))
    }

    /// The panel `show` asks for, or `None` on the title menu.
    pub fn panel(&self, show: Show) -> Option<Answer<Panel>> {
        let world = self.world.as_ref()?;
        Some(self.answer(panel::panel(world, show)))
    }

    /// The deck's air, heat or wiring, or `None` on the title menu.
    pub fn overlay(&self, overlay: Overlay) -> Option<Answer<Shading>> {
        let world = self.world.as_ref()?;
        Some(self.answer(overlay::shading(world, overlay)))
    }

    fn answer<T>(&self, about: T) -> Answer<T> {
        Answer {
            revision: self.revision,
            about,
        }
    }

    /// Does what `request` asks and answers with the scene after it. A
    /// request from an older scene does nothing: what it was about may
    /// have changed, so the answer is how things stand now, marked stale.
    pub fn request(&mut self, request: Request) -> Scene {
        if request.revision != self.revision {
            return Scene {
                stale: true,
                ..self.scene()
            };
        }
        match request.act {
            Act::Commands(commands) => self.commands(&commands),
            Act::NewGame { replace } => self.new_game(replace),
            Act::Continue => self.go_on(),
            Act::Leave => self.leave(),
        }
        self.revision += 1;
        self.scene()
    }

    fn has_save(&self) -> bool {
        self.slot.as_ref().is_some_and(SaveSlot::exists)
    }

    /// Does each command, stopping at one that took no time (it was
    /// refused, so the rest would be too) or once you've blacked out.
    fn commands(&mut self, commands: &[Command]) {
        for &command in commands {
            if !self.command(command) {
                break;
            }
        }
    }

    /// Does one command, and returns whether to go on to the next.
    fn command(&mut self, command: Command) -> bool {
        let Some(world) = &mut self.world else {
            return false;
        };
        let before = world.seconds();
        for event in world.apply(command) {
            if let Some(line) = text::describe_in(world, event) {
                log::push(&mut self.log, line);
            }
        }
        self.unsaved = true;
        world.seconds() > before && world.is_conscious()
    }

    fn new_game(&mut self, replace: bool) {
        // Never over a game in progress, or a saved one without a yes.
        if self.world.is_some() {
            return;
        }
        if self.has_save() && !replace {
            self.message = Some("A new game replaces the saved one.".into());
            return;
        }
        let seed = (self.new_seed)();
        let map = self.start_map.clone();
        self.log = vec![format!("Seed {seed}.")];
        self.log.extend(map.intro.iter().cloned());
        if self.slot.is_none() {
            log::push(
                &mut self.log,
                "No save folder found: this game won't be saved.".into(),
            );
        }
        self.world = Some(Box::new(World::new(map, seed)));
        self.message = None;
        self.unsaved = true;
    }

    fn go_on(&mut self) {
        if self.world.is_some() {
            return;
        }
        let loaded = self.slot.as_ref().map(SaveSlot::load);
        self.message = match loaded {
            Some(Ok(Some(world))) => {
                self.log = vec![format!(
                    "Game loaded: {}. The ship is as you left it.",
                    world.now()
                )];
                self.world = Some(Box::new(world));
                self.unsaved = false;
                None
            }
            Some(Err(e)) => Some(format!("Could not load: {e}")),
            Some(Ok(None)) | None => Some("There's no saved game yet.".into()),
        };
    }

    /// Back to the title menu, unless the game can't be saved: then it
    /// stays open, and the log says why.
    fn leave(&mut self) {
        if self.save() {
            self.world = None;
            self.message = None;
        }
    }

    /// Saves the game if anything has changed since the last time. Call it
    /// every few seconds and before stopping. Returns whether everything
    /// that can be saved now is; a failure is logged once, and tried again
    /// next time.
    pub fn save(&mut self) -> bool {
        let (Some(world), Some(slot), true) = (&self.world, &self.slot, self.unsaved) else {
            return true;
        };
        match slot.save(world) {
            Ok(()) => {
                self.unsaved = false;
                self.save_failed = false;
                true
            }
            Err(e) => {
                if !self.save_failed {
                    log::push(&mut self.log, format!("Could not save: {e}"));
                }
                self.save_failed = true;
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::load_start_map;
    use nighthawk_sim::{
        Dir, Dress, GameRng, Gear, ItemAt, ItemPath, ItemRef, Place, PowerAct, Stream, Vertical,
    };

    fn session() -> (Session, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let slot = SaveSlot::in_dir(dir.path());
        let map = load_start_map(Some("aft_ring")).unwrap();
        (Session::new(map, Some(slot), || 7), dir)
    }

    /// Sends `act` from the present scene.
    fn send(session: &mut Session, act: Act) -> Scene {
        let revision = session.scene().revision;
        session.request(Request { revision, act })
    }

    fn title(scene: &Scene) -> &Title {
        match &scene.screen {
            Screen::Title(title) => title,
            Screen::Playing(_) => panic!("playing"),
        }
    }

    fn game(scene: &Scene) -> &scene::Playing {
        match &scene.screen {
            Screen::Playing(game) => game,
            Screen::Title(title) => panic!("on the title menu: {title:?}"),
        }
    }

    const NEW: Act = Act::NewGame { replace: false };

    #[test]
    fn a_new_game_starts_from_the_title_menu() {
        let (mut session, _dir) = session();
        assert!(!title(&session.scene()).can_continue);
        assert_eq!(session.look(Pos::new(0, 0, 0)), None);
        let scene = send(&mut session, NEW);
        assert_eq!(game(&scene).seed, "7");
        assert_eq!(game(&scene).log[0], "Seed 7.");
        assert!(session.look(game(&scene).player).is_some());
        assert_eq!(session.look(Pos::new(-1, 0, 0)), None);
    }

    #[test]
    fn commands_change_the_game_and_the_log() {
        let (mut session, _dir) = session();
        let nothing = send(&mut session, Act::Commands(vec![Command::Wait]));
        title(&nothing);
        send(&mut session, NEW);
        let scene = send(&mut session, Act::Commands(vec![Command::Wait]));
        assert!(game(&scene).log.contains(&"You wait.".into()));
    }

    #[test]
    fn several_commands_stop_at_the_first_that_is_refused() {
        let (mut session, _dir) = session();
        send(&mut session, NEW);
        let nothing = Command::Dress(Dress::TakeOff(99));
        let seconds = |s: &Session| s.world.as_ref().unwrap().seconds();
        let list = vec![Command::Wait, Command::Wait, nothing, Command::Wait];
        send(&mut session, Act::Commands(list));
        assert_eq!(seconds(&session), 2 * nighthawk_sim::WAIT_SECONDS);
    }

    #[test]
    fn panels_and_overlays_carry_the_revision_they_were_made_at() {
        let (mut session, _dir) = session();
        assert_eq!(session.panel(Show::Inventory), None);
        assert_eq!(session.overlay(Overlay::Air), None);
        let revision = send(&mut session, NEW).revision;
        assert_eq!(session.panel(Show::You).unwrap().revision, revision);
        assert_eq!(session.overlay(Overlay::Air).unwrap().revision, revision);
        let here = session.world.as_ref().unwrap().player();
        assert_eq!(session.look(here).unwrap().revision, revision);
    }

    #[test]
    fn a_request_from_an_old_scene_does_nothing() {
        let (mut session, _dir) = session();
        let start = send(&mut session, NEW);
        let go = Request {
            revision: start.revision,
            act: Act::Commands(vec![Command::Wait]),
        };
        let after = session.request(go.clone());
        let again = session.request(go);
        assert!(!after.stale && again.stale);
        assert_eq!(again.screen, after.screen, "the second changed nothing");
        assert_eq!(again.revision, after.revision);
    }

    #[test]
    fn leaving_saves_and_continuing_goes_on() {
        let (mut session, _dir) = session();
        let before = send(&mut session, NEW);
        let menu = send(&mut session, Act::Leave);
        assert!(title(&menu).can_continue);
        let back = send(&mut session, Act::Continue);
        assert_eq!(game(&back).player, game(&before).player);
        assert!(game(&back).log[0].starts_with("Game loaded"));
    }

    #[test]
    fn a_saved_game_is_only_replaced_with_a_yes() {
        let (mut session, _dir) = session();
        send(&mut session, NEW);
        send(&mut session, Act::Leave);
        let refused = send(&mut session, NEW);
        assert_eq!(
            title(&refused).message.as_deref(),
            Some("A new game replaces the saved one.")
        );
        game(&send(&mut session, Act::NewGame { replace: true }));
    }

    #[test]
    fn a_game_in_progress_is_not_swapped_for_another() {
        let (mut session, _dir) = session();
        send(&mut session, NEW);
        send(&mut session, Act::Commands(vec![Command::Wait]));
        for act in [Act::NewGame { replace: true }, Act::Continue] {
            let scene = send(&mut session, act);
            assert!(game(&scene).log.contains(&"You wait.".into()));
        }
    }

    #[test]
    fn continuing_without_a_good_save_says_why() {
        let (mut session, dir) = session();
        let none = send(&mut session, Act::Continue);
        assert_eq!(
            title(&none).message.as_deref(),
            Some("There's no saved game yet.")
        );
        std::fs::write(dir.path().join("save.json"), "nonsense").unwrap();
        let broken = send(&mut session, Act::Continue);
        assert!(
            title(&broken)
                .message
                .as_ref()
                .unwrap()
                .starts_with("Could not load")
        );
    }

    #[test]
    fn saving_happens_only_after_a_change() {
        let (mut session, dir) = session();
        let file = dir.path().join("save.json");
        assert!(session.save() && !file.exists());
        send(&mut session, NEW);
        assert!(session.save() && file.exists());
        std::fs::remove_file(&file).unwrap();
        assert!(session.save() && !file.exists(), "nothing changed since");
    }

    #[test]
    fn a_failed_save_is_said_once_and_keeps_the_game_open() {
        let dir = tempfile::tempdir().unwrap();
        // A file where the save folder should be, so saving can't work.
        let blocked = dir.path().join("file");
        std::fs::write(&blocked, "").unwrap();
        let map = load_start_map(Some("aft_ring")).unwrap();
        let mut session = Session::new(map, Some(SaveSlot::in_dir(&blocked)), || 7);
        send(&mut session, NEW);
        assert!(!session.save() && !session.save());
        let scene = send(&mut session, Act::Leave);
        let said = game(&scene)
            .log
            .iter()
            .filter(|l| l.starts_with("Could not save"));
        assert_eq!(said.count(), 1);
    }

    #[test]
    fn with_nowhere_to_save_the_game_says_so() {
        let map = load_start_map(Some("aft_ring")).unwrap();
        let mut session = Session::new(map, None, || 7);
        let scene = send(&mut session, NEW);
        assert!(
            game(&scene)
                .log
                .last()
                .unwrap()
                .starts_with("No save folder")
        );
        title(&send(&mut session, Act::Leave));
    }

    #[test]
    fn requests_have_a_plain_json_shape() {
        let read = |text: &str| serde_json::from_str::<Request>(text).unwrap().act;
        assert_eq!(
            read(r#"{ "revision": 1, "act": "continue" }"#),
            Act::Continue
        );
        assert_eq!(
            read(r#"{ "revision": 1, "act": { "commands": [{ "move": "north_east" }] } }"#),
            Act::Commands(vec![Command::Move(Dir::NorthEast)])
        );
        assert!(serde_json::from_str::<Request>(r#"{ "revision": 1 }"#).is_err());
    }

    /// A number that's sometimes sensible and sometimes far out of range.
    fn wild(rng: &mut GameRng) -> usize {
        match rng.below(8) {
            0 => usize::MAX,
            1 => 70_000,
            _ => rng.below(6) as usize,
        }
    }

    fn wild_pos(rng: &mut GameRng, me: Pos) -> Pos {
        let near = |rng: &mut GameRng| i32::try_from(rng.below(5)).unwrap() - 2;
        match rng.below(8) {
            0 => Pos::new(i32::MAX, i32::MIN, me.z),
            1 => Pos::new(me.x, me.y, i32::MAX),
            _ => Pos::new(me.x + near(rng), me.y + near(rng), me.z),
        }
    }

    fn wild_command(rng: &mut GameRng, me: Pos) -> Command {
        let at = wild_pos(rng, me);
        let small = u16::try_from(wild(rng)).unwrap_or(u16::MAX);
        let path = ItemPath {
            worn: wild(rng),
            pocket: wild(rng),
            index: wild(rng),
        };
        let odd = Some(ItemRef {
            kind: small,
            material: small,
        });
        let item_at = [
            ItemAt::Carried(path),
            ItemAt::Floor(wild(rng)),
            ItemAt::Inside {
                piece: wild(rng),
                index: wild(rng),
            },
        ][rng.below(3) as usize];
        let into = [
            Place::Furniture(at),
            Place::Floor(at),
            Place::Pocket {
                worn: wild(rng),
                pocket: wild(rng),
            },
        ][rng.below(3) as usize];
        let picks = [odd, None, odd, None];
        let gear = [Gear::Worn(wild(rng)), Gear::Carried(path)][rng.below(2) as usize];
        let act = [PowerAct::Reload, PowerAct::Unload, PowerAct::Switch][rng.below(3) as usize];
        let all = [
            Command::Move(Dir::ALL[rng.below(8) as usize]),
            Command::Climb(Vertical::Up),
            Command::Interact { at, action: small },
            Command::Drop(path),
            Command::CraftWith {
                craft: small,
                picks,
            },
            Command::Store { item: path, into },
            Command::Power { item: gear, act },
            Command::Dress(Dress::PutOn(item_at)),
            Command::Dress(Dress::TakeOff(wild(rng))),
            Command::Take(item_at),
            Command::BuildWith {
                construction: small,
                at,
                picks,
            },
            Command::WakeUp,
        ];
        all[rng.below(12) as usize]
    }

    /// The server takes commands from the network, so whatever numbers
    /// they hold, the worst that may happen is a refusal.
    #[test]
    fn no_command_however_wild_can_stop_the_game() {
        let (mut session, _dir) = session();
        send(&mut session, NEW);
        let mut rng = GameRng::new(99, Stream::Ambient);
        for _ in 0..3000 {
            let me = session.world.as_ref().unwrap().player();
            let command = wild_command(&mut rng, me);
            session.command(command);
        }
        game(&session.scene());
    }
}
