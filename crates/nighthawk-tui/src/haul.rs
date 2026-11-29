//! The move-items screen (`/`, decision D81), like CDDA's: on the left,
//! what's around you (the floor of your own tile and the eight around
//! it, and the lockers there); on the right, what's in your pockets.
//! Enter moves the highlighted item to the other side, `,` the whole
//! stack of items just like it. What you move from your pockets goes to
//! the place highlighted on the left, so you can put things exactly
//! where you want them.
//!
//! The screen decides nothing about the rules: it sends `Command::Take`
//! and `Command::Store`, and the world says what happened.

use nighthawk_sim::{Command, Dir, Item, ItemAt, ItemPath, Nearby, Place, Pos, World};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear, Paragraph};

use crate::{text, ui};

/// Which side of the screen has the keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Side {
    /// What's around you, on the left.
    #[default]
    Around,
    /// What's in your pockets, on the right.
    OnYou,
}

/// What the move-items screen shows: which side is active, and the
/// highlighted line on each (see [`around_rows`] and [`on_you_rows`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HaulView {
    pub side: Side,
    pub around: usize,
    pub on_you: usize,
}

/// A line on the left you can highlight: a place (its number in
/// [`World::nearby`]) and, below its heading, a stack of items just like
/// each other lying or inside there. An empty `stack` is the heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AroundRow {
    pub place: usize,
    pub stack: Vec<ItemAt>,
}

/// The left side's lines you can highlight, in screen order.
pub fn around_rows(world: &World) -> Vec<AroundRow> {
    let mut rows = Vec::new();
    for (place, nearby) in world.nearby().iter().enumerate() {
        rows.push(AroundRow {
            place,
            stack: Vec::new(),
        });
        let stacks = stacks(&nearby.items).into_iter();
        rows.extend(stacks.map(|stack| AroundRow { place, stack }));
    }
    rows
}

/// The right side's lines you can highlight: each stack of items just
/// like each other in one of your pockets, in screen order.
pub fn on_you_rows(world: &World) -> Vec<Vec<ItemPath>> {
    pockets(world)
        .into_iter()
        .flat_map(|(_, stacks)| stacks)
        .collect()
}

/// Each of your pockets, as its worn item's number and the pocket's,
/// with the stacks in it.
type Pocket = ((usize, usize), Vec<Vec<ItemPath>>);

fn pockets(world: &World) -> Vec<Pocket> {
    let mut found = Vec::new();
    for (worn, wearing) in world.worn().iter().enumerate() {
        for (pocket, held) in wearing.pockets.iter().enumerate() {
            let items: Vec<_> = (0..held.len())
                .map(|index| ItemPath {
                    worn,
                    pocket,
                    index,
                })
                .zip(held)
                .collect();
            found.push(((worn, pocket), stacks(&items)));
        }
    }
    found
}

/// Groups `items` into stacks of items exactly like each other (the same
/// kind, material and charge), in the order each first appears.
fn stacks<T: Copy>(items: &[(T, &Item)]) -> Vec<Vec<T>> {
    let mut groups: Vec<(&Item, Vec<T>)> = Vec::new();
    for &(at, item) in items {
        match groups.iter_mut().find(|(first, _)| *first == item) {
            Some((_, stack)) => stack.push(at),
            None => groups.push((item, vec![at])),
        }
    }
    groups.into_iter().map(|(_, stack)| stack).collect()
}

/// The commands that move the highlighted line to the other side: every
/// item of its stack with `all`, or else one. They're the last of the
/// stack first, so taking one out never moves the place of the others.
/// What leaves your pockets goes to the place highlighted on the left.
pub fn moves(world: &World, view: HaulView, all: bool) -> Vec<Command> {
    let around = around_rows(world);
    match view.side {
        Side::Around => {
            let stack = around.get(view.around).map_or(&[][..], |r| &r.stack[..]);
            last_first(stack, all).map(Command::Take).collect()
        }
        Side::OnYou => {
            let into = target(world, &around, view.around);
            let rows = on_you_rows(world);
            let stack = rows.get(view.on_you).map_or(&[][..], |s| &s[..]);
            let store = |item| Command::Store { item, into };
            last_first(stack, all).map(store).collect()
        }
    }
}

