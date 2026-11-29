//! The ship's layout, worked out once and kept (M4.3, decision D90).
//!
//! Air and heat move every second, but along paths that depend only on
//! what each tile *is*: which tiles hold air and join up into spaces, the
//! links between neighbouring tiles of air, the hull damage round each
//! space, and which tiles face the outer hull. Those change only when a
//! tile does (a door opens, a wall goes up, a breach is patched), which
//! is rare, so [`Map`] keeps them in a [`Layout`] instead of working them
//! out again every second.
//!
//! Every change to a tile goes through [`Map::place`] (or loading a save,
//! [`Map::rebuild_tiles`]), which throws the layout away. The next second
//! that needs it works it out again from the tiles, so it can never be
//! out of date. It isn't saved: a loaded game works it out on its first
//! second.

use crate::pos::{Dir, Pos, Vertical};
use crate::space::{Space, Survey};

use super::{Map, root};

/// The layout of a map's tiles: see the module comment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Layout {
    /// The tiles of every connected space of air, one space after
    /// another. Each space's tiles are in ascending order, and the spaces
    /// are ordered by their first tile, so the layout never depends on
    /// how it was worked out.
    space_tiles: Vec<usize>,
    /// Where each space starts in `space_tiles`, and its hole area: the
    /// total hole (cm²) of the hull damage beside it.
    spaces: Vec<(usize, u64)>,
    /// For each tile, the number of the space it's in; `None` for solid
    /// tiles.
    space_of: Vec<Option<usize>>,
    /// Every pair of tiles air can move between (see [`Map::air_links`]),
    /// grouped by space (a link joins two tiles of the same space), and
    /// in map order within each. Where each space's links start.
    pub(super) links: Vec<(usize, usize)>,
    link_starts: Vec<usize>,
    /// Every tile of air beside the outer hull, with how many of its four
    /// sides face it, grouped by space the same way, and where each
    /// space's start.
    pub(super) hull: Vec<(usize, u64)>,
    hull_starts: Vec<usize>,
    /// For each space, whether its air is settled: even, with no hull
    /// damage, and untouched since. Settling it again would give exactly
    /// the same air (see [`Map::spread_air`]), so it's skipped.
    pub(super) settled: Vec<bool>,
    /// For each space, whether its heat is still: no heat moved in it
    /// last second (between its tiles, or out through the hull), and
    /// nothing has touched its air or heat since. Its heat would stay
    /// exactly as it is again (see [`Map::spread_heat`]), so it's skipped.
    pub(super) still: Vec<bool>,
    /// Room to work in: each tile's pressure and temperature this second,
    /// filled in only for the spaces whose heat moves.
    scratch: Scratch,
}

/// Each tile's pressure (Pa) and temperature (mK, or `None` for vacuum),
/// worked out at the start of a second's heat moving.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Scratch {
    pub(super) pressure: Vec<u64>,
    pub(super) temperatures: Vec<Option<u64>>,
}

/// What moving the heat in one space needs: its tiles, its links, its
/// tiles beside the hull, and room to work in.
pub(super) type HeatParts<'a> = (
    &'a [usize],
    &'a [(usize, usize)],
    &'a [(usize, u64)],
    &'a mut Scratch,
);

impl Layout {
    /// Whether `other` lays the tiles out the same way: the same spaces,
    /// links and hull, whatever the flags and the room to work in say.
    fn same_shape(&self, other: &Layout) -> bool {
        (&self.space_tiles, &self.spaces, &self.space_of)
            == (&other.space_tiles, &other.spaces, &other.space_of)
            && (&self.links, &self.link_starts) == (&other.links, &other.link_starts)
            && (&self.hull, &self.hull_starts) == (&other.hull, &other.hull_starts)
    }

    /// How many spaces there are.
    pub(super) fn space_count(&self) -> usize {
        self.spaces.len()
    }

    /// Space number `n`'s tiles and its hole area (cm²).
    pub(super) fn space(&self, n: usize) -> (&[usize], u64) {
        let (start, hole) = self.spaces[n];
        let end = self
            .spaces
            .get(n + 1)
            .map_or(self.space_tiles.len(), |&(next, _)| next);
        (&self.space_tiles[start..end], hole)
    }

