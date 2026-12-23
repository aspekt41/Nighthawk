# Game data

Everything here is content: strict JSON the game loads at startup (D17). Changing it needs no Rust and no recompiling. The folder is found via `$NIGHTHAWK_DATA`, then `./data`, then the repository's `data/` at build time.

- **Every `.json` file in a folder is loaded**, in name order; ids must be unique across a folder's files. Errors name the folder and file (`data/structures: invalid structures file doors.json: missing field "name"`). Unknown fields are errors.
- **Load order** (each may refer to earlier ones): `qualities`, `actions`, `materials`, `structures`, `furniture`, `cables`, `items`, `recipes`, `crafts`, `constructions`, `wear`.
- A tile is a **structure** (what it is) made of a **material**, optionally with **furniture** standing on it (may cover several tiles) and **cable** hidden in it.
- **Everything about a thing is data, not Rust** (D43): what exists, names, durations, log text. Rust only knows what each *field* means.
- Content says what a thing *is*, never how it looks or which key does it. Glyphs, colours and keys are the terminal game's own, in [`tui/`](#the-terminal-games-tile-set-and-keys-tui); the browser game's pictures are its own too, in [`web/`](#the-browser-games-pictures-web).
- Below, "Optional" fields can be left out; defaults are stated.

### Schemas: your editor can check these files

Each file starts with `"$schema": "../schema/<kind>.schema.json"`, so editors with JSON-schema support autocomplete, show hover docs and flag mistakes. Schemas are generated from the Rust types, and a test fails if one is stale. Regenerate after changing a content type:

```sh
NIGHTHAWK_WRITE_SCHEMAS=1 cargo test -p nighthawk-sim --test schemas
```

## Qualities (`qualities/*.json`)

What tools can do (D9). A tool has a quality at level 1 to 10 (`LASER 1`); actions ask for a quality at a level, never a particular tool. Materials and items may only name qualities listed here (there may be none). Shipped: `LASER`, `SCREW`, `CUT`, `HAMMER`, `PRY`, `WRENCH`, `SAW`, `SOLDER`, `WELD`. All but the first two are made, not found (D60, D70); the Nighthawk ship (D91) has better ones lying about (crowbar `PRY 2`, socket set `WRENCH 2`, industrial laser `LASER 2`).

```json
{ "qualities": [ { "id": "LASER", "name": "laser cutting",
    "description": "Cutting with a beam of light." } ] }
```

| Field | Meaning |
|---|---|
| `id` | Unique. Shown with a level: "LASER 2". Capitals by convention. |
| `name`, `description` | Words. |

## Actions (`actions/*.json`)

What the player can do to a tile, in the interact menu (`e`), listed in file order. An action is a verb with rules; what it does is a built-in `effect`, usually following a recipe.

```json
{ "actions": [
  { "id": "cut", "name": "Cut", "reach": 2, "clear_line": true,
    "tool_from_material": true, "done": "You cut through the {was}." },
  { "id": "pick_up", "name": "Pick up", "reach": 1, "on_own_tile": true,
    "effect": "pick_up", "seconds": 2 } ] }
```

| Field | Meaning |
|---|---|
| `id` | Unique. Recipes and materials name it. |
| `name` | Menu text; lower-cased it is the verb in messages ("nothing to cut there"). |
| `reach` | Steps away it works, diagonals counting one; at least 1. |
| `clear_line` | Optional. Something solid on the straight line blocks it (a laser). |
| `on_own_tile` | Optional. Can be done to your own tile (picking up); otherwise you're told to step out. |
| `clear_of_items` | Optional. Items lying on the tile block it. |
| `tool_from_material` | Optional. Needs a tool at the level the tile material's `worked_by` lists for this action; a material listing none can't have it done. |
| `effect` | Optional. `recipe` (default): follow the recipe for the structure/furniture/cable there (opening and closing doors are recipes too). `pick_up`: the items lying there. `take_out`: what's inside the furniture there. `crank`: work a hand crank (`crank_w`) for `seconds`, its watts going into its network each second. `maintain`: restore the most worn thing on the tile to new, with the tools its `wear/` entry needs (and its parts if broken); takes its time from that entry, so give no `seconds`. |
| `seconds` | Built-in effects only: duration (per item for pick up and take out). Recipe actions take it from the recipe. |
| `done` | Required for recipe actions: the log line when done; `{was}` / `{now}` are the structure's name before/after. |
| `on_bump` | Optional. Walking into a solid tile does this action if possible (a shut door opens). |
| `shortcut` | Optional. Its key also works while playing, then a direction (`c` `l` closes the door east). The key may not be one already used then (`a t V e i S q Q`). |

Checks run in this order and the first failure is shown: no tool level listed for the material, your own tile, reach, line, items lying there, tools (material's level, then recipe `needs`), items (recipe `uses`).

## Materials (`materials/*.json`)

Real physical properties, whole numbers.

```json
{ "materials": [ { "id": "steel", "name": "Steel",
    "description": "Structural steel.", "density": 7850, "melting_point": 1450,
    "specific_heat": 490, "thermal_conductivity": 45000, "hardness": 150,
    "worked_by": { "cut": { "LASER": 2 } } } ] }
```

| Field | Meaning |
|---|---|
| `id`, `name`, `description` | The `name` is shown on things made of it. The `description` is for whoever edits this file: no screen adds it to things made of the material (D102). |
| `density` | kg/m³, at most 30,000. With `specific_heat`, sets how much heat a tile of it holds (D96). |
| `melting_point` | °C. Optional: omit for things that don't melt. |
| `specific_heat` | J/(kg·K), at most 15,000. |
| `thermal_conductivity` | **mW**/(m·K) (thousandths of W/(m·K)); steel is 45000, cotton 40. |
| `hardness` | Vickers (HV); 0 for soft things. |
| `worked_by` | Optional. Per action with `tool_from_material`: the qualities that can do it and the level each needs (1 to 10); any one suffices. `{ "cut": { "LASER": 1, "SAW": 2 } }`. An action left out can't be done to this material. Actions and qualities must exist. |
| `tags` | Optional. Kinds of stuff, for recipes' `tag`: shipped `metal`, `rigid` (metals, glass, bone), `ductile` (copper, aluminium), `fabric`, `plastic`, `organic`, `glass`. |

## Structures (`structures/*.json`)

What each tile is. A shut door and an open one are two structures, joined by recipes (`recipes/doors.json`).

```json
{ "structures": [
  { "id": "door", "name": "door", "description": "A sliding pressure door, shut.",
    "material": "aluminium_alloy" },
  { "id": "door_open", "name": "open door", "description": "...",
    "material": "aluminium_alloy", "walkable": true } ] }
```

| Field | Meaning |
|---|---|
| `id`, `name`, `description` | `name`/`description` in look mode and messages. `description` is one short sentence, at most 130 characters (D102, tests check): what it is and, if it matters, what it does or needs. |
| `material` | Its material, unless a map says otherwise. |
| `walkable` | Optional. You can walk on it and air fills and passes through it (floor, ladder, open door). Default: solid and airtight. |
| `leak_cm2` | Optional, solid only. A hole to space of this many cm² (crack 4, breach 400); the space beside it leaks faster the bigger it is. |
| `climb` | Optional, walkable only. `"up"` or `"down"`: a ladder (see [Stairs](#stairs)). |
| `see_through` | Optional, solid only. Visible through, like a window. Default: solid blocks sight (walkable never does). |
| `outside` | Optional, solid only. Deep space around the ship (`space`), what a map's `outside` fills; it holds no heat, and tiles beside it lose heat to space through that side (D96). |
| `light` | Optional. Light radius 1 to 20 tiles, walls casting shadows; set in a wall it shines out every side. Without light you see only adjacent tiles. |
| `interlock_tiles` | Optional, solid only. Breach interlock of a pressure door: it won't open while the space on one side vents to space and another side holds more than this many tiles of air. An airlock also cycles: opening it first shuts another open interlocked door in the spaces either side (by that door's closing recipe). Look mode shows its gauges. Airlock doors use 4. |
| `supplies_w` | Optional. Watts put into the network of the cable through its tile while standing (a power source). |
| `draws_w` | Optional. Watts drawn from that network. Its `light` shines only while powered (drawn dark grey otherwise). Can't also supply. |
| `priority` | Optional, for drawers: lowest priority switches off first in a brown-out. Default 5; the power readout is 9. |
| `unpowered_description` | Optional, with `draws_w`. Look-mode text while unpowered, replacing `description`; one sentence too. |

## Furniture (`furniture/*.json`)

Things standing on the floor, on a layer above the structure (the deck plating stays beneath). One piece may cover several tiles.

```json
{ "furniture": [ { "id": "stasis_chamber", "name": "stasis chamber",
    "description": "A coffin-sized pod made of steel and glass.", "material": "steel", "size": [2, 1] } ] }
```

| Field | Meaning |
|---|---|
| `id`, `name`, `description`, `material` | As structures; `material` is what it's mostly made of. |
| `size` | Optional. `[width, height]`, 1 to 4 each, unturned. Default `[1, 1]`. A map may turn it a quarter (swaps them). |
| `walkable` | Optional. Walkable through (a chair). Default: bumps. Air always flows past. |
| `blocks_sight` | Optional. Tall enough to hide what's behind and cast shadow. |
| `holds_ml` | Optional. A container of this many ml (locker 60000). Maps stock it with `contents`; look mode lists them; `take_out` (`t` in interact) moves them to your pockets, `p` on the inventory puts back. Contents of containers beside you count for recipes and crafts, tools too. |
| `charges_w` | Optional, needs `holds_ml`. Charges the first not-full cell inside (alone or in a device) at this many W (your stasis chamber's port is 100). |
| `revives` | Optional. A lifepod: after blacking out you wake on the first free tile around the first such piece; standing beside one its emergency air and heat hold your breath and warmth (D15, D63). |
| `crafting_speed_percent` | Optional, 101 to 1000. A workbench: while beside you, crafts run at this percentage speed (200 halves time, rounded up); the best in reach counts, they don't add. Powered tools draw charge for the shorter time. |
| `stores_kj`, `battery_w` | Optional, both or neither. A battery bank (D78): stores up to `stores_kj` kJ, charging from surplus and covering shortfall on its cable network at up to `battery_w` W. |
| `crank_w` | Optional. A hand crank: the `crank` action puts this many W into its network while worked (shipped 75). |
| `draws_w` | Optional. A machine (D79): draws these W from the cable network under it; every watt ends as heat in its tile's air. |
| `priority` | Optional, machines. Lowest switches off first. Default 5 (heater 4, scrubber 7). |
| `scrubs_pa_per_s` | Optional, with `draws_w`. While powered turns this many Pa of CO₂ in its tile back to O₂ each second (you exhale about 2/3 Pa/s). |
| `thermostat_celsius` | Optional, with `draws_w`. Draws only while its tile's air is colder than this whole °C; idling still counts as powered. |
| `bed` | Optional. Sleep faster beside it (D80): sleep pressure falls 4 a second, 3 on the floor. |
| `refills_ml_per_s` | Optional. Refills oxygen canisters at this rate: the first not-full canister inside (alone or in a suit), and the canister of a sealed suit you wear while beside it. |

A game may have no furniture; the folder must still exist.

## Recipes (`recipes/*.json`)

How one structure becomes another, or how furniture or cable is removed or changed. The interact menu offers an action on a tile only when a recipe exists: for the furniture there first, then the structure, then (if neither fits) the cable.

```json
{ "recipes": [
  { "id": "cut_door", "action": "cut", "from": "door", "to": "damaged_door", "seconds": 120 },
  { "id": "patch_hull_crack", "action": "repair", "from": "hull_crack", "to": "hull_plating",
    "seconds": 60, "uses": [ { "item": "scrap", "count": 1, "tag": "metal" } ],
    "material": "from_used" },
  { "id": "smash_chair", "action": "smash", "furniture": "chair", "seconds": 15,
    "gives": [ { "item": "scrap", "material": "aluminium_alloy", "count": [0, 2] } ] },
  { "id": "dismantle_chair", "action": "dismantle", "furniture": "chair", "seconds": 30,
    "needs": { "SCREW": 1 },
    "gives": [ { "item": "scrap", "material": "aluminium_alloy", "count": 2 } ] } ] }
```

| Field | Meaning |
|---|---|
| `id` | Unique across recipe files. |
| `action` | An action with effect `recipe`; its rules apply. |
| `from`, `to` | Structure acted on and what it becomes. One recipe per action per structure. |
| `furniture` | Instead of `from`/`to`: the furniture kind acted on; it is removed (every tile), contents spill. One per action per kind. |
| `cable`, `cable_to` | Instead of the above: a kind of cable run through the tile (D76), offered only where no recipe for that action fits the furniture or structure there. `cable_to` (optional) is what it becomes (mended, switched); omitted, the cable is taken out. |
| `seconds` | At least 1. If you black out partway nothing changes or is used. |
| `uses` | Optional. Items consumed from pockets, then containers in reach: `{ "item", "count" (at least 1), "tag"? }`; with `tag` only items whose material has it count. |
| `gives` | Optional. Items left on the floor where the work was done (at your feet if the result is solid): `{ "item", "material"? (default the item's own), "count" }`, count a number or `[least, most]`, rolled from the game seed. |
| `material` | Optional. `kept` (default) or `from_used` (becomes the first used item's material; needs `uses` and a structure). |
| `needs` | Optional. Tool levels, all required, whatever the material: `{ "WELD": 1 }`. |

## Crafts (`crafts/*.json`)

Making items from items in pockets or containers in reach, on the crafting screen (`C`). You know a craft once you've at some time carried any kind of item it uses (D82); one that uses nothing is always known. The screen lists known crafts, greyed with the reason when you can't ("needs CUT 1"). Results go to pockets, or your feet if full.

```json
{ "crafts": [
  { "id": "rags", "makes": "rag", "count": 2, "material": "from_used", "seconds": 60,
    "uses": [ { "item": "scrap", "count": 1, "tag": "fabric" } ], "needs": { "CUT": 1 } } ] }
```

| Field | Meaning |
|---|---|
| `id` | Unique across craft files. |
| `makes` | Item made, from `items/`. |
| `count` | Optional, at least 1. Default 1. |
| `material` | Optional. `own` (default) or `from_used` (first used item's material; needs `uses`). |
| `uses` | Optional. As in recipes (pockets first, then containers in reach, optional `tag`). |
| `needs` | Optional. Tool levels, from anything carried or in reach. |
| `seconds` | At least 1. Blacking out partway makes and uses nothing. |

## Constructions (`constructions/*.json`)

What the build screen (`B`, D75) can build: a structure replacing a tile's, a piece of furniture, or cable. Pick one, then a direction: it's built on the tile beside you. Known as crafts are (D82); items and tools may come from pockets or a locker beside you.

```json
{ "constructions": [
  { "id": "locker", "furniture": "locker", "on": ["deck_plating"], "seconds": 900,
    "uses": [ { "item": "metal_plate", "count": 3 }, { "item": "fasteners", "count": 4 } ],
    "needs": { "WRENCH": 1 } } ] }
```

| Field | Meaning |
|---|---|
| `id` | Unique across construction files. |
| `structure`, `furniture`, `cable` | Exactly one: what it builds. Furniture more than one tile across has the chosen tile as top-left, and every tile it covers must suit it. `cable` is run through a tile with none yet, under whatever stands there (even your own tile). |
| `on` | At least one structure it can be built on (for cable, run through). Furniture needs walkable ones. |
| `material` | Optional. `own` (default) or `from_used` (needs `uses`). |
| `uses`, `needs` | Optional. As crafts. |
| `seconds` | At least 1. Blacking out builds and uses nothing. |

Refused if the tile is unseen, not beside you, your own (except cable), not in `on`, has furniture, or has items; the log says which. Taking a thing down is an ordinary recipe (`dismantle_partition_wall` in `recipes/salvage.json`).

## Wear (`wear/*.json`)

What wears out while running and how it's maintained (D89). Anything without an entry never wears.

```json
{ "wear": [ { "structure": "circuit_light", "days_per_percent": 1,
    "needs": { "SOLDER": 1 }, "seconds": 600,
    "repair": [ { "item": "glass_lens", "count": 1 } ] } ] }
```

| Field | Meaning |
|---|---|
| `structure`, `furniture` or `cable` | Exactly one: the id that wears. |
| `days_per_percent` | Days of *running* to lose the first 1% when new; wear doubles for every tenth lost, so from a fifth left it's gone within hours. Running: cable carrying power, a machine drawing, a generator supplying a network that uses it, a battery charging or draining, a crank worked. |
| `needs` | Optional. Tool levels for the `maintain` action (`M` in interact). |
| `seconds` | Time to maintain when fully worn; proportional to wear, never under a tenth of this. |
| `repair` | Optional. Parts also needed once broken (worn to nothing), like `uses`. Broken cable conducts nothing; a broken machine neither draws nor supplies. |

Look mode shows wear once not new, and what a broken one needs; the log warns past half, a fifth, and at breaking.

## Cables (`cables/*.json`)

Kinds of hidden wiring (D76): one per tile, under floors and inside walls, laid by maps (`decks[].cable`), constructions and recipes. Not drawn on the map; the power overlay (`P`) shows it: green live, yellow kept going by batteries, red dead, magenta carrying nothing.

```json
{ "cables": [
  { "id": "cable", "name": "power cable", "description": "Insulated copper cable.",
    "material": "copper" },
  { "id": "burnt_cable", "name": "burnt-out cable", "description": "It carries nothing.",
    "material": "copper", "conducts": false } ] }
```

| Field | Meaning |
|---|---|
| `id`, `name`, `description`, `material` | `name` shown in look mode; `description` one short sentence, as for structures. `id` unique across cable files. |
| `conducts` | Optional, default `true`. A burnt cable or a switch that's off doesn't, splitting the network. |

A **network** is a connected run of conducting cable (four neighbours, same deck). Each second (D78) its `supplies_w` (plus `crank_w` while worked) is set against its machines' `draws_w`: surplus charges battery banks, shortfall is drawn from them (each up to `battery_w`), and if still short the lowest `priority` machines switch off ("Not enough power"). Furniture is on the network of the first of its tiles with cable. Drawn watts warm the tile's air (D79; for wall-set machines, the air beside). Mending, switching and removing cable are recipes with `cable` (`recipes/wiring.json`); laying it and building a switch are constructions with `cable`.

## Items (`items/*.json`)

Things you can pick up, carry and wear (`clothing.json`, `tools.json`, `salvage.json`, `power.json`…). Weight = volume × material density × solid fraction, plus pocket contents.

```json
{ "items": [
  { "id": "basic_laser_cutter", "name": "basic laser cutter", "description": "...",
    "material": "aluminium_alloy", "volume_ml": 800, "solid_percent": 50,
    "qualities": { "LASER": 1 }, "power": { "watts": 1000, "cell": "power_cell" } },
  { "id": "power_cell", "name": "power cell", "description": "...",
    "material": "aluminium_alloy", "volume_ml": 150, "solid_percent": 80,
    "cell": { "capacity_kj": 300 } },
  { "id": "jumpsuit", "name": "jumpsuit", "description": "...",
    "material": "cotton_fabric", "volume_ml": 2000, "solid_percent": 30,
    "wear": { "slot": "body", "pockets": [
      { "name": "left hip pocket", "volume_ml": 1000, "max_mass_g": 2500 } ] } } ] }
```

| Field | Meaning |
|---|---|
| `id`, `name`, `description` | `name` shown with the material: "scrap (Steel)"; `description` one short sentence, as for structures. |
| `material` | Its material, unless a map says otherwise. |
| `volume_ml` | Above 0. |
| `solid_percent` | 1 to 100: 100 for scrap, 50 for a tool full of air and wiring. |
| `qualities` | Optional. Tool qualities and levels 1 to 10. |
| `wear` | Optional. Wearable (screen `W`, from pockets, floor beside you or a locker beside you): `slot` (`"body"`, `"feet"`, `"back"`, any name; one item per slot), `pockets` (`name`, `volume_ml`, `max_mass_g`), and optional `air`: a sealed suit, with `canister` (the oxygen canister item it takes, in the slot a cell would use, so no cell too; `r`/`u` load and unload it even worn) and `ml_per_s` (at least 1) used each second you can't breathe the air (nothing otherwise; the rescue suit uses 36). |
| `light` | Optional. Radius 1 to 20 tiles, around it where it lies or around you when worn or carried (the brightest counts). With `power`, only while switched on (`a` on inventory) and its cell not flat. |
| `cell` | Optional. A power cell: `capacity_kj` 1 to 4000 when full; each cell keeps its own charge in joules. `fits` (optional) is the id of the standard cell whose slots a replacement cell fits. |
| `power` | Optional. Runs on a cell: `cell` (the item it takes) and `watts` (at least 1). A light draws every second it's on and switches off when flat. A tool draws recipe `seconds` × `watts` joules for a recipe or craft needing its quality, and counts only if its cell holds that much; a cell-less tool is used first. `r` loads the fullest cell you carry, `u` takes it out. Not with `cell`. |
| `canister` | Optional. An oxygen canister: `capacity_ml` 1 to 100,000 ml at normal pressure; each keeps its own `o2_ml`. Not with `cell` or `power`. The shipped 8 L lasts 3 min 42 s in the rescue suit. |

## The terminal game's tile set and keys (`tui/`)

The sim never sees these two files: how the terminal game shows content and how you act on it. Each maps content ids to settings and is checked at startup: every structure, furniture, item, cable and material needs an entry, and every action a key. An unknown or duplicate id, or a glyph that isn't one character, stops the game naming the file and id (`data/tui/tiles.json: structure "hatch" has no tile`). Schemas in `tui/schema/`: `NIGHTHAWK_WRITE_SCHEMAS=1 cargo test -p nighthawk-tui schemas`.

**Tile set**, `tui/tiles.json`:

```json
{ "$schema": "schema/tiles.schema.json",
  "structures": { "bulkhead": { "glyph": "#" },
                  "door": { "glyph": "+", "colour": "light_red" } },
  "furniture": { "stasis_chamber": { "glyph": "0", "colour": "cyan" } },
  "items": { "scrap": "*", "basic_laser_cutter": "(" },
  "cables": { "cable": "=", "burnt_cable": "%" },
  "materials": { "steel": "grey", "aluminium_alloy": "white" } }
```

| Section | Meaning |
|---|---|
| `structures` | `glyph` (one character) and optional `colour`. Default colours: ladders cyan, leaks red (bold from 100 cm²), floor dark grey, solid structures their material's; doors `light_red`, damaged door `red`. |
| `furniture` | `glyph`, drawn on every tile it covers, optional `colour` (default its material's). |
| `items` | Glyph only, drawn lying on the floor in its material's colour. |
| `cables` | Glyph only: how the power overlay draws it. |
| `materials` | Colour of what's made of it (walls, items). |

Colours: `white`, `grey`, `dark_grey`, `red`, `yellow`, `green`, `cyan`, `blue`, `magenta`, `light_red` (every terminal can show them, D16).

**Keys**, `tui/keys.json`: one key per action in `actions/`.

```json
{ "$schema": "schema/keys.schema.json",
  "actions": { "open": "o", "close": "c", "cut": "x", "pick_up": "g" } }
```

Each key is one character used by one action, and not one the game already uses: movement (`hjkl yubn`, arrows, numpad, `.`), `V`, `e`, `q`, `?`; a `shortcut` action's key may not be one used while playing (`a t V e i S q Q`…). The interact menu lists actions in `actions/` order with their keys.

## The browser game's pictures (`web/`)

`web/tiles.json` gives every structure, furniture, item and cable a picture, and every material a colour. It's checked when the server starts, like the terminal's, and by `cargo test`.

```json
{ "you": { "art": "you", "colour": "#ffd166" },
  "structures": { "bulkhead": { "art": "wall", "joins": true },
                  "door": { "art": "door", "colour": "#e0896b", "turns": true },
                  "strip_light": { "art": "light_strip", "colour": "#eef3f7", "on": "wall", "joins": true } },
  "furniture": { "stasis_chamber": { "art": "pod", "colour": "#6fc9dd" } },
  "items": { "scrap": { "art": "scrap" } },
  "cables": { "cable": { "art": "cord", "colour": "#e6c35c" } },
  "materials": { "steel": "#8c98a5" } }
```

- `art` is a file in `web/art/` without its `.svg`. Several things may share one.
- `colour` is optional; without it, a thing is the colour of what it's made of.
- `you` is your character.
- `on` (optional) is the picture it's drawn over, in the colour of what the structure is made of: a lamp's wall, an open door's floor. A structure's own picture then leaves the rest of its square clear.
- `joins` (default false): part of a wall. Neighbours that join look like one wall, edged only where it meets the deck.
- `turns` (default false): a door. Draw it for a wall running left to right; it's turned a quarter in one running up and down.
- A cable's picture is for the building list; on the map, the power overlay draws its own lines.
- A tile is 32 units of `viewBox` and 64 pixels: `viewBox="0 0 32 32" width="64" height="64"`. Furniture covering several tiles has one picture that size (a 2 by 1 bunk is `viewBox="0 0 64 32" width="128" height="64"`), turned with it. The server checks sizes when it starts.
- At the usual zoom a unit is about a pixel: make the main shape bold (lines of 1.4 or more) and keep finer detail fainter. Put a dark fill (`#0b1118`) under a tinted one, so the floor doesn't show through.
- Whatever is drawn in `currentColor` takes the thing's colour. A structure fills its square; furniture and items are drawn over the floor, so they leave the background clear.

## Maps (`maps/*.json`)

A map says what's where in ids alone (D94): each tile's structure, the cable through it, furniture and lying items. The game writes maps this way too, so the level editor's output (`--edit`) is exactly what ships; `nighthawk-ship rewrite MAP` prints any map as the game would write it.

```json
{ "id": "closet", "name": "Supply closet", "start": [1, 1, 0],
  "decks": [ {
    "name": "Closet",
    "tiles": [
      [["bulkhead", 4]],
      [["bulkhead", 1], ["deck_plating", 2], ["bulkhead", 1]],
      [["bulkhead", 1], ["deck_plating", 1], ["deck_plating", 1, "bone"], ["bulkhead", 1]],
      [["bulkhead", 4]] ],
    "cable": [ [], [[null, 1], ["cable", 2]] ],
    "furniture": [ { "at": [2, 2], "furniture": "locker",
                     "contents": [ { "item": "screwdriver" } ] } ],
    "items": [ { "at": [1, 1], "items": [ { "item": "scrap", "count": 4 } ] } ] } ] }
```

| Field | Meaning |
|---|---|
| `id`, `name` | `id` must match the file name; `name` is the map panel's title. |
| `start` | `[column, row, deck]`, on floor, not in blocking furniture. |
| `outside` | Optional. Structure everywhere the decks don't reach, normally `"space"`. Lets decks differ in size and rows in length, and sit at an `origin`; hull beside it loses heat like the map's edge. Without it every row and deck must be the same size. |
| `player_wears` | Optional. Starting clothes: `[ { "item": "jumpsuit" } ]`; all wearable, no two in one slot. |
| `intro` | Optional. Opening log lines, each fitting the 78-column log. |
| `decks` | Bottom to top; the first is deck 0. |
| `decks[].name` | Optional. Map panel title on that deck (default "Deck 0", …). |
| `decks[].pressure` | Optional. Starting air as % of normal (101.3 kPa: 21% O₂, 79% N₂, trace CO₂), 0 (vacuum) to 200. Default 100. Air evens out each second across connected open spaces. |
| `decks[].temperature` | Optional. Starting air °C, −270 to 200. Default 20. Irrelevant at pressure 0. Air mixes where it meets; heat leaks out through the border hull. |
| `decks[].origin` | Optional, with `outside`. `[column, row]` of the deck's top-left on the map; default `[0, 0]`. `cable`, `furniture` and `items` count from it. |
| `decks[].tiles` | Rows left to right as runs `[structure, count, material?]`: `["deck_plating", 2, "bone"]` is two bone plating tiles (a material other than the structure's own). |
| `decks[].cable` | Optional. Rows of runs, `null` for none: `[[null, 3], ["cable", 4]]`. Missing rows and tiles past a row's last run have none. |
| `decks[].furniture` | Optional. Pieces at their top-left `[column, row]`: `{ "at", "furniture", "turned"? (a quarter turn), "contents"? (item list) }`. On free floor; contents must fit. |
| `decks[].items` | Optional. `{ "at": [9, 9], "items": [ { "item", "count"?, "material"?, "charge_percent"? } ] }` on floor tiles. |

Item entries: `item`; `material` (other than its own: `"bone"` makes Scrap (Bone)); `count` (default 1); `charge_percent` 0 to 100 for a cell or canister's charge (full if omitted), or, for something that takes a cell or canister, a new one that full in its slot (none if omitted). `at` and `start` count from the deck's top-left. Errors name the deck, row and column.

### Drawn maps (tests and sketches)

Tests sketch rooms as character rows. A map **without** a top-level `start` is read this way; `@` marks the start (exactly once; the legend says what it stands on, which must be walkable). Characters are only keys, unrelated to on-screen glyphs.

```json
{ "id": "closet", "name": "Supply closet",
  "legend": { "#": "bulkhead", ".": "deck_plating", "@": "deck_plating",
              ">": "ladder_up", "<": "ladder_down" },
  "decks": [ { "name": "Lower", "rows": ["#####", "#.@>#", "#####"] },
             { "name": "Upper", "rows": ["#####", "#..<#", "#####"] } ] }
```

Same `id`, `name`, `outside`, `player_wears`, `intro`, `decks[].name/pressure/temperature/origin` as above (`origin` also offsets `wiring`, `furniture`, `stock`, `items`). Extra fields:

| Field | Meaning |
|---|---|
| `legend` | Character → structure id, or an object `{ "structure", "material"?, "items"?, "furniture"?, "turned"?, "contents"? }`. Open doors are their own structure (`"'": "door_open"`). Errors name the character. |
| `legend[].items` | Item list as in shipped maps; needs a walkable tile. |
| `legend[].furniture` | Draw **every tile the furniture covers** with the character (`CC` is one chamber two tiles long). Pieces are cut in reading order; a misfit says where (`deck 0, row 1, column 22: the stasis_chamber 'C' starting here also needs row 1, column 23 drawn as 'C'`). Needs a walkable structure under it; `@` can stand only on walkable furniture. |
| `legend[].turned` | With `furniture`: quarter turn, swapping width and height. |
| `legend[].contents` | With container furniture (`holds_ml`): items inside, per piece; must fit (`legend entry 'G': its contents take 900 ml, but a crate holds 0 ml`). |
| `decks[].rows` | The deck as one string per row. |
| `decks[].legend` | Optional. Per-deck entries added to (and overriding) the map's; errors name the deck. |
| `wiring_legend` | Optional. Character → cable id, e.g. `{ "=": "cable", "%": "burnt_cable" }`; a space always means none. |
| `decks[].wiring` | Optional. Cable rows in those characters, drawn over `rows`; short rows and missing rows mean none. |
| `furniture_legend`, `decks[].furniture`, `decks[].stock`, `decks[].items` | Optional (layers, experimental). Furniture on its own layer: `furniture_legend` maps a character to a kind or `{ "furniture", "turned"? }`; `furniture` rows draw every tile of each piece over any floor (not on a tile that also has furniture in `rows`); `stock` is `{ "at": [col, row], "contents": [...] }` by top-left tile; `items` is `{ "at", "items" }`. |

### The shipped maps

- **`nighthawk.json`**, *The Nighthawk* (D91), the ship new games start on (D95): five decks of 64 × 32 (stasis and medical, crew quarters, maintenance, hydroponics, engineering and command), about 820 pieces of furniture. Each deck has its own power source to restore (networks don't climb decks) and its own wiring with burnt runs and switches off.
- **`aft_ring.json`**, *Aft habitation ring*: a small two-deck ring (38 × 14) with the same generator rescue; most tests play on it. `--ship aft_ring`.
- **`shuttle.json`**, *Shuttle Kestrel*: a tiny non-box ship (experiment): differently sized decks, the cockpit at an `origin`, space around the hull. `--ship shuttle`.

### Stairs

Ladders come in pairs: a structure with `"climb": "up"` needs one with `"climb": "down"` at **exactly the same row and column on the deck above**, and vice versa. An unpaired one is an error (`stairs up at deck 0, row 2, column 27 need stairs down at the same spot on deck 1`). Climbing takes 20 seconds.

Load errors name the exact place (`deck 0, row 1, column 2: 'x' is not in the legend`). `cargo test` loads every map and checks **every open tile is reachable from the start**, across decks by stairs and through doors (shut doors count, as you can open them), so a room sealed off by mistake fails.

## How to add things

No Rust or recompiling: add JSON (a new file in the folder is fine), restart; `cargo test` checks it. Each new thing needs three entries: the content, its look in `tui/tiles.json` (an action needs its key in `tui/keys.json`), and its picture in `web/tiles.json` (an action needs nothing there). The terminal game won't start without the second, nor the browser one without the third.

### A new kind of door

A hatch: two structures and three recipes.

1. `structures/hatches.json`: `hatch` (`"material": "steel"`) and `hatch_open` (same plus `"walkable": true`).
2. `tui/tiles.json` `structures`: `"hatch": { "glyph": "=", "colour": "light_red" }`, `"hatch_open": { "glyph": "_", "colour": "light_red" }`; `web/tiles.json` `structures`: `"hatch": { "art": "door" }`, `"hatch_open": { "art": "door_open" }`.
3. `recipes/hatches.json`:

```json
{ "id": "open_hatch", "action": "open", "from": "hatch", "to": "hatch_open", "seconds": 6 },
{ "id": "close_hatch", "action": "close", "from": "hatch_open", "to": "hatch", "seconds": 6 },
{ "id": "cut_hatch", "action": "cut", "from": "hatch", "to": "damaged_door", "seconds": 300 }
```

Use `hatch` in a map. Bumping opens it (`open` is `on_bump`), `c` closes it, and cutting needs `LASER 2` from the material, steel.

### A new tool, verb and recipe: riveting

What `crates/nighthawk-sim/tests/new_content.rs` proves, one entry in each of four folders plus the TUI:

1. `qualities/`: `{ "id": "RIVET", "name": "riveting", "description": "Joining plates with rivets." }`
2. `items/`: `{ "id": "rivet_gun", "name": "rivet gun", "description": "...", "material": "steel", "volume_ml": 300, "solid_percent": 50, "qualities": { "RIVET": 1 } }`; glyph in `tui/tiles.json` `items`: `"rivet_gun": "!"`; picture in `web/tiles.json` `items`: `"rivet_gun": { "art": "tools" }`.
3. `actions/`: `{ "id": "rivet", "name": "Rivet", "reach": 1, "clear_of_items": true, "done": "You rivet the {was} shut." }`; key in `tui/keys.json`: `"rivet": "z"`.
4. `recipes/`: `{ "id": "rivet_hull_crack", "action": "rivet", "from": "hull_crack", "to": "hull_plating", "seconds": 90, "needs": { "RIVET": 1 }, "uses": [ { "item": "scrap", "count": 1 } ], "material": "from_used" }`

The menu then offers `z  Rivet: 1 scrap` on hull cracks, greyed "needs RIVET 1" until you carry the gun. The shipped `weld` action (`actions/basic.json`, `recipes/repairs.json`) is built the same way.

### A new kind of tile

A floor grate is a walkable structure; a leaky panel a solid one with `leak_cm2`; a ceiling lamp a walkable one with `light`. A tile's simulation is only these properties: `walkable`, `leak_cm2`, `climb`, `see_through`, `light`, `interlock_tiles`, `supplies_w`, `draws_w` (see [Structures](#structures-structuresjson)).
