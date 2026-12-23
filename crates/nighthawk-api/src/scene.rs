//! The API's answers: everything a front-end needs to show the game, as
//! plain data (decision D98).
//!
//! A [`Scene`] says what your character can see and do. It says what
//! things *are* (content ids, names, readings), never how they look: no
//! characters, colours, keys or layout. It holds only what your character
//! sees or remembers, so no front-end can give anything away.
//!
//! Every type turns into JSON with serde, which is how the browser gets
//! them. A Rust front-end can use them as they are.

use nighthawk_sim::{
    BREATH_FULL, Command, HOUR_AWAKE, MOST_UNEASE, Material, Mix, Pos, PowerGrid, Vertical,
    WAIT_SECONDS, WARMTH_FULL, World, options_at,
};
use serde::Serialize;

use crate::describe::{
    self, capitalised, celsius, duration, kilopascals, percent, side_letter, tile_name,
};
use crate::panel::Show;
use crate::text;

/// What to show right now, whichever screen the game is on.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scene {
    /// Goes up with every change. A request sends it back, so one made
    /// from an out-of-date screen can be refused.
    pub revision: u64,
    /// Whether the request that got this was refused as out of date. Then
    /// nothing was done, and this is how things really stand.
    pub stale: bool,
    pub screen: Screen,
}

/// Which screen the game is on, with what's on it. In JSON, `is` names it:
/// `{ "is": "playing", "player": … }`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Screen {
    Title(Title),
    /// Boxed, since a game's view is much bigger than a title menu.
    Playing(Box<Playing>),
}

/// The title menu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Title {
    /// Whether there's a saved game to go on with.
    pub can_continue: bool,
    /// Something to say, like why a save didn't load.
    pub message: Option<String>,
}

/// A game being played.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Playing {
    /// The seed, as text: JavaScript can't hold every 64-bit number.
    pub seed: String,
    /// The name of the deck you're on, like "Stasis and medical deck".
    pub deck_name: String,
    /// How many decks the ship has, and this one's size in tiles.
    pub decks: i32,
    pub width: i32,
    pub height: i32,
    pub date: String,
    pub time: String,
    pub player: Pos,
    pub meters: Vec<Meter>,
    /// The air and temperature where you stand.
    pub readings: Vec<Reading>,
    /// Every tile of this deck you see or remember. The rest aren't here.
    pub tiles: Vec<Seen>,
    /// What you can do wherever you are: wait, sleep, climb.
    pub choices: Vec<Choice>,
    /// The tiles within reach with something to do, nearest first.
    pub reach: Vec<Look>,
    /// The latest messages, oldest first.
    pub log: Vec<String>,
    /// Set while you're blacked out: then nothing else can be done.
    pub blackout: Option<Blackout>,
}

/// One of your needs, or your suit's air.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Meter {
    pub id: &'static str,
    pub label: &'static str,
    /// From 0 (as bad as it gets) to 100.
    pub percent: u64,
    /// What to say in place of the percentage, like a countdown.
    pub text: Option<String>,
}

/// A measurement, like "Air: 101.3 kPa".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reading {
    pub label: String,
    pub value: String,
    /// Something to worry about, like air venting to space.
    pub bad: bool,
}

impl Reading {
    fn new(label: impl Into<String>, value: impl Into<String>) -> Reading {
        Reading {
            label: label.into(),
            value: value.into(),
            bad: false,
        }
    }

    fn bad(self) -> Reading {
        Reading { bad: true, ..self }
    }
}

/// A tile you see or remember, by content id (like `"bulkhead"`). What
/// doesn't apply is left out of the JSON, since there are hundreds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Seen {
    pub x: i32,
    pub y: i32,
    pub structure: String,
    /// What it's made of, if you can see it now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub furniture: Option<String>,
    /// Which tile of the furniture this is, if it covers several.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<Part>,
    /// The top item lying there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    /// Remembered, not in sight.
    #[serde(skip_serializing_if = "is_false")]
    pub remembered: bool,
    /// A light or machine that has no power.
    #[serde(skip_serializing_if = "is_false")]
    pub unpowered: bool,
}

