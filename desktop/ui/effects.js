// @ts-check
// The effects around the pet: a still glow, wisps, motes and the burst of an evolution. How strong they are and in
// which colors comes from the stream, and the names of the forms play no part. They are worked out from the silhouette
// of the pet, the time and those numbers alone, so each species and each pet of the user's own has them. Nothing here
// knows the page, the clock or how the pet is drawn. `buddy watch` has neither the burst nor the shade beyond a pale
// rim, no color there gets darker for a light desktop, and nothing there is below the feet. The rest looks as there.
//
// A step is a unit of `motion.js`, which is one pixel of a species.

/** @typedef {import("./types").Color} Color */
/** @typedef {import("./types").Form} Form */
/** @typedef {import("./types").Scene} Scene */
/** @typedef {import("./types").Signals} Signals */
/** @typedef {import("./types").Silhouette} Silhouette */

/** How long a burst takes, in milliseconds. */
export const BURST = 1500;
/** The part of a burst that stands still where nothing may move. */
const FLASH_AT = 0.35;
/** How long a picture stays while a burst plays, in milliseconds. */
const FAST = 33;
/** How opaque the glow, the wisps, the motes and the light of a burst are at most. */
const GLOW = 0.92;
const WISP = 0.9;
const MOTE = 0.95;
const FLASH = 0.9;
/** The same for the shade beyond a pale rim. */
const SHADE = 0.4;
/** How far from white a color has to be to show on a light desktop, in red, green and blue together. That takes 45 on the
 * screen. Two steps from the pet, the shade of the weakest glow has 0.28 of its color, so it takes 45 / 0.28. A mote is
 * nearly opaque at its best and pale at the ends of its way, so it gets more than the 47 that its best would take. */
const FAINT = 160;
const CLEAR = 75;
/** How far the rim goes, in steps: the first one, also around a corner. The halo is beyond. */
const RIM = 1.5;
/** Motes for each strength, and the seconds until one is at the top. */
const MOTES = [0, 4, 7, 10];
const CLIMB = 7;
/** How far the front of a burst gets, in steps, and how many sparks it has. */
const FRONT = 7;
const SPARKS = 12;
/** The golden ratio, which spreads any number of motes evenly. */
const SPREAD = 0.618034;
/** A cell with less alpha is empty, as in `alpha.rs` of the core, which says where the pet takes the mouse. */
const VISIBLE = 16;

/** The one burst that plays. The next one takes its place. Times are in milliseconds from any start. */
export function createBurst() {
  /** @type {number | null} */
  let since = null;
  return {
    begin(/** @type {number} */ now) {
      since = now;
    },
    end() {
      since = null;
    },
    /** For how long it has played, or null. A session that waits and a nap leave it alone, because the user asked for
     * it. One that the end of the stream cuts short does not go on later. */
    ago(/** @type {Signals} */ signals, /** @type {number} */ now) {
      if (since !== null && (!signals.live || now - since >= BURST)) {
        since = null;
      }
      return since === null ? null : Math.max(now - since, 0);
    },
  };
}

/** Whether only the glow is left, and a burst if one plays. A stream that does not run knows of no session, so then
 * too. */
function isQuiet(/** @type {Signals} */ signals) {
  return signals.waiting || !signals.awake;
}

/** What to draw at this time, and after how many milliseconds to draw again, null if nothing moves by itself. The whole
 * is null without any effect. `burst` is for how long one has played, and `pace` how many pictures a second the rest
 * has.
 * @returns {{ scene: Scene, pause: number | null } | null} */
