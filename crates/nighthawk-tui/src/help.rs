//! The help screen (`?`, decision D72). It takes the map's place, like
//! the crafting screen, spends no time, and has two tabs:
//!
//! - **Keys**: the keys you can press where you were when you opened it
//!   (playing, looking, interacting, or on the inventory, crafting or wear
//!   screen). It's built from the same tables `keys.rs` reads keys from,
//!   so it can't fall out of date.
//! - **Ingredients**: what the crafts you know use, and the ways you've
//!   found to get each: what you've seen that can be smashed or taken
//!   apart for it, and the crafts you know that make it.
//!
//! The owner asked for it to grow as the game does, so more tabs can come.

use std::collections::HashSet;

use nighthawk_sim::{Use, World};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph, Wrap},
};

use crate::describe::{item_name, made_name, use_text};
use crate::keys;
use crate::skin::ActionKeys;

/// The help screen's tabs, in the order Tab steps through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpTab {
    Keys,
    Ingredients,
}

impl HelpTab {
    pub const ALL: [HelpTab; 2] = [HelpTab::Keys, HelpTab::Ingredients];

    fn title(self) -> &'static str {
        match self {
            HelpTab::Keys => "Keys",
            HelpTab::Ingredients => "Ingredients",
        }
    }

    /// The tab after this one, round to the first again.
    pub fn next(self) -> Self {
        match self {
            HelpTab::Keys => HelpTab::Ingredients,
            HelpTab::Ingredients => HelpTab::Keys,
        }
    }
}

/// Where you were when you pressed `?`: which keys the Keys tab lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpContext {
    Playing,
    Looking,
    Interacting,
    Inventory,
    Crafting,
    Building,
    Wearing,
    Hauling,
    Character,
    /// In the level editor, where there's a map but no game.
    Editing,
}

/// What the help screen shows, while it's open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpView {
    pub tab: HelpTab,
    pub context: HelpContext,
    /// How many lines the tab is scrolled down by.
    pub scroll: u16,
}

impl HelpView {
    /// The help as `?` opens it: on the Keys tab, at the top.
    pub fn new(context: HelpContext) -> Self {
        HelpView {
            tab: HelpTab::Keys,
            context,
            scroll: 0,
        }
    }
}

/// One line of the Keys tab: the keys, then what they do.
type KeyLine = (String, String);

/// The keys to list for `context`. A game's actions come from its
/// `world`, and their keys from `keys`; the level editor has no world
/// (`None`).
pub fn key_lines(world: Option<&World>, keys: &ActionKeys, context: HelpContext) -> Vec<KeyLine> {
    let line = |keys: &str, what: &str| (keys.to_string(), what.to_string());
    let choose = line("j k", "choose (or the arrows)");
    let mut lines = match context {
        HelpContext::Playing => world.map_or_else(Vec::new, |w| playing_keys(w, keys)),
        HelpContext::Looking => vec![line("hjkl yubn", "move the cursor")],
        HelpContext::Interacting => world.map_or_else(Vec::new, |w| interact_keys(w, keys)),
        HelpContext::Editing => editor_keys(),
        HelpContext::Inventory => inventory_keys(),
        HelpContext::Crafting | HelpContext::Building | HelpContext::Wearing => list_keys(context),
        HelpContext::Hauling => vec![
            choose,
            line("Tab h l", "the other side"),
            line("Enter", "move the item to the other side"),
            line(",", "move the whole stack"),
            line("Esc / q", "close"),
        ],
        HelpContext::Character => vec![line("Esc @ q", "close")],
    };
    if matches!(context, HelpContext::Looking | HelpContext::Interacting) {
        let stop: Vec<String> = keys::CURSOR_STOP_KEYS.map(String::from).into();
        lines.push(line(
            &format!("Esc {}", stop.join(" ")),
            "put the cursor away",
        ));
    }
    lines.push(line("?", "this help"));
    lines
}

