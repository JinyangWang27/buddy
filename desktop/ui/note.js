// @ts-check
// The page of the window for a note. The text and what it is for are only here: the window is hidden and not
// closed, so they are still there the next time, until the note is saved or the app ends. They are written nowhere else.

// Nobody imports this. It makes the file a module for the tools too, which know it by its words alone.
export {};

const { invoke, Channel } = window.__TAURI__.core;

const element = (/** @type {string} */ id) => /** @type {HTMLElement} */ (document.getElementById(id));
const field = /** @type {HTMLTextAreaElement} */ (element("text"));
const saveButton = /** @type {HTMLButtonElement} */ (element("save"));
const error = element("error");
const list = /** @type {HTMLSelectElement} */ (element("session"));

const addButton = /** @type {HTMLButtonElement} */ (element("add"));
const removeButton = /** @type {HTMLButtonElement} */ (element("remove"));

/** @typedef {import("./types").NoteSession} NoteSession */
/** @typedef {import("./types").NoteFolder} NoteFolder */
/** @typedef {import("./types").NoteList} NoteList */

/** Before a session that is in a folder. The list of the system has no levels in which the upper one can be chosen. */
const INDENT = "\u2003";

/** Those in the list. @type {NoteSession[]} */
let sessions = [];
/** The same of the folders. @type {NoteFolder[]} */
let folders = [];
/** An answer that the list does not show yet. Null if nobody knows what is in it. @type {NoteList | null | undefined} */
let answer;
let isAsking = false;
/** The window was opened, and nobody has asked since. */
let isStale = false;
/** A note is on its way, or the list of the folders changes. */
let isBusy = false;

/** Asks for what is in the list, which takes a moment or fails. Nothing waits for it, and nobody is told if it fails. If the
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
    last = /** @type {NoteList | null} */ (await invoke("note_sessions").catch(() => null));
  }
  isAsking = false;
  answer = last;
  update();
}

/** Shows the last answer, but not while the user is in the list, where it may be open and what they point at would move.
 * One with its first entry alone has nothing that could. What was chosen stays chosen. If it is gone, it says so, and if
 * nobody knows, it stands there without what it does. The first entry, for neither, is always there. */
function update() {
  if (answer === undefined || (document.activeElement === list && sessions.length + folders.length > 0)) {
    return;
  }
  const session = sessions.find(({ id }) => id === list.value);
  const folder = folders.find(({ path }) => path === list.value);
  const isKnown = answer !== null;
  sessions = answer?.sessions ?? [];
  folders = answer?.folders ?? [];
  addButton.hidden = removeButton.hidden = !answer?.folders;
  if (session && !sessions.some(({ id }) => id === session.id)) {
    sessions = [...sessions, { ...session, state: isKnown ? "not active now" : "" }];
  }
  if (folder && !folders.some(({ path }) => path === folder.path)) {
    folders = [...folders, { ...folder, isGone: answer?.folders !== undefined }];
  }
  answer = undefined;
  show(session?.id ?? folder?.path ?? "");
}

/** Writes the list anew with this entry chosen: each folder with its sessions below it, and then those in none. */
function show(/** @type {string} */ chosen) {
  const add = (/** @type {NoteSession} */ { id, text, state }, /** @type {NoteFolder | undefined} */ folder) => {
    const said = state ? `${text} — ${state}` : text;
    const option = new Option(folder ? INDENT + said : said, id);
    if (folder) {
      // Nobody hears that it is indented.
      option.setAttribute("aria-label", `${said}, in the folder ${folder.text}`);
    }
    list.add(option);
  };
  list.length = 1;
  for (const folder of folders) {
    list.add(new Option(`${folder.text} — ${folder.isGone ? "no longer in the list" : "folder"}`, folder.path));
    for (const session of sessions.filter((session) => session.folder === folder.path)) {
      add(session, folder);
    }
  }
  for (const session of sessions.filter((session) => !folders.some(({ path }) => path === session.folder))) {
    add(session, undefined);
  }
  choose(chosen);
}

function choose(/** @type {string} */ value) {
  list.value = value;
  settle();
}

/** What can be used now. Only a folder that is in the list can be removed from it. */
function settle() {
  const isFolder = folders.some(({ path, isGone }) => path === list.value && !isGone);
  saveButton.disabled = list.disabled = addButton.disabled = isBusy;
  removeButton.disabled = isBusy || !isFolder;
}

/** Does something that takes a moment, with nothing else meanwhile, and shows the reason if it fails. */
async function work(/** @type {() => Promise<void>} */ run) {
  if (isBusy) {
    return;
  }
  isBusy = true;
  settle();
  error.textContent = "";
  try {
    await run();
  } catch (why) {
    error.textContent = String(why);
  }
  isBusy = false;
  settle();
  field.focus();
}

/** Hands the text to the app, which hides the window once it is noted. Until then, the text and the choice stay. */
async function save() {
  if (isBusy || field.value.trim() === "") {
    return field.focus();
  }
  // What is typed meanwhile would go with the text that was noted.
  field.readOnly = true;
  await work(async () => {
    const isFolder = folders.some(({ path }) => path === list.value);
    const [session, folder] = isFolder ? [null, list.value] : [list.value || null, null];
    await invoke("save_note", { text: field.value, session, folder });
    field.value = "";
    choose("");
  });
  field.readOnly = false;
}

/** The app opens the dialog of the system for it. The folder is chosen at once, and its sessions come a moment later. */
const addFolder = () =>
  work(async () => {
    const added = /** @type {NoteFolder | null} */ (await invoke("add_note_folder"));
    if (added) {
      folders = [...folders.filter(({ path }) => path !== added.path), added];
      show(added.path);
      void ask();
    }
  });

/** Its sessions stay, without a folder. */
const removeFolder = () =>
  work(async () => {
    const gone = list.value;
    await invoke("remove_note_folder", { path: gone });
    folders = folders.filter(({ path }) => path !== gone);
    show("");
    void ask();
  });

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
list.addEventListener("change", settle);
addButton.addEventListener("click", () => void addFolder());
removeButton.addEventListener("click", () => void removeFolder());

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