/// The last item of `stack`, or all of it from the last, with `all`.
fn last_first<T: Copy>(stack: &[T], all: bool) -> impl Iterator<Item = T> + '_ {
    let take = if all { stack.len() } else { 1 };
    stack.iter().rev().take(take).copied()
}

/// Where things from your pockets go: the place of line `row` on the
/// left, or your own floor.
fn target(world: &World, around: &[AroundRow], row: usize) -> Place {
    let nearby = world.nearby();
    let place = around.get(row).and_then(|r| nearby.get(r.place));
    place.map_or(Place::Floor(world.player()), |n| n.into)
}

/// Keeps both highlights on their lists after items moved.
pub fn clamped(world: &World, view: HaulView) -> HaulView {
    let last = |n: usize| n.saturating_sub(1);
    HaulView {
        around: view.around.min(last(around_rows(world).len())),
        on_you: view.on_you.min(last(on_you_rows(world).len())),
        ..view
    }
}

/// The eight ways, with their names.
const WAYS: [(Dir, &str); 8] = [
    (Dir::North, "north"),
    (Dir::NorthEast, "north-east"),
    (Dir::East, "east"),
    (Dir::SouthEast, "south-east"),
    (Dir::South, "south"),
    (Dir::SouthWest, "south-west"),
    (Dir::West, "west"),
    (Dir::NorthWest, "north-west"),
];

/// Which way `p` is from you, in a word: "here", "north", "south-west",
/// or "nearby" for anywhere further.
pub fn way_to(world: &World, p: Pos) -> &'static str {
    let me = world.player();
    if p == me {
        return "here";
    }
    let way = WAYS.iter().find(|(dir, _)| me.step(*dir) == p);
    way.map_or("nearby", |&(_, name)| name)
}

/// A place's heading: "Here", "North", or a container and its way,
/// "Locker, west".
fn place_name(world: &World, place: Place) -> String {
    match place {
        Place::Furniture(p) => {
            let kind = world.furniture_kind_at(p);
            let name = kind.map_or("container", |k| k.name.as_str());
            match way_to(world, p) {
                "here" => format!("{} here", ui::capitalised(name)),
                way => format!("{}, {way}", ui::capitalised(name)),
            }
        }
        Place::Floor(p) => ui::capitalised(way_to(world, p)),
        // `World::nearby` lists only floors and containers.
        Place::Pocket { .. } => String::new(),
    }
}

/// Draws the screen in the map's place: the two sides, and a line of
/// keys under them that says where things from your pockets go.
pub fn render(world: &World, view: HaulView, area: Rect, frame: &mut Frame) {
    let [panes, keys] = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).areas(area);
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(panes);
    let active = view.side;
    let (lines, at) = around_lines(world, view.around, active == Side::Around);
    frame.render_widget(pane(" Around you ", lines, at, left), left);
    let (lines, at) = on_you_lines(world, view.on_you, active == Side::OnYou);
    frame.render_widget(pane(" On you ", lines, at, right), right);
    let dim = Style::new().fg(Color::DarkGray);
    // Clear the row first: the line doesn't cover all of it.
    frame.render_widget(Clear, keys);
    frame.render_widget(Line::styled(keys_line(world, view), dim), keys);
}

/// One side: its lines in a box, scrolled so line `at` shows.
fn pane(
    title: &'static str,
    lines: Vec<Line<'static>>,
    at: usize,
    area: Rect,
) -> Paragraph<'static> {
    let rows = usize::from(area.height.saturating_sub(2));
    let offset = (at + 2).saturating_sub(rows);
    let offset = u16::try_from(offset).unwrap_or(u16::MAX);
    Paragraph::new(lines)
        .scroll((offset, 0))
        .block(Block::bordered().title(title))
}

/// How a highlighted line looks: reversed on the side with the keys, and
/// underlined on the other, so you can see where things will go.
fn highlight(on: bool, active: bool) -> Style {
    match (on, active) {
        (false, _) => Style::new(),
        (true, true) => Style::new().add_modifier(Modifier::REVERSED),
        (true, false) => Style::new().add_modifier(Modifier::UNDERLINED),
    }
}

/// A stack's line: "  scrap (steel)", or "  3× scrap (steel)".
fn stack_line(world: &World, item: &Item, count: usize) -> String {
    let name = text::item_name(world, item.id());
    match count {
        1 => format!("  {name}"),
        n => format!("  {n}× {name}"),
    }
}

