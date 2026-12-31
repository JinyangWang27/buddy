// The page as a whole, on a stand-in for the browser: what it draws around the pet and when, and that nothing else
// changes with it. It draws no real pixels.

import assert from "node:assert/strict";
import { mock, test } from "node:test";

/** A species of 20 by 16 pixels. */
const FRAME = {
  kind: "frame",
  width: 20,
  height: 16,
  pixels: Buffer.alloc(20 * 16 * 4, 255).toString("base64"),
  sharp: true,
};
const COLOR = [70, 176, 132];
const FORM = { glow: 1, aura: 0, particles: 0, rim: COLOR, halo: COLOR, colors: [COLOR, COLOR] };
const STILL = { ...FORM, glow: 0 };
const MOVES = { ...FORM, aura: 1 };
const STATE = { waiting: 0, finished: 0, working: 1, bottles: [], incomplete: false, napping: false };
const LEVEL = { level: 9, xp: 1, level_xp: 0, next_level_xp: 2, rose: false, burst: false };
const VIEW = {
  generation: 1,
  phase: "live",
  reason: null,
  image: FRAME,
  name: null,
  level: LEVEL,
  news: null,
  form: null,
  state: STATE,
  line: null,
  sides: { across: "middle", bubble: "above", line: "below" },
  canvas: null,
  dragging: false,
  size: 96,
  room: null,
};

let pages = 0;

/** Loads the page anew. `send` gives it a view, `pass` lets time go by, and `effects` counts the pictures with effects
 * so far. */
async function open(t, { reduced = false } = {}) {
  mock.timers.enable({ apis: ["setTimeout", "setInterval", "Date"], now: 1_000_000 });
  t.after(() => mock.timers.reset());
  let effects = 0;
  const layouts = [];
  const listeners = {};
  const events = {};
  const node = () => {
    const style = {};
    const self = {
      style,
      dataset: {},
      hidden: false,
      width: 0,
      height: 0,
      classList: { add() {}, remove() {}, toggle() {} },
      addEventListener() {},
      append() {},
      replaceChildren() {},
      querySelector: () => null,
      getBoundingClientRect: () => {
        const [left, top, width, height] = ["left", "top", "width", "height"].map((k) => parseFloat(style[k]) || 0);
        return { left, top, width, height, bottom: top + height, right: left + width };
      },
    };
    const context = {
      drawImage() {},
      translate() {},
      transform() {},
      resetTransform() {},
      measureText: () => ({ width: 1 }),
      // A pet that fills the middle, down to the ground.
      getImageData: (_x, _y, width, height) => {
        const isFilled = (i) => Math.abs((i % width) - width / 2) < width / 5 && i / width > height / 3;
        const alpha = (_, i) => (i % 4 === 3 && isFilled(Math.floor(i / 4)) ? 255 : 0);
        return { data: Uint8ClampedArray.from({ length: 4 * width * height }, alpha) };
      },
      // Only what is around the pet comes from less than the pixels of a picture that was sent.
      putImageData: (image) => (effects += image.isSent ? 0 : 1),
    };
    return Object.assign(self, { getContext: () => context });
  };
  const elements = {};
  const document = {
    hidden: false,
    getElementById: (id) => (elements[id] ??= node()),
    createElement: node,
    addEventListener: (name, handler) => (events[name] = handler),
  };
  /** @type {Record<string, { matches: boolean, change: () => void }>} */
  const media = {};
  const matchMedia = (query) => {
    const found = { matches: query.includes("reduced-motion") && reduced, change() {} };
    media[query] = found;
    return Object.assign(found, { addEventListener: (_name, handler) => (found.change = handler) });
  };
  const window = {
    devicePixelRatio: 2,
    addEventListener() {},
    __TAURI__: {
      core: { invoke: async (name, args) => void (name === "layout" && layouts.push(args)) },
      event: { listen: async (name, handler) => ((listeners[name] = handler), () => {}) },
    },
  };
  class ImageData {
    constructor(data, width, height) {
      assert.equal(data.length, 4 * width * height);
      this.isSent = width === FRAME.width && height === FRAME.height;
    }
  }
  const performance = { now: () => Date.now() - 1_000_000 };
  const globals = { document, window, matchMedia, ImageData, performance };
  for (const [name, value] of Object.entries(globals)) {
    Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
  }
  // Motions without a reason would draw too.
  t.mock.method(Math, "random", () => 0.999);
  pages += 1;
  await import(`../ui/main.js?page=${pages}`);
  return {
    layouts,
    canvas: elements.canvas,
    pet: elements.pet,
    document,
    events,
    reduce: (matches) => {
      const setting = media["(prefers-reduced-motion: reduce)"];
      setting.matches = matches;
      setting.change();
    },
    send: (view) => listeners.view({ payload: { ...VIEW, ...view } }),
    pass: (time) => {
      const before = effects;
      for (let i = 0; i < time; i += 10) {
        mock.timers.tick(10);
      }
      return effects - before;
    },
    effects: () => effects,
  };
}

