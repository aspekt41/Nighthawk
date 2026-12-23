// Turns parts of the scene into HTML. Both pages use these and put them
// where they like.

import * as api from "./api.js";
import { pictureOf } from "./map.js";

/** Makes an element: el("p", { class: "dim" }, "text", child, …). */
export function el(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(props)) {
    if (name === "onclick") node.onclick = value;
    else if (value === true) node.setAttribute(name, "");
    else if (value !== false && value != null) node.setAttribute(name, value);
  }
  // `append` adds strings as plain text, never as HTML.
  node.append(...children.flat(Infinity).filter((c) => c != null && c !== false));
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
    // A long label, like "Air, venting to space", has a row to itself.
    el("div", { class: `reading${bad ? " bad" : ""}${label.length > 12 ? " long" : ""}` }, el("span", {}, label), el("b", {}, value))))];
}

/**
 * Does what a choice says: sends its commands, or hands the panel it opens
 * to `go`. `revision` is that of the answer the choice came in.
 */
export async function choose(offer, { revision, go, before, after } = {}) {
  if (offer.does.opens) return go?.(offer.does.opens);
  before?.();
  await api.commands(offer.does.commands, revision);
  after?.();
}

/** A button for something you could do; greyed, with why, if you can't. */
export function choice(offer, { key, small, ...how } = {}) {
  const facts = [offer.uses && `uses ${offer.uses}`, offer.takes && `takes ${offer.takes}`, offer.note];
  // The scene now, not when it's clicked: that's the one it was made from.
  const revision = how.revision ?? api.scene?.revision;
  const props = {
    class: small ? "small" : "choice", type: "button", disabled: !!offer.blocked,
    onclick: () => choose(offer, { ...how, revision }),
    title: small ? [offer.takes && `Takes ${offer.takes}`, offer.blocked].filter(Boolean).join(". ") : null,
    "data-key": how.name && `${how.name}/${offer.label}`,
  };
  if (small) return el("button", props, offer.label);
  return el("button", props,
    el("span", { class: "label" }, key && el("kbd", {}, key), offer.label),
    el("small", {}, facts.filter(Boolean).join(" · ")),
    offer.blocked && el("small", { class: "why" }, offer.blocked));
}

/** What can be done, with what can't be after it. */
export const byPossible = (choices) => [...choices].sort((a, b) => !!a.blocked - !!b.blocked);