/// The left side's lines, and which one is highlighted.
fn around_lines(world: &World, selected: usize, active: bool) -> (Vec<Line<'static>>, usize) {
    let dim = Style::new().fg(Color::DarkGray);
    let nearby = world.nearby();
    let mut lines = Vec::new();
    let mut at = 0;
    let mut row = 0;
    for place in &nearby {
        let heading = Style::new().add_modifier(Modifier::BOLD);
        let style = highlight(row == selected, active).patch(heading);
        at = if row == selected { lines.len() } else { at };
        lines.push(Line::styled(place_name(world, place.into), style));
        row += 1;
        if place.items.is_empty() && matches!(place.into, Place::Furniture(_)) {
            lines.push(Line::styled("  empty", dim));
        }
        for stack in stacks(&place.items) {
            at = if row == selected { lines.len() } else { at };
            let item = first_item(place, stack[0]);
            let text = stack_line(world, item, stack.len());
            lines.push(Line::styled(text, highlight(row == selected, active)));
            row += 1;
        }
    }
    (lines, at)
}

/// The item at `at` among those of `place`.
fn first_item<'a>(place: &Nearby<'a>, at: ItemAt) -> &'a Item {
    let found = place.items.iter().find(|(here, _)| *here == at);
    found.map(|&(_, item)| item).expect("a stack of this place")
}

/// The right side's lines, and which one is highlighted: each pocket's
/// name, and the stacks in it.
fn on_you_lines(world: &World, selected: usize, active: bool) -> (Vec<Line<'static>>, usize) {
    let dim = Style::new().fg(Color::DarkGray);
    let mut lines = Vec::new();
    let mut at = 0;
    let mut row = 0;
    for ((worn, pocket), stacks) in pockets(world) {
        let name = ui::capitalised(&text::pocket_name(world, worn, pocket));
        lines.push(Line::styled(name, dim));
        for stack in stacks {
            at = if row == selected { lines.len() } else { at };
            let held = &world.worn()[worn].pockets[pocket][stack[0].index];
            let text = stack_line(world, held, stack.len());
            lines.push(Line::styled(text, highlight(row == selected, active)));
            row += 1;
        }
    }
    if lines.is_empty() {
        lines.push(Line::styled("You have no pockets.", dim));
    }
    (lines, at)
}

/// The keys, and where Enter sends the highlighted item.
fn keys_line(world: &World, view: HaulView) -> String {
    let to = match view.side {
        Side::Around => "your pockets".to_string(),
        Side::OnYou => {
            let around = around_rows(world);
            destination(world, target(world, &around, view.around))
        }
    };
    format!("Enter one  , all  → {to}  Tab side  Esc")
}