const rise = (level, burst) => ({ ...LEVEL, level, rose: true, burst });

test("the window, the canvas and what takes the mouse are the same with and without effects", async (t) => {
  const page = await open(t);
  const size = () => [page.canvas.width, page.canvas.height, { ...page.canvas.style }, { ...page.pet.style }];
  page.send({ form: null });
  assert.equal(page.layouts.length, 1);
  assert.equal(page.effects(), 0);
  const bare = size();
  page.send({ form: { ...FORM, glow: 3, aura: 3, particles: 3 } });
  assert.ok(page.pass(3000) > 0);
  assert.deepEqual(size(), bare);
  assert.equal(page.layouts.length, 1);
});

test("a glow is drawn once, and what moves only as often as it changes", async (t) => {
  const page = await open(t);
  page.send({ form: STILL });
  assert.equal(page.pass(5000), 0);
  assert.equal(page.effects(), 0);
  page.send({ form: FORM });
  assert.equal(page.effects(), 1);
  assert.equal(page.pass(5000), 0);
  page.send({ form: MOVES });
  const pictures = page.pass(5000);
  assert.ok(pictures >= 18 && pictures <= 21, `${pictures}`);
  // Nothing goes on while the window is not seen, and it goes on once it is.
  page.document.hidden = true;
  page.pass(500);
  assert.equal(page.pass(5000), 0);
  page.document.hidden = false;
  page.events.visibilitychange();
  assert.ok(page.pass(5000) >= 18);
  // Nor without a pet to surround.
  page.send({ form: MOVES, image: null });
  assert.equal(page.pass(5000), 0);
});

test("many views do not make what moves draw more often", async (t) => {
  const page = await open(t);
  for (let i = 0; i < 20; i++) {
    page.send({ form: MOVES });
    page.pass(10);
  }
  const pictures = page.pass(5000);
  assert.ok(pictures >= 18 && pictures <= 21, `${pictures}`);
});

test("a change of the setting for less motion counts at once", async (t) => {
  const page = await open(t);
  page.send({ form: MOVES });
  assert.ok(page.pass(1000) > 2);
  page.reduce(true);
  assert.equal(page.pass(5000), 0);
  page.reduce(false);
  assert.ok(page.pass(1000) > 2);
});

test("an answer that crosses a milestone brings a burst that plays", async (t) => {
  const page = await open(t);
  const quiet = [{ ...STATE, waiting: 1 }, { ...STATE, napping: true }];
  for (const [i, state] of quiet.entries()) {
    const before = { form: STILL, level: rise(9 + i, false) };
    page.send({ ...before, state });
    // As the stream sends them: the state, and then the level.
    page.send(before);
    page.send({ form: STILL, level: rise(10 + i, true) });
    assert.ok(page.pass(500) > 10, `${i}`);
    page.pass(3000);
  }
});

test("a burst plays once at a milestone, and neither at the start nor at another level", async (t) => {
  const page = await open(t);
  page.send({ form: STILL, level: rise(5, true) });
  assert.equal(page.pass(3000), 0);
  page.send({ form: STILL, level: rise(6, false) });
  assert.equal(page.pass(3000), 0);
  page.send({ form: STILL, level: rise(10, true) });
  assert.ok(page.pass(2000) > 20);
  // The same level comes with each view.
  page.send({ form: STILL, level: rise(10, true) });
  assert.equal(page.pass(3000), 0);
});

test("the next level does not end a burst, and a session that waits does for good", async (t) => {
  const page = await open(t);
  page.send({ form: STILL });
  page.send({ form: STILL, level: rise(10, true) });
  page.pass(300);
  page.send({ form: STILL, level: { ...LEVEL, level: 10 } });
  assert.ok(page.pass(300) > 5);
  page.send({ form: STILL, level: rise(11, false) });
  assert.ok(page.pass(300) > 5);

  page.send({ form: STILL, level: rise(20, true) });
  assert.ok(page.pass(300) > 5);
  page.send({ form: STILL, level: rise(20, true), state: { ...STATE, waiting: 1 } });
  assert.equal(page.pass(200), 0);
  page.send({ form: STILL, level: rise(20, true) });
  assert.equal(page.pass(3000), 0);
});

test("with less motion nothing around the pet moves", async (t) => {
  const page = await open(t, { reduced: true });
  page.send({ form: MOVES });
  assert.equal(page.effects(), 1);
  assert.equal(page.pass(5000), 0);
  // One picture for the flash, and one when it is over.
  const before = page.effects();
  page.send({ form: MOVES, level: rise(20, true) });
  assert.equal(page.effects() - before, 1);
  assert.equal(page.pass(1400), 0);
  assert.equal(page.pass(200), 1);
  assert.equal(page.pass(5000), 0);
});