/** A tile, closely: name, material, readings, description, choices. */
export function look(tile, { keys = false, ...how } = {}) {
  const where = tile.way === "nearby" ? "" : tile.way === "here" ? "where you stand" : tile.way;
  const sub = [tile.material, where, !tile.visible && tile.about && "as you remember it"];
  return [
    el("h2", {}, tile.name),
    el("p", { class: "dim" }, sub.filter(Boolean).join(" · ")),
    readings(tile.readings),
    tile.about && el("p", { class: "about" }, tile.about),
    byPossible(tile.choices).map((c, i) =>
      choice(c, { ...how, revision: tile.revision, key: keys && !c.blocked && i < 9 ? `${i + 1}` : null })),
    tile.made_of.length > 0 && el("details", {}, el("summary", {}, `${tile.material} Material Properties`), readings(tile.made_of)),
  ].flat().filter(Boolean);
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

// --- Panels: your pockets, crafting, building and so on ---

/** The entries opened out, kept as a panel is drawn again after each turn. */
const opened = new Set();

/** A panel's name, whatever it was asked for with: "inventory", "around". */
export const nameOf = (show) => (show && typeof show === "object" ? Object.keys(show)[0] : show);

/**
 * A panel from the server, whichever it is. `go` shows another one;
 * `settle` says which to show once a choice here has been done. With
 * `keys`, a question's answers are numbered.
 */
export function panel(shown, { go, settle, keys = false }) {
  const how = { revision: shown.revision, go, before: () => settle(shown.then) };
  const answers = keys ? numbered(shown) : [];
  return [
    el("h2", {}, shown.title),
    shown.note && el("p", { class: "dim" }, shown.note),
    ...shown.sections.map((s) => section(s, how, answers)),
  ].filter(Boolean);
}

/** The answers the number keys pick: those of a question, in order. */
export function numbered(shown) {
  const question = shown.sections.every((s) => !s.heading || s.entries.every((e) => e.at));
  const all = shown.sections.flatMap((s) => [...s.choices, ...s.entries.flatMap((e) => e.choices)]);
  return question ? all.filter((c) => !c.blocked).slice(0, 9) : [];
}

function section(part, how, answers) {
  const name = part.heading;
  const button = (c) => choice(c, { ...how, name, small: !!name, key: keyOf(c, answers) });
  return el("section", { class: "part" },
    name && el("h3", {}, el("span", {}, name), part.note && el("small", { class: "dim" }, part.note),
      el("span", { class: "acts" }, part.choices.map(button))),
    !name && part.choices.map(button),
    part.facts.map((fact) => el("p", {}, fact)),
    part.entries.map((e) => entry(e, `${name}/${e.name}`, how, answers)),
    !part.entries.length && part.empty && !part.facts.length && el("p", { class: "dim" }, part.empty));
}

function keyOf(offer, answers) {
  const at = answers.indexOf(offer);
  return at < 0 ? null : `${at + 1}`;
}

/**
 * One thing in a list. With one or two things to do, they're beside its
 * name; with more, they're inside, with everything there is to know.
 */
function entry(it, name, how, answers) {
  if (it.at) return it.choices.map((c) => choice(c, { ...how, name, key: keyOf(c, answers) }));
  const beside = it.choices.length < 3;
  const why = it.blocked ?? (beside && it.choices.every((c) => c.blocked) ? it.choices[0]?.blocked : null);
  const more = el("details", { open: opened.has(name) },
    el("summary", { "data-key": name },
      picture(it.thing),
      el("span", { class: "what" }, el("b", {}, it.name),
        it.note && el("small", {}, it.note),
        why && el("small", { class: "why" }, why))),
    el("div", { class: "more" },
      !beside && el("div", { class: "acts" }, it.choices.map((c) => choice(c, { ...how, name }))),
      beside && it.choices.map((c) => c.takes && el("p", { class: "dim" }, `${c.label}: takes ${c.takes}.`)),
      it.facts.map((fact) => el("p", {}, fact)),
      it.about && el("p", { class: "about" }, it.about)));
  more.addEventListener("toggle", () => (more.open ? opened.add(name) : opened.delete(name)));
  // Opening one near the bottom brings what's in it into sight.
  more.firstChild.addEventListener("click", () => setTimeout(() => more.scrollIntoView({ block: "nearest" })));
  const acts = beside && el("span", { class: "acts" }, it.choices.map((c) => choice(c, { ...how, name, small: true })));
  return el("div", { class: why ? "entry off" : "entry" }, more, acts);
}

function picture(thing) {
  const source = thing && pictureOf(thing);
  return el("span", { class: "picture" }, source && el("img", { src: source, alt: "" }));
}

/** What the keyboard can go through in `box`, in order. */
export const focusable = (box) => [...box.querySelectorAll("button:not(:disabled), summary")];

/**
 * Puts `parts` in `box`, keeping your place: how far you'd scrolled, and
 * the button that had the keyboard's attention (or if it's gone, like
 * "Take" for what you've just taken, whatever is there now).
 */
export function replace(box, parts) {
  const { scrollTop } = box;
  const was = focusable(box).indexOf(document.activeElement);
  const key = document.activeElement?.dataset.key;
  box.replaceChildren(...parts);
  box.scrollTop = scrollTop;
  if (was < 0) return;
  const now = focusable(box);
  (now.find((b) => key && b.dataset.key === key) ?? now[Math.min(was, now.length - 1)])?.focus();
}

/** The tiles a question is about, for the map to mark, with their choices. */
export function marks(shown) {
  const entries = shown?.sections.flatMap((s) => s.entries).filter((e) => e.at && !e.blocked) ?? [];
  return entries.map((e) => ({ at: e.at, offer: e.choices[0], revision: shown.revision }));
}

/** What an overlay's colours mean. */
export function legend(shading) {
  return shading.map(({ colour, text }) =>
    el("span", { class: "swatch" }, el("i", { style: `background:${colour}` }), text));
}

/** A help panel: rows of a key (or gesture) and what it does. */
export function help(parts) {
  return parts.map(([heading, rows]) => el("section", { class: "part" }, el("h3", {}, heading),
    el("dl", {}, rows.map(([key, what]) => [el("dt", {}, el("kbd", {}, key)), el("dd", {}, what)]))));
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

/**
 * Shows trouble reaching the server, and "time passes" for slow requests.
 * Returns a way to say something else for a few seconds.
 */
export function watchServer(notice) {
  let slow = null;
  let trouble = null;
  const show = (text) => {
    notice.textContent = text ?? "";
    notice.hidden = !text;
  };
  let fading = null;
  const say = (text) => {
    clearTimeout(fading);
    show(text);
    fading = setTimeout(() => show(trouble), 4000);
  };
  api.on("trouble", (text) => show((trouble = text)));
  api.on("busy", (busy) => {
    clearTimeout(slow);
    if (busy) slow = setTimeout(() => show("Time passes…"), 400);
    else show(trouble);
  });
  return say;
}
