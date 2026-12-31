// @ts-check
// What motions go by, read from what the page knows.

/** @typedef {import("./types").Signals} Signals */
/** @typedef {import("./types").View} View */

/** The signals of this moment. `before` are the last ones, of which a stream that does not run keeps its news.
 * @returns {Signals} */
export function signalsOf(
  /** @type {View | null} */ view,
  /** @type {Pick<Signals, "touched" | "rises" | "beats" | "reduced">} */ page,
  /** @type {Signals | null} */ before,
) {
  const state = view?.phase === "live" ? view.state : null;
  const known = before?.finished ?? null;
  const ends = state?.bottles.filter((bottle) => !bottle.urgent).map((bottle) => bottle.at) ?? [];
  return {
    ...page,
    dragging: view?.dragging ?? false,
    waiting: (state?.waiting ?? 0) > 0,
    live: state !== null,
    awake: state !== null && !state.napping,
    finished: state ? Math.max(known ?? 0, ...ends) : known,
  };
}
