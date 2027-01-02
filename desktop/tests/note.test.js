// The page of the window for a note, on a stand-in for the browser: which keys save and close, that the text and what it
// is for stay until it is noted, which folders and sessions the list has, and how folders come and go.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

let pages = 0;

const html = readFileSync(new URL("../ui/note.html", import.meta.url), "utf8");

/** The list of the page: it has the value of one of its options, or none. */
function select(self) {
  const written = html.matchAll(/<option value="(.*?)">(.*?)<\/option>/g);
  const options = [...written].map(([, value, text]) => ({ text, value }));
  let chosen = options[0];
  return Object.defineProperties(self, {
    value: {
      get: () => chosen?.value ?? "",
      set: (value) => void (chosen = options.find((option) => option.value === value)),
    },
    length: {
      set: (length) => {
        options.length = length;
        chosen = options.includes(chosen) ? chosen : options[0];
      },
    },
    add: { value: (option) => void options.push(option) },
    shown: { get: () => options.map(({ text }) => text) },
    /** What a screen reader says in place of the text. */
    heard: { get: () => options.map(({ attributes }) => attributes?.["aria-label"]) },
    chosen: { get: () => chosen?.text },
  });
}

/** Loads the page anew, and the app opens its window. `answers` are those of `save_note`, each a promise. */
const open = (...answers) => openWith([], ...answers);

/** The same with the answers of `note_sessions`: what is in the list, or only the sessions, as from an older `buddy`. The
 * last one is given again and again. */
async function openWith(lists, ...answers) {
  const page = await load(lists, ...answers);
  await page.appOpens(true);
  return page;
}