    /// What moving space number `n`'s heat needs. Taking the layout apart
    /// into its fields lets Rust lend out the scratch to change while the
    /// lists are read: they're different fields, so they can't overlap.
    pub(super) fn heat_parts(&mut self, n: usize) -> HeatParts<'_> {
        let Layout {
            space_tiles,
            spaces,
            links,
            link_starts,
            hull,
            hull_starts,
            scratch,
            ..
        } = self;
        let links = &links[link_starts[n]..link_starts[n + 1]];
        let hull = &hull[hull_starts[n]..hull_starts[n + 1]];
        // `self.space(n)` can't be called now (its fields are lent out),
        // so its tiles are found here the same way.
        let (start, _) = spaces[n];
        let end = spaces
            .get(n + 1)
            .map_or(space_tiles.len(), |&(next, _)| next);
        (&space_tiles[start..end], links, hull, scratch)
    }

    /// Every space, as its tiles and its hole area (cm²).
    pub(super) fn spaces(&self) -> impl Iterator<Item = (&[usize], u64)> {
        let ends = self.spaces.iter().skip(1).map(|&(start, _)| start);
        let ends = ends.chain(std::iter::once(self.space_tiles.len()));
        self.spaces
            .iter()
            .zip(ends)
            .map(|(&(start, hole), end)| (&self.space_tiles[start..end], hole))
    }

    /// Sums up every space as it is in `map`'s air now.
    pub(super) fn survey(&self, map: &Map) -> Survey {
        let spaces = self.spaces().map(|(tiles, hole_cm2)| {
            let air: u64 = tiles.iter().map(|&i| map.air[i].total()).sum();
            // A space has at least one tile, so the division is safe.
            Space {
                tiles: u32::try_from(tiles.len()).unwrap_or(u32::MAX),
                hole_cm2,
                pressure_pa: air / tiles.len() as u64,
            }
        });
        let size = (map.width, map.height, map.depth);
        Survey::new(size, self.space_of.clone(), spaces.collect())
    }
}

/// Sorts `items` into groups by the space `space_of` says each is in,
/// keeping their order within each group, and says where each of the
/// `count` groups starts (with one more start at the end, so group `n`
/// runs from `starts[n]` to `starts[n + 1]`).
///
/// It's a *counting sort*: count each group's items, turn the counts into
/// starts, then drop each item into the next free place in its group.
fn by_space<T: Copy>(
    items: Vec<T>,
    count: usize,
    space_of: impl Fn(&T) -> usize,
) -> (Vec<T>, Vec<usize>) {
    let mut starts = vec![0; count + 1];
    for item in &items {
        starts[space_of(item) + 1] += 1;
    }
    for n in 0..count {
        starts[n + 1] += starts[n];
    }
    let mut next = starts.clone();
    let mut sorted = items.clone();
    for item in items {
        let place = &mut next[space_of(&item)];
        sorted[*place] = item;
        *place += 1;
    }
    (sorted, starts)
}

/// Something a map keeps that's worked out from its tiles (its layout,
/// or its wiring), or nothing if they've changed since. Two maps are
/// equal whatever they keep: it only repeats what the tiles already say.
///
/// `<T>` makes it *generic*: one definition that works for any type
/// `T`, so `Kept<Layout>` and `Kept<Wiring>` are both this.
#[derive(Clone)]
pub(crate) struct Kept<T>(pub(crate) Option<T>);

// Written out rather than derived: deriving `Default` would ask for `T`
// to have a default too, which an empty `Option` doesn't need.
impl<T> Default for Kept<T> {
    fn default() -> Self {
        Kept(None)
    }
}

impl<T> PartialEq for Kept<T> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl<T> Eq for Kept<T> {}

/// Says only whether there's something kept: printing all of it would
/// bury the rest of the map.
impl<T> std::fmt::Debug for Kept<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let state = if self.0.is_some() { "kept" } else { "stale" };
        write!(f, "Kept({state})")
    }
}

impl Map {
    /// The layout, worked out again first if a tile has changed. It's
    /// taken out of the map, so the caller can change the map's air and
    /// heat while reading it; [`Map::keep_layout`] puts it back.
    pub(super) fn take_layout(&mut self) -> Layout {
        self.layout
            .0
            .take()
            .unwrap_or_else(|| self.work_out_layout())
    }

