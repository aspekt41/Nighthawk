//! Drawing the level editor:
//!
//! ```text
//! ┌ Edit · deck 0: Stasis bay ──────────────┐┌ At 12, 5 ─────────────┐
//! │                                         ││ Bulkhead, steel       │
//! │  the whole deck, no darkness, a cursor  ││ Locker, steel         │
//! │  (it scrolls to follow the cursor)      ││   basic laser cutter  │
//! └─────────────────────────────────────────┘└───────────────────────┘
//! ┌─────────────────────────────────────────────────────────────────┐
//! │ Painted bulkhead.                                               │
//! │ p pick  Space paint  x erase  / find  u undo  S save  ? keys    │
//! └─────────────────────────────────────────────────────────────────┘
//! ```
//!
//! The palette and the help take the map's place while they're open.
//! Glyphs and colours are the game's own (the same tile set, through
//! shared helpers in `ui.rs`), so the editor shows a ship as a player
//! would see it in full light.

use std::collections::{HashMap, HashSet};

use nighthawk_sim::{Content, Item, LoadedMap, Piece, Pos, Tile};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph, Widget, Wrap};

use super::{Asking, Editor, Mode, Picker, palette};
use crate::help::{self, HelpView};
use crate::skin::{Skin, TileSet};
use crate::{describe, ui};

/// The side panel's width: a little wider than the game's sidebar, for
/// the names of what's in a locker.
const PANEL_WIDTH: u16 = 28;
/// The bottom bar: a message line and a line of keys, inside a border.
const BAR_HEIGHT: u16 = 4;

/// Draws the editor in `skin`'s tile set, with the help over the map
/// while it's open.
pub fn render(editor: &Editor, skin: &Skin, help: Option<HelpView>, frame: &mut Frame) {
    let [top, bar] =
        Layout::vertical([Constraint::Min(5), Constraint::Length(BAR_HEIGHT)]).areas(frame.area());
    let [map_area, side] =
        Layout::horizontal([Constraint::Min(10), Constraint::Length(PANEL_WIDTH)]).areas(top);
    let title = format!(" Edit · deck {}: {} ", editor.cursor.z, editor.deck_name());
    let block = Block::bordered().title(title);
    let inner = block.inner(map_area);
    match (&editor.mode, help) {
        (_, Some(help)) => help::render_help(None, &skin.keys, help, map_area, frame),
        (Mode::Picking(picker), None) => {
            let content = &editor.map.content;
            let picker = picker_panel(content, &skin.tiles, picker, map_area.height);
            frame.render_widget(picker, map_area);
        }
        _ => {
            frame.render_widget(block, map_area);
            frame.render_widget(DeckView::new(editor, &skin.tiles), inner);
        }
    }
    let panel = Paragraph::new(panel_lines(editor, &skin.tiles))
        .wrap(Wrap { trim: false })
        .block(Block::bordered().title(format!(" At {}, {} ", editor.cursor.x, editor.cursor.y)));
    frame.render_widget(panel, side);
    frame.render_widget(bar_panel(editor), bar);
}

/// The first map column (or row) to show, in a view `shown` cells wide,
/// of a deck `size` tiles wide: the whole deck centred if it fits, else
/// the cursor centred but never showing past the deck's edges.
pub(super) fn origin(cursor: i32, size: i32, shown: i32) -> i32 {
    if size <= shown {
        return -(shown - size) / 2;
    }
    (cursor - shown / 2).clamp(0, size - shown)
}

/// The deck under the cursor, drawn whole: a custom widget writing one
/// cell per tile, like the game's own map view.
struct DeckView<'a> {
    editor: &'a Editor,
    tiles: &'a TileSet,
    /// What's worked out once for the whole view rather than per cell:
    /// the top item on each tile, the furniture covering each tile, and
    /// the tiles the find matches.
    items: HashMap<Pos, &'a Item>,
    furniture: HashMap<Pos, &'a Piece>,
    found: HashSet<Pos>,
}

impl<'a> DeckView<'a> {
    fn new(editor: &'a Editor, tiles: &'a TileSet) -> Self {
        let map = &editor.map;
        let mut items = HashMap::new();
        for f in &map.floor_items {
            // The first item listed on a tile is the one drawn, as in a game.
            items.entry(f.at).or_insert(&f.item);
        }
        let kinds = map.content.furniture();
        let furniture = map.furniture.iter().flat_map(|piece| {
            let kind = &kinds[usize::from(piece.kind)];
            piece.tiles(kind).map(move |p| (p, piece))
        });
        DeckView {
            editor,
            tiles,
            items,
            furniture: furniture.collect(),
            found: editor.matches.iter().copied().collect(),
        }
    }

