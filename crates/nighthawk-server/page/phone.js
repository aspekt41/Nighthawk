// The phone page: the map, a direction pad, and one panel at a time in a
// sheet that slides up.

import * as api from "./api.js";
import { LEGENDS, MapView, sameTile } from "./map.js";
import * as panels from "./panels.js";

const $ = (id) => document.getElementById(id);
const { el } = panels;

/** Held sideways, the sheet is beside the map instead of over its bottom. */
const SIDEWAYS = "(orientation: landscape)";

/** What the sheet shows: a tile ({ tile }), a page ({ page }), a panel ({ panel }), or null. */
let open = null;
/** The panel in the sheet as the server last gave it, or null. */
let shown = null;

const map = new MapView($("map"), await api.art(), { pick: (tile) => pick(tile) });
panels.watchServer($("notice"));

function show(what) {
  // A new thing starts from its top.
  $("body").scrollTop = 0;
  open = what;
  map.picked = what?.tile ?? null;
  map.draw();
  return fill();
}

const go = (panel) => show({ panel });
/** Says which panel to show from now on: the next scene draws it. */
const settle = (panel) => (open = { panel });

/** A tap on the map: an answer, if a panel is asking which way; or a look. */
function pick(tile) {
  const marked = panels.marks(shown).find((mark) => sameTile(mark.at, tile));
  if (!marked) return show({ tile });
  settle(shown.then);
  return panels.choose(marked.offer, marked);
}

/** The panels each tab leads to. The first is what the tab opens. */
const GROUPS = {
  things: [["Inventory", "inventory"], ["Move", { around: { into: null } }], ["Wear", "wear"]],
  make: [["Craft", "crafting"], ["Build", "building"], ["Ingredients", "ingredients"]],
  you: [["You", "you"]],
};

/** The tab a panel is under. */
const tabOf = (panel) =>
  Object.keys(GROUPS).find((tab) => GROUPS[tab].some(([, show]) => panels.nameOf(show) === panels.nameOf(panel)));

/** The buttons that switch between a tab's panels. */
function switcher(panel) {
  const group = GROUPS[tabOf(panel)];
  if (group.length < 2) return [];
  return [el("div", { class: "switcher" }, group.map(([label, to]) =>
    el("button", { type: "button", class: panels.nameOf(to) === panels.nameOf(panel) ? "on" : "", onclick: () => go(to) }, label)))];
}

const wide = (label, onclick) =>
  el("button", { class: "choice", type: "button", onclick }, el("span", { class: "label" }, label));

const PAGES = {
  reach: (game) => [el("h2", {}, "Within reach"), ...panels.reach(game.reach, { pick: (tile) => show({ tile }) })],
  log: (game) => [el("h2", {}, "Messages"), ...panels.log(game.log).reverse()],
  menu: (game) => [
    el("h2", {}, "Menu"),
    ...game.choices.map((c) => panels.choice(c, { after: () => show(null) })),
    wide("Messages", () => show({ page: "log" })),
    wide("Help", () => show({ page: "help" })),
    wide("Save and go to the menu", () => api.request("leave")),
    el("a", { class: "choice", href: "/desktop" }, el("span", { class: "label" }, "Switch to the desktop view")),
  ],
  help: (game) => [
    el("h2", {}, "Help"),
    el("p", { class: "dim" }, `Seed ${game.seed}. The game saves itself every few seconds.`),
    ...panels.help([
      ["The map", [
        ["tap", "a tile: see what it is and what you can do to it"], ["drag", "slide it"], ["pinch", "zoom"],
        ["yellow dot", "something you can do beside you"], ["Air Heat Power", "colour the map by them"]]],
      ["The pad", [["arrow", "step; hold it to keep walking"], ["·", "wait"]]],
      ["Tabs", [
        ["Nearby", "everything you can do beside you, like closing a door"],
        ["Things", "what you carry and wear, and moving it about"],
        ["Make", "craft, build, and where to find what it takes"],
        ["You", "how your body is doing, and the air here"],
        ["Menu", "climb, wait, sleep, messages, and leaving"]]],
    ]),
  ],
};

/** What to put in the sheet for `wanted`, or null if it couldn't be had. */
async function contents(wanted, game) {
  if (wanted.page) return PAGES[wanted.page](game);
  if (wanted.tile) {
    const look = await api.look(wanted.tile);
    return look && panels.look(look);
  }
  const panel = await api.panel(wanted.panel);
  if (!panel || open !== wanted) return null;
  shown = panel;
  const parts = panels.panel(panel, { go, settle });
  if (panels.nameOf(panel.then) === "you") parts.push(...panels.readings(game.readings));
  return [...switcher(panel.then), ...parts];
}

