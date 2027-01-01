// The effects around the pet, without a page.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { BURST, createBurst, layer, plan, silhouette } from "../ui/effects.js";

/** The Buddy is awake and nothing goes on. */
const CALM = {
  dragging: false,
  waiting: false,
  live: true,
  awake: true,
  touched: false,
  finished: 0,
  rises: 0,
  beats: 0,
  reduced: false,
};
/** Colors that no two parts share. */
const FORM = {
  glow: 2,
  aura: 2,
  particles: 2,
  rim: [250, 240, 230],
  halo: [200, 0, 0],
  colors: [
    [0, 200, 0],
    [0, 100, 250],
  ],
};
const NONE = { ...FORM, glow: 0, aura: 0, particles: 0 };
const PACE = 4;

/** A silhouette of cells from rows of text, each cell this many wide and high. */
function pet(rows, scale = 1) {
  const cells = rows.flatMap((row) => Array(scale).fill([...row].flatMap((key) => Array(scale).fill(key === "#"))));
  const pixels = Uint8ClampedArray.from(cells.flat().flatMap((filled) => [9, 9, 9, filled ? 255 : 0]));
  return silhouette(pixels, rows[0].length * scale, scale);
}

/** With room as on the canvas: two units beside and below it, and some above. */
const ROWS = [
  "................",
  "................",
  "................",
  "......####......",
  ".....######.....",
  "....########....",
  "....########....",
  ".....##..##.....",
  "................",
  "................",
];
/** The same with the feet in the air. */
const JUMP = [...ROWS.slice(1), ROWS[0]];
/** The row below the feet of the first one. */
const GROUND = 8;

/** One that fills all but the two units at each side, the same in each row. */
const WIDE = ROWS.map(() => "..############..");

const scene = (/** @type {object} */ form, time = 0, burst = null) => ({ form: { ...NONE, ...form }, time, burst });
const drawn = (pixels) => [...Array(pixels.length / 4).keys()].filter((i) => pixels[4 * i + 3] > 0);
const colorOf = (pixels, i) => [...pixels.slice(4 * i, 4 * i + 3)];

test("a cell belongs to the pet from the alpha on that the desktop pet and the CLI share", () => {
  const file = new URL("../../tests/contract/shared.json", import.meta.url);
  const least = JSON.parse(readFileSync(file, "utf8")).visible_alpha;
  const pixels = Uint8ClampedArray.from([0, least - 1, least, 255].flatMap((alpha) => [9, 9, 9, alpha]));
  assert.deepEqual([...silhouette(pixels, 4, 1).filled], [0, 0, 1, 1]);
});

test("the same silhouette, time, numbers and colors give the same picture", () => {
  for (const scale of [1, 4]) {
    for (const [time, burst] of [
      [0, null],
      [3.25, null],
      [3.25, 0.4],
    ]) {
      const picture = () => layer(pet(ROWS, scale), scene(FORM, time, burst));
      assert.deepEqual(picture(), picture());
    }
    // Each of them counts.
    const first = layer(pet(ROWS, scale), scene(FORM, 3));
    const other = (form, time = 3, burst = null, rows = ROWS) => layer(pet(rows, scale), scene(form, time, burst));
    assert.notDeepEqual(other(FORM, 3.5), first);
    assert.notDeepEqual(other(FORM, 3, 0.4), first);
    assert.notDeepEqual(other(FORM, 3, null, JUMP), first);
    for (const [key, value] of Object.entries({ glow: 1, aura: 1, particles: 1, rim: [1, 1, 1], halo: [1, 1, 1] })) {
      assert.notDeepEqual(other({ ...FORM, [key]: value }), first, key);
    }
    assert.notDeepEqual(other({ ...FORM, colors: [FORM.colors[1], FORM.colors[0]] }), first);
  }
});

test("the glow is the rim beside the pet and the halo beyond, and does not move", () => {
  const glow = layer(pet(ROWS), scene({ glow: 2 }));
  const at = (x, y) => y * 16 + x;
  assert.deepEqual(colorOf(glow, at(3, 6)), FORM.rim);
  assert.deepEqual(colorOf(glow, at(2, 6)), FORM.halo);
  assert.ok(glow[4 * at(3, 6) + 3] > glow[4 * at(2, 6) + 3]);
  // Two steps beyond the first one it is over.
  assert.equal(glow[4 * at(0, 6) + 3], 0);
  assert.deepEqual(layer(pet(ROWS), scene({ glow: 2 }, 5)), glow);
});

