// @ts-check
// The page of the pet. It draws what the backend sends and keeps nothing else but the pictures of the current
// stream. After a reload it asks for everything again with `ready`.

/** @typedef {import("./types").Again} Again */
/** @typedef {import("./types").Look} Look */
/** @typedef {import("./types").View} View */
/** @typedef {import("./types").Picture} Picture */
/** @typedef {import("./types").Outcome} Outcome */
/** @typedef {import("./types").Rect} Rect */
/** @typedef {import("./types").Signals} Signals */

import { BEFORE, createAgain } from "./again.js";
import { createBurst, layer, plan, silhouette } from "./effects.js";
import { REST, ROOM, UNITS, aside, createPlayer } from "./motion.js";
import { MOTIONS } from "./motions.js";
import { noteLine } from "./notes.js";
import { RISE_FOR, createRise } from "./rise.js";
import { signalsOf } from "./signals.js";
import { placed, star } from "./star.js";

const tauri = window.__TAURI__;
const invoke = tauri.core.invoke;
const listen = tauri.event.listen;

/** How far a press may move before it is a drag, in CSS pixels. */
const DRAG = 4;
/** How long the answer of a click stays. */
const OPENED_FOR = 8000;
/** Most bottles in the bubble, and its widest line. */
const MOST_BOTTLES = 5;
const WIDEST = 244;
/** How often a pet that moves is looked at, in milliseconds. It is drawn only if it then looks different. */
const STEP = 33;
/** Pictures a second of the wisps and the motes: beside square pixels, and beside a picture that is smooth. */
const PACE = { sharp: 4, smooth: 10 };
/** Cells to a unit in which the effects around a smooth picture are worked out. A species has one, its own pixel. */
const FINE = 4;
/** The shortest and the longest time from one beat to the next, see `Signals`. */
const BEAT = [25000, 60000];

const element = (/** @type {string} */ id) => /** @type {HTMLElement} */ (document.getElementById(id));
const root = element("root");
const bubble = element("bubble");
const rise = element("rise");
const pet = element("pet");
const badge = element("badge");
const mark = /** @type {HTMLCanvasElement} */ (element("star"));
const line = element("line");
const canvas = /** @type {HTMLCanvasElement} */ (element("canvas"));
const measure = /** @type {CanvasRenderingContext2D} */ (document.createElement("canvas").getContext("2d"));
measure.font = "12px system-ui, -apple-system, sans-serif";

/** What the backend sent last.
 * @type {View | null} */
let sent = null;
/** What to draw: the same, but for the look of an evolution that is played again.
 * @type {View | null} */
let view = null;
let generation = -1;
/** @type {Map<number, HTMLCanvasElement>} */
let pictures = new Map();
let hovering = false;
/** @type {{ outcome: Outcome, until: number } | null} */
let opened = null;
const risen = createRise();
const burst = createBurst();
const again = createAgain();
let lastWaiting = 0;
let lastLayout = "";
/** The height the pet aims for. It does not change during a drag, while the window keeps its size. */
let size = 0;
/** How wide and high the pet is, with the room that is kept beside and above it.
 * @type {[number, number]} */
let room = [0, 0];
/** What is drawn at rest, and whether its pixels stay square.
 * @type {{ picture: HTMLCanvasElement, sharp: boolean } | null} */
let source = null;
const player = createPlayer(MOTIONS, Math.random);
let ticking = 0;
let beats = 0;
let rises = 0;
/** @type {Signals | null} */
let signals = null;
/** What the user set for all apps. */
const reduced = matchMedia("(prefers-reduced-motion: reduce)");
reduced.addEventListener("change", render);
/** Where a pose is put together. */
const bench = document.createElement("canvas");
/** Where the effects around it are, one pixel for each of their cells. */
const cells = document.createElement("canvas");
/** The timer for the next picture of the effects. */
let glimmer = 0;
/** What the star was last drawn for. */
let lastStar = "";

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

/** Whether a text fits one line of the bubble. */
function fits(/** @type {string} */ text) {
  return measure.measureText(text).width <= WIDEST;
}

/** The longest of the lines, from complete to shortest, that fits. */
function fitting(/** @type {string[]} */ lines) {
  return lines.find(fits) ?? lines[lines.length - 1] ?? "";
}

/** The picture of a view.
 * @returns {typeof source} */
function pictureOf(/** @type {View["image"] | undefined} */ image) {
  if (image?.kind === "frame") {
    return { picture: decode(image.width, image.height, image.pixels), sharp: image.sharp };
  }
  const picture = image && pictures.get(image.id);
  return picture ? { picture, sharp: false } : null;
}

