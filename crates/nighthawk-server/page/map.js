// Draws the deck on a canvas, and turns clicks, taps, drags and pinches
// into tiles. Both pages use it.

const PLAIN = "#9aa7b4";
const SMALLEST = 14;
const BIGGEST = 72;

let tileSet = null; // /art.json, once a map has it
const PLURAL = { structure: "structures", furniture: "furniture", item: "items", cable: "cables" };

/** The address of a picture in one colour. */
function pictureUrl(name, colour) {
  return "data:image/svg+xml," + encodeURIComponent(tileSet.pictures[name].replaceAll("currentColor", colour));
}

/** The address of a picture of something in a panel, or null. */
export function pictureOf({ kind, id, material }) {
  const entry = tileSet?.tiles[PLURAL[kind]]?.[id];
  return entry ? pictureUrl(entry.art, entry.colour ?? tileSet.tiles.materials[material] ?? PLAIN) : null;
}

// --- Overlays: what colour each measurement is ---

/** Coldest first: the first band that's warm enough at the top end wins. */
const HEAT = [
  { below: -15, colour: "#3b5bdb", text: "under −15 °C" },
  { below: 0, colour: "#4dabf7", text: "under 0" },
  { below: 10, colour: "#99e9f2", text: "under 10" },
  { below: 30, colour: "#69db7c", text: "10 to 30" },
  { below: Infinity, colour: "#ff922b", text: "hot" },
];
const NOTHING = { colour: "#495057", text: "vacuum" };
const VENTING = { colour: "#ff5d5d", text: "venting to space" };
const AIR = [
  { below: 5, ...NOTHING },
  { below: 40, colour: "#9c36b5", text: "far too thin" },
  { below: 85, colour: "#748ffc", text: "thin" },
  { below: Infinity, colour: "#63e6be", text: "good" },
];
const WIRES = {
  live: { colour: "#51cf66", text: "live" },
  on_batteries: { colour: "#ffd43b", text: "on batteries" },
  dead: { colour: "#748ffc", text: "no power", dash: [0.2, 0.12] },
  broken: { colour: "#ff6b6b", text: "conducts nothing", dash: [0.06, 0.12] },
};
const UNPOWERED = { colour: "#f783ac", text: "machine without power" };

/** What each overlay's colours mean, for a legend. */
export const LEGENDS = {
  air: [...AIR, VENTING],
  heat: [NOTHING, ...HEAT],
  power: [...Object.values(WIRES), UNPOWERED],
};

export class MapView {
  /**
   * `art` is /art.json; `on.point(tile)` is called as the mouse moves
   * (null when it leaves) and `on.pick(tile)` for a click or tap.
   */
  constructor(canvas, art, on) {
    this.canvas = canvas;
    this.pen = canvas.getContext("2d");
    this.art = tileSet = art;
    this.on = on;
    this.images = new Map();
    this.size = 34; // CSS pixels per tile
    this.pan = { x: 0, y: 0 };
    this.covered = { top: 0, right: 0, bottom: 0 }; // CSS pixels hidden by something
    this.game = null;
    this.picked = null;
    this.pointed = null;
    this.marked = []; // tiles that answer a question, like where to build
    this.shading = null; // an overlay from the server
    this.fingers = new Map();
    new ResizeObserver(() => this.fit()).observe(canvas);
    this.listen();
    this.fit();
  }

  /** Shows a new state of the game, centred on you if you moved. */
  show(game) {
    const before = this.game?.player;
    this.game = game;
    if (before && game && !sameTile(before, game.player)) this.pan = { x: 0, y: 0 };
    this.draw();
  }

  zoom(by) {
    this.size = Math.min(BIGGEST, Math.max(SMALLEST, this.size * by));
    this.draw();
  }

  recentre() {
    this.pan = { x: 0, y: 0 };
    this.draw();
  }

  /** Says how much of the map is hidden, to centre in the rest. */
  cover(top, right, bottom) {
    this.covered = { top, right, bottom };
    this.draw();
  }

  fit() {
    const sharp = window.devicePixelRatio || 1;
    this.canvas.width = Math.round(this.canvas.clientWidth * sharp);
    this.canvas.height = Math.round(this.canvas.clientHeight * sharp);
    this.sharp = sharp;
    this.draw();
  }

  /** Where tile (0, 0)'s corner is, in CSS pixels. */
  origin() {
    const { x, y } = this.game.player;
    const { top, right, bottom } = this.covered;
    return {
      x: Math.round((this.canvas.clientWidth - right) / 2 - (x + 0.5) * this.size + this.pan.x),
      y: Math.round((this.canvas.clientHeight + top - bottom) / 2 - (y + 0.5) * this.size + this.pan.y),
    };
  }

  tileAt(event) {
    if (!this.game) return null;
    const box = this.canvas.getBoundingClientRect();
    const from = this.origin();
    const x = Math.floor((event.clientX - box.left - from.x) / this.size);
    const y = Math.floor((event.clientY - box.top - from.y) / this.size);
    const { width, height, player } = this.game;
    return x >= 0 && y >= 0 && x < width && y < height ? { x, y, z: player.z } : null;
  }

