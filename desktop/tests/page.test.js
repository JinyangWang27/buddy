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
const LEVEL = { level: 9, xp: 1, level_xp: 0, next_level_xp: 2, rose: false };
const VIEW = {
  generation: 1,
  phase: "live",
  reason: null,
  image: FRAME,
  name: null,
  level: LEVEL,
  news: null,
  form: null,
  ready: false,
  inset: { left: 0, top: 0, right: 0 },
  evolved: null,
  look: 1,
  hidden: false,
  state: STATE,
  line: null,
  sides: { across: "middle", bubble: "above", line: "below" },
  canvas: null,
  dragging: false,
  size: 96,
  room: null,
};

/** How wide each letter is here, and the widest line of the bubble. */
const LETTER = 6;
const WIDEST = 244;

let pages = 0;

/** Loads the page anew. `send` gives it a view, `pass` lets time go by, and `effects` counts the pictures so
 * far that are around the pet: those with effects, and the star. */
async function open(t, { reduced = false } = {}) {
  mock.timers.enable({ apis: ["setTimeout", "setInterval", "Date"], now: 1_000_000 });
  t.after(() => mock.timers.reset());
  let effects = 0;
  /** The first byte of the picture that was drawn last, of those that were sent. */
  let drawn = null;
  const layouts = [];
  const holds = [];
  const listeners = {};
  const events = {};
  const mouse = {};
  const calls = [];
  /** Where pictures were drawn to: left, top, width and height. */
  const places = [];
  const node = () => {
    const style = {};
    const self = {
      style,
      dataset: {},
      hidden: false,
      width: 0,
      height: 0,
      classList: { add() {}, remove() {}, toggle() {} },
      addEventListener: (name, handler) => (self[name] = handler),
      children: [],
      append: (child) => void self.children.push(child),
      replaceChildren: () => void (self.children = []),
      querySelector: () => null,
      getBoundingClientRect: () => {
        const [left, top, width, height] = ["left", "top", "width", "height"].map((k) => parseFloat(style[k]) || 0);
        return { left, top, width, height, bottom: top + height, right: left + width };
      },
    };
    const context = {
      drawImage: (picture, ...to) => {
        drawn = picture.sent ?? drawn;
        if (to.length === 4) {
          places.push(to);
        }
      },
      translate() {},
      transform() {},
      resetTransform() {},
      measureText: (text) => ({ width: LETTER * text.length }),
      // A pet that fills the middle, down to the lower edge.
      getImageData: (_x, _y, width, height) => {
        const isFilled = (i) => Math.abs((i % width) - width / 2) < width / 5 && i / width > height / 3;
        const alpha = (_, i) => (i % 4 === 3 && isFilled(Math.floor(i / 4)) ? 255 : 0);
        return { data: Uint8ClampedArray.from({ length: 4 * width * height }, alpha) };
      },
      // Only what is around the pet comes from less than the pixels of a picture that was sent.
      putImageData: (image) => (image.isSent ? (self.sent = image.data[0]) : (effects += 1)),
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
    addEventListener: (name, handler) => (mouse[name] = handler),
    __TAURI__: {
      core: {
        invoke: async (name, args) => {
          calls.push(name);
          ({ layout: layouts, hold: holds })[name]?.push(args);
        },
      },
      event: { listen: async (name, handler) => ((listeners[name] = handler), () => {}) },
    },
  };
  class ImageData {
    constructor(data, width, height) {
      assert.equal(data.length, 4 * width * height);
      this.data = data;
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
    holds,
    canvas: elements.canvas,
    pet: elements.pet,
    root: elements.root,
    star: elements.star,
    badge: elements.badge,
    rise: elements.rise,
    mouse,
    calls,
    document,
    events,
    reduce: (matches) => {
      const setting = media["(prefers-reduced-motion: reduce)"];
      setting.matches = matches;
      setting.change();
    },
    send: (view) => listeners.view({ payload: { ...VIEW, ...view } }),
    /** The answer of a click. */
    answer: (outcome) => listeners.opened({ payload: { notes: [], note: null, xp: 0, ...outcome } }),
    again: (evolution) => listeners.again({ payload: evolution }),
    drawn: () => drawn,
    places,
    told: () => (elements.rise.hidden ? null : elements.rise.textContent),
    hover: (isOver) => listeners.hover({ payload: isOver }),
    /** The bubble from top to bottom, or null while there is none. */
    bubble: () => (elements.bubble.hidden ? null : elements.bubble.children.map((row) => row.textContent ?? row)),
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

const rise = (level) => ({ ...LEVEL, level, rose: true });
const evolved = (number, burst = true, milestone = `Evolution ${number}`) => ({ number, milestone, burst });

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

test("the canvas goes on below the feet, and the pet keeps its box and its whole pixels", async (t) => {
  const page = await open(t);
  // A species, and a picture of 12 by 13, which is smooth.
  const pixels = Buffer.alloc(12 * 13 * 4, 255).toString("base64");
  const smooth = { ...FRAME, width: 12, height: 13, pixels, sharp: false };
  for (const image of [FRAME, smooth]) {
    for (const size of [64, 77, 96, 128]) {
      for (const ratio of [1, 1.25, 1.5, 2, 3]) {
        globalThis.window.devicePixelRatio = ratio;
        page.send({ form: FORM, image, size });
        const place = `${image.width} at ${size}, ${ratio}`;
        const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-6, `${place}: ${a} ${b}`);
        const css = (node, key) => parseFloat(node.style[key]) * ratio;
        const [high, unit] = [css(page.pet, "height"), css(page.pet, "height") / 16];
        // The canvas is shown pixel by pixel, and ends two units below the box of the pet, rounded up.
        near(css(page.canvas, "height"), page.canvas.height);
        near(css(page.canvas, "top") + page.canvas.height, high + Math.ceil(2 * unit));
        assert.equal(page.layouts.at(-1).layout.pet.height, high / ratio, place);
        // The pet is read into cells, and the effects are drawn from them at the same place.
        const [[, into, , rows], [, from, , drawn]] = page.places.slice(-2);
        const ground = -css(page.canvas, "top") + high;
        const cell = unit / (image.sharp ? 1 : 4);
        // The feet are at the end of a cell, with two units of cells below.
        const feet = into + (ground / page.canvas.height) * rows;
        near(feet, Math.round(feet));
        near(from + feet * cell, ground);
        near(from + drawn, ground + 2 * unit);
        if (image.sharp) {
          near(cell, Math.round(cell));
        }
      }
    }
  }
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

test("each evolution plays its burst once, also while a session waits, in a nap and after a new stream", async (t) => {
  const page = await open(t);
  // One that was there before the page is none to play.
  page.send({ form: FORM, evolved: evolved(1) });
  assert.equal(page.pass(3000), 0);
  const states = [STATE, { ...STATE, waiting: 1 }, { ...STATE, napping: true }];
  for (const [i, state] of states.entries()) {
    page.send({ form: FORM, evolved: evolved(1 + i), state });
    const after = { form: FORM, evolved: evolved(2 + i), state };
    page.send(after);
    assert.ok(page.pass(1400) > 30, `${i}`);
    // The same one comes with each view.
    page.pass(200);
    page.send(after);
    assert.equal(page.pass(3000), 0, `${i}`);
  }
  page.send({ generation: 2, form: FORM });
  page.send({ generation: 2, form: FORM, evolved: evolved(5) });
  assert.ok(page.pass(1400) > 30);
});

test("the burst plays around a chosen form that has no effects of its own", async (t) => {
  const page = await open(t);
  page.send({ form: STILL });
  page.send({ form: STILL, evolved: evolved(1, true, "First Ascension") });
  assert.ok(page.pass(1400) > 30);
  assert.equal(page.rise.textContent, "First Ascension");
  // Then the pet is as it was.
  page.pass(200);
  assert.equal(page.pass(3000), 0);
});

test("another evolution starts a new burst in the place of the one that plays", async (t) => {
  const page = await open(t);
  page.send({ form: FORM });
  page.send({ form: FORM, evolved: evolved(1) });
  page.pass(1000);
  page.send({ form: FORM, evolved: evolved(2) });
  page.pass(1000);
  // The first one would be over by now.
  assert.ok(page.pass(400) > 8);
  page.pass(200);
  assert.equal(page.pass(3000), 0);
});

test("a level that crosses a milestone shows its text and the star, and plays no burst", async (t) => {
  const page = await open(t);
  page.send({ form: STILL });
  page.send({ form: STILL, level: rise(10), news: "Evolution ready", ready: true });
  // The star is the only picture, and it is drawn once.
  assert.equal(page.effects(), 1);
  assert.equal(page.pass(3000), 0);
  assert.equal(page.star.hidden, false);
  assert.equal(page.rise.textContent, "Level 10 · Evolution ready");
});

test("a new level, a session that starts to wait and the effects turned off do not end a burst", async (t) => {
  const page = await open(t);
  page.send({ form: FORM });
  const all = { form: FORM, evolved: evolved(1) };
  page.send(all);
  page.pass(300);
  page.send({ ...all, level: rise(11) });
  assert.ok(page.pass(300) > 5);
  page.send({ ...all, level: rise(11), state: { ...STATE, waiting: 2 } });
  // The number shows at once.
  assert.deepEqual([page.badge.hidden, page.badge.textContent], [false, "2"]);
  assert.ok(page.pass(300) > 5);
  page.send({ ...all, form: STILL });
  assert.ok(page.pass(300) > 5);
  // The end of the stream does, for good.
  page.send({ ...all, phase: "stale" });
  assert.equal(page.pass(100), 0);
  page.send(all);
  assert.equal(page.pass(1000), 0);
});

test("an evolution is named for ten seconds, with and without its burst", async (t) => {
  const page = await open(t);
  const told = () => (page.rise.hidden ? null : page.rise.textContent);
  page.send({ form: STILL });
  assert.equal(told(), null);
  page.send({ form: STILL, evolved: evolved(1, false, "First Ascension") });
  // The effects are off.
  assert.equal(page.effects(), 0);
  assert.equal(page.pass(9900), 0);
  assert.equal(told(), "First Ascension");
  page.pass(200);
  assert.equal(told(), null);
  // It comes after a drag, with its burst. With less motion that is one picture that goes again, and the drag itself
  // draws nothing.
  page.reduce(true);
  page.send({ form: FORM });
  const next = { form: FORM, evolved: evolved(2, true, "Second Ascension") };
  page.send({ ...next, dragging: true });
  assert.equal(page.pass(3000), 0);
  assert.equal(told(), null);
  page.send(next);
  assert.equal(page.pass(1400), 0);
  assert.equal(page.pass(200), 1);
  assert.equal(told(), "Second Ascension");
  page.pass(10000);
  // Its form is gone when the pet is dropped. Once it is back, nothing is made up for.
  const late = { form: FORM, evolved: evolved(3) };
  page.send({ ...late, dragging: true });
  page.send({ form: FORM, dragging: true });
  page.send({ form: FORM });
  page.pass(1000);
  page.send(late);
  assert.equal(page.pass(3000), 0);
  assert.equal(told(), null);
});

test("an evolution during a drag has no burst at the drop if the effects were turned off meanwhile", async (t) => {
  const page = await open(t);
  page.send({ form: FORM });
  const next = { form: FORM, evolved: evolved(1, true, "First Ascension") };
  page.send({ ...next, dragging: true });
  const off = { form: STILL, evolved: evolved(1, false, "First Ascension") };
  page.send({ ...off, dragging: true });
  const before = page.effects();
  page.send(off);
  assert.equal(page.pass(3000), 0);
  assert.equal(page.effects(), before);
  assert.deepEqual([page.rise.hidden, page.rise.textContent], [false, "First Ascension"]);
  // Turned on again, they bring no burst that is over.
  page.send(next);
  assert.equal(page.pass(3000), 0);
});

test("the star is drawn anew for another scale of the display", async (t) => {
  const page = await open(t);
  page.send({ form: STILL, ready: true });
  const [side, drawn] = [page.star.width, page.effects()];
  globalThis.window.devicePixelRatio = 1.25;
  page.send({ form: STILL, ready: true });
  assert.equal(page.effects(), drawn + 1);
  assert.notEqual(page.star.width, side);
  // 34 physical pixels.
  assert.equal(page.star.style.width, "27.2px");
});

test("the star is drawn once for its colors, and neither the window nor the mouse knows of it", async (t) => {
  const page = await open(t);
  page.send({ form: STILL });
  assert.equal(page.star.hidden, true);
  assert.equal(page.layouts.length, 1);
  // Without a glow, as with the effects off.
  page.send({ form: STILL, ready: true });
  assert.equal(page.star.hidden, false);
  assert.equal(page.effects(), 1);
  const placed = { ...page.star.style };
  for (let i = 0; i < 20; i++) {
    page.send({ form: STILL, ready: true, state: { ...STATE, napping: i % 2 === 0 } });
    page.pass(500);
  }
  assert.equal(page.effects(), 1);
  assert.deepEqual(page.star.style, placed);
  assert.equal(page.layouts.length, 1);
  // It stays beside a gray pet, and goes with the last evolution and with the pet.
  page.send({ form: STILL, ready: true, phase: "stale" });
  assert.equal(page.star.hidden, false);
  page.send({ form: STILL, ready: true, image: null });
  assert.equal(page.star.hidden, true);
  page.send({ form: STILL });
  assert.equal(page.star.hidden, true);
  // Another pet has other colors.
  const colors = [
    [58, 134, 246],
    [58, 134, 246],
  ];
  page.send({ form: { ...STILL, colors }, ready: true });
  assert.equal(page.effects(), 2);
  // A smaller pet has a smaller one.
  page.send({ form: { ...STILL, colors }, ready: true, size: 64 });
  assert.equal(page.effects(), 3);
  assert.ok(parseFloat(page.star.style.width) < parseFloat(placed.width));
});

/** How far the marks move in beside the infant, the evolved and the ascended look of each species. The core gets the
 * same from the real stream, see `core/tests/frames.rs`. */
const INSETS = {
  sprout: [[3, 3, 3], [0, 0, 0], [0, 0, 0]],
  ripple: [[3, 6, 3], [0, 0, 0], [0, 0, 0]],
  ember: [[3, 6, 3], [1, 0, 1], [0, 0, 0]],
  glint: [[2, 5, 2], [0, 1, 0], [0, 0, 0]],
  pebble: [[2, 8, 2], [0, 1, 0], [0, 0, 0]],
  dragon: [[0, 5, 3], [0, 0, 0], [0, 0, 0]],
};

test("the star and the number stand beside an infant, and about where they were beside the other looks", async (t) => {
  const page = await open(t);
  const waits = { ...STATE, waiting: 128 };
  const moved = (node) => node.style.translate.split(" ").map(parseFloat);
  for (const size of [64, 96, 128]) {
    for (const ratio of [1, 1.25, 1.5, 1.75, 2, 2.5, 3]) {
      globalThis.window.devicePixelRatio = ratio;
      // The window, and all that the page tells about it but where the number is.
      const outer = () => JSON.stringify({ ...page.layouts.at(-1).layout, rects: null });
      page.send({ form: STILL, ready: true, state: waits, size });
      const usual = outer();
      const width = parseFloat(page.pet.style.width);
      const pixel = width / FRAME.width;
      const star = parseFloat(page.star.style.width);
      const [x, y] = [parseFloat(page.star.style.left), parseFloat(page.star.style.top)];
      for (const [species, looks] of Object.entries(INSETS)) {
        for (const [i, [left, top, right]] of looks.entries()) {
          const place = `${species} ${i} at ${size}, ${ratio}`;
          page.send({ form: STILL, ready: true, state: waits, size, inset: { left, top, right } });
          const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${place}: ${a} ${b}`);
          const [across, down] = moved(page.star);
          const [back, under] = moved(page.badge);
          // As far from the corners of what is drawn as from those of a usual look.
          near(across, left * pixel);
          near(back, -right * pixel);
          near(down, top * pixel);
          near(under, down);
          for (const length of [across, back, down]) {
            near(length * ratio, Math.round(length * ratio));
          }
          if (i > 0) {
            assert.ok(Math.max(across, -back, down) <= pixel + 1e-9, place);
          }
          // Three digits are 32 wide, 10 of it beyond the picture, see `style.css`.
          const number = { left: width + 10 - 32 + back, bottom: -6 + 18 + under };
          assert.ok(x + star + across < number.left, `${place}: ${x + star + across} ${number.left}`);
          // Both end above the feet, so they are clear of the line, and none is higher or farther out than before.
          assert.ok(Math.max(y + star + down, number.bottom) < size, place);
          assert.ok(across >= 0 && back <= 0 && down >= 0, place);
          assert.equal(outer(), usual, place);
        }
      }
    }
  }
});

test("another look moves the marks once and draws nothing anew", async (t) => {
  const page = await open(t);
  const inset = { left: 3, top: 6, right: 3 };
  page.send({ form: STILL, ready: true, inset });
  const drawn = page.effects();
  const place = page.star.style.translate;
  assert.equal(place, "18px 36px");
  // Not by what the pet does.
  page.send({ form: STILL, ready: true, inset, state: { ...STATE, waiting: 1 } });
  page.pass(5000);
  assert.equal(page.star.style.translate, place);
  page.send({ form: STILL, ready: true });
  assert.equal(page.star.style.translate, "0px 0px");
  assert.equal(page.badge.style.translate, "0px 0px");
  assert.equal(page.effects(), drawn);
  // Also in a drag, in which its picture changes too.
  page.send({ form: STILL, ready: true, inset, dragging: true });
  assert.equal(page.star.style.translate, place);
  assert.equal(page.badge.style.translate, "-18px 36px");
  // Without a picture, there is nothing to stand beside.
  page.send({ form: STILL, ready: true, inset, image: null });
  assert.deepEqual([page.star.style.translate, page.badge.style.translate], ["", ""]);
});

test("a click on the pet opens a bottle, also while an evolution is ready", async (t) => {
  const page = await open(t);
  page.send({ form: STILL, ready: true });
  const at = { button: 0, detail: 1, screenX: 5, screenY: 5, clientX: 5, clientY: 5 };
  page.root.mousedown(at);
  page.mouse.mouseup(at);
  assert.deepEqual(page.calls.filter((name) => !["ready", "layout"].includes(name)), ["hold", "open", "release"]);
});

test("the page says where the pet was pressed at once, and then only that it is dragged", async (t) => {
  const page = await open(t);
  page.send({});
  const at = (x, y) => ({ button: 0, buttons: 1, detail: 1, screenX: 100 + x, screenY: 200 + y, clientX: x, clientY: y });
  page.root.mousedown(at(50, 60));
  assert.deepEqual(page.holds, [{ press: [50, 60], ratio: 2 }]);
  // A hand that shakes is no drag yet.
  page.mouse.mousemove(at(52, 61));
  page.mouse.mousemove(at(90, 20));
  page.mouse.mousemove(at(140, 10));
  page.mouse.mouseup(at(140, 10));
  const told = page.calls.filter((name) => !["ready", "layout"].includes(name));
  assert.deepEqual(told, ["hold", "dragging", "release"]);
  assert.equal(page.holds.length, 1);
});

test("with less motion nothing around the pet moves", async (t) => {
  const page = await open(t, { reduced: true });
  page.send({ form: MOVES });
  assert.equal(page.effects(), 1);
  assert.equal(page.pass(5000), 0);
  // One picture for the flash, and one when it is over.
  const before = page.effects();
  page.send({ form: MOVES, evolved: evolved(1) });
  assert.equal(page.effects() - before, 1);
  assert.equal(page.pass(1400), 0);
  assert.equal(page.pass(200), 1);
  assert.equal(page.pass(5000), 0);
});

const LINES = ["claude · web · login — finished · 2m ago", "web"];

test("a click shows the note below the text of the bottle and above what is said about the jump", async (t) => {
  const page = await open(t);
  page.send({});
  page.answer({ lines: LINES, notes: ["check the lock file"], note: "On another device" });
  assert.deepEqual(page.bubble(), [LINES[0], "note: check the lock file", "On another device"]);
  // Without a note, there is only what there was before.
  page.answer({ lines: LINES, note: "On another device" });
  assert.deepEqual(page.bubble(), [LINES[0], "On another device"]);
  page.answer({ lines: LINES });
  assert.deepEqual(page.bubble(), [LINES[0]]);
  page.pass(9000);
  assert.equal(page.bubble(), null);
});

test("a long note and several take the one line that a short one takes", async (t) => {
  const page = await open(t);
  page.send({});
  const long = `${"long ".repeat(23)}end…`;
  for (const [notes, start, end] of [
    [["short"], "note: short", "short"],
    [[long], "note: long long", "…"],
    [["x".repeat(120)], "note: xxx", "x…"],
    [["short", long, long], "note: short", "short · +2 more"],
    [[long, "a", "b", "c", "d"], "note: long long", "… · +4 more"],
  ]) {
    page.answer({ lines: LINES, notes });
    const rows = page.bubble();
    assert.equal(rows.length, 2);
    assert.ok(rows[1].startsWith(start) && rows[1].endsWith(end), rows[1]);
    assert.ok(LETTER * rows[1].length <= WIDEST, rows[1]);
  }
});

test("pointing at the pet shows no notes", async (t) => {
  const page = await open(t);
  const bottle = { urgent: true, id: null, here: true, at: 1, lines: LINES, notes: ["check the lock file"] };
  page.send({ state: { ...STATE, waiting: 1, bottles: [bottle] } });
  page.hover(true);
  assert.deepEqual(page.bubble(), [LINES[0], "1 working"]);
});

/** A species whose pixels all have this value. */
const frame = (value) => ({ ...FRAME, pixels: Buffer.alloc(20 * 16 * 4, value).toString("base64") });
const NONE = { left: 0, top: 0, right: 0 };
/** An evolution to play again, from the picture 10 to the picture 20. */
const again = (more = {}) => ({
  milestone: "Evolution",
  burst: true,
  before: { image: frame(10), form: STILL, inset: { left: 3, top: 6, right: 3 } },
  after: { image: frame(20), form: FORM, inset: NONE },
  ...more,
});
/** The live pet, which has come farther. */
const LIVE = { image: frame(200), form: FORM, ready: true };
/** What can be seen of the pet and its marks. */
const seen = (page) => ({
  drawn: page.drawn(),
  told: page.told(),
  pet: { ...page.pet.style },
  star: { ...page.star.style, hidden: page.star.hidden, side: page.star.width },
  badge: { ...page.badge.style, hidden: page.badge.hidden, text: page.badge.textContent },
});

test("played again, there is the look before, the burst, the look after and the name, and then the pet as it was", async (t) => {
  const page = await open(t);
  page.send(LIVE);
  const [before, layouts] = [seen(page), page.layouts.length];
  assert.equal(before.drawn, 200);
  page.again(again());
  assert.deepEqual([page.drawn(), page.told()], [10, null]);
  // The marks stand beside it.
  assert.equal(page.star.style.translate, "18px 36px");
  // No burst yet, and the frames of the stream change nothing.
  assert.equal(page.pass(500), 0);
  page.send({ ...LIVE, image: frame(201) });
  assert.equal(page.drawn(), 10);
  page.pass(520);
  assert.deepEqual([page.drawn(), page.told()], [20, "Evolution"]);
  assert.equal(page.star.style.translate, "0px 0px");
  assert.ok(page.pass(1400) > 30);
  page.pass(200);
  page.send(LIVE);
  assert.equal(page.pass(8000), 0);
  assert.deepEqual([page.drawn(), page.told()], [20, "Evolution"]);
  // Also if the stream has nothing to say, as beside a pet of the user's own at rest.
  page.pass(500);
  assert.deepEqual(seen(page), before);
  assert.equal(page.pass(5000), 0);
  // The window knows only of the text above the pet, which has come and gone.
  assert.deepEqual(page.layouts.at(-1), page.layouts[layouts - 1]);
  assert.ok(!page.calls.includes("open"));
});

test("played again with the effects off, it has the name alone, and with less motion a still flash", async (t) => {
  const page = await open(t);
  page.send({ ...LIVE, form: STILL, ready: false });
  page.again(again({ burst: false, after: { image: frame(20), form: STILL, inset: NONE } }));
  assert.equal(page.pass(5000), 0);
  assert.deepEqual([page.drawn(), page.told(), page.effects()], [20, "Evolution", 0]);
  page.pass(7000);
  page.reduce(true);
  page.again(again());
  assert.equal(page.pass(1020), 1);
  assert.equal(page.pass(1400), 0);
  assert.equal(page.pass(200), 1);
  assert.equal(page.pass(5000), 0);
});

test("played again while a session waits, it plays all the same and the number shows at once", async (t) => {
  const page = await open(t);
  page.send(LIVE);
  page.again(again());
  page.pass(1100);
  page.send({ ...LIVE, state: { ...STATE, waiting: 2 } });
  assert.deepEqual([page.badge.hidden, page.badge.textContent], [false, "2"]);
  assert.ok(page.pass(1000) > 20);
  assert.deepEqual([page.drawn(), page.told()], [20, "Evolution"]);
});

test("a second one that is played again begins anew in the place of the first", async (t) => {
  const page = await open(t);
  page.send(LIVE);
  page.again(again());
  page.pass(1500);
  assert.equal(page.told(), "Evolution");
  page.again(again({ milestone: "Awakening", before: { image: frame(20), form: FORM, inset: NONE } }));
  assert.equal(page.told(), null);
  const burst = page.effects();
  page.pass(900);
  // The burst of the first one is over.
  assert.equal(page.effects(), burst);
  page.pass(200);
  assert.equal(page.told(), "Awakening");
  // The end of the first one does not end it.
  page.pass(9800);
  assert.equal(page.told(), "Awakening");
  page.pass(200);
  assert.deepEqual([page.drawn(), page.told()], [200, null]);
});

test("an evolution of the user's own takes the place of one that is played again", async (t) => {
  for (const [wait, isDragged] of [[500, false], [1500, false], [1500, true]]) {
    const page = await open(t);
    page.send(LIVE);
    page.again(again());
    page.pass(wait);
    const next = { ...LIVE, image: frame(210), look: 2, evolved: evolved(1, true, "Awakening") };
    if (isDragged) {
      // It waits for the drop, as always.
      page.send({ ...next, dragging: true });
      assert.equal(page.drawn(), 210);
      // The pet dangles, which draws its glow too, and less often than a burst.
      assert.ok(page.pass(500) < 12);
    }
    page.send(next);
    assert.deepEqual([page.drawn(), page.told()], [210, "Awakening"]);
    assert.ok(page.pass(1400) > 30);
    page.pass(8000);
    assert.equal(page.told(), "Awakening");
    page.pass(1000);
    assert.deepEqual([page.drawn(), page.told()], [210, null]);
    mock.timers.reset();
  }
});

test("another look, a pet that is hidden or gray and a new stream end what is played again for good", async (t) => {
  for (const change of [{ look: 2 }, { hidden: true }, { phase: "stale" }, { generation: 2 }]) {
    for (const wait of [500, 1500]) {
      const page = await open(t);
      page.send(LIVE);
      page.again(again());
      page.pass(wait);
      page.send({ ...LIVE, ...change });
      const place = `${JSON.stringify(change)} ${wait}`;
      assert.deepEqual([page.drawn(), page.told()], [200, null], place);
      // The burst does not go on. A timer may still draw the pet once.
      assert.ok(page.pass(1000) <= 1, place);
      page.send({ ...LIVE, generation: 2 });
      assert.ok(page.pass(12000) <= 1, place);
      assert.deepEqual([page.drawn(), page.told()], [200, null], place);
      mock.timers.reset();
    }
  }
});

test("nothing is played again beside a pet that nobody sees", async (t) => {
  const page = await open(t);
  page.again(again());
  for (const view of [{ hidden: true }, { phase: "stale" }, { phase: "starting" }, { image: null }]) {
    page.send({ ...LIVE, ...view });
    const before = page.drawn();
    page.again(again());
    page.pass(1500);
    assert.deepEqual([page.drawn(), page.told()], [before, null]);
  }
});

test("a drag leaves alone what is played again, and its name comes at the drop", async (t) => {
  const page = await open(t);
  page.send(LIVE);
  page.again(again());
  page.pass(500);
  page.send({ ...LIVE, dragging: true });
  assert.equal(page.drawn(), 10);
  page.pass(1000);
  assert.deepEqual([page.drawn(), page.told()], [20, null]);
  page.send(LIVE);
  assert.equal(page.told(), "Evolution");
  // One that is over at the drop leaves nothing.
  page.send({ ...LIVE, dragging: true });
  page.pass(12000);
  assert.equal(page.drawn(), 200);
  page.send(LIVE);
  assert.deepEqual([page.drawn(), page.told()], [200, null]);
});

test("a new level is told over the name of one that is played again, and goes on after it", async (t) => {
  const page = await open(t);
  page.send(LIVE);
  page.again(again());
  page.pass(5000);
  page.send({ ...LIVE, level: rise(10) });
  assert.deepEqual([page.drawn(), page.told()], [20, "Level 10"]);
  page.pass(7000);
  assert.deepEqual([page.drawn(), page.told()], [200, "Level 10"]);
  page.pass(4000);
  assert.equal(page.told(), null);
  // Also one that comes during the look before, which has no name yet.
  page.again(again());
  page.pass(500);
  page.send({ ...LIVE, level: rise(11), news: "New size" });
  assert.deepEqual([page.drawn(), page.told()], [10, "Level 11 · New size"]);
  page.pass(1000);
  assert.deepEqual([page.drawn(), page.told()], [20, "Level 11 · New size"]);
  page.pass(8400);
  assert.equal(page.told(), "Level 11 · New size");
  page.pass(2000);
  assert.deepEqual([page.drawn(), page.told()], [200, null]);
  // One that was told before gives way.
  page.send({ ...LIVE, level: rise(12) });
  page.again(again());
  assert.equal(page.told(), null);
});
