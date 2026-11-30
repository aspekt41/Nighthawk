//! The benchmark ship (M4.3, decision D90): a stand-in, built in code, for
//! the bigger ship M4.4 will bring. It isn't shipped content: the
//! benchmark (`examples/bench_sleep.rs`) and the equivalence test
//! (`tests/equivalence.rs`) build it from this file.
//!
//! Five decks of 64 × 32 tiles. Each deck is a grid of 9 × 4 small rooms
//! (6 × 6 inside, joined by doors, some open and some shut) above a long
//! corridor, with two atriums where four rooms run together. Ladders join
//! the corridors of neighbouring decks. One room on the middle deck has a
//! hull crack and vents. On the bottom deck, a lit bunk room holds the
//! player beside a bunk, with a running generator wired to its lights, a
//! space heater, an oxygen scrubber, a battery bank, and lights along the
//! corridor: everything to sleep a full night without waking.
//!
//! It uses the shipped content's ids, so it's read with the real `data/`.

/// Width, height and number of decks.
pub const WIDTH: usize = 64;
pub const HEIGHT: usize = 32;
pub const DECKS: usize = 5;

/// Room cells are 7 tiles: 6 inside and a wall.
const CELL: usize = 7;
const ROOM_COLUMNS: usize = 9;
const ROOM_ROWS: usize = 4;

/// Where the corridor runs, under the rooms.
const CORRIDOR_Y: usize = CELL * ROOM_ROWS + 1;

/// The atriums: `(first column, first row)` of a 2 × 2 block of rooms.
const ATRIUMS: [(usize, usize); 2] = [(1, 0), (6, 2)];

/// The bunk room's cell, on deck 0, and the room with the crack, on deck 2.
const BUNK_ROOM: (usize, usize) = (4, 1);
const CRACKED_ROOM: (usize, usize, usize) = (5, 0, 2);

/// Deck temperatures (°C) and air pressure (percent), bottom to top: the
/// upper decks are cold, so heat moves between them and down the ladders.
const TEMPERATURES: [i32; DECKS] = [20, 14, 8, -5, -20];
const PRESSURES: [u32; DECKS] = [100, 100, 100, 100, 60];

/// The legend, in the shipped content's ids.
const LEGEND: &str = r##"{
    "@": "deck_plating", ".": "deck_plating", "#": "bulkhead", "H": "hull_plating",
    ">": "ladder_up", "<": "ladder_down", "+": "door", "o": "door_open",
    "x": "hull_crack", "l": "circuit_light", "E": "emergency_light",
    "G": "emergency_generator",
    "=": { "structure": "deck_plating", "furniture": "bunk" },
    "h": { "structure": "deck_plating", "furniture": "space_heater" },
    "S": { "structure": "deck_plating", "furniture": "oxygen_scrubber" },
    "b": { "structure": "deck_plating", "furniture": "battery_bank" }
}"##;

/// The benchmark ship as map JSON.
pub fn json() -> String {
    let decks: Vec<String> = (0..DECKS).map(deck_json).collect();
    format!(
        r#"{{ "id": "bench", "name": "Benchmark ship",
             "legend": {LEGEND},
             "wiring_legend": {{ "=": "cable" }},
             "player_wears": [ {{ "item": "jumpsuit" }}, {{ "item": "deck_shoes" }} ],
             "decks": [ {} ] }}"#,
        decks.join(", ")
    )
}

/// One deck as JSON: its rows, wiring, temperature and pressure.
fn deck_json(z: usize) -> String {
    let rows = to_strings(&deck(z));
    let wiring = to_strings(&wiring(z));
    format!(
        r#"{{ "rows": {rows:?}, "wiring": {wiring:?},
             "temperature": {}, "pressure": {} }}"#,
        TEMPERATURES[z], PRESSURES[z]
    )
}

fn to_strings(grid: &[Vec<char>]) -> Vec<String> {
    grid.iter().map(|row| row.iter().collect()).collect()
}

/// The tiles of deck `z`.
pub fn deck(z: usize) -> Vec<Vec<char>> {
    let mut g = vec![vec!['#'; WIDTH]; HEIGHT];
    for r in 0..ROOM_ROWS {
        for c in 0..ROOM_COLUMNS {
            fill(&mut g, interior(c, r), '.');
        }
    }
    for (c, r) in ATRIUMS {
        let (x0, y0, _, _) = interior(c, r);
        let (_, _, x1, y1) = interior(c + 1, r + 1);
        fill(&mut g, (x0, y0, x1, y1), '.');
    }
    fill(&mut g, (1, CORRIDOR_Y, WIDTH - 2, HEIGHT - 2), '.');
    doors(&mut g, z);
    corridor(&mut g, z);
    hull(&mut g);
    if z == 0 {
        bunk_room(&mut g);
    }
    if z == CRACKED_ROOM.2 {
        let (x0, _, _, _) = interior(CRACKED_ROOM.0, CRACKED_ROOM.1);
        g[0][x0 + 2] = 'x';
    }
    g
}

/// The first and last column and row inside room `(c, r)`.
fn interior(c: usize, r: usize) -> (usize, usize, usize, usize) {
    let (x, y) = (CELL * c + 1, CELL * r + 1);
    (x, y, x + CELL - 2, y + CELL - 2)
}

fn fill(g: &mut [Vec<char>], (x0, y0, x1, y1): (usize, usize, usize, usize), ch: char) {
    for row in &mut g[y0..=y1] {
        for tile in &mut row[x0..=x1] {
            *tile = ch;
        }
    }
}

