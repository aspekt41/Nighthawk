// Draws the deck on a canvas, and turns clicks, taps, drags and pinches
// into tiles. Both pages use it.

const PLAIN = "#9aa7b4";
const SMALLEST = 14;
const BIGGEST = 72;
const ONE_TILE = 64; // the pictures' own pixels for each tile they cover
const SIDES = [[0, -1], [1, 0], [0, 1], [-1, 0]]; // up, right, down, left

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
    this.sprites = new Map(); // pictures at the size they're drawn now
    this.zoomed = 34; // CSS pixels per tile, as asked for
    this.size = 34; // the same, in whole screen pixels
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
    this.zoomed = Math.min(BIGGEST, Math.max(SMALLEST, this.zoomed * by));
    this.resize();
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
    this.resize();
    this.draw();
  }

  /** Tiles are whole screen pixels wide, so there are no gaps or blurs. */
  resize() {
    const pixels = Math.round(this.zoomed * this.sharp);
    if (pixels === this.pixels) return;
    this.pixels = pixels;
    this.size = pixels / this.sharp;
    this.sprites.clear();
  }

  /** Where tile (0, 0)'s corner is, in CSS pixels. */
  origin() {
    const { x, y } = this.game.player;
    const { top, right, bottom } = this.covered;
    const whole = (v) => Math.round(v * this.sharp) / this.sharp;
    return {
      x: whole((this.canvas.clientWidth - right) / 2 - (x + 0.5) * this.size + this.pan.x),
      y: whole((this.canvas.clientHeight + top - bottom) / 2 - (y + 0.5) * this.size + this.pan.y),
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

  /**
   * The picture `name` in `colour`, ready to draw at this zoom, or null
   * until it has loaded. Drawing an SVG afresh for every tile is slow, so
   * each is drawn once and copied. `turned` is a quarter turn clockwise;
   * `raised` puts a dark edge round it, to stand out from the deck.
   */
  sprite(name, colour, { turned = false, raised = false } = {}) {
    const key = `${name} ${colour} ${turned} ${raised}`;
    const known = this.sprites.get(key);
    if (known) return known;
    const image = this.image(name, colour);
    if (!image) return null;
    const width = Math.round(image.naturalWidth / ONE_TILE) * this.pixels;
    const height = Math.round(image.naturalHeight / ONE_TILE) * this.pixels;
    const sprite = document.createElement("canvas");
    [sprite.width, sprite.height] = turned ? [height, width] : [width, height];
    const pen = sprite.getContext("2d");
    if (turned) pen.transform(0, 1, -1, 0, height, 0);
    if (raised) {
      pen.shadowColor = "#05080c";
      pen.shadowBlur = this.pixels * 0.09;
      pen.drawImage(image, 0, 0, width, height);
    }
    pen.drawImage(image, 0, 0, width, height);
    this.sprites.set(key, sprite);
    return sprite;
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
    const { structures } = this.art.tiles;
    // Which tiles you know are part of a wall: true or false.
    this.walls = new Map(game.tiles.map((t) => [`${t.x},${t.y}`, !!structures[t.structure]?.joins]));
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
    const built = (tile.furniture ? null : material) ?? PLAIN;
    if (structure?.on) this.stamp({ art: structure.on }, built, x, y);
    this.stamp(structure, own(structure, built), x, y, { turned: structure?.turns && this.wallRunsDown(tile) });
    if (structure?.joins) this.drawEdges(tile, built, x, y);
    const piece = furniture[tile.furniture];
    if (piece) this.stamp(piece, own(piece, material), x, y, { raised: true, ...tile.part }, tile.part);
    const item = items[tile.item];
    if (item) this.stamp(item, own(item, "#c3ced8"), x, y, { raised: true });
    if (tile.unpowered) {
      this.pen.fillStyle = "rgba(4,6,10,.4)";
      this.pen.fillRect(x, y, this.size, this.size);
    }
    this.pen.globalAlpha = 1;
  }

  /**
   * Draws one picture on a tile, or a box for something unknown. Of a
   * picture that covers several tiles, `part` says which to draw.
   */
  stamp(entry, colour, x, y, how, part) {
    const { pen, size, pixels } = this;
    const sprite = entry && this.sprite(entry.art, colour, how);
    if (sprite) {
      pen.drawImage(sprite, (part?.x ?? 0) * pixels, (part?.y ?? 0) * pixels, pixels, pixels, x, y, size, size);
    } else if (!entry) {
      pen.strokeStyle = colour;
      pen.strokeRect(x + 4, y + 4, size - 8, size - 8);
    }
  }

  /** Whether the wall a door is in runs up and down, as far as you know. */
  wallRunsDown({ x, y }) {
    const walls = (sides) => sides.filter(([dx, dy]) => this.walls.get(`${x + dx},${y + dy}`)).length;
    return walls([SIDES[0], SIDES[2]]) > walls([SIDES[1], SIDES[3]]);
  }

  /** A bright edge on a wall wherever it meets the deck. */
  drawEdges({ x, y }, colour, left, top) {
    const { pen, size } = this;
    const thick = Math.max(1, Math.round(this.pixels * 0.07)) / this.sharp;
    const shown = pen.globalAlpha;
    SIDES.forEach(([dx, dy], side) => {
      if (this.walls.get(`${x + dx},${y + dy}`) !== false) return;
      const strip = (inset, wide, fill, alpha) => {
        pen.globalAlpha = shown * alpha;
        pen.fillStyle = fill;
        if (side === 0) pen.fillRect(left, top + inset, size, wide);
        if (side === 1) pen.fillRect(left + size - inset - wide, top, wide, size);
        if (side === 2) pen.fillRect(left, top + size - inset - wide, size, wide);
        if (side === 3) pen.fillRect(left + inset, top, wide, size);
      };
      strip(0, thick, colour, 1);
      strip(thick, thick, "#05080c", 0.6);
    });
    pen.globalAlpha = shown;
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
      for (const [dx, dy] of SIDES) {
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

  /** A dot on each thing in reach you could do something to now. */
  drawReach(from) {
    const can = this.game.reach.filter((r) => !sameTile(r.at, this.game.player) && r.choices.some((c) => !c.blocked));
    // Furniture covering several tiles gets one dot, as far to its top right
    // as you can reach.
    const parts = new Map(this.game.tiles.filter((t) => t.part).map((t) => [`${t.x},${t.y}`, t.part]));
    const dots = new Map();
    for (const { at } of can) {
      const part = parts.get(`${at.x},${at.y}`) ?? { x: 0, y: 0 };
      const piece = `${at.x - part.x},${at.y - part.y}`;
      const dot = dots.get(piece);
      if (!dot || at.y < dot.y || (at.y === dot.y && at.x > dot.x)) dots.set(piece, at);
    }
    for (const at of dots.values()) {
      this.pen.fillStyle = "#ffd166";
      this.pen.beginPath();
      const inset = this.size * 0.13;
      this.pen.arc(from.x + (at.x + 1) * this.size - inset, from.y + at.y * this.size + inset, this.size * 0.07, 0, 7);
      this.pen.fill();
    }
  }

  drawPlayer(from) {
    const { x, y } = this.game.player;
    const { you } = this.art.tiles;
    this.stamp(you, you.colour, from.x + x * this.size, from.y + y * this.size, { raised: true });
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