    /// Works the layout out now if there's none kept, so that later
    /// surveys read it rather than each working one out (D90).
    pub(crate) fn refresh_layout(&mut self) {
        let layout = self.take_layout();
        self.keep_layout(layout);
    }

    /// Puts back the layout [`Map::take_layout`] took.
    pub(super) fn keep_layout(&mut self, layout: Layout) {
        self.layout.0 = Some(layout);
    }

    // The three notices below are how `Map`'s own code says what it just
    // changed; see "What a map keeps" on `Map`. Each must be called by
    // any code here that writes the fields it names.

    /// Notice: what a tile *is* changed (`tiles`, `structure`). Throws
    /// the layout away, and the wiring too, since what a structure
    /// supplies or draws, and whether it's working, depend on it.
    pub(super) fn tiles_changed(&mut self) {
        self.layout.0 = None;
        self.wiring.0 = None;
    }

    /// Notice: the air in tile `i` changed (`air`, and so its pressure
    /// and temperature). Its space is no longer settled or still. (With
    /// no layout kept there's nothing to mark: a new layout starts every
    /// space unsettled and moving.)
    pub(super) fn air_changed(&mut self, i: usize) {
        // A let-chain: each `let` must match for the body to run.
        if let Some(layout) = &mut self.layout.0
            && let Some(n) = layout.space_of[i]
        {
            layout.settled[n] = false;
            layout.still[n] = false;
        }
    }

    /// Notice: the heat in tile `i` changed (`heat`, warmer or colder),
    /// with its air as it was. Its space is no longer still.
    pub(super) fn heat_changed(&mut self, i: usize) {
        if let Some(layout) = &mut self.layout.0
            && let Some(n) = layout.space_of[i]
        {
            layout.still[n] = false;
        }
    }

    /// Checks that what the map keeps is right (`World::check_kept` uses
    /// it, for the tests): a kept layout is the one the tiles give now, a
    /// space marked settled would split into exactly the same air again,
    /// and one marked still would move no heat. The flags are tried on a
    /// copy of the map, so nothing changes here.
    pub(crate) fn check_kept(&self) -> Result<(), String> {
        let Some(kept) = &self.layout.0 else {
            return Ok(());
        };
        if !kept.same_shape(&self.work_out_layout()) {
            return Err("the kept layout isn't what the tiles give now".into());
        }
        let mut copy = self.clone();
        let mut layout = kept.clone();
        for n in 0..kept.space_count() {
            let (space, hole) = kept.space(n);
            if kept.settled[n] {
                copy.settle(space, hole);
            }
            if kept.still[n] && copy.spread_heat_in(&mut layout, n) {
                return Err(format!("heat moved in still space {n}"));
            }
        }
        // Settling a settled space, or moving a still one's heat, must
        // have changed nothing at all.
        match copy.air == self.air && copy.heat == self.heat {
            true => Ok(()),
            false => Err("a settled or still space changed when worked again".into()),
        }
    }

    /// Whether the map has a layout kept, for tests.
    #[cfg(test)]
    pub(crate) fn has_layout(&self) -> bool {
        self.layout.0.is_some()
    }

    /// Works the layout out from the tiles.
    pub(super) fn work_out_layout(&self) -> Layout {
        let links = self.air_links();
        let mut layout = Layout {
            space_of: vec![None; self.tiles.len()],
            hull: (0..self.tiles.len())
                .map(|i| (i, self.hull_faces(i)))
                .filter(|&(_, faces)| faces > 0)
                .collect(),
            ..Layout::default()
        };
        for (number, tiles) in self.connected_spaces(&links).into_iter().enumerate() {
            layout
                .spaces
                .push((layout.space_tiles.len(), self.hole_area_around(&tiles)));
            for &i in &tiles {
                layout.space_of[i] = Some(number);
            }
            layout.space_tiles.extend(tiles);
        }
        let count = layout.spaces.len();
        let space_of = |i: usize| layout.space_of[i].expect("a tile of air is in a space");
        (layout.links, layout.link_starts) = by_space(links, count, |&(a, _)| space_of(a));
        let hull = std::mem::take(&mut layout.hull);
        (layout.hull, layout.hull_starts) = by_space(hull, count, |&(i, _)| space_of(i));
        layout.settled = vec![false; count];
        layout.still = vec![false; count];
        layout.scratch = Scratch {
            pressure: vec![0; self.tiles.len()],
            temperatures: vec![None; self.tiles.len()],
        };
        layout
    }