test("beyond a pale rim, a shade shows on light and on dark, and a halo of another color has none", () => {
  // The rim and the main color of the species, and last those of a white that a pet may name for itself. They are
  // copied from what the stream sends, so a change of a color there has to be made here too.
  const species = [
    [[251, 252, 255], [232, 240, 252]],
    [[221, 242, 220], [84, 190, 76]],
    [[216, 231, 254], [58, 134, 246]],
    [[255, 228, 212], [255, 118, 36]],
    [[247, 233, 212], [212, 142, 40]],
    [[218, 240, 231], [70, 176, 132]],
    [[255, 255, 255], [255, 255, 255]],
  ];
  for (const scale of [1, 4]) {
    // Beside the widest row, whose first cell is the fourth: right beside it, and two and three steps away.
    const [beside, beyond, over] = [4 * scale - 1, 2 * scale, scale].map((x) => 6 * scale * 16 * scale + x);
    for (const [rim, main] of species) {
      const pale = { glow: 1, rim, halo: rim, colors: [main, main] };
      const picture = layer(pet(ROWS, scale), scene(pale));
      for (const behind of [0, 255]) {
        const alpha = picture[4 * beyond + 3] / 255;
        const apart = colorOf(picture, beyond).map((value) => (value - behind) * alpha);
        assert.ok(Math.hypot(...apart) > 45, `${main} on ${behind}: ${Math.hypot(...apart)}`);
      }
      // The first step stays the rim.
      assert.deepEqual(colorOf(picture, beside), rim);
      assert.equal(picture[4 * over + 3], 0);
      const other = layer(pet(ROWS, scale), scene({ ...pale, halo: [200, 0, 0] }));
      assert.equal(other[4 * beyond + 3], 0);
    }
  }
});

test("the motes and the wisps of a color that is nearly white show on light and on dark", () => {
  /** The strongest cell on this background. */
  const seen = (colors, strengths, behind) => {
    const picture = layer(pet(ROWS, 4), scene({ colors, ...strengths }, 3.25));
    const apart = drawn(picture).map((i) =>
      Math.hypot(...colorOf(picture, i).map((value) => ((value - behind) * picture[4 * i + 3]) / 255)),
    );
    return Math.max(...apart);
  };
  for (const strengths of [{ particles: 3 }, { aura: 3 }]) {
    // The second is the paler one of the higher forms.
    for (const second of [
      [232, 240, 252],
      [243, 247, 253],
    ]) {
      for (const behind of [0, 255]) {
        const most = seen([[232, 240, 252], second], strengths, behind);
        assert.ok(most > 45, `${Object.keys(strengths)} ${second} on ${behind}: ${most}`);
      }
    }
  }
});

test("only a color that is nearly white gets darker, and keeps its hue", () => {
  // Two steps from the pet, there is only the shade, in the main color.
  const shade = (main) => {
    const form = { glow: 1, rim: [9, 9, 9], halo: [9, 9, 9], colors: [main, main] };
    return colorOf(layer(pet(ROWS), scene(form)), 6 * 16 + 2);
  };
  const motes = (color) => {
    const picture = layer(pet(ROWS, 4), scene({ particles: 3, colors: [color, color] }, 3.25));
    return [...new Set(drawn(picture).map((i) => String(colorOf(picture, i))))];
  };
  // The gold of a Legendary, which is the palest beside `glint`, and one that the prompt for a pet of one's own names.
  for (const color of [
    [255, 200, 60],
    [102, 204, 255],
  ]) {
    assert.deepEqual(shade(color), color);
  }
  assert.deepEqual(motes([255, 227, 157]), ["255,227,157"]);
  for (const color of [
    [232, 240, 252],
    [255, 240, 200],
  ]) {
    const darker = shade(color);
    assert.ok(darker[0] < 200, String(darker));
    const parts = darker.map((value, i) => value / color[i]);
    assert.ok(Math.max(...parts) - Math.min(...parts) < 0.01, String(parts));
  }
});

