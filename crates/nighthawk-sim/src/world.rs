//! The world state and the one function that changes it.

use serde::{Deserialize, Serialize};

mod build;
mod grid;
mod haul;
mod sleep;
mod status;
mod unease;
mod wear;

pub use haul::Nearby;
pub use status::BodyStatus;
pub use wear::{Part, PartKind};

pub use grid::{Budget, CableState, PowerGrid};

use crate::action::Effect;
use crate::airlock;
use crate::body::{self, BREATH_FULL, BreathLevel, Cause, WARMTH_FULL, WarmthLevel};
use crate::calendar::{DateTime, SHIP_START};
use crate::content::Content;
use crate::craft::{Craft, CraftMaterial};
use crate::furniture::{Furnishings, FurnitureType, Piece};
use crate::hash::Fnv64;
use crate::heat;
use crate::ingredients::{self, Stock};
use crate::interact::{self, Blocked};
use crate::item::{self, FloorItem, Item, ItemContext, ItemPath, ItemRef, ItemType};
use crate::light::Light;
use crate::map::{Map, Tile};
use crate::map_file::LoadedMap;
use crate::material::Material;
use crate::pos::{Dir, Pos, Vertical};
use crate::power;
use crate::recipe::{Recipe, RecipeMaterial, Use};
use crate::rng::{GameRng, Stream};
use crate::sight::{Remembered, Scene, View};
use crate::structure::Structure;
use crate::suit::{self, SuitAirLevel};

/// A test for items of type number `kind` made of a material with the tag
/// `tag` (any material, without one). It borrows only `materials`, so it
/// can be used while the player's pockets change.
fn wanted_items<'a>(
    materials: &'a [Material],
    kind: u16,
    tag: Option<&'a str>,
) -> impl Fn(&Item) -> bool + 'a {
    move |item| {
        let material = materials.get(usize::from(item.material));
        item.kind == kind && tag.is_none_or(|t| material.is_some_and(|m| m.has_tag(t)))
    }
}

/// Puts each of `items` in the first pocket of `worn` it fits in, in
/// order. Returns what didn't fit, and an event per item: `stowed` for one
/// put away (like [`Event::PickedUp`]), [`Event::NoRoom`] for one left.
///
/// `impl Fn(ItemRef) -> Event` means "any function from an item to an
/// event"; an enum variant like `Event::PickedUp` is one.
fn stow_all(
    worn: &mut [Item],
    items: Vec<Item>,
    ctx: ItemContext,
    stowed: impl Fn(ItemRef) -> Event,
) -> (Vec<Item>, Vec<Event>) {
    let mut left = Vec::new();
    let mut events = Vec::new();
    for item in items {
        let id = item.id();
        match item::stow(worn, item, ctx) {
            Ok(()) => events.push(stowed(id)),
            Err(item) => {
                left.push(item);
                events.push(Event::NoRoom(id));
            }
        }
    }
    (left, events)
}

/// Something the player wants to do. Front-ends turn key presses into these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Move(Dir),
    Wait,
    /// Use the stairs you're standing on.
    Climb(Vertical),
    /// Do action number `action` (its place in the world's list of
    /// actions) to the tile at `at`, from the interact menu (D36) or a
    /// shortcut key. The same rules the menu shows are checked again here.
    Interact {
        at: Pos,
        action: u16,
    },
    /// Drop a carried item onto the floor where you stand.
    Drop(ItemPath),
    /// Make something by craft number `craft` (its place in the world's
    /// list of crafts), from what's in your pockets or in furniture within
    /// reach (D56, D57).
    Craft(u16),
    /// The same, choosing what it's made from (D84): for each row of what
    /// the craft uses, in order, the kind and material of item to use, or
    /// `None` to let the world pick as `Craft` does. Rows past
    /// [`PICK_ROWS`] are always the world's pick.
    CraftWith {
        craft: u16,
        picks: Picks,
    },
    /// Put the carried item at `item` somewhere else: into the furniture
    /// (a locker, say) covering a tile within [`REACH`] (D57), or into
    /// another of your pockets (D62).
    Store {
        item: ItemPath,
        into: Place,
    },
    /// Load, unload or switch `item`, something you carry or wear that
    /// runs on a power cell (D59) or breathes from an O₂ canister (D67).
    Power {
        item: Gear,
        act: PowerAct,
    },
    /// Put something on, or take something off (D61).
    Dress(Dress),
    /// Come to after blacking out, beside the furniture that revives you
    /// (your stasis chamber), with everything you wore and carried
    /// (D63). Does nothing while you're awake, or if nothing can revive
    /// you.
    WakeUp,
    /// Sleep where you are until you're rested, or something wakes you
    /// (D80).
    Sleep,
    /// Take the one item at `.0`, lying or inside furniture within reach,
    /// into the first of your pockets it fits in (D81).
    Take(ItemAt),
    /// Build construction number `construction` (its place in the world's
    /// list of constructions) with its first tile at `at`, beside you
    /// (D75).
    Build {
        construction: u16,
        at: Pos,
    },
    /// The same, choosing what it's built from (D84), as
    /// [`Command::CraftWith`] does for a craft.
    BuildWith {
        construction: u16,
        at: Pos,
        picks: Picks,
    },
}

/// How many rows of a craft's ingredients can be chosen (D84): as many as
/// the shipped craft with the most has.
pub const PICK_ROWS: usize = 4;

/// What to make a craft from, a row at a time: see [`Command::CraftWith`].
/// A fixed-size array, so a `Command` stays small and can be copied.
pub type Picks = [Option<ItemRef>; PICK_ROWS];

/// Putting on or taking off clothes (and packs): one thing per slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dress {
    /// Put on the item at `.0`: one you carry, or one lying within reach.
    PutOn(ItemAt),
    /// Take off worn item number `.0` (its place in [`World::worn`]): it
    /// goes in a pocket if it fits, or at your feet, with whatever is in
    /// its own pockets still inside.
    TakeOff(usize),
}

/// Where an item you could take or put on is: in a pocket, lying on the
/// floor (its place in [`World::floor_items`]), or inside furniture (item
/// number `index` in piece number `piece` of [`World::furniture`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemAt {
    Carried(ItemPath),
    Floor(usize),
    Inside { piece: usize, index: usize },
}

/// Something on you: worn item number `.0` (its place in
/// [`World::worn`]), or an item in a pocket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gear {
    Worn(usize),
    Carried(ItemPath),
}

/// Where a carried item can be put.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// Into the furniture covering the tile at `.0`, like a locker beside
    /// you.
    Furniture(Pos),
    /// Into pocket number `pocket` of worn item number `worn`.
    Pocket { worn: usize, pocket: usize },
    /// Onto the floor of the tile at `.0`: your own, or one beside you
    /// that you could stand on (D81).
    Floor(Pos),
}

/// What to do with something that runs on a power cell, or breathes from
/// an O₂ canister: either goes in the same slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerAct {
    /// Load the fullest cell (or canister) you carry that it takes,
    /// swapping out the one in it, if any.
    Reload,
    /// Take its cell (or canister) out, into your pockets.
    Unload,
    /// Switch it (a light) on or off.
    Switch,
}

/// Where an item at hand is, so it can be found again to change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spot {
    /// Worn item number `.0`.
    Worn(usize),
    /// In a pocket.
    Carried(ItemPath),
    /// Item number `index` inside furniture piece number `piece`.
    Inside { piece: usize, index: usize },
}

/// The item at `spot`, to change. A free function over the two fields it
/// needs, so the rest of the world (like its content) can be read
/// meanwhile.
fn item_at_mut<'a>(
    worn: &'a mut [Item],
    furniture: &'a mut Furnishings,
    spot: Spot,
) -> Option<&'a mut Item> {
    match spot {
        Spot::Worn(i) => worn.get_mut(i),
        Spot::Carried(path) => item::get_mut(worn, path),
        Spot::Inside { piece, index } => furniture.number_mut(piece)?.contents.get_mut(index),
    }
}

/// Something that happened, for the front-end to show or log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Moved {
        to: Pos,
    },
    /// The player tried to walk into something solid. No time passes.
    Bumped {
        at: Pos,
        tile: Tile,
    },
    /// The player tried to walk off the edge of the map. No time passes.
    BlockedByEdge,
    /// The player used stairs and arrived at `to`, one deck up or down.
    Climbed {
        to: Pos,
        way: Vertical,
    },
    /// The player tried to climb without standing on the right stairs. No
    /// time passes.
    NoStairs {
        way: Vertical,
    },
    Waited,
    /// A background noise from the ship, heard while time passes.
    Ambient(Sound),
    /// The space the player is in lost air to vacuum during this action.
    AirEscaping,
    /// The player's breath fell to, or recovered past, a level worth a
    /// warning.
    Breath(BreathLevel),
    /// The player's warmth fell to, or recovered past, a level worth a
    /// warning.
    Warmth(WarmthLevel),
    /// The player's breath or warmth ran out: they've blacked out, and the
    /// world takes no more commands.
    BlackedOut(Cause),
    /// Action number `action` couldn't be done, and why. No time passes.
    Unable {
        action: u16,
        blocked: Blocked,
    },
    /// The player picked this item up and put it in a pocket.
    PickedUp(ItemRef),
    /// The player took this item out of a piece of furniture (of kind
    /// number `from`, like a locker) and put it in a pocket.
    TookOut {
        item: ItemRef,
        from: u16,
    },
    /// This item fits in none of the player's pockets, so it stays put.
    NoRoom(ItemRef),
    /// The player dropped this item where they stand.
    Dropped(ItemRef),
    /// There's no item where a drop asked for one. No time passes.
    NothingToDrop,
    /// The player put this item down on the floor of the tile at `at`,
    /// beside them (D81).
    DroppedBeside {
        item: ItemRef,
        at: Pos,
    },
    /// The player put this item into a piece of furniture of kind number
    /// `into` (a locker, say).
    Stored {
        item: ItemRef,
        into: u16,
    },
    /// The player moved this item into pocket number `pocket` of worn item
    /// number `worn`.
    Pocketed {
        item: ItemRef,
        worn: usize,
        pocket: usize,
    },
    /// The player couldn't put an item away, or move it to another
    /// pocket, and `blocked` says why. No time passes.
    CannotStore(Blocked),
    /// The player loaded a cell holding `charge_kj` kJ into this item.
    Reloaded {
        item: ItemRef,
        /// How full what was loaded is: kJ for a cell, ml of oxygen for a
        /// canister.
        fill: u32,
    },
    /// The player took the cell out of this item.
    Unloaded(ItemRef),
    /// The player switched this light on or off.
    Switched {
        item: ItemRef,
        on: bool,
    },
    /// A light the player wears or carries went out: its cell ran flat.
    WentOut(ItemRef),
    /// The player couldn't load, unload or switch something, and
    /// `blocked` says why. No time passes.
    CannotPower(Blocked),
    /// The player put this on.
    PutOn(ItemRef),
    /// The player took this off.
    TookOff(ItemRef),
    /// The player couldn't put something on or take it off, and `blocked`
    /// says why. No time passes.
    CannotDress(Blocked),
    /// The player came to beside furniture of kind number `beside` (their
    /// stasis chamber) after blacking out.
    WokeUp {
        beside: u16,
    },
    /// Machines that had no power have it now, `lights` of them lights
    /// that have come on (decisions D66, D76).
    Powered {
        lights: u16,
    },
    /// Machines that had power have lost it, `lights` of them lights that
    /// have gone dark: a switch was turned off, a cable taken up, or the
    /// batteries ran flat. `short` if it's a brown-out: their network
    /// still has supply or charge, just not enough for them (D78).
    PoweredDown {
        lights: u16,
        short: bool,
    },
    /// The player has grown more tired, to `Tiredness` (D80): everything
    /// takes longer from now on.
    Tired(body::Tiredness),
    /// The player slept for `seconds`; `woken` if something woke them
    /// before they were rested (D80).
    Slept {
        seconds: u32,
        woken: bool,
    },
    /// The player isn't tired enough to sleep yet. No time passes.
    CannotSleep,
    /// The player has grown more uneasy, or calmer, to `level` (D88).
    Unease {
        level: body::Unease,
        rising: bool,
    },
    /// The player is too frightened to sleep (D88). No time passes.
    TooFrightenedToSleep,
    /// Something running, of kind `kind`, at `at`, has worn down past
    /// `percent` of its condition (D89).
    Worn {
        kind: PartKind,
        at: Pos,
        percent: u32,
    },
    /// Something running at `at` has worn out and broken (D89).
    BrokeDown {
        kind: PartKind,
        at: Pos,
    },
    /// The player maintained the thing at `at`, which is as good as new;
    /// `repaired` if it was broken (D89).
    Maintained {
        kind: PartKind,
        at: Pos,
        repaired: bool,
    },
    /// The player worked the hand crank at `at` for `seconds` (D78).
    Cranked {
        at: Pos,
        seconds: u32,
    },
    /// The open airlock door at `at` shut by itself before its partner
    /// opened: the airlock cycled (D69).
    Cycled {
        at: Pos,
    },
    /// Carrying an item of type number `item` for the first time taught
    /// the player `crafts` new crafts: its last ingredient they hadn't had
    /// (D56, D72). The log says so and points to the crafting screen.
    Inspired {
        item: u16,
        crafts: usize,
    },
    /// A sealed suit the player wears has started feeding them from its
    /// canister: the air around them can't be breathed (D67).
    SuitSealed,
    /// It has stopped, because the air around them can be breathed again.
    SuitOpened,
    /// The suit's canister has run down past `level`, with `seconds_left`
    /// of sealed breathing left in it.
    SuitAir {
        level: SuitAirLevel,
        seconds_left: u32,
    },
    /// The player followed a recipe for action number `action` on the tile
    /// at `at`, which was structure number `was` and is now what the
    /// recipe makes (it cut through a door, patched a crack…).
    Transformed {
        at: Pos,
        action: u16,
        was: u16,
    },
    /// The player followed a recipe for action number `action` on the
    /// furniture at `at`, of kind number `was`, and took it away (smashed
    /// it, took it apart).
    Removed {
        at: Pos,
        action: u16,
        was: u16,
    },
    /// The player followed a recipe for action number `action` on the
    /// cable at `at`, which was cable kind number `was`, and changed it
    /// (mended it, switched it) or took it out (D76).
    Rewired {
        at: Pos,
        action: u16,
        was: u16,
    },
    /// This item fell to the floor: given by a recipe, spilled out of
    /// furniture taken away, or made with no room to carry it.
    Fell(ItemRef),
    /// The player made this item by craft number `craft`, and put it in
    /// a pocket.
    Crafted {
        craft: u16,
        item: ItemRef,
    },
    /// The player couldn't make anything by craft number `craft`, and
    /// `blocked` says why. No time passes.
    CannotCraft {
        craft: u16,
        blocked: Blocked,
    },
    /// Carrying an item of type number `item` for the first time taught
    /// the player `builds` new constructions (D75), as `Inspired` does
    /// for crafts.
    InspiredToBuild {
        item: u16,
        builds: usize,
    },
    /// The player built construction number `construction`, its first
    /// tile at `at`.
    Built {
        construction: u16,
        at: Pos,
    },
    /// The player couldn't build construction number `construction`, and
    /// `blocked` says why. No time passes.
    CannotBuild {
        construction: u16,
        blocked: Blocked,
    },
}

/// Noises the dead ship makes. Pure atmosphere for now. Later, sounds will
/// come from real things (a pump, a breach, something in the vents).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    VentTick,
    HullCreak,
    DistantClang,
    CoolantDrip,
}

impl Sound {
    pub const ALL: [Sound; 4] = [
        Sound::VentTick,
        Sound::HullCreak,
        Sound::DistantClang,
        Sound::CoolantDrip,
    ];
}

// How long each action takes, in seconds (decision D29). The world is
// simulated one second at a time, so an action that takes 20 seconds lets
// 20 seconds of air, heat and everything else happen.

/// One step across flat floor: 1 m.
pub const STEP_SECONDS: u64 = 3;
/// One diagonal step: about 1.4 m, so about 1.4 times as long.
pub const DIAGONAL_STEP_SECONDS: u64 = 4;
/// Climbing a ladder to the next deck.
pub const CLIMB_SECONDS: u64 = 20;
/// Waiting (`.`): a short pause.
pub const WAIT_SECONDS: u64 = 5;
/// Dropping an item. (Actions on tiles, like opening a door or picking
/// something up, say how long they take in `data/actions/` and
/// `data/recipes/`.)
pub const DROP_SECONDS: u64 = 1;
/// Putting an item into a locker or another container.
pub const STORE_SECONDS: u64 = 2;
/// Taking one item from the floor or out of a container (D81): as long as
/// the shipped pick-up and take-out actions take for each item.
pub const TAKE_SECONDS: u64 = 2;
/// Moving an item from one of your pockets to another.
pub const POCKET_SECONDS: u64 = 2;
/// Loading a cell into something, swapping out the old one.
pub const RELOAD_SECONDS: u64 = 10;
/// Taking a cell out of something.
pub const UNLOAD_SECONDS: u64 = 5;
/// Switching a light on or off.
pub const SWITCH_SECONDS: u64 = 1;
/// Putting on a piece of clothing, boots or a pack.
pub const PUT_ON_SECONDS: u64 = 20;
/// Taking one off.
pub const TAKE_OFF_SECONDS: u64 = 10;
/// How long you're out after blacking out, before you come to beside your
/// stasis chamber (decision D63).
pub const WAKE_SECONDS: u64 = 1800;

/// How far you can reach into furniture, in steps: the tiles right around
/// you (and your own). You can put things in furniture that close, and
/// what's inside counts for crafts and recipes as if it were in your
/// pockets (decision D57).
pub const REACH: u32 = 1;

/// Each second has a 1 in this many chance of an ambient sound, so about
/// one sound every 25 seconds.
const AMBIENT_ONE_IN: u32 = 25;

/// Everything about the game at one moment.
///
/// This struct *is* the save game: everything in it is written to the save
/// file, and nothing else is (see `save.rs`). So any new piece of game state
/// goes here, and into [`World::state_hash`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct World {
    /// One name per deck, bottom to top. The map panel shows the name of
    /// the deck the player is on.
    deck_names: Vec<String>,
    map: Map,
    player: Pos,
    /// Seconds of game time since the game began.
    seconds: u64,
    /// The seed this game started from. Same seed + same commands = same game.
    seed: u64,
    ambient_rng: GameRng,
    /// Rolls how much a recipe with a random yield gives.
    salvage_rng: GameRng,
    /// The player's breath meter, 0 to [`BREATH_FULL`].
    breath: u32,
    /// The player's warmth meter, 0 to [`WARMTH_FULL`].
    warmth: u32,
    /// Every material, structure, item type and recipe, copied from
    /// `data/` when the game began and saved with it, so editing the data
    /// files never changes a game in progress (decisions D35 and D43).
    /// Tiles and items refer to entries by their place in its lists.
    content: Content,
    /// The items lying on the floor around the ship.
    floor_items: Vec<FloorItem>,
    /// Every piece of furniture standing in the ship (D53).
    furniture: Furnishings,
    /// What the player is wearing; carried items are in its pockets.
    worn: Vec<Item>,
    /// What the player has seen of the ship, and can see now (D49).
    view: View,
    /// Every kind of item the player has ever worn or carried, by number,
    /// each once, in order. A craft is known once everything it uses is
    /// here (D56).
    carried_kinds: Vec<u16>,
    /// Whether a sealed suit the player wears fed them in the last second
    /// (D67), so the log can say when it seals and when it opens.
    suit_sealed: bool,
    /// The piece of furniture (a hand crank) the player is working, while
    /// a crank action's time passes (D78). It's only ever set inside one
    /// command, so it's never saved (`skip`) and always `None` between
    /// commands.
    #[serde(skip)]
    cranking: Option<usize>,
    /// How much sleep the player needs, in points (D80): see
    /// [`body::AWAKE_RISE`].
    sleep_pressure: u64,
    /// How uneasy the player is, in points (D88): see
    /// [`body::MOST_UNEASE`].
    unease: u64,
    /// While the player sleeps, how fast their sleep pressure falls each
    /// second. Only set inside a sleep command, so never saved.
    #[serde(skip)]
    asleep: Option<u64>,
}

impl World {
    /// A new game on a loaded map, with the player at the map's `@`, the
    /// clock at 0 seconds, and all randomness derived from `seed`. The
    /// player starts out seeing what's around them.
    pub fn new(loaded: LoadedMap, seed: u64) -> Self {
        let view = View::new(loaded.map.tile_count());
        let kinds = loaded.content.furniture();
        let furniture = Furnishings::new(loaded.furniture, &loaded.map, kinds);
        let mut world = Self {
            deck_names: loaded.deck_names,
            map: loaded.map,
            player: loaded.player_start,
            seconds: 0,
            seed,
            ambient_rng: GameRng::new(seed, Stream::Ambient),
            salvage_rng: GameRng::new(seed, Stream::Salvage),
            breath: BREATH_FULL,
            warmth: WARMTH_FULL,
            content: loaded.content,
            floor_items: loaded.floor_items,
            furniture,
            worn: loaded.worn,
            view,
            carried_kinds: Vec::new(),
            suit_sealed: false,
            cranking: None,
            sleep_pressure: 0,
            unease: 0,
            asleep: None,
        };
        world.remember_carried();
        world.refresh_kept();
        world.refresh_view();
        world
    }

    /// Works out what the map keeps (the layout and the wiring, D90) if
    /// either is missing, so that between commands both are always there:
    /// the screen's surveys and power checks then read them rather than
    /// each working them out again. Done when a world is made or loaded,
    /// and at the end of every command (one that changes a tile throws
    /// them away). It's the work the next second would do anyway.
    fn refresh_kept(&mut self) {
        self.refresh_wiring();
        self.map.refresh_layout();
    }

    /// Works out what the player can see from where they stand now, and
    /// remembers it. Done after every command, since anything that changes
    /// (where you are, a door, an item) changes what you see.
    fn refresh_view(&mut self) {
        let lights = self.lights();
        // These are all different fields of `self` from `self.view`, so
        // they can be read while the view changes.
        let (map, furniture, items) = (&self.map, &self.furniture, &self.floor_items);
        let kinds = self.content.furniture();
        let kind_at = |p: Pos| furniture.at(map, p).map(|piece| piece.kind);
        let blocks = |p: Pos| {
            let tall = kind_at(p).and_then(|k| kinds.get(usize::from(k)));
            map.get(p).is_none_or(Tile::blocks_sight) || tall.is_some_and(|k| k.blocks_sight)
        };
        let scene = Scene {
            map,
            blocks: &blocks,
            lights: &lights,
            furniture: &kind_at,
            top_item: &|p| items.iter().find(|f| f.at == p).map(|f| f.item.kind),
        };
        self.view.refresh(&scene, self.player);
    }

    /// Every light on the player's deck (only those can light what the
    /// player sees): structures that give light, items lying there that
    /// do, and the brightest thing the player wears or carries.
    fn lights(&self) -> Vec<Light> {
        let z = self.player.z;
        let light_of = |item: &Item| power::light_now(item, self.content.item_types());
        // A light that draws power stays dark without it (D66, D76).
        let grid = self.power_grid();
        let built = self.map.positions().filter(|p| p.z == z).map(|at| {
            let reach = self.map.get(at).map_or(0, |tile| tile.light);
            let dark = reach > 0 && self.is_unpowered_in(&grid, at);
            Light {
                at,
                reach: if dark { 0 } else { reach },
            }
        });
        let lying = self
            .floor_items
            .iter()
            .filter(|f| f.at.z == z)
            .map(|f| Light {
                at: f.at,
                reach: light_of(&f.item),
            });
        let held = self
            .worn
            .iter()
            .chain(self.carried().into_iter().map(|(_, item)| item));
        let carried = Light {
            at: self.player,
            reach: held.map(light_of).max().unwrap_or(0),
        };
        built
            .chain(lying)
            .chain([carried])
            .filter(|light| light.reach > 0)
            .collect()
    }

    /// Whether the tile at `p` is lit right now. Only the player's deck is
    /// ever lit: light elsewhere can't be seen.
    pub fn is_lit(&self, p: Pos) -> bool {
        self.view.is_lit(&self.map, p)
    }

    /// Every piece of furniture in the ship.
    pub fn furniture(&self) -> &[Piece] {
        self.furniture.pieces()
    }

    /// The piece of furniture covering the tile at `p`, if any.
    pub fn furniture_at(&self, p: Pos) -> Option<&Piece> {
        self.furniture.at(&self.map, p)
    }

    /// The kind of furniture covering the tile at `p`, if any.
    pub fn furniture_kind_at(&self, p: Pos) -> Option<&FurnitureType> {
        let piece = self.furniture_at(p)?;
        self.content.furniture().get(usize::from(piece.kind))
    }

    /// A free place to stand, including furniture covering the tile.
    fn can_stand_at(&self, p: Pos) -> bool {
        self.map.get(p).is_some_and(Tile::is_walkable) && !self.furniture_in_the_way(p)
    }

    /// Whether furniture at `p` is in the way of walking there.
    fn furniture_in_the_way(&self, p: Pos) -> bool {
        self.furniture_kind_at(p).is_some_and(|k| !k.walkable)
    }

    /// Whether the player can see the tile at `p` right now.
    pub fn is_visible(&self, p: Pos) -> bool {
        self.view.is_visible(&self.map, p)
    }

    /// What the player remembers of the tile at `p` (the last they saw of
    /// it), if they've ever seen it. For a tile in view, it's as it is now.
    pub fn remembered(&self, p: Pos) -> Option<Remembered> {
        self.view.remembered(&self.map, p)
    }

    /// The name of the deck the player is on, like "Stasis bay".
    pub fn area_name(&self) -> &str {
        self.deck_name(self.player.z)
    }

    /// The name of deck `z`, or `""` if there's no such deck.
    pub fn deck_name(&self, z: i32) -> &str {
        usize::try_from(z)
            .ok()
            .and_then(|z| self.deck_names.get(z))
            .map_or("", String::as_str)
    }

    pub fn map(&self) -> &Map {
        &self.map
    }

    /// What the tile at `p` is made of, or `None` off the map.
    pub fn material_at(&self, p: Pos) -> Option<&Material> {
        let index = self.map.material_index(p)?;
        self.materials().get(usize::from(index))
    }

    /// The items lying at `p`, in the order they were put there.
    pub fn items_at(&self, p: Pos) -> impl Iterator<Item = &Item> {
        self.floor_items
            .iter()
            .filter(move |f| f.at == p)
            .map(|f| &f.item)
    }

    /// Every item lying on the floor.
    pub fn floor_items(&self) -> &[FloorItem] {
        &self.floor_items
    }

    /// What the player is wearing (carried items are in its pockets).
    pub fn worn(&self) -> &[Item] {
        &self.worn
    }

    /// Every carried item and where it is: worn item by worn item, pocket
    /// by pocket, in order. What the inventory screen lists.
    pub fn carried(&self) -> Vec<(ItemPath, &Item)> {
        self.worn
            .iter()
            .enumerate()
            .flat_map(|(worn, wearing)| item::pocketed(worn, wearing))
            .collect()
    }

    /// How many items of type number `kind` the player carries.
    pub fn carried_count(&self, kind: u16) -> u32 {
        self.carried_count_tagged(kind, None)
    }

    /// How many items of type number `kind` the player carries, counting
    /// only those made of a material tagged `tag`, if there is one.
    pub fn carried_count_tagged(&self, kind: u16, tag: Option<&str>) -> u32 {
        let wanted = wanted_items(self.content.materials(), kind, tag);
        let n = self
            .carried()
            .iter()
            .filter(|(_, item)| wanted(item))
            .count();
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    /// The number of the item type with this id, if there is one.
    pub fn item_type_index(&self, id: &str) -> Option<u16> {
        self.content.item_type_index(id)
    }

    /// Every kind of item in this game.
    pub fn item_types(&self) -> &[ItemType] {
        self.content.item_types()
    }

    /// Everything this game is made of.
    pub fn content(&self) -> &Content {
        &self.content
    }

    /// The item types and materials together, for working out an item's
    /// weight and whether it fits a pocket.
    pub fn item_context(&self) -> ItemContext<'_> {
        ItemContext {
            types: self.content.item_types(),
            materials: self.content.materials(),
        }
    }

