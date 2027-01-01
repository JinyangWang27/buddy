// The page of the window for a note, on a stand-in for the browser: which keys save and close, and that the text stays
// until it is noted.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

let pages = 0;

/** Loads the page anew. `answers` are those of `save_note`, each a promise. */
async function open(...answers) {
  const calls = [];
  const node = () => {
    const self = {
      value: "",
      textContent: "",
      readOnly: false,
      disabled: false,
      on: {},
      addEventListener: (name, handler) => (self.on[name] = handler),
      focus: () => void (document.activeElement = self),
    };
    return self;
  };
  const elements = {};
  const document = Object.assign(node(), {
    getElementById: (id) => (elements[id] ??= node()),
    activeElement: null,
  });
  const invoke = async (name, args) => {
    calls.push(args ? [name, args.text] : [name]);
    return name === "save_note" ? answers.shift() : undefined;
  };
  const window = { __TAURI__: { core: { invoke } } };
  for (const [name, value] of Object.entries({ document, window })) {
    Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
  }
  pages += 1;
  await import(`../ui/note.js?page=${pages}`);
  const event = (more) => {
    const self = { isPrevented: false, preventDefault: () => void (self.isPrevented = true), ...more };
    return self;
  };
  return {
    field: elements.text,
    error: elements.error,
    elements,
    document,
    calls,
    saved: () => calls.filter(([name]) => name === "save_note").map(([, text]) => text),
    closes: () => calls.filter(([name]) => name === "close_note").length,
    /** A key in the field, which then reaches the page. Whether the page took it from the browser. */
    press: (key, more = {}) => {
      const pressed = event({ key, keyCode: 0, isComposing: false, shiftKey: false, repeat: false, ...more });
      elements.text.on.keydown(pressed);
      document.on.keydown(pressed);
      return pressed.isPrevented;
    },
    event,
  };
}

const settled = () => new Promise((resolve) => setImmediate(resolve));
/** An answer that comes when it is told to. */
function later() {
  const answer = {};
  answer.promise = new Promise((resolve, reject) => Object.assign(answer, { resolve, reject }));
  return answer;
}

test("the window is asked for once the page is there, with the cursor in the field", async () => {
  const page = await open();
  assert.deepEqual(page.calls, [["note_ready"]]);
  assert.equal(page.document.activeElement, page.field);
  // It is there again the next time, whatever had it before.
  page.elements.cancel.focus();
  page.document.on.visibilitychange();
  assert.equal(page.document.activeElement, page.field);
});

test("Enter saves the text as it is, and the field is empty once it is noted", async () => {
  const answer = later();
  const page = await open(answer.promise);
  const text = "- it's \"broken\"\n\n  两行 ";
  page.field.value = text;
  assert.equal(page.press("Enter"), true);
  assert.deepEqual(page.saved(), [text]);
  assert.equal(page.field.value, text);
  answer.resolve();
  await settled();
  assert.equal(page.field.value, "");
  // The app hides the window, not the page.
  assert.equal(page.closes(), 0);
});

test("Shift+Enter begins a new line, and a key that is held saves nothing", async () => {
  const page = await open();
  page.field.value = "one";
  assert.equal(page.press("Enter", { shiftKey: true }), false);
  assert.equal(page.press("Enter", { repeat: true }), true);
  assert.deepEqual(page.saved(), []);
});

test("neither Enter nor Esc does anything while an input method composes", async () => {
  const page = await open();
  page.field.value = "ni hao";
  // WebKit has ended the composition by the time it tells of the key, and only the code says it.
  for (const composing of [{ isComposing: true }, { keyCode: 229 }]) {
    for (const key of ["Enter", "Escape"]) {
      assert.equal(page.press(key, composing), false);
    }
  }
  assert.deepEqual(page.calls, [["note_ready"]]);
  page.field.value = "你好";
  page.press("Enter", { keyCode: 13 });
  assert.deepEqual(page.saved(), ["你好"]);
});

test("nothing is saved without a text", async () => {
  const page = await open();
  for (const empty of ["", " \n\t "]) {
    page.field.value = empty;
    assert.equal(page.press("Enter"), true);
    page.elements.form.on.submit(page.event());
  }
  assert.deepEqual(page.saved(), []);
});

test("a second Enter does not save twice, and nothing can be typed until the answer is there", async () => {
  const answer = later();
  const page = await open(answer.promise, undefined);
  page.field.value = "once";
  page.press("Enter");
  page.press("Enter");
  page.elements.form.on.submit(page.event());
  assert.deepEqual(page.saved(), ["once"]);
  assert.deepEqual([page.field.readOnly, page.elements.save.disabled], [true, true]);
  answer.resolve();
  await settled();
  assert.deepEqual([page.field.readOnly, page.elements.save.disabled], [false, false]);
  page.field.value = "twice";
  page.press("Enter");
  assert.deepEqual(page.saved(), ["once", "twice"]);
});

test("a failure keeps the text and shows the reason, until it is saved again", async () => {
  const again = later();
  const page = await open(Promise.reject("the folder is not there. Nothing was noted."), again.promise);
  page.field.value = "one\ntwo";
  page.press("Enter");
  await settled();
  assert.equal(page.field.value, "one\ntwo");
  assert.equal(page.error.textContent, "the folder is not there. Nothing was noted.");
  assert.equal(page.field.readOnly, false);
  assert.equal(page.document.activeElement, page.field);
  page.press("Enter");
  assert.equal(page.error.textContent, "");
  again.resolve();
  await settled();
  assert.deepEqual(page.saved(), ["one\ntwo", "one\ntwo"]);
  assert.deepEqual([page.field.value, page.error.textContent], ["", ""]);
});

test("Esc and Cancel close the window and leave the text", async () => {
  const page = await open();
  page.field.value = "a draft";
  assert.equal(page.press("Escape"), true);
  page.elements.cancel.on.click();
  assert.equal(page.closes(), 2);
  assert.equal(page.field.value, "a draft");
  assert.deepEqual(page.saved(), []);
});

test("nothing loads the page anew, which would lose the text", async () => {
  const page = await open();
  for (const [key, more] of [["F5", {}], ["r", { ctrlKey: true }], ["R", { metaKey: true }]]) {
    assert.equal(page.press(key, more), true, key);
  }
  assert.equal(page.press("r"), false);
  const click = (target) => {
    const clicked = page.event({ target });
    page.document.on.contextmenu(clicked);
    return clicked.isPrevented;
  };
  assert.equal(click(page.elements.form), true);
  assert.equal(click(page.field), false);
});

test("the page uses no `gap`, which the web view of macOS 11.0 to 11.2 does not know in a flexbox", () => {
  const style = readFileSync(new URL("../ui/note.css", import.meta.url), "utf8");
  assert.doesNotMatch(style, /^\s*(row-|column-)?gap:/m);
});

test("each page may call the commands that it calls, and no more", () => {
  const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
  const permissions = read("../src-tauri/permissions/pages.toml").split("[[permission]]");
  for (const [page, script] of [["pet-page", "main.js"], ["note-page", "note.js"]]) {
    const permission = permissions.find((text) => text.includes(`identifier = "${page}"`));
    const list = permission.match(/commands\.allow = \[(.*)\]/)[1];
    const allowed = [...list.matchAll(/"(\w+)"/g)].map(([, name]) => name);
    const called = [...read(`../ui/${script}`).matchAll(/\binvoke\("(\w+)"/g)].map(([, name]) => name);
    assert.deepEqual([...new Set(called)].sort(), allowed.sort(), page);
  }
});
