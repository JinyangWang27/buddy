// @ts-check
// An evolution that is played once more: the look before it, and then the look after it for as long as its name shows.
// Both hold still, as the pet is at rest. The page draws them in place of what the backend sends, and forgets them. So
// afterwards the pet is as it would have been without.

import { RISE_FOR } from "./rise.js";

/** @typedef {import("./types").Again} Again */
/** @typedef {import("./types").View} View */

/** For how long the look before shows, in milliseconds. */
export const BEFORE = 1000;

/** Whether the user can see the pet, and it is not gray. */
function isSeen(/** @type {View | null} */ view) {
  return view !== null && view.phase === "live" && !view.hidden && view.image !== null;
}

/** Plays one at a time. Times are in milliseconds from any start.
 * @template Look */
export function createAgain() {
  /** @type {{ again: Pick<Again, "milestone" | "burst">, looks: { before: Look, after: Look }, since: number, turned: boolean, view: View } | null} */
  let playing = null;
  return {
    /** Begins with the look before, in place of one that plays. Not beside a pet that nobody sees. `looks` makes the two
     * looks. Whether it began. */
    begin(
      /** @type {Again} */ again,
      /** @type {() => { before: Look, after: Look }} */ looks,
      /** @type {View | null} */ view,
      /** @type {number} */ now,
    ) {
      if (!view || !isSeen(view)) {
        return false;
      }
      playing = { again, looks: looks(), since: now, turned: false, view };
      return true;
    },
    /** Takes what the backend sends meanwhile. Another look of the pet ends it, such as an evolution, and so does a pet
     * that is hidden or turns gray. What the pet does and a drag do not. Whether it ended now. */
    follow(/** @type {View} */ view) {
      const goesOn =
        playing && isSeen(view) && view.look === playing.view.look && view.generation === playing.view.generation;
      if (!playing || goesOn) {
        return false;
      }
      playing = null;
      return true;
    },
    /** The look to draw now, or null if none plays. `turns` is the evolution, once: from now on, it has its name and its
     * burst. */
    at(/** @type {number} */ now) {
      const past = playing ? now - playing.since : 0;
      if (!playing || past >= BEFORE + RISE_FOR) {
        playing = null;
        return null;
      }
      if (past < BEFORE) {
        return { look: playing.looks.before, turns: null };
      }
      const turns = playing.turned ? null : playing.again;
      playing.turned = true;
      return { look: playing.looks.after, turns };
    },
  };
}
