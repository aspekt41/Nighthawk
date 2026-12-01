-- The ship database: one ship, as tables you can ask questions of.
--
-- One file holds one ship: either a map as drawn in data/maps/ (source
-- 'map'), or a game in progress read from a save (source 'save'). Every
-- position is (x, y, z): x across, y down, z the deck, 0 the lowest.
--
-- Things refer to content by its id ('deck_plating', 'locker'), never by
-- the sim's internal numbers, so a query reads like the data files.

-- What the file is: one row.
CREATE TABLE ship (
    id       TEXT NOT NULL,        -- the map's id, like 'nighthawk'
    name     TEXT NOT NULL,        -- 'The Nighthawk'
    source   TEXT NOT NULL CHECK (source IN ('map', 'save')),
    player_x INTEGER NOT NULL,     -- where the player starts, or stands
    player_y INTEGER NOT NULL,
    player_z INTEGER NOT NULL,
    seconds  INTEGER NOT NULL      -- game time; 0 for a map
);

-- The lines the log opens with on a new game (maps only), in order.
CREATE TABLE intro (
    line INTEGER PRIMARY KEY,
    text TEXT NOT NULL
);

-- The content the ship uses, so a query can name things.
CREATE TABLE materials (
    id   TEXT PRIMARY KEY,
    name TEXT NOT NULL
);
CREATE TABLE structure_kinds (
    id           TEXT PRIMARY KEY,
    name         TEXT NOT NULL,
    material     TEXT NOT NULL REFERENCES materials (id),
    walkable     INTEGER NOT NULL,
    holds_air    INTEGER NOT NULL,
    blocks_sight INTEGER NOT NULL
);
CREATE TABLE furniture_kinds (
    id       TEXT PRIMARY KEY,
    name     TEXT NOT NULL,
    material TEXT NOT NULL REFERENCES materials (id),
    width    INTEGER NOT NULL,     -- tiles across, before turning
    height   INTEGER NOT NULL,
    holds_ml INTEGER NOT NULL      -- 0 for something that isn't a container
);
CREATE TABLE item_kinds (
    id        TEXT PRIMARY KEY,
    name      TEXT NOT NULL,
    material  TEXT NOT NULL REFERENCES materials (id),
    volume_ml INTEGER NOT NULL
);
CREATE TABLE cable_kinds (
    id   TEXT PRIMARY KEY,
    name TEXT NOT NULL
);

-- How the terminal game draws each kind of thing, from its tile set
-- (data/tui/tiles.json): the content itself says what things are, not how
-- they look. Empty if the data folder has no tile set.
CREATE TABLE kind_glyphs (
    kind  TEXT NOT NULL CHECK (kind IN ('structure', 'furniture', 'item', 'cable')),
    id    TEXT NOT NULL,       -- the content id, like 'bulkhead'
    glyph TEXT NOT NULL,
    PRIMARY KEY (kind, id)
);

-- Each deck. A map gives each deck one starting pressure and temperature;
-- a save has the air of every tile instead (in `tiles`), so these are NULL.
CREATE TABLE decks (
    z                INTEGER PRIMARY KEY,
    name             TEXT NOT NULL,
    width            INTEGER NOT NULL,
    height           INTEGER NOT NULL,
    pressure_percent INTEGER,      -- of normal ship air, 0 to 200
    temperature_c    INTEGER       -- NULL in vacuum, where it means nothing
);

-- Every tile: what it is, what it's made of, the cable run through it, how
-- worn they are, and its air. Air columns are NULL where a tile holds none.
CREATE TABLE tiles (
    x               INTEGER NOT NULL,
    y               INTEGER NOT NULL,
    z               INTEGER NOT NULL REFERENCES decks (z),
    structure       TEXT NOT NULL REFERENCES structure_kinds (id),
    material        TEXT NOT NULL REFERENCES materials (id),
    cable           TEXT REFERENCES cable_kinds (id),
    condition       INTEGER NOT NULL,   -- out of 1,000,000 (CONDITION_FULL)
    cable_condition INTEGER NOT NULL,
    room            INTEGER,            -- which connected air space it's in
    o2_pa           INTEGER,
    n2_pa           INTEGER,
    co2_pa          INTEGER,
    temperature_mk  INTEGER,            -- millikelvin, like the sim
    PRIMARY KEY (z, y, x)
) WITHOUT ROWID;

-- Every piece of furniture, at its top-left tile.
CREATE TABLE furniture (
    id        INTEGER PRIMARY KEY,
    kind      TEXT NOT NULL REFERENCES furniture_kinds (id),
    material  TEXT NOT NULL REFERENCES materials (id),
    x         INTEGER NOT NULL,
    y         INTEGER NOT NULL,
    z         INTEGER NOT NULL,
    turned    INTEGER NOT NULL DEFAULT 0,  -- a quarter turn: width and height swap
    stored_j  INTEGER NOT NULL DEFAULT 0,  -- a battery bank's charge
    condition INTEGER NOT NULL
);

