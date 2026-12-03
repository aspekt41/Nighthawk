//! Screen layout and drawing.
//!
//! Two screens. The title menu is a small centred box. While playing:
//!
//! ```text
//! ┌ Stasis bay ─────────────────────────┐┌ Status ─────────┐
//! │                                     ││ Deck 0          │
//! │        the map, centred on @        ││ Turn 12         │
//! │                                     ││ ...             │
//! └─────────────────────────────────────┘└─────────────────┘
//! ┌ Log ──────────────────────────────────────────────────┐
//! │ You bump into the bulkhead.                           │
//! └───────────────────────────────────────────────────────┘
//! ```

use nighthawk_sim::{
    ActionOption, BREATH_FULL, Builds, CableState, CableType, CraftMaterial, Dir, Dress,
    FurnitureType, HOUR_AWAKE, Item, ItemAt, ItemPath, ItemRef, ItemType, Levels, MOST_UNEASE,
    Material, Mix, Piece, PocketType, Pos, PowerGrid, Survey, Tile, Use, WARMTH_FULL, Wear, World,
    celsius_to_mk, cycles_first, mk_to_tenths_celsius, options_at,
};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear, Paragraph, Widget, Wrap};

use crate::app::{App, Screen};
use crate::choose::Choosing;
use crate::haul::{self, HaulView};
use crate::help::{self, HelpView};
use crate::skin::{Colour, Skin, TileSet};
use crate::text::{self, a_or_an};
use crate::title::{MenuItem, TitleMenu};

const SIDEBAR_WIDTH: u16 = 24;
const LOG_HEIGHT: u16 = 6;
const TITLE_WIDTH: u16 = 60;
/// Tall enough for the menu plus a few lines of wrapped message, and still
/// inside the 80×24 minimum terminal.
const TITLE_HEIGHT: u16 = 20;

/// A way of shading the map to show one part of the simulation (design
/// pillar 4: if a system matters, it has an overlay).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    /// Floor shaded by air pressure (`a`).
    Air,
    /// Floor shaded by air temperature (`t`).
    Heat,
    /// The ship's hidden wiring, coloured by what it's doing (`P`, D76).
    Power,
}

impl Overlay {
    /// The note added to the map panel's title while this overlay is on.
    fn label(self) -> &'static str {
        match self {
            Overlay::Air => " [air overlay, red: venting]",
            Overlay::Heat => " [heat overlay]",
            Overlay::Power => " [power: green on, yellow battery, red off]",
        }
    }
}

/// What the cursor is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorMode {
    /// Look mode (`V`): describe the tile.
    Look,
    /// The interact menu (`e`): list what you can do to the tile.
    Interact,
}

/// The cursor for look mode and the interact menu: where it is, and which
/// of the two it's for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub at: Pos,
    pub mode: CursorMode,
}

/// How the player has asked to see the game: view settings that change
/// nothing in the world. `Default` gives the plain map, no cursor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct View {
    pub overlay: Option<Overlay>,
    pub cursor: Option<Cursor>,
    /// What the inventory screen shows, while it's open.
    pub inventory: Option<InventoryView>,
    /// The highlighted craft, while the crafting screen is open.
    pub crafting: Option<usize>,
    /// The highlighted construction, while the build screen is open.
    pub building: Option<usize>,
    /// The highlighted line, while the wear screen is open.
    pub wearing: Option<usize>,
    /// The move-items screen, while it's open (`/`, decision D81).
    pub hauling: Option<HaulView>,
    /// Whether the character screen is open (`@`, decision D83).
    pub character: bool,
    /// What the crafting screen is asking you to make something from, if
    /// anything (D84): it's shown in the crafting list's place.
    pub choosing: Option<Choosing>,
    /// The highlighted option of the box shown while blacked out.
    pub blackout: usize,
    /// The help screen, while it's open (`?`): it's shown over any of the
    /// others.
    pub help: Option<HelpView>,
}

/// Draws whichever screen the app is on.
pub fn render(app: &App, frame: &mut Frame) {
    let view = View {
        overlay: app.overlay,
        cursor: app.cursor,
        inventory: app.inventory.map(|selected| InventoryView {
            selected,
            mode: app.inventory_mode,
        }),
        crafting: app.crafting,
        building: app.building,
        wearing: app.wearing,
        hauling: app.hauling,
        character: app.character,
        choosing: app.choosing,
        blackout: app.blackout,
        help: app.help,
    };
    match &app.screen {
        Screen::Title(menu) => render_title(menu, frame),
        Screen::Playing(world) => render_game(world, &app.skin, &app.log, view, frame),
        Screen::Editing(editor) => crate::editor::render(editor, &app.skin, app.help, frame),
    }
}

/// The title menu, centred on the screen.
fn render_title(menu: &TitleMenu, frame: &mut Frame) {
    let area = centred(frame.area(), TITLE_WIDTH, TITLE_HEIGHT);
    let dim = Style::new().fg(Color::DarkGray);
    let mut lines = vec![
        Line::styled(
            "N I G H T H A W K",
            Style::new().add_modifier(Modifier::BOLD),
        ),
        Line::styled("A dead ship. One survivor. Take it back.", dim),
        Line::raw(""),
    ];
    lines.extend(MenuItem::ALL.into_iter().map(|item| menu_line(menu, item)));
    lines.push(Line::raw(""));
    lines.push(Line::styled(
        "j/k or arrows: move   Enter: choose   n/c/e/q: pick",
        dim,
    ));
    if menu.can_continue() && menu.selected() == MenuItem::NewGame {
        lines.push(Line::styled(
            "A new game replaces your save the next time you save.",
            dim,
        ));
    }
    if let Some(message) = menu.message() {
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            message.to_string(),
            Style::new().fg(Color::Yellow),
        ));
    }
    // Wrap long lines (a load error names a file path) instead of cutting them off.
    let menu_box = Paragraph::new(lines)
        .centered()
        .wrap(Wrap { trim: true })
        .block(Block::bordered());
    frame.render_widget(menu_box, area);
}

/// One menu line: highlighted with `>` when selected, greyed out when off.
fn menu_line(menu: &TitleMenu, item: MenuItem) -> Line<'static> {
    if !menu.is_enabled(item) {
        let label = format!("  {} (no save)  ", item.label());
        return Line::styled(label, Style::new().fg(Color::DarkGray));
    }
    if menu.selected() == item {
        let style = Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD);
        return Line::styled(format!("> {} <", item.label()), style);
    }
    Line::raw(format!("  {}  ", item.label()))
}

/// A `width` × `height` box in the middle of `area`, shrunk to fit if the
/// terminal is smaller than that.
fn centred(area: Rect, width: u16, height: u16) -> Rect {
    let [_, row, _] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(height),
        Constraint::Fill(1),
    ])
    .areas(area);
    let [_, cell, _] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(width),
        Constraint::Fill(1),
    ])
    .areas(row);
    cell
}

/// The game screen: map, status sidebar and message log.
///
/// With the cursor up, the map centres on it and the side panel is about
/// the tile under it: a description in look mode (with the material's
/// description in place of the log), or what you can do in the interact
/// menu (keeping the log, which says why an action can't be done). The
/// `skin` says how things look and which keys do the actions.
fn render_game(world: &World, skin: &Skin, log_lines: &[String], view: View, frame: &mut Frame) {
    let [top, log_area] =
        Layout::vertical([Constraint::Min(5), Constraint::Length(LOG_HEIGHT)]).areas(frame.area());
    let [map_area, side_area] =
        Layout::horizontal([Constraint::Min(10), Constraint::Length(SIDEBAR_WIDTH)]).areas(top);

    let overlay_note = view.overlay.map_or("", Overlay::label);
    let cursor_note = match view.cursor.map(|c| c.mode) {
        Some(CursorMode::Look) => " [looking]",
        Some(CursorMode::Interact) => " [interact]",
        None => "",
    };
    let title = format!(" {}{overlay_note}{cursor_note} ", world.area_name());
    let map_block = Block::bordered().title(title);
    let map_inner = map_block.inner(map_area);
    frame.render_widget(map_block, map_area);
    let map_view = MapView {
        world,
        tiles: &skin.tiles,
        overlay: view.overlay,
        cursor: view.cursor.map(|c| c.at),
    };
    if !screen_over_map(world, skin, view, map_area, frame) {
        frame.render_widget(map_view, map_inner);
    }

    let log_lines_shown = log_area.height.saturating_sub(2);
    match view.cursor {
        Some(Cursor {
            at,
            mode: CursorMode::Look,
        }) => {
            frame.render_widget(look_panel(world, &skin.tiles, at), side_area);
            frame.render_widget(description(world, at), log_area);
        }
        Some(Cursor {
            at,
            mode: CursorMode::Interact,
        }) => {
            frame.render_widget(interact_panel(world, skin, at), side_area);
            frame.render_widget(log(log_lines, log_lines_shown), log_area);
        }
        None => {
            frame.render_widget(sidebar(world, skin), side_area);
            frame.render_widget(log(log_lines, log_lines_shown), log_area);
        }
    }
    // Blacked out: a box over everything, to wake up or quit (D63).
    if !world.is_conscious() {
        let area = centred(map_area, BLACKOUT_WIDTH, BLACKOUT_HEIGHT);
        // `Clear` blanks what's under the box first, so the map doesn't
        // show through its empty cells.
        frame.render_widget(Clear, area);
        frame.render_widget(blackout_box(world, view.blackout), area);
    }
}

/// The blacked-out box's size: enough for its longest line.
const BLACKOUT_WIDTH: u16 = 52;
const BLACKOUT_HEIGHT: u16 = 10;

/// What the blacked-out box offers: waking up beside whatever revives you,
/// if anything still can, and quitting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlackoutOption {
    WakeUp,
    Quit,
}

/// The blacked-out box's options, in order. The app and the box both use
/// it, so they always agree.
pub fn blackout_options(world: &World) -> Vec<BlackoutOption> {
    let wake = world.wake_spot().map(|_| BlackoutOption::WakeUp);
    wake.into_iter().chain([BlackoutOption::Quit]).collect()
}

/// The box shown while you're blacked out, with option number `selected`
/// highlighted.
fn blackout_box(world: &World, selected: usize) -> Paragraph<'static> {
    let dim = Style::new().fg(Color::DarkGray);
    let why = world
        .blackout_cause()
        .map_or_else(String::new, |cause| text::blackout_text(cause, world.now()));
    let mut lines = vec![Line::raw(why), Line::raw("")];
    let options = blackout_options(world);
    for (i, &option) in options.iter().enumerate() {
        let label = match option {
            BlackoutOption::WakeUp => {
                let beside = world.wake_spot().map(|(_, kind)| kind);
                let kind = beside.and_then(|k| world.content().furniture().get(usize::from(k)));
                format!(
                    "Wake up beside the {}",
                    kind.map_or("pod", |k| k.name.as_str())
                )
            }
            BlackoutOption::Quit => "Quit to the title menu (saves the game)".to_string(),
        };
        lines.push(if i == selected {
            let style = Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD);
            Line::styled(format!("> {label} <"), style)
        } else {
            Line::raw(format!("  {label}  "))
        });
    }
    if !options.contains(&BlackoutOption::WakeUp) {
        lines.push(Line::styled(
            "Nothing is left that could pull you back.",
            dim,
        ));
    }
    lines.extend([
        Line::raw(""),
        Line::styled("j/k: move   Enter: choose   w/q: pick", dim),
    ]);
    Paragraph::new(lines)
        .centered()
        .wrap(Wrap { trim: true })
        .block(Block::bordered().title(" You blacked out "))
}

/// Draws the map with the player in the middle of the view.
///
/// This is a custom widget: instead of using ratatui's text widgets, it writes
/// characters straight into the screen buffer, one cell per tile. The map
/// will always be drawn this way, because it's a grid, not text.
pub struct MapView<'a> {
    pub world: &'a World,
    /// How each thing is drawn.
    pub tiles: &'a TileSet,
    /// Shade floor tiles by air pressure or temperature instead of drawing
    /// them as `.`.
    pub overlay: Option<Overlay>,
    /// The look cursor, if looking: the view centres on it and highlights
    /// it. Otherwise the view centres on the player.
    pub cursor: Option<Pos>,
}

impl Widget for MapView<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let centre = self.cursor.unwrap_or(self.world.player());
        // Which spaces are venting, and with the power overlay on, which
        // cable is live, worked out once for the whole view rather than
        // once per cell.
        let survey = self.world.map().survey();
        let grid = (self.overlay == Some(Overlay::Power)).then(|| self.world.power_grid());
        let shading = Shading {
            tiles: self.tiles,
            overlay: self.overlay,
            survey: &survey,
            grid: grid.as_ref(),
        };
        // The map position that lands in the top-left cell of `area`.
        let origin_x = centre.x - i32::from(area.width) / 2;
        let origin_y = centre.y - i32::from(area.height) / 2;

        for row in 0..area.height {
            for col in 0..area.width {
                let pos = Pos::new(
                    origin_x + i32::from(col),
                    origin_y + i32::from(row),
                    centre.z,
                );
                let (glyph, style) = self.cell(pos, &shading);
                buf[(area.x + col, area.y + row)]
                    .set_symbol(&glyph)
                    .set_style(style);
            }
        }
    }
}

impl MapView<'_> {
    /// The character and style for the map cell at `pos`, highlighted
    /// (drawn in reverse) if it's under the look cursor.
    fn cell(&self, pos: Pos, shading: &Shading) -> (String, Style) {
        let (glyph, style) = glyph_with(self.world, pos, shading);
        if Some(pos) == self.cursor {
            return (glyph, style.add_modifier(Modifier::REVERSED));
        }
        (glyph, style)
    }
}

/// The character and colour for one map cell. The player is drawn on top of
/// whatever tile they stand on. Tiles out of sight are drawn as
/// remembered; off-map cells are blank. Drawn with the shipped tile set.
#[cfg(test)]
fn glyph_at(world: &World, pos: Pos, overlay: Option<Overlay>) -> (String, Style) {
    let grid = world.power_grid();
    let shading = Shading {
        tiles: &Skin::shipped().tiles,
        overlay,
        survey: &world.map().survey(),
        grid: Some(&grid),
    };
    glyph_with(world, pos, &shading)
}

/// What drawing the map needs, worked out once for the whole view: the
/// tile set, which overlay is on, the map's spaces surveyed, so the air
/// overlay can draw venting spaces in red (decision D65), and for the
/// power overlay, the power grid (D76).
struct Shading<'a> {
    tiles: &'a TileSet,
    overlay: Option<Overlay>,
    survey: &'a Survey,
    grid: Option<&'a PowerGrid>,
}

/// The same, with the overlay's workings to hand.
fn glyph_with(world: &World, pos: Pos, shading: &Shading) -> (String, Style) {
    if pos == world.player() {
        let style = Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD);
        return ("@".into(), style);
    }
    // The power overlay draws the wiring of every tile you've seen.
    if shading.overlay == Some(Overlay::Power)
        && let Some(grid) = shading.grid
        && world.remembered(pos).is_some()
        && let Some(drawn) = power_glyph(world, shading.tiles, grid, pos)
    {
        return drawn;
    }
    // Off the map is never in sight, so it goes the way of the unseen.
    match world.map().get(pos).filter(|_| world.is_visible(pos)) {
        Some(tile) => visible_glyph(world, pos, tile, shading),
        None => remembered_glyph(world, shading.tiles, pos),
    }
}

/// How the power overlay draws the tile at `pos`, if it has cable: a
/// machine on it (a generator, a lamp) keeps its own glyph, anything else
/// shows the cable's; either way coloured by what the cable is doing.
fn power_glyph(
    world: &World,
    tiles: &TileSet,
    grid: &PowerGrid,
    pos: Pos,
) -> Option<(String, Style)> {
    let state = world.cable_state(grid, pos)?;
    let colour = match state {
        CableState::Live => Color::LightGreen,
        CableState::OnBatteries => Color::Yellow,
        CableState::Dead => Color::Red,
        CableState::Broken => Color::Magenta,
    };
    let machine = machine_glyph(world, tiles, pos);
    // A machine browned out on a network that has power is drawn red.
    let browned_out = world.furniture_powered(grid, pos) == Some(false);
    let colour = match world.is_unpowered_in(grid, pos) || browned_out {
        true => Color::Red,
        false => colour,
    };
    let kind = world.map().cable_at(pos)?;
    let cable = tiles.cable(&world.content().cables().get(usize::from(kind))?.id);
    let glyph = machine.unwrap_or(cable).to_string();
    Some((glyph, Style::new().fg(colour).add_modifier(Modifier::BOLD)))
}

/// The glyph of a power machine at `pos`, if there's one: furniture that
/// draws, stores or supplies power (a heater, a battery bank, a crank), or
/// else a structure that supplies or draws it (a generator, a lamp).
fn machine_glyph(world: &World, tiles: &TileSet, pos: Pos) -> Option<char> {
    let kind_here = world.furniture_kind_at(pos);
    let furniture = kind_here
        .filter(|k| k.draws_w > 0 || k.stores_kj > 0 || k.crank_w > 0)
        .map(|k| tiles.furniture(&k.id).glyph);
    let structure = || {
        let here = world.structure_at(pos);
        let machine = here.filter(|s| s.supplies_w > 0 || s.draws_w > 0);
        machine.map(|s| tiles.structure(&s.id).glyph)
    };
    furniture.or_else(structure)
}

/// How a tile in sight looks: the top item lying on it, an overlay's
/// shading, or what stands there.
fn visible_glyph(world: &World, pos: Pos, tile: Tile, shading: &Shading) -> (String, Style) {
    let (overlay, survey, tiles) = (shading.overlay, shading.survey, shading.tiles);
    let map = world.map();
    // Items lying on the floor show on top, unless an overlay is shading it.
    if overlay.is_none()
        && let Some(item) = world.items_at(pos).next()
    {
        return item_glyph(world, tiles, item);
    }
    // Overlays shade the open spaces: walkable tiles with nothing in the
    // way, except ladders, which stay visible so you can find your way.
    let in_the_way = world.furniture_kind_at(pos).is_some_and(|k| !k.walkable);
    let open_space = tile.walkable && tile.climb.is_none() && !in_the_way;
    let shaded = match overlay {
        Some(Overlay::Air) if open_space => {
            let mix = map.air(pos).unwrap_or(Mix::VACUUM);
            air_glyph(mix, survey.is_venting(pos))
        }
        Some(Overlay::Heat) => return heat_shaded(world, tiles, pos, (tile, open_space)),
        _ => return standing_glyph(world, tiles, pos, tile),
    };
    (shaded.0.to_string(), shaded.1)
}

/// How a tile looks on the heat overlay: an open space shaded by how warm
/// its air is, and a wall as itself, coloured by how warm it is (D96), so
/// you can see the cold soak in from the hull.
fn heat_shaded(
    world: &World,
    tiles: &TileSet,
    pos: Pos,
    (tile, open_space): (Tile, bool),
) -> (String, Style) {
    if open_space {
        let (glyph, style) = heat_glyph(world.map().temperature(pos));
        return (glyph.to_string(), style);
    }
    let (glyph, style) = standing_glyph(world, tiles, pos, tile);
    match tile.walkable {
        true => (glyph, style),
        false => (glyph, heat_glyph(world.map().solid_temperature(pos)).1),
    }
}

/// How what stands on a tile looks: furniture if there is any, else the
/// structure.
fn standing_glyph(world: &World, tiles: &TileSet, pos: Pos, tile: Tile) -> (String, Style) {
    match world.furniture_at(pos) {
        Some(piece) => furniture_glyph(world, tiles, piece),
        None => structure_glyph(world, tiles, pos, tile),
    }
}

/// How a piece of furniture looks: its kind's glyph on every tile it
/// covers, in its kind's own colour if it has one, else its material's.
fn furniture_glyph(world: &World, tiles: &TileSet, piece: &Piece) -> (String, Style) {
    let kind = world.content().furniture().get(usize::from(piece.kind));
    let made_of = world.materials().get(usize::from(piece.material));
    furniture_look(tiles, kind, made_of)
}

/// How furniture of `kind`, made of `made_of`, looks in `tiles`: shared
/// with the level editor, which draws a map rather than a world.
pub(crate) fn furniture_look(
    tiles: &TileSet,
    kind: Option<&FurnitureType>,
    made_of: Option<&Material>,
) -> (String, Style) {
    let look = kind.map_or(crate::skin::Tile::UNKNOWN, |k| tiles.furniture(&k.id));
    let shade = look.colour.or(made_of.and_then(|m| tiles.material(&m.id)));
    let style = shade.map_or(Style::new(), |c| Style::new().fg(c.color()));
    (look.glyph.to_string(), style)
}

