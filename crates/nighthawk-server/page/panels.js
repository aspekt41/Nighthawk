// Turns parts of the scene into HTML. Both pages use these and put them
// where they like.

import * as api from "./api.js";

/** Makes an element: el("p", { class: "dim" }, "text", child, …). */
export function el(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(props)) {
    if (name === "onclick") node.onclick = value;
    else if (value === true) node.setAttribute(name, "");
    else if (value !== false && value != null) node.setAttribute(name, value);
  }
  // `append` adds strings as plain text, never as HTML.
  node.append(...children.flat().filter((c) => c != null && c !== false));
  return node;
}

export function meters(list) {
  return list.map(({ id, label, percent, text }) =>
    el("div", { class: `meter ${percent < 25 ? "low" : percent < 75 ? "fair" : "good"}`, id: `meter-${id}` },
      el("span", { class: "name" }, label),
      el("span", { class: "bar" }, el("i", { style: `width:${percent}%` })),
      el("span", { class: "value" }, text ?? `${percent}%`)));
}

export function readings(list) {
  return [el("div", { class: "readings" }, list.map(({ label, value, bad }) =>
    el("div", { class: bad ? "reading bad" : "reading" }, el("span", {}, label), el("b", {}, value))))];
}

/** A button for something you could do; greyed, with why, if you can't. */
export function choice(offer, { key, after } = {}) {
  const facts = [offer.uses && `uses ${offer.uses}`, offer.takes && `takes ${offer.takes}`, offer.note];
  const act = async () => {
    await api.command(offer.command);
    after?.();
  };
  return el("button", { class: "choice", type: "button", disabled: !!offer.blocked, onclick: act },
    el("span", { class: "label" }, key && el("kbd", {}, key), offer.label),
    el("small", {}, facts.filter(Boolean).join(" · ")),
    offer.blocked && el("small", { class: "why" }, offer.blocked));
}

/** What can be done, with what can't be after it. */
export const byPossible = (choices) => [...choices].sort((a, b) => !!a.blocked - !!b.blocked);

/** A tile, closely: name, material, readings, description, choices. */
export function look(tile, { keys = false, after } = {}) {
  const where = tile.way === "nearby" ? "" : tile.way === "here" ? "where you stand" : tile.way;
  const sub = [tile.material, where, !tile.visible && tile.about && "as you remember it"];
  return [
    el("h2", {}, tile.name),
    el("p", { class: "dim" }, sub.filter(Boolean).join(" · ")),
    readings(tile.readings),
    tile.about && el("p", { class: "about" }, tile.about),
    byPossible(tile.choices).map((c, i) =>
      choice(c, { after, key: keys && !c.blocked && i < 9 ? `${i + 1}` : null })),
  ].flat();
}

/** Everything within reach with something to do. */
export function reach(tiles, options = {}) {
  const can = tiles.filter((t) => t.choices.some((c) => !c.blocked));
  const not = tiles.filter((t) => !can.includes(t));
  return [
    !can.length && el("p", { class: "dim" }, "Nothing you can do to anything beside you right now."),
    ...can.map((t) => near(t, options)),
    not.length && el("details", {},
      el("summary", {}, `${not.length} more you can't do yet`),
      not.map((t) => near(t, options))),
  ].filter(Boolean);
}

/** One tile within reach, with what can be done to it, or why nothing can. */
function near(tile, { pick, after }) {
  return el("section", { class: "near" },
    el("h3", {},
      el("button", { type: "button", class: "link", onclick: () => pick?.(tile.at) }, tile.name),
      el("small", { class: "dim" }, tile.way)),
    tile.choices.filter((c) => !c.blocked).map((c) => choice(c, { after })),
    tile.choices.every((c) => c.blocked) &&
      el("p", { class: "dim" }, `${tile.choices[0].label}: ${tile.choices[0].blocked}`));
}

export function log(lines) {
  return lines.map((line) => el("p", {}, line));
}

/**
 * The box over everything for the title menu or a blackout, or null while
 * playing.
 */
export function curtain(scene) {
  if (scene.screen.is === "title") return title(scene.screen);
  const out = scene.screen.blackout;
  return out && el("div", { class: "box" },
    el("h1", {}, "You blacked out"),
    el("p", {}, out.why),
    out.wake ? choice(out.wake) : el("p", { class: "dim" }, "Nothing is left that could pull you back."),
    menuButton("Save and go to the menu", "leave"));
}

function menuButton(label, act) {
  return el("button", { class: "choice", type: "button", onclick: () => api.request(act) },
    el("span", { class: "label" }, label));
}

function title({ can_continue, message }) {
  const start = () => {
    const sure = !can_continue || confirm("Start again? The new game replaces your saved one.");
    if (sure) api.request({ new_game: { replace: can_continue } });
  };
  return el("div", { class: "box" },
    el("h1", { class: "logo" }, "Nighthawk"),
    el("p", { class: "dim" }, "Reclaim a dead starship, one sealed room at a time."),
    message && el("p", { class: "why" }, message),
    can_continue && menuButton("Continue", "continue"),
    el("button", { class: "choice", type: "button", onclick: start }, el("span", { class: "label" }, "New game")));
}

/** Shows trouble reaching the server, and "time passes" for slow requests. */
export function watchServer(notice) {
  let slow = null;
  let trouble = null;
  const show = (text) => {
    notice.textContent = text ?? "";
    notice.hidden = !text;
  };
  api.on("trouble", (text) => show((trouble = text)));
  api.on("busy", (busy) => {
    clearTimeout(slow);
    if (busy) slow = setTimeout(() => show("Time passes…"), 400);
    else show(trouble);
  });
}