/// One tile of a piece of furniture that covers several, so it can be drawn
/// as one thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Part {
    /// Columns and rows from the piece's top-left tile.
    pub x: i32,
    pub y: i32,
    /// The piece is turned a quarter, so its width and height are swapped.
    pub turned: bool,
}

/// Serde's `skip_serializing_if` passes the field by reference.
fn is_false(value: &bool) -> bool {
    !value
}

/// A closer look at one tile: what it is, and what you can do to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Look {
    pub at: Pos,
    /// Which way it is from you: "here", "north", "nearby".
    pub way: String,
    pub name: String,
    pub material: Option<String>,
    pub visible: bool,
    pub readings: Vec<Reading>,
    /// What its material is like: how heavy, how hard, what cuts it.
    pub made_of: Vec<Reading>,
    /// A few sentences: what lies there, what it is, how it's doing.
    pub about: String,
    pub choices: Vec<Choice>,
}

/// Something you could do: the words for it, and the command to send. A
/// front-end never works out a rule or builds a command of its own from
/// what it knows; it offers these.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choice {
    /// The content id of the action, like `"cut"`, so a front-end can
    /// give it a key or a picture. `None` for what isn't an action from
    /// `data/actions/`.
    pub action: Option<String>,
    pub label: String,
    /// What it uses up, like "2 metal scrap".
    pub uses: Option<String>,
    /// How long it takes, like "1 min 30 s".
    pub takes: Option<String>,
    /// Worth knowing first, like that an airlock's other door will shut.
    pub note: Option<String>,
    /// Why it can't be done now. Without one, it can.
    pub blocked: Option<String>,
    pub does: Does,
}

/// What choosing something does. In JSON, `{ "commands": ["wait"] }` or
/// `{ "opens": "crafting" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Does {
    /// Send these, together (`Act::Commands`). Usually it's one; moving a
    /// whole stack is one for each thing in it.
    Commands(Vec<Command>),
    /// Show this panel, which asks something more first.
    Opens(Show),
}

impl Choice {
    /// Something that can always be done.
    pub(crate) fn free(label: impl Into<String>, takes: Option<u64>, command: Command) -> Choice {
        let short = |s: u64| duration(u32::try_from(s).unwrap_or(u32::MAX));
        Choice {
            action: None,
            label: label.into(),
            uses: None,
            takes: takes.map(short),
            note: None,
            blocked: None,
            does: Does::Commands(vec![command]),
        }
    }

    /// Something that leads to another panel.
    pub(crate) fn opens(label: impl Into<String>, show: Show) -> Choice {
        Choice {
            does: Does::Opens(show),
            ..Choice::free(label, None, Command::Wait)
        }
    }
}

/// Being blacked out (D63): why, and how to come to, if anything can
/// bring you back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Blackout {
    pub why: String,
    pub wake: Option<Choice>,
}

/// The game in `world` as your character knows it, with its message `log`.
pub fn playing(world: &World, log: &[String]) -> Playing {
    let map = world.map();
    let player = world.player();
    let grid = world.power_grid();
    let deck = (0..map.height()).flat_map(|y| (0..map.width()).map(move |x| (x, y)));
    let tiles = deck.filter_map(|(x, y)| seen(world, &grid, Pos::new(x, y, player.z)));
    Playing {
        seed: world.seed().to_string(),
        deck_name: world.deck_name(player.z).to_string(),
        decks: map.depth(),
        width: map.width(),
        height: map.height(),
        date: world.now().date_text(),
        time: world.now().time_text(),
        player,
        meters: meters(world),
        readings: air_readings(world, player),
        tiles: tiles.collect(),
        choices: own_choices(world),
        reach: reach(world),
        log: log.to_vec(),
        blackout: blackout(world),
    }
}