/// How a tile out of sight looks: what was last seen there (the top item
/// if there was one, else the furniture, else the structure), all in one
/// dim colour so it's clearly memory, not sight. Never seen: blank.
fn remembered_glyph(world: &World, tiles: &TileSet, pos: Pos) -> (String, Style) {
    let Some(seen) = world.remembered(pos) else {
        return (" ".into(), Style::new());
    };
    let item = seen
        .item
        .and_then(|kind| world.item_types().get(usize::from(kind)))
        .map(|t| tiles.item(&t.id));
    let furniture = seen
        .furniture
        .and_then(|kind| world.content().furniture().get(usize::from(kind)))
        .map(|f| tiles.furniture(&f.id).glyph);
    let structure = world.structures().get(usize::from(seen.structure));
    let glyph = item
        .or(furniture)
        .or(structure.map(|s| tiles.structure(&s.id).glyph))
        .unwrap_or('?');
    (glyph.to_string(), REMEMBERED)
}

/// The colour of remembered tiles: dark grey, dimmed where the terminal
/// can.
const REMEMBERED: Style = Style::new().fg(Color::DarkGray).add_modifier(Modifier::DIM);

/// How an item lying on the floor looks: its type's glyph, in its
/// material's colour, bold so it stands out from the floor.
fn item_glyph(world: &World, tiles: &TileSet, item: &Item) -> (String, Style) {
    item_look(tiles, world.item_types(), world.materials(), item)
}

/// How `item` looks lying on the floor in `tiles`, given the content's
/// item types and materials: shared with the level editor.
pub(crate) fn item_look(
    tiles: &TileSet,
    types: &[ItemType],
    materials: &[Material],
    item: &Item,
) -> (String, Style) {
    let kind = types.get(usize::from(item.kind));
    let glyph = kind.map_or('?', |t| tiles.item(&t.id));
    let colour = materials
        .get(usize::from(item.material))
        .and_then(|m| tiles.material(&m.id))
        .map_or(Color::White, Colour::color);
    let style = Style::new().fg(colour).add_modifier(Modifier::BOLD);
    (glyph.to_string(), style)
}

/// How the structure at `pos` looks: its own glyph, in its own colour if
/// it has one (doors are light red), else the colour for its properties.
/// Plain solid tiles take their material's colour, so the hull stands out
/// from the bulkheads inside.
fn structure_glyph(world: &World, tiles: &TileSet, pos: Pos, tile: Tile) -> (String, Style) {
    let look = world
        .structure_at(pos)
        .map_or(crate::skin::Tile::UNKNOWN, |s| tiles.structure(&s.id));
    let glyph = look.glyph.to_string();
    // A lamp on a dead circuit is dark grey (D66).
    if tile.light > 0 && world.is_unpowered(pos) {
        return (glyph, Style::new().fg(Color::DarkGray));
    }
    let material = world.material_at(pos).and_then(|m| tiles.material(&m.id));
    (glyph, structure_style(tile, look.colour, material))
}

/// The colour of a structure that's `tile`, with its `own` colour if it
/// has one, made of a material of colour `material`: shared with the
/// level editor.
pub(crate) fn structure_style(tile: Tile, own: Option<Colour>, material: Option<Colour>) -> Style {
    let plain_solid = !tile.walkable && tile.leak_cm2 == 0;
    match (own, material) {
        (Some(c), _) => tile_style(tile).fg(c.color()),
        (None, Some(c)) if plain_solid => Style::new().fg(c.color()),
        _ => tile_style(tile),
    }
}

/// A material's name's style: in its colour, if the tile set gives it
/// one.
fn material_style(tiles: &TileSet, m: &Material) -> Style {
    tiles
        .material(&m.id)
        .map_or(Style::new(), |c| Style::new().fg(c.color()))
}

/// How warm a floor tile looks on the heat overlay. The further from
/// comfortable, the denser the block: green `░` is comfortable (10 to
/// 30 °C), cyan `▒` chilly, light blue `▓` cold (below 0 °C), blue `█`
/// freezing (below −15 °C), red `█` hot. Vacuum has no temperature and
/// shows a dim `.`.
fn heat_glyph(mk: Option<u32>) -> (&'static str, Style) {
    let Some(mk) = mk else {
        return (".", Style::new().fg(Color::DarkGray));
    };
    let (_, glyph, colour) = HEAT_BANDS
        .iter()
        .find(|&&(below, _, _)| mk < below)
        .copied()
        .unwrap_or(HOT);
    (glyph, Style::new().fg(colour))
}

/// The heat overlay's bands, coldest first: each is (below this
/// temperature in mK, glyph, colour). A table rather than a `match` so the
/// bands are easy to read and change. Anything warmer than the last band
/// is [`HOT`].
const HEAT_BANDS: [(u32, &str, Color); 4] = [
    (celsius_to_mk(-15), "█", Color::Blue),
    (celsius_to_mk(0), "▓", Color::LightBlue),
    (celsius_to_mk(10), "▒", Color::Cyan),
    (celsius_to_mk(30), "░", Color::Green),
];
const HOT: (u32, &str, Color) = (u32::MAX, "█", Color::Red);

/// How full of air a floor tile looks on the air overlay: solid for normal
/// pressure, fading through lighter shades to `.` for near vacuum. The
/// shape alone tells the story; colour (cyan for air, red for vacuum) helps.
fn air_glyph(mix: Mix, venting: bool) -> (&'static str, Style) {
    // Pressure in eighths of normal ship air, so 8 is normal.
    let eighths = mix.total() * 8 / Mix::STANDARD.total();
    // A space open to space is drawn in red, however much air is still in
    // it: it's losing it (D65). Vacuum that's sealed is grey: empty, but
    // air let in would stay.
    let air = Style::new().fg(if venting { Color::Red } else { Color::Cyan });
    let vacuum = Style::new().fg(if venting { Color::Red } else { Color::Gray });
    match eighths {
        7.. => ("█", air),
        5..=6 => ("▓", air),
        3..=4 => ("▒", air),
        1..=2 => ("░", air),
        0 => (".", vacuum),
    }
}

/// A hole to space at least this big (cm²) is drawn bold: a breach, not a
/// crack.
const BIG_HOLE_CM2: u32 = 100;

/// The colour for a tile's properties: ladders cyan, leaks red, open floor
/// dark grey, anything else solid grey. Ladders and big holes are bold, so
/// the way on and the danger catch the eye.
fn tile_style(tile: Tile) -> Style {
    let bold = Style::new().add_modifier(Modifier::BOLD);
    if tile.climb.is_some() {
        bold.fg(Color::Cyan)
    } else if tile.leak_cm2 >= BIG_HOLE_CM2 {
        bold.fg(Color::Red)
    } else if tile.leak_cm2 > 0 {
        Style::new().fg(Color::Red)
    } else if tile.walkable {
        Style::new().fg(Color::DarkGray)
    } else {
        Style::new().fg(Color::Gray)
    }
}

/// The status panel.
fn sidebar(world: &World, skin: &Skin) -> Paragraph<'static> {
    Paragraph::new(sidebar_lines(world, skin)).block(Block::bordered().title(" Status "))
}

/// The status panel's lines. They must fit in 16, the space a minimum
/// 80×24 terminal leaves the panel.
fn sidebar_lines(world: &World, skin: &Skin) -> Vec<Line<'static>> {
    let p = world.player();
    let dim = Style::new().fg(Color::DarkGray);
    let mut lines = vec![
        Line::raw(format!(
            "Deck {}/{}  Pos {}, {}",
            p.z,
            world.map().depth(),
            p.x,
            p.y
        )),
        Line::raw(format!(
            "{}  {}",
            world.now().date_text(),
            world.now().time_text()
        )),
        suit_line(world),
        energy_line(world),
        meter_line("Breath", world.breath(), BREATH_FULL),
        meter_line("Warmth", world.warmth(), WARMTH_FULL),
        nerve_line(world),
    ];
    lines.extend(air_lines_at(world, p));
    lines.push(temperature_line(world.map().temperature(p)));
    // No blank line before the keys: the Nerve meter took its place, so
    // the sidebar still fits 80×24.
    lines.extend([
        Line::styled("move hjkl yubn  wait .", dim),
        Line::styled(format!("climb < >{}", shortcut_hints(world, skin)), dim),
        // Full: each line is as wide as the sidebar allows. The help (`?`)
        // lists every key, `q` for the menu among them.
        Line::styled("look V  use e  craft C", dim),
        Line::styled("wear W  inv i  build B", dim),
        Line::styled("overlays a t P  help ?", dim),
    ]);
    lines
}

/// The shortcut actions' keys (from `data/tui/keys.json`), for the key
/// hints: "  close c".
fn shortcut_hints(world: &World, skin: &Skin) -> String {
    world
        .content()
        .actions()
        .iter()
        .filter(|a| a.shortcut)
        .map(|a| format!("  {} {}", a.name.to_lowercase(), skin.keys.shown(a)))
        .collect()
}

/// One of the player's meters (breath, warmth): a percentage and a
/// five-block gauge, green when it's fine, yellow when it's dropping, red
/// when it's nearly gone.
/// The air left in the sealed suit you wear, as a countdown and a gauge
/// coloured like the meters below it ("Suit 3:42 █████"), or that it has
/// no canister; blank with no sealed suit on (D67). It fills the
/// sidebar's spare line, so the panel still fits 80×24.
/// A sealed suit's air left, if you wear one; otherwise the game's seed,
/// which has the line to itself until you suit up.
fn suit_line(world: &World) -> Line<'static> {
    if world.worn_suit().is_none() {
        return Line::raw(format!("Seed  {}", world.seed()));
    }
    let (Some((left, full)), Some(seconds)) = (world.suit_o2(), world.suit_seconds_left()) else {
        return Line::styled("Suit   no canister", Style::new().fg(Color::Red));
    };
    let (_, blocks, colour) = gauge(left, full.max(1));
    let text = format!("Suit  {:>5} {blocks}", text::minutes_seconds(seconds));
    Line::styled(text, Style::new().fg(colour))
}

/// How much sleep you have left in you (D80): full when rested, empty at
/// 48 hours awake, when everything takes twice as long.
pub(crate) fn energy_line(world: &World) -> Line<'static> {
    let spent = 48 * HOUR_AWAKE;
    let left = spent - world.sleep_pressure().min(spent);
    // Hours awake fit easily in a u32 once divided down to minutes.
    let minutes = |points: u64| u32::try_from(points / 120).unwrap_or(u32::MAX);
    meter_line("Energy", minutes(left), minutes(spent))
}

/// How steady your nerves are (D88): full when calm, empty at the most
/// unease there can be.
pub(crate) fn nerve_line(world: &World) -> Line<'static> {
    // Whole hundreds of points fit a u32 easily.
    let hundreds = |points: u64| u32::try_from(points / 100).unwrap_or(u32::MAX);
    let left = MOST_UNEASE - world.unease().min(MOST_UNEASE);
    meter_line("Nerve ", hundreds(left), hundreds(MOST_UNEASE))
}

pub(crate) fn meter_line(label: &str, value: u32, full: u32) -> Line<'static> {
    let (percent, blocks, colour) = gauge(value, full);
    Line::styled(
        format!("{label} {percent:>3}% {blocks}"),
        Style::new().fg(colour),
    )
}

/// A meter's percentage, its five-block gauge ("███░░") and its colour:
/// green from 75%, yellow from 25%, red below.
fn gauge(value: u32, full: u32) -> (u64, String, Color) {
    // Worked in u64: warmth counts in millionths, and five times a million
    // is fine, but a percentage of it is safer with room to spare.
    let (value, full) = (u64::from(value), u64::from(full));
    let percent = value * 100 / full;
    let blocks = (value * 5).div_ceil(full) as usize; // any amount shows a block
    let gauge = format!("{}{}", "█".repeat(blocks), "░".repeat(5 - blocks));
    let colour = match percent {
        75.. => Color::Green,
        25..=74 => Color::Yellow,
        _ => Color::Red,
    };
    (percent, gauge, colour)
}

/// The temperature where the player stands, in the colour the heat
/// overlay uses for it.
fn temperature_line(mk: Option<u32>) -> Line<'static> {
    let Some(kelvin) = mk else {
        return Line::raw("Temp  --");
    };
    let style = heat_glyph(mk).1;
    Line::styled(format!("Temp  {}", celsius(kelvin)), style)
}

/// A temperature in mK as °C with one decimal place: 253_150 → "-20.0 °C".
pub(crate) fn celsius(mk: u32) -> String {
    let tenths = mk_to_tenths_celsius(mk);
    let sign = if tenths < 0 { "-" } else { "" };
    let tenths = tenths.unsigned_abs();
    format!("{sign}{}.{} °C", tenths / 10, tenths % 10)
}

/// The air where the player stands: pressure, then each gas's share.
/// The shares always add up to exactly 100.0% (see `Mix::per_mille`).
fn air_lines(mix: Mix) -> [Line<'static>; 3] {
    // Under 50 Pa shows as 0.0 kPa: a mix of so little would read oddly
    // ("N2 100.0%"), so it's vacuum.
    let shares = mix.per_mille().filter(|_| mix.total() >= 50);
    let Some([o2, n2, co2]) = shares else {
        return [
            Line::styled("Air   vacuum", Style::new().fg(Color::Red)),
            Line::raw("O2 --    N2 --"),
            Line::raw("CO2 --"),
        ];
    };
    [
        Line::raw(format!("Air   {} kPa", kilopascals(mix.total()))),
        Line::raw(format!("O2 {}  N2 {}", percent(o2), percent(n2))),
        Line::raw(format!("CO2 {}", percent(co2))),
    ]
}

/// Pascals as kilopascals with one decimal place, rounded: 101325 → "101.3".
fn kilopascals(pa: u64) -> String {
    let tenths = (pa + 50) / 100;
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// Tenths of a percent as a percentage: 210 → "21.0%".
fn percent(per_mille: u32) -> String {
    format!("{}.{}%", per_mille / 10, per_mille % 10)
}

/// The look panel: what's at `at`, what it's made of, and the air there.
/// Like the status panel, it must fit in 16 lines.
fn look_panel(world: &World, tiles: &TileSet, at: Pos) -> Paragraph<'static> {
    Paragraph::new(look_lines(world, tiles, at)).block(Block::bordered().title(" Look "))
}

fn look_lines(world: &World, tiles: &TileSet, at: Pos) -> Vec<Line<'static>> {
    let dim = Style::new().fg(Color::DarkGray);
    let here = if at == world.player() {
        Line::styled("You are here.", Style::new().fg(Color::Yellow))
    } else {
        Line::raw("")
    };
    let mut lines = vec![
        Line::raw(format!("Look  {}, {}  deck {}", at.x, at.y, at.z)),
        here,
    ];
    if world.is_visible(at) {
        lines.extend(seen_lines(world, tiles, at));
    } else {
        lines.extend(memory_lines(world, at));
    }
    lines.extend([
        Line::raw(""),
        Line::styled("move  hjkl yubn", dim),
        Line::styled("Esc   stop looking", dim),
    ]);
    lines
}

/// What the look panel says about a tile in sight: its name, its
/// material, and the air there.
fn seen_lines(world: &World, tiles: &TileSet, at: Pos) -> Vec<Line<'static>> {
    let tile = world.map().get(at).unwrap_or_default();
    let mut lines = vec![Line::raw(tile_name(world, at, tile))];
    if let Some(material) = material_here(world, at) {
        lines.extend(material_lines(world, tiles, material));
    }
    lines.push(Line::raw(""));
    lines.extend(air_here(world, at, tile));
    lines
}

/// What the look panel says about a tile out of sight: what's remembered
/// of it (only what it was and what lay there: you can't read its air
/// from here), or that it hasn't been seen.
fn memory_lines(world: &World, at: Pos) -> Vec<Line<'static>> {
    let dim = Style::new().fg(Color::DarkGray);
    let Some(seen) = world.remembered(at) else {
        return vec![Line::styled("You haven't seen this.", dim)];
    };
    let furniture = seen
        .furniture
        .and_then(|k| world.content().furniture().get(usize::from(k)))
        .map(|f| f.name.as_str());
    let structure = world
        .structures()
        .get(usize::from(seen.structure))
        .map(|s| s.name.as_str());
    let name = furniture
        .or(structure)
        .map_or_else(|| "Something".into(), capitalised);
    let mut lines = vec![Line::raw(name)];
    if let Some(t) = seen
        .item
        .and_then(|k| world.item_types().get(usize::from(k)))
    {
        lines.extend([
            Line::raw("Last seen here:"),
            Line::raw(capitalised(&t.name)),
        ]);
    }
    lines.extend([
        Line::raw(""),
        Line::styled("Out of sight:", dim),
        Line::styled("as you remember it", dim),
    ]);
    lines
}

/// A material's name, in its colour, and its properties, then for each
/// action that needs a tool at the material's level, what does it ("Cut
/// by   LASER 2").
fn material_lines(world: &World, tiles: &TileSet, m: &Material) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::styled(m.name.clone(), material_style(tiles, m)),
        Line::raw(format!("Density  {} kg/m³", m.density)),
        Line::raw(format!("Melts    {}", melts(m.melting_point))),
        Line::raw(format!("Hardness {} HV", m.hardness)),
        Line::raw(format!("Heat cap {} J/kg·K", m.specific_heat)),
        Line::raw(format!("Conducts {} W/m·K", watts(m.thermal_conductivity))),
    ];
    let tool_actions = world
        .content()
        .actions()
        .iter()
        .filter(|a| a.tool_from_material);
    lines.extend(tool_actions.map(|action| {
        let label = format!("{} by", action.name);
        Line::raw(format!("{label:<9}{}", worked_by(m, &action.id)))
    }));
    lines
}

/// A melting point for the look panel: "1450 °C", or "never" for things
/// that burn instead.
fn melts(celsius: Option<i32>) -> String {
    celsius.map_or_else(|| "never".into(), |c| format!("{c} °C"))
}

/// Milliwatts as watts, without needless zeros: 45000 → "45", 40 → "0.04".
fn watts(milliwatts: u32) -> String {
    let (whole, thousandths) = (milliwatts / 1000, milliwatts % 1000);
    if thousandths == 0 {
        return whole.to_string();
    }
    let fraction = format!("{thousandths:03}");
    format!("{whole}.{}", fraction.trim_end_matches('0'))
}

/// The tool levels that do action `action` to a material, like "LASER 2",
/// or "nothing".
fn worked_by(m: &Material, action: &str) -> String {
    let Some(levels) = m.worked_by.get(action) else {
        return "nothing".into();
    };
    let each: Vec<String> = levels
        .iter()
        .map(|(quality, level)| format!("{quality} {level}"))
        .collect();
    // Any one of them will do: "LASER 1/SAW 2".
    each.join("/")
}

/// The air at a looked-at tile: its pressure and temperature, or that
/// it's solid.
fn air_here(world: &World, at: Pos, tile: Tile) -> Vec<Line<'static>> {
    let has_gauges = world
        .structure_at(at)
        .is_some_and(|s| s.interlock_tiles.is_some());
    if has_gauges {
        return gauge_lines(world, at);
    }
    if !tile.holds_air() {
        // A wall has no air, but it has a temperature (D96).
        let wall = world.map().solid_temperature(at);
        return vec![Line::raw("Solid: no air"), temperature_line(wall)];
    }
    let [pressure, ..] = air_lines_at(world, at);
    vec![pressure, temperature_line(world.map().temperature(at))]
}

/// The air lines for the tile at `at`. A space open to space says so in
/// place of "Air", in red (D65).
fn air_lines_at(world: &World, at: Pos) -> [Line<'static>; 3] {
    let mix = world.map().air(at).unwrap_or(Mix::VACUUM);
    let mut lines = air_lines(mix);
    if world.map().survey().is_venting(at) {
        let kpa = kilopascals(mix.total());
        lines[0] = Line::styled(format!("Venting {kpa} kPa"), Style::new().fg(Color::Red));
    }
    lines
}

/// A pressure door's gauges (decision D65): the air on each side of it,
/// and whether that side is venting to space, one line per side, in the
/// two lines a floor tile uses for its air. Real hatches have them, so you
/// can tell what's behind one before you open it.
fn gauge_lines(world: &World, at: Pos) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for (dir, side) in world.map().survey().beside(at) {
        let kpa = kilopascals(side.pressure_pa);
        let reading = format!("{} {kpa:>5} kPa", side_letter(dir));
        lines.push(if side.is_venting() {
            Line::styled(format!("{reading} venting"), Style::new().fg(Color::Red))
        } else {
            Line::raw(reading)
        });
    }
    lines
}

/// "N", "E", "S" or "W": which side of a door a gauge reads.
fn side_letter(dir: Dir) -> &'static str {
    match dir {
        Dir::North => "N",
        Dir::East => "E",
        Dir::South => "S",
        _ => "W",
    }
}

/// What to call the tile at `at`: the furniture standing there, or its
/// structure's name ("Open door" is a structure of its own).
fn tile_name(world: &World, at: Pos, tile: Tile) -> String {
    if let Some(kind) = world.furniture_kind_at(at) {
        return capitalised(&kind.name);
    }
    world
        .structure_at(at)
        .map_or_else(|| solid_or_open(tile).into(), |s| capitalised(&s.name))
}

