// @ts-check
// The page of the window for a note. The text and the session it is for are only here: the window is hidden and not
// closed, so they are still there the next time, until the note is saved or the app ends. They are written nowhere else.

// Nobody imports this. It makes the file a module for the tools too, which know it by its words alone.
export {};

const { invoke, Channel } = window.__TAURI__.core;

const element = (/** @type {string} */ id) => /** @type {HTMLElement} */ (document.getElementById(id));
const field = /** @type {HTMLTextAreaElement} */ (element("text"));
const saveButton = /** @type {HTMLButtonElement} */ (element("save"));
const error = element("error");
const list = /** @type {HTMLSelectElement} */ (element("session"));

/** @typedef {import("./types").NoteSession} NoteSession */

/** Those in the list. @type {NoteSession[]} */
let sessions = [];
/** An answer that the list does not show yet. Null if nobody knows the sessions. @type {NoteSession[] | null | undefined} */
let answer;
let isAsking = false;
/** The window was opened, and nobody has asked since. */
let isStale = false;
let isSaving = false;

/** Asks for the sessions, which takes a moment or fails. Nothing waits for it, and nobody is told if it fails. If the
 * window is opened meanwhile, the answer is of before, so it asks once more and shows only what comes then. */
async function ask() {
  isStale = true;
  if (isAsking) {
    return;
  }
  isAsking = true;
  let last;
  while (isStale) {
    isStale = false;
    last = /** @type {NoteSession[] | null} */ (await invoke("note_sessions").catch(() => null));
  }
  isAsking = false;
  answer = last;
  update();
}

/** Shows the last answer, but not while the user is in the list, where it may be open and what they point at would move.
 * One without a session has nothing that could. What was chosen stays chosen. If it is gone, it says so, and if nobody
 * knows, it stands there without what it does. The first entry, for no session, is always there. */
function update() {
  if (answer === undefined || (document.activeElement === list && sessions.length > 0)) {
    return;
  }
  const chosen = sessions.find((session) => session.id === list.value);
  const isKnown = answer !== null;
  sessions = answer ?? [];
  answer = undefined;
  if (chosen && !sessions.some((session) => session.id === chosen.id)) {
    sessions = [...sessions, { ...chosen, state: isKnown ? "not active now" : "" }];
  }
  list.length = 1;
  for (const { id, text, state } of sessions) {
    list.add(new Option(state ? `${text} — ${state}` : text, id));
  }
  list.value = chosen?.id ?? "";
}

/** Hands the text to the app, which hides the window once it is noted. Until then, the text and the session stay. */
async function save() {
  if (isSaving || field.value.trim() === "") {
    return field.focus();
  }
  isSaving = true;
  // What is typed meanwhile would go with the text that was noted.
  field.readOnly = true;
  list.disabled = true;
  saveButton.disabled = true;
  error.textContent = "";
  try {
    await invoke("save_note", { text: field.value, session: list.value || null });
    field.value = "";
    list.value = "";
  } catch (why) {
    error.textContent = String(why);
  }
  isSaving = false;
  field.readOnly = false;
  list.disabled = false;
  saveButton.disabled = false;
  field.focus();
}

const hide = () => void invoke("close_note");

/** Whether an input method has this key, for example to take a word. WebKit ends the composition before it tells of the
 * key that did so, and then only the code 229 says it. */
const isComposing = (/** @type {KeyboardEvent} */ event) => event.isComposing || event.keyCode === 229;

field.addEventListener("keydown", (event) => {
  if (event.key !== "Enter" || event.shiftKey || isComposing(event)) {
    return;
  }
  event.preventDefault();
  // One that is held, maybe since before the window came, saves nothing.
  if (!event.repeat) {
    void save();
  }
});

// Here, Enter would send the form. It does so with this event, so the keys of a list that is open stay as they are.
list.addEventListener("keypress", (event) => {
  if (event.key === "Enter") {
    event.preventDefault();
  }
});
list.addEventListener("blur", update);

// A list that is open has the keyboard for itself, so Esc then closes only that.
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && !isComposing(event)) {
    event.preventDefault();
    hide();
  }
  // Some web views load the page anew with these, and the text would be gone.
  if (event.key === "F5" || ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "r")) {
    event.preventDefault();
  }
});

// So would `Reload` in the menu of the web view. That of the field has none, but it has `Paste`.
document.addEventListener("contextmenu", (event) => {
  if (event.target !== field) {
    event.preventDefault();
  }
});

element("form").addEventListener("submit", (event) => {
  event.preventDefault();
  void save();
});
element("cancel").addEventListener("click", hide);

// The user opens the window, the first time too. The app tells it, because not every web view does. If the window was
// hidden, the cursor goes into the field, whatever had it then. If it shows already, the cursor stays where it is.
const opened = new Channel((/** @type {boolean} */ wasHidden) => {
  if (wasHidden) {
    field.focus();
  }
  void ask();
});

field.focus();
void invoke("note_ready", { opened });