/// Which tile of a piece of furniture of kind `kind` is at `at`, or `None`
/// if it covers only one. You may remember something that's gone since;
/// then there's no piece of that kind there to ask, and it's `None` too.
fn part(world: &World, kind: u16, at: Pos) -> Option<Part> {
    let piece = world.furniture_at(at).filter(|p| p.kind == kind)?;
    let size = world.furniture_kind_at(at)?.size;
    (size != [1, 1]).then_some(Part {
        x: at.x - piece.at.x,
        y: at.y - piece.at.y,
        turned: piece.turned,
    })
}

/// The tile at `at` as you see or remember it, or `None` if you never have.
fn seen(world: &World, grid: &PowerGrid, at: Pos) -> Option<Seen> {
    let memory = world.remembered(at)?;
    let content = world.content();
    let structure = world.structures().get(usize::from(memory.structure))?;
    let furniture = memory
        .furniture
        .and_then(|k| content.furniture().get(usize::from(k)));
    let item = memory
        .item
        .and_then(|k| world.item_types().get(usize::from(k)));
    // Only what's in sight says what it's made of and whether it's on.
    let visible = world.is_visible(at);
    let material = describe::material_here(world, at).filter(|_| visible);
    let unpowered = visible
        && (world.is_unpowered_in(grid, at) || world.furniture_powered(grid, at) == Some(false));
    Some(Seen {
        x: at.x,
        y: at.y,
        structure: structure.id.clone(),
        material: material.map(|m| m.id.clone()),
        furniture: furniture.map(|f| f.id.clone()),
        part: memory.furniture.and_then(|kind| part(world, kind, at)),
        item: item.map(|i| i.id.clone()),
        remembered: !visible,
        unpowered,
    })
}

/// Your needs, and your suit's air while you wear a sealed one.
pub(crate) fn meters(world: &World) -> Vec<Meter> {
    let share = |value: u64, full: u64| value.min(full) * 100 / full.max(1);
    let meter = |id, label, percent| Meter {
        id,
        label,
        percent,
        text: None,
    };
    // Rested at 100%, spent after 48 hours awake (D80).
    let awake = 48 * HOUR_AWAKE;
    let energy = awake - world.sleep_pressure().min(awake);
    let nerve = MOST_UNEASE - world.unease().min(MOST_UNEASE);
    let mut meters = vec![
        meter(
            "breath",
            "Breath",
            share(u64::from(world.breath()), u64::from(BREATH_FULL)),
        ),
        meter(
            "warmth",
            "Warmth",
            share(u64::from(world.warmth()), u64::from(WARMTH_FULL)),
        ),
        meter("energy", "Energy", share(energy, awake)),
        meter("nerve", "Nerve", share(nerve, MOST_UNEASE)),
    ];
    if world.worn_suit().is_some() {
        let (left, full) = world.suit_o2().unwrap_or((0, 1));
        let time = world.suit_seconds_left().map(text::minutes_seconds);
        meters.push(Meter {
            text: Some(time.unwrap_or_else(|| "no canister".into())),
            ..meter("suit", "Suit air", share(u64::from(left), u64::from(full)))
        });
    }
    meters
}

/// The air and temperature at `at`: a wall's temperature, a pressure
/// door's gauges (D65), or a floor's air.
fn air_readings(world: &World, at: Pos) -> Vec<Reading> {
    let map = world.map();
    let tile = map.get(at).unwrap_or_default();
    let gauges = world
        .structure_at(at)
        .is_some_and(|s| s.interlock_tiles.is_some());
    if gauges {
        return gauge_readings(world, at);
    }
    if !tile.holds_air() {
        return temperature(map.solid_temperature(at)).into_iter().collect();
    }
    let mix = map.air(at).unwrap_or(Mix::VACUUM);
    let mut readings = vec![pressure(mix, map.survey().is_venting(at))];
    // Under 50 Pa is as good as nothing: a mix of so little reads oddly.
    if let Some([o2, n2, co2]) = mix.per_mille().filter(|_| mix.total() >= 50) {
        readings.push(Reading::new("O₂", percent(o2)));
        readings.push(Reading::new("CO₂", percent(co2)));
        readings.push(Reading::new("N₂", percent(n2)));
    }
    readings.extend(temperature(map.temperature(at)));
    readings
}

