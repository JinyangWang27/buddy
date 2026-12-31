// The star that says that an evolution is ready, without a page.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { ROOM, UNITS } from "../ui/motion.js";
import { SIDE, SPOT, star } from "../ui/star.js";

const style = readFileSync(new URL("../ui/style.css", import.meta.url), "utf8");
/** A number of pixels from the first rule for this selector. */
const css = (selector, name) => {
  const rule = style.slice(style.indexOf(`\n${selector} {`)).split("}")[0];
  return Number(rule.match(new RegExp(`\\s${name}:[^;]*?(-?\\d+)px`))[1]);
};

/** The main color and the rim of each species and of Legendary, copied from what the stream sends. */
const COLORS = [
  [[232, 240, 252], [251, 252, 255]],
  [[84, 190, 76], [221, 242, 220]],
  [[58, 134, 246], [216, 231, 254]],
  [[255, 118, 36], [255, 228, 212]],
  [[212, 142, 40], [247, 233, 212]],
  [[70, 176, 132], [218, 240, 231]],
  [[255, 200, 60], [255, 244, 216]],
];

test("the star can be told from any gray behind it, in each color", () => {
  for (const [main, rim] of COLORS) {
    const pixels = star({ rim, colors: [main, main] });
    assert.equal(pixels.length, 4 * SIDE * SIDE);
    const found = new Map();
    for (let i = 0; i < pixels.length; i += 4) {
      if (pixels[i + 3]) {
        assert.equal(pixels[i + 3], 255);
        const key = pixels.slice(i, i + 3).join();
        found.set(key, (found.get(key) ?? 0) + 1);
      }
    }
    assert.ok(found.has(main.join()) && found.has(rim.join()));
    // By the same distance as the glow, but more of it: a color that covers enough of the star to be its outline.
    const outlines = [...found].filter(([, count]) => count >= 12).map(([key]) => key.split(",").map(Number));
    for (let gray = 0; gray <= 255; gray += 5) {
      const apart = Math.max(...outlines.map((color) => Math.hypot(...color.map((value) => value - gray))));
      assert.ok(apart > 130, `${main} on ${gray}: ${apart}`);
    }
  }
});

test("the star covers neither the number of sessions nor a text, and stays in the room of the window", () => {
  // A pixel of the star has up to four thirds of a CSS pixel, at a scale of 150 %.
  const wide = SIDE * 1.34;
  // The narrowest pet of the smallest size, a picture of 192 by 208, and a number of three digits beside it.
  const pet = (64 * 192) / 208;
  assert.ok(SPOT.left + wide < pet - css("#badge", "right") - 32);
  // The texts over the pet end above it.
  assert.ok(SPOT.top >= -css("#root", "gap"));
  // Room beside and above it, see `padding`.
  assert.ok(-SPOT.left <= (ROOM.beside * 128) / UNITS);
  assert.equal(css("#root", "gap"), 4);
});
