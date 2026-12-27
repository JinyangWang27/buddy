// The motions of the pet and their player, without a page.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { REST, ROOM, UNITS, along, aside, createPlayer } from "../ui/motion.js";
import { MOTIONS } from "../ui/motions.js";

/** The height of the pet at the setting `large`, in CSS pixels. */
const LARGEST = 128;
/** The Buddy is awake and nothing goes on. */
const CALM = {
  dragging: false,
  waiting: false,
  awake: true,
  touched: false,
  finished: [],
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
      const above = pose.lift + UNITS * (pose.height - 1);
      assert.ok(above <= ROOM.above + 1e-9, `${motion.name}: ${above}`);
      assert.ok(pose.lift >= 0 && pose.height > 0.5, motion.name);
      for (const up of [0, 0.5, 1]) {
        assert.ok(Math.abs(aside(pose, up)) <= ROOM.beside + 1e-9, motion.name);
      }
    }
  }
  const style = readFileSync(new URL("../ui/style.css", import.meta.url), "utf8");
  const [, top, side] = style.match(/padding: (\d+)px (\d+)px 4px;/).map(Number);
  assert.ok(top >= (ROOM.above * LARGEST) / UNITS && side >= (ROOM.beside * LARGEST) / UNITS);
});

test("a motion goes from one pose to the next without a leap and ends at rest", () => {
  for (const motion of MOTIONS) {
    const all = poses(motion);
    for (let i = 1; i < all.length; i++) {
      for (const key of ["lift", "height", "lean", "swing"]) {
        assert.ok(Math.abs(all[i][key] - all[i - 1][key]) < 0.5, `${motion.name} ${key} ${i}`);
      }
    }
    if (all.length < 2000) {
      const last = all[all.length - 1];
      assert.ok(Math.abs(last.height - 1) < 0.01 && Math.abs(last.lift) < 0.01, motion.name);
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
  assert.deepEqual(played([[10, { finished: [5] }]]), ["jump"]);
  assert.deepEqual(played([[10, { rises: 1 }]]), ["jump"]);
  const player = createPlayer(MOTIONS, () => 0);
  player.follow({ ...CALM, finished: null }, 0);
  player.follow({ ...CALM, finished: [5, 6] }, 10);
  assert.equal(player.pose(100), null);
  player.follow({ ...CALM, finished: [6] }, 20);
  assert.equal(player.pose(100), null);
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
    [30, { beats: 2, rises: 1, finished: [5] }],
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
