// @ts-check
// The page of the window for a note. The text is only in its field: the window is hidden and not closed, so it is still
// there the next time, until it is saved or the app ends. It is written nowhere else.

// Nobody imports this. It makes the file a module for the tools too, which know it by its words alone.
export {};

const invoke = window.__TAURI__.core.invoke;

const element = (/** @type {string} */ id) => /** @type {HTMLElement} */ (document.getElementById(id));
const field = /** @type {HTMLTextAreaElement} */ (element("text"));
const saveButton = /** @type {HTMLButtonElement} */ (element("save"));
const error = element("error");

let isSaving = false;

/** Hands the text to the app, which hides the window once it is noted. Until then, the text stays. */
async function save() {
  if (isSaving || field.value.trim() === "") {
    return field.focus();
  }
  isSaving = true;
  // What is typed meanwhile would go with the text that was noted.
  field.readOnly = true;
  saveButton.disabled = true;
  error.textContent = "";
  try {
    await invoke("save_note", { text: field.value });
    field.value = "";
  } catch (why) {
    error.textContent = String(why);
  }
  isSaving = false;
  field.readOnly = false;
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
// The cursor is in the field each time the window comes, whatever had it when it went.
document.addEventListener("visibilitychange", () => field.focus());

field.focus();
void invoke("note_ready");