/** Takes what the backend sent last, or the look of an evolution that is played again, and draws it. */
function look() {
  const step = again.at(Date.now());
  if (sent && step) {
    const { source: picture, form, inset } = step.look;
    view = { ...sent, form, inset };
    source = picture;
  } else {
    view = sent;
    source = pictureOf(sent?.image);
  }
  if (step?.turns) {
    risen.name(step.turns.milestone, Date.now());
    if (step.turns.burst) {
      burst.begin(performance.now());
    }
    setTimeout(look, RISE_FOR + 50);
  }
  render();
}

/** Plays an evolution once more, in the place of all that a moment before it still says or plays. */
function playAgain(/** @type {Again} */ evolution) {
  const taken = (/** @type {Look} */ { image, form, inset }) => ({ source: pictureOf(image), form, inset });
  const looks = () => ({ before: taken(evolution.before), after: taken(evolution.after) });
  if (again.begin(evolution, looks, sent, Date.now())) {
    risen.again();
    burst.end();
    setTimeout(look, BEFORE + 10);
    look();
  }
}

/** How wide and high the picture is drawn for this height, in physical pixels.
 * @returns {[number, number]} */
function measured(/** @type {number} */ height, /** @type {number} */ ratio) {
  if (!source) {
    return [0, 0];
  }
  const { picture, sharp } = source;
  if (sharp) {
    // Whole physical pixels per pixel of the pet, so that each stays square at any scale.
    const k = Math.max(1, Math.round((height * ratio) / picture.height));
    return [picture.width * k, picture.height * k];
  }
  const high = Math.round(height * ratio);
  return [Math.round((high * picture.width) / picture.height), high];
}

/** Draws the picture as the motion that runs bends it. */
function draw() {
  if (!view) {
    return;
  }
  canvas.hidden = !source;
  if (!source) {
    pet.style.width = pet.style.height = pet.style.margin = "0";
    room = [0, 0];
    clearTimeout(glimmer);
    return;
  }
  const { picture, sharp } = source;
  const ratio = window.devicePixelRatio || 1;
  let [width, height] = measured(size, ratio);
  const [widest, highest] = view.room ? measured(view.room, ratio) : [width, height];
  // As much room on both sides, by whole pixels, and the rest above, so that the feet stay where they are.
  width -= (widest - width) % 2;
  const gap = (widest - width) / 2;
  pet.style.margin = [highest - height, gap, 0].map((side) => `${side / ratio}px`).join(" ");
  room = [widest / ratio, highest / ratio];
  const unit = height / UNITS;
  // The canvas has room for every pose and for the effects below the feet, so that it keeps its size.
  const [above, beside, below] = [ROOM.above, ROOM.beside, ROOM.below].map((units) => Math.ceil(units * unit));
  // Where the feet are on it at rest.
  const ground = above + height;
  const [fullWidth, fullHeight] = [width + 2 * beside, ground + below];
  // The canvas is never emptied before it is drawn, not even by setting its size again. WebKitGTK can show it empty
  // in between, and the pet blinks.
  if (canvas.width !== fullWidth || canvas.height !== fullHeight) {
    canvas.width = fullWidth;
    canvas.height = fullHeight;
  }
  pet.style.width = `${width / ratio}px`;
  pet.style.height = `${height / ratio}px`;
  canvas.style.width = `${fullWidth / ratio}px`;
  canvas.style.height = `${fullHeight / ratio}px`;
  canvas.style.left = `${-beside / ratio}px`;
  canvas.style.top = `${-above / ratio}px`;

  bench.width = fullWidth;
  bench.height = fullHeight;
  const context = /** @type {CanvasRenderingContext2D} */ (bench.getContext("2d"));
  const pose = player.pose(performance.now()) ?? REST;
  context.imageSmoothingEnabled = !sharp;
  context.translate(beside, ground - snap(pose.lift) * unit);
  if (sharp) {
    // Row by row, each moved by whole pixels of the pet, like the leaves that the wind moves in the picture itself.
    const rows = picture.height;
    for (let row = 0; row < rows; row++) {
      const x = Math.round(aside(pose, (rows - 1 - row) / Math.max(rows - 1, 1))) * unit;
      const [top, bottom] = [row, row + 1].map((edge) => Math.round((edge / rows - 1) * height * pose.height));
      context.drawImage(picture, 0, row, picture.width, 1, x, top, width, bottom - top);
    }
  } else {
    const [feet, head] = [aside(pose, 0) * unit, aside(pose, 1) * unit];
    context.transform(1, 0, (feet - head) / height, pose.height, feet, 0);
    context.drawImage(picture, 0, -height, width, height);
  }
  drawEffects(context, unit, ground, sharp);
  const shown = /** @type {CanvasRenderingContext2D} */ (canvas.getContext("2d"));
  // The new picture takes the place of the whole old one.
  shown.globalCompositeOperation = "copy";
  shown.drawImage(bench, 0, 0);
}

