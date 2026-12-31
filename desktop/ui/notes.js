// @ts-check
// What the user noted for a session, in the one line that the bubble has for it.

/** The oldest note, and how many more there are. The note is cut until the line fits, so that a long one
 * or many make the bubble no higher than a short one does, and wider only within its greatest width. Null
 * without a note.
 * @returns {string | null} */
export function noteLine(/** @type {string[]} */ notes, /** @type {(text: string) => boolean} */ fits) {
  const [oldest] = notes;
  if (oldest === undefined) {
    return null;
  }
  const more = notes.length > 1 ? ` · +${notes.length - 1} more` : "";
  let line = `note: ${oldest}${more}`;
  const kept = Array.from(oldest);
  while (!fits(line) && kept.length) {
    kept.pop();
    line = `note: ${kept.join("").trimEnd()}…${more}`;
  }
  return line;
}