export function plan(
  /** @type {Form | null} */ form,
  /** @type {Signals} */ signals,
  /** @type {number | null} */ burst,
  /** @type {number} */ now,
  /** @type {number} */ pace,
) {
  if (!form) {
    return null;
  }
  const isStill = isQuiet(signals) || signals.reduced;
  const aura = isStill ? 0 : form.aura;
  const particles = isStill ? 0 : form.particles;
  const plays = burst !== null;
  if (!form.glow && !aura && !particles && !plays) {
    return null;
  }
  const step = Math.floor((now / 1000) * pace);
  const pauses = [];
  if (aura || particles) {
    pauses.push(((step + 1) / pace) * 1000 - now);
  }
  if (plays) {
    pauses.push(signals.reduced ? BURST - burst : FAST);
  }
  return {
    scene: {
      form: { ...form, aura, particles },
      time: aura || particles ? step / pace : 0,
      burst: plays ? (signals.reduced ? FLASH_AT : burst / BURST) : null,
    },
    pause: pauses.length ? Math.max(Math.ceil(Math.min(...pauses)), 1) : null,
  };
}

/** The silhouette of a picture whose cells are RGBA, row by row from the top.
 * @returns {Silhouette} */
export function silhouette(
  /** @type {Uint8ClampedArray} */ pixels,
  /** @type {number} */ width,
  /** @type {number} */ scale,
) {
  const filled = new Uint8Array(pixels.length / 4);
  for (let i = 0; i < filled.length; i++) {
    filled[i] = pixels[4 * i + 3] >= VISIBLE ? 1 : 0;
  }
  return { width, scale, filled };
}

/** The effects around a silhouette, as RGBA for each of its cells, to be drawn behind the pet. They fade before the
 * edge of the picture, so that nothing looks cut off, and are null if there is no pet. */