  // --- Drawing ---

  /** The picture `name` in `colour`, or null until it has loaded. */
  image(name, colour) {
    const key = `${name} ${colour}`;
    let image = this.images.get(key);
    if (!image) {
      image = new Image();
      image.onload = () => this.drawSoon();
      image.src = pictureUrl(name, colour);
      this.images.set(key, image);
    }
    return image.complete && image.naturalWidth ? image : null;
  }

  /** Draws once for all the pictures that load together. */
  drawSoon() {
    if (this.waiting) return;
    this.waiting = requestAnimationFrame(() => {
      this.waiting = null;
      this.draw();
    });
  }

  draw() {
    const { pen, canvas, game } = this;
    pen.setTransform(this.sharp, 0, 0, this.sharp, 0, 0);
    pen.fillStyle = "#07090d";
    pen.fillRect(0, 0, canvas.clientWidth, canvas.clientHeight);
    if (!game) return;
    const from = this.origin();
    for (const tile of game.tiles) {
      const x = from.x + tile.x * this.size;
      const y = from.y + tile.y * this.size;
      const seen = x > -this.size && y > -this.size && x < canvas.clientWidth && y < canvas.clientHeight;
      if (seen) this.drawTile(tile, x, y);
    }
    if (this.shading) this.drawShading(from);
    this.drawReach(from);
    this.drawPlayer(from);
    for (const tile of this.marked) this.mark(from, tile);
    this.outline(from, this.pointed, "rgba(255,255,255,.45)", 1);
    this.outline(from, this.picked, "#ffd166", 2);
  }

  drawTile(tile, x, y) {
    const { structures, furniture, items } = this.art.tiles;
    this.pen.globalAlpha = tile.remembered ? 0.32 : 1;
    // What's made of what is only known for the top thing in sight.
    const material = this.art.tiles.materials[tile.material];
    const own = (entry, fallback) => entry?.colour ?? fallback ?? PLAIN;
    const structure = structures[tile.structure];
    this.stamp(structure, own(structure, tile.furniture ? PLAIN : material), x, y);
    const piece = furniture[tile.furniture];
    if (piece) this.stamp(piece, own(piece, material), x, y);
    const item = items[tile.item];
    if (item) this.stamp(item, own(item, "#f1f5f9"), x, y);
    if (tile.unpowered) {
      this.pen.fillStyle = "rgba(4,6,10,.55)";
      this.pen.fillRect(x, y, this.size + 0.5, this.size + 0.5);
    }
    this.pen.globalAlpha = 1;
  }

  /** Draws one picture on a tile, or a box for something unknown. */
  stamp(entry, colour, x, y) {
    const size = this.size + 0.5; // no gaps between tiles
    const image = entry && this.image(entry.art, colour);
    if (image) this.pen.drawImage(image, x, y, size, size);
    else if (!entry) {
      this.pen.strokeStyle = colour;
      this.pen.strokeRect(x + 4, y + 4, size - 8, size - 8);
    }
  }

  /** Lays an overlay over the deck: shaded tiles, or the cable runs. */
  drawShading(from) {
    const { of, tiles } = this.shading;
    if (of === "power") return this.drawPower(from, tiles);
    for (const tile of tiles) {
      const [band, value] = of === "air" ? airOf(tile) : heatOf(tile);
      this.shade(from, tile, band.colour, value);
    }
  }

  /** One shaded tile, with its number if there's room. */
  shade(from, { x, y }, colour, value) {
    const { pen, size } = this;
    pen.globalAlpha = 0.45;
    pen.fillStyle = colour;
    pen.fillRect(from.x + x * size, from.y + y * size, size, size);
    pen.globalAlpha = 1;
    if (size < 26 || value == null) return;
    pen.font = `600 ${Math.round(size * 0.32)}px system-ui, sans-serif`;
    pen.textAlign = "center";
    pen.textBaseline = "middle";
    pen.lineWidth = 3;
    pen.strokeStyle = "rgba(7,9,13,.85)";
    pen.fillStyle = "#fff";
    const at = [`${value}`, from.x + (x + 0.5) * size, from.y + (y + 0.52) * size];
    pen.strokeText(...at);
    pen.fillText(...at);
  }

  drawPower(from, tiles) {
    const { pen, size } = this;
    const wired = new Map(tiles.filter((t) => t.cable).map((t) => [`${t.x},${t.y}`, t]));
    const middle = (t) => [from.x + (t.x + 0.5) * size, from.y + (t.y + 0.5) * size];
    // Dim the deck, so the runs stand out.
    pen.fillStyle = "rgba(7,9,13,.5)";
    pen.fillRect(0, 0, this.canvas.clientWidth, this.canvas.clientHeight);
    pen.lineWidth = Math.max(2, size * 0.11);
    for (const tile of wired.values()) {
      const { colour, dash = [] } = WIRES[tile.cable];
      const [x, y] = middle(tile);
      pen.strokeStyle = pen.fillStyle = colour;
      pen.setLineDash(dash.map((d) => d * size));
      // Half-way to each neighbour, which draws its own half.
      for (const [dx, dy] of [[0, -1], [1, 0], [0, 1], [-1, 0]]) {
        if (!wired.has(`${tile.x + dx},${tile.y + dy}`)) continue;
        pen.beginPath();
        pen.moveTo(x, y);
        pen.lineTo(x + (dx * size) / 2, y + (dy * size) / 2);
        pen.stroke();
      }
      pen.setLineDash([]);
      disc(pen, x, y, size * 0.1);
    }
    for (const tile of tiles) if (tile.unpowered) this.outline(from, { ...tile, z: this.game.player.z }, UNPOWERED.colour, 2);
  }