/// A door in the middle of each wall between rooms, and from the bottom
/// row of rooms into the corridor: open or shut by a fixed pattern. The
/// bunk room and the cracked room keep theirs shut. Walls inside an
/// atrium are floor already and get no door.
fn doors(g: &mut [Vec<char>], z: usize) {
    for r in 0..ROOM_ROWS {
        for c in 0..ROOM_COLUMNS {
            let (x0, y0, _, _) = interior(c, r);
            if c + 1 < ROOM_COLUMNS {
                door(
                    g,
                    (x0 + CELL - 1, y0 + 2),
                    shut_at(z, &[(c, r), (c + 1, r)], 0),
                );
            }
            // The bottom row's doors open into the corridor.
            door(
                g,
                (x0 + 2, y0 + CELL - 1),
                shut_at(z, &[(c, r), (c, r + 1)], 1),
            );
        }
    }
}

/// Whether a door between `rooms` on deck `z` is shut.
fn shut_at(z: usize, rooms: &[(usize, usize)], across: usize) -> bool {
    let (c, r) = rooms[0];
    let kept_shut = rooms
        .iter()
        .any(|&(rc, rr)| (rc, rr) == BUNK_ROOM && z == 0 || (rc, rr, z) == CRACKED_ROOM);
    kept_shut || !(c * 2 + r * 5 + z + across).is_multiple_of(3)
}

fn door(g: &mut [Vec<char>], (x, y): (usize, usize), shut: bool) {
    if g[y][x] == '#' {
        g[y][x] = if shut { '+' } else { 'o' };
    }
}

/// The corridor's ladders (two up to the deck above, two down to the deck
/// below, each pair in its own place) and its lights in the wall above it:
/// wired lights on deck 0, emergency lights elsewhere.
fn corridor(g: &mut [Vec<char>], z: usize) {
    if z + 1 < DECKS {
        for x in ladders(z) {
            g[CORRIDOR_Y][x] = '>';
        }
    }
    if z > 0 {
        for x in ladders(z - 1) {
            g[CORRIDOR_Y][x] = '<';
        }
    }
    let light = if z == 0 { 'l' } else { 'E' };
    for c in 0..ROOM_COLUMNS {
        g[CORRIDOR_Y - 1][CELL * c + 5] = light;
    }
}

/// The columns of the ladders from deck `z` up to `z + 1`.
fn ladders(z: usize) -> [usize; 2] {
    [2 + 4 * z, 40 + 4 * z]
}

/// The outer hull, all round the border.
fn hull(g: &mut [Vec<char>]) {
    for (y, row) in g.iter_mut().enumerate() {
        for (x, tile) in row.iter_mut().enumerate() {
            if x == 0 || y == 0 || x == WIDTH - 1 || y == HEIGHT - 1 {
                *tile = 'H';
            }
        }
    }
}

/// The bunk room: lights in all four walls, the generator in the top
/// wall, the bunk with the player beside it, a heater, a scrubber and a
/// battery bank.
fn bunk_room(g: &mut [Vec<char>]) {
    let (x0, y0, x1, y1) = interior(BUNK_ROOM.0, BUNK_ROOM.1);
    for (x, y) in [
        (x0 - 1, y0 + 1),
        (x0 - 1, y0 + 4),
        (x1 + 1, y0 + 1),
        (x1 + 1, y0 + 4),
        (x0 + 1, y0 - 1),
        (x0 + 4, y0 - 1),
        (x0 + 4, y1 + 1),
    ] {
        g[y][x] = 'l';
    }
    g[y0 - 1][x0 + 3] = 'G';
    g[y0 + 2][x0 + 1] = '=';
    g[y0 + 2][x0 + 2] = '=';
    g[y0 + 2][x0 + 3] = '@';
    g[y0 + 3][x0] = 'h';
    g[y0 + 3][x1] = 'S';
    g[y1][x1] = 'b';
}

/// The cable on deck `z`: on deck 0, a ring round the inside of the bunk
/// room (under its furniture and beside every machine in its walls, with
/// a stub into each), a run down to the corridor, and the length of the
/// corridor under its lights. Other decks have none.
pub fn wiring(z: usize) -> Vec<Vec<char>> {
    let mut w = vec![vec![' '; WIDTH]; HEIGHT];
    if z != 0 {
        return w;
    }
    let tiles = deck(0);
    let (x0, y0, x1, y1) = interior(BUNK_ROOM.0, BUNK_ROOM.1);
    fill(&mut w, (x0, y0, x1, y0), '=');
    fill(&mut w, (x0, y1, x1, y1), '=');
    fill(&mut w, (x0, y0, x0, y1), '=');
    fill(&mut w, (x1, y0, x1, y1), '=');
    for y in y0 - 1..=y1 + 1 {
        for x in x0 - 1..=x1 + 1 {
            if matches!(tiles[y][x], 'l' | 'G') {
                w[y][x] = '=';
            }
        }
    }
    for row in &mut w[y1..=CORRIDOR_Y] {
        row[x0 + 1] = '=';
    }
    for x in 1..WIDTH - 1 {
        w[CORRIDOR_Y][x] = '=';
        if tiles[CORRIDOR_Y - 1][x] == 'l' {
            w[CORRIDOR_Y - 1][x] = '=';
        }
    }
    w
}
