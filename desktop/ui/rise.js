// @ts-check
// How long a new level and an evolution are told, and in which words. The newer of the two takes the place of the
// other.

/** @typedef {import("./types").Level} Level */
/** @typedef {import("./types").View} View */

/** In milliseconds, as in `buddy watch`. */
const RISE_FOR = 10000;

/** Knows the levels and the evolutions that a page has seen. What the first view has is where it starts, and is no
 * news. `take` and `evolve` return for how many milliseconds something is told that begins now, else null. */
export function createRise() {
  let last = 0;
  /** The number of the last evolution. @type {number | null} */
  let seen = null;
  /** The number of the one that a drag holds back. @type {number | null} */
  let owed = null;
  let until = 0;
  let isEvolution = false;
  return {
    /** Takes the level of now. */
    take(/** @type {Level} */ level, /** @type {number} */ now) {
      const isNew = level.rose && level.level > last && last > 0;
      last = Math.max(last, level.level);
      if (!isNew) {
        return null;
      }
      isEvolution = false;
      until = now + RISE_FOR;
      return RISE_FOR;
    },
    /** Takes the last evolution of now, if there is one. One that comes during a drag is told at the drop. If its form
     * does not show then, it never is. */
    evolve(
      /** @type {View["evolved"]} */ evolved,
      /** @type {boolean} */ isDragged,
      /** @type {number} */ now,
    ) {
      const number = Math.max(evolved?.number ?? 0, seen ?? 0);
      if (seen !== null && number > seen) {
        owed = number;
      }
      seen = number;
      if (isDragged) {
        return null;
      }
      const isTold = owed !== null && evolved?.number === owed;
      owed = null;
      if (!isTold) {
        return null;
      }
      isEvolution = true;
      until = now + RISE_FOR;
      return RISE_FOR;
    },
    /** What to say now, or null. An evolution whose form does not show has no name. */
    text(/** @type {Pick<View, "level" | "news" | "evolved">} */ view, /** @type {number} */ now) {
      if (now >= until) {
        return null;
      }
      if (isEvolution) {
        return view.evolved?.milestone ?? null;
      }
      return view.level && [`Level ${view.level.level}`, view.news].filter(Boolean).join(" · ");
    },
  };
}