/// On the crafting, build or wear screen: a list to choose from, Enter
/// to do the highlighted line, and the screen's own key to close it.
fn list_keys(context: HelpContext) -> Vec<KeyLine> {
    let (enter, close) = match context {
        HelpContext::Crafting => ("make the highlighted craft", "Esc C q"),
        HelpContext::Building => ("build it, then a direction", "Esc B q"),
        _ => ("put it on or take it off", "Esc W q"),
    };
    let line = |keys: &str, what: &str| (keys.to_string(), what.to_string());
    vec![
        line("j k", "choose (or the arrows)"),
        line("Enter", enter),
        line(close, "close"),
    ]
}

/// While playing: moving, then the keys in [`keys::GAME_KEYS`], then the
/// actions (from `data/actions/`) whose key (from `keys`) works without
/// the cursor.
fn playing_keys(world: &World, keys: &ActionKeys) -> Vec<KeyLine> {
    let line = |keys: &str, what: &str| (keys.to_string(), what.to_string());
    let mut lines = vec![
        line("hjkl yubn", "move, y u b n diagonally (or arrows)"),
        line(". or 5", "wait"),
        line("> <", "climb up or down a ladder"),
    ];
    let shortcuts = world.content().actions().iter().filter(|a| a.shortcut);
    lines.extend(shortcuts.map(|a| {
        let what = format!("{}, then a direction", a.name);
        (keys.shown(a).to_string(), what)
    }));
    let game = keys::GAME_KEYS.iter();
    lines.extend(game.map(|&(key, _, what)| (key.to_string(), what.to_string())));
    lines.push(line("Ctrl-C", "save and quit"));
    lines
}

/// With the interact cursor up: moving it, then each action's key (from
/// `keys`).
fn interact_keys(world: &World, keys: &ActionKeys) -> Vec<KeyLine> {
    let mut lines = vec![("hjkl yubn".to_string(), "move the cursor".to_string())];
    let actions = world.content().actions().iter();
    lines.extend(actions.map(|a| (keys.shown(a).to_string(), a.name.clone())));
    lines.push(("Enter".into(), "the first that can be done".into()));
    lines
}

/// In the level editor: moving, then [`keys::EDITOR_KEYS`].
fn editor_keys() -> Vec<KeyLine> {
    let line = |keys: &str, what: &str| (keys.to_string(), what.to_string());
    let mut lines = vec![
        line("hjkl", "move the cursor (or the arrows)"),
        line("HJKL", "move it eight tiles"),
    ];
    let letters = keys::EDITOR_KEYS.iter();
    lines.extend(letters.map(|&(key, _, what)| {
        let key = if key == ' ' {
            "Space".into()
        } else {
            key.to_string()
        };
        (key, what.to_string())
    }));
    lines.push(line("Ctrl-C", "quit, once it's saved"));
    lines
}

/// On the inventory screen: choosing, then [`keys::INVENTORY_KEYS`].
fn inventory_keys() -> Vec<KeyLine> {
    let mut lines = vec![("j k".to_string(), "choose (or the arrows)".to_string())];
    let letters = keys::INVENTORY_KEYS.iter();
    lines.extend(letters.map(|&(key, _, what)| (key.to_string(), what.to_string())));
    lines.push(("Esc".into(), "close, or go back to the list".into()));
    lines
}

/// What the Keys tab is about.
fn context_title(context: HelpContext) -> &'static str {
    match context {
        HelpContext::Playing => "While playing:",
        HelpContext::Looking => "While looking (V):",
        HelpContext::Interacting => "While interacting (e):",
        HelpContext::Inventory => "On the inventory (i):",
        HelpContext::Crafting => "On the crafting screen (C):",
        HelpContext::Building => "On the build screen (B):",
        HelpContext::Wearing => "On the wear screen (W):",
        HelpContext::Hauling => "Moving items (/):",
        HelpContext::Character => "On the character screen (@):",
        HelpContext::Editing => "In the level editor:",
    }
}

