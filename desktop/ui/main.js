// @ts-check
// The page of the pet. It draws what the backend sends and keeps nothing else but the pictures of the current
// stream. After a reload it asks for everything again with `ready`.

/** @typedef {import("./types").View} View */
/** @typedef {import("./types").Picture} Picture */
/** @typedef {import("./types").Outcome} Outcome */
/** @typedef {import("./types").Rect} Rect */

const tauri = window.__TAURI__;
const invoke = tauri.core.invoke;
const listen = tauri.event.listen;

/** How far a press may move before it is a drag, in CSS pixels. */
const DRAG = 4;
/** How long the answer of a click and a level up stay. */
const OPENED_FOR = 8000;
const RISE_FOR = 10000;
/** Most bottles in the bubble, and its widest line. */
const MOST_BOTTLES = 5;
const WIDEST = 244;

const element = (/** @type {string} */ id) => /** @type {HTMLElement} */ (document.getElementById(id));
const root = element("root");
const bubble = element("bubble");
const rise = element("rise");
const pet = element("pet");
const badge = element("badge");
const line = element("line");
const canvas = /** @type {HTMLCanvasElement} */ (element("canvas"));
const measure = /** @type {CanvasRenderingContext2D} */ (document.createElement("canvas").getContext("2d"));
measure.font = "12px system-ui, -apple-system, sans-serif";

/** @type {View | null} */
let view = null;
let generation = -1;
/** @type {Map<number, HTMLCanvasElement>} */
let pictures = new Map();
let hovering = false;
/** @type {{ outcome: Outcome, until: number } | null} */
let opened = null;
let risenUntil = 0;
let lastLevel = 0;
let lastWaiting = 0;
let lastLayout = "";

/** Decodes Base64 RGBA into a canvas of its own size. */
function decode(/** @type {number} */ width, /** @type {number} */ height, /** @type {string} */ pixels) {
  const bytes = Uint8ClampedArray.from(atob(pixels), (c) => c.charCodeAt(0));
  const image = document.createElement("canvas");
  image.width = width;
  image.height = height;
  const context = /** @type {CanvasRenderingContext2D} */ (image.getContext("2d"));
  context.putImageData(new ImageData(bytes, width, height), 0, 0);
  return image;
}

/** A new stream starts empty: its pictures are numbered anew. */
function follow(/** @type {number} */ next) {
  if (next !== generation) {
    generation = next;
    pictures = new Map();
  }
}

/** The longest of the lines, from complete to shortest, that fits. */
function fitting(/** @type {string[]} */ lines) {
  return lines.find((text) => measure.measureText(text).width <= WIDEST) ?? lines[lines.length - 1] ?? "";
}

function draw() {
  if (!view) {
    return;
  }
  const image = view.image;
  /** @type {HTMLCanvasElement | undefined} */
  let source;
  let sharp = true;
  if (image?.kind === "frame") {
    source = decode(image.width, image.height, image.pixels);
    sharp = image.sharp;
  } else if (image?.kind === "picture") {
    source = pictures.get(image.id);
    sharp = false;
  }
  const ratio = window.devicePixelRatio || 1;
  if (!source) {
    canvas.hidden = true;
    return;
  }
  canvas.hidden = false;
  let width, height;
  if (sharp) {
    // Whole physical pixels per pixel of the pet, so that each stays square at any scale.
    const k = Math.max(1, Math.round((view.size * ratio) / source.height));
    width = source.width * k;
    height = source.height * k;
  } else {
    height = Math.round(view.size * ratio);
    width = Math.round((height * source.width) / source.height);
  }
  // The canvas is never emptied before it is drawn, not even by setting its size again. WebKitGTK can show it empty
  // in between, and the pet blinks.
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
  }
  canvas.style.width = `${width / ratio}px`;
  canvas.style.height = `${height / ratio}px`;
  const context = /** @type {CanvasRenderingContext2D} */ (canvas.getContext("2d"));
  context.imageSmoothingEnabled = !sharp;
  // The new picture takes the place of the whole old one.
  context.globalCompositeOperation = "copy";
  context.drawImage(source, 0, 0, width, height);
}

/** The line beside the pet: what is wrong with the stream, else the one from the backend. */
function lineText() {
  if (!view) {
    return null;
  }
  if (view.phase === "live" || (hovering && view.image)) {
    return view.line;
  }
  if (view.phase === "starting") {
    return "Starting…";
  }
  // Without a pet to point at, the reason itself.
  return view.image ? "Out of date" : (view.reason ?? "Out of date");
}

