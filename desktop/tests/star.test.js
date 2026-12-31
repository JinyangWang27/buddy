// The star that says that an evolution is ready, without a page.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { placed, star } from "../ui/star.js";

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

/** The scales of a display. */
const RATIOS = [1, 1.25, 1.5, 1.75, 2, 2.25, 2.5, 3];
const SIZES = [64, 95, 96, 128];

test("the star can be told from any gray behind it, in each color and at each size", () => {
  for (const side of new Set(RATIOS.flatMap((ratio) => SIZES.map((size) => placed(size, ratio).side)))) {
    for (const [main, rim] of COLORS) {
      const pixels = star({ rim, colors: [main, main] }, side);
      assert.equal(pixels.length, 4 * side * side);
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
  }
});

test("the star has four points, thick arms and an edge that nothing cuts off", () => {
  const [M, P, S] = [[200, 0, 0], [255, 200, 200], [70, 0, 0]].map(String);
  const letters = { [M]: "#", [P]: "+", [S]: "." };
  const drawn = (side) => {
    const pixels = star({ rim: [255, 200, 200], colors: [[200, 0, 0]] }, side);
    const at = (i) => (pixels[4 * i + 3] ? letters[pixels.slice(4 * i, 4 * i + 3).join()] : " ");
    const text = Array.from({ length: side * side }, (_, i) => at(i)).join("");
    return Array.from({ length: side }, (_, row) => text.slice(row * side, (row + 1) * side));
  };
  assert.deepEqual(drawn(13), [
    "      .      ",
    "     .+.     ",
    "    .+#+.    ",
    "    .+#+.    ",
    "  ..+###+..  ",
    " .++#####++. ",
    ".+#########+.",
    " .++#####++. ",
    "  ..+###+..  ",
    "    .+#+.    ",
    "    .+#+.    ",
    "     .+.     ",
    "      .      ",
  ]);
  for (const side of [15, 17, 19, 23]) {
    const rows = drawn(side);
    const middle = (side - 1) / 2;
    assert.ok([0, side - 1].every((row) => rows[row].trim() === "." && rows[row][middle] === "."));
    assert.ok(rows.every((row, i) => row === rows[side - 1 - i] && row === [...row].reverse().join("")));
  }
});

test("the star is of whole physical pixels and about as large at every scale of the display", () => {
  for (const [size, wide, tolerance] of [
    [64, 13, 1],
    [95, 13, 1],
    [96, 26, 2],
    [128, 26, 2],
  ]) {
    for (const ratio of RATIOS) {
      const { side, width, left, top } = placed(size, ratio);
      const place = `${size} at ${ratio}`;
      assert.ok(Math.abs(width - wide) <= tolerance, `${place}: ${width}`);
      const isWhole = (length) => Math.abs(length - Math.round(length)) < 1e-9;
      assert.ok(isWhole((width * ratio) / side) && isWhole(left * ratio) && isWhole(top * ratio), place);
    }
  }
});

test("the star covers neither the number of sessions nor a text, and stays in the room of the window", () => {
  // What `#root` keeps around the pet, which bounds the window.
  const padding = style.match(/\n#root \{[^}]*?\spadding: (\d+)px (\d+)px (\d+)px;/).slice(1).map(Number);
  for (const size of SIZES) {
    // The narrowest pet, a picture of 192 by 208, and a number of three digits beside it.
    const pet = (size * 192) / 208;
    for (const ratio of RATIOS) {
      const { width, left, top } = placed(size, ratio);
      assert.ok(left + width < pet - css("#badge", "right") - 32);
      // The texts over the pet end above it, and those below it begin under its feet.
      const under = top + css("#root", "gap");
      assert.ok(under >= 0);
      // The small one is out of the darker part of their shadow too.
      assert.ok(size >= 96 || under > 2.5, `${size} at ${ratio}: ${under}`);
      assert.ok(top + width < size);
      assert.ok(-left <= padding[1] && -top <= padding[0], `${left} ${top}`);
    }
  }
});
