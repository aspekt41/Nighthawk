// The desktop page: the map, what's around you and one open panel, all at
// once, with mouse and keyboard.

import * as api from "./api.js";
import { LEGENDS, MapView, sameTile } from "./map.js";
import * as panels from "./panels.js";

const $ = (id) => document.getElementById(id);
const { el } = panels;

const map = new MapView($("map"), await api.art(), {
  point: () => showLook(),
  pick: (tile) => pick(tile),
});
const notice = panels.watchServer($("notice"));

// --- The tile being looked at ---

/** The choices the number keys do: an open question's, or else the tile's. */
let tileChoices = [];
/** Whether the keyboard is moving the picked tile instead of you. */
let cursor = false;

function pick(tile) {
  const marked = answers().find((mark) => sameTile(mark.at, tile));
  if (marked) return answer(marked);
  cursor = false;
  map.picked = sameTile(tile, map.picked) ? null : tile;
  map.draw();
  showLook();
}

/** Shows the picked tile, or else whatever the mouse is over. */
async function showLook() {
  const tile = map.picked ?? map.pointed;
  if (!api.game() || !tile) {
    tileChoices = [];
    $("look").replaceChildren(el("p", { class: "dim" }, "Point at a tile to see what it is. Click to keep it here."));
    return;
  }
  const look = await api.look(tile);
  if (!look || !sameTile(look.at, map.picked ?? map.pointed)) return;
  tileChoices = panels.byPossible(look.choices).filter((c) => !c.blocked).map((offer) => ({ offer, revision: look.revision }));
  panels.replace($("look"), panels.look(look, { keys: !panelChoices.length }));
}

// --- The open panel ---

/** The panel asked for (a name, or what a choice opened), or null. */
let open = null;
/** The panel as the server last gave it. */
let shown = null;
let panelChoices = [];

function go(show) {
  open = show;
  closing = [];
  return fillPanel();
}

/** Says which panel to show from now on: the next scene draws it. */
const settle = (show) => (open = show);

/** Opens a panel from its button or key, or closes it if it's open. */
async function toggle(show, byKey) {
  const isOpen = panels.nameOf(shown?.then ?? open) === panels.nameOf(show);
  await go(isOpen ? null : show);
  // Opened with a key, the arrows go through it until it's closed.
  if (byKey && open) panels.focusable($("panel"))[0]?.focus();
}

async function fillPanel() {
  const wanted = open;
  const isHelp = wanted === "help";
  const next = wanted && !isHelp && api.game() ? await api.panel(wanted) : null;
  if (wanted !== open || (wanted && !isHelp && !next)) return;
  shown = next;
  panelChoices = next ? panels.numbered(next).map((offer) => ({ offer, revision: next.revision })) : [];
  $("drawer").hidden = !wanted;
  panels.replace($("panel"), isHelp ? help() : next ? panels.panel(next, { go, settle, keys: true }) : []);
  map.cover(0, wanted ? $("drawer").offsetWidth : 0, 0);
  mark();
  for (const button of document.querySelectorAll("[data-panel]")) {
    button.classList.toggle("on", button.dataset.panel === panels.nameOf(next?.then ?? wanted));
  }
}

// --- Questions the map answers: which way to build, which door to close ---

let closing = [];
const answers = () => [...closing, ...panels.marks(shown)];

function mark() {
  map.marked = answers().map((mark) => mark.at);
  map.draw();
}

function answer({ offer, revision }) {
  if (shown) settle(shown.then);
  closing = [];
  return panels.choose(offer, { revision, go });
}

/** Shuts the door beside you, or asks which of several. */
function closeDoor() {
  const { revision } = api.scene;
  const doors = api.game().reach.flatMap(({ at, choices }) =>
    choices.filter((c) => c.action === "close" && !c.blocked).map((offer) => ({ at, offer, revision })));
  if (doors.length === 1) return answer(doors[0]);
  closing = doors;
  mark();
  notice(doors.length ? "Which one? Press its direction, or click it." : "There's nothing to close beside you.");
}

// --- Overlays ---