/// A tile's air pressure, and whether it's leaking away.
fn pressure(mix: Mix, venting: bool) -> Reading {
    let kpa = format!("{} kPa", kilopascals(mix.total()));
    match (venting, mix.total()) {
        (true, _) => Reading::new("Air, venting to space", kpa).bad(),
        (false, 0..50) => Reading::new("Air", "vacuum").bad(),
        (false, _) => Reading::new("Air", kpa),
    }
}

fn temperature(mk: Option<u32>) -> Option<Reading> {
    mk.map(|mk| Reading::new("Temperature", celsius(mk)))
}

/// What a pressure door's gauges read: the air on each side of it.
fn gauge_readings(world: &World, at: Pos) -> Vec<Reading> {
    let sides = world.map().survey().beside(at).into_iter();
    sides
        .map(|(dir, side)| {
            let kpa = format!("{} kPa", kilopascals(side.pressure_pa));
            let label = format!("Air to the {}", side_letter(dir));
            match side.is_venting() {
                true => Reading::new(label, format!("{kpa}, venting")).bad(),
                false => Reading::new(label, kpa),
            }
        })
        .collect()
}

/// What you can do wherever you are: climb the ladder you're on, wait,
/// or sleep.
fn own_choices(world: &World) -> Vec<Choice> {
    let here = world.map().get(world.player()).unwrap_or_default();
    let climb = here.climb.map(|way| {
        let label = match way {
            Vertical::Up => "Climb up",
            Vertical::Down => "Climb down",
        };
        let takes = Some(nighthawk_sim::CLIMB_SECONDS);
        Choice::free(label, takes, Command::Climb(way))
    });
    let wait = Choice::free("Wait", Some(WAIT_SECONDS), Command::Wait);
    let sleep = Choice {
        note: Some("until you're rested, or something wakes you".into()),
        blocked: world.sleep_blocked().and_then(text::describe),
        ..Choice::free("Sleep", None, Command::Sleep)
    };
    climb.into_iter().chain([wait, sleep]).collect()
}

/// The tiles within reach that have something to do, your own first.
fn reach(world: &World) -> Vec<Look> {
    let me = world.player();
    let around = nighthawk_sim::Dir::ALL.map(|dir| me.step(dir));
    std::iter::once(me)
        .chain(around)
        .map(|at| look(world, at))
        .filter(|look| !look.choices.is_empty())
        .collect()
}

/// A closer look at the tile at `at`. A tile you've never seen says so
/// and nothing more.
pub fn look(world: &World, at: Pos) -> Look {
    let visible = world.is_visible(at);
    let known = visible || world.remembered(at).is_some();
    let blank = Look {
        at,
        way: describe::way_to(world, at).to_string(),
        name: "Somewhere you haven't seen".into(),
        material: None,
        visible,
        readings: Vec::new(),
        made_of: Vec::new(),
        about: String::new(),
        choices: Vec::new(),
    };
    if !known {
        return blank;
    }
    if !visible {
        return Look {
            name: remembered_name(world, at),
            about: describe::remembered_description(world, at),
            ..blank
        };
    }
    let tile = world.map().get(at).unwrap_or_default();
    let material = describe::material_here(world, at);
    Look {
        name: tile_name(world, at, tile),
        material: material.map(|m| m.name.clone()),
        made_of: material.map_or_else(Vec::new, |m| material_facts(world, m)),
        readings: air_readings(world, at),
        about: describe::seen_description(world, at).trim().to_string(),
        choices: tile_choices(world, at),
        ..blank
    }
}

/// What a material is like, and what works it: "Cut by: LASER 2".
fn material_facts(world: &World, m: &Material) -> Vec<Reading> {
    let mut facts = vec![
        Reading::new("Density", format!("{} kg/m³", m.density)),
        Reading::new("Melts at", describe::melts(m.melting_point)),
        Reading::new("Hardness", format!("{} HV", m.hardness)),
        Reading::new("Heat capacity", format!("{} J/kg·K", m.specific_heat)),
        Reading::new(
            "Conducts heat",
            format!("{} W/m·K", describe::watts(m.thermal_conductivity)),
        ),
    ];
    let actions = world.content().actions().iter();
    let by_material = actions.filter(|a| a.tool_from_material);
    facts.extend(by_material.map(|action| {
        let label = format!("{} by", action.name);
        Reading::new(label, describe::worked_by(m, &action.id))
    }));
    facts
}