/** Fills the sheet with what's open, or puts it away. */
async function fill() {
  const game = api.game();
  const wanted = open;
  shown = wanted?.panel ? shown : null;
  const parts = game && wanted ? await contents(wanted, game) : [];
  if (!parts || open !== wanted) return;
  const tab = wanted?.page ?? tabOf(shown?.then);
  for (const button of document.querySelectorAll("[data-tab]")) button.classList.toggle("on", button.dataset.tab === tab);
  $("sheet").hidden = !parts.length;
  $("pad").hidden = $("overlays").hidden = !!parts.length;
  panels.replace($("body"), parts);
  map.marked = panels.marks(shown).map((mark) => mark.at);
  // While a sheet is up, you and the tile it's about stay in the gap.
  const top = parts.length ? $("last").offsetTop + $("last").offsetHeight : 0;
  const { offsetWidth, offsetHeight } = $("sheet");
  if (matchMedia(SIDEWAYS).matches) map.cover(top, offsetWidth, 0);
  else map.cover(top, 0, offsetHeight);
}

// --- Overlays ---

let overlay = null;

async function fillOverlay() {
  const wanted = overlay;
  const shading = wanted && api.game() ? await api.overlay(wanted) : null;
  if (wanted !== overlay) return;
  map.shading = shading;
  map.draw();
  $("legend").hidden = !shading;
  $("legend").replaceChildren(...(shading ? panels.legend(LEGENDS[wanted]) : []));
  for (const button of $("overlays").children) button.classList.toggle("on", button.dataset.overlay === wanted);
}

$("overlays").append(...[["Air", "air"], ["Heat", "heat"], ["Power", "power"]].map(([label, of]) =>
  el("button", {
    type: "button", "data-overlay": of,
    onclick: () => {
      overlay = overlay === of ? null : of;
      fillOverlay();
    },
  }, label)));

api.on("scene", (scene) => {
  const game = api.game();
  const curtain = panels.curtain(scene);
  $("curtain").hidden = !curtain;
  $("curtain").replaceChildren(...(curtain ? [curtain] : []));
  if (curtain) open = null;
  map.show(game);
  if (game) {
    if (open?.tile && open.tile.z !== game.player.z) show(null);
    $("deck").textContent = game.deck_name;
    $("clock").textContent = game.time;
    $("meters").replaceChildren(...panels.meters(game.meters));
    $("last").replaceChildren(...panels.log(game.log.slice(-2)));
  }
  fill();
  fillOverlay();
});

// The direction pad, row by row. The middle waits.
const PAD = [
  ["↖", "north_west"], ["↑", "north"], ["↗", "north_east"],
  ["←", "west"], ["·", null], ["→", "east"],
  ["↙", "south_west"], ["↓", "south"], ["↘", "south_east"],
];
const HOLD = 260; // milliseconds between steps while a direction is held

/** Steps on press, and keeps stepping while it's held down. */
function padButton([sign, way]) {
  const button = el("button", { type: "button", "aria-label": way?.replace("_", " ") ?? "wait" }, sign);
  let again = null;
  const step = () => (way ? api.move(way) : api.commands(["wait"]));
  const stop = () => clearInterval(again);
  button.addEventListener("pointerdown", (e) => {
    e.preventDefault();
    if (open) show(null);
    step();
    stop();
    // Waiting isn't repeated: time is dangerous to spend by accident.
    if (way) again = setInterval(step, HOLD);
  });
  for (const end of ["pointerup", "pointercancel", "pointerleave"]) button.addEventListener(end, stop);
  document.addEventListener("visibilitychange", stop);
  // For keyboards and screen readers, which click without pressing.
  button.addEventListener("click", (e) => e.detail === 0 && step());
  return button;
}

$("pad").append(...PAD.map(padButton));
$("last").onclick = () => show({ page: "log" });
$("close").onclick = () => show(null);
for (const button of document.querySelectorAll("[data-tab]")) {
  const { tab } = button.dataset;
  const opens = GROUPS[tab] ? { panel: GROUPS[tab][0][1] } : { page: tab };
  button.onclick = () => show(button.classList.contains("on") && open ? null : opens);
}
matchMedia(SIDEWAYS).addEventListener("change", fill);
api.refresh();