fn keys_tab(world: Option<&World>, keys: &ActionKeys, context: HelpContext) -> Vec<Line<'static>> {
    let mut lines = vec![Line::raw(context_title(context)), Line::raw("")];
    let key_style = Style::new().fg(Color::Yellow);
    lines.extend(
        key_lines(world, keys, context)
            .into_iter()
            .map(|(keys, what)| {
                Line::from(vec![
                    Span::styled(format!("  {keys:<10} "), key_style),
                    Span::raw(what),
                ])
            }),
    );
    lines
}

/// Every different thing the crafts you know use, in the order they
/// first appear: each item, with the material tag it asks for, if any.
fn ingredients(world: &World) -> Vec<Use> {
    let mut found: Vec<Use> = Vec::new();
    for number in world.known_crafts() {
        for used in &world.content().crafts()[usize::from(number)].uses {
            let same = |u: &Use| u.item == used.item && u.tag == used.tag;
            if !found.iter().any(same) {
                found.push(used.clone());
            }
        }
    }
    found
}

/// The kinds of structure and furniture you remember seeing anywhere.
struct Seen {
    structures: HashSet<u16>,
    furniture: HashSet<u16>,
}

fn seen(world: &World) -> Seen {
    let mut seen = Seen {
        structures: HashSet::new(),
        furniture: HashSet::new(),
    };
    for remembered in world.map().positions().filter_map(|p| world.remembered(p)) {
        seen.structures.insert(remembered.structure);
        seen.furniture.extend(remembered.furniture);
    }
    seen
}

/// "metal scrap" or "rag": an ingredient with no count.
fn ingredient_name(world: &World, used: &Use) -> String {
    let tag = used.tag.as_ref().map_or(String::new(), |t| format!("{t} "));
    format!("{tag}{}", item_name(world, &used.item))
}

/// Whether a recipe that gives `item` of `material` (if it says) gives
/// what `used` asks for.
fn gives_it(world: &World, used: &Use, item: &str, material: Option<&str>) -> bool {
    let Some(tag) = &used.tag else {
        return item == used.item;
    };
    let tagged = |m: &str| {
        let found = world.content().materials().iter().find(|x| x.id == m);
        found.is_some_and(|x| x.tags.contains(tag))
    };
    item == used.item && material.is_some_and(tagged)
}

/// The name of what a recipe works on, if you've seen one: its furniture,
/// or else the structure it starts from.
fn seen_target(world: &World, seen: &Seen, recipe: &nighthawk_sim::Recipe) -> Option<String> {
    let content = world.content();
    if let Some(id) = &recipe.furniture {
        let kind = content.furniture().iter().position(|f| &f.id == id)?;
        let kind16 = u16::try_from(kind).ok()?;
        return seen
            .furniture
            .contains(&kind16)
            .then(|| content.furniture()[kind].name.clone());
    }
    let id = recipe.from.as_deref()?;
    let kind = world.structures().iter().position(|s| s.id == id)?;
    let kind16 = u16::try_from(kind).ok()?;
    seen.structures
        .contains(&kind16)
        .then(|| world.structures()[kind].name.clone())
}

/// The ways you know of to get `used`: for each action, what you've seen
/// that it gives it from ("Smash: locker, bunk"); then the crafts you
/// know that make it.
fn sources(world: &World, seen: &Seen, used: &Use) -> Vec<String> {
    let mut by_action: Vec<(String, Vec<String>)> = Vec::new();
    for recipe in world.content().recipes() {
        let gives = |g: &nighthawk_sim::Give| gives_it(world, used, &g.item, g.material.as_deref());
        if !recipe.gives.iter().any(gives) {
            continue;
        }
        let Some(target) = seen_target(world, seen, recipe) else {
            continue;
        };
        let action = world
            .content()
            .actions()
            .iter()
            .find(|a| a.id == recipe.action);
        let action = action.map_or(recipe.action.clone(), |a| a.name.clone());
        match by_action.iter_mut().find(|(name, _)| *name == action) {
            Some((_, targets)) if !targets.contains(&target) => targets.push(target),
            Some(_) => {}
            None => by_action.push((action, vec![target])),
        }
    }
    let mut lines: Vec<String> = by_action
        .into_iter()
        .map(|(action, targets)| format!("{action}: {}", targets.join(", ")))
        .collect();
    lines.extend(made_by(world, used));
    lines
}