    /// What the tile at `p` is, or `None` off the map.
    pub fn structure_at(&self, p: Pos) -> Option<&Structure> {
        let index = self.map.structure_index(p)?;
        self.structures().get(usize::from(index))
    }

    /// Every structure in this game, in the order tiles refer to them.
    pub fn structures(&self) -> &[Structure] {
        self.content.structures()
    }

    /// What look mode says about the structure at `p`: its description,
    /// or, while it needs power and has none, its unpowered one.
    pub fn structure_description(&self, p: Pos) -> Option<&str> {
        let structure = self.structure_at(p)?;
        let unpowered = structure
            .unpowered_description
            .as_deref()
            .filter(|_| self.is_unpowered(p));
        Some(unpowered.unwrap_or(&structure.description))
    }

    /// Every material in this game, in the order tiles refer to them.
    pub fn materials(&self) -> &[Material] {
        self.content.materials()
    }

    /// The materials, changeable, for tests in other modules.
    #[cfg(test)]
    pub(crate) fn materials_mut(&mut self) -> &mut Vec<Material> {
        self.content.materials_mut()
    }

    pub fn player(&self) -> Pos {
        self.player
    }

    /// Seconds of game time since the game began.
    pub fn seconds(&self) -> u64 {
        self.seconds
    }