let overlay = null;

async function toggleOverlay(of) {
  overlay = overlay === of ? null : of;
  await fillOverlay();
}

async function fillOverlay() {
  const wanted = overlay;
  const shading = wanted && api.game() ? await api.overlay(wanted) : null;
  if (wanted !== overlay) return;
  map.shading = shading;
  map.draw();
  $("legend").hidden = !shading;
  $("legend").replaceChildren(...(shading ? panels.legend(LEGENDS[wanted]) : []));
  for (const button of document.querySelectorAll("[data-overlay]")) {
    button.classList.toggle("on", button.dataset.overlay === wanted);
  }
}

// --- Buttons, and the keys for them ---

const AROUND = { around: { into: null } };
const PANELS = [
  ["i", "Inventory", "inventory"], ["/", "Move things", AROUND], ["W", "Wear", "wear"],
  ["C", "Craft", "crafting"], ["B", "Build", "building"], ["@", "You", "you"],
  ["I", "Ingredients", "ingredients"], ["?", "Help", "help"],
];
const OVERLAYS = [["a", "Air", "air"], ["t", "Heat", "heat"], ["P", "Power", "power"]];

const tool = (key, label, props) => el("button", { type: "button", ...props }, el("kbd", {}, key), label);
$("tools").append(
  ...PANELS.map(([key, label, show]) => tool(key, label, {
    "data-panel": panels.nameOf(show), onclick: () => toggle(show) })),
  el("span", { class: "grow" }),
  el("span", { class: "dim" }, "Show"),
  ...OVERLAYS.map(([key, label, of]) => tool(key, label, { "data-overlay": of, onclick: () => toggleOverlay(of) })));

const help = () => [
  el("h2", {}, "Help"),
  el("p", { class: "dim" }, `Seed ${api.game().seed}. The game saves itself every few seconds.`),
  ...panels.help([
    ["Moving", [
      ["arrows", "walk; also the numpad, or h j k l and y u b n"], [".", "wait"], ["< >", "climb down or up a ladder"],
      ["Z", "sleep until rested (faster beside a bunk)"]]],
    ["Doing things", [
      ["click", "a tile: see what it is and what you can do to it"], ["e", "the same with the keyboard: move the frame"],
      ["1–9", "do the numbered thing"], ["Enter", "do the first thing you can"], ["c", "close a door beside you"],
      ["Esc", "back, or close"]]],
    ["Panels", PANELS.map(([key, label]) => [key, label])],
    ["Overlays on the map", OVERLAYS.map(([key, label]) => [key, label])],
    ["In a panel opened with its key", [["↑ ↓", "go through it"], ["Enter", "open or do"]]],
    ["The map", [["wheel", "zoom"], ["drag", "slide it"], ["yellow dot", "something you can do beside you"]]],
    ["Elsewhere", [["q", "save and go to the menu"]]],
  ]),
];

// --- Drawing each new scene ---

api.on("scene", (scene) => {
  const game = api.game();
  const curtain = panels.curtain(scene);
  $("curtain").hidden = !curtain;
  $("curtain").replaceChildren(...(curtain ? [curtain] : []));
  $("leave").hidden = $("tools").hidden = !game;
  if (curtain) open = null;
  closing = [];
  map.show(game);
  fillPanel();
  fillOverlay();
  if (!game) return;
  if (map.picked && map.picked.z !== game.player.z) map.picked = null;
  $("deck").textContent = game.deck_name;
  const { x, y, z } = game.player;
  $("clock").textContent = `Deck ${z + 1} of ${game.decks}, at ${x}, ${y} · ${game.date} ${game.time}`;
  $("status").replaceChildren(
    ...panels.meters(game.meters),
    ...panels.readings(game.readings),
    el("div", { class: "row" }, game.choices.map((c) => panels.choice(c))));
  $("reach").replaceChildren(el("h2", {}, "Within reach"), ...panels.reach(game.reach, { pick }));
  $("log").replaceChildren(...panels.log(game.log));
  $("log").scrollTop = $("log").scrollHeight;
  showLook();
});