test("what surrounds the pet closes below its feet and fades before the lower edge", () => {
  for (const scale of [1, 4]) {
    const body = pet(ROWS, scale);
    const alpha = (picture, x, y) => picture[4 * (y * body.width + x) + 3];
    // Below the left foot, from the sole to the lower edge, and beside the pet at the same distances.
    const column = 5 * scale;
    const below = (picture) => [...Array(2 * scale).keys()].map((i) => alpha(picture, column, GROUND * scale + i));
    for (const glow of [1, 2, 3]) {
      const form = { glow, rim: FORM.halo, colors: [FORM.halo, FORM.halo] };
      const picture = layer(body, scene(form));
      const shades = below(picture);
      assert.ok(shades[0] > 200, `${glow}: ${shades}`);
      assert.ok(shades.every((shade, i) => shade > 0 && (i === 0 || shade <= shades[i - 1])), `${glow}: ${shades}`);
      assert.ok(shades[2 * scale - 1] < 255 / 3, `${glow}: ${shades}`);
      // As at a side that is as near to its edge.
      const wide = layer(pet(WIDE, scale), scene(form));
      assert.deepEqual(shades, shades.map((_, i) => alpha(wide, 2 * scale - 1 - i, 6 * scale)), `${glow}`);
    }
    // So do the wisps and the light of a burst, each alone.
    for (const [form, burst] of [
      [{ aura: 3 }, null],
      [{}, 0.2],
    ]) {
      const times = [0, 1, 2, 3].map((time) => layer(body, scene(form, time, burst)));
      const least = GROUND * scale * body.width;
      assert.ok(times.some((picture) => drawn(picture).some((i) => i >= least && picture[4 * i + 3] > 60)));
    }
  }
});

test("motes and sparks are never below the feet", () => {
  for (const scale of [1, 4]) {
    for (const rows of [ROWS, JUMP]) {
      const body = pet(rows, scale);
      const feet = Math.floor(body.filled.lastIndexOf(1) / body.width);
      const isAbove = (i) => Math.floor(i / body.width) <= feet;
      for (let time = 0; time < 7; time += 0.25) {
        const motes = drawn(layer(body, scene({ particles: 3 }, time)));
        assert.ok(motes.length > 0 && motes.every(isAbove), `${time}`);
      }
      for (let burst = 0.35; burst < 0.6; burst += 0.05) {
        // By then the light has less of the color of the rim than this, which has far more red than that of the form.
        const picture = layer(body, scene(NONE, 0, burst));
        const sparks = drawn(picture).filter((i) => colorOf(picture, i)[0] > 200);
        assert.ok(sparks.length > 0 && sparks.every(isAbove), `${burst}`);
      }
    }
  }
});

test("the wisps stay where they are while the pet jumps", () => {
  const [low, high] = [ROWS, JUMP].map((rows) => layer(pet(rows), scene({ aura: 3 }, 2)));
  // The rows hold the same pattern: where both are drawn, their colors are equal.
  const both = drawn(low).filter((i) => high[4 * i + 3] > 30 && low[4 * i + 3] > 30);
  assert.ok(both.length > 10);
  for (const i of both) {
    assert.ok(colorOf(low, i).every((value, c) => Math.abs(value - colorOf(high, i)[c]) <= 6), `${i}`);
  }
});

test("nothing is drawn inside of the pet or without a pet", () => {
  for (const scale of [1, 4]) {
    for (const rows of [ROWS, JUMP]) {
      const body = pet(rows, scale);
      const feet = Math.floor(body.filled.lastIndexOf(1) / body.width);
      for (const time of [0, 1.5, 6]) {
        const cells = drawn(layer(body, scene(FORM, time, 0.4)));
        assert.ok(cells.length > 20 * scale);
        // The middle of the pet, with all its neighbors filled.
        const [x, y] = [7 * scale, (feet + 1 - 2.5 * scale) | 0];
        assert.ok(!cells.includes(y * body.width + x));
      }
    }
    assert.equal(layer(pet(ROWS.map(() => ROWS[0]), scale), scene(FORM)), null);
  }
});