export function layer(/** @type {Silhouette} */ silhouette, /** @type {Scene} */ { form, time, burst }) {
  const shape = shapeOf(silhouette);
  if (!shape) {
    return null;
  }
  const { width, height, scale, feet } = shape;
  // Three colors that are multiplied with how opaque they are, and that.
  const cells = new Float32Array(width * height * 4);
  const add = (/** @type {number} */ at, /** @type {readonly number[]} */ color, /** @type {number} */ alpha) => {
    const opaque = Math.min(Math.max(alpha, 0), 1);
    for (let i = 0; i < 3; i++) {
      cells[at + i] = cells[at + i] * (1 - opaque) + color[i] * opaque;
    }
    cells[at + 3] = cells[at + 3] * (1 - opaque) + opaque;
  };
  const [main, pale] = [shown(form.colors[0], FAINT), shown(form.colors[1], CLEAR)];
  // Far enough to tell the first step from what is beyond, also without a glow.
  const near = Math.max(form.glow, 1) + 2;
  // On a light desktop, a halo as pale as the rim is hardly seen. A halo of another color shows by itself.
  const isPale = form.halo.every((value, i) => value === form.rim[i]);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      // The pet covers a cell at its edge only in part, so the glow begins below it.
      if (shape.isInside(x, y)) {
        continue;
      }
      const at = 4 * (y * width + x);
      const away = shape.distance(x, y, near, 1);
      if (burst !== null) {
        const light = flash(burst, shape.distance(x, y, FRONT + 1, 1));
        add(at, mix(main, form.rim, light), FLASH * light);
      }
      // The first step is left to the glow. Wisps would blur the outline there. They get twice as far up as to the
      // sides.
      if (form.aura > 0 && away > 1) {
        const fade = 1 - shape.distance(x, y, form.aura + 1, 2) / (form.aura + 1);
        if (fade > 0) {
          // From the lower edge, which is always as far below the ground, so that they stay where they are while the
          // pet moves.
          const thick = wisp(x / scale, (y - height) / scale, 2 * time);
          add(at, mix(main, pale, thick), WISP * thick * Math.sqrt(fade));
        }
      }
      if (form.glow > 0) {
        const fade = 1 - Math.max(away - 1, 0) / form.glow;
        add(at, away < RIM ? form.rim : form.halo, GLOW * Math.sqrt(Math.max(fade, 0)));
        if (isPale && away >= RIM) {
          // One step farther than the halo.
          add(at, main, SHADE * Math.sqrt(Math.max(1 - (away - 1) / (form.glow + 1), 0)));
        }
      }
    }
  }

  /** One step wide and high, beside the pet and neither over it nor below its feet: a square of a species, else a
   * disc. */
  const dot = (
    /** @type {number} */ left,
    /** @type {number} */ bottom,
    /** @type {Color} */ color,
    /** @type {number} */ alpha,
  ) => {
    const [x, y] = [Math.round(left), Math.round(bottom)];
    const middle = (scale - 1) / 2;
    for (let i = 0; i < scale * scale; i++) {
      const [dx, dy] = [i % scale, Math.floor(i / scale)];
      const [column, row] = [x + dx, y - dy];
      const part = scale < 3 ? 1 : Math.min(scale / 2 + 0.5 - Math.hypot(dx - middle, dy - middle), 1);
      const isThere = column >= 0 && column < width && row >= 0 && row <= feet;
      if (part > 0 && isThere && !shape.isFilled(column, row)) {
        add(4 * (row * width + column), color, alpha * part);
      }
    }
  };
  const motes = MOTES[form.particles] ?? 0;
  for (let mote = 0; mote < motes; mote++) {
    const part = mote / motes;
    const climbed = time / CLIMB + part;
    const way = climbed % 1;
    // Each time in another column, and out of step with `part`, or the motes would climb in a line.
    const spread = (((Math.floor(climbed) + part * 13) * SPREAD) % 1) * 2 - 1;
    // Beside the pet more than behind it, where nobody sees them.
    const column = Math.sign(spread) * (0.5 + 0.5 * Math.abs(spread));
    const sway = Math.sin(way * 2 * Math.PI + part * 40) * scale;
    const x = shape.middle + column * (shape.halfWidth + 4 * scale) + sway;
    dot(x, feet - way * (shape.tall + 6 * scale), pale, MOTE * Math.sqrt(Math.sin(way * Math.PI)));
  }
  for (let spark = 0; burst !== null && spark < SPARKS; spark++) {
    // From a little below the middle on one side, over the head, to the same on the other.
    const angle = Math.PI * (1.15 * ((spark * SPREAD) % 1) - 0.075);
    // Some are slower than others, so that they are no ring.
    const far = (FRONT - (spark % 3)) * scale * gone(burst);
    const x = shape.middle - Math.cos(angle) * (shape.halfWidth + far);
    const y = feet - shape.tall / 2 - Math.sin(angle) * (shape.tall / 2 + far);
    dot(x, y, form.rim, MOTE * (1 - burst * burst));
  }

  const pixels = new Uint8ClampedArray(cells.length);
  for (let i = 0; i < cells.length; i += 4) {
    const opaque = cells[i + 3];
    if (opaque > 0) {
      const [x, y] = [(i / 4) % width, Math.floor(i / 4 / width)];
      const edge = (Math.min(x, width - 1 - x, y, height - 1 - y) + 0.5) / scale;
      for (let c = 0; c < 3; c++) {
        pixels[i + c] = Math.round(cells[i + c] / opaque);
      }
      pixels[i + 3] = Math.round(255 * opaque * Math.min(edge / 1.5, 1));
    }
  }
  return pixels;
}