$("leave").onclick = () => api.request("leave");
$("close").onclick = () => go(null);

// --- The keyboard ---

const WAYS = {
  ArrowUp: "north", ArrowDown: "south", ArrowLeft: "west", ArrowRight: "east",
  k: "north", j: "south", h: "west", l: "east", y: "north_west", u: "north_east", b: "south_west", n: "south_east",
  Numpad8: "north", Numpad2: "south", Numpad4: "west", Numpad6: "east",
  Numpad7: "north_west", Numpad9: "north_east", Numpad1: "south_west", Numpad3: "south_east",
};

/** The tile next to `from`, `way` of it. */
function beside({ x, y, z }, way) {
  const dy = way.startsWith("north") ? -1 : way.startsWith("south") ? 1 : 0;
  const dx = way.endsWith("west") ? -1 : way.endsWith("east") ? 1 : 0;
  return { x: x + dx, y: y + dy, z };
}

/** A direction: an answer if there's a question, the frame's, or a step. */
function goWay(way) {
  if (answers().length) {
    const to = beside(api.game().player, way);
    const marked = answers().find((mark) => sameTile(mark.at, to));
    return marked ? answer(marked) : notice("It can't be that way.");
  }
  if (!cursor) return api.move(way);
  map.picked = beside(map.picked, way);
  map.draw();
  return showLook();
}

/** Puts the frame on your tile, for the keyboard to move, or away. */
function frame() {
  if (cursor) return pick(map.picked);
  map.picked = { ...api.game().player };
  cursor = true;
  map.draw();
  return showLook();
}

/** Sleeps, or says why sleep won't come. */
function sleep() {
  const offer = api.game().choices.find((c) => c.does.commands?.[0] === "sleep");
  if (offer) return offer.blocked ? notice(offer.blocked) : panels.choose(offer);
}

function escape() {
  if (closing.length) {
    closing = [];
    notice(null);
    return mark();
  }
  if (cursor || map.picked) return pick(map.picked);
  if (!open) return;
  document.activeElement?.blur();
  // From a question, back to the panel that asked it.
  const asked = shown && panels.nameOf(shown.then) !== panels.nameOf(open);
  return go(asked ? shown.then : null);
}

/** Moves the keyboard's attention through the open panel. */
function through(step) {
  const all = panels.focusable($("panel"));
  const at = all.indexOf(document.activeElement);
  all[Math.max(0, Math.min(all.length - 1, at + step))]?.focus();
}

const KEYS = {
  Escape: escape, e: frame, V: frame, c: closeDoor, Z: sleep,
  ".": () => api.commands(["wait"]),
  ">": () => api.commands([{ climb: "up" }]),
  "<": () => api.commands([{ climb: "down" }]),
  q: () => api.request("leave"),
};
for (const [key, , show] of PANELS) KEYS[key] = () => toggle(show, true);
for (const [key, , of] of OVERLAYS) KEYS[key] = () => toggleOverlay(of);

/** What a key does now, or undefined. */
function keyAction(e) {
  const numpad = e.code.startsWith("Numpad");
  const inPanel = $("panel").contains(document.activeElement);
  if (inPanel && !answers().length && (e.key === "ArrowUp" || e.key === "ArrowDown") && !numpad) {
    return () => through(e.key === "ArrowUp" ? -1 : 1);
  }
  const way = numpad ? WAYS[e.code] : WAYS[e.key];
  if (way) return () => goWay(way);
  if (e.code === "Numpad5") return KEYS["."];
  const numbered = panelChoices.length ? panelChoices : tileChoices;
  if (e.key === "Enter" && cursor && numbered[0]) return () => answer(numbered[0]);
  const chosen = !numpad && numbered[Number(e.key) - 1];
  return chosen ? () => answer(chosen) : KEYS[e.key];
}

window.addEventListener("keydown", (e) => {
  if (!api.game() || api.game().blackout || e.ctrlKey || e.metaKey || e.altKey) return;
  const action = keyAction(e);
  if (!action) return;
  e.preventDefault();
  action();
});

showLook();
api.refresh();
