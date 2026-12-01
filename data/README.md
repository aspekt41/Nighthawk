# Game data

Everything in this folder is content: plain JSON the game loads at startup
(decision D17). Changing a file here needs no Rust and no recompiling.

The game looks for this folder in three places, in order:
`$NIGHTHAWK_DATA`, then `./data`, then the repository's `data/` as it was when
the game was built.

## Folders of content

Each kind of content has a folder, and **every `.json` file in it is
loaded**, in name order, so content can be grouped into as many files as
reads best (`metals.json`, `fabrics.json`…). An id must be unique across all
the files in its folder. Mistakes name the folder and the file, for example
`data/structures: invalid structures file doors.json: missing field "name"`.

The folders load in this order, and each may refer to the ones before it:
`qualities`, `actions`, `materials`, `structures`, `furniture`, `cables`,
`items`, `recipes`, `crafts`, `constructions`.

Every tile on a map is a **structure** (what it is: a bulkhead, a door)
made of a **material** (what it's made of: steel, Nanocarbon Alloy). A tile
can also have a piece of **furniture** standing on it (a bunk, a stasis
chamber), which may cover several tiles.

**Everything about a thing is here, not in Rust** (decision D43): which
structures, furniture, materials, items, tool qualities, actions, recipes,
crafts and constructions exist,
what they're called, how long things take and what the
log says. The game's code only knows what each *field* means. See [How to
add things](#how-to-add-things) for worked examples.

The content says what a thing **is**, never how it looks or which key
does it: a structure is `bulkhead`, not a grey `#`. Each content id is a
name the simulation and the front-end share. How the terminal game draws
each thing, and which key does each action, are the terminal game's own
data, in [`tui/`](#the-terminal-games-tile-set-and-keys-tui) (its tile
set and keymap). Another front-end would bring its own.

### Schemas: your editor can check these files

Each file starts with a line like `"$schema": "../schema/materials.schema.json"`,
pointing at a [JSON Schema](https://json-schema.org/) in `schema/`. Editors
that understand schemas (VS Code, JetBrains IDEs, Zed, Neovim with a JSON
language server) then autocomplete field names, show each field's meaning
on hover, and underline a misspelt or missing field as you type. The schemas
are generated from the Rust types that load the files, so they always match
what the game accepts; a test fails if one is out of date. To regenerate
them after changing a content type:

```sh
NIGHTHAWK_WRITE_SCHEMAS=1 cargo test -p nighthawk-sim --test schemas
```

## Qualities (`qualities/*.json`)

What tools can do (decision D9). A tool has a quality at a level from 1 to
10 (`LASER 1` is a small laser cutter), and actions ask for a quality at a
level, never for a particular tool, so there can be many ways to get one.
Materials and items may only name qualities listed here. There may be none
at all. Shipped: `LASER` (the laser cutter), `SCREW` (the screwdriver),
`CUT` (the shiv, and at 2 the knife), `HAMMER` (a makeshift hammer),
`PRY` (a pry bar), `WRENCH` (a wrench), `SAW` (a hacksaw), `SOLDER` (a
soldering iron) and `WELD` (a welding torch); all but the first two are
made, not found (decisions D60, D70). On the Nighthawk (D91) better
tools are found: a crowbar (`PRY 2`, which levers a jammed blast door),
a socket set (`WRENCH 2`), a multitool and an industrial laser cutter
(`LASER 2`, which cuts steel).

```json
{
  "qualities": [
    { "id": "LASER", "name": "laser cutting",
      "description": "Cutting with a beam of light: the tool melts a slot through it." }
  ]
}
```

| Field | Meaning |
|---|---|
| `id` | Unique. How materials and items name it, and how the game shows it next to a level: "LASER 2". Capitals by convention. |
| `name` | What it is in words. |
| `description` | A sentence or two about it. |

## Actions (`actions/*.json`)

What the player can do to a tile, in the interact menu (`e`). Each action
is a verb with its rules; what it *does* is one of a few built-in effects,
usually following a recipe (below). The menu lists actions in file order.

```json
{
  "actions": [
    { "id": "cut", "name": "Cut", "reach": 2, "clear_line": true,
      "tool_from_material": true, "done": "You cut through the {was}." },
    { "id": "pick_up", "name": "Pick up", "reach": 1, "on_own_tile": true,
      "effect": "pick_up", "seconds": 2 }
  ]
}
```

| Field | Meaning |
|---|---|
| `id` | Unique. How recipes and materials name it. |
| `name` | How the menu shows it ("Cut"). Lower-cased, it's also the verb in messages: "There's nothing to cut there." |
| `reach` | How many steps away it works, diagonals counting as one; at least 1. |
| `clear_line` | Optional. Something solid on the straight line to the tile blocks it (a laser). |
| `on_own_tile` | Optional. It can be done to the tile you stand on (picking up). Otherwise you're told to step out first. |
| `clear_of_items` | Optional. Items lying on the tile block it (they'd end up inside a repair). |
| `tool_from_material` | Optional. It needs a tool at the level the tile's **material** lists for this action in `worked_by` (an aluminium door: `LASER 1` or `SAW 2` to cut). A material that lists none can't have it done at all. |
| `effect` | Optional. `recipe` (the default): follow this action's recipe for the structure there. Or a built-in one: `pick_up` (the items lying there) or `take_out` (what's inside the furniture there, like a locker's contents). (Opening and closing doors are recipes: `recipes/doors.json`.) Or `crank`: work the hand crank there (furniture with `crank_w`) for the action's `seconds`, its watts going into its network every second. Or `maintain`: put the most worn thing on the tile back to new, with the tools its entry in `wear/` needs, and its parts too if it's broken; it takes its time from that entry, so give no `seconds`. |
| `seconds` | Only for built-in effects: how long it takes (for picking up and taking out, per item). A recipe action takes its time from the recipe, and a `maintain` action from what it maintains. |
| `done` | Only for recipe actions, and required: the log line when it's done. `{was}` is the structure's name before, `{now}` after: "You cut through the {was}." |
| `on_bump` | Optional. Walking into a solid tile does this action, if it can be done there (walking into a shut door opens it). |
| `shortcut` | Optional. Its key also works while playing, followed by a direction (`c` then `l` closes the door to the east). Its key may not be one the game already uses while playing (`a t V e i S q Q`). |

Which key does each action is up to the front-end: the terminal game's
are in [`tui/keys.json`](#the-terminal-games-tile-set-and-keys-tui).

Before anything is done the rules are checked in this order, and the first
that fails is the reason shown: nothing could do it (`tool_from_material`
and no level listed), your own tile, reach, the line, items lying there,
then tools (the material's level, then the recipe's `needs`) and items
(the recipe's `uses`).

## Materials (`materials/*.json`)

Each material has real physical properties, in whole numbers:

```json
{
  "materials": [
    { "id": "steel", "name": "Steel",
      "description": "Structural steel: deck plating, ladders and bulkheads.",
      "density": 7850, "melting_point": 1450,
      "specific_heat": 490, "thermal_conductivity": 45, "hardness": 150,
      "worked_by": { "cut": { "LASER": 2 } } }
  ]
}
```

| Field | Meaning |
|---|---|
| `id` | How structures and maps refer to it. |
| `name`, `description` | Shown in look mode (`V`). |
| `density` | kg/m³ |
| `melting_point` | °C. Optional: leave it out for something that doesn't melt (cotton chars and burns). |
| `specific_heat` | J/(kg·K) |
| `thermal_conductivity` | **mW**/(m·K), thousandths of a W/(m·K), so insulators like cotton (40) aren't rounded to zero. Steel is 45000. |
| `hardness` | Vickers hardness (HV); 0 for soft things like fabric. |
| `worked_by` | Optional. For each action with `tool_from_material`, the tool qualities that can do it to this material and the level each needs (1 to 10); any one is enough. `{ "cut": { "LASER": 2 } }`: cutting it needs `LASER 2`; aluminium alloy's `{ "cut": { "LASER": 1, "SAW": 2 } }` lets a laser cutter or a hacksaw cut it. Leave an action out and nothing can do it to this material. Actions must be from `actions/`, qualities from `qualities/`. |
| `tags` | Optional. What kind of stuff it is, like `["metal"]`. A recipe can ask for items of a material with a tag (`"tag"` in `uses`): hull patches take metal scrap, so Scrap (Bone) won't do. Shipped tags: `metal` (steel, aluminium, nanocarbon, copper), `rigid` (the metals, glass and bone: anything that holds an edge), `ductile` (copper and aluminium, soft enough to draw into wire), `fabric` (cotton, polyester), `plastic` (polyester), `organic` (bone), `glass`. |

Mistakes are reported precisely: a duplicate id, or a level out of range.

## Structures (`structures/*.json`)

What each tile is. A shut door and an open one are two structures: a door
opens and shuts by recipe (`recipes/doors.json`: the `open` action turns
`door` into `door_open` in 2 seconds, `close` turns it back), like any
other change.

```json
{
  "structures": [
    { "id": "door", "name": "door",
      "description": "A sliding pressure door, shut. It holds air.",
      "material": "aluminium_alloy" },
    { "id": "door_open", "name": "open door",
      "description": "A sliding pressure door, open. Air passes through it.",
      "material": "aluminium_alloy", "walkable": true }
  ]
}
```

| Field | Meaning |
|---|---|
| `id` | How map legends refer to it. |
| `name`, `description` | Shown in look mode and in messages ("You bump into the hull plating."). |

| `walkable` | Optional. You can walk on it, and air fills it and moves through it (floor, ladders, an open door). Left out, it's solid and airtight (a wall, a shut door). |
| `leak_cm2` | Optional. A hole to space of this many cm² (a hull crack is 4, a breach 400): the space beside it leaks, faster the bigger the hole. Solid structures only. |
| `climb` | Optional. A ladder: `"up"` to the deck above or `"down"` to the one below (see [Stairs](#stairs)). Walkable structures only. |
| `see_through` | Optional. You can see through it though it's solid, like a window. Left out, solid structures block sight. Walkable structures never block it, so it's for solid ones only. |
| `outside` | Optional. Deep space around the ship, not part of it (`space`): what a map with `outside` fills around its decks. A solid tile beside it is outer hull, losing heat to space. Only for solid structures. |
| `light` | Optional. It gives light, reaching this many tiles (1 to 20) in a circle, with walls casting shadows; the emergency lights reach 10. Without light the ship is dark: you see only the tiles right around you. A light set into a wall shines out of every side of it. |
| `interlock_tiles` | Optional, solid structures only. A pressure door's breach interlock: it won't open while the space on one side is venting to space and the space on another side holds more than this many tiles of air, so only a small sealed airlock can open onto a breach. An airlock cycles: if the door is held only because another open door in the spaces on either side of it could shut (some recipe turns it into a door with `interlock_tiles`, and nothing is in its way), opening this one shuts that one first, by its own closing recipe. Look mode shows such a door's gauges, the air on each side. The airlock doors use 4. |
| `supplies_w` | Optional. The watts it puts into the network of the cable run through its tile, while it stands: it's a running power source, like a working generator (the emergency generator gives 400). See [Cables](#cables-cablesjson). |
| `draws_w` | Optional. The watts it draws from the network of the cable through its tile: it needs power. Its `light` shines only while it has power, and it's drawn dark grey while it hasn't. A structure can't both supply and draw. |
| `priority` | Optional, for a structure that draws power: when its network can't power everything, the lowest priority switches off first (a brown-out). Default 5; the power readout is 9. |
| `unpowered_description` | Optional, only with `draws_w`. What look mode says about it while it has no power, in place of `description`: a dark lamp, or a readout showing the fault. |
| `material` | The material it's made of, unless a map legend says otherwise. |

## Furniture (`furniture/*.json`)

Things that stand on the floor: stasis chambers, bunks, tables, chairs,
lockers. Furniture is its own layer on top of a tile's structure, so the
deck plating is still there underneath. A piece can cover more than one
tile, and it's still one thing: a stasis chamber is two tiles long.

```json
{ "furniture": [
  { "id": "stasis_chamber", "name": "stasis chamber",
    "description": "A coffin-sized pod of steel and scratched glass...",
    "material": "steel", "size": [2, 1] } ] }
```

| Field | Meaning |
|---|---|
| `id` | How map legends refer to it. |
| `name`, `description` | Shown in look mode and in messages ("You bump into the stasis chamber."). |
| `material` | What it's mostly made of. |
| `size` | Optional. Its width and height in tiles, 1 to 4 each, as it stands unturned: `[2, 1]` is two across and one down. Default `[1, 1]`. A map can turn a piece a quarter (see `turned` under [Maps](#maps-mapsjson)), which swaps them. |
| `walkable` | Optional. You can walk through it, like a chair. Left out, it's in the way: walking into it bumps it. Air always flows past furniture. |
| `blocks_sight` | Optional. It's tall enough to hide what's behind it (and to cast a shadow), like a locker. Left out, you can see over it. |
| `holds_ml` | Optional. It's a container holding this many millilitres, like a locker (60000, 60 L). Maps can put items inside it (`contents`, under [Maps](#maps-mapsjson)), look mode lists what's inside, and the `take_out` action (`t` in the interact menu) takes them out into your pockets; `p` on the inventory screen puts things back in while it has room. What's inside one within reach (beside you) counts for recipes and crafts, tools included, as if it were in your pockets. Left out, it holds nothing. |
| `charges_w` | Optional. It charges power cells put in it at this many watts, like the charging port in your own stasis chamber (100 W): each second, the first cell inside that isn't full, on its own or in something that runs on one, gains that many joules. Needs `holds_ml`. Left out, it charges nothing. |
| `revives` | Optional. It's a lifepod, like your own stasis chamber: after blacking out you come to on the first free tile around the first piece that does, and while you stand beside one its emergency air and heat keep your breath and warmth from falling (decisions D15, D63). Left out, it doesn't. |
| `crafting_speed_percent` | Optional. It's a workbench: while it's within reach (beside you), crafts go at this percentage of their normal speed, 101 to 1000, like the ship's workbench (200, so every craft takes half its time, rounded up). The best one in reach counts; they don't add up. The shorter time is also how long a powered tool works, and so the charge it draws. Left out, it doesn't help. |
| `stores_kj`, `battery_w` | Optional, both or neither. It's a battery bank (D78): it stores up to `stores_kj` kJ, charging from a surplus on the network of the cable under it and covering a shortfall, at up to `battery_w` watts either way. Look mode says how much it holds. |
| `crank_w` | Optional. It's a hand crank: the `crank` action works it, putting this many watts into its network while it lasts (the shipped one gives 75 W, about what a person can keep up). |
| `draws_w` | Optional. It's a machine (D79): it draws this many watts from the network of the cable under it, and every watt it draws ends up as heat in the air of its tile, so a heater is a machine that's all heat. Look mode says whether it has power. |
| `priority` | Optional, for a machine: when its network can't power everything, the lowest priority switches off first. Default 5; the shipped heater is 4 and the scrubber 7. |
| `scrubs_pa_per_s` | Optional, with `draws_w`. While it has power, it turns this many pascals of CO₂ in the air of its tile back into O₂ each second, like the oxygen scrubber (2). You breathe out about two-thirds of a pascal of CO₂ a second into the air of your tile. |
| `thermostat_celsius` | Optional, with `draws_w`. It draws power only while the air of its tile is colder than this (whole °C), like the heater (20). Idling, it still counts as having power. |
| `bed` | Optional. It's a bed, like the crew bunks: you sleep faster beside one (D80), losing 4 points of sleep pressure a second instead of 3 on the floor. Left out, it isn't. |
| `refills_ml_per_s` | Optional. It refills oxygen canisters at this many millilitres a second, like your stasis chamber's emergency oxygen line (20): each second, the first canister inside it that isn't full (on its own or in a suit), and the canister of a sealed suit you wear while you stand beside it. Left out, it refills nothing. |

A game may have no furniture at all; the folder must still exist.

## Recipes (`recipes/*.json`)

How one structure becomes another, or how a piece of furniture is taken
away (smashed or dismantled) for what it's made of. The interact menu offers
an action on a tile only when a recipe for it exists: for the furniture
standing there first, then for the structure.

```json
{
  "recipes": [
    { "id": "cut_door", "action": "cut", "from": "door", "to": "damaged_door", "seconds": 120 },
    { "id": "patch_hull_crack", "action": "repair", "from": "hull_crack", "to": "hull_plating",
      "seconds": 60, "uses": [ { "item": "scrap", "count": 1, "tag": "metal" } ],
      "material": "from_used" },
    { "id": "smash_chair", "action": "smash", "furniture": "chair", "seconds": 15,
      "gives": [ { "item": "scrap", "material": "aluminium_alloy", "count": [0, 2] } ] },
    { "id": "dismantle_chair", "action": "dismantle", "furniture": "chair", "seconds": 30,
      "needs": { "SCREW": 1 },
      "gives": [ { "item": "scrap", "material": "aluminium_alloy", "count": 2 } ] }
  ]
}
```

| Field | Meaning |
|---|---|
| `id` | Unique across all recipe files. |
| `action` | The action that follows it, from `actions/`; its effect must be `recipe`. The action's rules (reach, line, tools from the material…) apply. Today: `open`, `close`, `cut`, `repair`, `smash` and `dismantle`. |
| `from` | The structure it acts on, with `to`. Only one recipe per action per structure. |
| `to` | The structure it becomes. |
| `furniture` | Instead of `from` and `to`: the kind of furniture it acts on, which it takes away (every tile of it); anything inside spills on the floor. Only one recipe per action per kind of furniture. |
| `cable` | Instead of `from` and `to` or `furniture`: the kind of cable it acts on, run through the tile (D76). It's offered only where no recipe for the same action fits the furniture or the structure there. |
| `cable_to` | Optional, only with `cable`: the kind of cable it becomes (a burnt-out cable mended into cable, a switch flipped). Left out, the cable is taken out of the tile. |
| `seconds` | How long it takes (at least 1). If the player blacks out partway, nothing changes and nothing is used. |
| `uses` | Optional. Items it uses up from your pockets, then from containers within reach, as `{ "item": id, "count": n }` (n at least 1), and optionally `"tag"`: only items of a material with that tag count and get used. The menu shows them ("Repair: 1 metal scrap") and says if you're short. |
| `gives` | Optional. Items it leaves on the floor where the work was done (at your feet if the result is solid), as `{ "item": id, "material": id, "count": n }`: the material is optional (the item's own), and the count is a number or `[least, most]`, a range rolled each time (from the game's seed, so a replay rolls the same). Smashing gives ranges; dismantling gives everything. |
| `material` | Optional. `kept` (the default): the tile keeps its material. `from_used`: it becomes the material of the first item used (steel scrap makes a steel patch); needs `uses`, and a structure. |
| `needs` | Optional. Tool levels it needs, all of them, like `{ "WELD": 1 }`, whatever the material. Qualities from `qualities/`. |

## Crafts (`crafts/*.json`)

How to make items from items in your pockets or in containers within
reach (a locker beside you), on the crafting screen
(`C`). You know a craft once you've carried any kind of item it uses at
some time (D82): pick up your first scrap and the shiv comes to mind,
with everything else made with scrap, and the crafting screen says what
each still needs, so it's something to look for.

```json
{ "crafts": [
  { "id": "shiv", "makes": "shiv", "material": "from_used", "seconds": 300,
    "uses": [ { "item": "scrap", "count": 1, "tag": "rigid" } ] },
  { "id": "rags", "makes": "rag", "count": 2, "material": "from_used", "seconds": 60,
    "uses": [ { "item": "scrap", "count": 1, "tag": "fabric" } ], "needs": { "CUT": 1 } } ] }
```

| Field | Meaning |
|---|---|
| `id` | Unique across all craft files. |
| `makes` | The item it makes, from `items/`. |
| `count` | Optional. How many it makes (at least 1). Default 1. |
| `material` | Optional. `own` (the default): the made item's own material. `from_used`: the material of the first item used, so bone scrap makes a bone shiv; needs `uses`. |
| `uses` | Optional. Items it uses up from your pockets first, then from containers within reach, written as in recipes, each optionally with a `tag` (only items of a material with it count). Carrying every kind listed here, once, is what teaches you the craft; a craft that uses nothing is always known. |
| `needs` | Optional. Tool levels it needs, all of them, like `{ "CUT": 1 }`, from anything you carry or have in a container within reach. |
| `seconds` | How long it takes (at least 1). Blacking out partway makes nothing and uses nothing. |

What you make goes into your pockets, or falls at your feet if there's no
room. The screen lists every craft you know, with what it uses and how
long it takes, greyed with the reason if you can't make it yet ("needs
CUT 1", "needs 1 rigid scrap").

## Constructions (`constructions/*.json`)

What you can build on the build screen (`B`, decision D75): a structure
that takes a tile's place (a partition wall, a door) or a piece of
furniture that stands on it (a locker, a workbench). Choose one, then a
direction: it's built on the tile beside you that way. As with crafts, you
know a construction once you've carried any kind of item it uses (D82), and
its items and tools can come from your pockets or a locker beside you.

```json
{ "constructions": [
  { "id": "partition_wall", "structure": "partition_wall", "on": ["deck_plating"],
    "material": "from_used", "seconds": 1200,
    "uses": [ { "item": "metal_plate", "count": 2 }, { "item": "metal_pipe", "count": 2 },
              { "item": "fasteners", "count": 4 } ],
    "needs": { "WRENCH": 1 } },
  { "id": "locker", "furniture": "locker", "on": ["deck_plating"], "seconds": 900,
    "uses": [ { "item": "metal_plate", "count": 3 }, { "item": "fasteners", "count": 4 } ],
    "needs": { "WRENCH": 1 } } ] }
```

| Field | Meaning |
|---|---|
| `id` | Unique across all construction files. |
| `structure` | The structure it turns the tile into, from `structures/`. Give exactly one of this, `furniture` and `cable`. |
| `furniture` | The kind of furniture it puts on the tile, from `furniture/`. A piece more than one tile across has the chosen tile as its top-left one, and every tile it covers must suit it. |
| `cable` | The kind of cable it runs through the tile, from `cables/`: under the floor or inside the wall, whatever stands or lies there, so long as the tile has no cable yet. You can lay it under your own feet. |
| `on` | The structures it can be built on (at least one), or for cable, run through. Furniture needs ones you can walk on. |
| `material` | Optional. `own` (the default): the structure's or furniture's own material. `from_used`: the material of the first item used; needs `uses`. |
| `uses` | Optional. Items it uses up, written as in crafts. Carrying every kind listed, once, teaches it; one that uses nothing is always known. |
| `needs` | Optional. Tool levels it needs, all of them, like `{ "WRENCH": 1 }`. |
| `seconds` | How long it takes (at least 1). Blacking out partway builds nothing and uses nothing. |

A tile can't be built on if you can't see it, it isn't beside you, you
stand on it, it isn't one of `on`, furniture stands there, or something
lies on it; the log says which. Taking a built thing down is an ordinary
recipe: `dismantle_partition_wall` in `recipes/salvage.json` turns a
partition wall back into deck plating, and lockers and workbenches
already have dismantling recipes.

## Wear (`wear/*.json`)

What wears out while it runs, and how it's kept going (decision D89).
Loaded last, since each entry names a thing of an earlier kind. Anything
without an entry never wears, like your stasis chamber.

```json
{ "wear": [
  { "structure": "circuit_light", "days_per_percent": 1,
    "needs": { "SOLDER": 1 }, "seconds": 600,
    "repair": [ { "item": "glass_lens", "count": 1 } ] } ] }
```

| Field | Meaning |
|---|---|
| `structure`, `furniture` or `cable` | Exactly one: the id of what wears. |
| `days_per_percent` | How many days of running it takes to lose its first 1% when new. It wears twice as fast for every tenth it has lost, so from a fifth left it's gone within hours. *Running* means: cable on a network power is flowing through, a machine drawing power, a generator supplying a network that uses it, a battery bank charging or draining, a crank being worked. |
| `needs` | Optional. Tool levels the `maintain` action (`M` in the interact menu) takes, all of them. |
| `seconds` | How long maintaining it takes when it's worn right out; in proportion to how worn it is, but never under a tenth of this. |
| `repair` | Optional. Parts it takes as well once it's broken (worn to nothing), like `uses` in a recipe. Broken cable conducts nothing; a broken machine neither draws nor supplies power. |

Look mode says how worn anything is, once it isn't new, and what a broken
one needs. The log warns as it falls past half and a fifth, and when it
breaks.

## Cables (`cables/*.json`)

Kinds of cable for the ship's hidden wiring (D76): what each tile's cable
is, laid by maps (`decks[].wiring`), constructions and recipes. Cable runs
under floors and inside walls, one per tile, and isn't drawn on the map;
the power overlay (`P`) shows it, green where it's live, yellow where
batteries are keeping it going, red where it's dead and magenta where it
carries nothing.

```json
{ "cables": [
  { "id": "cable", "name": "power cable", "description": "Insulated copper cable.",
    "material": "copper" },
  { "id": "burnt_cable", "name": "burnt-out cable", "description": "It carries nothing.",
    "material": "copper", "conducts": false } ] }
```

| Field | Meaning |
|---|---|
| `id` | Unique across all cable files. |
| `name`, `description` | What look mode says about the wiring in a tile. |
| `material` | What it's made of. |
| `conducts` | Optional, default `true`. Whether power passes along it. A burnt-out cable or a switch that's off doesn't, and so splits the network. |

A **network** is a connected run of conducting cable: each cable joins the
cables on the four tiles beside it, on the same deck. Every second, each
network sets watts against watts (D78): the `supplies_w` of its
structures (and a hand crank's `crank_w` while it's worked) against the
`draws_w` of its machines. A surplus charges its battery banks; a
shortfall comes out of them, each at up to its `battery_w`. If that's
still not enough, machines switch off, the lowest `priority` first, until
what's left fits (a brown-out, logged as "Not enough power"). A furniture
machine is on the network of the first of its tiles with cable. Every
watt a machine draws warms the air of its tile, or for one set into a
wall, the air beside it (D79). Mending,
switching and taking up cable are recipes with `cable` (see
`recipes/wiring.json`); laying it and building a switch are constructions
with `cable`.

## Items (`items/*.json`)

Things you can pick up, carry and wear, grouped by kind (`clothing.json`,
`tools.json`, `salvage.json`, `power.json`). An item is an item type made of a material;
its weight is worked out: volume × the material's density × how solid it
is, plus whatever is in its pockets.

```json
{
  "items": [
    { "id": "basic_laser_cutter", "name": "basic laser cutter",
      "description": "A handheld fibre-laser cutter, about a kilowatt.",
      "material": "aluminium_alloy",
      "volume_ml": 800, "solid_percent": 50, "qualities": { "LASER": 1 },
      "power": { "watts": 1000, "cell": "power_cell" } },
    { "id": "power_cell", "name": "power cell", "description": "A lithium cell.",
      "material": "aluminium_alloy", "volume_ml": 150, "solid_percent": 80,
      "cell": { "capacity_kj": 300 } },
    { "id": "jumpsuit", "name": "jumpsuit", "description": "A crew jumpsuit.",
      "material": "cotton_fabric", "volume_ml": 2000, "solid_percent": 30,
      "wear": { "slot": "body", "pockets": [
        { "name": "left hip pocket", "volume_ml": 1000, "max_mass_g": 2500 } ] } }
  ]
}
```

| Field | Meaning |
|---|---|
| `id` | How maps refer to it. |
| `name`, `description` | Shown in messages, look mode and the inventory. Items are named with their material: "scrap (Steel)". |
| `material` | What it's made of, unless the map says otherwise. |
| `volume_ml` | How much room it takes, in millilitres (above 0). |
| `solid_percent` | How much of that volume is solid material, 1 to 100: 100 for a lump of scrap, 50 for a tool full of air and wiring. |
| `qualities` | Optional. Tool qualities it has, levels 1 to 10, like `{ "LASER": 1 }`. Each must be a quality from `qualities/`. |
| `wear` | Optional. Makes it wearable: `slot` is where it goes (`"body"`, `"feet"`, `"back"`; any name), and you wear one thing in each slot, so boots replace shoes; `pockets` lists what it gives you to carry things in, each with a `name`, a `volume_ml` and a `max_mass_g` (a sling pack's is 8 L). You put things on and take them off on the wear screen (`W`), from your pockets, the floor beside you or a locker beside you. `air`, optional, makes it a sealed suit: `canister` names the oxygen canister it takes and `ml_per_s` (at least 1) is what it uses each second you can't breathe the air around you; in air you can breathe it uses nothing. The canister goes in the same slot a tool's cell would, so a sealed suit can't also take a cell, and `r`/`u` load and take out its canister, even while you wear it. The rescue suit uses 36 ml a second. |
| `light` | Optional. It gives light, reaching this many tiles (1 to 20): around it where it lies, or around you when you wear or carry it (the brightest thing you have counts). The hand lamp reaches 4. With `power`, only while it's switched on (`a` on the inventory screen) and its cell isn't flat. |
| `cell` | Optional. Makes it a power cell holding `capacity_kj` kilojoules when full (1 to 4000). Each cell keeps its own charge, in joules. A replacement cell may also specify `fits`, the ID of the standard cell whose slots it fits. |
| `power` | Optional. It runs on a power cell: `cell` names the cell item it takes, and `watts` (at least 1) is what it draws. A light draws it every second it's on, and goes out, switched off, when its cell runs flat. A tool draws it for every second of work it does: a recipe or craft that needs one of its qualities takes the recipe's `seconds` × `watts` joules from its cell, and the tool only counts if its cell holds that much ("The basic laser cutter's cell is too low for that"). A tool that needs no cell is used first. `r` on the inventory screen loads the fullest cell you carry, `u` takes it out. Not both `cell` and `power`. |
| `canister` | Optional. Makes it an oxygen canister holding `capacity_ml` millilitres of oxygen at normal pressure when full (1 to 100,000). Each canister keeps its own `o2_ml`. Not with `cell` or `power`. The oxygen canister holds 8 L: 3 min 42 s in the rescue suit. |

## The terminal game's tile set and keys (`tui/`)

The simulation never sees these two files: they're the terminal game's
own, how it shows the content and how you act on it. Each is one file,
an object from content ids to how that thing is shown, checked against
the content when the game starts. Every structure, piece of furniture,
item, kind of cable and material must have an entry, and every action a
key; an entry for an id that doesn't exist, an id listed twice or a
glyph that isn't one character stops the game with a message naming the
file and the id. Each has a schema in `tui/schema/`, regenerated with
`NIGHTHAWK_WRITE_SCHEMAS=1 cargo test -p nighthawk-tui schemas`.

**The tile set**, `tui/tiles.json`:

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
| `structures` | Each structure's `glyph`, the one character the map draws it with, and optionally its `colour`. Without one, ladders are cyan, leaks red (bold from 100 cm²), floor dark grey, and solid structures their material's colour. Doors are `light_red`; a damaged door is `red`. |
| `furniture` | Each kind of furniture's `glyph`, drawn on every tile it covers, and optionally its `colour`; without one it takes its material's. |
| `items` | Each item's glyph, drawn lying on the floor in its material's colour. |
| `cables` | Each kind of cable's glyph, how the power overlay draws it. |
| `materials` | Each material's colour: what walls (and items) made of it are drawn in. |

Colours are `white`, `grey`, `dark_grey`, `red`, `yellow`, `green`, `cyan`,
`blue`, `magenta` and `light_red`, a short list every terminal can show
(D16).

**The keys**, `tui/keys.json`: the key for each action in `actions/`.

```json
{ "$schema": "schema/keys.schema.json",
  "actions": { "open": "o", "close": "c", "cut": "x", "pick_up": "g" } }
```

Each key is one character, used by one action, and none may be a key the
game already uses: a movement key (`hjkl yubn`, arrows, numpad, `.`), `V`,
`e` or `q` (which put the cursor away) or `?` (help); a `shortcut`
action's key, which works while playing too, may not be one used then
either (`a t V e i S q Q`…). The interact menu lists the actions in the
order of `actions/`, each with its key.

## Maps (`maps/*.json`)

A map says what's where in object ids alone (D94): which structure each
tile is, the cable through it, the furniture standing on it and the items
lying there. It says nothing about how anything looks: drawing is the
front-end's business (the terminal's tile set is in `tui/`). The game
writes maps this way too, so what the level editor saves (`--edit`) is
exactly what's shipped, and `nighthawk-ship rewrite MAP` prints any map as
the game would write it.

```json
{
  "id": "closet",
  "name": "Supply closet",
  "start": [1, 1, 0],
  "decks": [ {
    "name": "Closet",
    "tiles": [
      [["bulkhead", 4]],
      [["bulkhead", 1], ["deck_plating", 2], ["bulkhead", 1]],
      [["bulkhead", 1], ["deck_plating", 1], ["deck_plating", 1, "bone"], ["bulkhead", 1]],
      [["bulkhead", 4]]
    ],
    "cable": [ [], [[null, 1], ["cable", 2]] ],
    "furniture": [ { "at": [2, 2], "furniture": "locker",
                     "contents": [ { "item": "screwdriver" } ] } ],
    "items": [ { "at": [1, 1], "items": [ { "item": "scrap", "count": 4 } ] } ]
  } ]
}
```

| Field | Meaning |
|---|---|
| `id`, `name` | The id must match the file name; the name is the map panel's title. |
| `start` | Where the player starts: `[column, row, deck]`, on floor, not inside furniture in the way. |
| `outside` | Optional: the structure everywhere the decks don't reach, normally `"space"`. With it, decks can be different sizes, rows different lengths, and each deck can sit at an `origin`. |
| `player_wears`, `intro` | Optional, as below: what the player starts out wearing, and the log's opening lines. |
| `decks` | Bottom to top: the first is deck 0. |
| `decks[].name`, `pressure`, `temperature`, `origin` | Optional, as below. |
| `decks[].tiles` | Each row of the deck, left to right, as runs: `["bulkhead", 3]` is three tiles of bulkhead, `["deck_plating", 2, "bone"]` two of bone deck plating (a material other than the structure's own). Without an `outside`, every row and deck must be the same size. |
| `decks[].cable` | Optional: each row's cable, as runs, `null` for none: `[[null, 3], ["cable", 4]]`. Rows past the last listed, and tiles past a row's last run, have none. |
| `decks[].furniture` | Optional: each piece, at its top-left tile `[column, row]`: `{ "at": [7, 4], "furniture": "locker" }`, with `"turned": true` to turn it a quarter and `"contents"` (an item list) for what's inside. Pieces stand on free floor and their contents must fit. |
| `decks[].items` | Optional: items lying on a floor tile: `{ "at": [9, 9], "items": [ { "item": "scrap", "count": 4 } ] }`. |

Every `at` and the `start`'s column and row count from the deck's own
top-left corner. Mistakes name the deck, row and column.

### Drawn maps (tests and sketches)

The loader also reads maps drawn as rows of characters, which tests use to
sketch small rooms in a few lines. A `legend` says which structure each
character stands for; the characters are only keys, unrelated to how
anything is drawn on screen. `@` marks where the player starts: it must
appear exactly once, and the legend says what it stands on (something
walkable). A map without a top-level `start` is read this way:

```json
{
  "id": "closet",
  "name": "Supply closet",
  "legend": { "#": "bulkhead", ".": "deck_plating", "@": "deck_plating",
              ">": "ladder_up", "<": "ladder_down" },
  "decks": [
    { "name": "Lower closet",
      "rows": ["#####",
               "#.@>#",
               "#####"] },
    { "name": "Upper closet",
      "rows": ["#####",
               "#..<#",
               "#####"] }
  ]
}
```

| Field | Meaning |
|---|---|
| `id` | Must match the file name (`closet.json` → `"closet"`) |
| `name` | Shown as the map panel's title |
| `legend` | One character → a structure's id, made of the structure's own material: `"#": "bulkhead"`. Or an object, to give it another material or lay items on it: `"H": { "structure": "bulkhead", "material": "nanocarbon_alloy" }`. An open door is its own structure: `"'": "door_open"`. Mistakes name the character: an unknown structure or material, or `@` standing on something solid. |
| `legend[].items` | Optional, in the object form: items lying on that tile, like `"s": { "structure": "deck_plating", "items": [ { "item": "scrap", "count": 4 } ] }`. Each entry is an `item`, optionally a `material` other than its own (`"material": "bone"` makes Scrap (Bone)), a `count` (default 1), and, for power, a `charge_percent` (0 to 100): a cell's or a canister's charge (full without one), or for something that runs on a cell or breathes from a canister, a new one that full in its slot (with none, it comes without). Items need a walkable tile. |
| `legend[].furniture` | Optional, in the object form: furniture standing on that tile, like `"C": { "structure": "deck_plating", "furniture": "stasis_chamber" }`. Draw **every tile the furniture covers** with that character: `CC` is one chamber two tiles long, and `CCCC` is two side by side. The loader cuts the drawing into pieces in reading order (the first tile of a piece it meets is its top-left), and a drawing that doesn't fit says where, like `deck 0, row 1, column 22: the stasis_chamber 'C' starting here also needs row 1, column 23 drawn as 'C'`. Furniture needs a walkable structure under it, and `@` can only stand on furniture you can walk through. |
| `legend[].turned` | Optional, with `furniture`: turns it a quarter, swapping its width and height, so a chamber two tiles across runs two tiles down: `"c": { "structure": "deck_plating", "furniture": "stasis_chamber", "turned": true }`. |
| `legend[].contents` | Optional, with `furniture` that holds things (`holds_ml`): items inside it, written like `items`: `"G": { "structure": "deck_plating", "furniture": "locker", "contents": [ { "item": "hand_lamp" } ] }`. Every piece drawn with that character gets its own. They must fit: `legend entry 'G': its contents take 900 ml, but a crate holds 0 ml`. |
| `player_wears` | Optional. What the player starts out wearing, as a list of items like `[ { "item": "jumpsuit" }, { "item": "deck_shoes" } ]`. Everything in it must be wearable, and no two in the same slot. |
| `intro` | Optional. The lines the log opens with when a new game starts on this map, like `[ "Emergency power offline. Generator access passage losing pressure." ]`. Each should fit the 78-column log. |
| `decks` | Listed bottom to top: the first is deck 0. All decks must be the same size, unless the map has an `outside`. |
| `outside` | Optional. The structure everywhere the decks don't draw, normally `"space"` (deep space, which has `"outside": true`). With it, decks can be different sizes and rows different lengths: each deck is placed at its `origin` and the rest of the map is filled with this. A ship can be any shape: the hull beside space loses heat as the map's edge does. |
| `decks[].origin` | Optional, with `outside`. Where the deck's top-left corner sits on the map, `[column, row]`; `[0, 0]` if left out. Its `wiring`, `furniture`, `stock` and `items` count from there too. |
| `decks[].name` | Optional. Shown as the map panel's title on that deck. Without it the deck is "Deck 0", "Deck 1" and so on. |
| `decks[].pressure` | Optional. The deck's starting air pressure as a percentage of normal ship air (101.3 kPa: 21% O2, 79% N2, a trace of CO2), from 0 (vacuum) to 200. Default 100. Each second, air evens out across every connected open space (joined by open floor, open doors and ladders), so a deck at 60% next to a full one shares their air as soon as time passes. |
| `decks[].temperature` | Optional. The deck's starting air temperature in whole °C, from −270 (about as cold as deep space) to 200. Default 20. Vacuum has no temperature, so it doesn't matter on a deck at pressure 0. Warm and cold air mix where they meet, and heat slowly leaks out through the hull (the solid tiles around the map's border). |
| `decks[].legend` | Optional. More legend entries for this deck only, in the same forms as `legend`, added to the map's: a big ship keeps each deck's own lockers and their contents next to the deck that uses them. An entry here for a character the map's legend also has wins on this deck, so `"c"` can be a crate of plate on one deck and a crate of battery paste on another. Mistakes name the deck: `deck 1's legend: legend entry 'Q' is "cheese_wall", which isn't a structure`. |
| `decks[].rows` | The deck drawn as text, one string per row. |
| `wiring_legend` | Optional. One character → a kind of cable from `cables/`, for the decks' `wiring` rows: `{ "=": "cable", "%": "burnt_cable" }`. A space always means no cable, so it can't be a key. |
| `decks[].wiring` | Optional. The ship's cable on that deck, drawn over `rows` in the characters of `wiring_legend`: cable runs under floors and through walls, one per tile. A space, or anything past the end of a short row or after the last row, is no cable. |
| `furniture_legend` | Optional (layers, an experiment). One character → a kind of furniture, for the decks' `furniture` rows: `{ "K": "locker", "c": { "furniture": "stasis_chamber", "turned": true } }`. A space always means no furniture. |
| `decks[].furniture` | Optional (layers). Furniture drawn over `rows` in the characters of `furniture_legend`, every tile of each piece, cut into pieces as in `rows`. Furniture here stands on any floor, so `rows` only need say what each tile is. A map can draw some furniture in `rows` and some here, but not both on one tile. |
| `decks[].stock` | Optional (layers). What's inside furniture, each by its top-left tile, `[column, row]`: `{ "at": [7, 4], "contents": [ { "item": "screwdriver" } ] }`. So a locker is one character however it's stocked. |
| `decks[].items` | Optional (layers). Items lying on the floor, by tile: `{ "at": [9, 9], "items": [ { "item": "scrap", "count": 4 } ] }`. |

A drawn map can also put furniture on its own layer (`furniture_legend`
and `decks[].furniture` rows) and list contents and items by where they are
(`decks[].stock`, `decks[].items`), as in the table above.

### The shipped maps

- **`aft_ring.json`**, the *Aft habitation ring*: the starting ship, two
  decks of 38 × 14. Most of the tests play on it.
- **`nighthawk.json`**, *The Nighthawk*: the big ship of M4.4 (D91), five
  hand-drawn decks of 64 × 32, bottom to top: the stasis and medical deck
  (where you wake, with the same generator rescue as the starting ship), crew
  quarters, the maintenance deck, the hydroponics deck, and the engineering
  and command deck. Start a game on it with `--ship nighthawk`. It's dense
  on purpose, about 820 pieces of furniture, so there's plenty to trim. Each
  deck has its own power source to bring back (the emergency generator's
  fuse, two dry fuel cell stacks, a second blown generator and the seized
  auxiliary generator), since networks don't climb between decks, and its
  own wiring with burnt runs and switches left off.

- **`shuttle.json`**, the *Shuttle Kestrel*: a tiny two-deck ship that
  isn't a box (an experiment): its decks are different sizes, the cockpit
  sits at an `origin` over the cargo deck's ladder, and space lies around
  the hull. `--ship shuttle` starts a game on it.

### Stairs

Stairs come in pairs. A ladder up (a structure with `"climb": "up"`, `>` in
the example) needs a ladder down (`"climb": "down"`, `<`) at **exactly the
same row and column on the deck above**, and a ladder down needs one up
below it. A ladder without its partner is an error naming its spot, for
example
`stairs up at deck 0, row 2, column 27 need stairs down at the same spot on deck 1`.
Climbing takes 20 seconds.

Mistakes are caught when the game loads, with the exact place named, for example
`deck 0, row 1, column 2: 'x' is not in the legend`. Misspelled field names are errors too.
`cargo test` loads every map in this folder, so a broken map also fails the tests.
It also checks that **every open tile can be reached from `@`**, across
decks by stairs and through doors (closed doors count, since the player can
open them), so a room sealed off by mistake fails too.

## How to add things

None of these needs Rust or recompiling: add the JSON, restart the game.
Put new entries in a new file if you like (every `.json` file in a folder
is loaded); `cargo test` then checks them along with everything else.

Each new thing takes two entries: the content (what it is, in its folder)
and how the terminal game shows it (in `tui/tiles.json`, and for an
action, its key in `tui/keys.json`). The game won't start until every
thing has its tile and every action its key, and the error names what's
missing: `data/tui/tiles.json: structure "hatch" has no tile`.

### A new kind of door

A heavy steel hatch that's slow to open: two structures (shut and open)
and three recipes. In `structures/hatches.json`:

```json
{ "$schema": "../schema/structures.schema.json", "structures": [
  { "id": "hatch", "name": "hatch", "description": "A heavy steel hatch, shut.",
    "material": "steel" },
  { "id": "hatch_open", "name": "open hatch", "description": "A heavy steel hatch, open.",
    "material": "steel", "walkable": true } ] }
```

How they look, in `tui/tiles.json`'s `structures`:

```json
"hatch": { "glyph": "=", "colour": "light_red" },
"hatch_open": { "glyph": "_", "colour": "light_red" },
```

And in `recipes/hatches.json`:

```json
{ "$schema": "../schema/recipes.schema.json", "recipes": [
  { "id": "open_hatch", "action": "open", "from": "hatch", "to": "hatch_open", "seconds": 6 },
  { "id": "close_hatch", "action": "close", "from": "hatch_open", "to": "hatch", "seconds": 6 },
  { "id": "cut_hatch", "action": "cut", "from": "hatch", "to": "damaged_door", "seconds": 300 } ] }
```

Use it in a map's legend (`"=": "hatch"`). Walking into it opens it,
because the `open` action is `on_bump`; `c` closes it; and it can be cut
open, needing `LASER 2`, because the `cut` action takes its level from the
material, steel.

### A new tool, verb and recipe: riveting

What the proof test `crates/nighthawk-sim/tests/new_content.rs` adds: one
entry in each of four folders. A quality, what a tool can do (in
`qualities/`):

```json
{ "id": "RIVET", "name": "riveting", "description": "Joining plates with rivets." }
```

A tool that does it (in `items/`):

```json
{ "id": "rivet_gun", "name": "rivet gun", "description": "A pneumatic rivet gun.",
  "material": "steel", "volume_ml": 300, "solid_percent": 50,
  "qualities": { "RIVET": 1 } }
```

and its glyph (in `tui/tiles.json`'s `items`): `"rivet_gun": "!"`.

The verb, with its rules (in `actions/`):

```json
{ "id": "rivet", "name": "Rivet", "reach": 1, "clear_of_items": true,
  "done": "You rivet the {was} shut." }
```

and its key (in `tui/keys.json`'s `actions`): `"rivet": "z"`.

And what it does to what (in `recipes/`):

```json
{ "id": "rivet_hull_crack", "action": "rivet", "from": "hull_crack", "to": "hull_plating",
  "seconds": 90, "needs": { "RIVET": 1 }, "uses": [ { "item": "scrap", "count": 1 } ],
  "material": "from_used" }
```

The interact menu then offers `z  Rivet: 1 scrap` on every hull crack,
greyed with "needs RIVET 1" until you carry the rivet gun. The shipped
`weld` action (`data/actions/basic.json`, `data/recipes/repairs.json`)
is built the same way.

### A new kind of tile

A floor grate is a walkable structure; a weak, leaky panel is a solid one
with a `leak_cm2`; a ceiling lamp over a walkway is a walkable one with a
`light`. Properties are all there is to a tile's simulation:
`walkable`, `leak_cm2`, `climb`, `see_through`, `light`, `interlock_tiles`, `supplies_w` and `draws_w` (see [Structures](#structures-structuresjson)).
