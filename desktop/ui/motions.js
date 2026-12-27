// @ts-check
// The motions of the pet. **To add one, add an object to `MOTIONS`.** Nothing else has to change, as long as the signals
// tell when it starts. `Motion` and `Signals` in `types.d.ts` say what each field means, and `tests/motion.test.js`
// holds every motion in the list to the room it has.

import { along } from "./motion.js";

/** @typedef {import("./types").Motion} Motion */

const dangle = along(
  [
    [0, {}],
    [120, { lift: 1, height: 1.06, swing: 2, lean: -1 }],
    [270, { lift: 1, height: 1.06, swing: 2, lean: -1 }],
    [570, { lift: 1, height: 1.06, swing: -2, lean: 1 }],
    [720, { lift: 1, height: 1.06, swing: -2, lean: 1 }],
    [1020, { lift: 1, height: 1.06, swing: 2, lean: -1 }],
  ],
  120,
);

/** @type {readonly Motion[]} */
export const MOTIONS = [
  {
    // Dangles for as long as it is dragged, a little taller than it stands.
    name: "held",
    priority: 4,
    isByHand: true,
    starts: (before, now) => now.dragging && !before.dragging,
    pose: (elapsed, now) => (now.dragging ? dangle(elapsed) : null),
  },
  {
    // Let go: down, flat, up again a little.
    name: "landed",
    priority: 3,
    isByHand: true,
    starts: (before, now) => before.dragging && !now.dragging,
    pose: along([
      [0, { lift: 1, height: 1.06 }],
      [70, { height: 0.72 }],
      [150, { height: 0.72 }],
      [270, { height: 1.08 }],
      [390, { height: 0.94 }],
      [500, {}],
    ]),
  },
  {
    // Good news: it ducks and jumps, and once more, lower.
    name: "jump",
    priority: 2,
    isByHand: false,
    starts: (before, now) => {
      const known = before.finished;
      return now.rises > before.rises || (known !== null && !!now.finished?.some((at) => !known.includes(at)));
    },
    pose: along([
      [0, {}],
      [120, { height: 0.76 }],
      [200, { height: 0.76 }],
      [290, { lift: 2, height: 1.06 }],
      [390, { lift: 3 }],
      [480, { lift: 3 }],
      [580, { lift: 2, height: 1.06 }],
      [660, { height: 0.8 }],
      [740, { height: 0.8 }],
      [840, { lift: 2, height: 1.04 }],
      [940, { lift: 2 }],
      [1040, { height: 0.88 }],
      [1160, {}],
    ]),
  },
  {
    // Now and then: it gathers, reaches up and to both sides, and lets go.
    name: "stretch",
    priority: 1,
    isByHand: false,
    starts: (before, now) => now.beats > before.beats && now.awake && !now.touched,
    pose: along([
      [0, {}],
      [350, { height: 0.84 }],
      [500, { height: 0.84 }],
      [850, { height: 1.18 }],
      [1050, { height: 1.18, lean: 2 }],
      [1450, { height: 1.18, lean: 2 }],
      [1750, { height: 1.18, lean: -2 }],
      [2150, { height: 1.18, lean: -2 }],
      [2350, { height: 1.12 }],
      [2550, { height: 0.9 }],
      [2750, {}],
    ]),
  },
];