  /** A tile that answers a question: tap it to choose it. */
  mark(from, tile) {
    this.pen.fillStyle = "rgba(111,207,151,.3)";
    this.pen.fillRect(from.x + tile.x * this.size, from.y + tile.y * this.size, this.size, this.size);
    this.outline(from, tile, "#6fcf97", 3);
  }

  /** A dot on each tile in reach you could do something to now. */
  drawReach(from) {
    for (const { at, choices } of this.game.reach) {
      if (sameTile(at, this.game.player) || choices.every((c) => c.blocked)) continue;
      this.pen.fillStyle = "#ffd166";
      this.pen.beginPath();
      const inset = this.size * 0.13;
      this.pen.arc(from.x + (at.x + 1) * this.size - inset, from.y + at.y * this.size + inset, this.size * 0.07, 0, 7);
      this.pen.fill();
    }
  }

  drawPlayer(from) {
    const { x, y } = this.game.player;
    const pen = this.pen;
    const s = this.size;
    const middle = { x: from.x + (x + 0.5) * s, y: from.y + (y + 0.5) * s };
    pen.fillStyle = "rgba(255,209,102,.18)";
    disc(pen, middle.x, middle.y, s * 0.48);
    pen.fillStyle = "#ffd166";
    disc(pen, middle.x, middle.y, s * 0.32);
    pen.fillStyle = "#1b2430";
    pen.beginPath();
    pen.ellipse(middle.x, middle.y - s * 0.04, s * 0.2, s * 0.13, 0, 0, 7);
    pen.fill();
  }

  outline(from, tile, colour, width) {
    if (!tile || tile.z !== this.game.player.z) return;
    this.pen.strokeStyle = colour;
    this.pen.lineWidth = width;
    this.pen.strokeRect(from.x + tile.x * this.size + 1, from.y + tile.y * this.size + 1, this.size - 2, this.size - 2);
  }

  // --- Mouse and fingers ---

  listen() {
    const { canvas, fingers } = this;
    canvas.addEventListener("pointerdown", (e) => {
      canvas.setPointerCapture(e.pointerId);
      fingers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      this.dragged = fingers.size > 1;
      this.start = { x: e.clientX, y: e.clientY };
    });
    canvas.addEventListener("pointermove", (e) => {
      if (fingers.has(e.pointerId)) this.drag(e);
      else if (e.pointerType === "mouse") this.point(this.tileAt(e));
    });
    canvas.addEventListener("pointerup", (e) => {
      const tap = fingers.delete(e.pointerId) && !this.dragged;
      const tile = tap && this.tileAt(e);
      if (tile) this.on.pick(tile);
    });
    canvas.addEventListener("pointercancel", (e) => fingers.delete(e.pointerId));
    canvas.addEventListener("pointerleave", () => this.point(null));
    canvas.addEventListener("wheel", (e) => {
      e.preventDefault();
      this.zoom(e.deltaY < 0 ? 1.12 : 1 / 1.12);
    }, { passive: false });
  }

  point(tile) {
    if (sameTile(tile, this.pointed)) return;
    this.pointed = tile;
    this.draw();
    this.on.point?.(tile);
  }

  /** One finger (or the mouse) slides the map; two pinch it. */
  drag(e) {
    const last = this.fingers.get(e.pointerId);
    const now = { x: e.clientX, y: e.clientY };
    const other = [...this.fingers].find(([id]) => id !== e.pointerId)?.[1];
    this.fingers.set(e.pointerId, now);
    if (other) {
      const apart = (p) => Math.hypot(p.x - other.x, p.y - other.y);
      this.zoom(apart(now) / Math.max(1, apart(last)));
      return;
    }
    // A finger never holds quite still: a small wobble is still a tap.
    if (!this.dragged && Math.hypot(now.x - this.start.x, now.y - this.start.y) < 8) return;
    this.dragged = true;
    this.pan.x += now.x - last.x;
    this.pan.y += now.y - last.y;
    this.draw();
  }
}

/** The band a tile's air is in, and the number to write on it. */
function airOf({ percent, venting }) {
  return [venting ? VENTING : AIR.find((band) => percent < band.below), percent];
}

function heatOf({ celsius }) {
  if (celsius == null) return [NOTHING, null];
  return [HEAT.find((band) => celsius < band.below), Math.round(celsius)];
}

function disc(pen, x, y, r) {
  pen.beginPath();
  pen.arc(x, y, r, 0, 7);
  pen.fill();
}

export function sameTile(a, b) {
  return a === b || (!!a && !!b && a.x === b.x && a.y === b.y && a.z === b.z);
}