/** Draws the effects behind the pet that is on the bench, as far as its canvas reaches, and sees to their next picture.
 * So neither the window nor what takes the mouse knows about them. */
function drawEffects(
  /** @type {CanvasRenderingContext2D} */ context,
  /** @type {number} */ unit,
  /** @type {number} */ ground,
  /** @type {boolean} */ sharp,
) {
  clearTimeout(glimmer);
  if (!view || !signals) {
    return;
  }
  const now = performance.now();
  const planned = plan(view.form, signals, burst.ago(signals, now), now, sharp ? PACE.sharp : PACE.smooth);
  if (!planned) {
    return;
  }
  const scale = sharp ? 1 : FINE;
  const cell = unit / scale;
  const [across, up, high] = [bench.width, ground, bench.height].map((length) => length / cell);
  const [columns, over] = [Math.ceil(across - 0.001), Math.ceil(up - 0.001)];
  const rows = over + ROOM.below * scale;
  // This also empties it.
  cells.width = columns;
  cells.height = rows;
  const small = /** @type {CanvasRenderingContext2D} */ (cells.getContext("2d", { willReadFrequently: true }));
  small.imageSmoothingEnabled = !sharp;
  // The feet are at the end of a row, whatever is left over at the top and at the bottom.
  small.drawImage(bench, 0, over - up, across, high);
  const pixels = layer(silhouette(small.getImageData(0, 0, columns, rows).data, columns, scale), planned.scene);
  if (pixels) {
    small.putImageData(new ImageData(pixels, columns, rows), 0, 0);
    context.resetTransform();
    context.globalCompositeOperation = "destination-over";
    context.imageSmoothingEnabled = !sharp;
    context.drawImage(cells, 0, ground - over * cell, columns * cell, rows * cell);
  }
  // What nobody sees does not move. `visibilitychange` goes on with it.
  if (planned.pause !== null && !document.hidden) {
    glimmer = setTimeout(draw, planned.pause);
  }
}

document.addEventListener("visibilitychange", () => {
  if (!document.hidden) {
    draw();
  }
});

/** Moves the star and the number of sessions to a species that is smaller than usual, by its own pixels, which are
 * whole physical ones. They only move in, so the window needs no more room for them. */
function moveMarks() {
  if (!view || !source) {
    mark.style.translate = badge.style.translate = "";
    return;
  }
  const { left, top, right } = view.inset;
  const ratio = window.devicePixelRatio || 1;
  const pixel = measured(size, ratio)[1] / source.picture.height / ratio;
  mark.style.translate = `${left * pixel}px ${top * pixel}px`;
  badge.style.translate = `${-right * pixel}px ${top * pixel}px`;
}

/** Shows the star while an evolution is ready. It is no part of what takes the mouse or gives the window its size, so
 * `report` does not name it. */
function showStar() {
  const form = view?.ready && source ? view.form : null;
  mark.hidden = !form;
  const ratio = window.devicePixelRatio || 1;
  const text = JSON.stringify([form?.colors, form?.rim, size, ratio]);
  if (!form || text === lastStar) {
    return;
  }
  lastStar = text;
  const { side, width, left, top } = placed(size, ratio);
  mark.width = mark.height = side;
  const context = /** @type {CanvasRenderingContext2D} */ (mark.getContext("2d"));
  context.putImageData(new ImageData(star(form, side), side, side), 0, 0);
  mark.style.width = mark.style.height = `${width}px`;
  mark.style.left = `${left}px`;
  mark.style.top = `${top}px`;
}

/** Whole pixels of a species, and any part of one for another pet. */
function snap(/** @type {number} */ units) {
  return source?.sharp ? Math.round(units) : units;
}

/** Tells the player what goes on, and draws the pet for as long as something moves it. */
function followSignals() {
  // Once the drag has begun, the page may not hear the release.
  const touched = hovering || (press !== null && !press.dragging);
  // A pet that is given another size holds still, so that its size can be seen.
  const still = reduced.matches || Boolean(view?.room);
  signals = signalsOf(view, { touched, rises, beats, reduced: still }, signals);
  player.follow(signals, performance.now());
  if (!ticking && player.pose(performance.now())) {
    let last = "";
    ticking = setInterval(() => {
      const pose = player.pose(performance.now());
      const { lift, height, lean, swing } = pose ?? REST;
      const text = [snap(lift), height.toFixed(3), snap(lean), snap(swing)].join();
      if (text !== last) {
        last = text;
        draw();
      }
      if (!pose) {
        clearInterval(ticking);
        ticking = 0;
      }
    }, STEP);
  }
}