test("what reaches the edge of the canvas fades before it", () => {
  const scale = 4;
  const body = pet(ROWS, scale);
  for (let part = 0; part < 1; part += 0.05) {
    const picture = layer(body, scene({ ...FORM, glow: 3, aura: 3, particles: 3 }, 20 * part, part));
    for (const i of drawn(picture)) {
      const [x, y] = [i % body.width, Math.floor(i / body.width)];
      if (Math.min(x, body.width - 1 - x, y, body.filled.length / body.width - 1 - y) === 0) {
        assert.ok(picture[4 * i + 3] < 40, `${x} ${y}`);
      }
    }
  }
});

test("a session that waits and a nap leave only the glow, and a burst that the user asked for", () => {
  const all = plan(FORM, CALM, 300, 1000, PACE);
  assert.deepEqual(all?.scene.form, FORM);
  assert.equal(all?.scene.burst, 300 / BURST);
  for (const signals of [
    { ...CALM, waiting: true },
    { ...CALM, awake: false },
  ]) {
    const quiet = { ...FORM, aura: 0, particles: 0 };
    assert.deepEqual(plan(FORM, signals, null, 1000, PACE), {
      scene: { form: quiet, time: 0, burst: null },
      pause: null,
    });
    const playing = plan(FORM, signals, 300, 1000, PACE);
    assert.deepEqual(playing?.scene, { form: quiet, time: 0, burst: 300 / BURST });
    assert.ok((playing?.pause ?? 99) < 50);
    // Without a glow and a burst, that is nothing.
    assert.equal(plan({ ...FORM, glow: 0 }, signals, null, 1000, PACE), null);
  }
  assert.equal(plan(NONE, CALM, null, 1000, PACE), null);
  assert.equal(plan(null, CALM, 300, 1000, PACE), null);
  // The effects were turned off while it plays.
  assert.equal(plan(NONE, CALM, 300, 1000, PACE)?.scene.burst, 300 / BURST);
});

test("with less motion the glow stays and a burst is a still flash", () => {
  const less = { ...CALM, reduced: true };
  const at = (burst, now) => plan(FORM, less, burst, now, PACE);
  assert.deepEqual(at(null, 1000), {
    scene: { form: { ...FORM, aura: 0, particles: 0 }, time: 0, burst: null },
    pause: null,
  });
  const first = at(0, 1000);
  assert.ok(first?.scene.burst);
  // The same picture until it is over, and nothing to draw before that.
  assert.equal(first?.pause, BURST);
  assert.deepEqual(at(700, 1700)?.scene, first?.scene);
  assert.equal(at(700, 1700)?.pause, BURST - 700);
});

test("a picture is drawn again only once it differs", () => {
  assert.equal(plan({ ...NONE, glow: 3 }, CALM, null, 1000, PACE)?.pause, null);
  const at = (now) => plan(FORM, CALM, null, now, PACE);
  assert.equal(at(1000)?.pause, 250);
  assert.equal(at(1100)?.pause, 150);
  assert.deepEqual(at(1100)?.scene, at(1000)?.scene);
  assert.notDeepEqual(at(1250)?.scene, at(1100)?.scene);
  // A burst moves faster.
  assert.ok((plan(FORM, CALM, 100, 1000, PACE)?.pause ?? 99) < 50);
});

test("a burst plays once, dims, goes on while a session waits, and is gone for good once the stream ends", () => {
  const burst = createBurst();
  assert.equal(burst.ago(CALM, 0), null);
  burst.begin(1000);
  assert.equal(burst.ago(CALM, 1000), 0);
  assert.equal(burst.ago(CALM, 2000), 1000);
  assert.equal(burst.ago(CALM, 1000 + BURST), null);
  assert.equal(burst.ago(CALM, 1100), null);
  for (const signals of [
    { ...CALM, waiting: true },
    { ...CALM, awake: false },
  ]) {
    burst.begin(5000);
    assert.equal(burst.ago(signals, 5100), 100);
    // The next one takes its place.
    burst.begin(5200);
    assert.equal(burst.ago(signals, 5300), 100);
  }
  burst.begin(9000);
  assert.equal(burst.ago({ ...CALM, live: false, awake: false }, 9100), null);
  assert.equal(burst.ago(CALM, 9200), null);

  const light = (part) => {
    const pixels = layer(pet(ROWS), scene(NONE, 0, part));
    return Math.max(...drawn(pixels).map((i) => pixels[4 * i + 3]), 0);
  };
  assert.ok(light(0) > 200);
  assert.ok(light(0.95) < 60);
});