-- Every item, one row each (four scrap are four rows), in exactly one place:
--   on the floor at (x, y, z);
--   inside a piece of furniture;
--   inside another item: in its pocket number `pocket`, or, with `pocket`
--     NULL, in its cell slot (a torch's power cell, a hood's canister);
--   worn by the player, `worn` saying in what order.
-- `id` order is the order the sim keeps things in, which matters (the top
-- of a pile is the last one).
CREATE TABLE items (
    id        INTEGER PRIMARY KEY,
    kind      TEXT NOT NULL REFERENCES item_kinds (id),
    material  TEXT NOT NULL REFERENCES materials (id),
    charge_j  INTEGER NOT NULL DEFAULT 0,  -- a power cell's energy
    o2_ml     INTEGER NOT NULL DEFAULT 0,  -- an O2 canister's oxygen
    is_on     INTEGER NOT NULL DEFAULT 0,  -- a lamp switched on
    x         INTEGER,
    y         INTEGER,
    z         INTEGER,
    furniture INTEGER REFERENCES furniture (id),
    parent    INTEGER REFERENCES items (id),
    pocket    INTEGER,
    worn      INTEGER,
    CHECK ((x IS NOT NULL) + (furniture IS NOT NULL)
           + (parent IS NOT NULL) + (worn IS NOT NULL) = 1)
);
CREATE INDEX items_by_kind ON items (kind);
CREATE INDEX items_by_furniture ON items (furniture);
CREATE INDEX items_by_parent ON items (parent);
CREATE INDEX furniture_by_kind ON furniture (kind);

-- Each item with the outermost thing that holds it, however deep it's
-- nested: a cell in a torch in a pocket of a suit in a locker has the
-- locker's place. `place` is 'floor', 'furniture' or 'worn'; (x, y, z) is
-- the tile (for furniture, its top-left; for worn things, the player's).
CREATE VIEW item_places AS
WITH RECURSIVE outer_of (item, holder) AS (
    SELECT id, id FROM items
    UNION ALL
    SELECT outer_of.item, items.parent
    FROM outer_of JOIN items ON items.id = outer_of.holder
    WHERE items.parent IS NOT NULL
)
SELECT
    i.id, i.kind, i.material, i.charge_j, i.o2_ml,
    i.parent AS inside_item,
    CASE WHEN top.x IS NOT NULL THEN 'floor'
         WHEN top.furniture IS NOT NULL THEN 'furniture'
         ELSE 'worn' END AS place,
    top.furniture,
    f.kind AS furniture_kind,
    COALESCE(top.x, f.x, s.player_x) AS x,
    COALESCE(top.y, f.y, s.player_y) AS y,
    COALESCE(top.z, f.z, s.player_z) AS z
FROM outer_of
JOIN items i ON i.id = outer_of.item
JOIN items top ON top.id = outer_of.holder AND top.parent IS NULL
LEFT JOIN furniture f ON f.id = top.furniture
CROSS JOIN ship s;

-- Every tile each piece of furniture covers (a locker two tiles wide has
-- two rows here).
CREATE VIEW furniture_tiles AS
WITH RECURSIVE offsets (n) AS (
    SELECT 0 UNION ALL SELECT n + 1 FROM offsets WHERE n < 15
)
SELECT f.id AS furniture, f.kind, f.x + dx.n AS x, f.y + dy.n AS y, f.z
FROM furniture f
JOIN furniture_kinds k ON k.id = f.kind
JOIN offsets dx ON dx.n < (CASE WHEN f.turned THEN k.height ELSE k.width END)
JOIN offsets dy ON dy.n < (CASE WHEN f.turned THEN k.width ELSE k.height END);

-- Each connected air space: how many tiles, its mean pressure (kPa) and
-- temperature (°C), and its CO2 share. A sealed room is one space.
CREATE VIEW rooms AS
SELECT
    room, min(z) AS z, group_concat(DISTINCT z) AS decks, count(*) AS tiles,
    round(avg(o2_pa + n2_pa + co2_pa) / 1000.0, 1) AS kpa,
    round(avg(temperature_mk) / 1000.0 - 273.15, 1) AS celsius,
    round(100.0 * sum(co2_pa) / max(1, sum(o2_pa + n2_pa + co2_pa)), 2) AS co2_percent
FROM tiles WHERE room IS NOT NULL
GROUP BY room;

-- What to draw on each tile, as the game's map would at a glance: the
-- player, else furniture, else the last item dropped there, else the
-- structure. Anything the tile set has no glyph for is drawn '?'.
CREATE VIEW glyphs AS
WITH covered AS (
    SELECT ft.x, ft.y, ft.z, min(COALESCE(g.glyph, '?')) AS glyph
    FROM furniture_tiles ft
    LEFT JOIN kind_glyphs g ON g.kind = 'furniture' AND g.id = ft.kind
    GROUP BY ft.x, ft.y, ft.z
),
top_items AS (
    SELECT i.x, i.y, i.z, COALESCE(g.glyph, '?') AS glyph, max(i.id) AS id
    FROM items i
    LEFT JOIN kind_glyphs g ON g.kind = 'item' AND g.id = i.kind
    WHERE i.x IS NOT NULL
    GROUP BY i.x, i.y, i.z
)
SELECT t.x, t.y, t.z,
    CASE WHEN s.player_x = t.x AND s.player_y = t.y AND s.player_z = t.z THEN '@'
         ELSE COALESCE(c.glyph, ti.glyph, g.glyph, '?') END AS glyph
FROM tiles t
CROSS JOIN ship s
LEFT JOIN kind_glyphs g ON g.kind = 'structure' AND g.id = t.structure
LEFT JOIN covered c ON c.x = t.x AND c.y = t.y AND c.z = t.z
LEFT JOIN top_items ti ON ti.x = t.x AND ti.y = t.y AND ti.z = t.z;
