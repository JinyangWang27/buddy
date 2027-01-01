// When two presses of a button are one. Without an import, so that `tests/mod_rules.test.mjs` can run it without Claude Code.

/** Presses closer together than this are one, in milliseconds. tests/contract/shared.json holds it for the desktop pet too. */
export const DOUBLE_CLICK = 500

/**
 * Whether a press belongs to the one before it, or to the answer of that, which may be quick. A press that belongs to
 * another one is the last one for the next, so of many in quick succession only the first counts.
 */
export const isDoubleClick = (last: number | null, now: number) => last !== null && now - last < DOUBLE_CLICK