/// What the thing at `at` is made of: the furniture standing there, or
/// else the tile itself.
fn material_here(world: &World, at: Pos) -> Option<&Material> {
    let piece = world.furniture_at(at);
    piece
        .and_then(|p| world.materials().get(usize::from(p.material)))
        .or_else(|| world.material_at(at))
}

/// What to call a tile with no structure to name it (which a map never
/// has, but the panel shouldn't fail): what it's like.
fn solid_or_open(tile: Tile) -> &'static str {
    if tile.walkable {
        "Open space"
    } else {
        "Something solid"
    }
}

/// "ladder up" → "Ladder up".
pub(crate) fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The interact menu's panel: the tile, then each action with its key,
/// greyed with a short reason when it can't be done.
fn interact_panel(world: &World, skin: &Skin, at: Pos) -> Paragraph<'static> {
    Paragraph::new(interact_lines(world, skin, at)).block(Block::bordered().title(" Interact "))
}

fn interact_lines(world: &World, skin: &Skin, at: Pos) -> Vec<Line<'static>> {
    let dim = Style::new().fg(Color::DarkGray);
    let mut lines = vec![Line::raw(format!(
        "At    {}, {}  deck {}",
        at.x, at.y, at.z
    ))];
    if world.is_visible(at) {
        lines.extend(option_list(world, skin, at));
    } else {
        lines.push(Line::styled("You can't see there.", dim));
    }
    lines.extend([
        Line::raw(""),
        Line::styled("Enter first option", dim),
        Line::styled("move  hjkl yubn", dim),
        Line::styled("Esc   cancel", dim),
    ]);
    lines
}

/// The interact panel for a tile in sight: what it is, then what can be
/// done to it.
fn option_list(world: &World, skin: &Skin, at: Pos) -> Vec<Line<'static>> {
    let tile = world.map().get(at).unwrap_or_default();
    let mut lines = vec![Line::raw(tile_name(world, at, tile))];
    if let Some(material) = material_here(world, at) {
        let style = material_style(&skin.tiles, material);
        lines.push(Line::styled(material.name.clone(), style));
    }
    lines.push(Line::raw(""));
    let options = options_at(world, at);
    if options.is_empty() {
        let dim = Style::new().fg(Color::DarkGray);
        lines.push(Line::styled("Nothing to do here.", dim));
    }
    for option in options {
        lines.extend(option_lines(world, skin, at, option));
    }
    lines
}

/// One option: "o  Open", or for a recipe that uses items, what it uses
/// ("r  Repair: 2 scrap"); for a recipe, how long it takes on the next
/// line ("   takes 40 s"); and if it can't be done, greyed, with the
/// reason on the line after that.
fn option_lines(world: &World, skin: &Skin, at: Pos, option: ActionOption) -> Vec<Line<'static>> {
    let action = &world.content().actions()[usize::from(option.action)];
    let key = skin.keys.shown(action);
    let uses = uses(world, at, &action.id);
    let label = format!("{key}  {}{uses}", action.name);
    // Too wide for the panel ("r  Repair: 1 hull patch kit"): what it
    // uses goes on a line of its own.
    let (label, uses_line) = match uses.strip_prefix(": ") {
        Some(items) if label.chars().count() > usize::from(SIDEBAR_WIDTH - 2) => (
            format!("{key}  {}:", action.name),
            Some(format!("   {items}")),
        ),
        _ => (label, None),
    };
    let dim = Style::new().fg(Color::DarkGray);
    let takes = world
        .recipe_for(&action.id, at)
        .map(|r| format!("   takes {}", duration(r.seconds)));
    let (first, rest) = match option.blocked {
        None => (Style::new().fg(Color::Yellow), Style::new()),
        Some(_) => (dim, dim),
    };
    let reason = option
        .blocked
        .map(|b| format!("   {}", text::blocked_short(b, option.action, Some(world))));
    let mut lines = vec![Line::styled(label, first)];
    lines.extend(uses_line.map(|items| Line::styled(items, rest)));
    lines.extend(takes.map(|takes| Line::styled(takes, dim)));
    // An airlock door that will cycle says so (D69).
    if cycles_first(world, at, option.action) {
        lines.push(Line::styled("   shuts the other door first", dim));
    }
    lines.extend(reason.map(|reason| Line::styled(reason, dim)));
    lines
}

/// What the recipe for the action with id `action` at `at` uses up, like
/// ": 2 metal scrap", or "" if it uses nothing or there's no recipe.
fn uses(world: &World, at: Pos, action: &str) -> String {
    let recipe = world.recipe_for(action, at);
    let parts: Vec<String> = recipe
        .map(|r| r.uses.iter().map(|u| use_text(world, u)).collect())
        .unwrap_or_default();
    if parts.is_empty() {
        return String::new();
    }
    format!(": {}", parts.join(", "))
}

/// Some items a recipe or craft uses: "2 metal scrap".
pub(crate) fn use_text(world: &World, used: &Use) -> String {
    let tag = used.tag.as_ref().map_or(String::new(), |t| format!("{t} "));
    format!("{} {tag}{}", used.count, item_name(world, &used.item))
}

/// The wear screen's lines, as what choosing each does: what you wear (to
/// take off), then what you could put on, carried or within reach. The
/// app and the screen both use it, so they always agree.
pub fn wear_entries(world: &World) -> Vec<Dress> {
    let off = (0..world.worn().len()).map(Dress::TakeOff);
    let wearables = world.wearables_at_hand().into_iter();
    off.chain(wearables.map(|(at, _)| Dress::PutOn(at)))
        .collect()
}

/// Where the wear screen's highlight starts: on the first thing you could
/// put on, if there's anything (what you most likely opened it for), else
/// on the first thing you wear. Starting on what you wear made Enter take
/// your jumpsuit off when you meant to put a suit on.
pub fn first_wear_entry(world: &World) -> usize {
    match world.wearables_at_hand().is_empty() {
        true => 0,
        false => world.worn().len(),
    }
}

/// The wear screen (`W`), in the map's place (decision D61).
fn wear_panel(world: &World, selected: usize) -> Paragraph<'static> {
    Paragraph::new(wear_lines(world, selected)).block(Block::bordered().title(" Wear "))
}

fn wear_lines(world: &World, selected: usize) -> Vec<Line<'static>> {
    let dim = Style::new().fg(Color::DarkGray);
    let chosen = Style::new().add_modifier(Modifier::REVERSED);
    let style = |i: usize| if i == selected { chosen } else { Style::new() };
    let mut lines = vec![Line::styled("Wearing", dim)];
    for (i, item) in world.worn().iter().enumerate() {
        let text = format!(
            "  {}  {}",
            text::item_name(world, item.id()),
            slot_of(world, item)
        );
        lines.push(Line::styled(text, style(i)));
    }
    lines.push(Line::styled("To put on", dim));
    let worn = world.worn().len();
    let wearables = world.wearables_at_hand();
    if wearables.is_empty() {
        lines.push(Line::styled("  nothing within reach", dim));
    }
    for (n, (at, item)) in wearables.into_iter().enumerate() {
        let name = text::item_name(world, item.id());
        let text = format!("  {name}  {}, {}", slot_of(world, item), place(world, at));
        lines.push(Line::styled(text, style(worn + n)));
        if let Some(blocked) = world.put_on_blocked(at) {
            let why = text::cannot_dress_text(Some(world), blocked);
            lines.push(Line::styled(format!("    {why}"), dim));
        }
    }
    lines.extend([
        Line::raw(""),
        Line::styled("j/k choose   Enter put on or take off   Esc close", dim),
    ]);
    lines
}

/// Where something you could put on is: "carried", "on the floor", or
/// "in the locker".
fn place(world: &World, at: ItemAt) -> String {
    match at {
        ItemAt::Carried(_) => "carried".into(),
        ItemAt::Floor(_) => "on the floor".into(),
        ItemAt::Inside { piece, .. } => {
            let kind = world.furniture().get(piece).map(|p| p.kind);
            let furniture = kind.and_then(|k| world.content().furniture().get(usize::from(k)));
            format!(
                "in the {}",
                furniture.map_or("container", |f| f.name.as_str())
            )
        }
    }
}

/// Where `item` is worn, like "feet": its slot.
fn slot_of(world: &World, item: &Item) -> String {
    let kind = world.item_types().get(usize::from(item.kind));
    kind.and_then(|k| k.wear.as_ref())
        .map_or_else(String::new, |w| w.slot.clone())
}

/// Draws the help, inventory, crafting, build or wear screen in the map's
/// place, if one is open (the help over the others), and says whether one
/// was.
fn screen_over_map(world: &World, skin: &Skin, view: View, area: Rect, frame: &mut Frame) -> bool {
    if let Some(help) = view.help {
        help::render_help(Some(world), &skin.keys, help, area, frame);
        return true;
    }
    if let Some(hauling) = view.hauling {
        haul::render(world, hauling, area, frame);
        return true;
    }
    // `if let … else if let …` tries each screen in turn; the first open
    // one is drawn.
    let panel = if let Some(inventory) = view.inventory {
        inventory_panel(world, inventory, area.height)
    } else if let Some(choosing) = view.choosing {
        crate::choose::panel(world, choosing)
    } else if let Some(selected) = view.crafting {
        crafting_panel(world, selected, area)
    } else if let Some(selected) = view.building {
        building_panel(world, selected, area)
    } else if let Some(selected) = view.wearing {
        wear_panel(world, selected)
    } else if view.character {
        crate::character::panel(world)
    } else {
        return false;
    };
    frame.render_widget(panel, area);
    true
}

/// The build screen (`B`, decision D75): every construction you know,
/// with what it uses and how long it takes, greyed with the reason if you
/// can't build it now; then what the highlighted one builds. Like the
/// crafting screen, it takes the map's place.
fn building_panel(world: &World, selected: usize, area: Rect) -> Paragraph<'static> {
    let block = Block::bordered().title(" Build ");
    Paragraph::new(building_lines(world, selected, block.inner(area)))
        .wrap(Wrap { trim: false })
        .block(block)
}

fn building_lines(world: &World, selected: usize, area: Rect) -> Vec<Line<'static>> {
    let dim = Style::new().fg(Color::DarkGray);
    let known = world.known_constructions();
    let mut lines = Vec::new();
    if known.is_empty() {
        lines.extend([
            Line::raw("You don't know how to build anything yet."),
            Line::styled("Pick up building materials, and ideas will come.", dim),
        ]);
    }
    let mut details = Vec::new();
    if let Some(&number) = known.get(selected) {
        details.push(Line::raw(""));
        details.extend(built_lines(world, number));
    }
    details.extend([
        Line::raw(""),
        Line::styled(
            "j/k choose   Enter build, then a direction   Esc close",
            dim,
        ),
    ]);
    if selected < known.len() {
        let entries: Vec<_> = known
            .iter()
            .enumerate()
            .map(|(i, &number)| construction_lines(world, number, i == selected))
            .collect();
        lines.extend(visible_crafts(entries, selected, &details, area));
    }
    lines.extend(details);
    lines
}

/// One known construction: "locker  3 metal metal plate, 4 fasteners
/// 15 min", yellow if you can build it now, grey with the reason on the
/// next line if not, and reversed if it's the highlighted one.
fn construction_lines(world: &World, number: u16, chosen: bool) -> Vec<Line<'static>> {
    let construction = &world.content().constructions()[usize::from(number)];
    let blocked = world.build_blocked(number);
    let dim = Style::new().fg(Color::DarkGray);
    let style = blocked.map_or(Style::new().fg(Color::Yellow), |_| dim);
    let style = match chosen {
        true => style.add_modifier(Modifier::REVERSED),
        false => style,
    };
    let uses: Vec<String> = construction
        .uses
        .iter()
        .map(|u| use_text(world, u))
        .collect();
    let label = format!(
        "{}  {}  {}",
        text::construction_name(world, number),
        uses.join(", "),
        duration(construction.seconds)
    );
    let mut lines = vec![Line::styled(label, style)];
    if let Some(blocked) = blocked {
        let why = text::blocked_reason(blocked, u16::MAX, Some(world));
        lines.push(Line::styled(format!("    {why}"), dim));
    }
    lines
}

/// What construction number `number` builds, for under the list: what
/// and of what, what it goes on, the tools it needs, and the built
/// thing's description.
fn built_lines(world: &World, number: u16) -> Vec<Line<'static>> {
    let content = world.content();
    let construction = &content.constructions()[usize::from(number)];
    let of = match construction.material {
        CraftMaterial::FromUsed => ", of the material used",
        CraftMaterial::Own => "",
    };
    let name = text::construction_name(world, number);
    let on: Vec<&str> = construction
        .on
        .iter()
        .filter_map(|id| content.structures().iter().find(|s| &s.id == id))
        .map(|s| s.name.as_str())
        .collect();
    // Cable runs through what's there; anything else is built on it.
    let goes = match construction.builds() {
        Builds::Cable(_) => "Runs through",
        _ => "Goes on",
    };
    let mut lines = vec![
        Line::raw(format!("Builds {}{of}.", a_or_an(&name))),
        Line::raw(format!("{goes} {}, beside you.", on.join(" or "))),
    ];
    if !construction.needs.is_empty() {
        lines.push(Line::raw(format!(
            "Needs a tool with {}.",
            levels_text(&construction.needs)
        )));
    }
    let description = match construction.builds() {
        Builds::Structure(id) => content
            .structures()
            .iter()
            .find(|s| s.id == id)
            .map(|s| &s.description),
        Builds::Furniture(id) => content
            .furniture()
            .iter()
            .find(|f| f.id == id)
            .map(|f| &f.description),
        Builds::Cable(id) => content
            .cables()
            .iter()
            .find(|k| k.id == id)
            .map(|k| &k.description),
    };
    if let Some(description) = description {
        lines.push(Line::styled(
            description.clone(),
            Style::new().fg(Color::Gray),
        ));
    }
    lines
}

/// The crafting screen: every craft you know, with what it uses and how
/// long it takes, greyed with the reason if you can't make it now; then
/// what the highlighted one makes. It takes the map's place, like the
/// inventory, and its title names the workbench you're at, if any.
fn crafting_panel(world: &World, selected: usize, area: Rect) -> Paragraph<'static> {
    let title = match world.workbench() {
        Some(bench) => format!(" Crafting at the {} ", bench.name),
        None => " Crafting ".into(),
    };
    let block = Block::bordered().title(title);
    Paragraph::new(crafting_lines(world, selected, block.inner(area)))
        .wrap(Wrap { trim: false })
        .block(block)
}

fn crafting_lines(world: &World, selected: usize, area: Rect) -> Vec<Line<'static>> {
    let dim = Style::new().fg(Color::DarkGray);
    let known = world.known_crafts();
    let mut lines = Vec::new();
    if known.is_empty() {
        lines.extend([
            Line::raw("You don't know how to make anything yet."),
            Line::styled("Pick things up, and ideas will come.", dim),
        ]);
    }
    let mut details = Vec::new();
    if let Some(&number) = known.get(selected) {
        details.push(Line::raw(""));
        details.extend(made_lines(world, number));
    }
    details.extend([
        Line::raw(""),
        Line::styled("j/k choose   Enter make   Esc close", dim),
    ]);
    if selected < known.len() {
        let entries: Vec<_> = known
            .iter()
            .enumerate()
            .map(|(i, &number)| craft_lines(world, number, i == selected))
            .collect();
        lines.extend(visible_crafts(entries, selected, &details, area));
    }
    lines.extend(details);
    lines
}

/// Reserve the wrapped detail and key rows. Keep the selection even on
/// terminals too small to show an entire recipe.
fn visible_crafts(
    entries: Vec<Vec<Line<'static>>>,
    selected: usize,
    details: &[Line<'static>],
    area: Rect,
) -> Vec<Line<'static>> {
    let height = |lines: &[Line<'static>]| {
        Paragraph::new(lines.to_vec())
            .wrap(Wrap { trim: false })
            .line_count(area.width)
    };
    let mut room =
        usize::from(area.height).saturating_sub(height(details) + height(&entries[selected]));
    let mut fits = |entry: &&Vec<Line<'static>>| {
        let Some(left) = room.checked_sub(height(entry)) else {
            return false;
        };
        room = left;
        true
    };
    let before = entries[..selected]
        .iter()
        .rev()
        .take_while(&mut fits)
        .count();
    let after = entries[selected + 1..].iter().take_while(fits).count();
    entries
        .into_iter()
        .skip(selected - before)
        .take(before + 1 + after)
        .flatten()
        .collect()
}

/// One known craft: "shiv  1 rigid scrap  5 min", yellow if you can make
/// it now, grey with the reason on the next line if not, and reversed if
/// it's the highlighted one.
fn craft_lines(world: &World, number: u16, chosen: bool) -> Vec<Line<'static>> {
    let craft = &world.content().crafts()[usize::from(number)];
    let blocked = world.craft_blocked(number);
    let dim = Style::new().fg(Color::DarkGray);
    let style = blocked.map_or(Style::new().fg(Color::Yellow), |_| dim);
    let style = match chosen {
        true => style.add_modifier(Modifier::REVERSED),
        false => style,
    };
    let uses: Vec<String> = craft.uses.iter().map(|u| use_text(world, u)).collect();
    let label = format!(
        "{}  {}  {}",
        made_name(world, &craft.makes, craft.count),
        uses.join(", "),
        duration(world.craft_seconds(craft))
    );
    let mut lines = vec![Line::styled(label, style)];
    if let Some(blocked) = blocked {
        // The whole reason: the crafting screen has room for it.
        let why = text::blocked_reason(blocked, u16::MAX, Some(world));
        lines.push(Line::styled(format!("    {why}"), dim));
    }
    lines
}

/// What craft number `number` makes, for under the list: how many and of
/// what, the tools it needs, the qualities the made item has, and its
/// description.
fn made_lines(world: &World, number: u16) -> Vec<Line<'static>> {
    let craft = &world.content().crafts()[usize::from(number)];
    let of = match craft.material {
        CraftMaterial::FromUsed => ", of the material used",
        CraftMaterial::Own => "",
    };
    let made = made_name(world, &craft.makes, craft.count);
    let mut lines = vec![Line::raw(format!("Makes {made}{of}."))];
    if !craft.needs.is_empty() {
        lines.push(Line::raw(format!(
            "Needs a tool with {}.",
            levels_text(&craft.needs)
        )));
    }
    let here = world.craft_seconds(craft);
    if let Some(bench) = world.workbench()
        && here < craft.seconds
    {
        lines.push(Line::raw(format!(
            "At the {} it takes {}, not {}.",
            bench.name,
            duration(here),
            duration(craft.seconds)
        )));
    }
    let kind = world
        .item_type_index(&craft.makes)
        .and_then(|k| world.item_types().get(usize::from(k)));
    if let Some(kind) = kind {
        if !kind.qualities.is_empty() {
            lines.push(Line::raw(format!(
                "It has {}.",
                levels_text(&kind.qualities)
            )));
        }
        lines.push(Line::styled(
            kind.description.clone(),
            Style::new().fg(Color::Gray),
        ));
    }
    lines
}

/// Tool levels, like "CUT 1, SCREW 1".
fn levels_text(levels: &Levels) -> String {
    let each: Vec<String> = levels.iter().map(|(q, l)| format!("{q} {l}")).collect();
    each.join(", ")
}

/// "shiv", or "2 × rag": the name of the item type with id `id`, after
/// how many if more than one.
pub(crate) fn made_name(world: &World, id: &str, count: u32) -> String {
    let name = item_name(world, id);
    match count {
        1 => name,
        _ => format!("{count} × {name}"),
    }
}

/// A time in seconds as a person would say it: "45 s", "5 min", "1 min
/// 30 s".
fn duration(seconds: u32) -> String {
    match (seconds / 60, seconds % 60) {
        (0, s) => format!("{s} s"),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m} min {s} s"),
    }
}

/// The display name of the item type with id `id` ("scrap" → "metal
/// scrap"), or the id itself if there's no such type.
pub(crate) fn item_name(world: &World, id: &str) -> String {
    world
        .item_type_index(id)
        .and_then(|k| world.item_types().get(usize::from(k)))
        .map_or_else(|| id.to_string(), |t| t.name.clone())
}

/// The bottom panel in look mode: what's lying there, what the structure
/// is, then what it's made of, wrapped. Out of sight, only what's
/// remembered.
fn description(world: &World, at: Pos) -> Paragraph<'static> {
    let text = if world.is_visible(at) {
        seen_description(world, at)
    } else {
        remembered_description(world, at)
    };
    Paragraph::new(text)
        .wrap(Wrap { trim: true })
        .block(Block::bordered().title(" About "))
}

