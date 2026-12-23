// Talks to the server. Both pages use it.
//
// The server decides everything. A page shows the latest scene and sends
// back commands the scene offered, so no rules live in the browser.

/** The latest scene, or null before the first one arrives. */
export let scene = null;

/** Whether a request is on its way. New ones wait for the player to ask again. */
export let busy = false;

const listeners = { scene: [], busy: [], trouble: [] };

/** Calls `fn` for each new "scene", "busy" (true or false) or "trouble" (text or null). */
export function on(what, fn) {
  listeners[what].push(fn);
}

function tell(what, value) {
  for (const fn of listeners[what]) fn(value);
}

/** The game being played, or null on the title menu. */
export function game() {
  return scene?.screen.is === "playing" ? scene.screen : null;
}

async function ask(path, options) {
  const answer = await fetch(path, options);
  if (!answer.ok) throw new Error(`${path}: ${answer.status}`);
  return answer.json();
}

/** Runs one request at a time, and says so if the server can't be reached. */
async function exchange(path, options) {
  if (busy) return;
  busy = true;
  tell("busy", true);
  try {
    scene = await ask(path, options);
    tell("trouble", scene.stale ? "Things had changed, so nothing was done." : null);
    tell("scene", scene);
  } catch {
    // The request may or may not have been carried out, so it's never
    // sent again by itself: the next scene shows what really happened.
    tell("trouble", "Can't reach the game. Is it still running?");
  } finally {
    busy = false;
    tell("busy", false);
  }
}

/** Fetches how things stand now. */
export function refresh() {
  return exchange("/api/scene");
}

const json = (body) => ({
  method: "POST",
  headers: { "Content-Type": "application/json" },
  body: JSON.stringify(body),
});

/**
 * Asks for something: commands, a new game, and so on. `revision` is that
 * of the answer it was chosen from, so the server can refuse a choice
 * made from something out of date.
 */
export function request(act, revision = scene?.revision) {
  if (!scene) return refresh();
  return exchange("/api/request", json({ revision, act }));
}

export const commands = (commands, revision) => request({ commands }, revision);

/** Steps one tile: "north", "south_east" and so on. */
export const move = (way) => commands([{ move: way }]);

/** A panel, by the name (or question) a choice opens; null if it can't be had. */
export const panel = (show) => ask("/api/panel", json(show)).catch(() => null);

/** The deck's "air", "heat" or "power", tile by tile; null if it can't be had. */
export const overlay = (of) => ask(`/api/overlay/${of}`).catch(() => null);

let looking = null;

/** A closer look at a tile, or null if a newer look replaced this one. */
export async function look({ x, y, z }) {
  looking?.abort();
  const mine = (looking = new AbortController());
  try {
    return await ask(`/api/look?x=${x}&y=${y}&z=${z}`, { signal: mine.signal });
  } catch {
    return null;
  }
}

/** The tile set and pictures. */
export const art = () => ask("/art.json");

// Coming back to the page: another device may have played on meanwhile.
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) refresh();
});
window.addEventListener("focus", () => refresh());
