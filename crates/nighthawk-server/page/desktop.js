// The desktop page: everything on screen at once, mouse and keyboard.

import * as api from "./api.js";
import { MapView, sameTile } from "./map.js";
import * as panels from "./panels.js";

const $ = (id) => document.getElementById(id);

const map = new MapView($("map"), await api.art(), {
  point: () => showLook(),
  pick: (tile) => pick(tile),
});

/** The choices the number keys do: those of the tile being shown. */
let numbered = [];

function pick(tile) {
  map.picked = sameTile(tile, map.picked) ? null : tile;
  map.draw();
  showLook();
}

/** Shows the picked tile, or else whatever the mouse is over. */
async function showLook() {
  const tile = map.picked ?? map.pointed;
  if (!api.game() || !tile) {
    numbered = [];
    $("look").replaceChildren(panels.el("p", { class: "dim" }, "Point at a tile to see what it is. Click to keep it here."));
    return;
  }
  const look = await api.look(tile);
  if (!look || !sameTile(look.at, map.picked ?? map.pointed)) return;
  numbered = panels.byPossible(look.choices).filter((c) => !c.blocked);
  $("look").replaceChildren(...panels.look(look, { keys: true }));
}

api.on("scene", (scene) => {
  const game = api.game();
  const curtain = panels.curtain(scene);
  $("curtain").hidden = !curtain;
  $("curtain").replaceChildren(...(curtain ? [curtain] : []));
  $("leave").hidden = !game;
  map.show(game);
  if (!game) return;
  if (map.picked && map.picked.z !== game.player.z) map.picked = null;
  $("deck").textContent = game.deck_name;
  $("clock").textContent = `Deck ${game.player.z + 1} of ${game.decks} · ${game.date} ${game.time}`;
  $("status").replaceChildren(
    ...panels.meters(game.meters),
    ...panels.readings(game.readings),
    panels.el("div", { class: "row" }, game.choices.map((c) => panels.choice(c))));
  $("reach").replaceChildren(panels.el("h2", {}, "Within reach"), ...panels.reach(game.reach, { pick }));
  $("log").replaceChildren(...panels.log(game.log));
  $("log").scrollTop = $("log").scrollHeight;
  showLook();
});

$("leave").onclick = () => api.request("leave");
panels.watchServer($("notice"));

const WAYS = {
  ArrowUp: "north", ArrowDown: "south", ArrowLeft: "west", ArrowRight: "east",
  k: "north", j: "south", h: "west", l: "east", y: "north_west", u: "north_east", b: "south_west", n: "south_east",
  Numpad8: "north", Numpad2: "south", Numpad4: "west", Numpad6: "east",
  Numpad7: "north_west", Numpad9: "north_east", Numpad1: "south_west", Numpad3: "south_east",
};

/** What a key asks for, or null. The numpad moves; the number row chooses. */
function keyCommand(e) {
  const numpad = e.code.startsWith("Numpad");
  const way = numpad ? WAYS[e.code] : WAYS[e.key];
  if (way) return { move: way };
  if (e.key === "." || e.code === "Numpad5") return "wait";
  if (e.key === ">") return { climb: "up" };
  if (e.key === "<") return { climb: "down" };
  return (!numpad && numbered[Number(e.key) - 1]?.command) || null;
}

window.addEventListener("keydown", (e) => {
  if (!api.game() || api.game().blackout || e.ctrlKey || e.metaKey || e.altKey) return;
  if (e.key === "Escape") return pick(null);
  const command = keyCommand(e);
  if (!command) return;
  e.preventDefault();
  api.command(command);
});

showLook();
api.refresh();