/// The About text for a tile in sight: what lies there, then what stands
/// there (furniture, or else the structure) and what that's made of.
fn seen_description(world: &World, at: Pos) -> String {
    let furniture = world.furniture_kind_at(at).map(|k| k.description.as_str());
    // A lamp or readout on a dead circuit says so (D66).
    let structure = world.structure_description(at);
    let standing = furniture.or(structure).unwrap_or("");
    let material = material_here(world, at)
        .map_or(String::new(), |m| format!("{}: {}", m.name, m.description));
    let items = items_here(world, at);
    let inside = inside_here(world, at);
    // What matters most comes first: the About panel has only a few
    // lines, so the network's budget goes before the cable's description.
    let budget = budget_here(world, at);
    let wiring = cable_here(world, at).map_or(String::new(), |(kind, state)| {
        format!(
            "Wiring: {} ({state}). {budget}{} ",
            kind.name, kind.description
        )
    });
    let charge = charge_here(world, at);
    let machine = machine_here(world, at);
    let condition = condition_here(world, at);
    format!("{items}{condition}{machine}{standing} {inside}{charge}{wiring}{material}")
}

/// For each thing at `at` that wears (D89), how worn it is: "Emergency
/// light: 64%. ", or once it's broken, what repairing it takes: "Power
/// cable: broken; repairing it takes 1 insulated cable. " First, since it's
/// what you'd come to look for. Nothing for anything new, or that doesn't
/// wear.
fn condition_here(world: &World, at: Pos) -> String {
    // As good as new isn't worth saying.
    let worn = world.wearing_at(at).into_iter();
    let worn = worn.filter(|&(_, c)| c < nighthawk_sim::CONDITION_FULL);
    let said = worn.filter_map(|(part, condition)| {
        let (kind, _) = world.part_kind(part)?;
        let name = capitalised(&text::part_name(world, kind));
        Some(match condition {
            0 => {
                let parts = world.repair_parts(part).into_iter();
                let named: Vec<String> = parts
                    .map(|(item, count)| {
                        let name = &world.item_types()[usize::from(item)].name;
                        format!("{count} {name}")
                    })
                    .collect();
                match named.is_empty() {
                    true => format!("{name}: broken. "),
                    false => {
                        format!("{name}: broken; repairing it takes {}. ", named.join(", "))
                    }
                }
            }
            c => format!("{name}: {}%. ", nighthawk_sim::percent(c)),
        })
    });
    said.collect()
}

/// For a furniture machine at `at`, like a heater: whether it has power,
/// first, since the About panel is short (D79). Nothing for anything else.
fn machine_here(world: &World, at: Pos) -> String {
    match world.furniture_powered(&world.power_grid(), at) {
        Some(true) => "It has power. ".into(),
        Some(false) => "It has no power. ".into(),
        None => String::new(),
    }
}

/// For a battery bank at `at`: "It holds 18 of 240 kJ. " Nothing for
/// anything else (D78).
fn charge_here(world: &World, at: Pos) -> String {
    let capacity = world.furniture_kind_at(at).map_or(0, |k| k.capacity_j());
    match (capacity, world.furniture_at(at)) {
        (1.., Some(piece)) => format!(
            "It holds {} of {} kJ. ",
            piece.stored_j / 1000,
            capacity / 1000
        ),
        _ => String::new(),
    }
}

/// For a tile whose cable is on a network: what the network supplies,
/// draws and stores. "Its network: 20 of 400 W used, 400 W supplied,
/// batteries 18 of 240 kJ. " (D78).
fn budget_here(world: &World, at: Pos) -> String {
    let grid = world.power_grid();
    let Some(budget) = world.network_budget(&grid, at) else {
        return String::new();
    };
    let batteries = match budget.capacity_j {
        0 => String::new(),
        capacity => format!(
            ", batteries {} of {} kJ",
            budget.stored_j / 1000,
            capacity / 1000
        ),
    };
    format!(
        "Its network: {} of {} W wanted has power, {} W supplied{batteries}. ",
        budget.used_w, budget.demand_w, budget.supply_w
    )
}

/// The kind of cable run through the tile at `at`, if any, and what it's
/// doing in a word: "live", "dead" (no power reaches it) or "cut" (it
/// carries nothing) (D76).
fn cable_here(world: &World, at: Pos) -> Option<(&CableType, &'static str)> {
    let kind = world.map().cable_at(at)?;
    let cable = world.content().cables().get(usize::from(kind))?;
    let state = match world.cable_state(&world.power_grid(), at)? {
        CableState::Live => "live",
        CableState::OnBatteries => "on batteries",
        CableState::Dead => "dead",
        CableState::Broken => "cut",
    };
    Some((cable, state))
}

/// For a container standing at `at`: "Inside: basic laser cutter
/// (Aluminium Alloy), hand lamp (Aluminium Alloy). ", or "It's empty. ".
/// Nothing for anything else.
fn inside_here(world: &World, at: Pos) -> String {
    let container = world.furniture_kind_at(at).is_some_and(|k| k.holds_ml > 0);
    let contents = world.furniture_at(at).map_or(&[][..], |p| &p.contents[..]);
    match (container, contents) {
        (false, _) => String::new(),
        (true, []) => "It's empty. ".into(),
        (true, items) => format!(
            "Inside: {}. ",
            counted_names(world, items.iter()).join(", ")
        ),
    }
}

/// The About text for a tile out of sight: the description of the
/// furniture or structure remembered there, or nothing.
fn remembered_description(world: &World, at: Pos) -> String {
    let Some(seen) = world.remembered(at) else {
        return String::new();
    };
    let furniture = seen
        .furniture
        .and_then(|k| world.content().furniture().get(usize::from(k)))
        .map(|f| f.description.as_str());
    let structure = world.structures().get(usize::from(seen.structure));
    // What a readout or lamp on a circuit says depends on the circuit
    // now, which you can't see from here (D66).
    if furniture.is_none()
        && let Some(s) = structure.filter(|s| s.unpowered_description.is_some())
    {
        return format!("The {}. You can't read it from here.", s.name);
    }
    let structure = structure.map(|s| s.description.as_str());
    furniture.or(structure).unwrap_or("").to_string()
}

/// "On the floor: basic laser cutter (Aluminium Alloy), 4 × scrap
/// (Steel). ", or nothing if the floor is bare. Identical items are
/// counted together, in the order they first appear.
fn items_here(world: &World, at: Pos) -> String {
    let names = counted_names(world, world.items_at(at));
    if names.is_empty() {
        return String::new();
    }
    format!("On the floor: {}. ", names.join(", "))
}

/// The names of `items`, with identical ones counted together in the
/// order they first appear: "basic laser cutter (Aluminium Alloy)",
/// "4 × scrap (Steel)".
///
/// `'a` is a lifetime: it says the items are borrowed from somewhere that
/// lives at least as long as the iterator does.
fn counted_names<'a>(world: &World, items: impl Iterator<Item = &'a Item>) -> Vec<String> {
    let mut counted: Vec<(ItemRef, usize)> = Vec::new();
    for item in items {
        match counted.iter_mut().find(|(id, _)| *id == item.id()) {
            Some((_, n)) => *n += 1,
            None => counted.push((item.id(), 1)),
        }
    }
    counted
        .iter()
        .map(|&(id, n)| match n {
            1 => text::item_name(world, id),
            _ => format!("{n} × {}", text::item_name(world, id)),
        })
        .collect()
}

/// One line of the inventory you can highlight: something you wear (by
/// its place in [`World::worn`]), or something in one of its pockets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvEntry {
    Worn(usize),
    Carried(ItemPath),
}

/// Every line of the inventory you can highlight, in screen order: each
/// thing you wear, then what's in its pockets. The app and the screen
/// both use it, so they always agree.
pub fn inventory_entries(world: &World) -> Vec<InvEntry> {
    let carried = world.carried();
    let mut entries = Vec::new();
    for worn in 0..world.worn().len() {
        entries.push(InvEntry::Worn(worn));
        let inside = carried.iter().filter(|(path, _)| path.worn == worn);
        entries.extend(inside.map(|&(path, _)| InvEntry::Carried(path)));
    }
    entries
}

/// Where the inventory opens: on the first thing you carry, since that's
/// what you usually want, or at the top if you carry nothing.
pub fn first_carried(world: &World) -> usize {
    let entries = inventory_entries(world);
    let first = entries
        .iter()
        .position(|e| matches!(e, InvEntry::Carried(_)));
    first.unwrap_or(0)
}

/// What the inventory screen shows, and which line is highlighted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventoryView {
    pub selected: usize,
    pub mode: InventoryMode,
}

/// The inventory's three faces (decision D62): the list, a closer look
/// at the highlighted thing (`e`), or choosing a pocket to move the
/// carried `item` to (`i`), with pocket number `chosen` of
/// [`pockets_to_move_to`] highlighted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryMode {
    List,
    Examine,
    Moving { item: ItemPath, chosen: usize },
}

/// The inventory screen in the map's place, `height` rows tall: the list,
/// scrolled to keep the highlight in view, or one of its other faces.
fn inventory_panel(world: &World, view: InventoryView, height: u16) -> Paragraph<'static> {
    let block = Block::bordered().title(" Inventory ");
    let entry = inventory_entries(world).get(view.selected).copied();
    match (view.mode, entry) {
        (InventoryMode::Examine, Some(entry)) => Paragraph::new(examine_lines(world, entry))
            .wrap(Wrap { trim: false })
            .block(block),
        (InventoryMode::Moving { item, chosen }, _) => {
            Paragraph::new(move_lines(world, item, chosen)).block(block)
        }
        _ => {
            let (lines, at) = inventory_lines(world, view.selected);
            // Scroll so the highlighted line, and a little below it, shows.
            let rows = usize::from(height.saturating_sub(2));
            let offset = (at + 3).saturating_sub(rows);
            let offset = u16::try_from(offset).unwrap_or(u16::MAX);
            Paragraph::new(lines).scroll((offset, 0)).block(block)
        }
    }
}

/// The inventory list: what you wear, each of its pockets with how full
/// it is, and what's in them, with the highlighted line in reverse. Also
/// returns which line that is, to scroll to.
fn inventory_lines(world: &World, selected: usize) -> (Vec<Line<'static>>, usize) {
    let ctx = world.item_context();
    let dim = Style::new().fg(Color::DarkGray);
    let reversed = |on: bool| {
        if on {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        }
    };
    let mut lines = Vec::new();
    // Which line each highlightable entry is on, in the same order as
    // `inventory_entries`, so the highlighted index finds its line.
    let mut entry_lines: Vec<usize> = Vec::new();
    for wearing in world.worn() {
        let name = text::item_name(world, wearing.id());
        let mass = kilograms(ctx.mass_g(wearing));
        let style = reversed(entry_lines.len() == selected);
        entry_lines.push(lines.len());
        lines.push(Line::styled(format!("Wearing {name}  {mass}"), style));
        let pocket_types = world.item_types()[usize::from(wearing.kind)].pockets();
        for (pocket, held) in pocket_types.iter().zip(&wearing.pockets) {
            lines.push(Line::styled(pocket_line(world, pocket, held), dim));
            for item in held {
                let chosen = entry_lines.len() == selected;
                entry_lines.push(lines.len());
                lines.push(carried_line(world, item, chosen));
                // Its charge on a line of its own, so long names still fit.
                let power = power_text(world, item);
                lines.extend(power.map(|p| Line::styled(format!("      {p}"), dim)));
            }
        }
    }
    let at = entry_lines.get(selected).copied().unwrap_or(0);
    let total: u64 = world.worn().iter().map(|w| ctx.mass_g(w)).sum();
    lines.extend([
        Line::raw(format!("Carrying {} in all", kilograms(total))),
        Line::raw(""),
        Line::styled("j/k choose   e examine and use   Esc close", dim),
        Line::styled("d drop   p put away   i move   W put on/take off", dim),
    ]);
    (lines, at)
}

/// A closer look at the inventory line `entry`: what it is, everything
/// about it, where it is, and the keys for what you can do with it.
fn examine_lines(world: &World, entry: InvEntry) -> Vec<Line<'static>> {
    let dim = Style::new().fg(Color::DarkGray);
    let (item, place) = match entry {
        InvEntry::Worn(i) => (&world.worn()[i], "You're wearing it.".to_string()),
        InvEntry::Carried(path) => {
            let in_pocket = world.carried().into_iter().find(|&(p, _)| p == path);
            let item = in_pocket.map_or(&world.worn()[path.worn], |(_, item)| item);
            let pocket = text::pocket_name(world, path.worn, path.pocket);
            (item, format!("In your {pocket}."))
        }
    };
    let kind = &world.item_types()[usize::from(item.kind)];
    let mut lines = vec![
        Line::raw(capitalised(&text::item_name(world, item.id()))),
        Line::styled(kind.description.clone(), dim),
        Line::raw(""),
    ];
    lines.extend(item_facts(world, item).into_iter().map(Line::raw));
    lines.extend([Line::raw(place), Line::raw("")]);
    let keys = action_keys(world, entry, item);
    lines.extend(keys.into_iter().map(|k| Line::styled(k, dim)));
    lines
}

/// Everything worth knowing about `item`, a sentence each: weight and
/// size, tool qualities, light, power and what wearing it gives.
fn item_facts(world: &World, item: &Item) -> Vec<String> {
    let ctx = world.item_context();
    let kind = &world.item_types()[usize::from(item.kind)];
    let (mass, volume) = (kilograms(ctx.mass_g(item)), litres(ctx.volume_ml(item)));
    let mut facts = vec![format!("It weighs {mass} and takes up {volume} L.")];
    if !kind.qualities.is_empty() {
        facts.push(format!("It has {}.", levels_text(&kind.qualities)));
    }
    if kind.light > 0 {
        facts.push(format!("It lights {} tiles around it.", kind.light));
    }
    let charge = power_text(world, item);
    if let Some(power) = &kind.power {
        let cell = charge.clone().unwrap_or_default();
        facts.push(format!(
            "It runs on a power cell, drawing {} W: {cell}.",
            power.watts
        ));
    }
    if kind.cell.is_some() {
        facts.push(format!(
            "A power cell, holding {}.",
            charge.unwrap_or_default()
        ));
    }
    facts.extend(air_fact(world, item));
    if let Some(canister) = &kind.canister {
        facts.push(format!(
            "An oxygen canister, holding {} of {} L.",
            litres(u64::from(item.o2_ml)),
            litres(u64::from(canister.capacity_ml))
        ));
    }
    if kind.canister.is_some() || kind.air().is_some() {
        facts.extend(refill_fact(world, kind.canister.is_some()));
    }
    facts.extend(kind.wear.as_ref().map(wear_fact));
    facts
}

/// Where a canister refills (D69): "Its canister refills beside a stasis
/// chamber." Only the kinds of furniture on this ship count. `None` if
/// nothing on this ship refills one.
fn refill_fact(world: &World, loose: bool) -> Option<String> {
    let on_ship = |kind: usize| {
        world
            .furniture()
            .iter()
            .any(|p| usize::from(p.kind) == kind)
    };
    let refillers: Vec<&str> = (world.content().furniture().iter().enumerate())
        .filter(|&(kind, k)| k.refills_ml_per_s > 0 && on_ship(kind))
        .map(|(_, k)| k.name.as_str())
        .collect();
    let (first, rest) = refillers.split_first()?;
    let names = rest
        .iter()
        .fold(a_or_an(first), |all, n| format!("{all} or {}", a_or_an(n)));
    Some(if loose {
        format!("Put it inside {names} to refill it.")
    } else {
        format!("Its canister refills beside {names} while you wear it, or inside with the suit.")
    })
}

/// What a sealed suit breathes from (D67): "Sealed, it breathes 36 ml of
/// oxygen a second from its canister: 6.2 of 8.0 L, 2:52 left." `None`
/// for anything else.
fn air_fact(world: &World, item: &Item) -> Option<String> {
    let kind = &world.item_types()[usize::from(item.kind)];
    let air = kind.air()?;
    let start = format!(
        "Sealed, it breathes {} ml of oxygen a second from its canister",
        air.ml_per_s
    );
    let Some(canister) = item.cell.as_deref() else {
        return Some(format!("{start}, but there's none in it."));
    };
    let full = world.item_types()[usize::from(canister.kind)]
        .canister
        .as_ref()
        .map_or(0, |c| c.capacity_ml);
    let left = canister.o2_ml / air.ml_per_s.max(1);
    Some(format!(
        "{start}: {} of {} L, {} left.",
        litres(u64::from(canister.o2_ml)),
        litres(u64::from(full)),
        text::minutes_seconds(left)
    ))
}

/// What wearing something gives: "Worn on the feet, with a boot sheath
/// of 0.2 L."
fn wear_fact(wear: &Wear) -> String {
    match wear.pockets.as_slice() {
        [] => format!("Worn on the {}.", wear.slot),
        [one] => format!(
            "Worn on the {}, with a {} of {} L.",
            wear.slot,
            one.name,
            litres(u64::from(one.volume_ml))
        ),
        many => format!("Worn on the {}, with {} pockets.", wear.slot, many.len()),
    }
}

/// The keys for what you can do with the inventory line `entry`, showing
/// only those that apply.
fn action_keys(world: &World, entry: InvEntry, item: &Item) -> Vec<String> {
    let kind = &world.item_types()[usize::from(item.kind)];
    let mut keys = Vec::new();
    match entry {
        InvEntry::Worn(_) => {
            keys.push("W take it off".to_string());
        }
        InvEntry::Carried(_) => {
            keys.push("d drop it   p put it in a locker   i move it".into());
            if kind.wear.is_some() {
                keys.push("W put it on".into());
            }
        }
    }
    if kind.power.is_some() {
        keys.push("r load a cell   u take the cell out".into());
    }
    if kind.air().is_some() {
        keys.push("r load a canister   u take it out".into());
    }
    if kind.light > 0 && kind.power.is_some() {
        keys.push("a switch it on or off".into());
    }
    keys.push("Esc back to the list".into());
    keys
}

/// Every pocket you could move the item at `from` to: all your pockets but
/// the one it's in, as (worn item, pocket) numbers.
pub fn pockets_to_move_to(world: &World, from: ItemPath) -> Vec<(usize, usize)> {
    let types = world.item_types();
    let all = world.worn().iter().enumerate().flat_map(|(w, wearing)| {
        let pockets = types[usize::from(wearing.kind)].pockets().len();
        (0..pockets).map(move |p| (w, p))
    });
    all.filter(|&place| place != (from.worn, from.pocket))
        .collect()
}

/// Choosing a pocket to move the item at `path` to, with number `chosen`
/// of [`pockets_to_move_to`] highlighted.
fn move_lines(world: &World, path: ItemPath, chosen: usize) -> Vec<Line<'static>> {
    let dim = Style::new().fg(Color::DarkGray);
    let in_pocket = world.carried().into_iter().find(|&(p, _)| p == path);
    let name = in_pocket.map_or_else(String::new, |(_, item)| text::item_name(world, item.id()));
    let mut lines = vec![Line::raw(format!("Move the {name} to:"))];
    let pockets = pockets_to_move_to(world, path);
    if pockets.is_empty() {
        lines.push(Line::styled("  You have no other pocket.", dim));
    }
    for (n, &(worn, pocket)) in pockets.iter().enumerate() {
        let wearing = &world.worn()[worn];
        // A heading for what the pockets below belong to, before its first.
        if n == 0 || pockets[n - 1].0 != worn {
            lines.push(Line::styled(text::item_name(world, wearing.id()), dim));
        }
        let pocket_type = &world.item_types()[usize::from(wearing.kind)].pockets()[pocket];
        let fill = pocket_line(world, pocket_type, &wearing.pockets[pocket]);
        let style = if n == chosen {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        };
        lines.push(Line::styled(fill, style));
    }
    lines.extend([
        Line::raw(""),
        Line::styled("j/k choose   Enter move it there   Esc cancel", dim),
    ]);
    lines
}

/// A pocket's heading: its name and how full it is, by volume and weight.
fn pocket_line(world: &World, pocket: &PocketType, held: &[Item]) -> String {
    let ctx = world.item_context();
    let volume: u64 = held.iter().map(|i| ctx.volume_ml(i)).sum();
    let mass: u64 = held.iter().map(|i| ctx.mass_g(i)).sum();
    let empty = if held.is_empty() { "  (empty)" } else { "" };
    format!(
        "  {}  {}/{} L  {}/{}{empty}",
        capitalised(&pocket.name),
        litres(volume),
        litres(u64::from(pocket.volume_ml)),
        kilograms(mass).trim_end_matches(" kg"),
        kilograms(u64::from(pocket.max_mass_g)),
    )
}

/// One carried item, highlighted in reverse if it's the chosen one.
fn carried_line(world: &World, item: &Item, chosen: bool) -> Line<'static> {
    let mass = kilograms(world.item_context().mass_g(item));
    let text = format!("    {}  {mass}", text::item_name(world, item.id()));
    let style = if chosen {
        Style::new().add_modifier(Modifier::REVERSED)
    } else {
        Style::new()
    };
    Line::styled(text, style)
}

