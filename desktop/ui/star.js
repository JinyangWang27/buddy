// @ts-check
// The still star beside the pet while an evolution is ready. It is drawn once for its colors and size, and stays where
// it is whatever the pet does. The colors come from the stream.

/** @typedef {import("./types").Color} Color */
/** @typedef {import("./types").Form} Form */

/** How wide and high the star is about, how large one of its pixels, and where its left and top edges are from those of
 * the picture of the pet, all in CSS pixels. It stays within the room beside the pet, see `#root` in `style.css`. The
 * texts over the pet end above its top, and the small one also keeps out of their shadow, which would hide its point. */
const SMALL = { width: 13, pixel: 1, left: -10, top: -1 };
const LARGE = { width: 26, pixel: 2, left: -14, top: -3 };
/** The height of the pet from which on the star is large, that of the size `medium`. */
const MEDIUM = 96;
/** What is left of the main color in the shade. */
const DARK = 0.35;
/** How far its sides are drawn in between the arms: a diamond has 1. */
const BEND = 0.7;

/** Where the star is beside a pet of this height, in CSS pixels, and of how many pixels it is. Each is a square of
 * whole physical pixels at any scale. So the scale decides how many there are, and the star looks about as large on
 * each. */
export function placed(/** @type {number} */ height, /** @type {number} */ ratio) {
  const { width, pixel, left, top } = height < MEDIUM ? SMALL : LARGE;
  const square = Math.max(1, Math.floor(pixel * ratio));
  // An odd number, so that it has a middle.
  const side = 2 * Math.round(((width * ratio) / square - 1) / 2) + 1;
  const whole = (/** @type {number} */ length) => Math.round(length * ratio) / ratio;
  return { side, width: (side * square) / ratio, left: whole(left), top: whole(top) };
}

/** The star in the colors of a form, as RGBA row by row, `side` pixels wide and high. In the middle is the main color.
 * The pale one of the rim around it shows on a dark background, and a dark shade of the main one around that on a light
 * one, also for a form that is nearly white. */
export function star(/** @type {Form} */ form, /** @type {number} */ side) {
  const middle = (side - 1) / 2;
  const edge = Math.max(1, Math.round(side / 13));
  const reach = middle - 2 * edge;
  /** @type {[number, number][]} */
  const body = [];
  for (let y = -reach; y <= reach; y++) {
    for (let x = -reach; x <= reach; x++) {
      if (Math.abs(x) ** BEND + Math.abs(y) ** BEND <= (reach + 0.5) ** BEND) {
        body.push([x, y]);
      }
    }
  }
  const main = form.colors[0];
  /** @type {Color} */
  const shade = [main[0] * DARK, main[1] * DARK, main[2] * DARK];
  const pixels = new Uint8ClampedArray(4 * side * side);
  for (let i = 0; i < side * side; i++) {
    const [column, row] = [(i % side) - middle, Math.floor(i / side) - middle];
    const away = Math.min(...body.map(([x, y]) => Math.abs(column - x) + Math.abs(row - y)));
    if (away <= 2 * edge) {
      pixels.set([...(away === 0 ? main : away <= edge ? form.rim : shade), 255], 4 * i);
    }
  }
  return pixels;
}
