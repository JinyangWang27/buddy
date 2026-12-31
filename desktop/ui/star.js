// @ts-check
// The still star beside the pet while an evolution is ready. It is drawn once for its colors, which come from the
// stream, and stays where it is whatever the pet does.

/** @typedef {import("./types").Color} Color */
/** @typedef {import("./types").Form} Form */

/** `#` has the main color of the form, `+` the pale one of its rim, and `.` a dark shade of the main one. The pale edge
 * shows on a dark background, and the shade on a light one, also around a form that is nearly white. */
const SHAPE = [
  "     .     ",
  "    .+.    ",
  "    .+.    ",
  "   .+#+.   ",
  " ..+###+.. ",
  ".++#####++.",
  " ..+###+.. ",
  "   .+#+.   ",
  "    .+.    ",
  "    .+.    ",
  "     .     ",
];
/** How many of its pixels it is wide and high. */
export const SIDE = SHAPE.length;
/** Where its top left corner is, from that of the picture of the pet, in CSS pixels. A pixel of the star has one too. It
 * stays below the texts over the pet, and within the room beside it, see `#root` in `style.css`. */
export const SPOT = { left: -10, top: -3 };
/** What is left of the main color in the shade. */
const DARK = 0.35;

/** The star in the colors of a form, as RGBA row by row. */
export function star(/** @type {Form} */ form) {
  const main = form.colors[0];
  /** @type {Record<string, Color>} */
  const colors = { "#": main, "+": form.rim, ".": [main[0] * DARK, main[1] * DARK, main[2] * DARK] };
  const pixels = [...SHAPE.join("")].flatMap((key) => (colors[key] ? [...colors[key], 255] : [0, 0, 0, 0]));
  return Uint8ClampedArray.from(pixels);
}