/** Loads the page in a window that is hidden. It stays visible for the page all the time, as on Windows. */
async function load(lists, ...answers) {
  const calls = [];
  const [sessions, noted] = [[], []];
  const node = () => {
    const self = {
      value: "",
      textContent: "",
      readOnly: false,
      disabled: false,
      on: {},
      addEventListener: (name, handler) => (self.on[name] = handler),
      focus: () => {
        const before = document.activeElement;
        document.activeElement = self;
        if (before !== self) {
          before?.on.blur?.();
        }
      },
    };
    return self;
  };
  const written = (id) => Object.assign(node(), { hidden: new RegExp(`id="${id}"[^>]* hidden`).test(html) });
  const row = written("for");
  const elements = { session: select(node()), for: row, add: written("add"), remove: written("remove") };
  /** What `buddy` or the user says to a change of the folders, each a promise, and the paths to remove. */
  const [picks, removals, removed] = [[], [], []];
  const document = Object.assign(node(), {
    getElementById: (id) => (elements[id] ??= node()),
    activeElement: null,
    hidden: false,
    visibilityState: "visible",
  });
  let opened;
  const invoke = async (name, args) => {
    calls.push(args?.text === undefined ? [name] : [name, args.text]);
    if (name === "note_ready") {
      opened = args.opened;
    }
    if (name === "save_note") {
      sessions.push(args.session);
      noted.push(args.folder);
      return answers.shift();
    }
    if (name === "add_note_folder") {
      return picks.shift();
    }
    if (name === "remove_note_folder") {
      removed.push(args.path);
      return removals.shift();
    }
    const list = name === "note_sessions" ? await (lists.length > 1 ? lists.shift() : lists[0]) : undefined;
    return Array.isArray(list) ? { sessions: list } : list;
  };
  const Option = function (text, value) {
    Object.assign(this, { text, value, attributes: {} });
    this.setAttribute = (name, value) => void (this.attributes[name] = value);
  };
  const Channel = function (onmessage) {
    this.onmessage = onmessage;
  };
  const window = { __TAURI__: { core: { invoke, Channel } } };
  for (const [name, value] of Object.entries({ document, window, Option })) {
    Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
  }
  pages += 1;
  await import(`../ui/note.js?page=${pages}`);
  const event = (more) => {
    const self = { isPrevented: false, preventDefault: () => void (self.isPrevented = true), ...more };
    return self;
  };
  await settled();
  return {
    field: elements.text,
    list: elements.session,
    row,
    /** The sessions that the notes were saved for. */
    sessions,
    /** The same of the folders. */
    noted,
    picks,
    removals,
    removed,
    /** The user chooses an entry, which is not the same as when the page does. */
    choose: (value) => {
      elements.session.value = value;
      elements.session.on.change();
    },
    /** Which of the two buttons for folders can be used, or null if they are not there. */
    buttons: () => (elements.add.hidden && elements.remove.hidden ? null : [!elements.add.disabled, !elements.remove.disabled]),
    /** The user presses one of them, which works only if it can be used. */
    click: (id) => {
      assert.deepEqual([elements[id].hidden, elements[id].disabled], [false, false], id);
      elements[id].focus();
      elements[id].on.click();
    },
    asks: () => calls.filter(([name]) => name === "note_sessions").length,
    /** The user chooses `Take a note…`. If the window is hidden, it shows then. What `buddy` can answer at once is
     * there. */
    appOpens: async (wasHidden) => {
      opened.onmessage(wasHidden);
      await settled();
    },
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
/** An answer that is an error. It is not one of this file while nobody has asked for it. */
function failure(why) {
  const answer = Promise.reject(why);
  answer.catch(() => {});
  return answer;
}
/** An answer that comes when it is told to. */
function later() {
  const answer = {};
  answer.promise = new Promise((resolve, reject) => Object.assign(answer, { resolve, reject }));
  return answer;
}

test("the window is asked for once the page is there, with the cursor in the field", async () => {
  const page = await open();
  assert.deepEqual(page.calls, [["note_ready"], ["note_sessions"]]);
  assert.equal(page.document.activeElement, page.field);
  page.field.value = "a draft";
  // It is there again the next time, whatever had it before.
  page.elements.cancel.focus();
  await page.appOpens(true);
  assert.deepEqual([page.document.activeElement, page.field.value], [page.field, "a draft"]);
  assert.equal(page.asks(), 2);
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
  assert.deepEqual([page.saved(), page.closes()], [[], 0]);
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
  const page = await open(failure("the folder is not there. Nothing was noted."), again.promise);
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

const login = { id: "1", text: "web · login", state: "working for 5m" };
const docs = { id: "2", text: "docs", state: "finished · 1m ago" };
const GENERAL = "General notes";

test("the list has the sessions of this moment, and a note is for none of them at first", async () => {
  const waits = { ...login, state: "waiting for you · just now" };
  const page = await openWith([[login, docs], [waits]], undefined);
  assert.equal(page.row.hidden, false);
  assert.deepEqual(page.list.shown, [GENERAL, "web · login — working for 5m", "docs — finished · 1m ago"]);
  assert.equal(page.list.chosen, GENERAL);
  await page.appOpens(true);
  assert.deepEqual(page.list.shown, [GENERAL, "web · login — waiting for you · just now"]);
  assert.equal(page.asks(), 2);
  page.field.value = "a";
  page.press("Enter");
  assert.deepEqual(page.sessions, [null]);
});

test("the page asks only once its window opens, once each time, and for nothing but the app to tell it", async () => {
  // It may have loaded anew in a hidden window.
  const page = await load([[login]]);
  assert.equal(page.document.activeElement, page.field);
  assert.equal(page.asks(), 0);
  // A web view that does see it makes no second question of it.
  page.document.on.visibilitychange?.();
  await page.appOpens(true);
  page.document.on.visibilitychange?.();
  assert.equal(page.asks(), 1);
  await page.appOpens(true);
  assert.equal(page.asks(), 2);
});

test("the item chosen again while the window shows asks anew, and leaves the cursor and the choice", async () => {
  const page = await openWith([[login, docs], [docs]]);
  page.field.value = "a draft";
  page.list.focus();
  page.list.value = login.id;
  await page.appOpens(false);
  assert.equal(page.asks(), 2);
  assert.deepEqual([page.document.activeElement, page.list.value, page.field.value], [page.list, login.id, "a draft"]);
  // The list may be open, so it is as it was.
  assert.deepEqual(page.list.shown, [GENERAL, "web · login — working for 5m", "docs — finished · 1m ago"]);
  page.field.focus();
  assert.deepEqual(page.list.shown, [GENERAL, "docs — finished · 1m ago", "web · login — not active now"]);
  assert.equal(page.list.value, login.id);
});

test("a window that is opened while the page asks gets an answer of after that", async () => {
  const [first, second] = [later(), later()];
  const page = await openWith([first.promise, second.promise]);
  await page.appOpens(true);
  await page.appOpens(true);
  assert.equal(page.asks(), 1);
  first.resolve([login]);
  await settled();
  // However often it was opened, it asks once more, and what came too early never shows.
  assert.deepEqual([page.asks(), page.list.shown], [2, [GENERAL]]);
  page.elements.save.focus();
  page.list.focus();
  page.field.focus();
  assert.deepEqual(page.list.shown, [GENERAL]);
  second.resolve([docs]);
  await settled();
  assert.deepEqual(page.list.shown, [GENERAL, "docs — finished · 1m ago"]);
  assert.equal(page.asks(), 2);
});

test("the window waits for no list, and the keyboard stays in the field when one comes", async () => {
  const list = later();
  const page = await openWith([list.promise], undefined, undefined);
  assert.deepEqual([page.row.hidden, page.list.shown, page.list.chosen], [false, [GENERAL], GENERAL]);
  page.field.value = "before";
  page.press("Enter");
  await settled();
  assert.deepEqual([page.saved(), page.sessions, page.field.value], [["before"], [null], ""]);
  page.field.value = "typing";
  list.resolve([login]);
  await settled();
  assert.deepEqual(page.list.shown, [GENERAL, "web · login — working for 5m"]);
  assert.deepEqual([page.document.activeElement, page.field.value], [page.field, "typing"]);
});

test("without a list or without a session, `For:` is there with its first entry and nobody is told", async () => {
  for (const answer of [null, [], failure("no such command")]) {
    const page = await openWith([answer], undefined);
    assert.deepEqual([page.row.hidden, page.error.textContent], [false, ""]);
    assert.deepEqual([page.list.shown, page.list.chosen], [[GENERAL], GENERAL]);
    page.field.value = "a";
    page.press("Enter");
    assert.deepEqual(page.sessions, [null]);
  }
});

test("a note is for the session that is chosen, and the next one for none again", async () => {
  const page = await openWith([[login, docs]], failure("no room"), later().promise);
  page.field.value = "a";
  page.list.value = docs.id;
  page.press("Enter");
  assert.equal(page.list.disabled, true);
  await settled();
  // It did not work, so nothing changes.
  assert.deepEqual([page.list.disabled, page.list.value, page.error.textContent], [false, docs.id, "no room"]);

  const saved = await openWith([[login, docs]], undefined);
  saved.field.value = "a";
  saved.list.value = docs.id;
  saved.elements.form.on.submit(saved.event());
  await settled();
  assert.deepEqual([saved.sessions, saved.list.chosen], [[docs.id], GENERAL]);
});

test("a draft that was closed keeps its session, also one that is gone from the list", async () => {
  const other = { ...docs, state: "finished · 2m ago" };
  const page = await openWith([[login, docs], [other, login], [other], [], null, [login]], undefined);
  page.field.value = "a draft";
  page.list.value = login.id;
  page.press("Escape");
  await page.appOpens(true);
  assert.equal(page.list.chosen, "web · login — working for 5m");
  await page.appOpens(true);
  assert.deepEqual(page.list.shown, [GENERAL, "docs — finished · 2m ago", "web · login — not active now"]);
  assert.equal(page.list.value, login.id);
  // It is still there, and is there only once, however often the list comes without it.
  await page.appOpens(true);
  assert.deepEqual(page.list.shown, [GENERAL, "web · login — not active now"]);
  // Now nobody knows what it does.
  await page.appOpens(true);
  assert.deepEqual([page.list.shown, page.list.chosen], [[GENERAL, "web · login"], "web · login"]);
  await page.appOpens(true);
  assert.deepEqual(page.list.shown, [GENERAL, "web · login — working for 5m"]);
  page.press("Enter");
  assert.deepEqual(page.sessions, [login.id]);
});

test("a session that is gone leaves the list once the choice is another one", async () => {
  const page = await openWith([[login, docs], [docs]], undefined);
  page.list.value = login.id;
  await page.appOpens(true);
  page.list.value = "";
  await page.appOpens(true);
  assert.deepEqual([page.list.shown, page.list.chosen], [[GENERAL, "docs — finished · 1m ago"], GENERAL]);
});

test("a list that comes while the user is in the old one waits until they have left it", async () => {
  const list = later();
  const page = await openWith([[login], list.promise]);
  await page.appOpens(true);
  page.list.focus();
  list.resolve([docs]);
  await settled();
  const before = [GENERAL, "web · login — working for 5m"];
  assert.deepEqual(page.list.shown, before);
  // The whole window loses the keyboard, and the list still has it in the page.
  page.list.on.blur();
  assert.deepEqual(page.list.shown, before);
  page.list.value = login.id;
  page.elements.save.focus();
  assert.deepEqual(page.list.shown, [GENERAL, "docs — finished · 1m ago", "web · login — not active now"]);
  assert.equal(page.list.value, login.id);
});

test("the first sessions come into the list also while the user is in it", async () => {
  const list = later();
  const page = await openWith([list.promise]);
  page.list.focus();
  assert.deepEqual(page.list.shown, [GENERAL]);
  list.resolve([login]);
  await settled();
  assert.deepEqual([page.list.shown, page.list.chosen], [[GENERAL, "web · login — working for 5m"], GENERAL]);
});

const web = { path: "/home/you/web", text: "web" };
const work = { path: "/home/you/work", text: "work" };
const inWeb = { ...login, folder: web.path };
const DEEP = "\u2003";

test("each folder stands above its sessions, and those in none come last", async () => {
  const shop = { id: "3", text: "shop", state: "", folder: web.path };
  const page = await openWith([{ sessions: [docs, inWeb, shop], folders: [web, work] }]);
  assert.deepEqual(page.list.shown, [
    GENERAL,
    "web — folder",
    `${DEEP}web · login — working for 5m`,
    `${DEEP}shop`,
    "work — folder",
    "docs — finished · 1m ago",
  ]);
  const inside = ["web · login — working for 5m, in the folder web", "shop, in the folder web"];
  assert.deepEqual(page.list.heard, [undefined, undefined, ...inside, undefined, undefined]);
  assert.equal(page.list.chosen, GENERAL);
});

test("a note is for the folder or for the session that is chosen, and never for both", async () => {
  const list = { sessions: [inWeb], folders: [web] };
  const page = await openWith([list], failure("no room"), undefined, undefined, undefined);
  for (const [value, chosen] of [[web.path, web.path], [web.path, ""], [login.id, ""], ["", ""]]) {
    page.field.value = "a";
    page.choose(value);
    page.press("Enter");
    await settled();
    // The first one fails, and nothing changes.
    assert.equal(page.list.value, chosen);
  }
  assert.deepEqual(page.noted, [web.path, web.path, null, null]);
  assert.deepEqual(page.sessions, [null, null, login.id, null]);
  assert.deepEqual(page.buttons(), [true, false]);
});

test("a folder can be removed only while it is chosen, and without folders there are no buttons", async () => {
  const page = await openWith([{ sessions: [inWeb], folders: [web] }, { sessions: [], folders: [] }, [login], null]);
  assert.deepEqual(page.buttons(), [true, false]);
  page.choose(web.path);
  assert.deepEqual(page.buttons(), [true, true]);
  page.choose(login.id);
  assert.deepEqual(page.buttons(), [true, false]);
  page.choose("");
  // None yet, a `buddy` that is older, and one that says nothing.
  for (const buttons of [[true, false], null, null]) {
    await page.appOpens(true);
    assert.deepEqual(page.buttons(), buttons);
  }
  assert.equal((await load([[]])).buttons(), null);
});

test("a folder that the user picks is in the list and chosen at once, and its sessions follow", async () => {
  const [pick, after] = [later(), later()];
  const page = await openWith([{ sessions: [login], folders: [web] }, after.promise], undefined);
  page.field.value = "a draft";
  page.picks.push(pick.promise);
  page.click("add");
  // Nothing else can be done while the dialog is open, and it is opened once.
  page.elements.add.on.click();
  assert.deepEqual([page.buttons(), page.list.disabled, page.elements.save.disabled], [[false, false], true, true]);
  page.press("Enter");
  assert.deepEqual(page.saved(), []);
  assert.equal(page.calls.filter(([name]) => name === "add_note_folder").length, 1);
  pick.resolve(work);
  await settled();
  assert.deepEqual([page.list.value, page.field.value], [work.path, "a draft"]);
  assert.deepEqual([page.document.activeElement, page.buttons()], [page.field, [true, true]]);
  after.resolve({ sessions: [{ ...login, folder: work.path }], folders: [web, work] });
  await settled();
  const shown = [GENERAL, "web — folder", "work — folder", `${DEEP}web · login — working for 5m`];
  assert.deepEqual([page.list.shown, page.list.value], [shown, work.path]);
  page.press("Enter");
  assert.deepEqual(page.noted, [work.path]);
});

test("a folder that is there already is chosen and is there once, and none that is picked changes nothing", async () => {
  const page = await openWith([{ sessions: [], folders: [web, work] }]);
  page.choose(work.path);
  page.picks.push(null, web);
  page.click("add");
  await settled();
  assert.deepEqual([page.list.value, page.asks(), page.error.textContent], [work.path, 1, ""]);
  page.click("add");
  await settled();
  assert.deepEqual([page.list.value, page.list.shown], [web.path, [GENERAL, "web — folder", "work — folder"]]);
});

test("a folder that is removed leaves its sessions, and the note is for none again", async () => {
  const after = later();
  const page = await openWith([{ sessions: [inWeb], folders: [web] }, after.promise]);
  page.field.value = "a draft";
  page.choose(web.path);
  page.removals.push(undefined);
  page.click("remove");
  await settled();
  const shown = [GENERAL, "web · login — working for 5m"];
  for (const answer of [() => {}, () => after.resolve({ sessions: [login], folders: [] })]) {
    answer();
    await settled();
    assert.deepEqual([page.removed, page.list.shown, page.list.chosen], [[web.path], shown, GENERAL]);
  }
  assert.deepEqual([page.field.value, page.document.activeElement], ["a draft", page.field]);
  assert.deepEqual(page.buttons(), [true, false]);
});

test("a folder that cannot be added or removed says why, and nothing else changes", async () => {
  const page = await openWith([{ sessions: [], folders: [web] }], undefined);
  page.field.value = "a draft";
  page.choose(web.path);
  page.picks.push(failure("no more fit"));
  page.click("add");
  await settled();
  assert.equal(page.error.textContent, "no more fit");
  page.removals.push(failure("it is damaged"));
  page.click("remove");
  assert.equal(page.error.textContent, "");
  await settled();
  const all = [page.error.textContent, page.list.value, page.field.value, page.asks()];
  assert.deepEqual(all, ["it is damaged", web.path, "a draft", 1]);
  page.press("Enter");
  assert.deepEqual([page.error.textContent, page.noted], ["", [web.path]]);
});

test("a folder that was chosen and is gone from the list stays with the draft, and says so", async () => {
  const gone = { sessions: [login], folders: [work] };
  const page = await openWith([{ sessions: [inWeb], folders: [web, work] }, gone, gone, null], undefined);
  page.field.value = "a draft";
  page.choose(web.path);
  for (let i = 0; i < 2; i++) {
    await page.appOpens(true);
    const shown = [GENERAL, "work — folder", "web — no longer in the list", "web · login — working for 5m"];
    assert.deepEqual([page.list.shown, page.list.value], [shown, web.path]);
    // It cannot be removed once more.
    assert.deepEqual(page.buttons(), [true, false]);
  }
  await page.appOpens(true);
  assert.deepEqual([page.list.shown, page.buttons()], [[GENERAL, "web — folder"], null]);
  page.press("Enter");
  assert.deepEqual(page.noted, [web.path]);
});

test("folders that come while the user is in the list wait until they have left it", async () => {
  const list = later();
  const page = await openWith([{ sessions: [], folders: [web] }, list.promise]);
  await page.appOpens(true);
  page.list.focus();
  list.resolve({ sessions: [], folders: [web, work] });
  await settled();
  assert.deepEqual(page.list.shown, [GENERAL, "web — folder"]);
  page.field.focus();
  assert.deepEqual(page.list.shown, [GENERAL, "web — folder", "work — folder"]);
});

test("Enter in the list saves nothing, and its other keys stay with it", async () => {
  const page = await openWith([[login]]);
  page.field.value = "a";
  page.list.focus();
  // What sends the form is the default of this event. That of `keydown` may open the list or take what is marked there.
  const pressed = (key) => {
    const event = page.event({ key });
    page.list.on.keypress(event);
    return event.isPrevented;
  };
  assert.deepEqual([pressed("Enter"), pressed(" ")], [true, false]);
  assert.equal(page.list.on.keydown, undefined);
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