    /// How many of tile `i`'s four sides face the outer hull: the solid
    /// tiles around the map's border, which have deep space behind them.
    /// Only tiles with air lose heat, so other tiles count none.
    pub(super) fn hull_faces(&self, i: usize) -> u64 {
        if !self.tiles[i].holds_air() {
            return 0;
        }
        let p = self.pos_of(i);
        let sides = [Dir::North, Dir::East, Dir::South, Dir::West].map(|d| p.step(d));
        sides.into_iter().filter(|&q| self.is_outer_hull(q)).count() as u64
    }

    /// The total hole area (cm²) of the hull damage touching `space`: every
    /// cracked or breached tile beside one of its tiles, each counted once.
    pub(super) fn hole_area_around(&self, space: &[usize]) -> u64 {
        let mut holes: Vec<usize> = space.iter().flat_map(|&i| self.damage_beside(i)).collect();
        holes.sort_unstable();
        holes.dedup();
        holes.iter().map(|&h| self.tiles[h].hole_cm2()).sum()
    }

    /// The hull-damage tiles on the four sides of tile `i` (same deck).
    fn damage_beside(&self, i: usize) -> Vec<usize> {
        let p = self.pos_of(i);
        let sides = [Dir::North, Dir::East, Dir::South, Dir::West].map(|d| p.step(d));
        sides
            .into_iter()
            .filter_map(|q| self.index(q))
            .filter(|&q| self.tiles[q].hole_cm2() > 0)
            .collect()
    }

    /// Every connected open space, joined by `links`, as lists of indexes
    /// into `air`. Each list is in ascending order and the lists are
    /// ordered by their first tile.
    ///
    /// It uses *union-find*: every tile starts as its own group, and each
    /// link between two tiles merges their groups. `root` follows a tile's
    /// chain of parents up to the tile that names its group.
    fn connected_spaces(&self, links: &[(usize, usize)]) -> Vec<Vec<usize>> {
        let mut parent: Vec<usize> = (0..self.air.len()).collect();
        for &(a, b) in links {
            let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
            // Point the larger root at the smaller one: always the same
            // choice, whatever order the links come in.
            parent[ra.max(rb)] = ra.min(rb);
        }
        let mut group_of_root: Vec<Option<usize>> = vec![None; self.air.len()];
        let mut spaces: Vec<Vec<usize>> = Vec::new();
        for i in (0..self.air.len()).filter(|&i| self.tiles[i].holds_air()) {
            let r = root(&mut parent, i);
            let group = *group_of_root[r].get_or_insert_with(|| {
                spaces.push(Vec::new());
                spaces.len() - 1
            });
            spaces[group].push(i);
        }
        spaces
    }

    /// Every pair of tiles air can move between, as indexes into `air`.
    /// Each pair is listed once: a tile links to its east and south
    /// neighbours, and to the deck above if it's a ladder up.
    fn air_links(&self) -> Vec<(usize, usize)> {
        self.positions().flat_map(|p| self.links_from(p)).collect()
    }

    fn links_from(&self, p: Pos) -> Vec<(usize, usize)> {
        let Some(from) = self.air_index(p) else {
            return Vec::new();
        };
        let mut targets = vec![Pos::new(p.x + 1, p.y, p.z), Pos::new(p.x, p.y + 1, p.z)];
        if self.get(p).and_then(|t| t.climb) == Some(Vertical::Up) {
            targets.push(p.climb(Vertical::Up));
        }
        targets
            .into_iter()
            .filter_map(|t| Some((from, self.air_index(t)?)))
            .collect()
    }

