// The motions of the pet and their player, and the news of a level, without a page.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { REST, ROOM, UNITS, along, aside, createPlayer } from "../ui/motion.js";
import { MOTIONS } from "../ui/motions.js";
import { createRise } from "../ui/rise.js";
import { signalsOf } from "../ui/signals.js";

/** The height of the pet at the setting `large`, in CSS pixels. */
const LARGEST = 128;
const KEYS = Object.keys(REST);
/** What turns each part of a pose into units. */
const SCALE = { lift: 1, height: UNITS, lean: 1, swing: 1 };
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

/** Every pose of a motion, 5 milliseconds apart, for at most 10 seconds. */
function poses(motion) {
  const found = [];
  for (let at = 0; at < 10000; at += 5) {
    const pose = motion.pose(at, { ...CALM, dragging: true });
    if (!pose) {
      break;
    }
    found.push(pose);
  }
  return found;
}

/** The names of the motions that start, one after the other, for signals that each change what is given. A pose names
 * its motion, so that the player needs not. */
function played(steps, motions = MOTIONS) {
  const names = [];
  const named = motions.map((motion) => ({
    ...motion,
    pose: (elapsed, now) => motion.pose(elapsed, now) && { ...REST, name: motion.name },
  }));
  const player = createPlayer(named, () => 0);
  let signals = CALM;
  player.follow(signals, 0);
  for (const [at, change] of steps) {
    signals = { ...signals, ...change };
    player.follow(signals, at);
    names.push(player.pose(at)?.name ?? null);
  }
  return names;
}

