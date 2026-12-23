# Playing in the browser, and one API for every front-end

*Agreed with the owner 2026-12-21 (D98). Progress is in [Steps](#steps).*

## Goal

Run one command, open the address in a browser, and play the same game with graphics, on a computer or a phone. The terminal version stays. The square grid stays.

The bigger aim is **being able to tell what's going on and what you can do**: point at a tile to see what it is, click or tap to list everything you can do to it, with the reason for what you can't.

## One API

```text
 nighthawk-sim          the rules: pure Rust, no files, no words
      ▲
 nighthawk-api          words, saves, data loading, and the API:
      ▲                 a Scene (what you can see and do) and commands
      ├── in the same program ── nighthawk-tui     (terminal)
      └── over HTTP ──────────── nighthawk-server ── desktop page, phone page
```

- **The API is the same whoever asks.** It's a set of Rust types in `nighthawk-api` that also turn into JSON. A program that links the crate calls it directly; a browser gets the same thing over HTTP.
- **The terminal needs no server.** It uses the API inside its own program. An option to join a running game (`--connect`) can come later.
- **It says what things are, never how they look** (D94 taken further): content ids, names, descriptions and readings. No glyphs, colours, keys or layout.
- **Every choice comes with the command that does it,** or the reason you can't. A front-end sends the command back unread, and decides no rules.
- **A panel is a list of choices too** (D100). Your pockets, crafting, building and the rest are all one shape: headed sections of entries, each with its choices. A choice either sends commands or opens the next question, so front-ends draw one kind of thing and the order of questions is decided once.
- **It holds only what your character can see or remembers,** so no front-end can give anything away.
- **It carries a number that goes up with every change.** A command sent from an out-of-date screen is refused and answered with the present state, so two devices can share a game without surprises.

## The server

- `cargo run -p nighthawk-server`, with `--port`, `--listen`, `--ship` and `--seed`.
- **Plain requests, not a WebSocket:** time moves only when you act (D7), so every update answers a request.
- **Two pages, one script for talking to the API and one for drawing the map.** `/` guesses which page from the browser's user agent. A link on each page switches to the other and remembers it (a cookie), because devices misreport themselves.
- **Reaching it from a phone:** plain HTTP on a port, by the machine's Tailscale MagicDNS name. It listens only on its own machine unless told otherwise: `--listen` with the machine's Tailscale address keeps it off the local network. Tailscale encrypts what passes between the devices. There's no password: anyone who can reach the port can play your game.
- **Other websites are kept out:** it answers only when asked for by a name that can't belong to a public website (this machine, an IP address, a MagicDNS name), and takes commands only from its own pages.
- **Saves:** the same file as the terminal. It saves within seconds of any change and on exit. A lock stops the terminal and the server using one save folder at once.

## Pages

The map is a `<canvas>`; panels are ordinary HTML. Plain JavaScript modules, no build step, all built into the program. Pictures are SVG, chosen by content id in `data/web/tiles.json`.

| | Desktop | Phone |
|---|---|---|
| Find out | Hover | Tap |
| Act | Click a tile, then a choice; or keys | Tap a tile, then a choice in the sheet that slides up |
| Move | Keys | Direction pad |
| Panels | Beside the map, always there | One at a time, from the bar at the bottom |

## Steps

Each ends playable, passes `scripts/check.sh` and changes no rules.

| Step | What |
|---|---|
| **W1: Shared crate** ✅ | Words, saves, data loading in `nighthawk-api`; every terminal screen identical (D98) |
| **W2: API, server, pages** ✅ | Look around, move, act on tiles, saving, both pages (D99). **Playtest here** |
| **W3: Your things** ✅ | Inventory, wearing, moving items, crafting, building, from the same list-of-choices shape (D100) |
| **W4: The rest** ✅ | Air, heat and power overlays, character, help (D100). The browser can now do all the terminal can, but the level editor |
| **W5: The terminal on the API** | `nighthawk-tui` stops asking the world directly (about 225 places), a panel at a time, screens identical |
| **W6: Art** | Better pictures; state shown on the tile (powered, broken, venting) |

Not in this plan: hexes, a browser level editor, sound, and hosting it for others (M7).