/// The name of what you remember at `at`: the furniture, or the structure.
fn remembered_name(world: &World, at: Pos) -> String {
    let Some(memory) = world.remembered(at) else {
        return String::new();
    };
    let furniture = memory
        .furniture
        .and_then(|k| world.content().furniture().get(usize::from(k)))
        .map(|f| f.name.as_str());
    let structure = world.structures().get(usize::from(memory.structure));
    let name = furniture.or(structure.map(|s| s.name.as_str()));
    capitalised(name.unwrap_or_default())
}

/// What you can do to the tile at `at`, and why not for the rest.
fn tile_choices(world: &World, at: Pos) -> Vec<Choice> {
    let options = options_at(world, at).into_iter();
    options
        .map(|option| {
            let action = &world.content().actions()[usize::from(option.action)];
            let uses = describe::uses(world, at, &action.id);
            let recipe = world.recipe_for(&action.id, at);
            let cycles = nighthawk_sim::cycles_first(world, at, option.action);
            Choice {
                action: Some(action.id.clone()),
                label: action.name.clone(),
                uses: uses.strip_prefix(": ").map(str::to_string),
                takes: recipe.map(|r| duration(r.seconds)),
                note: cycles.then(|| "shuts the other door first".to_string()),
                blocked: option
                    .blocked
                    .map(|b| text::blocked_reason(b, option.action, Some(world))),
                does: Does::Commands(vec![Command::Interact {
                    at,
                    action: option.action,
                }]),
            }
        })
        .collect()
}