test("no pose reaches beyond the room that the page and its window have", () => {
  for (const motion of MOTIONS) {
    for (const pose of poses(motion)) {
      // A species is lifted by whole units, see `snap` in `main.js`.
      const above = Math.max(pose.lift, Math.round(pose.lift)) + UNITS * (pose.height - 1);
      assert.ok(above <= ROOM.above + 1e-9, `${motion.name}: ${above}`);
      assert.ok(pose.lift >= 0 && pose.height > 0.5, motion.name);
      for (const up of [0, 0.5, 1]) {
        assert.ok(Math.abs(aside(pose, up)) <= ROOM.beside + 1e-9, motion.name);
      }
    }
  }
  const style = readFileSync(new URL("../ui/style.css", import.meta.url), "utf8");
  const [, top, side, bottom] = style.match(/\n#root \{[^}]*?\spadding: (\d+)px (\d+)px (\d+)px;/).map(Number);
  assert.ok(top >= (ROOM.above * LARGEST) / UNITS && side >= (ROOM.beside * LARGEST) / UNITS);
  assert.ok(bottom >= (ROOM.below * LARGEST) / UNITS);
  // The window is placed by the same numbers.
  const place = readFileSync(new URL("../core/src/place.rs", import.meta.url), "utf8");
  const [above, beside, kept, spare] = ["TOP", "SIDE", "BOTTOM", "SPARE"].map((name) =>
    Number(place.match(new RegExp(`\nconst ${name}: f64 = ([\\d.]+);`))[1]),
  );
  assert.deepEqual([top, side, bottom], [above, beside, kept + spare]);
});

test("a motion goes from one pose to the next without a leap and ends at rest", () => {
  for (const motion of MOTIONS) {
    const all = poses(motion);
    for (let i = 1; i < all.length; i++) {
      for (const key of KEYS) {
        assert.ok(Math.abs(all[i][key] - all[i - 1][key]) * SCALE[key] < 0.8, `${motion.name} ${key} ${i}`);
      }
    }
    if (all.length < 2000) {
      const last = all[all.length - 1];
      for (const key of KEYS) {
        assert.ok(Math.abs(last[key] - REST[key]) * SCALE[key] < 0.1, `${motion.name} ${key}`);
      }
    }
  }
});

test("the pet dangles for as long as it is dragged, and then lands", () => {
  const steps = [
    [10, { dragging: true, touched: true }],
    [60000, {}],
    [60010, { dragging: false }],
    // Taken again before it has landed.
    [60100, { dragging: true }],
    [60200, { dragging: false }],
    [61000, {}],
  ];
  assert.deepEqual(played(steps), ["held", "held", "landed", "held", "landed", null]);
});

test("it jumps for a new finished session and a new level, not for what it finds or what goes", () => {
  assert.deepEqual(played([[10, { finished: 5 }]]), ["jump"]);
  assert.deepEqual(played([[10, { rises: 1 }]]), ["jump"]);
  const player = createPlayer(MOTIONS, () => 0);
  player.follow({ ...CALM, finished: null }, 0);
  player.follow({ ...CALM, finished: 6 }, 10);
  assert.equal(player.pose(100), null);
});

test("a new level is told with its news for ten seconds, and never at the start or once it comes back", () => {
  const level = (/** @type {number} */ number, rose = true) => ({ level: number, rose });
  const view = (level, news) => ({ level, news, evolved: null });
  const news = "First Ascension";
  const rise = createRise();
  assert.equal(rise.take(level(29, false), 0), null);
  assert.equal(rise.text(view(level(29, false), null), 0), null);
  assert.equal(rise.take(level(30), 1000), 10000);
  assert.equal(rise.text(view(level(30), news), 1000), "Level 30 · First Ascension");
  // More XP in the same level neither ends it nor makes it longer.
  assert.equal(rise.take(level(30, false), 5000), null);
  assert.equal(rise.text(view(level(30, false), news), 10999), "Level 30 · First Ascension");
  assert.equal(rise.text(view(level(30, false), news), 11000), null);
  // Lost, and back in a stream that starts anew.
  rise.take(level(28, false), 20000);
  assert.equal(rise.take(level(30), 21000), null);
  // Without a milestone.
  assert.equal(rise.take(level(31), 30000), 10000);
  assert.equal(rise.text(view(level(31), null), 30000), "Level 31");
  assert.equal(createRise().take(level(30), 0), null);
});

test("an evolution is told while its form shows, and the newer of it and a level", () => {
  const evolved = (/** @type {number} */ number) => ({ number, milestone: `Evolution ${number}`, burst: true });
  const view = (/** @type {number | null} */ number) => ({
    level: { level: 30, rose: true },
    news: "First Ascension ready",
    evolved: number && evolved(number),
  });
  const rise = createRise();
  // What the first view has is no news.
  assert.equal(rise.evolve(evolved(1), false, 0), null);
  rise.take({ level: 29, rose: false }, 0);
  assert.equal(rise.take({ level: 30, rose: true }, 1000), 10000);
  assert.equal(rise.text(view(1), 1000), "Level 30 · First Ascension ready");
  // It takes the place of the level, and the next one that of the last.
  assert.equal(rise.evolve(evolved(2), false, 5000), 10000);
  assert.equal(rise.text(view(2), 5000), "Evolution 2");
  assert.equal(rise.evolve(evolved(3), false, 9000), 10000);
  assert.equal(rise.evolve(evolved(3), false, 9500), null);
  assert.equal(rise.text(view(3), 18999), "Evolution 3");
  // The form falls, and is back in time. That is no new evolution.
  assert.equal(rise.evolve(null, false, 12000), null);
  assert.equal(rise.text(view(null), 12000), null);
  assert.equal(rise.evolve(evolved(3), false, 13000), null);
  assert.equal(rise.text(view(3), 13000), "Evolution 3");
  assert.equal(rise.text(view(3), 19000), null);
  // A level that comes later is the newer one.
  rise.evolve(evolved(4), false, 20000);
  rise.take({ level: 31, rose: true }, 21000);
  assert.equal(rise.text({ ...view(4), news: null }, 21000), "Level 30");
  // The first evolution of a page that has seen none.
  const other = createRise();
  assert.equal(other.evolve(null, false, 0), null);
  assert.equal(other.evolve(evolved(1), false, 10), 10000);
});

test("an evolution that a drag holds back is told at the drop, and only if its form shows then", () => {
  const evolved = (/** @type {number} */ number) => ({ number, milestone: `Evolution ${number}`, burst: true });
  const rise = createRise();
  rise.evolve(null, false, 0);
  assert.equal(rise.evolve(evolved(1), true, 10), null);
  assert.equal(rise.evolve(evolved(1), false, 20), 10000);
  assert.equal(rise.evolve(evolved(1), false, 30), null);
  // Two during one drag are one moment. The form may come and go meanwhile.
  assert.equal(rise.evolve(evolved(2), true, 40), null);
  assert.equal(rise.evolve(evolved(3), true, 50), null);
  assert.equal(rise.evolve(null, true, 60), null);
  assert.equal(rise.evolve(evolved(3), true, 70), null);
  assert.equal(rise.evolve(evolved(3), false, 80), 10000);
  assert.equal(rise.evolve(evolved(3), false, 90), null);
  // It is gone at the drop, and back much later.
  assert.equal(rise.evolve(evolved(4), true, 100), null);
  assert.equal(rise.evolve(null, true, 110), null);
  assert.equal(rise.evolve(null, false, 120), null);
  assert.equal(rise.evolve(evolved(4), false, 3600000), null);
});

test("it stretches with a beat, but not in its nap, under the cursor or while it jumps", () => {
  assert.deepEqual(played([[10, { beats: 1 }]]), ["stretch"]);
  assert.deepEqual(played([[10, { beats: 1, awake: false }]]), [null]);
  assert.deepEqual(played([[10, { beats: 1, touched: true }]]), [null]);
  const both = [
    [10, { beats: 1 }],
    [20, { rises: 1 }],
    [30, { beats: 2 }],
  ];
  assert.deepEqual(played(both), ["stretch", "jump", "jump"]);
});

test("who waits stops everything but the drag, and reduced motion stops that too", () => {
  const steps = [
    [10, { beats: 1 }],
    [20, { waiting: true }],
    [30, { beats: 2, rises: 1, finished: 5 }],
    [40, { dragging: true }],
    [50, { dragging: false }],
    [60, { reduced: true }],
    [70, { dragging: true }],
  ];
  assert.deepEqual(played(steps), ["stretch", null, null, "held", "landed", null, null]);
});

test("a motion that the player has never heard of plays by being in the list", () => {
  const nod = {
    name: "nod",
    priority: 2.5,
    isByHand: false,
    starts: (before, now) => now.awake && !before.awake,
    pose: along([
      [0, {}],
      [100, { lean: 1 }],
      [200, {}],
    ]),
  };
  const steps = [
    [0, { awake: false }],
    [10, { rises: 1 }],
    [20, { awake: true }],
    [30, { dragging: true }],
  ];
  assert.deepEqual(played(steps, [...MOTIONS, nod]), [null, "jump", "nod", "held"]);
  const player = createPlayer([nod], () => 0);
  player.follow({ ...CALM, awake: false }, 0);
  player.follow(CALM, 1000);
  assert.equal(player.pose(1100).lean, 1);
  assert.equal(player.pose(1200), null);
});

test("a motion that runs is not started again by one that is no more urgent", () => {
  const player = createPlayer(MOTIONS, () => 0);
  player.follow(CALM, 0);
  player.follow({ ...CALM, finished: 5 }, 10);
  const pose = player.pose(400);
  player.follow({ ...CALM, finished: 5, rises: 1 }, 400);
  assert.deepEqual(player.pose(400), pose);
  assert.ok(pose.lift > 2);
});

test("a pet that leans moves its head, and one that swings its feet", () => {
  assert.deepEqual([aside({ ...REST, lean: 2 }, 1), aside({ ...REST, lean: 2 }, 0)], [2, 0]);
  assert.deepEqual([aside({ ...REST, swing: 2 }, 1), aside({ ...REST, swing: 2 }, 0)], [0, 2]);
});

test("the signals tell of the latest finished session, and nothing of a stream that is out of date", () => {
  const page = { touched: false, rises: 0, beats: 0, reduced: false };
  const bottle = (at, urgent = false) => ({ at, urgent, lines: [] });
  const view = (bottles, more = {}) => ({
    phase: "live",
    dragging: false,
    state: { waiting: 0, working: 0, bottles, incomplete: false, napping: false },
    ...more,
  });
  assert.deepEqual(signalsOf(null, page, null), { ...CALM, live: false, awake: false, finished: null });
  const first = signalsOf(view([bottle(5), bottle(9, true)]), page, null);
  assert.deepEqual(first, { ...CALM, finished: 5 });
  // Opened, and an older one turns up.
  assert.equal(signalsOf(view([bottle(3)]), page, first).finished, 5);
  assert.equal(signalsOf(view([bottle(7), bottle(5)]), page, first).finished, 7);
  const waits = view([]);
  waits.state.waiting = 1;
  assert.equal(signalsOf(waits, page, first).waiting, true);
  const stale = signalsOf({ ...waits, phase: "stale" }, page, first);
  assert.deepEqual(stale, { ...CALM, live: false, awake: false, finished: 5 });
  const naps = view([]);
  naps.state.napping = true;
  assert.deepEqual(signalsOf(naps, page, first), { ...CALM, awake: false, finished: 5 });
  assert.equal(signalsOf(view([], { dragging: true }), page, first).dragging, true);
});

test("of several that are equally urgent, chance takes one", () => {
  const one = (name, lift) => ({ ...MOTIONS.at(-1), name, pose: () => ({ ...REST, lift }) });
  for (const [chance, lift] of [
    [0, 1],
    [0.99, 2],
  ]) {
    const player = createPlayer([one("a", 1), one("b", 2)], () => chance);
    player.follow(CALM, 0);
    player.follow({ ...CALM, beats: 1 }, 10);
    assert.equal(player.pose(20).lift, lift);
  }
});
