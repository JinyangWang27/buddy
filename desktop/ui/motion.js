// @ts-check
// How the pet moves. A motion bends the picture that the stream shows, whatever it is, so every species and every pet
// of the user's own has them all, and the stream knows nothing about it.
//
// What moves is in `motions.js`, one object for each motion. The player here knows none of them by name.

/** @typedef {import("./types").Motion} Motion */
/** @typedef {import("./types").Pose} Pose */
/** @typedef {import("./types").Signals} Signals */

/** A unit of a pose is this part of the height of the pet, which is one pixel of a species. */
export const UNITS = 16;
/** The room around the picture at rest, in units: above it and on each side, as far as the poses may reach, and below
 * it for the effects alone. The padding of `#root` in `style.css` leaves room for this at the largest size, where a
 * unit has 8 CSS pixels. */
export const ROOM = { above: 3.5, beside: 2, below: 2 };

/** @type {Pose} */
export const REST = { lift: 0, height: 1, lean: 0, swing: 0 };

/** The way through a motion: poses, each with its time in milliseconds. In between, one goes over into the next.
 * @typedef {[number, Partial<Pose>][]} Way */

/** The pose after some time on the way, or null at its end. With `again`, it goes on from that time on, for good.
 * @returns {(elapsed: number) => Pose | null} */
export function along(/** @type {Way} */ way, /** @type {number | null} */ again = null) {
  const end = way[way.length - 1][0];
  return (elapsed) => {
    const at = again !== null && elapsed >= end ? again + ((elapsed - again) % (end - again)) : Math.max(elapsed, 0);
    const next = way.findIndex(([time]) => time > at);
    if (next < 0) {
      return null;
    }
    const [[from, a], [to, b]] = [way[next - 1], way[next]];
    const part = (at - from) / (to - from);
    // Slow at both ends.
    const eased = part * part * (3 - 2 * part);
    const between = (/** @type {keyof Pose} */ key) => {
      const start = a[key] ?? REST[key];
      return start + ((b[key] ?? REST[key]) - start) * eased;
    };
    return { lift: between("lift"), height: between("height"), lean: between("lean"), swing: between("swing") };
  };
}

/** How far a part of the picture is moved to the right, in units. `up` is its height over the feet, from 0 to 1. */
export function aside(/** @type {Pose} */ pose, /** @type {number} */ up) {
  return pose.lean * up + pose.swing * (1 - up);
}

/** Plays one of the motions at a time. Times are in milliseconds from any start, and `random` gives 0 to 1. */
export function createPlayer(/** @type {readonly Motion[]} */ motions, /** @type {() => number} */ random) {
  /** @type {Signals | null} */
  let last = null;
  /** @type {{ motion: Motion, since: number } | null} */
  let running = null;

  /** Who waits comes first: then only what answers the user's own hand moves the pet, and else the wave is alone. */
  const isAllowed = (/** @type {Motion} */ motion, /** @type {Signals} */ now) =>
    !now.reduced && (!now.waiting || motion.isByHand);

  /** @returns {Pose | null} */
  const pose = (/** @type {number} */ at) => {
    const found = running && last && isAllowed(running.motion, last) ? running.motion.pose(at - running.since, last) : null;
    running = found && running;
    return found;
  };

  return {
    /** The pose at this time, or null if nothing moves the pet. */
    pose,
    /** Takes the signals of this time, and starts what they call for. A motion that is not more urgent than the one
     * that runs is left out. Of several that are equally urgent, any one is played. */
    follow(/** @type {Signals} */ now, /** @type {number} */ at) {
      const before = last;
      last = now;
      pose(at);
      if (!before) {
        return;
      }
      const called = motions.filter((motion) => isAllowed(motion, now) && motion.starts(before, now));
      const most = Math.max(...called.map((motion) => motion.priority));
      if (called.length && (!running || most > running.motion.priority)) {
        const best = called.filter((motion) => motion.priority === most);
        running = { motion: best[Math.floor(random() * best.length)], since: at };
      }
    },
  };
}