    /// The index of `p` in `air`, if `p` is on the map and can hold air.
    pub(super) fn air_index(&self, p: Pos) -> Option<usize> {
        self.get(p).filter(|tile| tile.holds_air())?;
        self.index(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::air::Mix;
    use crate::map::Tile;

    /// A 6 × 3 deck with two rooms of air, `#..#.#` in the middle row,
    /// the west one beside a crack in the north wall.
    fn two_rooms() -> Map {
        let mut map = Map::filled(6, 3, 1, Tile::WALL);
        for x in [1, 2, 4] {
            map.place(Pos::new(x, 1, 0), 0, Tile::FLOOR);
        }
        map.place(Pos::new(1, 0, 0), 0, Tile::CRACK);
        map.fill_deck_air(0, Mix::STANDARD);
        map
    }

    #[test]
    fn the_layout_lists_each_space_its_holes_links_and_hull_faces() {
        let map = two_rooms();
        let layout = map.work_out_layout();
        let spaces: Vec<(&[usize], u64)> = layout.spaces().collect();
        assert_eq!(spaces, [(&[7, 8][..], 4), (&[10][..], 0)]);
        assert_eq!(layout.links, [(7, 8)]);
        // Every tile of air here touches the hull (the border) on its
        // north and south sides, and the end ones on the west or east;
        // the crack is part of the hull too.
        assert_eq!(layout.hull, [(7, 3), (8, 2), (10, 3)]);
        assert_eq!(map.survey(), layout.survey(&map));
    }

    #[test]
    fn a_map_with_no_air_has_an_empty_layout() {
        let map = Map::filled(3, 3, 1, Tile::WALL);
        let layout = map.work_out_layout();
        assert_eq!(layout.spaces().count(), 0);
        assert!(layout.links.is_empty() && layout.hull.is_empty());
    }

    #[test]
    fn the_layout_is_kept_until_a_tile_changes() {
        let mut map = two_rooms();
        assert!(!map.has_layout(), "a new map has none yet");
        map.spread_air();
        assert!(map.has_layout(), "the first second works it out");
        map.spread_heat();
        map.set_air(Pos::new(1, 1, 0), Mix::VACUUM);
        map.add_heat(Pos::new(2, 1, 0), 10);
        assert!(map.has_layout(), "changing the air leaves it");
        // Knocking the wall between the rooms down joins them into one.
        map.place(Pos::new(3, 1, 0), 0, Tile::FLOOR);
        assert!(!map.has_layout(), "a tile changed");
        assert_eq!(map.survey().at(Pos::new(4, 1, 0)).map(|s| s.tiles), Some(4));
        map.spread_air();
        assert!(map.has_layout());
        assert_eq!(map.take_layout(), map.work_out_layout());
    }

    #[test]
    fn a_settled_space_is_skipped_until_its_air_is_touched() {
        let mut map = two_rooms();
        map.place(Pos::new(1, 0, 0), 0, Tile::WALL); // no crack
        map.spread_air();
        let settled = |map: &mut Map| {
            let layout = map.take_layout();
            map.keep_layout(layout.clone());
            layout.settled
        };
        assert_eq!(settled(&mut map), [true, true]);
        // Touching the air in the west room unsettles it, and the next
        // second it evens out again.
        map.set_air(Pos::new(1, 1, 0), Mix::VACUUM);
        assert_eq!(settled(&mut map), [false, true]);
        map.spread_air();
        let total = |x| map.air(Pos::new(x, 1, 0)).unwrap().total();
        // Even, to the pascal of each gas left over when it splits.
        assert!(
            total(1).abs_diff(total(2)) <= 3,
            "{} {}",
            total(1),
            total(2)
        );
        map.convert_air(Pos::new(4, 1, 0), 10, false);
        assert_eq!(
            settled(&mut map),
            [true, false],
            "breathing in the east one"
        );
        // A space beside hull damage never settles: it's always venting.
        let mut holed = two_rooms();
        holed.spread_air();
        assert_eq!(settled(&mut holed), [false, true]);
        // Outside any space (a solid tile), there's nothing to unsettle.
        holed.set_air(Pos::new(0, 0, 0), Mix::VACUUM);
        assert_eq!(settled(&mut holed), [false, true]);
    }

    #[test]
    fn items_are_grouped_by_space_keeping_their_order() {
        let items = [(1, 'a'), (0, 'b'), (1, 'c'), (0, 'd'), (1, 'e')];
        let (sorted, starts) = by_space(items.to_vec(), 3, |&(n, _)| n);
        let letters: String = sorted.iter().map(|&(_, c)| c).collect();
        assert_eq!(letters, "bdace");
        assert_eq!(starts, [0, 2, 5, 5], "space 2 has none");
    }

    #[test]
    fn heat_that_has_stopped_moving_is_skipped_until_it_is_touched() {
        // A room away from the hull, all at one temperature: nothing moves.
        let mut map = Map::filled(7, 5, 1, Tile::WALL);
        for x in 2..5 {
            map.place(Pos::new(x, 2, 0), 0, Tile::FLOOR);
        }
        map.fill_deck_air(0, Mix::STANDARD);
        let still = |map: &mut Map| {
            let layout = map.take_layout();
            map.keep_layout(layout.clone());
            layout.still
        };
        map.spread_air();
        assert_eq!(still(&mut map), [false], "the air just moved");
        map.spread_heat();
        assert_eq!(still(&mut map), [true]);
        let start = map.clone();
        map.spread_air();
        map.spread_heat();
        assert_eq!(map, start, "a still, settled room stays exactly as it is");
        // A machine's warmth starts heat moving again, and it moves.
        map.add_heat(Pos::new(2, 2, 0), 100);
        assert_eq!(still(&mut map), [false]);
        let warm = map.temperature(Pos::new(2, 2, 0));
        map.spread_heat();
        assert_eq!(still(&mut map), [false], "heat moved");
        assert!(map.temperature(Pos::new(2, 2, 0)) < warm);
        map.set_temperature(Pos::new(4, 2, 0), 300_000);
        map.convert_air(Pos::new(3, 2, 0), 1, false);
        assert_eq!(still(&mut map), [false]);
        // A room against the hull loses heat every second: never still.
        let mut hulled = two_rooms();
        hulled.spread_heat();
        assert_eq!(still(&mut hulled), [false, false]);
    }

    #[test]
    fn a_change_made_without_its_notice_is_caught_as_stale() {
        // Code in this module can write a field without giving the
        // notice; `check_kept` is what catches that. A sealed room away
        // from the hull, so its air settles and its heat goes still.
        let mut map = Map::filled(7, 5, 1, Tile::WALL);
        for x in 2..5 {
            map.place(Pos::new(x, 2, 0), 0, Tile::FLOOR);
        }
        map.fill_deck_air(0, Mix::STANDARD);
        assert_eq!(map.check_kept(), Ok(()), "nothing kept yet");
        map.spread_air();
        map.spread_heat();
        assert_eq!(map.check_kept(), Ok(()));
        let i = map.index_of(Pos::new(3, 2, 0)).unwrap();
        let mut heat = map.clone();
        heat.heat[i] += 1_000_000;
        let err = heat.check_kept().unwrap_err();
        assert!(err.contains("heat moved in still space 0"), "{err}");
        let mut air = map.clone();
        air.air[i] = Mix::VACUUM;
        air.heat[i] = 0;
        let err = air.check_kept().unwrap_err();
        assert!(err.contains("a settled or still space changed"), "{err}");
        let mut tiles = map.clone();
        tiles.tiles[i] = Tile::WALL;
        let err = tiles.check_kept().unwrap_err();
        assert!(err.contains("the kept layout"), "{err}");
    }

    #[test]
    fn a_loaded_map_works_its_layout_out_again() {
        let mut map = two_rooms();
        map.spread_air();
        let text = serde_json::to_string(&map).unwrap();
        let mut loaded: Map = serde_json::from_str(&text).unwrap();
        loaded.rebuild_tiles(|_| Some(Tile::FLOOR)).unwrap();
        assert!(!loaded.has_layout(), "a layout is never saved");
        // Rebuilding the tiles forgets any layout, too.
        map.rebuild_tiles(|_| Some(Tile::FLOOR)).unwrap();
        assert!(!map.has_layout());
    }

    #[test]
    fn maps_are_equal_whatever_their_layouts_and_print_only_its_state() {
        let mut kept = two_rooms();
        let stale = kept.clone();
        kept.keep_layout(kept.work_out_layout());
        assert_eq!(kept, stale);
        assert_eq!(format!("{:?}", kept.layout), "Kept(kept)");
        assert_eq!(format!("{:?}", stale.layout), "Kept(stale)");
    }
}