    /// The date and time on the ship's clock: [`SHIP_START`] plus the
    /// seconds that have passed.
    pub fn now(&self) -> DateTime {
        SHIP_START.plus_seconds(self.seconds)
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Carries out one command and reports what happened.
    ///
    /// This is the *only* place the world changes, and the only place time
    /// moves forward (decision D7). An action that fails, like bumping a
    /// wall, costs no time.
    pub fn apply(&mut self, command: Command) -> Vec<Event> {
        // The grid is worked out several times a command (which machines
        // had power before and after, the lights): keep the wiring for
        // all of them, and again after the command changes anything.
        self.refresh_wiring();
        let powered_before = self.powered_machines();
        // A blacked-out player can only wake up.
        let mut events = if self.is_conscious() {
            self.act(command)
        } else if command == Command::WakeUp {
            self.wake_up()
        } else {
            return Vec::new();
        };
        self.refresh_kept();
        events.extend(self.power_changes(&powered_before));
        events.extend(self.remember_carried());
        self.refresh_view();
        events
    }

    /// Does `command` for a player who's awake.
    fn act(&mut self, command: Command) -> Vec<Event> {
        match command {
            Command::Move(dir) => self.walk(dir),
            Command::Climb(way) => self.climb(way),
            Command::Interact { at, action } => self.interact(at, action),
            Command::Craft(craft) => self.craft(craft, &[]),
            Command::Build { construction, at } => self.build(construction, at, &[]),
            Command::Wait => {
                let mut events = vec![Event::Waited];
                self.pass_seconds(WAIT_SECONDS, &mut events);
                events
            }
            // Already awake: nothing to do.
            Command::WakeUp => Vec::new(),
            Command::Sleep => self.sleep(),
            // The rest are about your own things, handled in their own
            // function so this `match` stays under the complexity limit.
            _ => self.handle_gear(command),
        }
    }

    /// Does a command about what you carry and wear: dropping, putting
    /// away, loading and switching, dressing.
    fn handle_gear(&mut self, command: Command) -> Vec<Event> {
        match command {
            Command::Drop(path) => self.drop_item(path),
            Command::Store { item, into } => self.store(item, into),
            Command::Power { item, act } => self.power(item, act),
            Command::Dress(dress) => self.dress(dress),
            Command::Take(at) => self.take(at),
            Command::CraftWith { craft, picks } => self.craft(craft, &picks),
            Command::BuildWith {
                construction,
                at,
                picks,
            } => self.build(construction, at, &picks),
            // `act` sends only the commands above here.
            _ => Vec::new(),
        }
    }

    /// Where you'd come to after blacking out (decision D63): the first
    /// free tile around the first furniture that revives (your stasis
    /// chamber), looking around each of its tiles in turn. `None` if
    /// there's no such furniture left, or nowhere free around it.
    pub fn wake_spot(&self) -> Option<(Pos, u16)> {
        let kinds = self.content.furniture();
        let revives = |p: &&Piece| kinds.get(usize::from(p.kind)).is_some_and(|k| k.revives);
        let piece = self.furniture.pieces().iter().find(revives)?;
        let kind = &kinds[usize::from(piece.kind)];
        let around = piece.tiles(kind).flat_map(|t| Dir::ALL.map(|d| t.step(d)));
        let mut free = around.filter(|&p| self.can_stand_at(p));
        free.next().map(|p| (p, piece.kind))
    }

    /// Whether you're within reach of furniture that revives you, like your
    /// stasis chamber: the lifepod's emergency air line and heater keep you
    /// breathing and warm there, however thin or cold the air around it
    /// (decisions D15, D63). It's enough to come round and recover, not to
    /// live on.
    fn beside_lifepod(&self) -> bool {
        self.beside_furniture(|k| u32::from(k.revives)) > 0
    }

    /// The most `what` gives of any furniture standing on or around the
    /// player's tile, or 0: whether a lifepod is beside them, or how fast
    /// one refills a suit's canister.
    fn beside_furniture(&self, what: impl Fn(&FurnitureType) -> u32) -> u32 {
        // The tiles around you, seen or not: an air line doesn't need
        // light. (What you can see isn't worked out again until a command
        // ends, and waking up moves you partway through one.)
        let kinds = self.content.furniture();
        let around = std::iter::once(self.player).chain(Dir::ALL.map(|d| self.player.step(d)));
        around
            .filter_map(|p| self.furniture.at(&self.map, p))
            .filter_map(|piece| kinds.get(usize::from(piece.kind)))
            .map(what)
            .max()
            .unwrap_or(0)
    }

    /// Comes to beside your stasis chamber, breath and warmth restored and
    /// everything you had still on you, after being out for
    /// [`WAKE_SECONDS`]; or nothing, if nothing can revive you.
    fn wake_up(&mut self) -> Vec<Event> {
        let Some((at, beside)) = self.wake_spot() else {
            return Vec::new();
        };
        self.player = at;
        self.breath = BREATH_FULL;
        self.warmth = WARMTH_FULL;
        self.calm_on_waking();
        // Beside the chamber now: see that, not where you fell.
        self.refresh_view();
        let mut while_out = Vec::new();
        self.pass_seconds(WAKE_SECONDS, &mut while_out);
        // Out cold, you heard none of the ship's noises; anything else (air
        // hissing out, a light gone flat) you notice as you come to.
        let noticed = while_out
            .into_iter()
            .filter(|e| !matches!(e, Event::Ambient(_)));
        std::iter::once(Event::WokeUp { beside })
            .chain(noticed)
            .collect()
    }

    /// Adds every kind of item the player wears or carries now to the
    /// kinds they've ever carried. Done after every command, since that's
    /// the only way anything comes into your pockets. Returns an
    /// `Inspired` event for each new kind that taught them crafts, and an
    /// `InspiredToBuild` for each that taught them constructions.
    fn remember_carried(&mut self) -> Vec<Event> {
        let carried = self.carried().into_iter().map(|(_, item)| item.kind);
        let now: Vec<u16> = self.worn.iter().map(|i| i.kind).chain(carried).collect();
        now.into_iter()
            .flat_map(|kind| self.remember_kind(kind))
            .collect()
    }

    /// Adds item type number `kind` to the kinds ever carried, if it's
    /// new, with an event for what that taught: crafts, constructions,
    /// both or neither.
    fn remember_kind(&mut self, kind: u16) -> Vec<Event> {
        // `binary_search` on a sorted list finds a value, or says where it
        // would go (`Err(place)`), which keeps the list in order. `let
        // Err(place) = … else` stops here if it's already there.
        let Err(place) = self.carried_kinds.binary_search(&kind) else {
            return Vec::new();
        };
        let (crafts, builds) = (self.known_crafts().len(), self.known_constructions().len());
        self.carried_kinds.insert(place, kind);
        let crafts = self.known_crafts().len() - crafts;
        let builds = self.known_constructions().len() - builds;
        let taught_crafts = (crafts > 0).then_some(Event::Inspired { item: kind, crafts });
        let taught_builds = (builds > 0).then_some(Event::InspiredToBuild { item: kind, builds });
        taught_crafts.into_iter().chain(taught_builds).collect()
    }

    /// Whether the player has ever worn or carried an item of type number
    /// `kind`.
    pub fn has_carried(&self, kind: u16) -> bool {
        self.carried_kinds.binary_search(&kind).is_ok()
    }

    /// The crafts the player knows, by number, in list order: those using
    /// any kind of item they've carried at some time (D82).
    pub fn known_crafts(&self) -> Vec<u16> {
        (0..)
            .zip(self.content.crafts())
            .filter(|(_, craft)| self.knows(craft))
            .map(|(number, _)| number)
            .collect()
    }

    /// Whether the player knows `craft`: they've carried something it uses.
    fn knows(&self, craft: &Craft) -> bool {
        self.knows_uses(&craft.uses)
    }

    /// Whether the player has carried any kind of item in `uses`, which is
    /// what knowing a craft or a construction takes (D82): one piece is
    /// enough to give you the idea, and the crafting and build screens
    /// then show what else it needs, as something to look for. Something
    /// that uses nothing is always known.
    fn knows_uses(&self, uses: &[Use]) -> bool {
        uses.is_empty()
            || uses.iter().any(|used| {
                self.content
                    .item_type_index(&used.item)
                    .is_some_and(|kind| self.has_carried(kind))
            })
    }

    /// Why craft number `craft` can't be made now, if it can't: there's no
    /// such craft, the player doesn't know it, a tool falls short, or they
    /// don't have enough of something it uses at hand (in their pockets or
    /// furniture within reach), in that order.
    pub fn craft_blocked(&self, craft: u16) -> Option<Blocked> {
        self.craft_blocked_picked(craft, &[])
    }

    /// The same, making it from `picks` (see [`Command::CraftWith`]).
    pub fn craft_blocked_picked(&self, craft: u16, picks: &[Option<ItemRef>]) -> Option<Blocked> {
        let Some(craft) = self.content.crafts().get(usize::from(craft)) else {
            return Some(Blocked::NotPossible);
        };
        if !self.knows(craft) {
            return Some(Blocked::NotKnown);
        }
        interact::short_of(self, &craft.needs, self.craft_seconds(craft))
            .or_else(|| self.ingredients_picked(&craft.uses, picks).err())
    }

    /// What could make each row of what craft number `craft` uses (D84):
    /// every different kind and material of item at hand that there's
    /// enough of to fill that row by itself, with how many there are. A
    /// row with two or more is a choice to offer. Empty for no such craft.
    pub fn craft_choices(&self, craft: u16) -> Vec<Vec<(ItemRef, u32)>> {
        let crafts = self.content.crafts();
        crafts
            .get(usize::from(craft))
            .map_or_else(Vec::new, |c| self.choices_for(&c.uses))
    }

    /// For each row of `uses`, every different kind and material of item
    /// at hand there's enough of to fill it alone, with how many.
    pub(super) fn choices_for(&self, uses: &[Use]) -> Vec<Vec<(ItemRef, u32)>> {
        let stock = self.stock();
        let rows = uses.iter();
        rows.map(|used| ingredients::varieties(&self.content, used, &stock))
            .collect()
    }

    /// The furniture within reach that speeds crafts up the most, if any
    /// does: a workbench (decision D71).
    pub fn workbench(&self) -> Option<&FurnitureType> {
        let kinds = self.content.furniture();
        let pieces = self.furniture.pieces();
        self.pieces_in_reach()
            .into_iter()
            .filter_map(|(number, _)| kinds.get(usize::from(pieces[number].kind)))
            .filter(|kind| kind.crafting_speed_percent > 0)
            .max_by_key(|kind| kind.crafting_speed_percent)
    }

    /// How long `craft` takes here, in seconds: its own time, or less at a
    /// workbench, which divides it by its speed (200% halves it), rounded
    /// up. Its tools work, and draw power, only for this long.
    pub fn craft_seconds(&self, craft: &Craft) -> u32 {
        let Some(bench) = self.workbench() else {
            return craft.seconds;
        };
        let speed = u64::from(bench.crafting_speed_percent);
        // u64, so a long craft times 100 can't overflow; the result is
        // never more than the craft's own time, so it fits back in a u32.
        let seconds = (u64::from(craft.seconds) * 100).div_ceil(speed);
        u32::try_from(seconds).unwrap_or(craft.seconds)
    }

    /// Makes something by craft number `number`, if nothing blocks it: the
    /// craft's time passes, its items are used up, and what it makes goes
    /// into your pockets, or falls at your feet if there's no room.
    fn craft(&mut self, number: u16, picks: &[Option<ItemRef>]) -> Vec<Event> {
        if let Some(blocked) = self.craft_blocked_picked(number, picks) {
            return vec![Event::CannotCraft {
                craft: number,
                blocked,
            }];
        }
        let craft = self.content.crafts()[usize::from(number)].clone();
        // Worked out before time passes: the workbench is beside you now.
        let seconds = self.craft_seconds(&craft);
        let ingredients = self
            .ingredients_picked(&craft.uses, picks)
            .expect("craft was checked");
        let mut events = Vec::new();
        self.pass_time(u64::from(seconds), &mut events);
        if !self.is_conscious() {
            return events;
        }
        let tools: Vec<(String, u8)> = craft.needs.clone().into_iter().collect();
        self.draw_power(&tools, seconds);
        let used = self.use_items(ingredients);
        let made = self.make(&craft, &used);
        let ctx = ItemContext {
            types: self.content.item_types(),
            materials: self.content.materials(),
        };
        let crafted = |item| Event::Crafted {
            craft: number,
            item,
        };
        let (left, stowed) = stow_all(&mut self.worn, made, ctx, crafted);
        events.extend(stowed);
        events.extend(self.drop_at(self.player, left));
        events
    }

    /// The items `craft` makes: of the made item's own material, or of
    /// the first item `used` if the craft says so.
    fn make(&self, craft: &Craft, used: &[Item]) -> Vec<Item> {
        let types = self.content.item_types();
        let kind = self
            .content
            .item_type_index(&craft.makes)
            .expect("crafts make real items");
        let own = &types[usize::from(kind)].material;
        let material = match (craft.material, used.first()) {
            (CraftMaterial::FromUsed, Some(first)) => first.material,
            _ => self
                .content
                .material_index(own)
                .expect("items are made of real materials"),
        };
        let one = Item::new(kind, material, types);
        vec![one; craft.count as usize]
    }

    fn walk(&mut self, dir: Dir) -> Vec<Event> {
        let target = self.player.step(dir);
        match self.map.get(target) {
            None => vec![Event::BlockedByEdge],
            Some(tile) if !tile.is_walkable() || self.furniture_in_the_way(target) => {
                self.bump(target, tile)
            }
            Some(_) => {
                self.player = target;
                let mut events = vec![Event::Moved { to: target }];
                let seconds = if dir.is_diagonal() {
                    DIAGONAL_STEP_SECONDS
                } else {
                    STEP_SECONDS
                };
                self.pass_time(seconds, &mut events);
                events
            }
        }
    }

    /// Walking into the solid `tile` at `at`: does the first action marked
    /// `on_bump` that can be done there (walking into a shut door opens
    /// it), or else bumps into it, which costs no time. A pressure door
    /// held shut by its breach interlock says so instead (D65), since
    /// "you bump into it" wouldn't tell you why it won't open.
    fn bump(&mut self, at: Pos, tile: Tile) -> Vec<Event> {
        let on_bump = (0..).zip(self.content.actions()).filter(|(_, a)| a.on_bump);
        let reasons: Vec<(u16, Option<Blocked>)> = on_bump
            .map(|(number, _)| (number, interact::blocked(self, at, number)))
            .collect();
        let can_do = reasons.iter().find(|(_, blocked)| blocked.is_none());
        let held = reasons
            .iter()
            .find(|(_, blocked)| *blocked == Some(Blocked::Interlocked));
        match (can_do, held) {
            (Some(&(action, _)), _) => self.interact(at, action),
            (None, Some(&(action, _))) => vec![Event::Unable {
                action,
                blocked: Blocked::Interlocked,
            }],
            (None, None) => vec![Event::Bumped { at, tile }],
        }
    }

    /// Action number `action` on the tile at `at`. If anything blocks it,
    /// nothing happens and no time passes; the event says why.
    fn interact(&mut self, at: Pos, action: u16) -> Vec<Event> {
        if let Some(blocked) = interact::blocked(self, at, action) {
            return vec![Event::Unable { action, blocked }];
        }
        // `blocked` checked the action exists. Copy out what's needed, so
        // the borrow of `self.content` ends before `self` changes.
        let rule = &self.content.actions()[usize::from(action)];
        let (effect, seconds) = (rule.effect, u64::from(rule.seconds.unwrap_or(0)));
        match effect {
            Effect::Recipe => self.follow_recipe(at, action),
            Effect::PickUp => self.pick_up(at, seconds),
            Effect::TakeOut => self.take_out(at, seconds),
            Effect::Crank => self.crank(at, seconds),
            Effect::Maintain => self.maintain(at),
        }
    }

    /// Follows the recipe for action number `action` on the tile at `at`, which the caller has
    /// checked exists and can be done (decision D40). The recipe's time
    /// passes first; if the player blacks out before it's done, nothing
    /// changes and nothing is used up. Then the items it uses come out of
    /// the player's pockets, and the tile becomes the recipe's `to`: of the
    /// same material (an aluminium door cut open leaves an aluminium frame),
    /// or of the first item used (a crack patched with steel scrap).
    fn follow_recipe(&mut self, at: Pos, action: u16) -> Vec<Event> {
        let id = &self.content.actions()[usize::from(action)].id;
        let recipe = self
            .recipe_for(id, at)
            .cloned()
            .expect("interact checked there's a recipe");
        // Which tools do the work, worked out before it changes anything.
        let rule = &self.content.actions()[usize::from(action)];
        let tools = interact::tools_used(self, at, rule);
        let ingredients = self.ingredients(&recipe.uses).expect("recipe was checked");
        // An airlock door whose partner is open cycles first (D69).
        let mut events = self.cycle_airlock(at, action);
        if !self.is_conscious() {
            return events;
        }
        self.pass_time(u64::from(recipe.seconds), &mut events);
        if !self.is_conscious() {
            return events;
        }
        self.draw_power(&tools, recipe.seconds);
        let used = self.use_items(ingredients);
        // The done line comes after everything heard while working, so
        // it's what the log ends on (then anything that fell).
        match (&recipe.to, &recipe.cable) {
            (Some(to), _) => {
                let was = self.transform(at, to, &recipe, &used);
                events.push(Event::Transformed { at, action, was });
            }
            (None, Some(_)) => events.push(self.rewire(at, action, &recipe)),
            (None, None) => events.extend(self.take_away(at, action)),
        }
        let given = self.roll_gives(&recipe);
        let drop = if self.can_stand_at(at) {
            at
        } else {
            self.player
        };
        events.extend(self.drop_at(drop, given));
        events
    }

    /// Before the airlock door at `at` opens onto a breach, the other open
    /// doors of its airlock shut, each by its own closing recipe and in its
    /// time (D69). Nothing happens if it can open as it is.
    fn cycle_airlock(&mut self, at: Pos, action: u16) -> Vec<Event> {
        let rule = &self.content.actions()[usize::from(action)];
        let mut events = Vec::new();
        let Some(limit) = airlock::opening_limit(self, at, rule) else {
            return events;
        };
        if !airlock::bleeds(&self.map.survey(), at, limit) {
            return events;
        }
        for (partner, recipe) in airlock::partners_to_shut(self, at, limit) {
            self.pass_time(u64::from(recipe.seconds), &mut events);
            if !self.is_conscious() {
                return events;
            }
            let to = recipe.to.as_deref().unwrap_or_default();
            self.transform(partner, to, &recipe, &[]);
            events.push(Event::Cycled { at: partner });
        }
        events
    }

    /// Turns the tile at `at` into the structure `to`: of the same
    /// material, or of the first item `used` if the recipe says so.
    /// Returns the number of the structure it was.
    fn transform(&mut self, at: Pos, to: &str, recipe: &Recipe, used: &[Item]) -> u16 {
        let was = self.map.structure_index(at).unwrap_or(0);
        if recipe.material == RecipeMaterial::FromUsed
            && let Some(first) = used.first()
        {
            self.map.set_material(at, first.material);
        }
        let to = self.structure_index_of(to);
        let tile = self.structures()[usize::from(to)].tile();
        self.map.place(at, to, tile);
        was
    }

    /// Changes the cable at `at` (which the recipe checked is there) into
    /// the recipe's `cable_to`, or takes it out if it has none (D76).
    fn rewire(&mut self, at: Pos, action: u16, recipe: &Recipe) -> Event {
        let was = self.map.cable_at(at).unwrap_or_default();
        let to = recipe.cable_to.as_deref();
        let now = to.and_then(|id| self.content.cable_index(id));
        self.map.set_cable(at, now);
        Event::Rewired { at, action, was }
    }

    /// Takes away the furniture at `at` (which the recipe checked is
    /// there), spilling what was inside it on the floor.
    fn take_away(&mut self, at: Pos, action: u16) -> Vec<Event> {
        let kinds = self.content.furniture();
        let piece = self.furniture.remove_at(&self.map, at, kinds);
        let (was, inside) = piece.map(|p| (p.kind, p.contents)).unwrap_or_default();
        let mut events = vec![Event::Removed { at, action, was }];
        events.extend(self.drop_at(at, inside));
        events
    }

    /// What `recipe` gives this time: every item it lists, in the material
    /// it says (or the item's own), as many as it says or as the salvage
    /// dice roll for a range.
    fn roll_gives(&mut self, recipe: &Recipe) -> Vec<Item> {
        let mut given = Vec::new();
        for give in &recipe.gives {
            let types = self.content.item_types();
            let kind = self
                .content
                .item_type_index(&give.item)
                .expect("recipes give real items");
            let material_id = give
                .material
                .as_deref()
                .unwrap_or(&types[usize::from(kind)].material);
            let material = self
                .content
                .material_index(material_id)
                .expect("recipes give real materials");
            let (least, most) = give.count.range();
            let count = least + self.salvage_rng.below(most - least + 1);
            let one = Item::new(kind, material, types);
            given.extend(std::iter::repeat_n(one, count as usize));
        }
        given
    }

    /// Lays `items` on the floor at `at`, one `Fell` event each.
    fn drop_at(&mut self, at: Pos, items: Vec<Item>) -> Vec<Event> {
        let events = items.iter().map(|item| Event::Fell(item.id())).collect();
        self.floor_items
            .extend(items.into_iter().map(|item| FloorItem { at, item }));
        events
    }

    /// Resolve the ingredients before work begins, while the same lockers
    /// that were available in the preview are still within reach.
    pub(crate) fn ingredients(&self, uses: &[Use]) -> Result<Vec<(Stock, usize)>, Blocked> {
        self.ingredients_picked(uses, &[])
    }

    /// The same, using for each row of `uses` only items just like its
    /// pick, where it has one (D84).
    pub(super) fn ingredients_picked(
        &self,
        uses: &[Use],
        picks: &[Option<ItemRef>],
    ) -> Result<Vec<(Stock, usize)>, Blocked> {
        if uses.is_empty() {
            return Ok(Vec::new());
        }
        ingredients::plan(&self.content, uses, picks, &self.stock())
    }

    /// Every item at hand, as the ingredients planner sees it: in your
    /// pockets, then in each piece of furniture within reach.
    fn stock(&self) -> Vec<Stock> {
        let mut stock: Vec<_> = self
            .carried()
            .into_iter()
            .map(|(_, item)| Stock {
                piece: None,
                item: item.id(),
            })
            .collect();
        for (piece, _) in self.pieces_in_reach() {
            let pile = &self.furniture.pieces()[piece].contents;
            stock.extend(pile.iter().map(|item| Stock {
                piece: Some(piece),
                item: item.id(),
            }));
        }
        stock
    }

    /// Consume the reserved kinds and materials from their original sources.
    fn use_items(&mut self, plan: Vec<(Stock, usize)>) -> Vec<Item> {
        let mut used = Vec::new();
        for (stock, count) in plan {
            let wanted = |item: &Item| item.id() == stock.item;
            let taken = match stock.piece {
                None => item::take_matching(&mut self.worn, count, wanted),
                Some(piece) => {
                    let pile = self
                        .furniture
                        .number_mut(piece)
                        .expect("reserved locker exists");
                    item::take_from_pile(&mut pile.contents, count, wanted)
                }
            };
            used.extend(taken);
        }
        used
    }

    /// The tiles you can reach into: your own, and those right around it
    /// that you can see (see [`REACH`]).
    fn tiles_in_reach(&self) -> Vec<Pos> {
        let around = Dir::ALL.map(|dir| self.player.step(dir));
        std::iter::once(self.player)
            .chain(around)
            .filter(|&p| self.is_visible(p))
            .collect()
    }

    /// The furniture you can reach into: each piece's number (its place in
    /// the world's list) and the first of its tiles in reach, in the order
    /// [`World::tiles_in_reach`] finds them. A piece two tiles long beside
    /// you is found once.
    fn pieces_in_reach(&self) -> Vec<(usize, Pos)> {
        let mut found: Vec<(usize, Pos)> = Vec::new();
        for p in self.tiles_in_reach() {
            if let Some(number) = self.furniture.number_at(&self.map, p)
                && found.iter().all(|&(seen, _)| seen != number)
            {
                found.push((number, p));
            }
        }
        found
    }

    /// Where to reach into each container (furniture that holds things,
    /// like a locker) within reach: one tile of each, nearest first.
    pub fn containers_in_reach(&self) -> Vec<Pos> {
        let kinds = self.content.furniture();
        let pieces = self.furniture.pieces();
        self.pieces_in_reach()
            .into_iter()
            .filter(|&(number, _)| kinds[usize::from(pieces[number].kind)].holds_ml > 0)
            .map(|(_, p)| p)
            .collect()
    }

    /// Everything inside the furniture within reach.
    fn items_in_reach(&self) -> Vec<&Item> {
        let inside = self.inside_in_reach().into_iter();
        inside.map(|(_, item)| item).collect()
    }

    /// How many items of type number `kind` the player has at hand: in
    /// their pockets or in furniture within reach. With a `tag`, only those
    /// made of a material with that tag count.
    pub fn count_at_hand(&self, kind: u16, tag: Option<&str>) -> u32 {
        let wanted = wanted_items(self.content.materials(), kind, tag);
        let carried = self.carried().into_iter().map(|(_, item)| item);
        let n = carried
            .chain(self.items_in_reach())
            .filter(|item| wanted(item))
            .count();
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    /// Why the carried item at `path` can't go into the furniture at
    /// `into`, if it can't: you can't see it, it's out of reach, there's no
    /// such item or nothing there that holds things, or there's no room
    /// left inside, in that order.
    pub fn store_blocked(&self, path: ItemPath, into: Pos) -> Option<Blocked> {
        if !self.is_visible(into) {
            return Some(Blocked::CantSee);
        }
        if !self.player.steps_to(into).is_some_and(|d| d <= REACH) {
            return Some(Blocked::TooFar { reach: REACH });
        }
        let item = item::get(&self.worn, path);
        let piece = self.furniture_at(into);
        let kind = self.furniture_kind_at(into);
        match (item, piece, kind) {
            (Some(item), Some(piece), Some(kind)) if kind.holds_ml > 0 => {
                let ctx = self.item_context();
                let inside: u64 = piece.contents.iter().map(|i| ctx.volume_ml(i)).sum();
                let room = inside + ctx.volume_ml(item) <= u64::from(kind.holds_ml);
                (!room).then_some(Blocked::Full)
            }
            _ => Some(Blocked::NotPossible),
        }
    }

    /// Puts the carried item at `path` into furniture or another pocket.
    fn store(&mut self, path: ItemPath, into: Place) -> Vec<Event> {
        match into {
            Place::Furniture(at) => self.store_in_furniture(path, at),
            Place::Pocket { worn, pocket } => self.move_to_pocket(path, worn, pocket),
            Place::Floor(at) => self.drop_onto(path, at),
        }
    }

    /// Why the carried item at `path` can't go into pocket number `pocket`
    /// of worn item number `worn`, if it can't: there's no such item or
    /// pocket, or it's already in that pocket (`NotPossible`), or it
    /// doesn't fit beside what's there (`Full`) (decision D62).
    pub fn pocket_blocked(&self, path: ItemPath, worn: usize, pocket: usize) -> Option<Blocked> {
        let ctx = self.item_context();
        let item = item::get(&self.worn, path);
        let wearing = self.worn.get(worn);
        let pocket_type =
            wearing.and_then(|w| ctx.types[usize::from(w.kind)].pockets().get(pocket));
        let elsewhere = (path.worn, path.pocket) != (worn, pocket);
        match (item, wearing, pocket_type) {
            (Some(item), Some(wearing), Some(pocket_type)) if elsewhere => {
                let fits = ctx.fits(pocket_type, &wearing.pockets[pocket], item);
                (!fits).then_some(Blocked::Full)
            }
            _ => Some(Blocked::NotPossible),
        }
    }

    /// Moves the carried item at `path` into pocket number `pocket` of
    /// worn item number `worn`, if nothing blocks it.
    fn move_to_pocket(&mut self, path: ItemPath, worn: usize, pocket: usize) -> Vec<Event> {
        if let Some(blocked) = self.pocket_blocked(path, worn, pocket) {
            return vec![Event::CannotStore(blocked)];
        }
        // `pocket_blocked` checked the item and the pocket are there, and
        // they're different pockets, so taking the item out first leaves
        // the destination where it was.
        let item = item::take(&mut self.worn, path).expect("checked");
        let mut events = vec![Event::Pocketed {
            item: item.id(),
            worn,
            pocket,
        }];
        self.worn[worn].pockets[pocket].push(item);
        self.pass_time(POCKET_SECONDS, &mut events);
        events
    }

    /// Puts the carried item at `path` into the furniture at `into`, if
    /// nothing blocks it.
    fn store_in_furniture(&mut self, path: ItemPath, into: Pos) -> Vec<Event> {
        if let Some(blocked) = self.store_blocked(path, into) {
            return vec![Event::CannotStore(blocked)];
        }
        // `store_blocked` checked both are there. The two borrows are of
        // different fields of `self`, so Rust allows them together.
        let piece = self.furniture.at_mut(&self.map, into).expect("checked");
        let item = item::take(&mut self.worn, path).expect("checked");
        let mut events = vec![Event::Stored {
            item: item.id(),
            into: piece.kind,
        }];
        piece.contents.push(item);
        self.pass_time(STORE_SECONDS, &mut events);
        events
    }

    /// The index of the structure with this id. Recipes are checked on load
    /// to name only real structures, so it's always there.
    fn structure_index_of(&self, id: &str) -> u16 {
        self.content
            .structure_index(id)
            .expect("recipes name real structures")
    }

    /// The recipe for the action with id `action` at `at`, if there is
    /// one: for the furniture standing there first, then for the structure
    /// (so a crate on a doorframe doesn't hide the frame's repair).
    pub fn recipe_for(&self, action: &str, at: Pos) -> Option<&Recipe> {
        let recipes = self.content.recipes();
        let for_action = || recipes.iter().filter(move |r| r.action == action);
        let furniture = self.furniture_kind_at(at).map(|k| k.id.as_str());
        let structure = self.structure_at(at).map(|s| s.id.as_str());
        let on_furniture =
            furniture.and_then(|k| for_action().find(|r| r.furniture.as_deref() == Some(k)));
        let on_structure = || {
            let structure = structure?;
            for_action().find(|r| r.from.as_deref() == Some(structure))
        };
        // Cable comes last: a recipe for the furniture or the structure on
        // the tile is what the player means (D76).
        let on_cable = || {
            let kind = self.map.cable_at(at)?;
            let cable = self.content.cables().get(usize::from(kind))?;
            for_action().find(|r| r.cable.as_deref() == Some(cable.id.as_str()))
        };
        on_furniture.or_else(on_structure).or_else(on_cable)
    }

    /// The best level of `quality` among everything at hand, or 0 with
    /// nothing that has it, whatever the charge of their cells. A tool
    /// works from any pocket (decision D38), or from a locker beside you
    /// (D57).
    pub fn tool_level(&self, quality: &str) -> u8 {
        self.at_hand()
            .into_iter()
            .map(|(_, item)| self.level_of(item, quality))
            .max()
            .unwrap_or(0)
    }

    /// The charge `item` can draw on and the most its cell holds, in
    /// joules: a power cell's own, or that of the cell in something that
    /// runs on one. `None` for anything else, and for something with no
    /// cell in it (decision D59).
    pub fn charge(&self, item: &Item) -> Option<(u32, u32)> {
        power::charge(item, self.item_types())
    }

    /// The level of `quality` that `item` has, or 0.
    fn level_of(&self, item: &Item, quality: &str) -> u8 {
        let kind = self.item_types().get(usize::from(item.kind));
        kind.and_then(|k| k.qualities.get(quality).copied())
            .unwrap_or(0)
    }

    /// Everything at hand, with where it is: what you wear, what you
    /// carry, and what's in furniture within reach.
    pub(crate) fn at_hand(&self) -> Vec<(Spot, &Item)> {
        let worn = (0..).zip(&self.worn).map(|(i, item)| (Spot::Worn(i), item));
        let carried = self.carried().into_iter();
        let carried = carried.map(|(path, item)| (Spot::Carried(path), item));
        let pieces = self.furniture.pieces();
        let inside = self.pieces_in_reach().into_iter().flat_map(|(piece, _)| {
            let contents = (0..).zip(&pieces[piece].contents);
            contents.map(move |(index, item)| (Spot::Inside { piece, index }, item))
        });
        worn.chain(carried).chain(inside).collect()
    }

    /// The things at hand with at least `level` of `quality`, charged or
    /// not, with where they are.
    pub(crate) fn tools(&self, quality: &str, level: u8) -> Vec<(Spot, &Item)> {
        self.at_hand()
            .into_iter()
            .filter(|(_, item)| self.level_of(item, quality) >= level)
            .collect()
    }

    /// Takes the energy for `levels` of tool work lasting `seconds` out of
    /// the cells of the tools that do it (decision D59). For each level, a
    /// tool that needs no cell does it if there is one; otherwise the
    /// first whose cell covers the work pays. A tool doing two of them
    /// pays once.
    fn draw_power(&mut self, levels: &[(String, u8)], seconds: u32) {
        let types = self.content.item_types();
        let mut paying: Vec<Spot> = Vec::new();
        for (quality, level) in levels {
            let tools = self.tools(quality, *level);
            let free = tools
                .iter()
                .any(|(_, t)| power::needed_j(t, types, seconds) == 0);
            let payer = tools
                .iter()
                .find(|(_, t)| power::can_run(t, types, seconds));
            if let Some(&(spot, _)) = payer.filter(|_| !free)
                && !paying.contains(&spot)
            {
                paying.push(spot);
            }
        }
        for spot in paying {
            let item = item_at_mut(&mut self.worn, &mut self.furniture, spot);
            if let Some(item) = item {
                power::draw(item, self.content.item_types(), seconds);
            }
        }
    }

    /// Loads, unloads or switches `gear` (D59, D67). Anything that can't
    /// be done costs no time.
    fn power(&mut self, gear: Gear, act: PowerAct) -> Vec<Event> {
        let done = match act {
            PowerAct::Reload => self.reload(gear),
            PowerAct::Unload => self.unload(gear),
            PowerAct::Switch => self.switch(gear),
        };
        match done {
            Ok((mut events, seconds)) => {
                self.pass_time(seconds, &mut events);
                events
            }
            Err(blocked) => vec![Event::CannotPower(blocked)],
        }
    }

    /// The item `gear` names, if it's there.
    fn gear(&self, gear: Gear) -> Option<&Item> {
        match gear {
            Gear::Worn(i) => self.worn.get(i),
            Gear::Carried(path) => item::get(&self.worn, path),
        }
    }

    /// The same, to change.
    fn gear_mut(&mut self, gear: Gear) -> Option<&mut Item> {
        match gear {
            Gear::Worn(i) => self.worn.get_mut(i),
            Gear::Carried(path) => item::get_mut(&mut self.worn, path),
        }
    }

    /// The gear and its type, if it has a cell or canister slot.
    fn powered_at(&self, gear: Gear) -> Result<(&Item, &ItemType), Blocked> {
        let item = self.gear(gear).ok_or(Blocked::NotPossible)?;
        let kind = &self.item_types()[usize::from(item.kind)];
        kind.slot_takes()
            .map(|_| (item, kind))
            .ok_or(Blocked::NotPossible)
    }

    /// Why doing `act` to `gear` would be refused, if it would: it has no
    /// slot or switch (`NotPossible`), you carry no fuller cell, there's
    /// no cell in it, or it's flat. Front-ends ask before offering it.
    pub fn power_blocked(&self, gear: Gear, act: PowerAct) -> Option<Blocked> {
        match act {
            PowerAct::Reload => self.fuller_cell(gear).err(),
            PowerAct::Unload => self.has_cell(gear).err(),
            PowerAct::Switch => self.can_switch(gear).err(),
        }
    }

    /// The fullest carried cell (or canister) that `gear` takes, if it's
    /// fuller than the one in it.
    fn fuller_cell(&self, gear: Gear) -> Result<ItemPath, Blocked> {
        let (item, kind) = self.powered_at(gear)?;
        let types = self.content.item_types();
        let now = item.cell.as_ref().map(|c| c.fill(types));
        // `rev` then `max_by_key`: the first of the fullest, since
        // `max_by_key` keeps the last of equals.
        let fullest = self
            .carried()
            .into_iter()
            .filter(|(_, c)| kind.accepts(&types[usize::from(c.kind)]))
            .rev()
            .max_by_key(|(_, c)| c.fill(types))
            .filter(|(_, c)| now.is_none_or(|was| c.fill(types) > was))
            .map(|(cell_path, _)| cell_path);
        fullest.ok_or(Blocked::NoFullerCell)
    }

    /// Checks `gear` has a cell (or canister) in it.
    fn has_cell(&self, gear: Gear) -> Result<(), Blocked> {
        let (item, _) = self.powered_at(gear)?;
        item.cell.as_ref().map(|_| ()).ok_or(Blocked::NoCell)
    }

    /// Checks `gear` is a light that can be switched: off, or on if its
    /// cell has charge.
    fn can_switch(&self, gear: Gear) -> Result<(), Blocked> {
        let types = self.content.item_types();
        let item = self.gear(gear).ok_or(Blocked::NotPossible)?;
        if !power::is_switchable(item, types) {
            return Err(Blocked::NotPossible);
        }
        if !item.on {
            let (charge, _) = power::charge(item, types).ok_or(Blocked::NoCell)?;
            if charge == 0 {
                return Err(Blocked::Flat);
            }
        }
        Ok(())
    }

    /// Loads the fullest carried cell (or canister) that `gear` takes into
    /// it, if it's fuller than the one there; the old one goes into a
    /// pocket, or falls at your feet. Returns the events and the time.
    fn reload(&mut self, mut gear: Gear) -> Result<(Vec<Event>, u64), Blocked> {
        let cell_path = self.fuller_cell(gear)?;
        let cell = item::take(&mut self.worn, cell_path).ok_or(Blocked::NotPossible)?;
        // Taking the cell out of the same pocket, before the item, moves
        // the item up one.
        if let Gear::Carried(path) = &mut gear
            && (cell_path.worn, cell_path.pocket) == (path.worn, path.pocket)
            && cell_path.index < path.index
        {
            path.index -= 1;
        }
        let types = self.content.item_types();
        let is_canister = types[usize::from(cell.kind)].canister.is_some();
        let fill = if is_canister {
            cell.o2_ml
        } else {
            u32::try_from(power::kj(u64::from(cell.charge_j))).unwrap_or(u32::MAX)
        };
        let item = self.gear_mut(gear).ok_or(Blocked::NotPossible)?;
        let old = item.cell.replace(Box::new(cell));
        let mut events = vec![Event::Reloaded {
            item: item.id(),
            fill,
        }];
        events.extend(self.pocket_or_drop(old.map(|c| *c)));
        Ok((events, RELOAD_SECONDS))
    }

    /// Takes the cell (or canister) out of `gear` into a pocket, or at
    /// your feet if there's no room, switching it off.
    fn unload(&mut self, gear: Gear) -> Result<(Vec<Event>, u64), Blocked> {
        self.has_cell(gear)?;
        let item = self.gear_mut(gear).ok_or(Blocked::NotPossible)?;
        let cell = item.cell.take().ok_or(Blocked::NoCell)?;
        item.on = false;
        let mut events = vec![Event::Unloaded(item.id())];
        events.extend(self.pocket_or_drop(Some(*cell)));
        Ok((events, UNLOAD_SECONDS))
    }

    /// Switches the light `gear` off, or on if its cell has charge.
    fn switch(&mut self, gear: Gear) -> Result<(Vec<Event>, u64), Blocked> {
        self.can_switch(gear)?;
        let item = self.gear_mut(gear).ok_or(Blocked::NotPossible)?;
        item.on = !item.on;
        let events = vec![Event::Switched {
            item: item.id(),
            on: item.on,
        }];
        Ok((events, SWITCH_SECONDS))
    }

    /// Puts something on or takes something off (D61). Anything that
    /// can't be done costs no time.
    fn dress(&mut self, dress: Dress) -> Vec<Event> {
        let done = match dress {
            Dress::PutOn(at) => self.put_on(at),
            Dress::TakeOff(index) => self.take_off(index),
        };
        match done {
            Ok((mut events, seconds)) => {
                self.pass_time(seconds, &mut events);
                events
            }
            Err(blocked) => vec![Event::CannotDress(blocked)],
        }
    }

    /// The item at `at`, if it's there: carried, or lying or inside
    /// furniture within reach.
    fn item_at(&self, at: ItemAt) -> Option<&Item> {
        match at {
            ItemAt::Carried(path) => item::get(&self.worn, path),
            ItemAt::Floor(i) => {
                let lying = self.floor_items.get(i)?;
                self.in_reach(lying.at).then_some(&lying.item)
            }
            ItemAt::Inside { piece, index } => {
                let reachable = self.pieces_in_reach().iter().any(|&(n, _)| n == piece);
                let inside = &self.furniture.pieces().get(piece)?.contents;
                inside.get(index).filter(|_| reachable)
            }
        }
    }

    /// Whether you can reach the tile at `p`: in sight, and within
    /// [`REACH`] on your own deck.
    fn in_reach(&self, p: Pos) -> bool {
        self.is_visible(p) && self.player.steps_to(p).is_some_and(|d| d <= REACH)
    }

    /// Why the item at `at` can't be put on, if it can't: it isn't there
    /// or isn't something you wear (`NotPossible`), or something you wear
    /// already takes its slot (`Wearing`, naming it).
    pub fn put_on_blocked(&self, at: ItemAt) -> Option<Blocked> {
        let types = self.item_types();
        let slot_of = |item: &Item| types[usize::from(item.kind)].wear.as_ref().map(|w| &w.slot);
        let Some(slot) = self.item_at(at).and_then(slot_of) else {
            return Some(Blocked::NotPossible);
        };
        let in_the_way = self.worn.iter().find(|w| slot_of(w) == Some(slot));
        in_the_way.map(|w| Blocked::Wearing { item: w.kind })
    }

    /// Puts on the item at `at`, if nothing blocks it.
    fn put_on(&mut self, at: ItemAt) -> Result<(Vec<Event>, u64), Blocked> {
        if let Some(blocked) = self.put_on_blocked(at) {
            return Err(blocked);
        }
        // `put_on_blocked` checked it's there.
        let item = match at {
            ItemAt::Carried(path) => item::take(&mut self.worn, path),
            ItemAt::Floor(i) => Some(self.floor_items.remove(i).item),
            ItemAt::Inside { piece, index } => {
                let piece = self.furniture.number_mut(piece);
                piece.map(|p| p.contents.remove(index))
            }
        };
        let item = item.ok_or(Blocked::NotPossible)?;
        let events = vec![Event::PutOn(item.id())];
        self.worn.push(item);
        Ok((events, PUT_ON_SECONDS))
    }

    /// Takes off worn item number `index` into a pocket, or at your feet.
    fn take_off(&mut self, index: usize) -> Result<(Vec<Event>, u64), Blocked> {
        if index >= self.worn.len() {
            return Err(Blocked::NotPossible);
        }
        let item = self.worn.remove(index);
        let mut events = vec![Event::TookOff(item.id())];
        events.extend(self.pocket_or_drop(Some(item)));
        Ok((events, TAKE_OFF_SECONDS))
    }

    /// Everything you could put on, with where it is: what you carry, then
    /// what lies within reach, then what's in furniture within reach, if
    /// it's something you wear. (What's in the way of wearing it is
    /// [`World::put_on_blocked`].)
    pub fn wearables_at_hand(&self) -> Vec<(ItemAt, &Item)> {
        let wearable = |item: &Item| {
            let kind = self.item_types().get(usize::from(item.kind));
            kind.is_some_and(|k| k.wear.is_some())
        };
        let carried = self.carried().into_iter();
        let carried = carried.map(|(path, item)| (ItemAt::Carried(path), item));
        let lying = (0..).zip(&self.floor_items);
        let lying = lying
            .filter(|(_, f)| self.in_reach(f.at))
            .map(|(i, f)| (ItemAt::Floor(i), &f.item));
        carried
            .chain(lying)
            .chain(self.inside_in_reach())
            .filter(|(_, item)| wearable(item))
            .collect()
    }

    /// Everything inside furniture within reach, with where it is.
    fn inside_in_reach(&self) -> Vec<(ItemAt, &Item)> {
        let pieces = self.furniture.pieces();
        self.pieces_in_reach()
            .into_iter()
            .flat_map(|(piece, _)| {
                let contents = (0..).zip(&pieces[piece].contents);
                contents.map(move |(index, item)| (ItemAt::Inside { piece, index }, item))
            })
            .collect()
    }

    /// Puts `item`, if there is one, in the first pocket it fits, or at
    /// your feet if it fits none (with a `Fell` event).
    fn pocket_or_drop(&mut self, item: Option<Item>) -> Vec<Event> {
        let ctx = ItemContext {
            types: self.content.item_types(),
            materials: self.content.materials(),
        };
        let items = item.into_iter().collect();
        let (left, _) = stow_all(&mut self.worn, items, ctx, Event::PickedUp);
        self.drop_at(self.player, left)
    }

    /// One second of power (decision D59): every light that's on uses its
    /// cell, wherever it is (one you wear or carry that goes out says so),
    /// and every charger charges a cell inside it.
    fn run_power(&mut self, events: &mut Vec<Event>) {
        let types = self.content.item_types();
        let kinds = self.content.furniture();
        for item in &mut self.worn {
            power::tick_lights(item, types, &mut |id| events.push(Event::WentOut(id)));
        }
        let mut off_screen = |_| {};
        for lying in &mut self.floor_items {
            power::tick_lights(&mut lying.item, types, &mut off_screen);
        }
        for piece in self.furniture.pieces_mut() {
            for item in &mut piece.contents {
                power::tick_lights(item, types, &mut off_screen);
            }
            let watts = kinds
                .get(usize::from(piece.kind))
                .map_or(0, |k| k.charges_w);
            power::charge_one_second(&mut piece.contents, types, watts);
            // Its air line refills the first canister inside that isn't
            // full (D69). `any` stops at the first that takes some.
            let ml = kinds
                .get(usize::from(piece.kind))
                .map_or(0, |k| k.refills_ml_per_s);
            if ml > 0 {
                let mut contents = piece.contents.iter_mut();
                contents.any(|item| suit::refill_one_second(item, types, ml));
            }
        }
        self.refill_worn_suit();
    }

    /// Beside furniture that refills canisters, its air line tops up the
    /// canister of the sealed suit you wear (D69).
    fn refill_worn_suit(&mut self) {
        let ml = self.beside_furniture(|k| k.refills_ml_per_s);
        let types = self.content.item_types();
        let suit = self
            .worn
            .iter_mut()
            .find(|w| suit::air_of(w, types).is_some());
        if let Some(suit) = suit.filter(|_| ml > 0) {
            suit::refill_one_second(suit, types, ml);
        }
    }

    /// Picks up everything at `at` that fits in a pocket, one item at a
    /// time, taking `seconds_each` per item picked up; anything that
    /// doesn't fit stays where it was.
    fn pick_up(&mut self, at: Pos, seconds_each: u64) -> Vec<Event> {
        let (here, elsewhere): (Vec<FloorItem>, Vec<FloorItem>) =
            std::mem::take(&mut self.floor_items)
                .into_iter()
                .partition(|f| f.at == at);
        self.floor_items = elsewhere;
        // Borrowing two fields to read while changing two others is fine:
        // Rust tracks borrows of separate fields of `self` separately.
        let ctx = ItemContext {
            types: self.content.item_types(),
            materials: self.content.materials(),
        };
        let items = here.into_iter().map(|f| f.item).collect();
        let (left, mut events) = stow_all(&mut self.worn, items, ctx, Event::PickedUp);
        let picked = events.len() - left.len();
        let left = left.into_iter().map(|item| FloorItem { at, item });
        self.floor_items.extend(left);
        self.pass_time(seconds_each * picked as u64, &mut events);
        events
    }

    /// Takes everything out of the furniture at `at` that fits in a
    /// pocket, one item at a time, taking `seconds_each` per item taken;
    /// anything that doesn't fit stays inside.
    fn take_out(&mut self, at: Pos, seconds_each: u64) -> Vec<Event> {
        let ctx = ItemContext {
            types: self.content.item_types(),
            materials: self.content.materials(),
        };
        // `blocked` checked there's a piece here with something in it.
        let piece = self.furniture.at_mut(&self.map, at);
        let (from, inside) = piece
            .map(|p| (p.kind, std::mem::take(&mut p.contents)))
            .unwrap_or_default();
        let took = |item| Event::TookOut { item, from };
        let (left, mut events) = stow_all(&mut self.worn, inside, ctx, took);
        let taken = events.len() - left.len();
        if let Some(piece) = self.furniture.at_mut(&self.map, at) {
            piece.contents = left;
        }
        self.pass_time(seconds_each * taken as u64, &mut events);
        events
    }

    /// Drops the carried item at `path` where the player stands.
    fn drop_item(&mut self, path: ItemPath) -> Vec<Event> {
        let Some(item) = item::take(&mut self.worn, path) else {
            return vec![Event::NothingToDrop];
        };
        let mut events = vec![Event::Dropped(item.id())];
        self.floor_items.push(FloorItem {
            at: self.player,
            item,
        });
        self.pass_time(DROP_SECONDS, &mut events);
        events
    }

    /// Uses the ladder under the player. A ladder up only goes up and one
    /// down only goes down; anywhere else nothing happens and no time
    /// passes. Maps guarantee every ladder has a partner
    /// (`Map::check_stairs`), but this still checks the destination is
    /// walkable, to stay safe.
    fn climb(&mut self, way: Vertical) -> Vec<Event> {
        let target = self.player.climb(way);
        let on_stairs = self.map.get(self.player).and_then(|t| t.climb) == Some(way);
        if !on_stairs || !self.can_stand_at(target) {
            return vec![Event::NoStairs { way }];
        }
        self.player = target;
        let mut events = vec![Event::Climbed { to: target, way }];
        self.pass_time(CLIMB_SECONDS, &mut events);
        events
    }

    /// Advances the clock one second at a time, letting the world react to
    /// each second. Every system that runs "while time passes" (air, heat,
    /// power, creatures) will hook in here, so it only ever runs because the
    /// player did something.
    ///
    /// If the player blacks out, time stops there: the rest of the action
    /// never happens.
    ///
    /// This is for an action's work, so it's the slowdown rule's place
    /// (D74, D80): the more tired you are, the longer it takes. Waiting,
    /// sleeping and cranking pass time exactly, with
    /// [`World::pass_seconds`].
    fn pass_time(&mut self, seconds: u64, events: &mut Vec<Event>) {
        self.pass_seconds(body::slowed(seconds, self.slowdown_percent()), events);
    }

    /// How much longer everything takes, as a percentage: tiredness and
    /// unease added together, so neither can be ignored (D88).
    pub fn slowdown_percent(&self) -> u64 {
        body::slowdown_percent(self.sleep_pressure) + body::unease_slowdown(self.unease)
    }

    /// Simulates exactly `seconds` of the world, one at a time.
    fn pass_seconds(&mut self, seconds: u64, events: &mut Vec<Event>) {
        let mut heard_escaping = false;
        for _ in 0..seconds {
            self.seconds += 1;
            let venting = self.map.spread_air();
            self.map.spread_heat();
            // Heat soaks through walls and floors, and out into space,
            // once a game minute (D96).
            if self.seconds.is_multiple_of(heat::CONDUCTION_SECONDS) {
                self.map.conduct_heat();
            }
            if !heard_escaping
                && self
                    .map
                    .index_of(self.player)
                    .is_some_and(|i| venting.contains(&i))
            {
                heard_escaping = true;
                events.push(Event::AirEscaping);
            }
            self.breathe(events);
            self.keep_warm(events);
            // A resting body gives off about 100 W, which warms the air
            // around you like a small heater (D83). Out cold, you still do.
            self.map.add_heat(self.player, body::BODY_HEAT_W);
            self.run_power(events);
            if let Some(grid) = self.run_grid() {
                self.wear_running(&grid, events);
            }
            self.tire(events);
            self.feel_uneasy(events);
            if !self.is_conscious() {
                return;
            }
            if self.ambient_rng.one_in(AMBIENT_ONE_IN)
                && let Some(&sound) = self.ambient_rng.pick(&Sound::ALL)
            {
                events.push(Event::Ambient(sound));
            }
        }
    }

    /// The oxygen you breathe this second from the air on your tile:
    /// topped up beside your stasis chamber by its emergency air line.
    fn ambient_o2(&self) -> u32 {
        let o2 = self.map.air(self.player).map_or(0, |mix| mix.o2);
        if self.beside_lifepod() {
            o2.max(body::SAFE_O2_PA)
        } else {
            o2
        }
    }

    /// One second of breathing the air on the player's tile, or from the
    /// canister of a sealed suit they wear if that air can't be breathed
    /// (D67). The log says when the suit seals, and when it opens again
    /// in air you can breathe (not when its canister runs dry).
    fn breathe(&mut self, events: &mut Vec<Event>) {
        let o2 = self.ambient_o2();
        let fed = o2 < body::SAFE_O2_PA && self.breathe_from_suit(events);
        if fed != self.suit_sealed && (fed || o2 >= body::SAFE_O2_PA) {
            events.push(if fed {
                Event::SuitSealed
            } else {
                Event::SuitOpened
            });
        }
        self.suit_sealed = fed;
        if !fed {
            self.breathe_out();
        }
        let o2 = if fed { body::SAFE_O2_PA } else { o2 };
        let before = self.breath;
        self.breath = body::breath_after(before, o2);
        let levels = body::breath_levels(before, self.breath);
        events.extend(levels.into_iter().map(Event::Breath));
        if before > 0 && self.breath == 0 {
            events.push(Event::BlackedOut(Cause::Air));
        }
    }

    /// Breathing the air around you uses some of its O₂ and leaves CO₂
    /// (D79): 1 Pa in [`body::BREATHS_OUT_IN`] seconds of every
    /// [`body::BREATH_CYCLE_S`].
    fn breathe_out(&mut self) {
        if self.seconds % body::BREATH_CYCLE_S < body::BREATHS_OUT_IN {
            self.map.convert_air(self.player, 1, false);
        }
    }

    /// One second sealed in a suit you wear, if it has air left: takes its
    /// draw from the canister, with a warning as it passes each level.
    /// Returns whether it fed you.
    fn breathe_from_suit(&mut self, events: &mut Vec<Event>) -> bool {
        let types = self.content.item_types();
        let Some(worn) = self
            .worn
            .iter_mut()
            .find(|w| suit::air_of(w, types).is_some())
        else {
            return false;
        };
        let capacity = suit::o2(worn, types).map_or(0, |(_, full)| full);
        let draw = suit::air_of(worn, types).map_or(1, |a| a.ml_per_s.max(1));
        let Some((before, after)) = suit::breathe_one_second(worn, types) else {
            return false;
        };
        for level in suit::levels_crossed(before, after, capacity) {
            events.push(Event::SuitAir {
                level,
                seconds_left: after / draw,
            });
        }
        true
    }

    /// One second of keeping warm (or not) in the air on the player's tile.
    /// If breath has just run out, the player is already out cold, so this
    /// does nothing: there's only ever one cause of blacking out.
    fn keep_warm(&mut self, events: &mut Vec<Event>) {
        if !self.is_conscious() {
            return;
        }
        let before = self.warmth;
        self.warmth = body::warmth_after(before, Some(self.feels_like_mk()));
        let levels = body::warmth_levels(before, self.warmth);
        events.extend(levels.into_iter().map(Event::Warmth));
        if self.warmth == 0 {
            events.push(Event::BlackedOut(Cause::Cold));
        }
    }

    /// The temperature your body feels, in mK: the air on your tile, or
    /// what vacuum feels like where there's none. Beside your stasis
    /// chamber, its heater keeps you warm enough.
    fn feels_like_mk(&self) -> u32 {
        let air = self.map.temperature(self.player);
        let air = air.unwrap_or(body::VACUUM_FEELS_LIKE_MK);
        if self.beside_lifepod() {
            air.max(body::COMFORT_MK)
        } else {
            air
        }
    }

    /// The player's breath meter, 0 (blacked out) to [`BREATH_FULL`].
    pub fn breath(&self) -> u32 {
        self.breath
    }

    /// The sealed suit the player wears, if any (D67).
    pub fn worn_suit(&self) -> Option<&Item> {
        let types = self.content.item_types();
        self.worn.iter().find(|w| suit::air_of(w, types).is_some())
    }

    /// The oxygen in the worn suit's canister and the most it holds, in
    /// ml: `None` with no sealed suit on, or no canister in it.
    pub fn suit_o2(&self) -> Option<(u32, u32)> {
        suit::o2(self.worn_suit()?, self.content.item_types())
    }

    /// How many seconds of sealed breathing the worn suit has left.
    pub fn suit_seconds_left(&self) -> Option<u32> {
        suit::seconds_left(self.worn_suit()?, self.content.item_types())
    }

    /// The player's warmth meter, 0 (blacked out) to [`WARMTH_FULL`].
    pub fn warmth(&self) -> u32 {
        self.warmth
    }

    /// Whether the player is still awake. Once breath or warmth runs out
    /// they black out, and [`World::apply`] does nothing more.
    pub fn is_conscious(&self) -> bool {
        self.blackout_cause().is_none()
    }

    /// Why the player blacked out, or `None` while they're awake.
    pub fn blackout_cause(&self) -> Option<Cause> {
        if self.breath == 0 {
            Some(Cause::Air)
        } else if self.warmth == 0 {
            Some(Cause::Cold)
        } else {
            None
        }
    }

    /// Checks rules that a world built by [`World::new`] always follows, for
    /// worlds read back from a save file: the map is consistent and the
    /// player stands on a walkable tile inside it.
    pub(crate) fn check_consistent(&self) -> Result<(), String> {
        self.map.check_consistent()?;
        let (names, depth) = (self.deck_names.len(), self.map.depth());
        if i64::try_from(names).ok() != Some(i64::from(depth)) {
            return Err(format!("{names} deck names for {depth} decks"));
        }
        self.check_meters()?;

        self.check_items()?;
        let highest = usize::from(self.map.highest_material());
        if highest >= self.materials().len() {
            return Err(format!(
                "a tile is made of material {highest}, but there are only {}",
                self.materials().len()
            ));
        }
        let kinds = self.content.furniture();
        self.furniture
            .check(&self.map, kinds, self.materials().len())?;
        self.check_cables()?;
        self.check_player()
    }

    /// Checks every tile's cable is a kind in the content.
    fn check_cables(&self) -> Result<(), String> {
        let kinds = self.content.cables().len();
        match self.map.highest_cable() {
            Some(highest) if usize::from(highest) >= kinds => Err(format!(
                "a tile has cable of kind {highest}, but there are only {kinds}"
            )),
            _ => Ok(()),
        }
    }

    /// Checks the player stands somewhere they could have walked to.
    fn check_player(&self) -> Result<(), String> {
        let inside = |name: &str| format!("player at {:?} is inside a {name}", self.player);
        match self.map.get(self.player) {
            None => Err(format!("player at {:?} is outside the map", self.player)),
            Some(tile) if !tile.is_walkable() => Err(inside(
                self.structure_at(self.player)
                    .map_or("?", |s| s.name.as_str()),
            )),
            Some(_) => match self.furniture_kind_at(self.player) {
                Some(kind) if !kind.walkable => Err(inside(&kind.name)),
                _ => Ok(()),
            },
        }
    }

    /// Gets a world read back from a save ready to play: fills in each
    /// tile's properties from its structure (saves don't store them), then
    /// checks everything is consistent.
    pub(crate) fn finish_loading(&mut self) -> Result<(), String> {
        // Borrowing `self.content` to read and `self.map` to change at once
        // is fine: they're separate fields.
        let structures = self.content.structures();
        self.map
            .rebuild_tiles(|i| structures.get(usize::from(i)).map(Structure::tile))?;
        self.map
            .set_solid_capacities(self.content.solid_capacities());
        self.furniture.rebuild(&self.map, self.content.furniture());
        self.check_consistent()?;
        let counts = [
            self.structures().len(),
            self.content.furniture().len(),
            self.item_types().len(),
        ];
        self.view.check(self.map.tile_count(), counts)?;
        self.refresh_kept();
        self.refresh_view();
        Ok(())
    }

    /// Checks the breath and warmth meters aren't over full.
    fn check_meters(&self) -> Result<(), String> {
        if self.breath > BREATH_FULL {
            return Err(format!(
                "breath {} is over the full {BREATH_FULL}",
                self.breath
            ));
        }
        if self.warmth > WARMTH_FULL {
            return Err(format!(
                "warmth {} is over the full {WARMTH_FULL}",
                self.warmth
            ));
        }
        if self.unease > body::MOST_UNEASE {
            return Err(format!(
                "unease {} is over the most, {}",
                self.unease,
                body::MOST_UNEASE
            ));
        }
        match self.sleep_pressure > body::MOST_PRESSURE {
            true => Err(format!(
                "sleep pressure {} is over the most, {}",
                self.sleep_pressure,
                body::MOST_PRESSURE
            )),
            false => Ok(()),
        }
    }

    /// Checks every item makes sense, everything on the floor lies on a
    /// walkable tile, and everything worn can be worn.
    fn check_items(&self) -> Result<(), String> {
        let ctx = self.item_context();
        for floor in &self.floor_items {
            item::check_item(&floor.item, ctx)?;
            if !self.map.get(floor.at).is_some_and(Tile::is_walkable) {
                return Err(format!("an item lies inside something at {:?}", floor.at));
            }
        }
        self.check_worn(ctx)?;
        self.check_contents(ctx)?;
        let kinds = self.item_types().len();
        match self
            .carried_kinds
            .iter()
            .find(|&&k| usize::from(k) >= kinds)
        {
            Some(kind) => Err(format!(
                "remembers carrying item type {kind}, which doesn't exist"
            )),
            None => Ok(()),
        }
    }

    /// Checks everything inside furniture makes sense and fits in it.
    /// Checks what's worn: real items, each something you can wear, and no
    /// two in the same slot (decision D61).
    fn check_worn(&self, ctx: ItemContext) -> Result<(), String> {
        for worn in &self.worn {
            item::check_item(worn, ctx)?;
            let kind = &self.item_types()[usize::from(worn.kind)];
            if kind.wear.is_none() {
                return Err(format!(
                    "the player is wearing a {}, which can't be worn",
                    kind.id
                ));
            }
        }
        match item::shared_slot(&self.worn, self.item_types()) {
            Some(slot) => Err(format!("the player wears two things on the {slot}")),
            None => Ok(()),
        }
    }

    fn check_contents(&self, ctx: ItemContext) -> Result<(), String> {
        let kinds = self.content.furniture();
        for piece in self.furniture.pieces() {
            piece
                .contents
                .iter()
                .try_for_each(|i| item::check_item(i, ctx))?;
            let holds = kinds.get(usize::from(piece.kind)).map_or(0, |k| k.holds_ml);
            let volume: u64 = piece.contents.iter().map(|i| ctx.volume_ml(i)).sum();
            if volume > u64::from(holds) {
                return Err(format!(
                    "furniture at {:?} holds {holds} ml but has {volume} ml inside",
                    piece.at
                ));
            }
        }
        Ok(())
    }

    /// A fingerprint of the entire game state.
    ///
    /// Two worlds with the same hash are, for all practical purposes, the same
    /// game. The determinism test plays a scripted game and compares this
    /// against a stored value, so it changes exactly when game behaviour
    /// changes. Every new piece of state must be added here.
    pub fn state_hash(&self) -> u64 {
        let mut h = Fnv64::new();
        // A version tag: bump it if the hashing scheme itself changes.
        h.str("nighthawk-world-v2")
            .u64(self.deck_names.len() as u64);
        for name in &self.deck_names {
            h.str(name);
        }
        self.map.hash_into(&mut h);
        h.i32(self.player.x).i32(self.player.y).i32(self.player.z);
        h.u64(self.seconds)
            .u64(self.seed)
            .u64(self.ambient_rng.fingerprint())
            .u64(self.salvage_rng.fingerprint())
            .u64(u64::from(self.breath))
            .u64(u64::from(self.warmth));
        self.content.hash_into(&mut h);
        h.u64(self.floor_items.len() as u64);
        for floor in &self.floor_items {
            h.i32(floor.at.x).i32(floor.at.y).i32(floor.at.z);
            floor.item.hash_into(&mut h);
        }
        h.u64(self.worn.len() as u64);
        for worn in &self.worn {
            worn.hash_into(&mut h);
        }
        self.furniture.hash_into(&mut h);
        self.view.hash_into(&mut h);
        h.u8(u8::from(self.suit_sealed));
        h.u64(self.sleep_pressure);
        h.u64(self.unease);
        h.u64(self.carried_kinds.len() as u64);
        for &kind in &self.carried_kinds {
            h.u64(u64::from(kind));
        }
        h.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::tests::{CLOSE, CUT, DISMANTLE, OPEN, PICK_UP, REPAIR, SMASH, TAKE_OUT};
    use crate::map_file::parse_map_for_tests as parse_map;

    const TEST_SEED: u64 = 1234;
    /// How long the test actions take to open or close a door, and to pick
    /// up one item (`data/actions/` says, in the real game).
    const DOOR_SECONDS: u64 = 2;
    const PICK_UP_SECONDS: u64 = 2;

    /// The events with ambient sounds removed, for tests about movement.
    fn without_ambient(events: Vec<Event>) -> Vec<Event> {
        events
            .into_iter()
            .filter(|e| !matches!(e, Event::Ambient(_)))
            .collect()
    }

    fn count_ambient(events: &[Event]) -> usize {
        events
            .iter()
            .filter(|e| matches!(e, Event::Ambient(_)))
            .count()
    }

    /// A small room: walls around the edge, one pillar, the player inside.
    ///
    /// ```text
    /// ######
    /// #.@..#
    /// #..#.#
    /// ######
    /// ```
    fn test_world() -> World {
        world_from_rows(&["######", "#.@..#", "#..#.#", "######"])
    }

    fn world_from_rows(rows: &[&str]) -> World {
        let rows: Vec<String> = rows.iter().map(|r| format!("{r:?}")).collect();
        let json = format!(
            r##"{{ "id": "t", "name": "Test room", "legend": {{ "#": "wall", ".": "floor" }},
                  "decks": [ {{ "rows": [{}] }} ] }}"##,
            rows.join(", ")
        );
        World::new(parse_map(&json).expect("test map is valid"), TEST_SEED)
    }

    #[test]
    fn a_new_world_starts_at_zero_seconds_on_the_start_tile() {
        let world = test_world();
        assert_eq!(world.seconds(), 0);
        assert_eq!(world.player(), Pos::new(2, 1, 0));
        assert_eq!(world.area_name(), "Deck 0", "unnamed decks get a number");
        assert_eq!(world.map().width(), 6);
        assert_eq!(world.seed(), TEST_SEED);
    }

    #[test]
    fn a_step_moves_one_tile_and_takes_three_seconds() {
        let mut world = test_world();
        let start = world.player();

        let events = world.apply(Command::Move(Dir::East));

        let to = start.step(Dir::East);
        assert_eq!(world.player(), to);
        assert_eq!(world.seconds(), STEP_SECONDS);
        assert_eq!(STEP_SECONDS, 3);
        assert_eq!(without_ambient(events), vec![Event::Moved { to }]);
    }

    #[test]
    fn bumping_a_wall_costs_no_time() {
        let mut world = test_world();

        let events = world.apply(Command::Move(Dir::North));

        assert_eq!(world.player(), Pos::new(2, 1, 0));
        assert_eq!(world.seconds(), 0);
        assert_eq!(
            events,
            vec![Event::Bumped {
                at: Pos::new(2, 0, 0),
                tile: Tile::WALL
            }]
        );
    }

    #[test]
    fn diagonal_moves_are_blocked_by_walls_too() {
        let mut world = test_world();
        // South-east of the start is the pillar at (3, 2).
        let events = world.apply(Command::Move(Dir::SouthEast));
        assert!(matches!(
            events[..],
            [Event::Bumped {
                tile: Tile::WALL,
                ..
            }]
        ));
        assert_eq!(world.seconds(), 0);
    }

    #[test]
    fn walking_off_the_map_edge_is_blocked_and_costs_no_time() {
        // No walls: the start tile is on the map's top edge.
        let mut world = world_from_rows(&[".@.", "..."]);

        let events = world.apply(Command::Move(Dir::North));

        assert_eq!(events, vec![Event::BlockedByEdge]);
        assert_eq!(world.player(), Pos::new(1, 0, 0));
        assert_eq!(world.seconds(), 0);
    }

    #[test]
    fn the_gear_helper_does_nothing_with_a_command_not_about_gear() {
        // `act` never sends it one; this keeps the fallback honest.
        let mut world = test_world();
        assert!(world.handle_gear(Command::Wait).is_empty());
        assert_eq!(world.seconds(), 0);
    }

    #[test]
    fn waiting_passes_time_without_moving() {
        let mut world = test_world();
        let start = world.player();
        world.apply(Command::Wait);
        world.apply(Command::Wait);
        assert_eq!(world.player(), start);
        assert_eq!(world.seconds(), 2 * WAIT_SECONDS);
    }

    #[test]
    fn a_diagonal_step_takes_longer_than_a_straight_one() {
        // From (2, 1) south-west to (1, 2): open floor.
        let mut world = test_world();
        world.apply(Command::Move(Dir::SouthWest));
        assert_eq!(world.player(), Pos::new(1, 2, 0));
        assert_eq!(world.seconds(), DIAGONAL_STEP_SECONDS);
    }

    #[test]
    fn the_ship_clock_starts_at_0842_and_moves_with_the_seconds() {
        let mut world = test_world();
        assert_eq!(world.now(), SHIP_START);
        world.apply(Command::Wait);
        assert_eq!(world.now().to_string(), "25 Nov 2631 08:42:05");
    }

    #[test]
    fn the_time_costs_are_the_agreed_ones() {
        // Decision D29. Changing one is a design change: update the
        // decision log and the golden determinism test with it.
        assert_eq!(
            [
                STEP_SECONDS,
                DIAGONAL_STEP_SECONDS,
                CLIMB_SECONDS,
                WAIT_SECONDS,
                DROP_SECONDS
            ],
            [3, 4, 20, 5, 1]
        );
    }

    #[test]
    fn same_commands_give_the_same_world() {
        // The first determinism check. It becomes a seeded, hashed test in M0.3.
        let script = [
            Command::Move(Dir::East),
            Command::Move(Dir::SouthEast),
            Command::Wait,
            Command::Move(Dir::North),
            Command::Move(Dir::West),
        ];
        let mut a = test_world();
        let mut b = test_world();
        for c in script {
            a.apply(c);
            b.apply(c);
        }
        assert_eq!(a, b);
    }

    #[test]
    fn failed_actions_make_no_sound_and_change_nothing() {
        let mut world = test_world();
        let before = world.state_hash();
        for _ in 0..200 {
            let events = world.apply(Command::Move(Dir::North)); // into the wall
            assert_eq!(count_ambient(&events), 0);
        }
        assert_eq!(world.state_hash(), before, "bumping must not touch the RNG");
    }

    #[test]
    fn ambient_sounds_happen_about_once_every_25_seconds() {
        let mut world = test_world();
        let heard: usize = (0..1000)
            .map(|_| count_ambient(&world.apply(Command::Wait)))
            .sum();
        // 1000 waits of 5 s = 5000 s, so expect about 200. Wide bounds: the
        // test is about the rate, not luck.
        assert!(
            (150..=250).contains(&heard),
            "heard {heard} sounds in 5000 seconds"
        );
    }

    #[test]
    fn every_sound_can_happen() {
        let mut world = test_world();
        let heard: Vec<Sound> = (0..2000)
            .flat_map(|_| world.apply(Command::Wait))
            .filter_map(|e| match e {
                Event::Ambient(sound) => Some(sound),
                _ => None,
            })
            .collect();
        for sound in Sound::ALL {
            assert!(heard.contains(&sound), "{sound:?} never happened");
        }
    }

    #[test]
    fn same_seed_gives_the_same_sounds_and_different_seeds_differ() {
        let script = |seed| {
            let mut world = test_world();
            world = World {
                ambient_rng: GameRng::new(seed, Stream::Ambient),
                seed,
                ..world
            };
            (0..100)
                .flat_map(|_| world.apply(Command::Wait))
                .collect::<Vec<_>>()
        };
        assert_eq!(script(5), script(5));
        assert_ne!(script(5), script(6));
    }

    #[test]
    fn state_hash_is_equal_for_equal_worlds() {
        assert_eq!(test_world().state_hash(), test_world().state_hash());
    }

    #[test]
    fn state_hash_changes_when_anything_changes() {
        let start = test_world().state_hash();

        let mut moved = test_world();
        moved.apply(Command::Move(Dir::East));
        assert_ne!(moved.state_hash(), start, "position and time");

        let mut waited = test_world();
        waited.apply(Command::Wait);
        assert_ne!(waited.state_hash(), start, "time and RNG");

        let other_seed = World::new(
            parse_map(
                r#"{ "id": "t", "name": "Test room", "legend": { ".": "floor" },
                     "decks": [ { "rows": ["@"] } ] }"#,
            )
            .unwrap(),
            TEST_SEED,
        );
        assert_ne!(other_seed.state_hash(), start, "map contents");
    }

