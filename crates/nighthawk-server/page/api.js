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
    tell("trouble", null);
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

/** Asks for something: a command, a new game, and so on. */
export function request(act) {
  if (!scene) return refresh();
  return exchange("/api/request", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ revision: scene.revision, act }),
  });
}

export const command = (command) => request({ command });

/** Steps one tile: "north", "south_east" and so on. */
export const move = (way) => command({ move: way });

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
