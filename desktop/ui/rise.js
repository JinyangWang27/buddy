// @ts-check
// How long a new level is told, and in which words.

/** @typedef {import("./types").Level} Level */

/** In milliseconds, as in `buddy watch`. */
const RISE_FOR = 10000;

/** Knows the levels that a page has seen. The first one is where it starts, and is no news. */
export function createRise() {
  let last = 0;
  let until = 0;
  return {
    /** Takes the level of now. Returns for how long it is told if it is a new one, else null. */
    take(/** @type {Level} */ level, /** @type {number} */ now) {
      const isNew = level.rose && level.level > last && last > 0;
      last = Math.max(last, level.level);
      if (!isNew) {
        return null;
      }
      until = now + RISE_FOR;
      return RISE_FOR;
    },
    /** What to say now, or null. */
    text(/** @type {Level | null} */ level, /** @type {string | null} */ news, /** @type {number} */ now) {
      return level && now < until ? [`Level ${level.level}`, news].filter(Boolean).join(" · ") : null;
    },
  };
}