/** What to know of a silhouette, or null if it is empty. */
function shapeOf(/** @type {Silhouette} */ { width, scale, filled }) {
  const height = filled.length / width;
  const lowest = filled.lastIndexOf(1);
  if (lowest < 0) {
    return null;
  }
  // The lowest row with a filled cell. What surrounds the pet closes below it, and motes and sparks stay above.
  const feet = Math.floor(lowest / width);
  // How many columns away the nearest filled cell of the same row is.
  const across = new Float32Array(filled.length);
  let [count, sum, high] = [0, 0, 0];
  for (let y = 0; y < height; y++) {
    const row = across.subarray(y * width, (y + 1) * width);
    for (let x = 0; x < width; x++) {
      const isFilled = filled[y * width + x] === 1;
      row[x] = isFilled ? 0 : x > 0 ? row[x - 1] + 1 : Infinity;
      if (isFilled) {
        count += 1;
        sum += x;
        high += feet - y;
      }
    }
    for (let x = width - 2; x >= 0; x--) {
      row[x] = Math.min(row[x], row[x + 1] + 1);
    }
  }
  // Where most of it is, for the motes. A raised arm hardly changes this.
  const middle = sum / count;
  let beside = 0;
  for (let i = 0; i < filled.length; i++) {
    beside += filled[i] ? Math.abs((i % width) - middle) : 0;
  }
  const isFilled = (/** @type {number} */ x, /** @type {number} */ y) =>
    x >= 0 && x < width && y >= 0 && y < height && filled[y * width + x] === 1;
  return {
    width,
    height,
    scale,
    feet,
    middle,
    // Twice the average distance is the end of a block.
    halfWidth: (2 * beside) / count,
    tall: (2 * high) / count,
    isFilled,
    /** Whether it is filled and so is all around it. */
    isInside(/** @type {number} */ x, /** @type {number} */ y) {
      for (let row = y - 1; row <= y + 1; row++) {
        if (!(isFilled(x - 1, row) && isFilled(x, row) && isFilled(x + 1, row))) {
          return false;
        }
      }
      return true;
    },
    /** How far the nearest filled cell is, in steps and at most `limit`. Rows below count for less, by `up`. */
    distance(
      /** @type {number} */ x,
      /** @type {number} */ y,
      /** @type {number} */ limit,
      /** @type {number} */ up,
    ) {
      let least = (limit * scale) ** 2;
      const last = Math.min(y + limit * scale * up, feet);
      for (let row = Math.max(y - limit * scale, 0); row <= last; row++) {
        const rows = row > y ? (row - y) / up : y - row;
        least = Math.min(least, across[row * width + x] ** 2 + rows * rows);
      }
      return Math.sqrt(least) / scale;
    },
  };
}

/** The color itself, or a darker one of the same hue if it is closer to white than this. It is no darker than that
 * takes, so that it shows on a dark desktop too.
 * @returns {Color} */
function shown(/** @type {Color} */ color, /** @type {number} */ least) {
  let part = 1;
  while (Math.hypot(...color.map((value) => 255 - part * value)) < least) {
    part -= 0.01;
  }
  return mix([0, 0, 0], color, part);
}

/** The color at this part of the way from one to the other.
 * @returns {Color} */
function mix(/** @type {Color} */ from, /** @type {Color} */ to, /** @type {number} */ part) {
  const at = (/** @type {0 | 1 | 2} */ i) => from[i] + (to[i] - from[i]) * part;
  return [at(0), at(1), at(2)];
}

/** How far a burst has got on its way when this part of its time is over. It begins fast. */
function gone(/** @type {number} */ part) {
  return 1 - (1 - part) ** 2;
}

/** How bright a burst is at this distance from the pet, from 0 to 1: a front that moves away, with light behind it. */
function flash(/** @type {number} */ part, /** @type {number} */ away) {
  const behind = 1 + (FRONT - 1) * gone(part) - away;
  const light = behind < 0 ? 1 + behind : 1 - 0.6 * Math.min(behind / 3, 1);
  return (1 - part) * Math.max(light, 0);
}

/** How dense the aura is at a place that is counted in steps, from 0 to 1: bands that wind and rise. */
function wisp(/** @type {number} */ x, /** @type {number} */ y, /** @type {number} */ risen) {
  const up = y + risen;
  const wave = Math.sin(x * 1.3 + 1.6 * Math.sin(up * 0.5)) + 0.4 * Math.sin(x * 0.4 - up * 0.9);
  return Math.min(Math.max(wave - 0.2, 0), 1);
}