/// "Craft: 2 × rag from 1 fabric scrap", for each craft you know that
/// makes `used`.
fn made_by(world: &World, used: &Use) -> Vec<String> {
    let crafts = world.known_crafts().into_iter();
    let crafts = crafts.map(|n| &world.content().crafts()[usize::from(n)]);
    crafts
        .filter(|c| c.makes == used.item && used.tag.is_none())
        .map(|c| {
            let uses: Vec<String> = c.uses.iter().map(|u| use_text(world, u)).collect();
            format!(
                "Craft: {} from {}",
                made_name(world, &c.makes, c.count),
                uses.join(", ")
            )
        })
        .collect()
}

fn ingredients_tab(world: &World) -> Vec<Line<'static>> {
    let dim = Style::new().fg(Color::DarkGray);
    let found = ingredients(world);
    if found.is_empty() {
        return vec![
            Line::raw("You don't know any crafts yet."),
            Line::styled("Pick things up, and ideas will come.", dim),
        ];
    }
    let seen = seen(world);
    let mut lines = vec![
        Line::raw("What the crafts you know use, and where you've found it:"),
        Line::raw(""),
    ];
    for used in &found {
        let name = ingredient_name(world, used);
        lines.push(Line::styled(name, Style::new().fg(Color::Yellow)));
        let ways = sources(world, &seen, used);
        if ways.is_empty() {
            lines.push(Line::styled("  nowhere you've seen yet", dim));
        }
        lines.extend(ways.into_iter().map(|way| Line::raw(format!("  {way}"))));
    }
    lines
}

/// The lines of the tab `help` shows, the actions' keys from `keys`.
/// Without a world (in the level editor) there are no crafts to list
/// ingredients for.
pub fn tab_lines(world: Option<&World>, keys: &ActionKeys, help: HelpView) -> Vec<Line<'static>> {
    match (help.tab, world) {
        (HelpTab::Keys, _) => keys_tab(world, keys, help.context),
        (HelpTab::Ingredients, Some(world)) => ingredients_tab(world),
        (HelpTab::Ingredients, None) => vec![Line::raw(
            "What the crafts you know use is listed here in a game.",
        )],
    }
}

/// The furthest the tab `help` shows can scroll: its last line at the top.
pub fn last_scroll(world: Option<&World>, keys: &ActionKeys, help: HelpView) -> u16 {
    let lines = tab_lines(world, keys, help).len();
    u16::try_from(lines.saturating_sub(1)).unwrap_or(u16::MAX)
}

/// The tab names, the open one highlighted: " Keys   Ingredients ".
fn tab_bar(open: HelpTab) -> Line<'static> {
    let spans = HelpTab::ALL.iter().map(|&tab| {
        let style = match tab == open {
            true => Style::new().add_modifier(Modifier::REVERSED),
            false => Style::new().fg(Color::DarkGray),
        };
        Span::styled(format!(" {} ", tab.title()), style)
    });
    let mut line = Vec::new();
    for span in spans {
        line.push(span);
        line.push(Span::raw(" "));
    }
    Line::from(line)
}

