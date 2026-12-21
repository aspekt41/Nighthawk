// The phone page: the map, a direction pad, and one panel at a time in a
// sheet that slides up.

import * as api from "./api.js";
import { MapView } from "./map.js";
import * as panels from "./panels.js";

const $ = (id) => document.getElementById(id);
const { el } = panels;

/** Held sideways, the sheet is beside the map instead of over its bottom. */
const SIDEWAYS = "(orientation: landscape)";

/** What the sheet shows: a tab's name, a tile ({ x, y, z }), or null. */
let open = null;

const map = new MapView($("map"), await api.art(), { pick: (tile) => show(tile) });

function show(what) {
  open = what;
  map.picked = what && typeof what === "object" ? what : null;
  map.draw();
  return fill();
}

const TABS = {
  reach: (game) => [el("h2", {}, "Within reach"), ...panels.reach(game.reach, { pick: show })],
  status: (game) => [el("h2", {}, "Status"), ...panels.meters(game.meters), ...panels.readings(game.readings)],
  log: (game) => [el("h2", {}, "Messages"), ...panels.log(game.log).reverse()],
  menu: (game) => [
    el("h2", {}, "Menu"),
    ...game.choices.map((c) => panels.choice(c, { after: () => show(null) })),
    el("button", { class: "choice", type: "button", onclick: () => api.request("leave") },
      el("span", { class: "label" }, "Save and go to the menu")),
    el("a", { class: "choice", href: "/desktop" }, el("span", { class: "label" }, "Switch to the desktop view")),
  ],
};

/** Fills the sheet with what's open, or puts it away. */
async function fill() {
  const game = api.game();
  const wanted = open;
  for (const tab of document.querySelectorAll("[data-tab]")) {
    tab.classList.toggle("on", tab.dataset.tab === wanted);
  }
  let parts = [];
  if (game && typeof wanted === "string") parts = TABS[wanted](game);
  if (game && wanted && typeof wanted === "object") {
    const look = await api.look(wanted);
    if (!look || open !== wanted) return;
    parts = panels.look(look);
  }
  $("sheet").hidden = !parts.length;
  $("pad").hidden = !!parts.length;
  $("body").replaceChildren(...parts);
  // While a sheet is up, you and the tile it's about stay in the gap.
  const top = parts.length ? $("last").offsetTop + $("last").offsetHeight : 0;
  const { offsetWidth, offsetHeight } = $("sheet");
  if (matchMedia(SIDEWAYS).matches) map.cover(top, offsetWidth, 0);
  else map.cover(top, 0, offsetHeight);
}

api.on("scene", (scene) => {
  const game = api.game();
  const curtain = panels.curtain(scene);
  $("curtain").hidden = !curtain;
  $("curtain").replaceChildren(...(curtain ? [curtain] : []));
  if (curtain) open = null;
  map.show(game);
  if (game) {
    if (open?.z !== undefined && open.z !== game.player.z) show(null);
    $("deck").textContent = game.deck_name;
    $("clock").textContent = game.time;
    $("meters").replaceChildren(...panels.meters(game.meters));
    $("last").replaceChildren(...panels.log(game.log.slice(-2)));
  }
  fill();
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
  const step = () => (way ? api.move(way) : api.command("wait"));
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
$("last").onclick = () => show("log");
$("close").onclick = () => show(null);
for (const tab of document.querySelectorAll("[data-tab]")) {
  tab.onclick = () => show(open === tab.dataset.tab ? null : tab.dataset.tab);
}
matchMedia(SIDEWAYS).addEventListener("change", fill);
panels.watchServer($("notice"));
api.refresh();