    #[test]
    fn state_hash_includes_the_seed() {
        let a = test_world();
        let b = World {
            seed: TEST_SEED + 1,
            ..test_world()
        };
        assert_ne!(a.state_hash(), b.state_hash());
    }

    /// Two named decks joined by stairs at (3, 1):
    ///
    /// ```text
    /// deck 0 "Lower"   deck 1 "Upper"
    /// #####            #####
    /// #@.<#            #..>#
    /// #####            #####
    /// ```
    fn two_deck_world() -> World {
        let lower = ["#####", "#@.<#", "#####"];
        let upper = ["#####", "#..>#", "#####"];
        let json = format!(
            r##"{{ "id": "t", "name": "Test", "legend": {{ "#": "wall", ".": "floor",
                     "<": "stairs_up", ">": "stairs_down" }},
                  "decks": [ {{ "name": "Lower", "rows": {lower:?} }},
                             {{ "name": "Upper", "rows": {upper:?} }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), TEST_SEED)
    }

    /// Walks the two-deck world's player onto the stairs up at (3, 1, 0).
    fn on_stairs_up() -> World {
        let mut world = two_deck_world();
        world.apply(Command::Move(Dir::East));
        world.apply(Command::Move(Dir::East));
        assert_eq!(world.player(), Pos::new(3, 1, 0));
        world
    }

    #[test]
    fn climbing_up_arrives_at_the_same_spot_one_deck_higher() {
        let mut world = on_stairs_up();
        let before = world.seconds();

        let events = world.apply(Command::Climb(Vertical::Up));

        assert_eq!(world.player(), Pos::new(3, 1, 1));
        assert_eq!(world.seconds(), before + CLIMB_SECONDS);
        assert_eq!(
            without_ambient(events),
            vec![Event::Climbed {
                to: Pos::new(3, 1, 1),
                way: Vertical::Up
            }]
        );
    }

    #[test]
    fn solid_furniture_blocks_a_ladder_landing_without_spending_time() {
        let mut world = on_stairs_up();
        let before = world.seconds();
        let landing = world.player().climb(Vertical::Up);
        let piece = Piece {
            kind: world.content.furniture_index("crate").unwrap(),
            at: landing,
            material: 0,
            turned: false,
            contents: Vec::new(),
            stored_j: 0,
            condition: crate::wear::CONDITION_FULL,
        };
        world.furniture = Furnishings::new(vec![piece], &world.map, world.content.furniture());
        assert_eq!(
            world.apply(Command::Climb(Vertical::Up)),
            vec![Event::NoStairs { way: Vertical::Up }]
        );
        assert_eq!(world.player(), Pos::new(3, 1, 0));
        assert_eq!(world.seconds(), before);
    }

    #[test]
    fn climbing_down_brings_you_back() {
        let mut world = on_stairs_up();
        world.apply(Command::Climb(Vertical::Up));
        let events = world.apply(Command::Climb(Vertical::Down));
        assert_eq!(world.player(), Pos::new(3, 1, 0));
        assert!(matches!(
            events[0],
            Event::Climbed {
                way: Vertical::Down,
                ..
            }
        ));
    }

    #[test]
    fn the_area_name_follows_the_deck() {
        let mut world = on_stairs_up();
        assert_eq!(world.area_name(), "Lower");
        world.apply(Command::Climb(Vertical::Up));
        assert_eq!(world.area_name(), "Upper");
        assert_eq!(world.deck_name(0), "Lower");
        assert_eq!(world.deck_name(5), "", "no such deck");
        assert_eq!(world.deck_name(-1), "", "no such deck");
    }

    #[test]
    fn climbing_without_stairs_does_nothing_and_costs_no_time() {
        let mut world = two_deck_world(); // standing on plain floor
        for way in [Vertical::Up, Vertical::Down] {
            assert_eq!(
                world.apply(Command::Climb(way)),
                vec![Event::NoStairs { way }]
            );
        }
        assert_eq!(world.player(), Pos::new(1, 1, 0));
        assert_eq!(world.seconds(), 0);
    }

    #[test]
    fn stairs_only_go_their_own_way() {
        let mut world = on_stairs_up();
        let before = world.seconds();
        let events = world.apply(Command::Climb(Vertical::Down));
        assert_eq!(
            events,
            vec![Event::NoStairs {
                way: Vertical::Down
            }]
        );
        assert_eq!(world.seconds(), before);

        world.apply(Command::Climb(Vertical::Up)); // now on stairs down
        let events = world.apply(Command::Climb(Vertical::Up));
        assert_eq!(events, vec![Event::NoStairs { way: Vertical::Up }]);
    }

    #[test]
    fn blocked_stairs_are_refused_safely() {
        // Valid maps can't do this, but a world built another way might.
        let mut world = on_stairs_up();
        world.map.set(Pos::new(3, 1, 1), Tile::WALL);
        let events = world.apply(Command::Climb(Vertical::Up));
        assert_eq!(events, vec![Event::NoStairs { way: Vertical::Up }]);
        assert_eq!(world.player(), Pos::new(3, 1, 0));
    }

    #[test]
    fn deck_names_are_part_of_the_state_hash() {
        let a = two_deck_world();
        let mut b = two_deck_world();
        b.deck_names[1] = "Renamed".into();
        assert_ne!(a.state_hash(), b.state_hash());
    }

    #[test]
    fn a_world_with_the_wrong_number_of_deck_names_is_inconsistent() {
        let mut world = two_deck_world();
        assert_eq!(world.check_consistent(), Ok(()));
        world.deck_names.pop();
        assert_eq!(
            world.check_consistent(),
            Err("1 deck names for 2 decks".to_string())
        );
    }

    /// A corridor with a closed door: `#@+.#`, door at (2, 1), and a lamp
    /// in the wall above the door, lighting both sides.
    fn door_world() -> World {
        let rows = ["##*##", "#@+.#", "#####"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "legend": {{ "#": "wall", ".": "floor",
                     "+": "door", "*": "lamp" }},
                  "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), TEST_SEED)
    }

    const DOOR: Pos = Pos::new(2, 1, 0);
    /// The test structures' numbers for a shut and an open door.
    const SHUT: u16 = 4;
    const OPENED: u16 = 8;

    #[test]
    fn walking_into_a_closed_door_opens_it_and_takes_two_seconds() {
        let mut world = door_world();

        let events = world.apply(Command::Move(Dir::East));

        assert_eq!(
            without_ambient(events),
            vec![Event::Transformed {
                at: DOOR,
                action: OPEN,
                was: SHUT
            }]
        );
        assert_eq!(world.map().get(DOOR), Some(Tile::FLOOR));
        assert_eq!(world.structure_at(DOOR).unwrap().id, "open_door");
        assert_eq!(
            world.player(),
            Pos::new(1, 1, 0),
            "opening doesn't move you"
        );
        assert_eq!(world.seconds(), DOOR_SECONDS);
    }

    #[test]
    fn an_open_door_can_be_walked_through() {
        let mut world = door_world();
        world.apply(Command::Move(Dir::East)); // open
        world.apply(Command::Move(Dir::East)); // into the doorway
        world.apply(Command::Move(Dir::East)); // out the other side
        assert_eq!(world.player(), Pos::new(3, 1, 0));
    }

    #[test]
    fn closing_an_open_door_beside_you_takes_two_seconds() {
        let mut world = door_world();
        world.apply(Command::Move(Dir::East)); // open
        let before = world.seconds();

        let events = world.apply(close_toward(&world, Dir::East));

        assert_eq!(
            without_ambient(events),
            vec![Event::Transformed {
                at: DOOR,
                action: CLOSE,
                was: OPENED
            }]
        );
        assert_eq!(world.map().get(DOOR), Some(Tile::WALL));
        assert_eq!(world.structure_at(DOOR).unwrap().id, "door");
        assert_eq!(world.seconds(), before + DOOR_SECONDS);
    }

    #[test]
    fn closing_where_there_is_no_open_door_does_nothing_and_costs_no_time() {
        let mut world = door_world();
        let cases = [Dir::East, Dir::North, Dir::West]; // closed door, wall, wall
        for dir in cases {
            assert_eq!(
                world.apply(close_toward(&world, dir)),
                vec![Event::Unable {
                    action: CLOSE,
                    blocked: Blocked::NotPossible
                }]
            );
        }
        assert_eq!(world.seconds(), 0);
        assert_eq!(world.map().get(DOOR), Some(Tile::WALL));
    }

    #[test]
    fn you_cannot_close_a_door_you_are_standing_in() {
        let mut world = door_world();
        world.apply(Command::Move(Dir::East)); // open
        world.apply(Command::Move(Dir::East)); // stand in the doorway
        for dir in Dir::ALL {
            let events = world.apply(close_toward(&world, dir));
            assert!(matches!(events[..], [Event::Unable { .. }]), "{dir:?}");
        }
        assert_eq!(world.map().get(DOOR), Some(Tile::FLOOR));
        let own = Command::Interact {
            at: world.player(),
            action: CLOSE,
        };
        assert_eq!(
            world.apply(own),
            vec![Event::Unable {
                action: CLOSE,
                blocked: Blocked::StandingInIt
            }]
        );
    }

    /// Closing the tile next to the player in direction `dir`, as the `c`
    /// shortcut does.
    fn close_toward(world: &World, dir: Dir) -> Command {
        Command::Interact {
            at: world.player().step(dir),
            action: CLOSE,
        }
    }

    #[test]
    fn door_state_is_part_of_the_state_hash() {
        let closed = door_world();
        let mut opened = door_world();
        opened.apply(Command::Move(Dir::East));
        opened.seconds = closed.seconds; // so only the door differs
        opened.ambient_rng = closed.ambient_rng.clone();
        assert_ne!(closed.state_hash(), opened.state_hash());
    }

    #[test]
    fn air_moves_only_when_time_passes() {
        // Vacuum beyond a closed door: nothing moves while it's shut or
        // while no time passes. Opening takes 2 seconds and the door is
        // open only at the end of them, like every recipe (D46); the next
        // time time passes, the two sides share one even pressure.
        let mut world = door_world();
        let beyond = Pos::new(3, 1, 0);
        world.map.set_air(beyond, crate::air::Mix::VACUUM);
        world.apply(Command::Move(Dir::North)); // bump a wall: no time
        assert_eq!(world.map.air(beyond), Some(crate::air::Mix::VACUUM));

        world.apply(Command::Move(Dir::East)); // open the door: 2 seconds
        assert_eq!(
            world.map.air(beyond),
            Some(crate::air::Mix::VACUUM),
            "still shut while it was opening"
        );
        world.apply(Command::Wait);
        let here = world.map.air(world.player()).unwrap().total();
        let there = world.map.air(beyond).unwrap().total();
        assert!(there > 0, "air rushed through the open door");
        assert!(
            here.abs_diff(there) <= 3,
            "one even space: {here} vs {there}"
        );
    }

    // --- Breath --------------------------------------------------------------

    /// The test room, with its air replaced by `mix` everywhere.
    fn world_in(mix: crate::air::Mix) -> World {
        let mut world = test_world();
        let all: Vec<Pos> = world.map.positions().collect();
        for p in all {
            if world.map.get(p).is_some_and(Tile::holds_air) {
                world.map.set_air(p, mix);
            }
        }
        world
    }

    fn breath_events_of(events: &[Event]) -> Vec<Event> {
        events
            .iter()
            .copied()
            .filter(|e| matches!(e, Event::Breath(_) | Event::BlackedOut(_)))
            .collect()
    }

    #[test]
    fn breath_starts_full_and_stays_full_in_normal_air() {
        let mut world = test_world();
        assert_eq!(world.breath(), BREATH_FULL);
        for _ in 0..20 {
            world.apply(Command::Wait);
        }
        assert_eq!(world.breath(), BREATH_FULL);
        assert!(world.is_conscious());
    }

    #[test]
    fn in_vacuum_you_black_out_in_about_36_seconds_with_warnings_on_the_way() {
        let mut world = world_in(crate::air::Mix::VACUUM);
        let mut events = Vec::new();
        while world.is_conscious() {
            events.extend(world.apply(Command::Wait));
        }
        assert!(
            (35..=40).contains(&world.seconds()),
            "blacked out after {} s",
            world.seconds()
        );
        assert_eq!(
            breath_events_of(&events),
            vec![
                Event::Breath(BreathLevel::Short),
                Event::Breath(BreathLevel::Struggling),
                Event::Breath(BreathLevel::Fading),
                Event::BlackedOut(Cause::Air),
            ]
        );
    }

    #[test]
    fn blacking_out_stops_time_and_ignores_commands() {
        let mut world = world_in(crate::air::Mix::VACUUM);
        while world.is_conscious() {
            world.apply(Command::Wait);
        }
        let frozen = world.clone();
        assert_eq!(world.apply(Command::Wait), vec![]);
        assert_eq!(world.apply(Command::Move(Dir::East)), vec![]);
        assert_eq!(world, frozen);
        // Time stopped at the second breath ran out, not at the end of the
        // last action: a 5-second wait can end early.
        assert_eq!(world.breath(), 0);
    }

    #[test]
    fn thin_air_drains_breath_more_slowly_than_vacuum() {
        let thin = crate::air::Mix::STANDARD.scaled(50); // about 10.6 kPa of O2
        let mut thin_world = world_in(thin);
        let mut vacuum_world = world_in(crate::air::Mix::VACUUM);
        for _ in 0..2 {
            thin_world.apply(Command::Wait);
            vacuum_world.apply(Command::Wait);
        }
        assert!(thin_world.breath() > vacuum_world.breath());
        assert!(thin_world.breath() < BREATH_FULL);
    }

    #[test]
    fn breath_comes_back_in_good_air() {
        let mut world = world_in(crate::air::Mix::VACUUM);
        world.apply(Command::Wait);
        world.apply(Command::Wait); // 10 s of vacuum
        let low = world.breath();
        assert!(low < 750);
        let all: Vec<Pos> = world.map.positions().collect();
        for p in all {
            if world.map.get(p).is_some_and(Tile::holds_air) {
                world.map.set_air(p, crate::air::Mix::STANDARD);
            }
        }
        world.apply(Command::Wait);
        assert_eq!(world.breath(), low + 5 * body::BREATH_RECOVERY);
        world.apply(Command::Wait);
        world.apply(Command::Wait);
        assert_eq!(world.breath(), BREATH_FULL);
    }

    #[test]
    fn standing_in_a_venting_space_says_air_is_escaping_once_per_action() {
        // The test room with a breach in its north wall above the player.
        let mut world = test_world();
        world.map.set(Pos::new(2, 0, 0), Tile::BREACH);
        let events = world.apply(Command::Wait);
        let escaping = events.iter().filter(|e| **e == Event::AirEscaping).count();
        assert_eq!(escaping, 1, "{events:?}");
        assert_eq!(
            test_world()
                .apply(Command::Wait)
                .iter()
                .filter(|e| **e == Event::AirEscaping)
                .count(),
            0
        );
    }

    #[test]
    fn a_world_with_too_much_breath_is_inconsistent() {
        let mut world = test_world();
        world.breath = BREATH_FULL + 1;
        assert!(
            world
                .check_consistent()
                .unwrap_err()
                .contains("over the full")
        );
    }

    #[test]
    fn breath_is_part_of_the_state_hash() {
        let a = test_world();
        let b = World {
            breath: 999,
            ..test_world()
        };
        assert_ne!(a.state_hash(), b.state_hash());
    }

    // --- Warmth --------------------------------------------------------------

    /// The test room with all its air, walls and floor at `celsius`.
    fn world_at(celsius: i32) -> World {
        let mut world = test_world();
        let all: Vec<Pos> = world.map.positions().collect();
        let mk = crate::heat::celsius_to_mk(celsius);
        for p in all {
            world.map.set_temperature(p, mk);
            world.map.set_solid_temperature(p, mk);
        }
        world
    }

    #[test]
    fn warmth_starts_full_and_stays_full_at_room_temperature() {
        let mut world = test_world();
        assert_eq!(world.warmth(), WARMTH_FULL);
        for _ in 0..20 {
            world.apply(Command::Wait);
        }
        assert_eq!(world.warmth(), WARMTH_FULL);
    }

    #[test]
    fn your_body_warms_the_air_on_your_tile_by_a_hundred_watts() {
        let mut world = test_world();
        let before = world.map.temperature(world.player).unwrap();
        world.apply(Command::Wait);
        let joules = WAIT_SECONDS * body::BODY_HEAT_W;
        assert_eq!(world.map.heat_added(), joules * crate::heat::HEAT_PER_JOULE);
        assert!(world.map.temperature(world.player).unwrap() > before);
    }

    #[test]
    fn bitter_cold_chills_you_then_knocks_you_out() {
        let mut world = world_at(-80);
        let mut events = Vec::new();
        while world.is_conscious() {
            events.extend(world.apply(Command::Wait));
        }
        let warmth_events: Vec<Event> = events
            .into_iter()
            .filter(|e| matches!(e, Event::Warmth(_) | Event::BlackedOut(_)))
            .collect();
        assert_eq!(
            warmth_events,
            vec![
                Event::Warmth(WarmthLevel::Chilled),
                Event::Warmth(WarmthLevel::Numb),
                Event::Warmth(WarmthLevel::Freezing),
                Event::BlackedOut(Cause::Cold),
            ]
        );
        assert_eq!(world.blackout_cause(), Some(Cause::Cold));
        assert_eq!(world.breath(), BREATH_FULL, "the air was fine");
        // About 20 minutes at -80 °C (the room's hull makes it colder
        // still, and your own body heat warms it a little, D83).
        assert!(
            (900..=1500).contains(&world.seconds()),
            "{} s",
            world.seconds()
        );
        assert_eq!(world.apply(Command::Wait), vec![], "out cold");
    }

    #[test]
    fn running_out_of_air_and_warmth_at_once_blames_the_air() {
        let mut world = world_in(crate::air::Mix::VACUUM);
        world.breath = 1;
        world.warmth = 1;
        let events = world.apply(Command::Wait);
        assert_eq!(world.blackout_cause(), Some(Cause::Air));
        assert_eq!(world.warmth(), 1, "warmth stops once you're out");
        let blackouts = events
            .iter()
            .filter(|e| matches!(e, Event::BlackedOut(_)))
            .count();
        assert_eq!(blackouts, 1);
    }

    #[test]
    fn an_awake_player_has_no_blackout_cause() {
        assert_eq!(test_world().blackout_cause(), None);
        assert!(test_world().is_conscious());
    }

    #[test]
    fn heat_moves_only_when_time_passes() {
        let mut world = test_world();
        let cold = Pos::new(4, 2, 0);
        world
            .map
            .set_temperature(cold, crate::heat::celsius_to_mk(-50));
        world.apply(Command::Move(Dir::North)); // bump: no time
        assert_eq!(
            world.map.temperature(cold),
            Some(crate::heat::celsius_to_mk(-50))
        );
        world.apply(Command::Wait);
        let warmer = world.map.temperature(cold).unwrap();
        assert!(warmer > crate::heat::celsius_to_mk(-50), "{warmer}");
    }

    #[test]
    fn a_world_with_too_much_warmth_is_inconsistent() {
        let mut world = test_world();
        world.warmth = WARMTH_FULL + 1;
        assert!(
            world
                .check_consistent()
                .unwrap_err()
                .contains("warmth 1000001 is over")
        );
    }

    #[test]
    fn warmth_is_part_of_the_state_hash() {
        let b = World {
            warmth: 7,
            ..test_world()
        };
        assert_ne!(test_world().state_hash(), b.state_hash());
    }

    // --- Materials -----------------------------------------------------------

    #[test]
    fn every_tile_is_made_of_a_material_from_the_list() {
        let world = test_world();
        let wall = world.material_at(Pos::new(0, 0, 0)).unwrap();
        assert_eq!(wall.id, "steel");
        assert_eq!(world.materials().len(), 2);
        assert_eq!(world.material_at(Pos::new(-1, 0, 0)), None);
    }

    #[test]
    fn a_tile_made_of_a_missing_material_is_inconsistent() {
        let mut world = test_world();
        world.map.set_material(Pos::new(0, 0, 0), 2);
        assert_eq!(
            world.check_consistent(),
            Err("a tile is made of material 2, but there are only 2".to_string())
        );
    }

    #[test]
    fn the_world_keeps_all_its_content_in_one_bundle() {
        let world = test_world();
        let content = world.content();
        assert_eq!(content.materials(), world.materials());
        assert_eq!(content.structures(), world.structures());
        assert_eq!(content.item_types(), world.item_types());
        assert_eq!(
            content,
            &Content::for_tests(),
            "a copy of what it was made from"
        );
    }

    #[test]
    fn the_material_list_is_part_of_the_state_hash() {
        let mut changed = test_world();
        changed.content.materials.list_mut()[1].hardness += 1;
        assert_ne!(test_world().state_hash(), changed.state_hash());
    }

    // --- Interacting ----------------------------------------------------------

    #[test]
    fn interacting_opens_and_closes_a_door_beside_you() {
        let mut world = door_world();
        let door = Pos::new(2, 1, 0);
        let events = world.apply(Command::Interact {
            at: door,
            action: OPEN,
        });
        let opened = Event::Transformed {
            at: door,
            action: OPEN,
            was: SHUT,
        };
        assert_eq!(events.last(), Some(&opened));
        assert_eq!(world.map.get(door), Some(Tile::FLOOR));
        assert_eq!(world.seconds(), DOOR_SECONDS);
        let events = world.apply(Command::Interact {
            at: door,
            action: CLOSE,
        });
        let closed = Event::Transformed {
            at: door,
            action: CLOSE,
            was: OPENED,
        };
        assert_eq!(events.last(), Some(&closed));
        assert_eq!(world.map.get(door), Some(Tile::WALL));
    }

    #[test]
    fn a_blocked_interaction_says_why_and_costs_no_time() {
        let mut world = door_world();
        let unable = |world: &mut World, at| world.apply(Command::Interact { at, action: OPEN });
        let wall = unable(&mut world, Pos::new(1, 0, 0));
        assert_eq!(
            wall,
            vec![Event::Unable {
                action: OPEN,
                blocked: Blocked::NotPossible
            }]
        );
        let behind_the_door = unable(&mut world, Pos::new(3, 1, 0));
        assert_eq!(
            behind_the_door,
            vec![Event::Unable {
                action: OPEN,
                blocked: Blocked::CantSee
            }]
        );
        assert_eq!(world.seconds(), 0);
    }

    // --- Furniture -------------------------------------------------------------

    /// A lit room with a bench at (2, 1)–(3, 1), a cabinet (which hides
    /// what's behind it) at (5, 1) and a stool at (1, 2):
    ///
    /// ```text
    /// ###*####
    /// #@bb.c.#
    /// #s.....#
    /// ########
    /// ```
    fn furnished_world() -> World {
        let rows = ["###*####", "#@bb.c.#", "#s.....#", "########"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "legend": {{ "#": "wall", ".": "floor", "*": "lamp",
                     "b": {{ "structure": "floor", "furniture": "bench" }},
                     "c": {{ "structure": "floor", "furniture": "cabinet" }},
                     "s": {{ "structure": "floor", "furniture": "stool" }} }},
                  "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), TEST_SEED)
    }

    #[test]
    fn a_piece_of_furniture_is_one_thing_on_every_tile_it_covers() {
        let world = furnished_world();
        assert_eq!(world.furniture().len(), 3);
        let left = world.furniture_at(Pos::new(2, 1, 0)).unwrap();
        assert_eq!(world.furniture_at(Pos::new(3, 1, 0)), Some(left));
        assert_eq!(
            world.furniture_kind_at(Pos::new(3, 1, 0)).unwrap().name,
            "bench"
        );
        assert_eq!(world.furniture_at(Pos::new(4, 1, 0)), None);
        assert_eq!(world.furniture_kind_at(Pos::new(-1, 0, 0)), None);
    }

    #[test]
    fn walking_into_furniture_bumps_it_and_costs_no_time() {
        let mut world = furnished_world();
        let events = world.apply(Command::Move(Dir::East));
        assert_eq!(
            events,
            vec![Event::Bumped {
                at: Pos::new(2, 1, 0),
                tile: Tile::FLOOR
            }]
        );
        assert_eq!((world.player(), world.seconds()), (Pos::new(1, 1, 0), 0));
    }

    #[test]
    fn you_can_walk_through_a_stool() {
        let mut world = furnished_world();
        world.apply(Command::Move(Dir::South));
        assert_eq!(world.player(), Pos::new(1, 2, 0));
        assert_eq!(world.seconds(), STEP_SECONDS);
    }

    #[test]
    fn tall_furniture_hides_what_is_behind_it_and_furniture_is_remembered() {
        let world = furnished_world();
        assert!(world.is_visible(Pos::new(5, 1, 0)), "the cabinet itself");
        assert!(!world.is_visible(Pos::new(6, 1, 0)), "behind it");
        assert!(world.is_visible(Pos::new(4, 1, 0)), "past the low bench");
        let bench = world.content().furniture_index("bench");
        assert_eq!(
            world.remembered(Pos::new(3, 1, 0)).unwrap().furniture,
            bench
        );
    }

    #[test]
    fn furniture_counts_as_clutter_for_work_that_needs_the_tile_clear() {
        // A crate stands on a doorframe beside you: the frame can't be
        // repaired into a door with it there.
        let rows = ["#*##", "#@f#", "####"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "legend": {{ "#": "wall", "*": "lamp",
                     "f": {{ "structure": "frame", "furniture": "crate" }} }},
                  "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let world = World::new(parse_map(&json).unwrap(), TEST_SEED);
        assert_eq!(
            interact::blocked(&world, Pos::new(2, 1, 0), REPAIR),
            Some(Blocked::Cluttered)
        );
    }

    #[test]
    fn furniture_survives_saving_and_is_part_of_the_state_hash() {
        let world = furnished_world();
        let loaded = crate::save::load_from_str(&crate::save::save_to_string(&world)).unwrap();
        assert_eq!(loaded, world);
        assert!(
            loaded.furniture_at(Pos::new(3, 1, 0)).is_some(),
            "found again"
        );
        let mut bare = world.clone();
        bare.furniture = Furnishings::default();
        assert_ne!(bare.state_hash(), world.state_hash());
    }

    #[test]
    fn a_loaded_world_must_not_put_the_player_or_furniture_anywhere_odd() {
        let mut inside = furnished_world();
        inside.player = Pos::new(2, 1, 0);
        assert_eq!(
            inside.check_consistent(),
            Err("player at Pos { x: 2, y: 1, z: 0 } is inside a bench".into())
        );
        let mut on_the_stool = furnished_world();
        on_the_stool.player = Pos::new(1, 2, 0);
        assert_eq!(on_the_stool.check_consistent(), Ok(()));
        let mut in_the_wall = furnished_world();
        let mut pieces = in_the_wall.furniture().to_vec();
        pieces[0].at = Pos::new(0, 0, 0);
        let kinds = in_the_wall.content.furniture().to_vec();
        in_the_wall.furniture = Furnishings::new(pieces, &in_the_wall.map, &kinds);
        assert!(
            in_the_wall
                .check_consistent()
                .unwrap_err()
                .contains("isn't on the floor")
        );
    }

    /// A lit room where you stand beside a cabinet (which holds a litre)
    /// at (2, 1) with three scraps inside, wearing the test suit:
    ///
    /// ```text
    /// #*###
    /// #@c.#
    /// #####
    /// ```
    fn cabinet_world(contents: &str) -> World {
        cabinet_room(&["#*###", "#@c.#", "#####"], contents)
    }

    /// A room drawn by `rows`, with a cabinet `c` holding `contents`, a
    /// lamp `*`, maybe cracked hull `x`, and the player wearing the test
    /// suit.
    fn cabinet_room(rows: &[&str], contents: &str) -> World {
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "suit" }} ],
                  "legend": {{ "#": "wall", ".": "floor", "*": "lamp", "x": "hull_crack",
                     "c": {{ "structure": "floor", "furniture": "cabinet",
                             "contents": {contents} }} }},
                  "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), TEST_SEED)
    }

    const CABINET: Pos = Pos::new(2, 1, 0);

    #[test]
    fn taking_out_puts_what_is_inside_in_your_pockets_two_seconds_each() {
        let mut world = cabinet_world(r#"[ { "item": "scrap", "count": 3 } ]"#);
        let events = world.apply(Command::Interact {
            at: CABINET,
            action: TAKE_OUT,
        });
        let cabinet = world.content().furniture_index("cabinet").unwrap();
        let scrap = world
            .item_types()
            .iter()
            .position(|t| t.id == "scrap")
            .unwrap();
        let took = Event::TookOut {
            item: ItemRef {
                kind: u16::try_from(scrap).unwrap(),
                material: 0,
            },
            from: cabinet,
        };
        // Both test crafts use scrap: having it teaches you them (D82),
        // and to build the test wall and cabinet, and lay cable.
        let scrap = u16::try_from(scrap).unwrap();
        let inspired = Event::Inspired {
            item: scrap,
            crafts: 2,
        };
        let to_build = Event::InspiredToBuild {
            item: scrap,
            builds: 3,
        };
        assert_eq!(
            without_ambient(events),
            vec![took, took, took, inspired, to_build]
        );
        assert_eq!(world.seconds(), 3 * PICK_UP_SECONDS);
        assert!(world.furniture_at(CABINET).unwrap().contents.is_empty());
        assert_eq!(carried(&world), 3);
    }

    #[test]
    fn what_does_not_fit_stays_inside_and_an_empty_one_offers_nothing() {
        // Two cutters (800 ml each) can't share a 1 L pocket: one fits in
        // each pocket, so put a cutter in each first and the cabinet's
        // stays put.
        let mut world = cabinet_world(r#"[ { "item": "cutter" } ]"#);
        for p in 0..2 {
            let cutter = Item::new(1, 0, world.item_types());
            world.worn[0].pockets[p].push(cutter);
        }
        let events = world.apply(Command::Interact {
            at: CABINET,
            action: TAKE_OUT,
        });
        // The cutters put in your pockets teach the lamps craft (D82).
        assert!(matches!(
            without_ambient(events)[..],
            [Event::NoRoom(_), Event::Inspired { .. }]
        ));
        assert_eq!(world.seconds(), 0);
        assert_eq!(world.furniture_at(CABINET).unwrap().contents.len(), 1);

        let empty = cabinet_world("[]");
        let offered: Vec<u16> = interact::options_at(&empty, CABINET)
            .iter()
            .map(|o| o.action)
            .collect();
        assert_eq!(
            offered,
            [SMASH],
            "nothing to take out, but it can be smashed"
        );
        assert_eq!(
            interact::blocked(&empty, CABINET, TAKE_OUT),
            Some(Blocked::NotPossible)
        );
    }

    #[test]
    fn a_loaded_container_must_hold_real_items_that_fit() {
        let world = cabinet_world(r#"[ { "item": "scrap" } ]"#);
        let with = |extra: Vec<Item>| {
            let mut changed = world.clone();
            let kinds = changed.content.furniture().to_vec();
            let mut pieces = changed.furniture().to_vec();
            pieces[0].contents.extend(extra);
            changed.furniture = Furnishings::new(pieces, &changed.map, &kinds);
            changed.check_consistent()
        };
        let cutter = || Item::new(1, 0, world.item_types());
        assert_eq!(with(vec![cutter()]), Ok(()), "900 ml of 1000");
        assert_eq!(
            with(vec![cutter(), cutter()]),
            Err(
                "furniture at Pos { x: 2, y: 1, z: 0 } holds 1000 ml but has 1700 ml inside".into()
            )
        );
        let mut odd = cutter();
        odd.kind = 99;
        assert!(with(vec![odd]).is_err(), "an item that doesn't exist");
    }

    // --- Putting things away ---------------------------------------------------

    /// The test item type numbers: the cutter (800 ml, LASER 1) and scrap
    /// (100 ml). Steel is material 0 and the hard alloy 1.
    const CUTTER: u16 = 1;
    const SCRAP: u16 = 2;

    /// Puts an item of type number `kind` and material number `material`
    /// in the first pocket, and remembers having carried it.
    fn pocket(world: &mut World, kind: u16, material: u16) {
        let item = Item::new(kind, material, world.item_types());
        world.worn[0].pockets[0].push(item);
        world.remember_carried();
    }

    /// Where the first thing in the first pocket is.
    const FIRST: ItemPath = ItemPath {
        worn: 0,
        pocket: 0,
        index: 0,
    };

    /// Puts the first thing in the first pocket into the furniture at
    /// `into`, and returns the events but the ambient sounds.
    fn store(world: &mut World, into: Pos) -> Vec<Event> {
        let into = Place::Furniture(into);
        without_ambient(world.apply(Command::Store { item: FIRST, into }))
    }

    #[test]
    fn putting_an_item_away_moves_it_into_the_cabinet_in_two_seconds() {
        let mut world = cabinet_world("[]");
        pocket(&mut world, SCRAP, 1);
        let cabinet = world.content().furniture_index("cabinet").unwrap();
        let scrap = ItemRef {
            kind: SCRAP,
            material: 1,
        };
        assert_eq!(
            store(&mut world, CABINET),
            [Event::Stored {
                item: scrap,
                into: cabinet
            }]
        );
        assert_eq!(world.seconds(), STORE_SECONDS);
        assert_eq!(carried(&world), 0);
        let inside = &world.furniture_at(CABINET).unwrap().contents;
        assert_eq!(inside.iter().map(Item::id).collect::<Vec<_>>(), [scrap]);
    }

    #[test]
    fn a_container_takes_items_until_its_volume_is_used_up() {
        // The cutter inside takes 800 ml of the cabinet's 1000; each scrap
        // takes 100, so two more fit exactly and a third doesn't.
        let mut world = cabinet_world(r#"[ { "item": "cutter" } ]"#);
        for _ in 0..3 {
            pocket(&mut world, SCRAP, 0);
        }
        assert!(matches!(
            store(&mut world, CABINET)[..],
            [Event::Stored { .. }]
        ));
        assert!(matches!(
            store(&mut world, CABINET)[..],
            [Event::Stored { .. }]
        ));
        let before = world.seconds();
        assert_eq!(
            store(&mut world, CABINET),
            [Event::CannotStore(Blocked::Full)]
        );
        assert_eq!(world.seconds(), before, "no time passes");
        assert_eq!(carried(&world), 1, "the last scrap is still carried");
    }

    #[test]
    fn you_can_only_put_things_in_a_container_you_can_see_and_reach() {
        let mut world = cabinet_world("[]");
        pocket(&mut world, SCRAP, 0);
        let blocked = |world: &World, into: Pos| world.store_blocked(FIRST, into);
        let behind = Pos::new(3, 1, 0);
        assert_eq!(
            blocked(&world, behind),
            Some(Blocked::CantSee),
            "behind the cabinet"
        );
        let own = world.player();
        assert_eq!(
            blocked(&world, own),
            Some(Blocked::NotPossible),
            "bare floor"
        );
        let missing = ItemPath { index: 1, ..FIRST };
        assert_eq!(
            world.store_blocked(missing, CABINET),
            Some(Blocked::NotPossible),
            "no such item"
        );
        assert_eq!(
            store(&mut world, own),
            [Event::CannotStore(Blocked::NotPossible)]
        );
        assert_eq!(world.seconds(), 0);

        // Across an open room, the cabinet is in sight but two steps away.
        let mut far = cabinet_room(&["#*###", "#@.c#", "#####"], "[]");
        pocket(&mut far, SCRAP, 0);
        let cabinet = Pos::new(3, 1, 0);
        assert_eq!(
            blocked(&far, cabinet),
            Some(Blocked::TooFar { reach: REACH })
        );
        let below = Pos::new(3, 1, 1);
        assert_eq!(blocked(&far, below), Some(Blocked::CantSee), "off the map");
        far.apply(Command::Move(Dir::East));
        assert_eq!(blocked(&far, cabinet), None);
    }

    #[test]
    fn furniture_in_reach_is_found_once_each_and_containers_are_those_that_hold_things() {
        let mut world = furnished_world();
        let numbers = |world: &World| -> Vec<usize> {
            world.pieces_in_reach().iter().map(|&(n, _)| n).collect()
        };
        assert_eq!(numbers(&world), [0, 2], "the bench east, the stool south");
        // Below the bench, both its tiles are in reach: it's found once.
        world.player = Pos::new(2, 2, 0);
        world.refresh_view();
        assert_eq!(
            world.pieces_in_reach(),
            [(0, Pos::new(2, 1, 0)), (2, Pos::new(1, 2, 0))]
        );
        assert!(
            world.containers_in_reach().is_empty(),
            "a bench and a stool"
        );
        world.player = Pos::new(4, 2, 0);
        world.refresh_view();
        assert_eq!(numbers(&world), [1, 0]);
        assert_eq!(
            world.containers_in_reach(),
            [Pos::new(5, 1, 0)],
            "the cabinet"
        );
    }

    #[test]
    fn tools_and_items_in_a_container_within_reach_count_as_at_hand() {
        let mut far = cabinet_room(
            &["#*###", "#@.c#", "#####"],
            r#"[ { "item": "cutter" }, { "item": "scrap" } ]"#,
        );
        assert_eq!(
            (far.tool_level("LASER"), far.count_at_hand(SCRAP, None)),
            (0, 0)
        );
        far.apply(Command::Move(Dir::East));
        assert_eq!(far.tool_level("LASER"), 1, "the cutter in the cabinet");
        assert_eq!(far.count_at_hand(SCRAP, None), 1);
        assert_eq!(far.count_at_hand(SCRAP, Some("organic")), 0, "steel isn't");
        assert_eq!(far.carried_count(SCRAP), 0, "but none is carried");
    }

    #[test]
    fn a_craft_uses_your_pockets_first_then_a_container_within_reach() {
        // One hard-alloy scrap carried and one steel scrap in the cabinet:
        // the cutter craft needs two, so only beside the cabinet.
        let mut world = cabinet_room(&["#*###", "#@.c#", "#####"], r#"[ { "item": "scrap" } ]"#);
        pocket(&mut world, SCRAP, 1);
        let missing = Blocked::Missing {
            item: SCRAP,
            need: 2,
            have: 1,
            tag: Some(0),
        };
        assert_eq!(world.craft_blocked(CRAFT_CUTTER), Some(missing));
        world.apply(Command::Move(Dir::East));
        assert_eq!(world.craft_blocked(CRAFT_CUTTER), None);
        let events = craft(&mut world, CRAFT_CUTTER);
        let made = ItemRef {
            kind: CUTTER,
            material: 1,
        };
        // The cutter teaches nothing new: scrap taught both crafts (D82).
        assert_eq!(
            events,
            [Event::Crafted {
                craft: CRAFT_CUTTER,
                item: made
            }],
            "made of the first scrap used: the carried one"
        );
        let cabinet = world.furniture_at(Pos::new(3, 1, 0)).unwrap();
        assert!(cabinet.contents.is_empty(), "the cabinet's scrap was used");
        assert_eq!(world.carried_count(SCRAP), 0);
    }

    #[test]
    fn a_repair_can_use_scrap_from_a_container_within_reach() {
        // A crack above you, and two steel scraps in the cabinet beside you.
        let mut world = cabinet_room(
            &["#x*##", "#@c.#", "#####"],
            r#"[ { "item": "scrap", "count": 2 } ]"#,
        );
        let crack = Pos::new(1, 0, 0);
        let blocked = interact::blocked(&world, crack, REPAIR);
        assert_eq!(blocked, None);
        world.apply(Command::Interact {
            at: crack,
            action: REPAIR,
        });
        assert_eq!(world.map().get(crack), Some(Tile::WALL));
        assert!(world.furniture_at(CABINET).unwrap().contents.is_empty());
    }

    // --- Smashing and dismantling ----------------------------------------------

    /// A lit room where you stand beside a crate at (2, 1), wearing the
    /// test suit, with `seed` for the dice:
    ///
    /// ```text
    /// #*###
    /// #@&.#
    /// #####
    /// ```
    fn crate_world(seed: u64) -> World {
        let rows = ["#*###", "#@&.#", "#####"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "suit" }} ],
                  "legend": {{ "#": "wall", ".": "floor", "*": "lamp",
                     "&": {{ "structure": "floor", "furniture": "crate" }} }},
                  "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), seed)
    }

    const CRATE: Pos = Pos::new(2, 1, 0);

    /// How many `Fell` events there are.
    fn fell(events: &[Event]) -> usize {
        events
            .iter()
            .filter(|e| matches!(e, Event::Fell(_)))
            .count()
    }

    #[test]
    fn smashing_takes_the_crate_away_and_leaves_a_rolled_share_of_scrap() {
        let mut world = crate_world(TEST_SEED);
        let events = without_ambient(world.apply(Command::Interact {
            at: CRATE,
            action: SMASH,
        }));
        let crate_kind = world.content().furniture_index("crate").unwrap();
        let removed = Event::Removed {
            at: CRATE,
            action: SMASH,
            was: crate_kind,
        };
        assert_eq!(events[0], removed, "the done line, then what fell");
        assert_eq!(world.seconds(), 10);
        assert_eq!(world.furniture_at(CRATE), None, "gone");
        assert_eq!(world.items_at(CRATE).count(), fell(&events));
        // Over many games the share runs from none to two scrap, and the
        // same seed always rolls the same.
        let share = |seed| {
            let mut world = crate_world(seed);
            fell(&world.apply(Command::Interact {
                at: CRATE,
                action: SMASH,
            }))
        };
        let shares: Vec<usize> = (0..40).map(share).collect();
        assert!((0..=2).all(|n| shares.contains(&n)), "{shares:?}");
        assert!(shares.iter().all(|&n| n <= 2));
        assert_eq!(share(7), share(7));
    }

    #[test]
    fn dismantling_needs_a_screwdriver_and_gives_everything() {
        let mut world = crate_world(TEST_SEED);
        let screw = world.content().quality_index("SCREW").unwrap();
        assert_eq!(
            interact::blocked(&world, CRATE, DISMANTLE),
            Some(Blocked::Needs {
                quality: screw,
                level: 1
            })
        );
        // Give the cutter SCREW 1 for this test, and carry one.
        let cutter = &mut world.content.item_types.list_mut()[1];
        cutter.qualities.insert("SCREW".into(), 1);
        let tool = Item::new(1, 0, world.item_types());
        world.worn[0].pockets[0].push(tool);
        let events = without_ambient(world.apply(Command::Interact {
            at: CRATE,
            action: DISMANTLE,
        }));
        assert_eq!(world.seconds(), 30);
        assert_eq!(fell(&events), 4, "every time: 3 steel scrap, 1 hard alloy");
        let materials: Vec<u16> = world.items_at(CRATE).map(|i| i.material).collect();
        assert_eq!(materials, [0, 0, 0, 1]);
    }

    #[test]
    fn what_was_inside_spills_out_when_its_container_is_taken_away() {
        let mut world = cabinet_world(r#"[ { "item": "scrap", "count": 2 } ]"#);
        let events = without_ambient(world.apply(Command::Interact {
            at: CABINET,
            action: SMASH,
        }));
        assert!(matches!(events[0], Event::Removed { .. }));
        assert_eq!(fell(&events), 2, "smashing a cabinet gives nothing itself");
        assert_eq!(world.items_at(CABINET).count(), 2);
    }

    #[test]
    fn only_items_of_a_material_with_the_tag_count_and_get_used() {
        // Two scraps, enough to patch the crack, but made of a material
        // that isn't metal: they don't count, and the patch can't be made.
        let mut world = repair_world(2);
        let mut bone = world.materials()[0].clone();
        bone.id = "bone".into();
        bone.tags = vec!["organic".into()];
        world.content.materials_mut().push(bone);
        for scrap in &mut world.worn[0].pockets[0] {
            scrap.material = 2;
        }
        assert_eq!(world.carried_count(2), 2);
        assert_eq!(world.carried_count_tagged(2, Some("metal")), 0);
        assert_eq!(
            interact::blocked(&world, CRACK, REPAIR),
            Some(Blocked::Missing {
                item: 2,
                need: 2,
                have: 0,
                tag: Some(0)
            })
        );
        // With metal ones as well, only the metal ones are used.
        for _ in 0..2 {
            let steel = Item::new(2, 0, world.item_types());
            world.worn[0].pockets[1].push(steel);
        }
        repair(&mut world, CRACK);
        assert_eq!(world.carried_count(2), 2, "the two non-metal ones are left");
        assert_eq!(world.carried_count_tagged(2, Some("organic")), 2);
    }

    // --- Sight -----------------------------------------------------------------

    #[test]
    fn you_see_your_surroundings_from_the_start_and_remember_them() {
        let world = door_world(); // #@+.#, door at (2, 1)
        assert!(world.is_visible(world.player()));
        assert!(world.is_visible(DOOR), "the shut door");
        assert!(!world.is_visible(Pos::new(3, 1, 0)), "behind it");
        assert_eq!(world.remembered(DOOR).unwrap().structure, SHUT);
        assert_eq!(world.remembered(Pos::new(3, 1, 0)), None);
    }

    #[test]
    fn opening_a_door_shows_what_is_beyond_and_memory_keeps_it_after() {
        let mut world = door_world();
        world.apply(Command::Move(Dir::East)); // open
        let beyond = Pos::new(3, 1, 0);
        assert!(world.is_visible(beyond));
        world.apply(close_toward(&world, Dir::East));
        assert!(!world.is_visible(beyond), "shut out of sight again");
        let floor = world.content().structure_index("floor").unwrap();
        assert_eq!(world.remembered(beyond).unwrap().structure, floor);
        assert_eq!(world.remembered(DOOR).unwrap().structure, SHUT);
    }

    #[test]
    fn after_a_command_changes_a_tile_the_layout_is_already_worked_out() {
        // Opening the door takes its time first, then changes the tile:
        // the layout the seconds used is thrown away, and worked out
        // again before the command ends, so surveys needn't.
        let mut world = door_world();
        world.apply(Command::Move(Dir::East));
        assert_eq!(world.map.structure_index(DOOR), Some(OPENED));
        assert!(world.map.has_layout());
        assert_eq!(world.check_kept(), Ok(()));
    }

    #[test]
    fn memory_keeps_the_door_as_it_was_last_seen() {
        // Open the door, walk away round a corner so it's out of sight, and
        // it's remembered open; it is open, as it happens, but memory never
        // looks: change it behind the player's back and memory stays open.
        let mut world = door_world();
        world.apply(Command::Move(Dir::East)); // open
        assert_eq!(world.remembered(DOOR).unwrap().structure, OPENED);
        world.map.place(DOOR, SHUT, Tile::WALL); // shut, unseen...
        world.view = {
            // ...as if the player had looked away: keep memory, see nothing
            let mut blind = world.view.clone();
            let scene = Scene {
                map: &world.map,
                blocks: &|_| true,
                lights: &[],
                furniture: &|_| None,
                top_item: &|_| None,
            };
            blind.refresh(&scene, Pos::new(99, 99, 0));
            blind
        };
        assert_eq!(world.remembered(DOOR).unwrap().structure, OPENED);
    }

    /// A dark corridor, with no light but a lamp (light 2) lying at the far
    /// end, at (7, 1). The player wears the test suit, to carry it in:
    ///
    /// ```text
    /// #########
    /// #@.....!#
    /// #########
    /// ```
    fn dark_corridor() -> World {
        let rows = ["#########", "#@.....!#", "#########"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "suit" }} ],
                  "legend": {{ "#": "wall", ".": "floor",
                     "!": {{ "structure": "floor", "items": [ {{ "item": "lamp" }} ] }} }},
                  "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), TEST_SEED)
    }

    #[test]
    fn in_the_dark_you_see_only_beside_you_and_what_a_lamp_lights() {
        let world = dark_corridor();
        let at = |x| Pos::new(x, 1, 0);
        assert!(world.is_visible(at(2)), "beside you");
        assert!(!world.is_visible(at(3)) && !world.is_visible(at(4)), "dark");
        assert!(!world.is_lit(at(4)));
        // The lamp lights two tiles round it, and you see that from afar.
        for x in 5..=8 {
            assert!(world.is_lit(at(x)) && world.is_visible(at(x)), "{x}");
        }
        assert_eq!(world.remembered(at(3)), None, "never seen");
    }

    #[test]
    fn a_lamp_you_carry_lights_the_way_around_you() {
        let mut world = dark_corridor();
        let at = |x| Pos::new(x, 1, 0);
        for _ in 0..5 {
            world.apply(Command::Move(Dir::East));
        }
        world.apply(Command::Interact {
            at: at(7),
            action: PICK_UP,
        });
        assert!(
            world.is_lit(at(4)) && world.is_lit(at(8)),
            "around you at 6"
        );
        for _ in 0..5 {
            world.apply(Command::Move(Dir::West));
        }
        assert_eq!(world.player(), at(1));
        assert!(world.is_lit(at(3)) && world.is_visible(at(3)));
        assert!(!world.is_lit(at(8)) && !world.is_visible(at(8)), "dark now");
        assert!(world.remembered(at(8)).is_some(), "but remembered");
    }

    #[test]
    fn only_lights_on_your_own_deck_are_worked_out() {
        let lower = ["#####", "#@.<#", "#####"];
        let upper = ["##*##", "#..>#", "#####"];
        let json = format!(
            r##"{{ "id": "t", "name": "Test", "legend": {{ "#": "wall", ".": "floor",
                     "*": "lamp", "<": "stairs_up", ">": "stairs_down" }},
                  "decks": [ {{ "rows": {lower:?} }}, {{ "rows": {upper:?} }} ] }}"##
        );
        let mut world = World::new(parse_map(&json).unwrap(), TEST_SEED);
        let upstairs = Pos::new(1, 1, 1);
        assert!(!world.is_lit(upstairs), "you're downstairs");
        world.apply(Command::Move(Dir::East));
        world.apply(Command::Move(Dir::East));
        world.apply(Command::Climb(Vertical::Up));
        assert!(world.is_lit(upstairs) && world.is_visible(upstairs));
        assert!(!world.is_lit(Pos::new(1, 1, 0)));
    }

    #[test]
    fn items_seen_lying_about_are_remembered_by_kind() {
        let mut world = world_with_items(); // cutter and scraps at (3, 1)
        let pile = Pos::new(3, 1, 0);
        let first = world.items_at(pile).next().unwrap().kind;
        assert_eq!(world.remembered(pile).unwrap().item, Some(first));
        world.apply(Command::Interact {
            at: pile,
            action: PICK_UP,
        });
        let left = world.items_at(pile).next().map(|i| i.kind);
        assert_eq!(world.remembered(pile).unwrap().item, left, "seen again");
    }

    #[test]
    fn what_you_remember_is_part_of_the_state_hash_and_survives_loading() {
        let mut world = door_world();
        world.apply(Command::Move(Dir::East)); // open: see beyond...
        world.apply(close_toward(&world, Dir::East)); // ...and shut it
        let mut forgetful = world.clone();
        forgetful.view = View::new(world.map.tile_count());
        forgetful.refresh_view();
        assert_ne!(world.state_hash(), forgetful.state_hash());
        let loaded = crate::save::load_from_str(&crate::save::save_to_string(&world)).unwrap();
        assert_eq!(loaded, world);
        assert!(loaded.is_visible(DOOR), "worked out again on load");
        assert!(loaded.remembered(Pos::new(3, 1, 0)).is_some());
    }

    // --- Structures -----------------------------------------------------------

    #[test]
    fn every_tile_has_a_structure_from_the_list() {
        let world = test_world();
        assert_eq!(world.structure_at(Pos::new(0, 0, 0)).unwrap().id, "wall");
        assert_eq!(world.structure_at(Pos::new(1, 1, 0)).unwrap().id, "floor");
        assert_eq!(world.structure_at(Pos::new(-1, 0, 0)), None);
        assert_eq!(world.structures().len(), 16);
    }

    #[test]
    fn loading_rebuilds_each_tile_from_its_structure() {
        // A tile that somehow doesn't match its structure is put right:
        // the structure is what's saved.
        let mut world = test_world();
        world.map.set(Pos::new(0, 0, 0), Tile::FLOOR); // still a "wall"
        world.finish_loading().unwrap();
        assert_eq!(world.map.get(Pos::new(0, 0, 0)), Some(Tile::WALL));
        assert_eq!(world, test_world());
    }

    #[test]
    fn a_tile_with_a_missing_structure_is_inconsistent() {
        let mut world = test_world();
        world.map.place(Pos::new(0, 0, 0), 99, Tile::WALL);
        assert_eq!(
            world.finish_loading(),
            Err("the tile at Pos { x: 0, y: 0, z: 0 } has no structure".to_string())
        );
    }

    #[test]
    fn the_structure_list_is_part_of_the_state_hash() {
        let mut changed = test_world();
        changed.content.structures.list_mut()[0].name.push('!');
        assert_ne!(test_world().state_hash(), changed.state_hash());
    }

    // --- Items ----------------------------------------------------------------

    /// The test room wearing the test suit (two 1 L pockets), with a cutter
    /// and three scraps on the floor beside the player at (3, 1).
    fn world_with_items() -> World {
        let rows = ["######", "#.@s.#", "#..#.#", "######"];
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                 "legend": {{ "#": "wall", ".": "floor",
                    "s": {{ "structure": "floor",
                           "items": [ {{ "item": "cutter" }}, {{ "item": "scrap", "count": 3 }} ] }} }},
                 "player_wears": [ {{ "item": "suit" }} ],
                 "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        World::new(parse_map(&json).unwrap(), TEST_SEED)
    }

    const PILE: Pos = Pos::new(3, 1, 0);

    fn pick_up_pile(world: &mut World) -> Vec<Event> {
        world.apply(Command::Interact {
            at: PILE,
            action: PICK_UP,
        })
    }

    fn carried(world: &World) -> usize {
        world.worn()[0].pockets.iter().map(Vec::len).sum()
    }

    #[test]
    fn items_lie_where_the_map_put_them() {
        let world = world_with_items();
        assert_eq!(world.items_at(PILE).count(), 4);
        assert_eq!(world.items_at(world.player()).count(), 0);
        assert_eq!(world.floor_items().len(), 4);
        assert_eq!(world.item_types().len(), 10);
        assert_eq!(world.worn().len(), 1);
    }

    #[test]
    fn picking_up_puts_everything_that_fits_in_pockets_two_seconds_each() {
        let mut world = world_with_items();
        let events = without_ambient(pick_up_pile(&mut world));
        let picked = events
            .iter()
            .filter(|e| matches!(e, Event::PickedUp(_)))
            .count();
        assert_eq!(picked, 4);
        assert_eq!(world.items_at(PILE).count(), 0);
        assert_eq!(carried(&world), 4);
        assert_eq!(world.seconds(), 4 * PICK_UP_SECONDS);
    }

    #[test]
    fn what_does_not_fit_stays_on_the_floor() {
        let mut world = world_with_items();
        // Fill both pockets with cutters (800 ml each), leaving 200 ml free.
        for p in 0..2 {
            let cutter = Item::new(1, 0, world.item_types());
            world.worn[0].pockets[p].push(cutter);
        }
        let events = without_ambient(pick_up_pile(&mut world));
        // Each pocket has 200 ml left: room for two scraps each, so all
        // three scraps fit, and only the cutter stays on the floor.
        let no_room: Vec<&Event> = events
            .iter()
            .filter(|e| matches!(e, Event::NoRoom(_)))
            .collect();
        assert_eq!(
            no_room,
            vec![&Event::NoRoom(ItemRef {
                kind: 1,
                material: 0
            })]
        );
        assert_eq!(world.items_at(PILE).count(), 1);
        assert_eq!(world.seconds(), 3 * PICK_UP_SECONDS);
    }

    #[test]
    fn picking_up_nothing_that_fits_costs_no_time() {
        let mut world = world_with_items();
        world.worn.clear();
        let events = pick_up_pile(&mut world);
        assert!(events.iter().all(|e| matches!(e, Event::NoRoom(_))));
        assert_eq!(world.seconds(), 0);
    }

    #[test]
    fn dropping_puts_an_item_where_you_stand() {
        let mut world = world_with_items();
        pick_up_pile(&mut world);
        let before = world.seconds();
        let path = ItemPath {
            worn: 0,
            pocket: 0,
            index: 0,
        };
        let events = world.apply(Command::Drop(path));
        assert!(matches!(events[0], Event::Dropped(ItemRef { kind: 1, .. })));
        assert_eq!(world.items_at(world.player()).count(), 1);
        assert_eq!(carried(&world), 3);
        assert_eq!(world.seconds(), before + DROP_SECONDS);
    }

    #[test]
    fn dropping_from_an_empty_pocket_does_nothing() {
        let mut world = world_with_items();
        let path = ItemPath {
            worn: 0,
            pocket: 1,
            index: 0,
        };
        assert_eq!(world.apply(Command::Drop(path)), vec![Event::NothingToDrop]);
        assert_eq!(world.seconds(), 0);
    }

    #[test]
    fn carried_lists_every_pocketed_item_with_where_it_is() {
        let mut world = world_with_items();
        assert!(world.carried().is_empty());
        pick_up_pile(&mut world);
        let paths: Vec<(usize, usize)> = world
            .carried()
            .iter()
            .map(|(path, _)| (path.pocket, path.index))
            .collect();
        // Cutter and two scraps fill the first pocket; the last scrap goes
        // in the second.
        assert_eq!(paths, vec![(0, 0), (0, 1), (0, 2), (1, 0)]);
        assert_eq!(world.carried()[0].1.kind, 1);
    }

    #[test]
    fn the_item_context_weighs_what_you_carry() {
        let mut world = world_with_items();
        pick_up_pile(&mut world);
        // Suit 600 g + cutter 400 g + three scraps 100 g each.
        assert_eq!(world.item_context().mass_g(&world.worn()[0]), 1_300);
    }

    #[test]
    fn broken_items_in_a_save_are_inconsistent() {
        let mut world = world_with_items();
        world.floor_items[0].item.kind = 99;
        assert!(world.check_consistent().unwrap_err().contains("type 99"));

        let mut world = world_with_items();
        world.floor_items[0].at = Pos::new(0, 0, 0);
        assert!(
            world
                .check_consistent()
                .unwrap_err()
                .contains("lies inside")
        );

        let mut world = world_with_items();
        world.worn[0].pockets.clear();
        assert!(world.check_consistent().unwrap_err().contains("pockets"));

        let mut world = world_with_items();
        world.worn = vec![Item::new(2, 0, world.item_types())];
        assert_eq!(
            world.check_consistent(),
            Err("the player is wearing a scrap, which can't be worn".to_string())
        );

        let mut world = world_with_items();
        let second_suit = Item::new(0, 0, world.item_types());
        world.worn.push(second_suit);
        assert_eq!(
            world.check_consistent(),
            Err("the player wears two things on the body".to_string())
        );
    }

    // --- Wearing (D61) ----------------------------------------------------------

    /// The test suit (worn on the body) and boots (feet, 1.5 L, with a
    /// 100 ml pocket).
    const SUIT: u16 = 0;
    const BOOTS: u16 = 7;

    /// The lit cabinet room (`#@c.#`), wearing the suit, with `lying` on
    /// the floor where you stand.
    fn dressing_room(lying: &[u16]) -> World {
        let mut world = cabinet_world("[]");
        let at = world.player();
        for &kind in lying {
            let item = Item::new(kind, 0, world.item_types());
            world.floor_items.push(FloorItem { at, item });
        }
        world
    }

    fn dress(world: &mut World, dress: Dress) -> Vec<Event> {
        without_ambient(world.apply(Command::Dress(dress)))
    }

    fn worn_kinds(world: &World) -> Vec<u16> {
        world.worn().iter().map(|w| w.kind).collect()
    }

    fn id(kind: u16) -> ItemRef {
        ItemRef { kind, material: 0 }
    }

    #[test]
    fn putting_on_boots_from_the_floor_wears_them_in_twenty_seconds() {
        let mut world = dressing_room(&[BOOTS]);
        let events = dress(&mut world, Dress::PutOn(ItemAt::Floor(0)));
        assert_eq!(events, [Event::PutOn(id(BOOTS))]);
        assert_eq!(world.seconds(), PUT_ON_SECONDS);
        assert_eq!(worn_kinds(&world), [SUIT, BOOTS]);
        assert!(world.floor_items().is_empty());
        assert_eq!(
            world.worn()[1].pockets.len(),
            1,
            "their pocket is yours now"
        );
    }

    #[test]
    fn something_small_enough_can_be_put_on_from_a_pocket() {
        let mut world = dressing_room(&[]);
        let boots = Item::new(BOOTS, 0, world.item_types());
        world.worn[0].pockets[0].push(boots);
        dress(&mut world, Dress::PutOn(ItemAt::Carried(FIRST)));
        assert_eq!(worn_kinds(&world), [SUIT, BOOTS]);
        assert!(world.carried().is_empty());
    }

    #[test]
    fn you_wear_only_one_thing_in_each_slot() {
        let mut world = dressing_room(&[SUIT]);
        let in_the_way = Blocked::Wearing { item: SUIT };
        assert_eq!(world.put_on_blocked(ItemAt::Floor(0)), Some(in_the_way));
        let events = dress(&mut world, Dress::PutOn(ItemAt::Floor(0)));
        assert_eq!(events, [Event::CannotDress(in_the_way)]);
        assert_eq!(world.seconds(), 0, "no time passes");
    }

    #[test]
    fn only_wearable_things_you_have_or_can_reach_can_be_put_on() {
        let mut world = dressing_room(&[SCRAP, BOOTS]);
        // A third pair of boots, behind the cabinet, out of reach and sight.
        let behind = FloorItem {
            at: Pos::new(3, 1, 0),
            item: Item::new(BOOTS, 0, world.item_types()),
        };
        world.floor_items.push(behind);
        let not_possible = Some(Blocked::NotPossible);
        assert_eq!(
            world.put_on_blocked(ItemAt::Floor(0)),
            not_possible,
            "scrap"
        );
        assert_eq!(
            world.put_on_blocked(ItemAt::Floor(2)),
            not_possible,
            "too far"
        );
        assert_eq!(
            world.put_on_blocked(ItemAt::Floor(9)),
            not_possible,
            "nothing"
        );
        let nothing = ItemAt::Carried(FIRST);
        assert_eq!(world.put_on_blocked(nothing), not_possible, "empty pockets");
        assert_eq!(world.put_on_blocked(ItemAt::Floor(1)), None);
        let at_hand: Vec<ItemAt> = world
            .wearables_at_hand()
            .iter()
            .map(|&(at, _)| at)
            .collect();
        assert_eq!(at_hand, [ItemAt::Floor(1)], "only the boots you can reach");
    }

    #[test]
    fn boots_too_big_for_a_pocket_can_be_put_on_from_a_cabinet_beside_you() {
        // The boots go in by hand: at 1.5 L they're more than the test
        // cabinet's litre, which a map would refuse.
        let with_boots = |mut world: World, at: Pos| {
            let boots = Item::new(BOOTS, 0, world.item_types());
            world
                .furniture
                .at_mut(&world.map, at)
                .unwrap()
                .contents
                .push(boots);
            world
        };
        let mut world = with_boots(cabinet_world(r#"[ { "item": "scrap" } ]"#), CABINET);
        let in_cabinet = ItemAt::Inside { piece: 0, index: 1 };
        let at_hand: Vec<ItemAt> = world
            .wearables_at_hand()
            .iter()
            .map(|&(at, _)| at)
            .collect();
        assert_eq!(at_hand, [in_cabinet]);
        let scrap = ItemAt::Inside { piece: 0, index: 0 };
        assert_eq!(world.put_on_blocked(scrap), Some(Blocked::NotPossible));
        let missing = ItemAt::Inside { piece: 3, index: 0 };
        assert_eq!(world.put_on_blocked(missing), Some(Blocked::NotPossible));
        dress(&mut world, Dress::PutOn(in_cabinet));
        assert_eq!(worn_kinds(&world), [SUIT, BOOTS]);
        assert_eq!(world.furniture_at(CABINET).unwrap().contents.len(), 1);
        // From two steps away, the cabinet is out of reach.
        let far = cabinet_room(&["#*###", "#@.c#", "#####"], "[]");
        let mut far = with_boots(far, Pos::new(3, 1, 0));
        let in_far_cabinet = ItemAt::Inside { piece: 0, index: 0 };
        assert_eq!(
            far.put_on_blocked(in_far_cabinet),
            Some(Blocked::NotPossible)
        );
        far.apply(Command::Move(Dir::East));
        assert_eq!(far.put_on_blocked(in_far_cabinet), None);
    }

    #[test]
    fn taking_off_puts_it_in_a_pocket_if_it_fits_or_at_your_feet() {
        let mut world = dressing_room(&[BOOTS]);
        dress(&mut world, Dress::PutOn(ItemAt::Floor(0)));
        let before = world.seconds();
        let events = dress(&mut world, Dress::TakeOff(1));
        assert_eq!(events, [Event::TookOff(id(BOOTS)), Event::Fell(id(BOOTS))]);
        assert_eq!(world.seconds() - before, TAKE_OFF_SECONDS);
        assert_eq!(worn_kinds(&world), [SUIT], "1.5 L boots fit no pocket");
        // Smaller boots go in a pocket instead.
        world.content.item_types.list_mut()[usize::from(BOOTS)].volume_ml = 500;
        dress(&mut world, Dress::PutOn(ItemAt::Floor(0)));
        assert_eq!(
            dress(&mut world, Dress::TakeOff(1)),
            [Event::TookOff(id(BOOTS))]
        );
        assert_eq!(world.carried().len(), 1);
        let nothing = [Event::CannotDress(Blocked::NotPossible)];
        assert_eq!(dress(&mut world, Dress::TakeOff(5)), nothing);
    }

    // --- Waking up (D63) ---------------------------------------------------

    /// A lit room drawn by `rows`; in [`POD_ROOM`], a pod `PP` that revives
    /// you at (1, 1)–(2, 1), and you at `@` (3, 2), in the test suit and
    /// carrying a scrap:
    ///
    /// ```text
    /// #*####
    /// #PP..#
    /// #..@.#
    /// ######
    /// ```
    fn pod_room(rows: &[&str]) -> World {
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "suit" }} ],
                  "legend": {{ "#": "wall", ".": "floor", "*": "lamp",
                     "P": {{ "structure": "floor", "furniture": "pod" }} }},
                  "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let mut world = World::new(parse_map(&json).expect("test map is valid"), TEST_SEED);
        pocket(&mut world, SCRAP, 0);
        world
    }

    const POD_ROOM: [&str; 4] = ["#*####", "#PP..#", "#..@.#", "######"];

    /// A dark room whose only light is a bulb `o` on the "mains" circuit,
    /// fed by nothing: its generator `g` beside you is dead. You wear the
    /// test suit and carry a scrap, which repairs it (D66).
    ///
    /// ```text
    /// #####o##
    /// #.@g...#
    /// ########
    /// ```
    fn dead_generator_room() -> World {
        // Cable runs from under the generator to the bulb (D76).
        let rows = ["#####o##", "#.@g...#", "########"];
        let wiring = ["     =", "   ===", ""];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "suit" }} ],
                  "legend": {{ "#": "wall", ".": "floor", "o": "bulb", "g": "dead_generator" }},
                  "wiring_legend": {{ "=": "cable" }},
                  "decks": [ {{ "rows": {rows:?}, "wiring": {wiring:?} }} ] }}"##
        );
        let mut world = World::new(parse_map(&json).expect("test map is valid"), TEST_SEED);
        pocket(&mut world, SCRAP, 0);
        world
    }

    /// A test room with no air at all, `rows` drawn from `#` walls, `.`
    /// floor, a lamp `*` and the test `pod` `PP`; you wear the test suit
    /// and the sealed test hood, its canister `percent` full (D67).
    fn airless_room(rows: &[&str], percent: Option<u8>) -> World {
        let hood = match percent {
            Some(p) => format!(r#"{{ "item": "hood", "charge_percent": {p} }}"#),
            None => r#"{ "item": "hood" }"#.to_string(),
        };
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                  "player_wears": [ {{ "item": "suit" }}, {hood} ],
                  "legend": {{ "#": "wall", ".": "floor", "*": "lamp",
                     "P": {{ "structure": "floor", "furniture": "pod" }} }},
                  "decks": [ {{ "rows": {rows:?}, "pressure": 0 }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), TEST_SEED)
    }

    /// No air, except what the pod gives you beside it: you start there.
    const VACUUM_ROOM: [&str; 3] = ["#*#####", "#..@PP#", "#######"];

    #[test]
    fn in_vacuum_a_sealed_hood_feeds_you_from_its_canister_as_time_passes() {
        let mut world = airless_room(&VACUUM_ROOM, Some(100));
        assert_eq!(world.suit_o2(), Some((1000, 1000)));
        assert_eq!(world.suit_seconds_left(), Some(100), "10 ml a second");
        world.apply(Command::Wait);
        assert_eq!(
            world.suit_o2(),
            Some((1000, 1000)),
            "the pod's air is enough"
        );
        let away = world.apply(Command::Move(Dir::West));
        assert!(away.contains(&Event::SuitSealed), "{away:?}");
        let more = world.apply(Command::Wait);
        assert!(!more.contains(&Event::SuitSealed), "said once");
        assert_eq!(world.suit_o2(), Some((920, 1000)), "a step and a wait");
        assert_eq!(world.breath(), BREATH_FULL, "breathing from the canister");
    }

    #[test]
    fn its_air_warns_at_half_a_quarter_and_a_tenth_then_runs_out() {
        let mut world = airless_room(&VACUUM_ROOM, Some(100));
        let mut events = world.apply(Command::Move(Dir::West));
        for _ in 0..21 {
            events.extend(world.apply(Command::Wait));
        }
        let warnings: Vec<Event> = events
            .into_iter()
            .filter(|e| matches!(e, Event::SuitAir { .. }))
            .collect();
        let at = |level, seconds_left| Event::SuitAir {
            level,
            seconds_left,
        };
        assert_eq!(
            warnings,
            [
                at(SuitAirLevel::Half, 50),
                at(SuitAirLevel::Quarter, 25),
                at(SuitAirLevel::Low, 10),
                at(SuitAirLevel::Empty, 0)
            ]
        );
        assert!(world.breath() < BREATH_FULL, "then the vacuum takes over");
        assert!(world.is_conscious(), "with the breath meter still to go");
    }

    #[test]
    fn in_air_you_can_breathe_the_hood_takes_nothing() {
        let mut world = airless_room(&VACUUM_ROOM, Some(100));
        // Beside the pod, its emergency air line feeds you instead: the
        // visor opens when you come back to it.
        world.apply(Command::Move(Dir::West));
        world.apply(Command::Move(Dir::West));
        let events = world.apply(Command::Move(Dir::East));
        assert!(!events.contains(&Event::SuitOpened), "not yet beside it");
        let events = world.apply(Command::Move(Dir::East));
        assert!(events.contains(&Event::SuitOpened), "{events:?}");
        let left = world.suit_o2();
        world.apply(Command::Wait);
        assert_eq!(world.suit_o2(), left, "nothing drawn");
    }

    #[test]
    fn a_hood_with_no_canister_or_an_empty_one_gives_no_air() {
        for percent in [None, Some(0)] {
            let mut world = airless_room(&VACUUM_ROOM, percent);
            let events = world.apply(Command::Move(Dir::West));
            assert!(!events.contains(&Event::SuitSealed), "{percent:?}");
            assert!(world.breath() < BREATH_FULL, "{percent:?}");
        }
        let world = airless_room(&VACUUM_ROOM, None);
        assert_eq!(world.suit_o2(), None);
        assert_eq!(world.suit_seconds_left(), None);
        assert!(world.worn_suit().is_some());
    }

    #[test]
    fn the_canister_comes_out_of_the_suit_you_wear_and_goes_back_in() {
        let mut world = airless_room(&VACUUM_ROOM, Some(50));
        let hood = Gear::Worn(1);
        let power = |world: &mut World, act| {
            without_ambient(world.apply(Command::Power { item: hood, act }))
        };
        world.apply(Command::Move(Dir::West)); // away from the pod's air
        let (held, _) = world.suit_o2().unwrap();
        let events = power(&mut world, PowerAct::Unload);
        assert!(matches!(events[0], Event::Unloaded(_)), "{events:?}");
        assert_eq!(world.suit_o2(), None, "it's in a pocket now");
        let canister = world.item_type_index("canister").unwrap();
        assert_eq!(world.carried_count(canister), 1);
        let events = power(&mut world, PowerAct::Reload);
        assert!(
            matches!(events[0], Event::Reloaded { fill, .. } if fill == held),
            "{events:?}"
        );
        assert_eq!(
            world.suit_o2(),
            Some((held - 100, 1000)),
            "and it fed you for the 10 s it took to fit"
        );
        assert_eq!(
            power(&mut world, PowerAct::Reload),
            [Event::CannotPower(Blocked::NoFullerCell)]
        );
        assert_eq!(
            power(&mut world, PowerAct::Switch),
            [Event::CannotPower(Blocked::NotPossible)],
            "it's not a light"
        );
        let missing = Command::Power {
            item: Gear::Worn(9),
            act: PowerAct::Unload,
        };
        assert_eq!(
            world.apply(missing),
            [Event::CannotPower(Blocked::NotPossible)]
        );
    }

    /// A room of normal air with the test dock `D` beside you, an empty
    /// canister inside it, and you in the test hood with its canister
    /// half full (D69).
    fn by_a_dock() -> World {
        let rows = ["#*###", "#@D.#", "#####"];
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                  "player_wears": [ {{ "item": "suit" }},
                                    {{ "item": "hood", "charge_percent": 50 }} ],
                  "legend": {{ "#": "wall", ".": "floor", "*": "lamp",
                     "D": {{ "structure": "floor", "furniture": "dock",
                             "contents": [ {{ "item": "canister", "charge_percent": 0 }} ] }} }},
                  "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), TEST_SEED)
    }

    #[test]
    fn a_refilling_dock_fills_the_canister_inside_and_the_suit_beside_it() {
        let mut world = by_a_dock();
        let dock = Pos::new(2, 1, 0);
        assert_eq!(world.suit_o2(), Some((500, 1000)));
        world.apply(Command::Wait);
        assert_eq!(world.suit_o2(), Some((1000, 1000)), "100 ml/s for 5 s");
        let inside = world.furniture_at(dock).unwrap().contents[0].o2_ml;
        assert_eq!(inside, 500, "and the one inside, at the same time");
        for _ in 0..3 {
            world.apply(Command::Wait);
        }
        let inside = world.furniture_at(dock).unwrap().contents[0].o2_ml;
        assert_eq!(inside, 1000, "full, and no more");
    }

    #[test]
    fn blacking_out_while_the_other_airlock_door_shuts_leaves_both_as_they_were() {
        // `#...A@B.X`: you're in the lock, the outer door open, the lock
        // vented, and nearly out of breath.
        let rows = ["#########", "#...A@B.X", "#########"];
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                  "legend": {{ "#": "wall", ".": "floor", "A": "airlock", "B": "airlock",
                     "X": "hull_breach" }},
                  "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let mut world = World::new(parse_map(&json).expect("test map is valid"), TEST_SEED);
        let (inner, outer) = (Pos::new(4, 1, 0), Pos::new(6, 1, 0));
        world.apply(Command::Interact {
            at: outer,
            action: OPEN,
        });
        world.apply(Command::Wait);
        world.breath = 30;
        let events = world.apply(Command::Interact {
            at: inner,
            action: OPEN,
        });
        assert!(
            events.contains(&Event::BlackedOut(Cause::Air)),
            "{events:?}"
        );
        assert!(!events.contains(&Event::Cycled { at: outer }));
        let id = |p| world.structure_at(p).unwrap().id.clone();
        assert_eq!(
            (id(inner), id(outer)),
            ("airlock".into(), "airlock_open".into())
        );
    }

    const GENERATOR: Pos = Pos::new(3, 1, 0);
    const BULB: Pos = Pos::new(5, 0, 0);

    #[test]
    fn a_light_on_a_network_nothing_supplies_stays_dark() {
        let world = dead_generator_room();
        assert!(world.powered_machines().is_empty());
        assert!(world.is_unpowered(BULB));
        assert!(!world.is_lit(Pos::new(6, 1, 0)), "the far end is dark");
        assert_eq!(world.structure_description(BULB), Some("A dark bulb."));
        assert!(!world.is_unpowered(GENERATOR), "it draws nothing");
        assert_eq!(world.structure_description(Pos::new(-1, 0, 0)), None);
    }

    #[test]
    fn repairing_the_generator_powers_its_network_and_the_light_comes_on_at_once() {
        let mut world = dead_generator_room();
        let events = world.apply(Command::Interact {
            at: GENERATOR,
            action: REPAIR,
        });
        let powered = Event::Powered { lights: 1 };
        assert_eq!(events.last(), Some(&powered), "{events:?}");
        let repaired = events
            .iter()
            .position(|e| matches!(e, Event::Transformed { action: REPAIR, .. }));
        assert!(
            repaired.is_some_and(|i| i + 1 < events.len()),
            "the repair is logged first: {events:?}"
        );
        assert_eq!(world.powered_machines(), [BULB]);
        assert!(world.is_lit(Pos::new(6, 1, 0)), "the bulb lights the room");
        assert_eq!(world.structure_description(BULB), Some("A test structure."));
        let later = world.apply(Command::Wait);
        assert!(!later.contains(&powered), "only when it comes on");
    }

    #[test]
    fn without_what_the_repair_uses_the_generator_stays_dead() {
        let mut world = dead_generator_room();
        world.worn[0].pockets[0].clear();
        let before = world.seconds();
        let events = world.apply(Command::Interact {
            at: GENERATOR,
            action: REPAIR,
        });
        assert!(matches!(
            events[..],
            [Event::Unable {
                blocked: Blocked::Missing { .. },
                ..
            }]
        ));
        assert_eq!(world.seconds(), before, "no time passes");
        assert!(world.powered_machines().is_empty());
    }

    #[test]
    fn blacked_out_you_come_to_beside_the_pod_with_everything_you_had() {
        let mut world = pod_room(&POD_ROOM);
        world.breath = 0;
        assert_eq!(world.apply(Command::Move(Dir::West)), [], "out cold");
        let pod = world.content().furniture_index("pod").unwrap();
        let events = world.apply(Command::WakeUp);
        assert_eq!(events, [Event::WokeUp { beside: pod }], "no noises heard");
        // Around the pod's first tile, (1, 1): wall, lamp, the pod itself,
        // then the floor at (2, 2).
        assert_eq!(world.player(), Pos::new(2, 2, 0));
        assert!(world.is_conscious());
        assert_eq!((world.breath(), world.warmth()), (BREATH_FULL, WARMTH_FULL));
        assert_eq!(world.seconds(), WAKE_SECONDS, "out for half an hour");
        assert_eq!(world.carried_count(SCRAP), 1, "still carrying it");
        assert_eq!(world.worn().len(), 1, "still wearing the suit");
    }

    #[test]
    fn beside_the_pod_its_emergency_air_and_heat_keep_you_going() {
        let mut world = pod_room(&POD_ROOM);
        // Vacuum everywhere: no air, and it feels freezing.
        for p in world.map.positions().collect::<Vec<_>>() {
            world.map.set_air(p, crate::air::Mix::VACUUM);
        }
        world.player = Pos::new(2, 2, 0); // beside the pod
        for _ in 0..20 {
            world.apply(Command::Wait);
        }
        assert_eq!((world.breath(), world.warmth()), (BREATH_FULL, WARMTH_FULL));
        world.apply(Command::Move(Dir::East));
        world.apply(Command::Move(Dir::East)); // (4, 2): out of the pod's reach
        world.apply(Command::Wait);
        assert!(world.breath() < BREATH_FULL && world.warmth() < WARMTH_FULL);
    }

    #[test]
    fn waking_up_while_awake_does_nothing() {
        let mut world = pod_room(&POD_ROOM);
        assert_eq!(world.apply(Command::WakeUp), []);
        assert_eq!((world.player(), world.seconds()), (Pos::new(3, 2, 0), 0));
    }

    #[test]
    fn with_no_pod_or_nowhere_free_beside_it_nothing_revives_you() {
        let mut no_pod = pod_room(&["#*####", "#...@#", "######"]);
        no_pod.warmth = 0;
        assert_eq!(no_pod.wake_spot(), None);
        assert_eq!(no_pod.apply(Command::WakeUp), []);
        assert!(!no_pod.is_conscious(), "still out cold");
        let boxed_in = pod_room(&["#*#####", "#PP#@.#", "#####.#", "#######"]);
        assert_eq!(boxed_in.wake_spot(), None, "walls all round it");
    }

    // --- Moving things between pockets (D62) --------------------------------

    fn to_pocket(world: &mut World, item: ItemPath, worn: usize, pocket: usize) -> Vec<Event> {
        let into = Place::Pocket { worn, pocket };
        without_ambient(world.apply(Command::Store { item, into }))
    }

    #[test]
    fn an_item_moves_to_another_pocket_in_two_seconds() {
        let mut world = dressing_room(&[]);
        pocket(&mut world, SCRAP, 1);
        let events = to_pocket(&mut world, FIRST, 0, 1);
        let moved = Event::Pocketed {
            item: ItemRef {
                kind: SCRAP,
                material: 1,
            },
            worn: 0,
            pocket: 1,
        };
        assert_eq!(events, [moved]);
        assert_eq!(world.seconds(), POCKET_SECONDS);
        let in_pockets: Vec<usize> = world.worn[0].pockets.iter().map(Vec::len).collect();
        assert_eq!(in_pockets, [0, 1]);
    }

    #[test]
    fn an_item_moves_only_to_a_real_other_pocket_with_room() {
        let mut world = dressing_room(&[BOOTS]);
        dress(&mut world, Dress::PutOn(ItemAt::Floor(0)));
        pocket(&mut world, CUTTER, 0); // 800 ml; the boot pocket holds 100
        let blocked = |world: &World, worn, pocket| world.pocket_blocked(FIRST, worn, pocket);
        assert_eq!(
            blocked(&world, 1, 0),
            Some(Blocked::Full),
            "too big for the boot"
        );
        assert_eq!(
            blocked(&world, 0, 0),
            Some(Blocked::NotPossible),
            "where it is"
        );
        assert_eq!(
            blocked(&world, 0, 5),
            Some(Blocked::NotPossible),
            "no such pocket"
        );
        assert_eq!(
            blocked(&world, 4, 0),
            Some(Blocked::NotPossible),
            "nothing worn there"
        );
        let nothing = ItemPath { index: 3, ..FIRST };
        assert_eq!(
            world.pocket_blocked(nothing, 0, 1),
            Some(Blocked::NotPossible)
        );
        assert_eq!(blocked(&world, 0, 1), None);
        let full = [Event::CannotStore(Blocked::Full)];
        assert_eq!(to_pocket(&mut world, FIRST, 1, 0), full);
        assert_eq!(world.seconds(), PUT_ON_SECONDS, "no more time passes");
        // A scrap fits the boot.
        pocket(&mut world, SCRAP, 0);
        let scrap = ItemPath { index: 1, ..FIRST };
        assert!(matches!(
            to_pocket(&mut world, scrap, 1, 0)[..],
            [Event::Pocketed { .. }]
        ));
        assert_eq!(world.worn[1].pockets[0].len(), 1);
    }

    #[test]
    fn what_is_in_a_pocket_goes_with_what_you_take_off() {
        let mut world = dressing_room(&[]);
        let scrap = Item::new(SCRAP, 0, world.item_types());
        world.worn[0].pockets[0].push(scrap);
        dress(&mut world, Dress::TakeOff(0));
        assert!(world.worn().is_empty());
        let suit = &world.floor_items()[0].item;
        assert_eq!(suit.pockets[0].len(), 1, "the scrap, still in the suit");
    }

    #[test]
    fn items_are_part_of_the_state_hash() {
        let base = world_with_items().state_hash();
        let mut moved = world_with_items();
        moved.floor_items[0].at = Pos::new(4, 1, 0);
        let mut carrying = world_with_items();
        let scrap = Item::new(2, 0, carrying.item_types());
        carrying.worn[0].pockets[0].push(scrap);
        let mut retyped = world_with_items();
        retyped.content.item_types.list_mut()[2].name.push('!');
        for other in [moved, carrying, retyped] {
            assert_ne!(base, other.state_hash());
        }
    }

    // --- Cutting --------------------------------------------------------------

    /// The door room (`#@+.#`), wearing the test suit with the test cutter
    /// in a pocket, its LASER level set to `level`. The test door is steel,
    /// which needs LASER 2.
    fn cutting_world(level: u8) -> World {
        let rows = ["#####", "#@+.#", "#####"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "legend": {{ "#": "wall", ".": "floor", "+": "door" }},
                  "player_wears": [ {{ "item": "suit" }} ],
                  "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let mut world = World::new(parse_map(&json).unwrap(), TEST_SEED);
        world.content.item_types.list_mut()[1]
            .qualities
            .insert("LASER".into(), level);
        let cutter = Item::new(1, 0, world.item_types());
        world.worn[0].pockets[0].push(cutter);
        world
    }

    fn cut(world: &mut World, at: Pos) -> Vec<Event> {
        world.apply(Command::Interact { at, action: CUT })
    }

    #[test]
    fn the_best_tool_you_carry_sets_your_level() {
        let mut world = cutting_world(3);
        assert_eq!(world.tool_level("LASER"), 3);
        world.worn[0].pockets[0].clear();
        assert_eq!(world.tool_level("LASER"), 0, "nothing carried");
        world.worn.clear();
        assert_eq!(world.tool_level("LASER"), 0, "nothing at all");
    }

    #[test]
    fn a_good_enough_tool_cuts_the_door_into_what_the_recipe_makes() {
        let mut world = cutting_world(2);
        let door = Pos::new(2, 1, 0);
        let events = without_ambient(cut(&mut world, door));
        // Then the cutter you carry gives you the idea for the lamps (D82).
        assert_eq!(
            events[events.len() - 2..],
            [
                Event::Transformed {
                    at: door,
                    action: CUT,
                    was: 4
                },
                Event::Inspired { item: 1, crafts: 1 }
            ]
        );
        assert_eq!(world.seconds(), 60, "the recipe's time");
        assert_eq!(world.map().get(door), Some(Tile::FLOOR));
        assert_eq!(world.structure_at(door).unwrap().id, "floor");
        assert_eq!(
            world.material_at(door).unwrap().id,
            "steel",
            "it keeps its material"
        );
    }

    #[test]
    fn a_tool_too_weak_for_the_material_cuts_nothing() {
        let mut world = cutting_world(1);
        let events = cut(&mut world, Pos::new(2, 1, 0));
        // The cutter you carry gives you the idea for the lamps (D82),
        // after your first command, whatever it is.
        assert_eq!(
            events,
            vec![
                Event::Unable {
                    action: CUT,
                    blocked: Blocked::Needs {
                        quality: 0, // LASER, the first test quality
                        level: 2
                    }
                },
                Event::Inspired { item: 1, crafts: 1 }
            ]
        );
        assert_eq!(world.seconds(), 0);
    }

    #[test]
    fn blacking_out_partway_leaves_the_door_uncut() {
        let mut world = cutting_world(2);
        world.map.set_air(world.player(), crate::air::Mix::VACUUM);
        world.breath = 30;
        let door = Pos::new(2, 1, 0);
        let events = cut(&mut world, door);
        assert!(events.contains(&Event::BlackedOut(Cause::Air)));
        assert_eq!(world.map().get(door), Some(Tile::WALL));
    }

    #[test]
    fn a_cut_door_lets_air_through_from_then_on() {
        let mut world = cutting_world(2);
        let beyond = Pos::new(3, 1, 0);
        world.map.set_air(beyond, crate::air::Mix::VACUUM);
        cut(&mut world, Pos::new(2, 1, 0));
        world.apply(Command::Wait);
        assert!(world.map().air(beyond).unwrap().total() > 0);
    }

    // --- Power cells (D59) ------------------------------------------------------

    /// The test cell (10 kJ), torch (light 3, 10 W) and saw (LASER 2,
    /// 100 W), both taking the cell.
    const CELL: u16 = 4;
    const TORCH: u16 = 5;
    const SAW: u16 = 6;

    /// A new test cell holding `joules`.
    fn cell(world: &World, joules: u32) -> Item {
        let mut cell = Item::new(CELL, 0, world.item_types());
        cell.charge_j = joules;
        cell
    }

    /// A new `kind` with a cell holding `joules` in it, or with none.
    fn powered(world: &World, kind: u16, joules: Option<u32>) -> Item {
        let mut item = Item::new(kind, 0, world.item_types());
        item.cell = joules.map(|j| Box::new(cell(world, j)));
        item
    }

    /// The dark door room (`#@+.#`, a steel door needing LASER 2 and 60 s
    /// to cut) with just `items` in the first pocket, made by `make`.
    fn power_world(make: impl Fn(&World) -> Vec<Item>) -> World {
        let mut world = cutting_world(1);
        world.worn[0].pockets[0] = make(&world);
        world.remember_carried();
        world
    }

    /// The charge of the cell in the first pocket's item number `index`.
    fn charge_at(world: &World, index: usize) -> Option<u32> {
        world
            .charge(&world.worn[0].pockets[0][index])
            .map(|(j, _)| j)
    }

    fn pocket_path(index: usize) -> ItemPath {
        ItemPath {
            worn: 0,
            pocket: 0,
            index,
        }
    }

    fn power(world: &mut World, index: usize, act: PowerAct) -> Vec<Event> {
        let item = Gear::Carried(pocket_path(index));
        // Asking first always says what trying then does.
        let blocked = world.power_blocked(item, act);
        let events = without_ambient(world.apply(Command::Power { item, act }));
        let refused = events.iter().find_map(|e| match e {
            Event::CannotPower(why) => Some(*why),
            _ => None,
        });
        assert_eq!(blocked, refused);
        events
    }

    #[test]
    fn a_powered_tool_counts_only_while_its_cell_covers_the_work() {
        let door = Pos::new(2, 1, 0);
        let low = |joules| {
            let world = power_world(|w| vec![powered(w, SAW, joules)]);
            interact::blocked(&world, door, CUT)
        };
        let short = |have_kj| Blocked::LowCharge {
            item: SAW,
            need_kj: 6,
            have_kj,
        };
        assert_eq!(low(Some(5999)), Some(short(5)), "100 W for 60 s is 6 kJ");
        assert_eq!(low(None), Some(short(0)), "no cell at all");
        assert_eq!(low(Some(6000)), None);
        let mut world = power_world(|w| vec![powered(w, SAW, Some(7000))]);
        assert_eq!(world.tool_level("LASER"), 2, "whatever its charge");
        cut(&mut world, door);
        assert_eq!(world.map().get(door), Some(Tile::FLOOR));
        assert_eq!(charge_at(&world, 0), Some(1000), "the cut used 6 kJ");
    }

    #[test]
    fn a_tool_that_needs_no_cell_is_used_before_one_that_does() {
        let mut world = cutting_world(2); // a plain cutter with LASER 2
        let saw = powered(&world, SAW, Some(7000));
        world.worn[0].pockets[0].push(saw);
        cut(&mut world, Pos::new(2, 1, 0));
        assert_eq!(charge_at(&world, 1), Some(7000), "the saw wasn't used");
    }

    #[test]
    fn whichever_tool_does_the_work_pays_worn_carried_or_in_a_cabinet() {
        let laser = [("LASER".to_string(), 2)];
        let mut world = cabinet_world("[]");
        let saw = powered(&world, SAW, Some(7000));
        world
            .furniture
            .at_mut(&world.map, CABINET)
            .unwrap()
            .contents
            .push(saw);
        world.draw_power(&laser, 10);
        let inside = &world.furniture_at(CABINET).unwrap().contents[0];
        assert_eq!(world.charge(inside), Some((6000, 10_000)), "in the cabinet");
        let worn_saw = powered(&world, SAW, Some(7000));
        world.worn.insert(0, worn_saw);
        world.draw_power(&laser, 10);
        assert_eq!(
            world.charge(&world.worn[0]),
            Some((6000, 10_000)),
            "worn first"
        );
    }

    #[test]
    fn a_worn_light_going_out_says_so_too() {
        let mut world = power_world(|_| Vec::new());
        let mut headlamp = powered(&world, TORCH, Some(15));
        headlamp.on = true;
        world.worn.push(headlamp);
        let events = without_ambient(world.apply(Command::Wait));
        let torch = ItemRef {
            kind: TORCH,
            material: 0,
        };
        assert!(events.contains(&Event::WentOut(torch)));
    }

    #[test]
    fn a_tool_doing_two_jobs_at_once_pays_once() {
        let mut world = power_world(|w| vec![powered(w, SAW, Some(5000))]);
        let both = [("LASER".to_string(), 2), ("LASER".to_string(), 1)];
        world.draw_power(&both, 10);
        assert_eq!(charge_at(&world, 0), Some(4000), "100 W for 10 s, once");
    }

    #[test]
    fn loading_swaps_in_the_fullest_cell_you_carry() {
        let mut world =
            power_world(|w| vec![cell(w, 3000), powered(w, TORCH, None), cell(w, 8000)]);
        let torch = ItemRef {
            kind: TORCH,
            material: 0,
        };
        let loaded = Event::Reloaded {
            item: torch,
            fill: 8,
        };
        assert_eq!(power(&mut world, 1, PowerAct::Reload), [loaded]);
        assert_eq!(world.seconds(), RELOAD_SECONDS);
        assert_eq!(world.worn[0].pockets[0].len(), 2);
        assert_eq!(charge_at(&world, 1), Some(8000));
        let no_fuller = [Event::CannotPower(Blocked::NoFullerCell)];
        assert_eq!(power(&mut world, 1, PowerAct::Reload), no_fuller);
        assert_eq!(world.seconds(), RELOAD_SECONDS, "no time passes");

        // A fuller cell ahead of it in the same pocket: the torch moves up
        // one as it comes out, and the old cell goes back in a pocket.
        let fuller = cell(&world, 9000);
        world.worn[0].pockets[0].insert(0, fuller);
        let events = power(&mut world, 2, PowerAct::Reload);
        assert!(matches!(events[..], [Event::Reloaded { fill: 9, .. }]));
        let charges: Vec<Option<u32>> = (0..3).map(|i| charge_at(&world, i)).collect();
        assert_eq!(charges, [Some(3000), Some(9000), Some(8000)]);
    }

    #[test]
    fn only_something_that_takes_a_cell_can_be_loaded() {
        let mut world = power_world(|w| vec![Item::new(SCRAP, 0, w.item_types())]);
        let cannot = [Event::CannotPower(Blocked::NotPossible)];
        assert_eq!(power(&mut world, 0, PowerAct::Reload), cannot);
        assert_eq!(power(&mut world, 0, PowerAct::Unload), cannot);
        assert_eq!(power(&mut world, 0, PowerAct::Switch), cannot);
        assert_eq!(
            power(&mut world, 5, PowerAct::Reload),
            cannot,
            "nothing there"
        );
        assert_eq!(power(&mut world, 5, PowerAct::Switch), cannot);
        assert_eq!(world.seconds(), 0);
    }

    #[test]
    fn unloading_takes_the_cell_out_and_switches_it_off() {
        let mut world = power_world(|w| vec![powered(w, TORCH, Some(5000))]);
        world.worn[0].pockets[0][0].on = true;
        let torch = ItemRef {
            kind: TORCH,
            material: 0,
        };
        assert_eq!(
            power(&mut world, 0, PowerAct::Unload),
            [Event::Unloaded(torch)]
        );
        assert_eq!(world.seconds(), UNLOAD_SECONDS);
        assert!(!world.worn[0].pockets[0][0].on);
        assert_eq!(charge_at(&world, 1), Some(5000), "the cell, pocketed");
        let none = [Event::CannotPower(Blocked::NoCell)];
        assert_eq!(power(&mut world, 0, PowerAct::Unload), none);
    }

    #[test]
    fn a_cell_with_no_room_in_your_pockets_falls_at_your_feet() {
        // Both pockets full to the litre: the torch and nine scraps, and
        // ten scraps.
        let mut world = power_world(|w| vec![powered(w, TORCH, Some(5000))]);
        for pocket in 0..2 {
            let fill = 10 - world.worn[0].pockets[pocket].len();
            let scraps = vec![Item::new(SCRAP, 0, world.item_types()); fill];
            world.worn[0].pockets[pocket].extend(scraps);
        }
        world.remember_carried();
        let events = power(&mut world, 0, PowerAct::Unload);
        let cell = ItemRef {
            kind: CELL,
            material: 0,
        };
        assert_eq!(events.last(), Some(&Event::Fell(cell)));
        assert_eq!(world.items_at(world.player()).count(), 1);
    }

    #[test]
    fn a_light_shines_only_when_on_and_goes_out_when_its_cell_runs_flat() {
        let mut world = power_world(|w| {
            vec![
                powered(w, TORCH, None),
                powered(w, TORCH, Some(0)),
                powered(w, TORCH, Some(25)),
            ]
        });
        let beside = Pos::new(2, 1, 0);
        assert!(!world.is_lit(beside), "a dark room");
        let no_cell = [Event::CannotPower(Blocked::NoCell)];
        assert_eq!(power(&mut world, 0, PowerAct::Switch), no_cell);
        let flat = [Event::CannotPower(Blocked::Flat)];
        assert_eq!(power(&mut world, 1, PowerAct::Switch), flat);
        let torch = ItemRef {
            kind: TORCH,
            material: 0,
        };
        let on = Event::Switched {
            item: torch,
            on: true,
        };
        assert_eq!(power(&mut world, 2, PowerAct::Switch), [on]);
        assert_eq!(world.seconds(), SWITCH_SECONDS);
        assert!(world.is_lit(beside));
        assert_eq!(charge_at(&world, 2), Some(15), "10 W for a second");
        // Waiting 5 s: flat after 2 more.
        let events = without_ambient(world.apply(Command::Wait));
        assert!(events.contains(&Event::WentOut(torch)));
        assert!(!world.worn[0].pockets[0][2].on);
        assert!(!world.is_lit(beside));
    }

    #[test]
    fn switching_a_light_off_saves_its_cell() {
        let mut world = power_world(|w| vec![powered(w, TORCH, Some(5000))]);
        power(&mut world, 0, PowerAct::Switch);
        let events = power(&mut world, 0, PowerAct::Switch);
        assert!(matches!(events[..], [Event::Switched { on: false, .. }]));
        world.apply(Command::Wait);
        assert_eq!(charge_at(&world, 0), Some(4990), "only the first second");
    }

    #[test]
    fn a_light_left_on_lights_where_it_lies_and_still_uses_its_cell() {
        let mut world = power_world(|w| vec![powered(w, TORCH, Some(5000))]);
        power(&mut world, 0, PowerAct::Switch);
        world.apply(Command::Drop(pocket_path(0)));
        world.apply(Command::Wait);
        let lying = &world.floor_items()[0].item;
        assert_eq!(world.charge(lying), Some((4930, 10_000)), "7 s at 10 W");
        assert!(world.is_lit(Pos::new(2, 1, 0)));
        // In a cabinet, it shines on nothing, but still burns.
        let mut world = cabinet_world("[]");
        let mut torch = powered(&world, TORCH, Some(5000));
        torch.on = true;
        world
            .furniture
            .at_mut(&world.map, CABINET)
            .unwrap()
            .contents
            .push(torch);
        world.apply(Command::Wait);
        let inside = &world.furniture_at(CABINET).unwrap().contents[0];
        assert_eq!(world.charge(inside), Some((4950, 10_000)));
    }

    #[test]
    fn a_lamp_in_a_discarded_suit_keeps_drawing_power() {
        let mut world = power_world(|w| vec![powered(w, TORCH, Some(5000))]);
        power(&mut world, 0, PowerAct::Switch);
        world.apply(Command::Dress(Dress::TakeOff(0)));
        let charge = |w: &World| w.charge(&w.floor_items()[0].item.pockets[0][0]).unwrap().0;
        let before = charge(&world);
        world.apply(Command::Wait);
        assert_eq!(before - charge(&world), 50);
    }

    #[test]
    fn overlapping_ingredients_reserve_distinct_items_and_can_reassign_a_match() {
        let mut world = power_world(|_| vec![]);
        let uses = ["metal", "hard"].map(|tag| Use {
            item: "scrap".into(),
            count: 1,
            tag: Some(tag.into()),
        });
        pocket(&mut world, 2, 1);
        assert!(matches!(
            world.ingredients(&uses),
            Err(Blocked::Missing {
                have: 0,
                need: 1,
                ..
            })
        ));
        world.worn[0].pockets[0].insert(0, Item::new(2, 0, world.content.item_types()));
        let plan = world.ingredients(&uses).unwrap();
        let used = world.use_items(plan);
        assert_eq!(used.iter().map(|i| i.material).collect::<Vec<_>>(), [0, 1]);
        assert!(world.carried().is_empty());
    }

    #[test]
    fn a_charger_fills_the_cells_put_in_it_one_at_a_time() {
        let rows = ["#####", "#@d.#", "#####"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "suit" }} ],
                  "legend": {{ "#": "wall", ".": "floor",
                     "d": {{ "structure": "floor", "furniture": "dock",
                             "contents": [ {{ "item": "cell", "charge_percent": 0 }},
                                           {{ "item": "torch", "charge_percent": 0 }} ] }} }},
                  "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let mut world = World::new(parse_map(&json).unwrap(), TEST_SEED);
        world.apply(Command::Wait);
        let inside = &world.furniture_at(Pos::new(2, 1, 0)).unwrap().contents;
        let charges: Vec<_> = inside.iter().map(|i| world.charge(i)).collect();
        assert_eq!(
            charges,
            [Some((500, 10_000)), Some((0, 10_000))],
            "100 W for 5 s"
        );
    }

    #[test]
    fn charge_and_switches_are_part_of_the_state_hash() {
        let base = power_world(|w| vec![powered(w, TORCH, Some(5000))]);
        let mut charged = base.clone();
        charged.worn[0].pockets[0][0]
            .cell
            .as_mut()
            .unwrap()
            .charge_j += 1;
        let mut on = base.clone();
        on.worn[0].pockets[0][0].on = true;
        let mut empty = base.clone();
        empty.worn[0].pockets[0][0].cell = None;
        for other in [charged, on, empty] {
            assert_ne!(base.state_hash(), other.state_hash());
        }
    }

    #[test]
    fn recipes_are_part_of_the_state_hash() {
        let mut changed = cutting_world(2);
        changed.content.recipes.list_mut()[0].seconds += 1;
        assert_ne!(cutting_world(2).state_hash(), changed.state_hash());
    }

    // --- Repairing --------------------------------------------------------------

    /// A room with cracked hull above the player and a door frame to the
    /// east, wearing the test suit with `scraps` pieces of scrap in a
    /// pocket: the first of hard alloy, the rest steel.
    ///
    /// ```text
    /// #x###
    /// #@/.#
    /// #####
    /// ```
    fn repair_world(scraps: usize) -> World {
        let rows = ["#x###", "#@/.#", "#####"];
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                  "legend": {{ "#": "wall", ".": "floor", "x": "hull_crack", "/": "frame" }},
                  "player_wears": [ {{ "item": "suit" }} ],
                  "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let mut world = World::new(parse_map(&json).unwrap(), TEST_SEED);
        for n in 0..scraps {
            let material = u16::from(n == 0);
            let scrap = Item::new(2, material, world.item_types());
            world.worn[0].pockets[0].push(scrap);
        }
        world.remember_carried();
        world
    }

    const CRACK: Pos = Pos::new(1, 0, 0);
    const FRAME: Pos = Pos::new(2, 1, 0);

    fn repair(world: &mut World, at: Pos) -> Vec<Event> {
        world.apply(Command::Interact { at, action: REPAIR })
    }

    #[test]
    fn patching_a_crack_uses_the_scrap_and_is_made_of_it() {
        let mut world = repair_world(2);
        let events = without_ambient(repair(&mut world, CRACK));
        assert_eq!(
            events.last(),
            Some(&Event::Transformed {
                at: CRACK,
                action: REPAIR,
                was: 5
            })
        );
        assert_eq!(world.seconds(), 30, "the recipe's time");
        assert_eq!(world.map().get(CRACK), Some(Tile::WALL));
        assert_eq!(world.structure_at(CRACK).unwrap().id, "wall");
        assert_eq!(
            world.material_at(CRACK).unwrap().id,
            "hard_alloy",
            "the first scrap used"
        );
        assert_eq!(world.carried_count(2), 0, "both scraps used up");
    }

    #[test]
    fn a_patched_crack_stops_the_leak() {
        let mut world = repair_world(2);
        repair(&mut world, CRACK);
        let vented = world.map().vented();
        world.apply(Command::Wait);
        assert_eq!(world.map().vented(), vented);
    }

    #[test]
    fn without_enough_scrap_nothing_happens() {
        let mut world = repair_world(1);
        assert_eq!(
            repair(&mut world, CRACK),
            vec![Event::Unable {
                action: REPAIR,
                blocked: Blocked::Missing {
                    item: 2,
                    need: 2,
                    have: 1,
                    tag: Some(0)
                }
            }]
        );
        assert_eq!(world.seconds(), 0);
        assert_eq!(world.carried_count(2), 1);
    }

    #[test]
    fn a_repaired_frame_keeps_its_own_material_and_needs_you_off_it_and_it_clear() {
        let mut world = repair_world(1); // one hard alloy scrap
        world.apply(Command::Move(Dir::East)); // onto the frame
        assert_eq!(
            interact::blocked(&world, FRAME, REPAIR),
            Some(Blocked::StandingInIt)
        );
        world.apply(Command::Move(Dir::West));
        let lying = Item::new(2, 0, world.item_types());
        world.floor_items.push(FloorItem {
            at: FRAME,
            item: lying,
        });
        assert_eq!(
            interact::blocked(&world, FRAME, REPAIR),
            Some(Blocked::Cluttered)
        );
        world.floor_items.clear();
        repair(&mut world, FRAME);
        assert_eq!(world.map().get(FRAME), Some(Tile::WALL));
        assert_eq!(world.material_at(FRAME).unwrap().id, "steel", "kept");
    }

    #[test]
    fn blacking_out_partway_keeps_the_scrap_and_the_crack() {
        let mut world = repair_world(2);
        for x in 1..4 {
            world
                .map
                .set_air(Pos::new(x, 1, 0), crate::air::Mix::VACUUM);
        }
        world.breath = 10;
        let events = repair(&mut world, CRACK);
        assert!(events.contains(&Event::BlackedOut(Cause::Air)));
        assert_eq!(world.map().get(CRACK), Some(Tile::CRACK));
        assert_eq!(world.carried_count(2), 2);
    }

    // --- Crafting --------------------------------------------------------------

    /// The test crafts' numbers: a cutter from 2 metal scrap, and two
    /// lamps from a scrap and a cutter with LASER 1.
    const CRAFT_CUTTER: u16 = 0;
    const CRAFT_LAMPS: u16 = 1;

    /// Crafts, and returns the events but the ambient sounds and the air
    /// hissing out of the test room's cracked hull.
    fn craft(world: &mut World, craft: u16) -> Vec<Event> {
        let events = without_ambient(world.apply(Command::Craft(craft)));
        let hiss = |e: &Event| matches!(e, Event::AirEscaping);
        events.into_iter().filter(|e| !hiss(e)).collect()
    }

    #[test]
    fn a_craft_is_known_once_you_have_carried_anything_it_uses() {
        // Two scraps in your pockets from the start: both crafts use scrap,
        // so both are known (D82), though the lamps also need a cutter,
        // which you've never had: that's what to look for.
        let mut world = repair_world(2);
        assert!(world.has_carried(2) && !world.has_carried(1));
        assert_eq!(world.known_crafts(), [CRAFT_CUTTER, CRAFT_LAMPS]);
        assert!(matches!(
            world.craft_blocked(CRAFT_LAMPS),
            Some(Blocked::Needs { .. })
        ));
        assert_eq!(world.craft_blocked(99), Some(Blocked::NotPossible));
        craft(&mut world, CRAFT_CUTTER);
        assert_eq!(world.known_crafts(), [CRAFT_CUTTER, CRAFT_LAMPS]);
        // Dropping things doesn't make you forget.
        world.apply(Command::Drop(ItemPath {
            worn: 0,
            pocket: 0,
            index: 0,
        }));
        assert_eq!(world.carried().len(), 0);
        assert_eq!(world.known_crafts(), [CRAFT_CUTTER, CRAFT_LAMPS]);
    }

    /// The `Inspired` events among `events`, as (item kind, crafts).
    fn inspired(events: &[Event]) -> Vec<(u16, usize)> {
        let each = events.iter().filter_map(|e| match *e {
            Event::Inspired { item, crafts } => Some((item, crafts)),
            _ => None,
        });
        each.collect()
    }

    #[test]
    fn a_new_kind_of_item_says_how_many_crafts_it_taught() {
        // A cutter on its own teaches the lamps, which use one (D82).
        let mut world = cabinet_room(&["#*###", "#@c.#", "#####"], r#"[ { "item": "cutter" } ]"#);
        let events = world.apply(Command::Interact {
            at: CABINET,
            action: TAKE_OUT,
        });
        assert!(world.has_carried(CUTTER));
        assert_eq!(inspired(&events), [(CUTTER, 1)]);
        // Scrap teaches the one craft left, the cutter, at the end of
        // whatever command brought it.
        let scrap = Item::new(SCRAP, 0, world.item_types());
        world.worn[0].pockets[1].push(scrap.clone());
        assert_eq!(inspired(&world.apply(Command::Wait)), [(SCRAP, 1)]);
        // More of a kind you've had before teaches nothing new.
        world.worn[0].pockets[1].push(scrap);
        assert_eq!(inspired(&world.apply(Command::Wait)), []);
    }

    /// The repair world with two steel scraps (material 0) and `alloy`
    /// hard-alloy ones (material 1) in your pocket, steel first.
    fn mixed_scrap(alloy: usize) -> World {
        let mut world = repair_world(0);
        for material in [0, 0].into_iter().chain(std::iter::repeat_n(1, alloy)) {
            let scrap = Item::new(SCRAP, material, world.item_types());
            world.worn[0].pockets[0].push(scrap);
        }
        world.remember_carried();
        world
    }

    const STEEL_SCRAP: ItemRef = ItemRef {
        kind: SCRAP,
        material: 0,
    };
    const ALLOY_SCRAP: ItemRef = ItemRef {
        kind: SCRAP,
        material: 1,
    };

    #[test]
    fn with_enough_of_two_kinds_of_scrap_both_are_choices() {
        let world = mixed_scrap(3);
        assert_eq!(
            world.craft_choices(CRAFT_CUTTER),
            [vec![(STEEL_SCRAP, 2), (ALLOY_SCRAP, 3)]]
        );
        // With only one hard-alloy scrap, steel is the only way to fill
        // a row of two: no choice.
        let world = mixed_scrap(1);
        assert_eq!(world.craft_choices(CRAFT_CUTTER), [vec![(STEEL_SCRAP, 2)]]);
        assert!(world.craft_choices(99).is_empty());
    }

    #[test]
    fn crafting_with_a_pick_uses_only_that_kind_and_material() {
        // Left to itself, the world takes the last scraps put away: alloy.
        let mut world = mixed_scrap(2);
        let mut picks = [None; PICK_ROWS];
        picks[0] = Some(STEEL_SCRAP);
        let events = world.apply(Command::CraftWith {
            craft: CRAFT_CUTTER,
            picks,
        });
        let steel_cutter = ItemRef {
            kind: CUTTER,
            material: 0,
        };
        assert!(events.contains(&Event::Crafted {
            craft: CRAFT_CUTTER,
            item: steel_cutter
        }));
        assert_eq!(world.carried_count(SCRAP), 2, "the alloy is left");
        // Picking what isn't at hand is refused, at no cost.
        let seconds = world.seconds();
        let events = world.apply(Command::CraftWith {
            craft: CRAFT_CUTTER,
            picks,
        });
        assert!(matches!(
            events[..],
            [Event::CannotCraft {
                blocked: Blocked::Missing { have: 0, .. },
                ..
            }]
        ));
        assert_eq!(world.seconds(), seconds);
    }

    #[test]
    fn crafting_takes_its_time_uses_its_items_and_makes_it_of_what_was_used() {
        // The first scrap is hard alloy, the second steel.
        let mut world = repair_world(2);
        let events = craft(&mut world, CRAFT_CUTTER);
        let cutter = ItemRef {
            kind: 1,
            material: 1,
        };
        // The scraps already taught the lamps craft (D82), so the cutter
        // teaches nothing new.
        assert_eq!(
            events,
            vec![Event::Crafted {
                craft: CRAFT_CUTTER,
                item: cutter
            }]
        );
        assert_eq!(world.seconds(), 60);
        assert_eq!(world.carried_count(2), 0, "both scraps used");
        assert_eq!(world.carried_count(1), 1);
    }

    #[test]
    fn a_craft_can_make_several_of_its_own_material_with_the_right_tool() {
        let mut world = repair_world(3);
        craft(&mut world, CRAFT_CUTTER); // leaves one scrap
        // The lamps need LASER 1, which the new cutter has, and use it up.
        let events = craft(&mut world, CRAFT_LAMPS);
        let lamp = ItemRef {
            kind: 3,
            material: 0,
        };
        let made = Event::Crafted {
            craft: CRAFT_LAMPS,
            item: lamp,
        };
        assert_eq!(events, vec![made; 2], "two, of the lamp's own steel");
        assert_eq!((world.carried_count(1), world.carried_count(3)), (0, 2));
    }

    /// A dark room drawn by `rows` with the test `"bench"` (`BB`), which
    /// makes crafts within reach twice as fast; you're at `@` in a suit
    /// with two steel scraps.
    fn bench_world(rows: &[&str]) -> World {
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                  "legend": {{ "#": "wall", ".": "floor",
                      "B": {{ "structure": "floor", "furniture": "bench" }} }},
                  "player_wears": [ {{ "item": "suit" }} ],
                  "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let mut world = World::new(parse_map(&json).unwrap(), TEST_SEED);
        for _ in 0..2 {
            let scrap = Item::new(2, 0, world.item_types());
            world.worn[0].pockets[0].push(scrap);
        }
        world.remember_carried();
        world
    }

    #[test]
    fn a_workbench_within_reach_halves_a_crafts_time() {
        // The bench is diagonally beside you.
        let mut world = bench_world(&["#####", "#.BB#", "#@..#", "#####"]);
        assert_eq!(world.workbench().map(|b| b.id.as_str()), Some("bench"));
        let cutter = world.content().crafts()[usize::from(CRAFT_CUTTER)].clone();
        assert_eq!((cutter.seconds, world.craft_seconds(&cutter)), (60, 30));
        let quick = Craft {
            seconds: 1,
            ..cutter.clone()
        };
        assert_eq!(world.craft_seconds(&quick), 1, "rounded up, not to 0");
        craft(&mut world, CRAFT_CUTTER);
        assert_eq!(world.seconds(), 30);
        assert_eq!(world.carried_count(1), 1, "the cutter, made");
        // Two tiles away, it's out of reach.
        let far = bench_world(&["######", "#..BB#", "#@...#", "######"]);
        assert_eq!(far.workbench(), None);
        assert_eq!(far.craft_seconds(&cutter), 60);
    }

    #[test]
    fn what_can_not_be_crafted_says_why_and_takes_no_time() {
        let mut world = repair_world(2);
        craft(&mut world, CRAFT_CUTTER);
        let before = world.seconds();
        assert_eq!(
            craft(&mut world, CRAFT_LAMPS),
            vec![Event::CannotCraft {
                craft: CRAFT_LAMPS,
                blocked: Blocked::Missing {
                    item: 2,
                    need: 1,
                    have: 0,
                    tag: None
                }
            }]
        );
        assert_eq!(world.seconds(), before, "no time passed");
        // Without a LASER tool (the cutter dropped), that comes first.
        world.apply(Command::Drop(ItemPath {
            worn: 0,
            pocket: 0,
            index: 0,
        }));
        let laser = world.content().quality_index("LASER").unwrap();
        assert_eq!(
            world.craft_blocked(CRAFT_LAMPS),
            Some(Blocked::Needs {
                quality: laser,
                level: 1
            })
        );
    }

    #[test]
    fn what_you_make_with_no_room_for_it_falls_at_your_feet() {
        let mut world = repair_world(0);
        // Each pocket: a cutter (800 ml) and two scraps (100 ml each).
        for pocket in 0..2 {
            // `world.worn` changes while `world.content` is read: separate
            // fields, so Rust allows it.
            let types = world.content.item_types.list();
            let pockets = &mut world.worn[0].pockets[pocket];
            pockets.push(Item::new(1, 0, types));
            for _ in 0..2 {
                pockets.push(Item::new(2, 0, types));
            }
        }
        world.remember_carried();
        let events = craft(&mut world, CRAFT_CUTTER);
        let cutter = ItemRef {
            kind: 1,
            material: 0,
        };
        assert_eq!(events, vec![Event::NoRoom(cutter), Event::Fell(cutter)]);
        assert_eq!(world.items_at(world.player()).count(), 1);
    }

    #[test]
    fn blacking_out_partway_makes_nothing_and_uses_nothing() {
        let mut world = repair_world(2);
        for x in 1..4 {
            world
                .map
                .set_air(Pos::new(x, 1, 0), crate::air::Mix::VACUUM);
        }
        world.breath = 10;
        let events = craft(&mut world, CRAFT_CUTTER);
        assert!(events.contains(&Event::BlackedOut(Cause::Air)));
        assert_eq!((world.carried_count(2), world.carried_count(1)), (2, 0));
    }

    #[test]
    fn what_you_have_carried_is_part_of_the_state_and_checked_on_load() {
        let world = repair_world(2);
        let mut forgot = world.clone();
        forgot.carried_kinds.clear();
        assert_ne!(forgot.state_hash(), world.state_hash());
        let mut odd = world.clone();
        odd.carried_kinds.push(99);
        assert_eq!(
            odd.check_consistent(),
            Err("remembers carrying item type 99, which doesn't exist".into())
        );
    }

    #[test]
    fn counting_and_finding_item_types() {
        let world = repair_world(2);
        assert_eq!(world.item_type_index("scrap"), Some(2));
        assert_eq!(world.item_type_index("cheese"), None);
        assert_eq!(world.carried_count(1), 0);
    }
}