    /// The character and style for the cell at `pos`: highlighted where
    /// the find matches, and reversed under the cursor.
    fn cell(&self, pos: Pos) -> (String, Style) {
        let Some(tile) = self.editor.map.map.get(pos) else {
            return (" ".into(), Style::new());
        };
        let (glyph, mut style) = self.look(pos, tile);
        if self.found.contains(&pos) {
            style = style.fg(Color::Black).bg(Color::Magenta);
        }
        if pos == self.editor.cursor {
            style = style.add_modifier(Modifier::REVERSED);
        }
        (glyph, style)
    }

    /// How the tile at `pos` looks: the player's start, then (with the
    /// wiring shown) its cable, then the top item, the furniture, and
    /// last the structure.
    fn look(&self, pos: Pos, tile: Tile) -> (String, Style) {
        let map = &self.editor.map;
        let content = &map.content;
        let tiles = self.tiles;
        if pos == map.player_start {
            let style = Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD);
            return ("@".into(), style);
        }
        let cable = map.map.cable_at(pos).filter(|_| self.editor.wiring);
        if let Some(cable) = cable.and_then(|c| content.cables().get(usize::from(c))) {
            let style = Style::new()
                .fg(Color::LightGreen)
                .add_modifier(Modifier::BOLD);
            return (tiles.cable(&cable.id).to_string(), style);
        }
        if let Some(item) = self.items.get(&pos) {
            return ui::item_look(tiles, content.item_types(), content.materials(), item);
        }
        let materials = content.materials();
        if let Some(piece) = self.furniture.get(&pos) {
            let kind = content.furniture().get(usize::from(piece.kind));
            let made_of = materials.get(usize::from(piece.material));
            return ui::furniture_look(tiles, kind, made_of);
        }
        let structure = map.map.structure_index(pos);
        let structure = structure.and_then(|n| content.structures().get(usize::from(n)));
        let material = map.map.material_index(pos);
        let material = material.and_then(|n| materials.get(usize::from(n)));
        let look = structure.map_or(crate::skin::Tile::UNKNOWN, |s| tiles.structure(&s.id));
        let shade = material.and_then(|m| tiles.material(&m.id));
        (
            look.glyph.to_string(),
            ui::structure_style(tile, look.colour, shade),
        )
    }
}

impl Widget for DeckView<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let c = self.editor.cursor;
        let tiles = &self.editor.map.map;
        let x0 = origin(c.x, tiles.width(), i32::from(area.width));
        let y0 = origin(c.y, tiles.height(), i32::from(area.height));
        for row in 0..area.height {
            for col in 0..area.width {
                let pos = Pos::new(x0 + i32::from(col), y0 + i32::from(row), c.z);
                let (glyph, style) = self.cell(pos);
                buf[(area.x + col, area.y + row)]
                    .set_symbol(&glyph)
                    .set_style(style);
            }
        }
    }
}

/// The name of a content entry by number, or "?" if there's none.
fn named<T>(list: &[T], n: u16, name: impl Fn(&T) -> &str) -> String {
    list.get(usize::from(n)).map_or("?", name).to_string()
}

/// Items as names, alike ones counted: "4 × scrap", "hand lamp".
fn counted<'a>(content: &Content, items: impl Iterator<Item = &'a Item>) -> Vec<String> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for item in items {
        let name = named(content.item_types(), item.kind, |t| &t.name);
        match counts.iter_mut().find(|(n, _)| *n == name) {
            Some((_, count)) => *count += 1,
            None => counts.push((name, 1)),
        }
    }
    let line = |(name, count): (String, usize)| match count {
        1 => name,
        _ => format!("{count} × {name}"),
    };
    counts.into_iter().map(line).collect()
}