/// What the inventory says about an item's power: a cell's charge ("180/300
/// kJ"); for something that runs on a cell, whether it's on and its cell's
/// charge ("on, cell 120/300 kJ"), or "no cell"; nothing for anything else.
fn power_text(world: &World, item: &Item) -> Option<String> {
    let kind = world.item_types().get(usize::from(item.kind))?;
    let charge = world
        .charge(item)
        .map(|(have, full)| format!("{}/{} kJ", have / 1000, full / 1000));
    if kind.cell.is_some() {
        return charge;
    }
    kind.power.as_ref()?;
    let on = if item.on { "on, " } else { "" };
    Some(charge.map_or_else(|| "no cell".into(), |c| format!("{on}cell {c}")))
}

/// Grams as kilograms with one decimal place, rounded: 785 → "0.8 kg".
fn kilograms(grams: u64) -> String {
    let tenths = (grams + 50) / 100;
    format!("{}.{} kg", tenths / 10, tenths % 10)
}

/// Millilitres as litres with one decimal place, rounded: 800 → "0.8".
fn litres(ml: u64) -> String {
    let tenths = (ml + 50) / 100;
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// The newest `lines` log entries, oldest at the top.
fn log(entries: &[String], lines: u16) -> Paragraph<'static> {
    let start = entries.len().saturating_sub(usize::from(lines));
    let text: Vec<Line> = entries[start..]
        .iter()
        .map(|e| Line::raw(e.clone()))
        .collect();
    Paragraph::new(text).block(Block::bordered().title(" Log "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nighthawk_sim::{Command, Dir, Gear, parse_map};

    /// A 7×5 room with the player in the middle, lit by an emergency
    /// light in the top wall.
    fn test_world() -> World {
        let rows = ["###E###", "#.....#", "#..@..#", "#.....#", "#######"];
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                 "legend": {{ "#": "bulkhead", ".": "deck_plating", "@": "deck_plating",
                             "E": "emergency_light" }},
                 "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        World::new(parse_map(&json, &content).unwrap(), 1)
    }

    /// Renders the map into an off-screen buffer and returns its rows as text.
    fn draw(world: &World, w: u16, h: u16) -> Vec<String> {
        let area = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        MapView {
            world,
            tiles: &Skin::shipped().tiles,
            overlay: None,
            cursor: None,
        }
        .render(area, &mut buf);
        (0..h)
            .map(|y| (0..w).map(|x| buf[(x, y)].symbol()).collect())
            .collect()
    }

    #[test]
    fn player_is_drawn_in_the_centre() {
        let world = test_world();
        let rows = draw(&world, 21, 11);
        assert_eq!(rows[5].chars().nth(10), Some('@'));
    }

    #[test]
    fn walls_floor_and_empty_space_use_their_glyphs() {
        let world = test_world();
        let rows = draw(&world, 21, 11);
        // Row 5 is the player's row: wall, floor, @, floor, wall, then off-map.
        assert_eq!(&rows[5][7..14], "#..@..#");
        assert_eq!(rows[5].chars().next(), Some(' '));
    }

    /// Renders the whole screen, as the game would, into a fake terminal.
    fn draw_screen(width: u16, height: u16, render: impl FnOnce(&mut Frame)) -> String {
        use ratatui::{Terminal, backend::TestBackend};
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(render).unwrap();
        let buf = terminal.backend().buffer();
        (0..height)
            .map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
            .collect()
    }

    fn game_screen(world: &World, log: &[String]) -> String {
        draw_screen(80, 24, |frame| {
            render_game(world, Skin::shipped(), log, View::default(), frame)
        })
    }

    fn title_screen(menu: &TitleMenu) -> String {
        draw_screen(80, 24, |frame| render_title(menu, frame))
    }

    #[test]
    fn whole_screen_shows_map_status_and_log() {
        let screen = game_screen(&test_world(), &["You wake in the stasis bay.".to_string()]);
        assert!(
            screen.contains(" Deck 0 "),
            "map panel is titled with the deck's name (a number when it has none)"
        );
        assert!(screen.contains("25 Nov 2631  08:42:00"));
        assert!(screen.contains("Breath 100%"));
        assert!(screen.contains("Warmth 100%"));
        assert!(screen.contains("Temp  20.0 °C"));
        assert!(screen.contains("Deck 0/1  Pos 3, 2"));
        assert!(screen.contains("Seed  1"));
        assert!(screen.contains("look V  use e  craft C"));
        assert!(screen.contains("build B") && screen.contains("help ?"));
        assert!(screen.contains("You wake in the stasis bay."));
    }

    #[test]
    fn log_panel_shows_the_newest_lines() {
        let log: Vec<String> = (0..20).map(|i| format!("entry {i}")).collect();
        let screen = game_screen(&test_world(), &log);
        assert!(screen.contains("entry 19"));
        assert!(!screen.contains("entry 0 "), "old lines scroll off");
    }

    #[test]
    fn title_shows_the_name_and_every_item() {
        let screen = title_screen(&TitleMenu::new(true));
        assert!(screen.contains("N I G H T H A W K"));
        assert!(screen.contains("New game"));
        assert!(
            screen.contains("> Continue <"),
            "Continue is highlighted when there's a save"
        );
        assert!(screen.contains("Quit"));
    }

    #[test]
    fn without_a_save_continue_is_greyed_out() {
        let screen = title_screen(&TitleMenu::new(false));
        assert!(screen.contains("Continue (no save)"));
        assert!(screen.contains("> New game <"));
    }

    #[test]
    fn choosing_new_game_over_a_save_warns_about_replacing_it() {
        let mut menu = TitleMenu::new(true);
        menu.up(); // Continue → New game
        assert!(title_screen(&menu).contains("replaces your save"));
        assert!(!title_screen(&TitleMenu::new(false)).contains("replaces your save"));
    }

    #[test]
    fn title_messages_are_shown() {
        let menu = TitleMenu::new(false).with_message(Some("Could not load: damaged".into()));
        assert!(title_screen(&menu).contains("Could not load: damaged"));
    }

    #[test]
    fn long_title_messages_wrap_instead_of_being_cut_off() {
        let message = "Could not load: /home/someone/.local/share/nighthawk/save.json: \
                       save file is damaged: key must be a string at line 1 column 3";
        let menu = TitleMenu::new(true).with_message(Some(message.into()));
        // Join the screen's rows back up and squash the spaces, then the
        // whole message must be there, end to end.
        let squashed: String = title_screen(&menu).split_whitespace().collect();
        let expected: String = message.split_whitespace().collect();
        let inside: String = squashed.replace('│', "");
        assert!(
            inside.contains(&expected),
            "message was cut off:\n{}",
            title_screen(&menu)
        );
    }

    #[test]
    fn the_title_fits_an_80_by_24_terminal_and_shrinks_below_it() {
        // 80×24 is the minimum supported size; smaller must not panic.
        assert!(title_screen(&TitleMenu::new(true)).contains("Continue"));
        let tiny = draw_screen(20, 6, |frame| render_title(&TitleMenu::new(true), frame));
        assert_eq!(tiny.lines().count(), 6);
    }

    #[test]
    fn render_draws_whichever_screen_the_app_is_on() {
        let map = crate::content::load_start_map(Some("aft_ring")).unwrap();
        let on_title = crate::app::App::new(map.clone(), Skin::shipped().clone(), None, None, || 1);
        assert!(draw_screen(80, 24, |f| render(&on_title, f)).contains("N I G H T H A W K"));
        let playing = crate::app::App::new(map, Skin::shipped().clone(), None, Some(5), || 1);
        assert!(draw_screen(80, 24, |f| render(&playing, f)).contains("Seed  5"));
    }

    #[test]
    fn every_structure_on_the_real_map_draws_its_own_glyph() {
        // As it looks in sight, wherever it is (most of it is out of sight
        // from the start).
        let world = real_world();
        let glyph = |x, y, z| {
            let pos = Pos::new(x, y, z);
            match world.map().get(pos) {
                Some(tile) => structure_glyph(&world, &Skin::shipped().tiles, pos, tile).0,
                None => glyph_at(&world, pos, None).0,
            }
        };
        assert_eq!(glyph(5, 7, 0), ".", "deck plating");
        assert_eq!(glyph(0, 7, 0), "#", "hull plating");
        assert_eq!(glyph(33, 2, 0), ">", "ladder up");
        assert_eq!(glyph(33, 2, 1), "<", "ladder down");
        assert_eq!(glyph(11, 4, 1), "+", "a shut door");
        assert_eq!(glyph(6, 7, 0), "+", "the side room's door");
        assert_eq!(glyph(23, 0, 1), "x", "the crack");
        assert_eq!(glyph(11, 13, 1), "X", "the breach");
        assert_eq!(glyph(15, 6, 0), "¤", "an emergency light");
        assert_eq!(glyph(-5, 0, 0), " ", "off the map");
    }

    #[test]
    fn an_open_door_draws_its_open_glyph_and_a_jammed_one_stays_shut() {
        let mut world = real_world();
        // Up the ladder and along to the cabin door at (22, 4) on deck 1,
        // which opens as you walk into it.
        use nighthawk_sim::Command::{Climb, Move};
        let route = std::iter::repeat_n(Move(Dir::North), 5)
            .chain(std::iter::repeat_n(Move(Dir::East), 23))
            .chain([Climb(nighthawk_sim::Vertical::Up)])
            .chain(std::iter::repeat_n(Move(Dir::South), 3))
            .chain(std::iter::repeat_n(Move(Dir::West), 11))
            .chain([Move(Dir::North)]);
        for command in route {
            world.apply(command);
        }
        assert_eq!(world.player(), Pos::new(22, 5, 1));
        assert_eq!(glyph_at(&world, Pos::new(22, 4, 1), None).0, "'");
        // Along to the jammed one at (11, 4): walking into it does nothing.
        for command in std::iter::repeat_n(Move(Dir::West), 11).chain([Move(Dir::North)]) {
            world.apply(command);
        }
        assert_eq!(world.player(), Pos::new(11, 5, 1));
        assert_eq!(glyph_at(&world, Pos::new(11, 4, 1), None).0, "+");
        let lines = look_texts(&world, Pos::new(11, 4, 1));
        assert_eq!(lines[2], "Jammed door");
    }

    #[test]
    fn tiles_never_seen_are_blank_and_remembered_ones_are_dim() {
        let mut world = real_world();
        let (inside, hull) = (Pos::new(5, 7, 0), Pos::new(0, 7, 0));
        assert_eq!(glyph_at(&world, inside, None), (" ".into(), Style::new()));
        // Walk to the side room's door, open it, step into the doorway to
        // peer into the dark, then step back and shut it.
        for _ in 0..3 {
            world.apply(Command::Move(Dir::West));
        }
        world.apply(Command::Move(Dir::West)); // opens it
        world.apply(Command::Move(Dir::West)); // into the doorway
        let floor = Style::new().fg(Color::DarkGray);
        assert_eq!(glyph_at(&world, inside, None), (".".into(), floor));
        world.apply(Command::Move(Dir::East));
        world.apply(Command::Interact {
            at: Pos::new(6, 7, 0),
            action: number(&world, "close"),
        });
        assert_eq!(glyph_at(&world, inside, None), (".".into(), REMEMBERED));
        assert_eq!(
            glyph_at(&world, hull, None),
            (" ".into(), Style::new()),
            "too dark in there to see the far wall"
        );
        let overlaid = glyph_at(&world, inside, Some(Overlay::Air));
        assert_eq!(
            overlaid.1, REMEMBERED,
            "overlays only shade what's in sight"
        );
    }

    /// The real world, after climbing to the crew deck: everything on the
    /// stasis deck is out of sight, but remembered.
    fn upstairs_world() -> World {
        let mut world = real_world();
        use nighthawk_sim::Command::{Climb, Move};
        let route = std::iter::repeat_n(Move(Dir::North), 5)
            .chain(std::iter::repeat_n(Move(Dir::East), 23))
            .chain([Climb(nighthawk_sim::Vertical::Up)]);
        for command in route {
            world.apply(command);
        }
        assert_eq!(world.player().z, 1);
        world
    }

    #[test]
    fn furniture_draws_on_every_tile_it_covers_and_look_mode_names_it() {
        let world = real_world();
        // Your own chamber: green, for its status light.
        let chamber = Pos::new(11, 6, 0);
        let green = Style::new().fg(Color::Green);
        assert_eq!(glyph_at(&world, chamber, None), ("0".into(), green));
        assert_eq!(glyph_at(&world, Pos::new(12, 6, 0), None).0, "0");
        assert_eq!(
            glyph_at(&world, chamber, Some(Overlay::Air)).0,
            "0",
            "overlays shade the floor around it, not it"
        );
        let lines = look_texts(&world, chamber);
        assert_eq!(
            (lines[2].as_str(), lines[3].as_str()),
            ("Stasis chamber", "Steel")
        );
        assert!(seen_description(&world, chamber).starts_with("Your own: the pod you woke in"));
        let options = interact_texts(&world, chamber);
        assert_eq!(options[1], "Stasis chamber");
        let locker = Pos::new(7, 4, 0);
        assert_eq!(
            glyph_at(&world, locker, None),
            ("{".into(), Style::new().fg(Color::Gray))
        );
    }

    #[test]
    fn look_mode_says_what_is_inside_a_container() {
        let mut world = real_world();
        let locker = Pos::new(7, 4, 0);
        let about = seen_description(&world, locker);
        assert!(
            about.contains(
                "Inside: basic laser cutter (Aluminium Alloy), hand lamp (Aluminium Alloy), \
                 screwdriver (Steel). Steel:"
            ),
            "{about}"
        );
        world.apply(Command::Move(Dir::NorthWest));
        world.apply(Command::Move(Dir::NorthWest));
        world.apply(Command::Interact {
            at: locker,
            action: number(&world, "take_out"),
        });
        assert!(seen_description(&world, locker).contains("It's empty. "));
        assert_eq!(
            inside_here(&world, Pos::new(11, 6, 0)),
            "It's empty. ",
            "your own chamber holds what it charges"
        );
        assert_eq!(
            inside_here(&world, Pos::new(13, 1, 0)),
            "",
            "the others hold nothing"
        );
        let options = interact_texts(&world, Pos::new(12, 6, 0));
        assert_eq!(options[1], "Stasis chamber");
    }

    #[test]
    fn remembered_furniture_is_drawn_and_described_from_memory() {
        let world = upstairs_world();
        let chamber = Pos::new(11, 6, 0);
        assert_eq!(glyph_at(&world, chamber, None), ("0".into(), REMEMBERED));
        assert_eq!(look_texts(&world, chamber)[2], "Stasis chamber");
        assert!(remembered_description(&world, chamber).starts_with("Your own: the pod"));
    }

    #[test]
    fn remembered_items_show_where_they_were_last_seen() {
        let world = upstairs_world();
        let scraps = Pos::new(9, 9, 0);
        let kind = world.items_at(scraps).next().unwrap().kind;
        let glyph = Skin::shipped()
            .tiles
            .item(&world.item_types()[usize::from(kind)].id);
        assert_eq!(glyph_at(&world, scraps, None), (glyph.into(), REMEMBERED));
        let lines = look_texts(&world, scraps);
        let name = &world.item_types()[usize::from(kind)].name;
        assert_eq!(lines[2], "Deck plating");
        assert_eq!(lines[3], "Last seen here:");
        assert_eq!(lines[4], capitalised(name));
        assert!(lines.contains(&"Out of sight:".to_string()));
        assert!(
            !lines.iter().any(|l| l.starts_with("Air")),
            "no air readings"
        );
    }

    #[test]
    fn looking_out_of_sight_shows_only_memory() {
        let world = upstairs_world();
        let hull = Pos::new(10, 0, 0);
        let lines = look_texts(&world, hull);
        assert_eq!(lines[2], "Hull plating");
        assert!(
            !lines.contains(&"Nanocarbon Alloy".to_string()),
            "{lines:?}"
        );
        let about = |at| {
            let area = Rect::new(0, 0, 60, 5);
            let mut buf = Buffer::empty(area);
            description(&world, at).render(area, &mut buf);
            (0..5)
                .map(|y| (0..60).map(|x| buf[(x, y)].symbol()).collect::<String>())
                .collect::<String>()
        };
        assert!(about(hull).contains("The outer hull."));
        assert!(!about(hull).contains("Nanocarbon"));
        let never = Pos::new(5, 7, 0);
        assert_eq!(look_texts(&world, never)[2], "You haven't seen this.");
        assert!(!about(never).contains('.'), "nothing to say");
    }

    #[test]
    fn tiles_are_coloured_by_their_properties() {
        let solid = Tile::default();
        let floor = Tile {
            walkable: true,
            ..solid
        };
        let ladder = Tile {
            climb: Some(nighthawk_sim::Vertical::Up),
            ..floor
        };
        let crack = Tile {
            leak_cm2: 4,
            ..solid
        };
        let breach = Tile {
            leak_cm2: 400,
            ..solid
        };
        assert_eq!(tile_style(floor).fg, Some(Color::DarkGray));
        assert_eq!(tile_style(solid).fg, Some(Color::Gray));
        assert_eq!(tile_style(ladder).fg, Some(Color::Cyan));
        assert!(tile_style(ladder).add_modifier.contains(Modifier::BOLD));
        assert_eq!(tile_style(crack).fg, Some(Color::Red));
        assert!(!tile_style(crack).add_modifier.contains(Modifier::BOLD));
        assert!(tile_style(breach).add_modifier.contains(Modifier::BOLD));
        assert_eq!(solid_or_open(floor), "Open space");
        assert_eq!(solid_or_open(solid), "Something solid");
    }

    #[test]
    fn doors_keep_their_light_red_through_their_colour() {
        // The real side-room door: solid, coloured light red in the data.
        let world = real_world();
        let (glyph, style) = glyph_at(&world, Pos::new(6, 7, 0), None);
        assert_eq!(glyph, "+");
        assert_eq!(style.fg, Some(Color::LightRed));
    }

    #[test]
    fn the_real_map_shows_its_ladder_and_deck_name() {
        let map = crate::content::load_start_map(Some("aft_ring")).unwrap();
        let mut world = World::new(map, 1);
        // Walk to the ladder at (27, 2) and look at the screen there.
        for _ in 0..5 {
            world.apply(nighthawk_sim::Command::Move(Dir::North));
        }
        for _ in 0..22 {
            world.apply(nighthawk_sim::Command::Move(Dir::East));
        }
        let screen = game_screen(&world, &[]);
        assert!(
            screen.contains(" Stasis bay "),
            "deck name is the panel title"
        );
        assert!(
            screen.contains("@>"),
            "the ladder up is right of the player"
        );
        assert!(screen.contains("Deck 0/2  Pos 32, 2"));
    }

    // --- Air ------------------------------------------------------------------

    #[test]
    fn pressures_and_shares_are_formatted_with_one_decimal() {
        assert_eq!(kilopascals(101_325), "101.3");
        assert_eq!(kilopascals(60_795), "60.8");
        assert_eq!(kilopascals(49), "0.0");
        assert_eq!(kilopascals(50), "0.1");
        assert_eq!(percent(210), "21.0%");
        assert_eq!(percent(1000), "100.0%");
        assert_eq!(percent(4), "0.4%");
    }

    fn texts(lines: [Line<'static>; 3]) -> Vec<String> {
        lines.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn the_sidebar_reads_out_the_air() {
        assert_eq!(
            texts(air_lines(Mix::STANDARD)),
            vec!["Air   101.3 kPa", "O2 21.0%  N2 79.0%", "CO2 0.0%"]
        );
        assert_eq!(texts(air_lines(Mix::VACUUM))[0], "Air   vacuum");
    }

    #[test]
    fn the_overlay_shades_floor_by_pressure() {
        let shade = |percent| air_glyph(Mix::STANDARD.scaled(percent), false).0;
        assert_eq!(shade(100), "█");
        assert_eq!(shade(150), "█", "over-pressure is still full");
        assert_eq!(shade(70), "▓");
        assert_eq!(shade(50), "▒");
        assert_eq!(shade(20), "░");
        assert_eq!(shade(5), ".");
        assert_eq!(shade(0), ".");
    }

    #[test]
    fn the_breath_gauge_shows_percent_blocks_and_colour() {
        let line = |b| {
            let l = meter_line("Breath", b, BREATH_FULL);
            (l.to_string(), l.style.fg)
        };
        assert_eq!(line(1000), ("Breath 100% █████".into(), Some(Color::Green)));
        assert_eq!(line(750), ("Breath  75% ████░".into(), Some(Color::Green)));
        assert_eq!(line(500), ("Breath  50% ███░░".into(), Some(Color::Yellow)));
        assert_eq!(line(100), ("Breath  10% █░░░░".into(), Some(Color::Red)));
        assert_eq!(
            line(5),
            ("Breath   0% █░░░░".into(), Some(Color::Red)),
            "a sliver still shows"
        );
        assert_eq!(line(0), ("Breath   0% ░░░░░".into(), Some(Color::Red)));
    }

    #[test]
    fn the_warmth_gauge_counts_in_millionths() {
        let line = |w| meter_line("Warmth", w, WARMTH_FULL).to_string();
        assert_eq!(line(WARMTH_FULL), "Warmth 100% █████");
        assert_eq!(line(499_999), "Warmth  49% ███░░");
        assert_eq!(line(1), "Warmth   0% █░░░░");
    }

    // --- Heat -----------------------------------------------------------------

    #[test]
    fn temperatures_show_in_celsius_with_one_decimal() {
        assert_eq!(celsius(celsius_to_mk(20)), "20.0 °C");
        assert_eq!(celsius(celsius_to_mk(-20)), "-20.0 °C");
        assert_eq!(celsius(celsius_to_mk(0) - 450), "-0.5 °C");
        assert_eq!(celsius(celsius_to_mk(0) + 40), "0.0 °C");
    }

    #[test]
    fn the_sidebar_reads_out_the_temperature_in_the_overlay_colour() {
        let warm = temperature_line(Some(celsius_to_mk(20)));
        assert_eq!(warm.to_string(), "Temp  20.0 °C");
        assert_eq!(warm.style.fg, Some(Color::Green));
        let cold = temperature_line(Some(celsius_to_mk(-5)));
        assert_eq!(cold.style.fg, Some(Color::LightBlue));
        assert_eq!(temperature_line(None).to_string(), "Temp  --");
    }

    #[test]
    fn the_heat_overlay_gets_denser_the_further_from_comfortable() {
        let band = |c| {
            let (glyph, style) = heat_glyph(Some(celsius_to_mk(c)));
            (glyph, style.fg.unwrap())
        };
        assert_eq!(band(-60), ("█", Color::Blue));
        assert_eq!(band(-16), ("█", Color::Blue));
        assert_eq!(band(-15), ("▓", Color::LightBlue), "-15 is the edge");
        assert_eq!(band(-1), ("▓", Color::LightBlue));
        assert_eq!(band(5), ("▒", Color::Cyan));
        assert_eq!(band(20), ("░", Color::Green));
        assert_eq!(band(30), ("█", Color::Red), "30 is hot");
        assert_eq!(heat_glyph(None).0, ".", "vacuum has no temperature");
    }

    #[test]
    fn the_heat_overlay_shows_the_cold_crew_deck_and_is_labelled() {
        let map = crate::content::load_start_map(Some("aft_ring")).unwrap();
        let mut world = World::new(map, 1);
        let heat = View {
            overlay: Some(Overlay::Heat),
            cursor: None,
            inventory: None,
            crafting: None,
            building: None,
            wearing: None,
            hauling: None,
            character: false,
            choosing: None,
            blackout: 0,
            help: None,
        };
        let bay = draw_screen(80, 24, |f| {
            render_game(&world, Skin::shipped(), &[], heat, f)
        });
        assert!(bay.contains("[heat overlay]"));
        assert!(bay.contains("░░░"), "the stasis bay is comfortable, just");
        // Walls keep their own look, coloured by their own temperature.
        let wall = Pos::new(10, 0, 0);
        let skin = Skin::shipped();
        let shading = Shading {
            overlay: Some(Overlay::Heat),
            survey: &world.map().survey(),
            tiles: &skin.tiles,
            grid: None,
        };
        let tile = world.map().get(wall).unwrap();
        let (glyph, style) = visible_glyph(&world, wall, tile, &shading);
        assert_eq!(glyph, standing_glyph(&world, &skin.tiles, wall, tile).0);
        let warmth = heat_glyph(world.map().solid_temperature(wall)).1;
        assert_eq!(style, warmth);

        use nighthawk_sim::Command::{Climb, Move};
        let route = std::iter::repeat_n(Move(Dir::North), 5)
            .chain(std::iter::repeat_n(Move(Dir::East), 23))
            .chain([Climb(nighthawk_sim::Vertical::Up)]);
        for command in route {
            world.apply(command);
        }
        let upstairs = draw_screen(80, 24, |f| {
            render_game(&world, Skin::shipped(), &[], heat, f)
        });
        assert!(
            upstairs.contains("▓▓▓"),
            "the corridor is cold:\n{upstairs}"
        );
        assert!(
            upstairs.contains("███"),
            "the shut cabins are freezing:\n{upstairs}"
        );
    }

    #[test]
    fn the_sidebar_fits_a_minimum_terminal() {
        // 80×24 leaves 24 - 6 (log) - 2 (borders) = 16 lines.
        let lines = sidebar_lines(&test_world(), Skin::shipped());
        assert!(lines.len() <= 16, "{} lines", lines.len());
        for line in &lines {
            assert!(
                line.width() <= usize::from(SIDEBAR_WIDTH - 2),
                "too wide: {line}"
            );
        }
    }

    fn air() -> View {
        View {
            overlay: Some(Overlay::Air),
            cursor: None,
            inventory: None,
            crafting: None,
            building: None,
            wearing: None,
            hauling: None,
            character: false,
            choosing: None,
            blackout: 0,
            help: None,
        }
    }

    /// A little airlock on the real content, lit by two emergency lights:
    /// a bay, an airlock door, a one-tile lock where you stand, another
    /// airlock door, and a passage with a hull breach at its end.
    fn airlock_world() -> World {
        airlock_world_with(["HHHEHHEHH", "H..A@B..X", "HHHHHHHHH"])
    }

    /// The same, drawn by `rows`.
    fn airlock_world_with(rows: [&str; 3]) -> World {
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                 "legend": {{ "H": "hull_plating", ".": "deck_plating", "@": "deck_plating",
                             "A": "airlock_door", "B": "airlock_door", "X": "hull_breach",
                             "E": "emergency_light" }},
                 "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        World::new(parse_map(&json, &content).unwrap(), 1)
    }

    #[test]
    fn the_interact_menu_says_an_airlock_door_will_cycle_the_other_first() {
        // A bay of five tiles: more than an airlock door may open a
        // breach onto.
        let rows = ["HHHHHHEHHEHH", "H.....A@B..X", "HHHHHHHHHHHH"];
        let mut world = airlock_world_with(rows);
        let (inner, outer) = (Pos::new(6, 1, 0), Pos::new(8, 1, 0));
        let open = number(&world, "open");
        world.apply(Command::Interact {
            at: inner,
            action: open,
        });
        let lines = interact_texts(&world, outer);
        assert!(
            lines.contains(&"   shuts the other door first".to_string()),
            "{lines:?}"
        );
        let shut = interact_texts(&airlock_world_with(rows), outer);
        assert!(!shut.contains(&"   shuts the other door first".to_string()));
    }

    #[test]
    fn an_airlock_doors_gauges_read_the_air_on_each_side() {
        let mut world = airlock_world();
        let outer = Pos::new(5, 1, 0);
        let texts = |world: &World| -> Vec<String> {
            look_lines(world, &Skin::shipped().tiles, outer)
                .iter()
                .map(ToString::to_string)
                .collect()
        };
        let before = texts(&world);
        assert!(before.contains(&"W 101.3 kPa".to_string()), "{before:?}");
        assert!(
            before.contains(&"E 101.3 kPa venting".to_string()),
            "{before:?}"
        );
        world.apply(Command::Wait);
        assert!(texts(&world).contains(&"E   0.0 kPa venting".to_string()));
        let passage = look_lines(&world, &Skin::shipped().tiles, Pos::new(6, 1, 0));
        let said: Vec<String> = passage.iter().map(ToString::to_string).collect();
        assert!(said.contains(&"Venting 0.0 kPa".to_string()), "{said:?}");
        look_panel_fits(&world);
    }

    #[test]
    fn the_air_overlay_draws_a_venting_space_in_red() {
        let world = airlock_world();
        let shade = |x| glyph_at(&world, Pos::new(x, 1, 0), Some(Overlay::Air));
        assert_eq!(
            shade(6),
            ("█".into(), Style::new().fg(Color::Red)),
            "venting"
        );
        assert_eq!(
            shade(1),
            ("█".into(), Style::new().fg(Color::Cyan)),
            "the bay"
        );
        let (_, sealed_vacuum) = air_glyph(Mix::VACUUM, false);
        let (_, open_vacuum) = air_glyph(Mix::VACUUM, true);
        assert_eq!(sealed_vacuum.fg, Some(Color::Gray));
        assert_eq!(open_vacuum.fg, Some(Color::Red));
    }

    #[test]
    fn the_air_overlay_shows_thin_air_upstairs_and_is_labelled() {
        let mut world = with_the_gear();
        let full = draw_screen(80, 24, |f| {
            render_game(&world, Skin::shipped(), &[], air(), f)
        });
        assert!(full.contains("[air overlay, red: venting]"));
        assert!(full.contains("███"), "the stasis bay is at full pressure");

        // Climb to the crew deck, which starts at 60% pressure.
        use nighthawk_sim::Command::{Climb, Move};
        // The corridor soon fills from the shaft, so go along it and open
        // a cabin door to look in by the lamp's light.
        let route = std::iter::repeat_n(Move(Dir::North), 3)
            .chain(std::iter::repeat_n(Move(Dir::East), 25))
            .chain([Climb(nighthawk_sim::Vertical::Up)])
            .chain(std::iter::repeat_n(Move(Dir::South), 3))
            .chain(std::iter::repeat_n(Move(Dir::West), 11))
            .chain([Move(Dir::North)]);
        for command in route {
            world.apply(command);
        }
        let upstairs = draw_screen(80, 24, |f| {
            render_game(&world, Skin::shipped(), &[], air(), f)
        });
        assert!(upstairs.contains("▒▒▒"), "thin air upstairs:\n{upstairs}");
        let plain = draw_screen(80, 24, |f| {
            render_game(&world, Skin::shipped(), &[], View::default(), f)
        });
        assert!(!plain.contains("▒") && !plain.contains("[air overlay]"));
    }

    #[test]
    fn view_follows_the_player() {
        let mut world = test_world();
        let before = draw(&world, 21, 11);
        world.apply(Command::Move(Dir::East));
        let after = draw(&world, 21, 11);
        // The @ stays centred, so the room scrolls instead.
        assert_eq!(after[5].chars().nth(10), Some('@'));
        assert_ne!(before, after);
    }

    // --- Look mode and materials -----------------------------------------------

    fn real_world() -> World {
        World::new(crate::content::load_start_map(Some("aft_ring")).unwrap(), 1)
    }

    /// The real world, after taking the gear (the cutter and the lamp)
    /// out of the gear locker at (7, 4): the player stands beside it at
    /// (8, 5), with light to see by anywhere.
    fn with_the_gear() -> World {
        let mut world = real_world();
        world.apply(Command::Move(Dir::NorthWest));
        world.apply(Command::Move(Dir::NorthWest));
        world.apply(Command::Interact {
            at: Pos::new(7, 4, 0),
            action: number(&world, "take_out"),
        });
        let lamp = world.item_type_index("hand_lamp").unwrap();
        let (path, _) = world
            .carried()
            .into_iter()
            .find(|(_, item)| item.kind == lamp)
            .unwrap();
        world.apply(Command::Power {
            item: Gear::Carried(path),
            act: nighthawk_sim::PowerAct::Switch,
        });
        world
    }

    fn look_texts(world: &World, at: Pos) -> Vec<String> {
        look_lines(world, &Skin::shipped().tiles, at)
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn looking_at_the_hull_shows_its_material_and_laser_level() {
        let world = real_world();
        let lines = look_texts(&world, Pos::new(10, 0, 0));
        assert_eq!(lines[0], "Look  10, 0  deck 0");
        assert_eq!(lines[2], "Hull plating");
        assert_eq!(lines[3], "Nanocarbon Alloy");
        assert!(lines.contains(&"Cut by   LASER 5".to_string()));
        assert!(lines.contains(&"Solid: no air".to_string()));
        // No air, but the hull itself has a temperature (D96): the ship's.
        let temp = lines.iter().find(|l| l.starts_with("Temp")).unwrap();
        assert!(temp.ends_with(" °C"), "{temp}");
    }

    #[test]
    fn looking_at_your_own_tile_shows_the_air_and_says_you_are_here() {
        let world = real_world();
        let lines = look_texts(&world, world.player());
        assert_eq!(lines[1], "You are here.");
        assert_eq!(lines[2], "Deck plating");
        assert_eq!(lines[3], "Steel");
        assert!(lines.contains(&"Air   101.3 kPa".to_string()));
        assert!(lines.contains(&"Temp  14.0 °C".to_string()));
    }

    #[test]
    fn the_look_panel_fits_a_minimum_terminal_wherever_it_points() {
        // From the start, most tiles are unseen; from upstairs, all of
        // the stasis deck is remembered.
        for world in [real_world(), upstairs_world()] {
            look_panel_fits(&world);
        }
    }

    fn look_panel_fits(world: &World) {
        for at in world.map().positions() {
            let lines = look_lines(world, &Skin::shipped().tiles, at);
            assert!(lines.len() <= 16, "{at:?}: {} lines", lines.len());
            for line in &lines {
                assert!(line.width() <= usize::from(SIDEBAR_WIDTH - 2), "{line}");
            }
        }
    }

    #[test]
    fn a_material_nothing_can_cut_says_so() {
        let world = real_world();
        let steel = world.materials().iter().find(|m| m.id == "steel").unwrap();
        let mut material = steel.clone();
        assert_eq!(worked_by(&material, "cut"), "LASER 2");
        let aluminium = world.materials().iter().find(|m| m.id == "aluminium_alloy");
        assert_eq!(
            worked_by(aluminium.unwrap(), "cut"),
            "LASER 1/SAW 2",
            "either will do"
        );
        material.worked_by.clear();
        assert_eq!(worked_by(&material, "cut"), "nothing");
        let texts: Vec<String> = material_lines(&world, &Skin::shipped().tiles, &material)
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(texts.last().map(String::as_str), Some("Cut by   nothing"));
    }

    /// The number of the shipped action with this id.
    fn number(world: &World, id: &str) -> u16 {
        world.content().action_index(id).unwrap()
    }

    #[test]
    fn the_look_screen_is_labelled_and_shows_the_description() {
        let world = real_world();
        let view = View {
            overlay: None,
            cursor: Some(Cursor {
                at: Pos::new(10, 0, 0),
                mode: CursorMode::Look,
            }),
            inventory: None,
            crafting: None,
            building: None,
            wearing: None,
            hauling: None,
            character: false,
            choosing: None,
            blackout: 0,
            help: None,
        };
        let screen = draw_screen(80, 24, |f| {
            render_game(&world, Skin::shipped(), &[], view, f)
        });
        assert!(screen.contains("[looking]"));
        assert!(screen.contains(" About "));
        assert!(screen.contains("The outer hull."), "the structure");
        assert!(
            screen.contains("Nanocarbon Alloy: Layered carbon"),
            "and its material"
        );
        assert!(!screen.contains(" Status "), "the look panel replaces it");
    }

    #[test]
    fn the_cursor_is_highlighted_and_the_view_centres_on_it() {
        let world = real_world();
        let at = Pos::new(7, 1, 0);
        let area = Rect::new(0, 0, 21, 11);
        let mut buf = Buffer::empty(area);
        let view = MapView {
            world: &world,
            tiles: &Skin::shipped().tiles,
            overlay: None,
            cursor: Some(at),
        };
        view.render(area, &mut buf);
        let centre = &buf[(10, 5)];
        assert_eq!(centre.symbol(), ".");
        assert!(centre.modifier.contains(Modifier::REVERSED));
        assert!(!buf[(9, 5)].modifier.contains(Modifier::REVERSED));
    }

    #[test]
    fn a_lamp_on_a_dead_circuit_is_dark_grey_and_the_readout_shows_the_fault() {
        let world = real_world();
        let lamp = Pos::new(33, 10, 0);
        assert!(world.is_unpowered(lamp));
        let (glyph, style) = structure_glyph(
            &world,
            &Skin::shipped().tiles,
            lamp,
            world.map().get(lamp).unwrap(),
        );
        assert_eq!((glyph.as_str(), style.fg), ("¤", Some(Color::DarkGray)));
        let readout = seen_description(&world, Pos::new(15, 5, 0));
        assert!(readout.contains("MAIN FUSE BLOWN"), "{readout}");
    }

    /// You, wearing the jumpsuit and the rescue suit (its canister full),
    /// in a lit room with no air on the real content (D67).
    fn suited() -> World {
        // A stasis chamber (P) in the far corner, out of reach, refills
        // canisters: the hints name it.
        let rows = [
            "HHHHEHHHH",
            "HPP.....H",
            "H.......H",
            "H.....@.H",
            "HHHHHHHHH",
        ];
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                 "player_wears": [ {{ "item": "jumpsuit" }},
                                   {{ "item": "rescue_suit", "charge_percent": 100 }} ],
                 "legend": {{ "H": "hull_plating", ".": "deck_plating", "@": "deck_plating",
                             "E": "emergency_light",
                             "P": {{ "structure": "deck_plating", "furniture": "your_stasis_chamber" }} }},
                 "decks": [ {{ "rows": {rows:?}, "pressure": 0 }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        World::new(parse_map(&json, &content).unwrap(), 1)
    }

    #[test]
    fn the_sidebar_counts_down_the_suit_air_and_says_when_there_is_no_canister() {
        let mut world = suited();
        let suit_line = |world: &World| sidebar_lines(world, Skin::shipped())[2].to_string();
        assert_eq!(suit_line(&world), "Suit   3:42 █████", "8 L at 36 ml/s");
        world.apply(Command::Wait);
        assert_eq!(suit_line(&world), "Suit   3:37 █████");
        assert!(
            sidebar_lines(&world, Skin::shipped()).len() <= 16,
            "still fits 80×24"
        );
        world.apply(Command::Power {
            item: Gear::Worn(1),
            act: nighthawk_sim::PowerAct::Unload,
        });
        assert_eq!(suit_line(&world), "Suit   no canister");
        let unsuited = sidebar_lines(&real_world(), Skin::shipped());
        assert_eq!(unsuited[2].to_string(), "Seed  1", "no suit on");
        assert_eq!(unsuited[3].to_string(), "Energy 100% █████", "rested");
    }

    #[test]
    fn a_closer_look_at_the_suit_says_what_it_breathes_and_how_long_it_lasts() {
        let world = suited();
        let said: Vec<String> = examine_lines(&world, InvEntry::Worn(1))
            .iter()
            .map(ToString::to_string)
            .collect();
        let air = "Sealed, it breathes 36 ml of oxygen a second from its canister: \
                   8.0 of 8.0 L, 3:42 left.";
        assert!(said.contains(&air.to_string()), "{said:?}");
        let refill = "Its canister refills beside a stasis chamber while you wear it, or inside with the suit.".to_string();
        assert!(said.contains(&refill), "{said:?}");
        assert!(said.contains(&"r load a canister   u take it out".to_string()));
    }

    #[test]
    fn the_refill_hint_names_what_is_on_this_ship_with_the_right_article() {
        let map = crate::content::load_start_map(Some("nighthawk")).unwrap();
        let world = World::new(map, 1);
        assert_eq!(
            refill_fact(&world, true).as_deref(),
            Some("Put it inside an oxygen station or a stasis chamber to refill it.")
        );
    }

    #[test]
    fn a_loose_canister_says_to_put_it_inside_the_chamber() {
        let world = suited();
        let canister = world.worn()[1].cell.as_deref().unwrap();
        let facts = item_facts(&world, canister);
        assert!(
            facts
                .iter()
                .any(|fact| fact == "Put it inside a stasis chamber to refill it.")
        );
    }

    #[test]
    fn a_readout_out_of_sight_cannot_be_read_from_memory() {
        let mut world = real_world();
        let readout = Pos::new(15, 5, 0);
        assert!(seen_description(&world, readout).contains("FUSE BLOWN"));
        // Up the ladder, out of sight of it.
        let route = std::iter::repeat_n(Command::Move(Dir::North), 5)
            .chain(std::iter::repeat_n(Command::Move(Dir::East), 23))
            .chain([Command::Climb(nighthawk_sim::Vertical::Up)]);
        for command in route {
            world.apply(command);
        }
        assert!(!world.is_visible(readout) && world.remembered(readout).is_some());
        assert_eq!(
            remembered_description(&world, readout),
            "The power readout. You can't read it from here."
        );
    }

    #[test]
    fn walls_are_drawn_in_their_materials_colour() {
        let world = real_world();
        let hull = glyph_at(&world, Pos::new(10, 0, 0), None);
        // The side room's bulkhead, beside its door.
        let pillar = glyph_at(&world, Pos::new(6, 6, 0), None);
        assert_eq!(hull, ("#".to_string(), Style::new().fg(Color::DarkGray)));
        assert_eq!(pillar, ("#".to_string(), Style::new().fg(Color::Gray)));
    }

    #[test]
    fn names_are_capitalised_for_the_panel() {
        assert_eq!(capitalised("ladder up"), "Ladder up");
        assert_eq!(capitalised(""), "");
    }

    // --- Interact menu -----------------------------------------------------------

    fn interact_texts(world: &World, at: Pos) -> Vec<String> {
        interact_lines(world, Skin::shipped(), at)
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn the_interact_panel_lists_options_with_keys_and_reasons() {
        let world = real_world();
        // From the start (10, 7), the side room's door at (6, 7) is four
        // tiles west: too far to open or to cut.
        let lines = interact_texts(&world, Pos::new(6, 7, 0));
        assert_eq!(lines[0], "At    6, 7  deck 0");
        assert_eq!(lines[1], "Door");
        assert_eq!(lines[2], "Aluminium Alloy");
        assert_eq!(lines[4], "o  Open");
        assert_eq!(lines[5], "   takes 2 s", "how long it takes");
        assert_eq!(lines[6], "   too far: reach 1");
        assert_eq!(lines[7], "x  Cut");
        assert_eq!(lines[8], "   takes 2 min");
        assert_eq!(lines[9], "   too far: reach 2");
    }

    #[test]
    fn the_hull_offers_nothing_to_do_until_there_is_a_recipe_for_it() {
        let world = real_world();
        let lines = interact_texts(&world, Pos::new(10, 0, 0));
        assert_eq!(lines[1], "Hull plating");
        assert_eq!(lines[4], "Nothing to do here.");
    }

    #[test]
    fn a_hull_crack_offers_a_repair_that_names_the_scrap_it_uses() {
        let mut world = real_world();
        // Up to the crew deck and into the room with the crack, without
        // picking up any scrap on the way.
        use nighthawk_sim::Command::{Climb, Move};
        let route = std::iter::repeat_n(Move(Dir::North), 5)
            .chain(std::iter::repeat_n(Move(Dir::East), 23))
            .chain([Climb(nighthawk_sim::Vertical::Up)])
            .chain(std::iter::repeat_n(Move(Dir::South), 3))
            .chain(std::iter::repeat_n(Move(Dir::West), 11))
            .chain(std::iter::repeat_n(Move(Dir::North), 3))
            .chain([Move(Dir::NorthEast), Move(Dir::North)]);
        for command in route {
            world.apply(command);
        }
        assert_eq!(world.player(), Pos::new(23, 1, 1));
        let lines = interact_texts(&world, Pos::new(23, 0, 1));
        // Too wide for one line, so what it uses gets its own.
        assert_eq!(lines[4], "r  Repair:");
        assert_eq!(lines[5], "   1 metal scrap");
        assert_eq!(lines[6], "   takes 1 min");
        assert_eq!(lines[7], "   needs 1 metal scrap");
    }

    #[test]
    fn what_you_cannot_see_offers_nothing() {
        let world = real_world();
        let lines = interact_texts(&world, Pos::new(23, 0, 1));
        assert_eq!(lines[0], "At    23, 0  deck 1");
        assert_eq!(lines[1], "You can't see there.");
        assert!(!lines.iter().any(|l| l.contains("Repair")));
    }

    #[test]
    fn open_floor_has_nothing_to_do() {
        let world = real_world();
        let lines = interact_texts(&world, world.player());
        assert!(lines.contains(&"Nothing to do here.".to_string()));
    }

    #[test]
    fn options_that_can_be_done_are_highlighted() {
        let world = real_world();
        let open = option_lines(
            &world,
            Skin::shipped(),
            world.player(),
            ActionOption {
                action: number(&world, "open"),
                blocked: None,
            },
        );
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].to_string(), "o  Open");
        assert_eq!(open[0].style.fg, Some(Color::Yellow));
    }

    #[test]
    fn the_interact_panel_fits_a_minimum_terminal_wherever_it_points() {
        let world = real_world();
        for at in world.map().positions() {
            let lines = interact_lines(&world, Skin::shipped(), at);
            assert!(lines.len() <= 16, "{at:?}: {} lines", lines.len());
            for line in &lines {
                assert!(line.width() <= usize::from(SIDEBAR_WIDTH - 2), "{line}");
            }
        }
    }

    #[test]
    fn the_interact_screen_is_labelled_and_keeps_the_log() {
        let world = real_world();
        let view = View {
            overlay: None,
            cursor: Some(Cursor {
                at: world.player(),
                mode: CursorMode::Interact,
            }),
            inventory: None,
            crafting: None,
            building: None,
            wearing: None,
            hauling: None,
            character: false,
            choosing: None,
            blackout: 0,
            help: None,
        };
        let log = ["You need a tool with LASER 1 for that.".to_string()];
        let screen = draw_screen(80, 24, |f| {
            render_game(&world, Skin::shipped(), &log, view, f)
        });
        assert!(screen.contains("[interact]"));
        assert!(screen.contains(" Interact "));
        assert!(screen.contains("LASER 1 for that"), "the log stays visible");
    }

    // --- Items and the inventory ----------------------------------------------

    #[test]
    fn items_on_the_floor_draw_over_it_in_their_materials_colour() {
        let world = real_world();
        let (scrap, style) = glyph_at(&world, Pos::new(9, 9, 0), None);
        assert_eq!(scrap, "*");
        assert_eq!(style.fg, Some(Color::Gray), "steel is grey");
        assert!(style.add_modifier.contains(Modifier::BOLD));
        let (bones, style) = glyph_at(&world, Pos::new(22, 11, 0), None);
        assert_eq!(
            (bones.as_str(), style.fg),
            ("*", Some(Color::White)),
            "bone is white"
        );
        assert_eq!(
            glyph_at(&world, Pos::new(9, 9, 0), Some(Overlay::Air)).0,
            "█",
            "an overlay shades the floor instead"
        );
    }

    #[test]
    fn look_mode_says_what_lies_on_the_floor_counting_alike_items() {
        let world = real_world();
        assert_eq!(
            items_here(&world, Pos::new(9, 9, 0)),
            "On the floor: 4 × scrap (Steel). "
        );
        assert_eq!(
            items_here(&world, Pos::new(14, 2, 0)),
            "On the floor: 2 × scrap (Bone). "
        );
        assert_eq!(items_here(&world, Pos::new(5, 5, 0)), "");
    }

    fn inventory_texts(world: &World, selected: usize) -> Vec<String> {
        inventory_lines(world, selected)
            .0
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn the_inventory_lists_what_you_wear_and_each_pocket() {
        let world = real_world();
        let lines = inventory_texts(&world, 0);
        assert_eq!(lines[0], "Wearing jumpsuit (Cotton Fabric)  0.9 kg");
        assert_eq!(
            lines[1],
            "  Left hip pocket  0.0/1.0 L  0.0/2.5 kg  (empty)"
        );
        assert_eq!(
            lines.len(),
            10,
            "four pockets, shoes, total, blank, two of help"
        );
        assert_eq!(lines[5], "Wearing deck shoes (Polyester)  0.2 kg");
        assert_eq!(lines[6], "Carrying 1.2 kg in all");
    }

    #[test]
    fn carried_items_show_under_their_pocket_with_the_chosen_one_reversed() {
        let world = with_the_gear();
        // Line 0 is the jumpsuit you wear; the cutter is the first carried.
        let (lines, at) = inventory_lines(&world, 1);
        assert_eq!(at, 2, "the cutter's line");
        // The cutter weighs 1.1 kg, and its cell 0.3 kg more.
        assert_eq!(
            lines[1].to_string(),
            "  Left hip pocket  0.9/1.0 L  1.9/2.5 kg"
        );
        assert_eq!(
            lines[2].to_string(),
            "    basic laser cutter (Aluminium Alloy)  1.4 kg"
        );
        assert_eq!(lines[3].to_string(), "      cell 150/300 kJ", "under it");
        assert_eq!(
            lines[6].to_string(),
            "    hand lamp (Aluminium Alloy)  0.8 kg"
        );
        assert_eq!(
            lines[7].to_string(),
            "      on, cell 119/300 kJ",
            "a second on: 120 kJ less 20 J"
        );
        assert!(lines[2].style.add_modifier.contains(Modifier::REVERSED));
        let (unchosen, _) = inventory_lines(&world, 0);
        assert!(!unchosen[2].style.add_modifier.contains(Modifier::REVERSED));
        assert!(
            unchosen[0].style.add_modifier.contains(Modifier::REVERSED),
            "the jumpsuit"
        );
    }

    fn examine_texts(world: &World, entry: InvEntry) -> Vec<String> {
        examine_lines(world, entry)
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn a_closer_look_at_a_tool_says_all_about_it_and_what_you_can_do() {
        let world = with_the_gear();
        let cutter = inventory_entries(&world)[1];
        let texts = examine_texts(&world, cutter);
        assert_eq!(texts[0], "Basic laser cutter (Aluminium Alloy)");
        assert!(texts[1].starts_with("A handheld fibre-laser cutter"));
        assert_eq!(texts[3], "It weighs 1.4 kg and takes up 0.8 L.");
        assert_eq!(texts[4], "It has LASER 1.");
        assert_eq!(
            texts[5],
            "It runs on a power cell, drawing 1000 W: cell 150/300 kJ."
        );
        assert_eq!(texts[6], "In your left hip pocket.");
        assert_eq!(texts[8], "d drop it   p put it in a locker   i move it");
        assert_eq!(texts[9], "r load a cell   u take the cell out");
        assert_eq!(texts.last().unwrap(), "Esc back to the list");
        let lamp = inventory_entries(&world)[3];
        let lamp_texts = examine_texts(&world, lamp);
        assert!(lamp_texts.contains(&"It lights 4 tiles around it.".to_string()));
        assert!(lamp_texts.contains(&"a switch it on or off".to_string()));
    }

    #[test]
    fn a_closer_look_at_clothes_says_where_they_go_and_to_take_them_off() {
        let world = boots_at_your_feet();
        let jumpsuit = examine_texts(&world, InvEntry::Worn(0));
        assert!(jumpsuit.contains(&"Worn on the body, with 4 pockets.".to_string()));
        assert!(jumpsuit.contains(&"You're wearing it.".to_string()));
        assert!(jumpsuit.contains(&"W take it off".to_string()));
        let shoes = examine_texts(&world, InvEntry::Worn(1));
        assert!(shoes.contains(&"Worn on the feet.".to_string()));
        let boots = world
            .item_types()
            .iter()
            .find(|t| t.id == "work_boots")
            .unwrap();
        assert_eq!(
            wear_fact(boots.wear.as_ref().unwrap()),
            "Worn on the feet, with a boot sheath of 0.2 L."
        );
    }

    #[test]
    fn a_closer_look_at_a_cell_and_a_wearable_you_carry() {
        let mut world = with_the_gear();
        let lamp = world.item_type_index("hand_lamp").unwrap();
        let (path, _) = world
            .carried()
            .into_iter()
            .find(|(_, item)| item.kind == lamp)
            .unwrap();
        world.apply(Command::Power {
            item: Gear::Carried(path),
            act: nighthawk_sim::PowerAct::Unload,
        });
        world.apply(Command::Dress(Dress::TakeOff(1)));
        let entries = inventory_entries(&world);
        let cell = examine_texts(&world, entries[4]);
        assert!(
            cell.contains(&"A power cell, holding 119/300 kJ.".to_string()),
            "{cell:?}"
        );
        let shoes = examine_texts(&world, entries[5]);
        assert!(shoes.contains(&"W put it on".to_string()), "{shoes:?}");
    }

    #[test]
    fn choosing_a_pocket_lists_all_the_others_with_the_chosen_one_reversed() {
        let world = with_the_gear();
        let cutter = world.carried()[0].0;
        let pockets = pockets_to_move_to(&world, cutter);
        assert_eq!(pockets, [(0, 1), (0, 2), (0, 3)], "not the one it's in");
        let lines = move_lines(&world, cutter, 1);
        let texts: Vec<String> = lines.iter().map(ToString::to_string).collect();
        assert_eq!(
            texts[0],
            "Move the basic laser cutter (Aluminium Alloy) to:"
        );
        assert_eq!(texts[1], "jumpsuit (Cotton Fabric)", "whose pockets");
        assert_eq!(
            texts[3],
            "  Left leg pocket  0.0/1.0 L  0.0/2.5 kg  (empty)"
        );
        assert!(lines[3].style.add_modifier.contains(Modifier::REVERSED));
        assert!(!lines[2].style.add_modifier.contains(Modifier::REVERSED));
        // With boots on, their sheath comes under a heading of its own.
        let mut booted = boots_at_your_feet();
        booted.apply(Command::Dress(Dress::TakeOff(1)));
        booted.apply(Command::Dress(Dress::PutOn(ItemAt::Floor(0))));
        let shoes = booted.carried()[0].0;
        let texts: Vec<String> = move_lines(&booted, shoes, 0)
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(texts[5], "work boots (Polyester)");
        assert!(texts[6].starts_with("  Boot sheath"));
    }

    #[test]
    fn with_no_other_pocket_the_chooser_says_so() {
        // Wearing nothing but the work boots, with a shiv in their sheath:
        // the only pocket you have.
        let rows = ["###E###", "#..@..#", "#######"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "work_boots" }} ],
                 "legend": {{ "#": "bulkhead", ".": "deck_plating", "E": "emergency_light",
                     "@": {{ "structure": "deck_plating", "items": [ {{ "item": "shiv" }} ] }} }},
                 "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let mut world = World::new(parse_map(&json, &content).unwrap(), 1);
        let here = world.player();
        world.apply(Command::Interact {
            at: here,
            action: number(&world, "pick_up"),
        });
        let shiv = world.carried()[0].0;
        assert_eq!(pockets_to_move_to(&world, shiv), []);
        let texts: Vec<String> = move_lines(&world, shiv, 0)
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(texts[1], "  You have no other pocket.");
    }

    #[test]
    fn the_app_draws_its_inventory_in_whichever_face_it_is_in() {
        use crate::keys::GameAction;
        let mut app = crate::app::App::new(
            crate::content::load_start_map(Some("aft_ring")).unwrap(),
            Skin::shipped().clone(),
            None,
            Some(7),
            || 7,
        );
        app.on_game(GameAction::Inventory);
        app.inventory_mode = InventoryMode::Examine;
        let screen = draw_screen(80, 24, |f| render(&app, f));
        assert!(screen.contains(" Inventory ") && screen.contains("You're wearing it."));
    }

    #[test]
    fn the_inventory_scrolls_to_keep_the_highlight_in_view() {
        let world = with_the_gear();
        let view = |selected, mode| View {
            overlay: None,
            cursor: None,
            inventory: Some(InventoryView { selected, mode }),
            crafting: None,
            building: None,
            wearing: None,
            hauling: None,
            character: false,
            choosing: None,
            blackout: 0,
            help: None,
        };
        // Only 12 rows: the shoes, last of 4 lines, sit 14 lines down.
        let shoes = draw_screen(80, 18, |f| {
            render_game(
                &world,
                Skin::shipped(),
                &[],
                view(4, InventoryMode::List),
                f,
            )
        });
        assert!(shoes.contains("Wearing deck shoes"), "{shoes}");
        let top = draw_screen(80, 18, |f| {
            render_game(
                &world,
                Skin::shipped(),
                &[],
                view(0, InventoryMode::List),
                f,
            )
        });
        assert!(top.contains("Wearing jumpsuit"));
        let examining = draw_screen(80, 24, |f| {
            render_game(
                &world,
                Skin::shipped(),
                &[],
                view(1, InventoryMode::Examine),
                f,
            )
        });
        assert!(examining.contains("It runs on a power cell"), "{examining}");
        let item = world.carried()[0].0; // the cutter
        let moving = draw_screen(80, 24, |f| {
            render_game(
                &world,
                Skin::shipped(),
                &[],
                view(1, InventoryMode::Moving { item, chosen: 0 }),
                f,
            )
        });
        assert!(moving.contains("Move the basic laser cutter"));
    }

    #[test]
    fn a_cell_shows_its_charge_and_an_empty_lamp_says_so() {
        let mut world = with_the_gear();
        let lamp = world.item_type_index("hand_lamp").unwrap();
        let (path, _) = world
            .carried()
            .into_iter()
            .find(|(_, item)| item.kind == lamp)
            .unwrap();
        world.apply(Command::Power {
            item: Gear::Carried(path),
            act: nighthawk_sim::PowerAct::Unload,
        });
        let lines = inventory_texts(&world, 9);
        assert_eq!(lines[6], "    hand lamp (Aluminium Alloy)  0.4 kg");
        assert_eq!(lines[7], "      no cell");
        assert_eq!(lines[8], "    power cell (Aluminium Alloy)  0.3 kg");
        assert_eq!(lines[9], "      119/300 kJ");
    }

    fn crafting_texts(world: &World, selected: usize) -> Vec<String> {
        crafting_lines(world, selected, Rect::new(0, 0, 120, 100))
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    /// The real world after picking up the four steel scraps at (9, 9).
    fn with_scrap() -> World {
        let mut world = real_world();
        world.apply(Command::Move(Dir::SouthWest));
        world.apply(Command::Interact {
            at: Pos::new(9, 9, 0),
            action: number(&world, "pick_up"),
        });
        world
    }

    #[test]
    fn the_crafting_screen_lists_what_you_know_and_why_you_cannot_make_it() {
        assert_eq!(
            crafting_texts(&real_world(), 0)[0],
            "You don't know how to make anything yet."
        );
        let world = with_scrap();
        let lines = crafting_lines(&world, 0, Rect::new(0, 0, 120, 100));
        let texts = crafting_texts(&world, 0);
        assert_eq!(texts[0], "shiv  1 rigid scrap  5 min");
        assert_eq!(lines[0].style.fg, Some(Color::Yellow), "can be made");
        assert!(lines[0].style.add_modifier.contains(Modifier::REVERSED));
        assert_eq!(texts[1], "2 × rag  1 fabric scrap  1 min");
        assert_eq!(lines[1].style.fg, Some(Color::DarkGray));
        assert_eq!(texts[2], "    needs CUT 1", "the reason, under it");
        assert_eq!(texts[3], "2 × wire  1 ductile scrap  5 min");
        assert_eq!(texts[4], "    needs HAMMER 1");
        assert_eq!(texts[5], "metal plate  4 metal scrap  15 min");
    }

    /// A lit workshop where the player has picked up 4 metal plates, 2
    /// pipes and 8 fasteners (and a wrench, if `wrench`): they know the
    /// partition wall and the locker.
    fn workshop(wrench: bool) -> World {
        let rows = ["##E##", "#.@.#", "#...#", "#####"];
        let tool = if wrench {
            r#"{ "item": "wrench" },"#
        } else {
            ""
        };
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "jumpsuit" }} ],
                 "legend": {{ "#": "bulkhead", "E": "emergency_light", ".": "deck_plating",
                     "@": {{ "structure": "deck_plating", "items": [ {tool}
                             {{ "item": "metal_plate", "count": 4 }},
                             {{ "item": "metal_pipe", "count": 2 }},
                             {{ "item": "fasteners", "count": 8 }} ] }} }},
                 "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let mut world = World::new(nighthawk_sim::parse_map(&json, &content).unwrap(), 1);
        let at = world.player();
        let action = number(&world, "pick_up");
        world.apply(Command::Interact { at, action });
        world
    }

    fn building_texts(world: &World, selected: usize) -> Vec<String> {
        building_lines(world, selected, Rect::new(0, 0, 120, 100))
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn the_build_screen_says_an_before_a_vowel() {
        // "Builds a oxygen scrubber" was wrong; the article follows the
        // name. Every construction the workshop knows is checked.
        let world = workshop(true);
        let known = world.known_constructions();
        let scrubber = known
            .iter()
            .position(|&n| world.content().constructions()[usize::from(n)].id == "oxygen_scrubber");
        let texts = building_texts(&world, scrubber.expect("the workshop knows the scrubber"));
        assert!(
            texts.iter().any(|t| t == "Builds an oxygen scrubber."),
            "{texts:?}"
        );
    }

    #[test]
    fn the_build_screen_lists_what_you_know_and_what_the_chosen_one_builds() {
        assert_eq!(
            building_texts(&real_world(), 0)[0],
            "You don't know how to build anything yet."
        );
        let world = workshop(true);
        // Everything using plates, pipe or fasteners is known (D82); pick
        // out the locker.
        let known = world.known_constructions();
        let all = world.content().constructions();
        let locker = known
            .iter()
            .position(|&n| all[usize::from(n)].id == "locker");
        let locker = locker.unwrap();
        let lines = building_lines(&world, locker, Rect::new(0, 0, 120, 100));
        let texts = building_texts(&world, locker);
        let line_of =
            |texts: &[String], start: &str| texts.iter().position(|t| t.starts_with(start));
        assert_eq!(
            texts[0],
            "partition wall  2 metal plate, 2 metal pipe, 4 fasteners  20 min"
        );
        assert_eq!(lines[0].style.fg, Some(Color::Yellow), "can be built");
        let at = line_of(&texts, "locker  ").unwrap();
        assert_eq!(texts[at], "locker  3 metal plate, 4 fasteners  15 min");
        assert!(lines[at].style.add_modifier.contains(Modifier::REVERSED));
        let builds = line_of(&texts, "Builds a locker.").unwrap();
        assert_eq!(texts[builds - 1], "");
        assert_eq!(texts[builds + 1], "Goes on deck plating, beside you.");
        assert_eq!(texts[builds + 2], "Needs a tool with WRENCH 1.");
        assert!(line_of(&texts, "j/k choose   Enter build").is_some());
        let wall = building_texts(&world, 0);
        let builds = line_of(&wall, "Builds a partition wall, of the material used.").unwrap();
        assert!(
            wall[builds + 3].starts_with("Metal plates bolted"),
            "its description"
        );
    }

    #[test]
    fn without_the_tool_the_build_screen_greys_it_with_the_reason() {
        let world = workshop(false);
        let lines = building_lines(&world, 0, Rect::new(0, 0, 120, 100));
        assert_eq!(lines[0].style.fg, Some(Color::DarkGray));
        assert_eq!(lines[1].to_string(), "    needs WRENCH 1");
    }

    #[test]
    fn the_power_overlay_draws_the_wiring_coloured_by_what_it_is_doing() {
        let world = real_world();
        let power = Some(Overlay::Power);
        let fg = |p: Pos| glyph_at(&world, p, power);
        // The run from the blown generator is dead, so drawn red; the
        // readout on it keeps its own glyph.
        let run = fg(Pos::new(16, 9, 0));
        assert_eq!((run.0.as_str(), run.1.fg), ("=", Some(Color::Red)));
        let readout = fg(Pos::new(15, 5, 0));
        assert_eq!((readout.0.as_str(), readout.1.fg), ("≡", Some(Color::Red)));
        // The burnt-out stretch is drawn as cut.
        let burnt = fg(Pos::new(7, 6, 0));
        assert_eq!((burnt.0.as_str(), burnt.1.fg), ("%", Some(Color::Magenta)));
        // Without cable, or without the overlay, a tile looks as ever.
        let floor = Pos::new(11, 8, 0);
        assert_eq!(fg(floor), glyph_at(&world, floor, None));
        assert_ne!(glyph_at(&world, Pos::new(16, 9, 0), None).0, "=");
        assert_eq!(fg(world.player()).0, "@", "you're drawn on top");
    }

    #[test]
    fn with_the_generator_running_its_wiring_is_drawn_live() {
        let rows = ["#G#", "#@#", "###"];
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                 "legend": {{ "#": "bulkhead", "@": "deck_plating", "G": "emergency_generator",
                              "E": "emergency_light" }},
                 "wiring_legend": {{ "=": "cable" }},
                 "decks": [ {{ "rows": {rows:?}, "wiring": ["===", "", ""] }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let world = World::new(nighthawk_sim::parse_map(&json, &content).unwrap(), 1);
        let cable = glyph_at(&world, Pos::new(0, 0, 0), Some(Overlay::Power));
        assert_eq!(
            (cable.0.as_str(), cable.1.fg),
            ("=", Some(Color::LightGreen))
        );
        let screen = draw_screen(80, 24, |f| {
            let view = View {
                overlay: Some(Overlay::Power),
                ..View::default()
            };
            render_game(&world, Skin::shipped(), &[], view, f)
        });
        assert!(screen.contains("[power: green on, yellow battery, red off]"));
        assert_eq!(cable_here(&world, Pos::new(2, 1, 0)), None);
    }

    #[test]
    fn look_mode_says_how_worn_things_are_and_what_a_broken_one_needs() {
        // The heater and scrubber room, wired to the generator, saved with
        // the scrubber worn to nothing and the heater to 64% (D89).
        let rows = ["#G##l#", "#HS@.#", "######"];
        let json = format!(
            r##"{{ "id": "h", "name": "H",
                 "legend": {{ "#": "bulkhead", ".": "deck_plating", "@": "deck_plating",
                              "G": "emergency_generator", "l": "circuit_light",
                              "H": {{ "structure": "deck_plating", "furniture": "space_heater" }},
                              "S": {{ "structure": "deck_plating", "furniture": "oxygen_scrubber" }} }},
                 "wiring_legend": {{ "=": "cable" }},
                 "decks": [ {{ "rows": {rows:?}, "wiring": [" =  =", " ===="] }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let world = World::new(nighthawk_sim::parse_map(&json, &content).unwrap(), 1);
        let full = r#""condition": 1000000000"#;
        let text = nighthawk_sim::save_to_string(&world)
            .replacen(full, r#""condition": 640000000"#, 1)
            .replacen(full, r#""condition": 0"#, 1);
        let world = nighthawk_sim::load_from_str(&text).unwrap();
        let (heater, scrubber) = (Pos::new(1, 1, 0), Pos::new(2, 1, 0));
        assert!(seen_description(&world, heater).starts_with("Space heater: 64%. "));
        let broken = seen_description(&world, scrubber);
        assert!(
            broken.starts_with("Oxygen scrubber: broken; repairing it takes 1 circuit board. "),
            "{broken}"
        );
        let new = seen_description(&world, Pos::new(4, 0, 0));
        assert!(!new.contains('%'), "nothing said while it's new: {new}");
    }

    #[test]
    fn a_browned_out_heater_is_drawn_red_and_look_mode_says_it_has_no_power() {
        let rows = ["#GE#l#", "#HS@.#", "######"];
        let json = format!(
            r##"{{ "id": "h", "name": "H",
                 "legend": {{ "#": "bulkhead", ".": "deck_plating", "@": "deck_plating",
                              "G": "emergency_generator", "l": "circuit_light",
                              "E": "emergency_light",
                              "H": {{ "structure": "deck_plating", "furniture": "space_heater" }},
                              "S": {{ "structure": "deck_plating", "furniture": "oxygen_scrubber" }} }},
                 "wiring_legend": {{ "=": "cable" }},
                 "decks": [ {{ "rows": {rows:?}, "temperature": 10,
                              "wiring": [" =  =", " ===="] }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let world = World::new(nighthawk_sim::parse_map(&json, &content).unwrap(), 1);
        let (heater, scrubber) = (Pos::new(1, 1, 0), Pos::new(2, 1, 0));
        let power = Some(Overlay::Power);
        let drawn = glyph_at(&world, heater, power);
        assert_eq!((drawn.0.as_str(), drawn.1.fg), ("Ħ", Some(Color::Red)));
        let drawn = glyph_at(&world, scrubber, power);
        assert_eq!(
            (drawn.0.as_str(), drawn.1.fg),
            ("Θ", Some(Color::LightGreen))
        );
        assert!(seen_description(&world, heater).starts_with("It has no power. "));
        assert!(seen_description(&world, scrubber).starts_with("It has power. "));
        assert_eq!(machine_here(&world, Pos::new(4, 1, 0)), "");
    }

    #[test]
    fn a_light_kept_going_by_a_battery_bank_is_drawn_yellow_and_look_mode_says_so() {
        let rows = ["#E##l#", "#BK@.#", "######"];
        let json = format!(
            r##"{{ "id": "w", "name": "W",
                 "legend": {{ "#": "bulkhead", ".": "deck_plating", "@": "deck_plating",
                              "E": "emergency_light", "l": "circuit_light",
                              "B": {{ "structure": "deck_plating", "furniture": "battery_bank" }},
                              "K": {{ "structure": "deck_plating", "furniture": "hand_crank" }} }},
                 "wiring_legend": {{ "=": "cable" }},
                 "decks": [ {{ "rows": {rows:?}, "wiring": ["    =", " ====", ""] }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let mut world = World::new(nighthawk_sim::parse_map(&json, &content).unwrap(), 1);
        let crank = number(&world, "crank");
        world.apply(Command::Interact {
            at: Pos::new(2, 1, 0),
            action: crank,
        });
        let light = Pos::new(4, 0, 0);
        let drawn = glyph_at(&world, light, Some(Overlay::Power));
        assert_eq!((drawn.0.as_str(), drawn.1.fg), ("¤", Some(Color::Yellow)));
        let bank = seen_description(&world, Pos::new(1, 1, 0));
        assert!(bank.contains("It holds 18 of 240 kJ."), "{bank}");
        let lamp = seen_description(&world, light);
        assert!(lamp.contains("(on batteries)"), "{lamp}");
        assert!(
            lamp.contains(
                "Its network: 15 of 15 W wanted has power, 0 W supplied, batteries 18 of 240 kJ."
            ),
            "{lamp}"
        );
        assert_eq!(charge_here(&world, light), "", "only batteries hold charge");
    }

    #[test]
    fn look_mode_tells_of_the_wiring_in_a_tile() {
        let world = real_world();
        let burnt = seen_description(&world, Pos::new(7, 6, 0));
        assert!(burnt.contains("Wiring: burnt-out cable (cut)."), "{burnt}");
        let run = seen_description(&world, Pos::new(16, 9, 0));
        assert!(run.contains("Wiring: power cable (dead)."), "{run}");
    }

    #[test]
    fn the_build_screen_says_cable_runs_through_what_is_there() {
        let world = real_world();
        let list = world.content().constructions().iter();
        let cable = list.zip(0..).find(|(c, _)| c.id == "cable").unwrap().1;
        let texts: Vec<String> = built_lines(&world, cable)
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(texts[0], "Builds a power cable.");
        assert_eq!(
            texts[1],
            "Runs through deck plating or bulkhead or partition wall, beside you."
        );
    }

    #[test]
    fn the_build_screen_replaces_the_map() {
        let world = workshop(true);
        let view = View {
            building: Some(0),
            ..View::default()
        };
        let screen = draw_screen(80, 24, |f| {
            render_game(&world, Skin::shipped(), &[], view, f)
        });
        assert!(screen.contains(" Build ") && screen.contains("partition wall"));
    }

    #[test]
    fn under_the_list_the_crafting_screen_says_what_the_chosen_craft_makes() {
        let world = with_scrap();
        let texts = crafting_texts(&world, 0);
        let line_of = |texts: &[String], text: &str| texts.iter().position(|t| t == text);
        // After every craft using scrap (D82) and their reasons.
        let makes = line_of(&texts, "Makes shiv, of the material used.").unwrap();
        assert_eq!(texts[makes - 1], "");
        assert_eq!(texts[makes + 1], "It has CUT 1.");
        assert!(texts[makes + 2].starts_with("A shard of scrap"));
        let rags = crafting_texts(&world, 1);
        let makes = line_of(&rags, "Makes 2 × rag, of the material used.").unwrap();
        assert_eq!(rags[makes + 1], "Needs a tool with CUT 1.");
    }

    /// A small lit room on the real content: you wear a jumpsuit and deck
    /// shoes, standing on a pair of work boots.
    fn boots_at_your_feet() -> World {
        let rows = ["###E###", "#..@..#", "#######"];
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                 "player_wears": [ {{ "item": "jumpsuit" }}, {{ "item": "deck_shoes" }} ],
                 "legend": {{ "#": "bulkhead", ".": "deck_plating", "E": "emergency_light",
                     "@": {{ "structure": "deck_plating",
                             "items": [ {{ "item": "work_boots" }} ] }} }},
                 "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        World::new(parse_map(&json, &content).unwrap(), 1)
    }

    /// A small lit room on the real content with a workbench (`WW`): you
    /// stand beside it in a jumpsuit, carrying the four steel scraps that
    /// lay at your feet.
    fn at_the_workbench() -> World {
        let rows = ["###E###", "#.WW..#", "#..@..#", "#######"];
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                 "player_wears": [ {{ "item": "jumpsuit" }} ],
                 "legend": {{ "#": "bulkhead", ".": "deck_plating", "E": "emergency_light",
                     "W": {{ "structure": "deck_plating", "furniture": "workbench" }},
                     "@": {{ "structure": "deck_plating",
                             "items": [ {{ "item": "scrap", "count": 4 }} ] }} }},
                 "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let mut world = World::new(parse_map(&json, &content).unwrap(), 1);
        world.apply(Command::Interact {
            at: world.player(),
            action: number(&world, "pick_up"),
        });
        world
    }

    #[test]
    fn at_a_workbench_the_crafting_screen_shows_the_shorter_times() {
        let world = at_the_workbench();
        let texts = crafting_texts(&world, 0);
        assert_eq!(texts[0], "shiv  1 rigid scrap  2 min 30 s", "half of 5 min");
        assert!(texts.contains(&"At the workbench it takes 2 min 30 s, not 5 min.".into()));
        let view = View {
            overlay: None,
            cursor: None,
            inventory: None,
            crafting: Some(0),
            building: None,
            wearing: None,
            hauling: None,
            character: false,
            choosing: None,
            blackout: 0,
            help: None,
        };
        let screen = draw_screen(80, 24, |f| {
            render_game(&world, Skin::shipped(), &[], view, f)
        });
        assert!(screen.contains(" Crafting at the workbench "));
        // Away from it, the usual times and title.
        let away = with_scrap();
        assert!(
            !crafting_texts(&away, 0)
                .iter()
                .any(|t| t.starts_with("At the"))
        );
    }

    fn wear_texts(world: &World, selected: usize) -> Vec<String> {
        wear_lines(world, selected)
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn the_wear_screen_lists_what_you_wear_then_what_you_could_put_on() {
        let world = boots_at_your_feet();
        let lines = wear_lines(&world, 2);
        let texts = wear_texts(&world, 2);
        assert_eq!(texts[0], "Wearing");
        assert_eq!(texts[1], "  jumpsuit (Cotton Fabric)  body");
        assert_eq!(texts[2], "  deck shoes (Polyester)  feet");
        assert_eq!(texts[3], "To put on");
        assert_eq!(texts[4], "  work boots (Polyester)  feet, on the floor");
        assert!(lines[4].style.add_modifier.contains(Modifier::REVERSED));
        assert!(!lines[1].style.add_modifier.contains(Modifier::REVERSED));
        assert_eq!(texts[5], "    Take off your deck shoes first.");
        assert_eq!(wear_entries(&world).len(), 3);
        let mut world = real_world();
        let nothing = wear_texts(&world, 0);
        assert_eq!(nothing[4], "  nothing within reach");
        world.apply(Command::Dress(Dress::TakeOff(1)));
        let carried = wear_texts(&world, 0);
        assert_eq!(carried[3], "  deck shoes (Polyester)  feet, carried");
        let in_locker = ItemAt::Inside { piece: 0, index: 0 };
        assert_eq!(place(&world, in_locker), "in the stasis chamber");
        let nowhere = ItemAt::Inside {
            piece: 999,
            index: 0,
        };
        assert_eq!(place(&world, nowhere), "in the container");
    }

    /// A blacked-out world on a deck with no air, two steps from your
    /// stasis chamber, or with none (`pod`).
    fn blacked_out(pod: bool) -> World {
        let row = if pod { "H@.PPH" } else { "H@...H" };
        let rows = ["HHHHHH", row, "HHHHHH"];
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                 "legend": {{ "H": "hull_plating", ".": "deck_plating", "@": "deck_plating",
                     "P": {{ "structure": "deck_plating", "furniture": "your_stasis_chamber" }} }},
                 "decks": [ {{ "rows": {rows:?}, "pressure": 0 }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let mut world = World::new(parse_map(&json, &content).unwrap(), 1);
        for _ in 0..50 {
            world.apply(Command::Wait);
        }
        assert!(!world.is_conscious());
        world
    }

    #[test]
    fn blacked_out_a_box_over_the_game_offers_to_wake_up_or_quit() {
        let view = |blackout| View {
            overlay: None,
            cursor: None,
            inventory: None,
            crafting: None,
            building: None,
            wearing: None,
            hauling: None,
            character: false,
            choosing: None,
            blackout,
            help: None,
        };
        let world = blacked_out(true);
        assert_eq!(
            blackout_options(&world),
            [BlackoutOption::WakeUp, BlackoutOption::Quit]
        );
        let screen = draw_screen(80, 24, |f| {
            render_game(&world, Skin::shipped(), &[], view(0), f)
        });
        assert!(screen.contains(" You blacked out "), "{screen}");
        assert!(screen.contains("You blacked out from lack of air at"));
        assert!(screen.contains("> Wake up beside the stasis chamber <"));
        assert!(screen.contains("Quit to the title menu (saves the game)"));
        let nothing = blacked_out(false);
        assert_eq!(blackout_options(&nothing), [BlackoutOption::Quit]);
        let screen = draw_screen(80, 24, |f| {
            render_game(&nothing, Skin::shipped(), &[], view(0), f)
        });
        assert!(screen.contains("> Quit to the title menu (saves the game) <"));
        assert!(screen.contains("Nothing is left that could pull you back."));
    }

    #[test]
    fn the_wear_screen_replaces_the_map() {
        let world = real_world();
        let view = View {
            overlay: None,
            cursor: None,
            inventory: None,
            crafting: None,
            building: None,
            wearing: Some(0),
            hauling: None,
            character: false,
            choosing: None,
            blackout: 0,
            help: None,
        };
        let screen = draw_screen(80, 24, |f| {
            render_game(&world, Skin::shipped(), &[], view, f)
        });
        assert!(screen.contains(" Wear ") && screen.contains("Enter put on or take off"));
        assert!(!screen.contains(" Stasis bay "), "no map while it's open");
    }

    #[test]
    fn the_last_craft_and_its_details_fit_even_with_wrapped_costs() {
        let entries: Vec<_> = (1..=25)
            .map(|n| {
                vec![Line::raw(format!(
                    "Recipe {n}  two metal plates, six scraps, one lens, two rolls of tape"
                ))]
            })
            .collect();
        let details = vec![Line::raw("Makes the final tool.")];
        let screen = draw_screen(80, 24, |f| {
            let area = Rect::new(0, 0, 48, 14);
            let mut lines = visible_crafts(entries, 24, &details, area);
            lines.extend(details);
            f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
        });
        assert!(screen.contains("Recipe 25"));
        assert!(screen.contains("Makes the final tool."));
        assert!(!screen.contains("Recipe 1 "));
    }

    #[test]
    fn the_crafting_screen_replaces_the_map() {
        let world = with_scrap();
        let view = View {
            overlay: None,
            cursor: None,
            inventory: None,
            crafting: Some(0),
            building: None,
            wearing: None,
            hauling: None,
            character: false,
            choosing: None,
            blackout: 0,
            help: None,
        };
        let screen = draw_screen(80, 24, |f| {
            render_game(&world, Skin::shipped(), &[], view, f)
        });
        assert!(screen.contains(" Crafting ") && screen.contains("Enter make"));
        assert!(!screen.contains(" Stasis bay "), "no map while it's open");
    }

    #[test]
    fn times_read_as_a_person_would_say_them() {
        assert_eq!(duration(45), "45 s");
        assert_eq!(duration(300), "5 min");
        assert_eq!(duration(90), "1 min 30 s");
    }

    #[test]
    fn the_inventory_screen_replaces_the_map_and_fits_80_by_24() {
        let world = real_world();
        let view = View {
            overlay: None,
            cursor: None,
            inventory: Some(InventoryView {
                selected: 0,
                mode: InventoryMode::List,
            }),
            crafting: None,
            building: None,
            wearing: None,
            hauling: None,
            character: false,
            choosing: None,
            blackout: 0,
            help: None,
        };
        let screen = draw_screen(80, 24, |f| {
            render_game(&world, Skin::shipped(), &[], view, f)
        });
        assert!(screen.contains(" Inventory "));
        assert!(screen.contains("Right leg pocket"));
        assert!(!screen.contains(" Stasis bay "), "no map while it's open");
    }

    #[test]
    fn weights_and_volumes_round_to_one_decimal() {
        assert_eq!(kilograms(785), "0.8 kg");
        assert_eq!(kilograms(1_080), "1.1 kg");
        assert_eq!(kilograms(49), "0.0 kg");
        assert_eq!(kilograms(2_500), "2.5 kg");
        assert_eq!(litres(800), "0.8");
        assert_eq!(litres(1_000), "1.0");
    }

    #[test]
    fn materials_that_burn_never_melt_and_insulators_keep_their_decimals() {
        assert_eq!(melts(Some(1450)), "1450 °C");
        assert_eq!(melts(None), "never");
        assert_eq!(watts(45_000), "45");
        assert_eq!(watts(40), "0.04");
        assert_eq!(watts(167_500), "167.5");
    }

    #[test]
    fn a_cut_door_draws_as_a_red_frame() {
        let mut world = with_the_gear();
        world.apply(Command::Move(Dir::South));
        world.apply(Command::Move(Dir::South)); // to (8, 7), two from the door
        world.apply(Command::Interact {
            at: Pos::new(6, 7, 0),
            action: number(&world, "cut"),
        });
        let (glyph, style) = glyph_at(&world, Pos::new(6, 7, 0), None);
        assert_eq!(glyph, "/");
        assert_eq!(
            style.fg,
            Some(Color::Red),
            "its own colour, not the floor's"
        );
        assert_eq!(
            look_texts(&world, Pos::new(6, 7, 0))[2],
            "Damaged door",
            "named for what it is now"
        );
    }
}