/** Lets the XP that a click has earned rise from the pet, in place of that of the click before. `style.css` moves it. */
function gain(/** @type {number} */ xp) {
  pet.querySelector(".gain")?.remove();
  const text = document.createElement("div");
  text.className = "gain";
  text.textContent = `+${xp} XP`;
  text.addEventListener("animationend", () => text.remove());
  pet.append(text);
}

/** Now and then, for what the pet does without another reason. */
function beat() {
  const [least, most] = BEAT;
  setTimeout(
    () => {
      beats += 1;
      followSignals();
      beat();
    },
    least + Math.random() * (most - least),
  );
}
beat();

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

/** The text of the bubble: the answer of a click for a while, else how to give the pet another size while that goes on, else
 * the bottles while the cursor is over the pet. Only the answer has what the user noted.
 * @returns {{ text: string, noted?: string | null, note: string | null } | null} */
function bubbleText() {
  if (!view) {
    return null;
  }
  const now = Date.now();
  if (opened && opened.until > now) {
    const text = opened.outcome.lines.length ? fitting(opened.outcome.lines) : "";
    return { text, noted: noteLine(opened.outcome.notes, fits), note: opened.outcome.note };
  }
  if (view.room) {
    return { text: "Drag the pet up or down, and let go where it fits.", note: "A click leaves it as it is." };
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
  const total = state.bottles.filter((bottle) => bottle.urgent).length + state.finished;
  if (total > MOST_BOTTLES) {
    lines.push(`and ${total - MOST_BOTTLES} more`);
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
  root.classList.toggle("resizing", view.room !== null);
  // An evolution and a new level are told after a drag, when there is room for the text. The stream sends the level
  // last, so of two at once it is the newer one.
  const evolution = risen.evolve(view.evolved, view.dragging, Date.now());
  if (evolution !== null) {
    if (view.evolved?.burst) {
      burst.begin(performance.now());
    }
    setTimeout(render, evolution + 50);
  }
  if (!view.dragging) {
    const level = view.level && risen.take(view.level, Date.now());
    if (level !== null) {
      rises += 1;
      setTimeout(render, level + 50);
    }
  }
  followSignals();
  draw();
  showStar();
  moveMarks();
  if (view.dragging) {
    return;
  }

  // The badge counts sessions that wait, else those that have finished. A stream that is out of date shows no count.
  const state = view.state;
  const waiting = state?.waiting ?? 0;
  const finished = state?.finished ?? 0;
  badge.hidden = isStale || (!waiting && !finished);
  badge.textContent = String(waiting || finished);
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

  const news = risen.text(view, Date.now());
  rise.hidden = news === null;
  rise.textContent = news;

  const content = bubbleText();
  bubble.hidden = !content;
  bubble.replaceChildren();
  if (content) {
    if (content.text) {
      bubble.append(content.text);
    }
    for (const [name, text] of [
      ["noted", content.noted],
      ["note", content.note],
    ]) {
      if (name && text) {
        const row = document.createElement("div");
        row.className = name;
        row.textContent = text;
        bubble.append(row);
      }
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
  const [wide] = room;
  const side = Math.ceil((root.getBoundingClientRect().width - wide) / 2 - 0.001);
  root.style.width = `${wide + 2 * side}px`;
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
    room: canvas.hidden || !view?.room ? null : room,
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
  if (event.payload.room && !sent?.room) {
    // What to do now comes before the answer of an earlier click.
    opened = null;
  }
  sent = event.payload;
  if (!sent.dragging || !size) {
    size = sent.size;
  }
  if (again.follow(sent)) {
    risen.forget();
    burst.end();
  }
  look();
});

const listeningAgain = listen("again", (/** @type {{ payload: Again }} */ event) => playAgain(event.payload));

const listeningHover = listen("hover", (/** @type {{ payload: boolean }} */ event) => {
  hovering = event.payload;
  render();
});

const listeningOpened = listen("opened", (/** @type {{ payload: Outcome }} */ event) => {
  opened = { outcome: event.payload, until: Date.now() + OPENED_FOR };
  setTimeout(render, OPENED_FOR + 50);
  render();
  // Without a picture there is nothing that it could rise from.
  if (event.payload.xp > 0 && !canvas.hidden) {
    gain(event.payload.xp);
  }
});

// Everything again, also after a reload of the page. The listeners are registered first, or what `ready` sends
// would get lost.
Promise.all([listeningPicture, listeningView, listeningAgain, listeningHover, listeningOpened]).then(() => invoke("ready"));