/// Draws the help screen into `area` (the map's place): the tabs, the
/// open tab's lines, scrolled, and its keys at the bottom.
pub fn render_help(
    world: Option<&World>,
    keys: &ActionKeys,
    help: HelpView,
    area: Rect,
    frame: &mut Frame,
) {
    let block = Block::bordered().title(" Help ");
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [tabs, body, _, footer] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(Paragraph::new(tab_bar(help.tab)), tabs);
    let lines = Paragraph::new(tab_lines(world, keys, help))
        .wrap(Wrap { trim: false })
        .scroll((help.scroll, 0));
    frame.render_widget(lines, body);
    let dim = Style::new().fg(Color::DarkGray);
    let keys = "Tab other tab   j/k scroll   Esc close";
    frame.render_widget(Paragraph::new(Line::styled(keys, dim)), footer);
}

#[cfg(test)]
mod tests {
    use super::*;
    use nighthawk_sim::{Command, Dir, Pos, parse_map};

    fn real_world() -> World {
        World::new(crate::content::load_start_map(Some("aft_ring")).unwrap(), 1)
    }

    /// The shipped action keys.
    fn shipped() -> &'static ActionKeys {
        &crate::skin::Skin::shipped().keys
    }

    fn texts(lines: &[Line]) -> Vec<String> {
        lines.iter().map(ToString::to_string).collect()
    }

    fn line(keys: &str, what: &str) -> KeyLine {
        (keys.into(), what.into())
    }

    #[test]
    fn the_keys_tab_lists_every_key_in_the_tables_the_keys_are_read_from() {
        let world = real_world();
        let playing = key_lines(Some(&world), shipped(), HelpContext::Playing);
        for &(key, _, what) in keys::GAME_KEYS {
            assert!(playing.contains(&line(&key.to_string(), what)), "{key}");
        }
        assert!(playing.contains(&line("c", "Close, then a direction")));
        assert_eq!(playing.last(), Some(&line("?", "this help")));
        let inventory = key_lines(Some(&world), shipped(), HelpContext::Inventory);
        for &(key, _, what) in keys::INVENTORY_KEYS {
            assert!(inventory.contains(&line(&key.to_string(), what)), "{key}");
        }
    }

    #[test]
    fn each_place_lists_its_own_keys() {
        let world = real_world();
        let interacting = key_lines(Some(&world), shipped(), HelpContext::Interacting);
        for action in world.content().actions() {
            let key = shipped().key(&action.id).unwrap().to_string();
            assert!(interacting.contains(&line(&key, &action.name)));
        }
        let stop = line("Esc V e q", "put the cursor away");
        assert!(interacting.contains(&stop));
        assert!(key_lines(Some(&world), shipped(), HelpContext::Looking).contains(&stop));
        let crafting = key_lines(Some(&world), shipped(), HelpContext::Crafting);
        assert!(crafting.contains(&line("Enter", "make the highlighted craft")));
        let you = texts(&keys_tab(Some(&world), shipped(), HelpContext::Character));
        assert_eq!(you[0], "On the character screen (@):");
        let hauling = key_lines(Some(&world), shipped(), HelpContext::Hauling);
        assert!(hauling.contains(&line(",", "move the whole stack")));
        let tab = texts(&keys_tab(Some(&world), shipped(), HelpContext::Hauling));
        assert_eq!(tab[0], "Moving items (/):");
        let wearing = key_lines(Some(&world), shipped(), HelpContext::Wearing);
        assert!(wearing.contains(&line("Esc W q", "close")));
        let tab = texts(&keys_tab(Some(&world), shipped(), HelpContext::Wearing));
        assert_eq!(tab[0], "On the wear screen (W):");
        assert_eq!(tab[2], "  j k        choose (or the arrows)");
    }

    #[test]
    fn with_no_crafts_known_the_ingredients_tab_says_so() {
        let lines = texts(&ingredients_tab(&real_world()));
        assert_eq!(lines[0], "You don't know any crafts yet.");
    }

    #[test]
    fn the_ingredients_tab_lists_where_you_have_seen_each_ingredient() {
        // The four steel scraps by where you wake.
        let mut world = real_world();
        world.apply(Command::Move(Dir::SouthWest));
        let pick_up = world.content().action_index("pick_up").unwrap();
        world.apply(Command::Interact {
            at: Pos::new(9, 9, 0),
            action: pick_up,
        });
        let lines = texts(&ingredients_tab(&world));
        let rigid = lines.iter().position(|l| l == "rigid scrap").unwrap();
        assert_eq!(lines[rigid + 1], "  Smash: stasis chamber, locker");
        assert!(lines[rigid + 2].starts_with("  Dismantle: stasis chamber, locker"));
        assert!(
            !lines.iter().any(|l| l.contains("bunk")),
            "the crew deck's bunks aren't seen yet"
        );
    }

    /// A small lit room on the real content, with nothing in it to take
    /// apart but its emergency light: you've picked up a rag and some
    /// steel scrap.
    fn rag_room() -> World {
        let rows = ["###E###", "#..@..#", "#######"];
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                 "player_wears": [ {{ "item": "jumpsuit" }} ],
                 "legend": {{ "#": "bulkhead", ".": "deck_plating", "E": "emergency_light",
                     "@": {{ "structure": "deck_plating",
                             "items": [ {{ "item": "rag" }}, {{ "item": "scrap" }} ] }} }},
                 "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let mut world = World::new(parse_map(&json, &content).unwrap(), 1);
        let pick_up = world.content().action_index("pick_up").unwrap();
        world.apply(Command::Interact {
            at: world.player(),
            action: pick_up,
        });
        world
    }

    #[test]
    fn a_craft_you_know_is_a_way_to_get_it_and_unseen_sources_are_left_out() {
        let lines = texts(&ingredients_tab(&rag_room()));
        let rag = lines.iter().position(|l| l == "rag").unwrap();
        assert_eq!(lines[rag + 1], "  Craft: 2 × rag from 1 fabric scrap");
        let fabric = lines.iter().position(|l| l == "fabric scrap").unwrap();
        assert_eq!(lines[fabric + 1], "  nowhere you've seen yet");
        let ductile = lines.iter().position(|l| l == "ductile scrap").unwrap();
        assert_eq!(lines[ductile + 1], "  Dismantle: emergency light");
    }

    #[test]
    fn the_last_scroll_puts_the_last_line_at_the_top() {
        let world = real_world();
        let help = HelpView::new(HelpContext::Playing);
        let last = usize::from(last_scroll(Some(&world), shipped(), help));
        assert_eq!(last, tab_lines(Some(&world), shipped(), help).len() - 1);
        let other = HelpView {
            tab: HelpTab::Ingredients,
            ..help
        };
        assert_eq!(
            last_scroll(Some(&world), shipped(), other),
            1,
            "two lines: nothing known"
        );
    }

    #[test]
    fn the_help_screen_shows_its_tabs_the_open_one_and_its_keys() {
        use ratatui::{Terminal, backend::TestBackend};
        let world = real_world();
        let help = HelpView::new(HelpContext::Playing);
        let mut terminal = Terminal::new(TestBackend::new(60, 20)).unwrap();
        terminal
            .draw(|f| render_help(Some(&world), shipped(), help, f.area(), f))
            .unwrap();
        let buf = terminal.backend().buffer();
        let row = |y| (0..60).map(|x| buf[(x, y)].symbol()).collect::<String>();
        assert!(row(0).contains(" Help "));
        assert!(row(1).contains(" Keys   Ingredients "));
        assert!(
            buf[(2, 1)].modifier.contains(Modifier::REVERSED),
            "Keys is open"
        );
        assert!(row(3).contains("While playing:"));
        assert!(row(18).contains("Tab other tab   j/k scroll   Esc close"));
        assert_eq!(HelpTab::Ingredients.next(), HelpTab::Keys);
    }
}