/// While you're blacked out: why, and how to come to.
fn blackout(world: &World) -> Option<Blackout> {
    if world.is_conscious() {
        return None;
    }
    let why = world
        .blackout_cause()
        .map_or_else(String::new, |cause| text::blackout_text(cause, world.now()));
    let wake = world.wake_spot().map(|(_, kind)| {
        let beside = world.content().furniture().get(usize::from(kind));
        let name = beside.map_or("pod", |k| k.name.as_str());
        Choice::free(format!("Wake up beside the {name}"), None, Command::WakeUp)
    });
    Some(Blackout { why, wake })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{load_content, load_start_map};
    use nighthawk_sim::{Dir, parse_map};

    /// A world drawn in `rows`, made of the shipped content.
    fn world(rows: &[&str], extra: &str) -> World {
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                 "legend": {{ "#": "bulkhead", ".": "deck_plating", "@": "deck_plating",
                             "E": "emergency_light", "+": "door", "x": "hull_crack",
                             "P": "airlock_door", "^": "ladder_up",
                             "b": {{ "structure": "deck_plating", "furniture": "bunk" }},
                             "c": {{ "structure": "deck_plating", "furniture": "cargo_crate" }},
                             "t": {{ "structure": "deck_plating", "furniture": "bunk", "turned": true }} }},
                 {extra} "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let content = load_content(&crate::content::data_dir().unwrap()).unwrap();
        World::new(parse_map(&json, &content).unwrap(), 1)
    }

    /// The one command `choice` sends.
    fn command(choice: &Choice) -> Command {
        match &choice.does {
            Does::Commands(commands) => commands[0],
            Does::Opens(show) => panic!("opens {show:?}"),
        }
    }

    fn room() -> World {
        world(&["##E##", "#...#", "#.@.+", "#####"], "")
    }

    fn nighthawk() -> World {
        World::new(load_start_map(None).unwrap(), 42)
    }

    #[test]
    fn a_scene_holds_only_tiles_you_have_seen() {
        let world = nighthawk();
        let scene = playing(&world, &[]);
        assert!(!scene.tiles.is_empty());
        let known = |t: &Seen| {
            world
                .remembered(Pos::new(t.x, t.y, scene.player.z))
                .is_some()
        };
        assert!(scene.tiles.iter().all(known));
        let whole_deck = usize::try_from(scene.width * scene.height).unwrap();
        assert!(scene.tiles.len() < whole_deck);
    }

    #[test]
    fn tiles_say_what_they_are_by_content_id() {
        let scene = playing(&room(), &[]);
        let door = scene.tiles.iter().find(|t| (t.x, t.y) == (4, 2)).unwrap();
        assert_eq!(door.structure, "door");
        assert!(!door.remembered);
        let json = serde_json::to_value(door).unwrap();
        // What doesn't apply is left out.
        assert!(json.get("furniture").is_none() && json.get("remembered").is_none());
    }

    #[test]
    fn furniture_covering_several_tiles_says_which_one_each_is() {
        let world = world(&["##EE##", "#.@bb#", "#.t..#", "#.t.c#", "######"], "");
        let scene = playing(&world, &[]);
        let part = |x, y| scene.tiles.iter().find(|t| (t.x, t.y) == (x, y))?.part;
        let is = |x, y, turned| Some(Part { x, y, turned });
        assert_eq!([part(3, 1), part(4, 1)], [is(0, 0, false), is(1, 0, false)]);
        assert_eq!([part(2, 2), part(2, 3)], [is(0, 0, true), is(0, 1, true)]);
        assert_eq!(part(4, 3), None, "a crate covers one tile");
        // The kind you remember isn't what's there now.
        assert_eq!(super::part(&world, u16::MAX, Pos::new(3, 1, 0)), None);
    }

    #[test]
    fn a_remembered_tile_does_not_say_what_it_is_made_of_or_what_you_can_do() {
        let mut world = nighthawk();
        let start = world.player();
        for _ in 0..12 {
            world.apply(Command::Move(Dir::West));
        }
        let scene = playing(&world, &[]);
        let memory = scene
            .tiles
            .iter()
            .find(|t| t.remembered)
            .expect("something out of sight");
        assert_eq!((memory.material.as_ref(), memory.unpowered), (None, false));
        let at = Pos::new(memory.x, memory.y, start.z);
        let look = look(&world, at);
        assert!(!look.visible && look.choices.is_empty() && look.readings.is_empty());
        assert!(!look.name.is_empty());
    }

    #[test]
    fn a_tile_never_seen_gives_nothing_away() {
        let world = nighthawk();
        let hidden = world
            .map()
            .positions()
            .find(|&p| world.remembered(p).is_none())
            .unwrap();
        let look = look(&world, hidden);
        assert_eq!(look.name, "Somewhere you haven't seen");
        assert!(look.about.is_empty() && look.material.is_none());
        assert_eq!(remembered_name(&world, hidden), "");
    }

    #[test]
    fn a_choice_carries_the_command_that_does_it() {
        let mut world = room();
        world.apply(Command::Move(Dir::East));
        let look = look(&world, Pos::new(4, 2, 0));
        let open = look
            .choices
            .iter()
            .find(|c| c.action.as_deref() == Some("open"))
            .unwrap();
        assert_eq!((open.blocked.as_ref(), open.label.as_str()), (None, "Open"));
        world.apply(command(open));
        assert_eq!(
            world.structure_at(Pos::new(4, 2, 0)).unwrap().id,
            "door_open"
        );
    }

    #[test]
    fn what_you_cannot_do_says_why() {
        let look = look(&room(), Pos::new(4, 2, 0));
        let open = look
            .choices
            .iter()
            .find(|c| c.action.as_deref() == Some("open"))
            .unwrap();
        assert!(open.blocked.as_ref().is_some_and(|why| !why.is_empty()));
    }

    #[test]
    fn reach_lists_the_tiles_beside_you_with_something_to_do() {
        let mut world = room();
        world.apply(Command::Move(Dir::East));
        let near = reach(&world);
        assert!(
            near.iter().any(|l| l.name == "Door" && l.way == "east"),
            "{near:?}"
        );
        assert!(near.iter().all(|l| !l.choices.is_empty()));
    }

    #[test]
    fn readings_cover_air_walls_gauges_and_leaks() {
        let labels = |world: &World, at| -> Vec<(String, bool)> {
            air_readings(world, at)
                .into_iter()
                .map(|r| (r.label, r.bad))
                .collect()
        };
        let own = |list: &[(&str, bool)]| -> Vec<(String, bool)> {
            list.iter().map(|&(l, b)| (l.to_string(), b)).collect()
        };
        let sealed = room();
        let air = own(&[
            ("Air", false),
            ("O₂", false),
            ("CO₂", false),
            ("N₂", false),
            ("Temperature", false),
        ]);
        assert_eq!(labels(&sealed, Pos::new(1, 1, 0)), air);
        assert_eq!(
            labels(&sealed, Pos::new(0, 0, 0)),
            own(&[("Temperature", false)])
        );

        let mut leaking = world(&["##x####", "#.@P..#", "#######"], "");
        let gauges = own(&[("Air to the E", false), ("Air to the W", true)]);
        assert_eq!(labels(&leaking, Pos::new(3, 1, 0)), gauges);
        let here = Pos::new(2, 1, 0);
        assert_eq!(
            labels(&leaking, here)[0],
            ("Air, venting to space".to_string(), true)
        );
        leaking.apply(Command::Wait);
        assert_eq!(pressure(Mix::VACUUM, false).value, "vacuum");
    }

    #[test]
    fn meters_are_full_when_you_wake_and_a_suit_adds_its_air() {
        let meters_of = |world: &World| -> Vec<(&str, u64)> {
            meters(world).iter().map(|m| (m.id, m.percent)).collect()
        };
        let fresh = meters_of(&room());
        assert_eq!(
            fresh.iter().map(|m| m.0).collect::<Vec<_>>(),
            ["breath", "warmth", "energy", "nerve"]
        );
        assert!(fresh.iter().all(|m| m.1 >= 95), "{fresh:?}");

        let suited = |worn: &str| {
            let wears = format!(r#""player_wears": [{worn}],"#);
            meters(&world(&["#E#", "#@#", "###"], &wears))
                .pop()
                .unwrap()
        };
        let empty = suited(r#"{ "item": "rescue_suit" }"#);
        assert_eq!(
            (empty.id, empty.text.as_deref()),
            ("suit", Some("no canister"))
        );
    }

    #[test]
    fn ladders_add_a_climb() {
        let labels = |world: &World| -> Vec<String> {
            own_choices(world).into_iter().map(|c| c.label).collect()
        };
        assert_eq!(labels(&room()), ["Wait", "Sleep"]);
        let content = load_content(&crate::content::data_dir().unwrap()).unwrap();
        let decks = r##"{ "id": "t", "name": "T",
            "legend": { "@": "ladder_up", "v": "ladder_down" },
            "decks": [ { "rows": ["@"] }, { "rows": ["v"] } ] }"##;
        let mut world = World::new(parse_map(decks, &content).unwrap(), 1);
        assert_eq!(labels(&world), ["Climb up", "Wait", "Sleep"]);
        world.apply(command(&own_choices(&world)[0]));
        assert_eq!(labels(&world), ["Climb down", "Wait", "Sleep"]);
    }

    #[test]
    fn sleep_says_why_it_would_not_come() {
        let sleep = own_choices(&room()).pop().unwrap();
        assert_eq!(command(&sleep), Command::Sleep);
        assert_eq!(
            sleep.blocked.as_deref(),
            Some("You're not tired enough to sleep.")
        );
    }

    #[test]
    fn blacking_out_says_why_and_offers_what_can_wake_you() {
        assert_eq!(blackout(&room()), None);
        let mut lost = world(&["###", "#@x", "###"], "");
        for _ in 0..200 {
            lost.apply(Command::Wait);
        }
        let out = blackout(&lost).expect("no air");
        assert!(!out.why.is_empty());
        assert_eq!(out.wake, None, "nothing here revives you");
    }
}