/** The text of the bubble: the answer of a click for a while, else the bottles while the cursor is over the pet. */
function bubbleText() {
  if (!view) {
    return null;
  }
  const now = Date.now();
  if (opened && opened.until > now) {
    const text = opened.outcome.lines.length ? fitting(opened.outcome.lines) : "";
    return { text, note: opened.outcome.note };
  }
  if (!hovering) {
    return null;
  }
  if (view.phase === "stale") {
    return { text: "", note: `Out of date: ${view.reason ?? "the stream ended"}` };
  }
  const state = view.state;
  if (!state || view.phase === "starting") {
    return { text: "", note: "Starting…" };
  }
  const lines = state.bottles.slice(0, MOST_BOTTLES).map((bottle) => fitting(bottle.lines));
  if (state.bottles.length > MOST_BOTTLES) {
    lines.push(`and ${state.bottles.length - MOST_BOTTLES} more`);
  }
  const notes = [];
  // Every bottle is opened, and their sessions still wait.
  if (!lines.length && state.waiting > 0) {
    notes.push(`${state.waiting} waiting`);
  }
  if (state.working > 0) {
    notes.push(`${state.working} working`);
  }
  if (state.incomplete) {
    notes.push("some logs unread");
  }
  if (!lines.length && !notes.length) {
    notes.push("Nobody waits for you");
  }
  return { text: lines.join("\n"), note: notes.join(" · ") || null };
}

function render() {
  if (!view) {
    return;
  }
  const isStale = view.phase !== "live";
  pet.classList.toggle("stale", isStale);
  draw();
  if (view.dragging) {
    return;
  }

  // The badge counts sessions that wait, else unopened bottles. A stream that is out of date shows no count.
  const state = view.state;
  const waiting = state?.waiting ?? 0;
  const bottles = state?.bottles.length ?? 0;
  badge.hidden = isStale || (!waiting && !bottles);
  badge.textContent = String(waiting || bottles);
  badge.classList.toggle("review", !waiting);
  if (!isStale && waiting > 0 && lastWaiting === 0) {
    // Someone starts to wait: a jump, and no sound or notification.
    /** @type {[HTMLElement, string][]} */
    const animations = [
      [canvas, "bounce"],
      [badge, "pulse"],
    ];
    for (const [node, name] of animations) {
      node.classList.remove(name);
      // Starts the animation again.
      void node.offsetWidth;
      node.classList.add(name);
    }
  }
  lastWaiting = isStale ? lastWaiting : waiting;

  const level = view.level;
  if (level && level.rose && level.level > lastLevel && lastLevel > 0) {
    risenUntil = Date.now() + RISE_FOR;
    setTimeout(render, RISE_FOR + 50);
  }
  if (level) {
    lastLevel = Math.max(lastLevel, level.level);
  }
  rise.hidden = !(risenUntil > Date.now() && level);
  rise.textContent = level ? `Level ${level.level}` : "";

  const content = bubbleText();
  bubble.hidden = !content;
  bubble.replaceChildren();
  if (content) {
    if (content.text) {
      bubble.append(content.text);
    }
    if (content.note) {
      const note = document.createElement("div");
      note.className = "note";
      note.textContent = content.note;
      bubble.append(note);
    }
  }

  const text = lineText();
  line.hidden = !text;
  line.textContent = text ?? "";
  // Where there is room for the texts, so that the pet stays where it stands.
  root.dataset.across = view.sides.across;
  root.dataset.bubble = view.sides.bubble;
  root.dataset.line = view.sides.line;
  fit();
  stand();
  if (view.name) {
    document.title = view.name;
  }
  // At once: a hidden window draws no frames and slows timers down, and it is shown only after its first layout.
  report();
}

/** Makes the root as wide as its widest part, by whole pixels on each side of the pet, so that the pet's own pixels
 * stay sharp and it does not move by a fraction when a text comes. */
function fit() {
  root.style.width = "";
  const own = pet.getBoundingClientRect().width;
  const side = Math.ceil((root.getBoundingClientRect().width - own) / 2 - 0.001);
  root.style.width = `${own + 2 * side}px`;
}

/** Puts the root so that the pet stands where the window has room for it, in a window that is larger than the page.
 * Without a picture, the texts stand in its place and reach away from the edge of the screen as they would beside
 * it. */