/// Where things put in `place` go, in words: "the floor here", "the
/// floor north", "the locker, west".
fn destination(world: &World, place: Place) -> String {
    match place {
        Place::Floor(p) => format!("the floor {}", way_to(world, p)),
        _ => format!("the {}", place_name(world, place).to_lowercase()),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use nighthawk_sim::parse_map;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    /// A lit room, the player in a jumpsuit at (2, 1) standing on two
    /// steel scraps and a copper one, a locker `L` to the west and a wall
    /// to the north.
    ///
    /// ```text
    /// ##E##
    /// #L@.#
    /// #...#
    /// #####
    /// ```
    pub(crate) fn pile_world() -> World {
        let rows = ["##E##", "#L@.#", "#...#", "#####"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "jumpsuit" }} ],
                 "legend": {{ "#": "bulkhead", ".": "deck_plating", "E": "emergency_light",
                    "L": {{ "structure": "deck_plating", "furniture": "locker" }},
                    "@": {{ "structure": "deck_plating", "items": [
                        {{ "item": "scrap", "material": "steel", "count": 2 }},
                        {{ "item": "scrap", "material": "copper" }} ] }} }},
                 "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        World::new(parse_map(&json, &content).unwrap(), 1)
    }

    /// Draws the screen at `view` into an 56×16 test terminal, as rows of
    /// text.
    fn drawn(world: &World, view: HaulView) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(56, 16)).unwrap();
        terminal
            .draw(|frame| render(world, view, frame.area(), frame))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..16)
            .map(|y| (0..56).map(|x| buffer[(x, y)].symbol()).collect())
            .collect()
    }

    #[test]
    fn the_left_lists_each_place_and_stacks_the_items_alike() {
        let world = pile_world();
        let rows = around_rows(&world);
        // Here, its two stacks, then east, south-east, south, south-west
        // and the locker to the west (the wall north isn't a place).
        assert_eq!(rows.len(), 8);
        assert_eq!(rows[1].stack, [ItemAt::Floor(0), ItemAt::Floor(1)]);
        assert_eq!(rows[2].stack, [ItemAt::Floor(2)]);
        let screen = drawn(&world, HaulView::default()).join("\n");
        for text in [
            "Here",
            "  2× scrap (Steel)",
            "  scrap (Copper)",
            "Locker, west",
            "  empty",
        ] {
            assert!(screen.contains(text), "{text} in\n{screen}");
        }
        assert!(screen.contains("You have no pockets.") || screen.contains("pocket"));
        assert!(screen.contains("→ your pockets"));
    }

    #[test]
    fn enter_takes_one_and_comma_the_stack_last_first() {
        let world = pile_world();
        let view = HaulView {
            around: 1,
            ..HaulView::default()
        };
        assert_eq!(
            moves(&world, view, false),
            [Command::Take(ItemAt::Floor(1))]
        );
        assert_eq!(
            moves(&world, view, true),
            [
                Command::Take(ItemAt::Floor(1)),
                Command::Take(ItemAt::Floor(0))
            ]
        );
        let heading = HaulView::default();
        assert!(
            moves(&world, heading, true).is_empty(),
            "a heading moves nothing"
        );
    }

    #[test]
    fn what_you_carry_goes_to_the_place_highlighted_on_the_left() {
        let mut world = pile_world();
        world.apply(Command::Take(ItemAt::Floor(2)));
        assert_eq!(on_you_rows(&world).len(), 1);
        let path = on_you_rows(&world)[0][0];
        let to = |around| {
            let view = HaulView {
                side: Side::OnYou,
                around,
                on_you: 0,
            };
            moves(&world, view, false)
        };
        let east = Place::Floor(Pos::new(3, 1, 0));
        // Taking the copper scrap left one stack here, so east is line 2.
        assert_eq!(
            to(2),
            [Command::Store {
                item: path,
                into: east
            }]
        );
        let locker = Place::Furniture(Pos::new(1, 1, 0));
        assert_eq!(
            to(6),
            [Command::Store {
                item: path,
                into: locker
            }]
        );
        // With nothing highlighted there, at your feet.
        let here = Place::Floor(world.player());
        assert_eq!(
            to(99),
            [Command::Store {
                item: path,
                into: here
            }]
        );
        let view = HaulView {
            side: Side::OnYou,
            around: 6,
            on_you: 0,
        };
        let screen = drawn(&world, view).join("\n");
        assert!(screen.contains("  scrap (Copper)"), "{screen}");
        assert!(screen.contains("→ the locker, west"), "{screen}");
    }

    #[test]
    fn highlights_stay_on_their_lists_as_they_shrink() {
        let world = pile_world();
        let view = HaulView {
            side: Side::Around,
            around: 50,
            on_you: 9,
        };
        let kept = clamped(&world, view);
        assert_eq!((kept.around, kept.on_you), (7, 0));
    }

    #[test]
    fn places_are_named_by_which_way_they_lie() {
        let world = pile_world();
        let me = world.player();
        assert_eq!(way_to(&world, me), "here");
        assert_eq!(way_to(&world, me.step(Dir::SouthWest)), "south-west");
        assert_eq!(way_to(&world, Pos::new(9, 9, 0)), "nearby");
        assert_eq!(destination(&world, Place::Floor(me)), "the floor here");
        let pocket = Place::Pocket { worn: 0, pocket: 0 };
        assert_eq!(place_name(&world, pocket), "");
    }

    #[test]
    fn a_container_on_your_own_tile_is_here() {
        // The test pile world has none, so name the locker from inside it.
        let mut world = pile_world();
        world.apply(Command::Move(Dir::East));
        let locker = Place::Furniture(Pos::new(1, 1, 0));
        assert_eq!(place_name(&world, locker), "Locker, nearby");
        let here = Place::Furniture(world.player());
        assert_eq!(place_name(&world, here), "Container here");
    }
}