/// What's at `at`: the structure and its material, cable, furniture and
/// what it holds, items on the floor, and the player's start.
pub(super) fn tile_lines(map: &LoadedMap, at: Pos) -> Vec<String> {
    let content = &map.content;
    let tiles = &map.map;
    let (Some(structure), Some(material)) = (tiles.structure_index(at), tiles.material_index(at))
    else {
        return vec!["Off the map.".into()];
    };
    let mut lines = vec![format!(
        "{}, {}",
        describe::capitalised(&named(content.structures(), structure, |s| &s.name)),
        named(content.materials(), material, |m| &m.name)
    )];
    if let Some(cable) = tiles.cable_at(at) {
        let name = named(content.cables(), cable, |c| &c.name);
        lines.push(format!("Cable: {name}"));
    }
    if let Some(piece) = map.furniture_at(at).map(|n| &map.furniture[n]) {
        let kind = named(content.furniture(), piece.kind, |f| &f.name);
        let made = named(content.materials(), piece.material, |m| &m.name);
        let turned = if piece.turned { ", turned" } else { "" };
        lines.push(format!("{}, {made}{turned}", describe::capitalised(&kind)));
        let held = counted(content, piece.contents.iter());
        lines.extend(held.into_iter().map(|name| format!("  {name}")));
    }
    let floor = map.floor_items.iter().filter(|f| f.at == at);
    let floor = counted(content, floor.map(|f| &f.item));
    if !floor.is_empty() {
        lines.push(format!("On the floor: {}", floor.join(", ")));
    }
    if map.player_start == at {
        lines.push("The player starts here.".into());
    }
    lines
}

/// The side panel: the tile under the cursor, then the editor's own
/// state (what's picked, the pen, what's found, unsaved changes).
fn panel_lines(editor: &Editor, tiles: &TileSet) -> Vec<Line<'static>> {
    let dim = Style::new().fg(Color::DarkGray);
    let mut lines: Vec<Line> = tile_lines(&editor.map, editor.cursor)
        .into_iter()
        .map(Line::raw)
        .collect();
    lines.push(Line::raw(""));
    let brush = editor.brush.map_or("nothing (p)".into(), |b| {
        palette::line(&editor.map.content, tiles, b)
    });
    lines.push(Line::styled(format!("Brush: {brush}"), dim));
    let mut flags = Vec::new();
    if editor.pen {
        flags.push("pen down".to_string());
    }
    if editor.wiring {
        flags.push("cable shown".to_string());
    }
    if !editor.query.is_empty() {
        let n = editor.matches.len();
        flags.push(format!("{n} found \"{}\"", editor.query));
    }
    if editor.unsaved {
        flags.push("unsaved".to_string());
    }
    lines.extend(flags.into_iter().map(|f| Line::styled(f, dim)));
    lines
}

/// The palette, in the map's place: the filter typed so far, then as
/// many of the matching brushes as fit, the highlighted one reversed.
fn picker_panel(
    content: &Content,
    tiles: &TileSet,
    picker: &Picker,
    height: u16,
) -> Paragraph<'static> {
    let shown = palette::filtered(content, &picker.filter);
    // Two lines for the border, two for the filter and a gap.
    let rows = usize::from(height.saturating_sub(4)).max(1);
    let first = picker.selected.saturating_sub(rows - 1);
    let mut lines = vec![
        Line::raw(format!("Find: {}_", picker.filter)),
        Line::raw(""),
    ];
    let listed = shown.iter().enumerate().skip(first).take(rows);
    lines.extend(listed.map(|(n, &brush)| {
        let style = match n == picker.selected {
            true => Style::new().add_modifier(Modifier::REVERSED),
            false => Style::new(),
        };
        Line::styled(palette::line(content, tiles, brush), style)
    }));
    if shown.is_empty() {
        lines.push(Line::styled(
            "Nothing matches.",
            Style::new().fg(Color::DarkGray),
        ));
    }
    let title = format!(
        " Pick what to paint ({} of {}) ",
        shown.len(),
        palette::all(content).len()
    );
    Paragraph::new(lines).block(Block::bordered().title(title))
}

/// The bottom bar: the question being typed, or the last message; then
/// the keys that matter now.
fn bar_panel(editor: &Editor) -> Paragraph<'static> {
    let (said, keys) = match &editor.mode {
        Mode::Typing(prompt) => {
            let question = match prompt.asking {
                Asking::Find => "Find (part of an id or name)",
                Asking::Air => "This deck's air: pressure % and °C",
            };
            (
                format!("{question}: {}_", prompt.text),
                "Enter done   Esc cancel",
            )
        }
        Mode::Picking(_) => (
            editor.message.clone(),
            "type to narrow   ↑ ↓ choose   Enter take it   Esc close",
        ),
        Mode::Editing => (
            editor.message.clone(),
            "p pick  Space paint  x erase  / find  u undo  S save  T play  ? keys",
        ),
    };
    let dim = Style::new().fg(Color::DarkGray);
    Paragraph::new(vec![Line::raw(said), Line::styled(keys, dim)]).block(Block::bordered())
}