function stand() {
  const canvas = view?.canvas;
  if (!canvas) {
    return;
  }
  root.style.left = root.style.top = "0";
  const box = root.getBoundingClientRect();
  const style = getComputedStyle(root);
  const inner = {
    left: parseFloat(style.paddingLeft),
    top: parseFloat(style.paddingTop),
    right: box.width - parseFloat(style.paddingRight),
    bottom: box.height - parseFloat(style.paddingBottom),
  };
  const own = element("canvas").hidden ? null : pet.getBoundingClientRect();
  const [x, y] = canvas.foot;
  const half = canvas.pet[0] / 2;
  let left;
  if (own) {
    left = x - (own.left + own.width / 2);
  } else if (view?.sides.across === "left") {
    left = x - half - inner.left;
  } else if (view?.sides.across === "right") {
    left = x + half - inner.right;
  } else {
    left = x - box.width / 2;
  }
  let top;
  if (own) {
    top = y - own.bottom;
  } else if (view?.sides.bubble === "below") {
    top = y - canvas.pet[1] - inner.top;
  } else {
    top = y - inner.bottom;
  }
  // Whole pixels, or the pet's own would be blurred.
  root.style.left = `${Math.round(left)}px`;
  root.style.top = `${Math.round(top)}px`;
}

/** Tells the backend what is drawn where, so that the window fits and lets the mouse through elsewhere. */
function report() {
  const rect = (/** @type {HTMLElement} */ node) => {
    const box = node.getBoundingClientRect();
    return { x: box.left, y: box.top, width: box.width, height: box.height };
  };
  const box = root.getBoundingClientRect();
  /** @type {Rect[]} */
  const rects = [bubble, rise, badge, line].filter((node) => !node.hidden).map(rect);
  const layout = {
    width: Math.ceil(box.width),
    height: Math.ceil(box.height),
    // What the canvas is in, which does not jump with it.
    pet: canvas.hidden ? null : rect(pet),
    rects,
  };
  const ratio = window.devicePixelRatio;
  const text = JSON.stringify([layout, ratio]);
  if (text !== lastLayout) {
    lastLayout = text;
    invoke("layout", { layout, ratio });
  }
}

/** Draws anew once the scale of the page has changed, which it may do after the window has told of its own. */
function followScale() {
  matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`).addEventListener(
    "change",
    () => {
      render();
      followScale();
    },
    { once: true },
  );
}
followScale();

// A press on the pet: a click opens the most urgent bottle, a move starts a drag.
/** Where on the screen, and where on the page.
 * @type {{ x: number, y: number, at: [number, number], dragging: boolean } | null} */
let press = null;

root.addEventListener("mousedown", (event) => {
  // With the control key, it is the right click of macOS.
  if (event.button !== 0 || event.ctrlKey) {
    return;
  }
  press = { x: event.screenX, y: event.screenY, at: [event.clientX, event.clientY], dragging: false };
  invoke("hold", { held: true });
});

window.addEventListener("mousemove", (event) => {
  if (!press || press.dragging) {
    return;
  }
  if (!(event.buttons & 1)) {
    // Released where the page did not hear it, as while a menu was open.
    press = null;
    invoke("hold", { held: false });
    return;
  }
  if (Math.hypot(event.screenX - press.x, event.screenY - press.y) > DRAG) {
    press.dragging = true;
    // The backend moves the window along with the cursor.
    invoke("dragging", { press: press.at, ratio: window.devicePixelRatio });
  }
});

window.addEventListener("mouseup", (event) => {
  if (event.button !== 0 || !press) {
    return;
  }
  // A double click is one click: the second press arrives with `detail` 2 and opens nothing.
  if (!press.dragging && event.detail <= 1) {
    invoke("open");
  }
  press = null;
  invoke("hold", { held: false });
});

window.addEventListener("blur", () => {
  if (press && !press.dragging) {
    press = null;
    invoke("hold", { held: false });
  }
});

window.addEventListener("contextmenu", (event) => {
  event.preventDefault();
  invoke("menu");
});

const listeningPicture = listen("picture", (/** @type {{ payload: Picture }} */ event) => {
  const picture = event.payload;
  if (picture.generation < generation) {
    return;
  }
  follow(picture.generation);
  pictures.set(picture.id, decode(picture.width, picture.height, picture.pixels));
});

const listeningView = listen("view", (/** @type {{ payload: View }} */ event) => {
  if (event.payload.generation < generation) {
    return;
  }
  follow(event.payload.generation);
  view = event.payload;
  render();
});

const listeningHover = listen("hover", (/** @type {{ payload: boolean }} */ event) => {
  hovering = event.payload;
  render();
});

const listeningOpened = listen("opened", (/** @type {{ payload: Outcome }} */ event) => {
  opened = { outcome: event.payload, until: Date.now() + OPENED_FOR };
  setTimeout(render, OPENED_FOR + 50);
  render();
});

// Everything again, also after a reload of the page. The listeners are registered first, or what `ready` sends
// would get lost.
Promise.all([listeningPicture, listeningView, listeningHover, listeningOpened]).then(() => invoke("ready"));
