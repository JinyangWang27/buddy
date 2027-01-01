// Holds the mod for Claude Code to what the programs share, `tests/contract/shared.json`. The tests of the mod itself do
// that too, but need Claude Code, so CI does not run them. This needs Node 22.6 or later:
//
//   node --experimental-strip-types --test tests/mod_rules.test.mjs

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { DOUBLE_CLICK, isDoubleClick } from "../claude-mod/hooks/press.ts";
import { Lines } from "../claude-mod/hooks/stream.ts";

const shared = JSON.parse(readFileSync(new URL("contract/shared.json", import.meta.url), "utf8"));
const line = (message) => `${JSON.stringify({ v: 1, ...message })}\n`;

test("a double click is as long as on the desktop pet, and of quick presses only the first counts", () => {
  assert.equal(DOUBLE_CLICK, shared.double_click_ms);
  for (const presses of shared.presses) {
    let last = null;
    const counted = [];
    for (const now of presses.at) {
      if (!isDoubleClick(last, now)) {
        counted.push(now);
      }
      last = now;
    }
    assert.deepEqual(counted, presses.count);
  }
});

test("a line has at most as many bytes as on the desktop pet, however it arrives", () => {
  // These have two, three and four bytes, five more than the units of the string.
  const notice = (more) => '{"v":1,"type":"notice","text":"ä─🦀"}'.padEnd(shared.longest_line + more - 5);
  assert.equal(new TextEncoder().encode(notice(0)).length, shared.longest_line);
  assert.equal(new Lines().push(`${notice(0)}\n`).length, 1);
  for (const output of [`${notice(1)}\n`, notice(1)]) {
    assert.throws(() => new Lines().push(output), /endless line/);
  }
});

test("pictures and bottles have the limits of the desktop pet", () => {
  const { width, height } = shared.largest_picture;
  const picture = (wide, high) => {
    const pixels = Buffer.alloc(wide * high * 4).toString("base64");
    return (id) => line({ type: "picture", id, width: wide, height: high, pixels });
  };
  const largest = picture(width, height);
  const lines = new Lines();
  const most = Math.floor(shared.most_picture_bytes / (width * height * 4));
  for (let id = 0; id < most; id++) {
    lines.push(largest(id));
  }
  // Another one in the place of one of them takes no more.
  lines.push(largest(0));
  assert.throws(() => lines.push(largest(most)), /too many pictures/);
  for (const tooLarge of [picture(width + 1, 1), picture(1, height + 1)]) {
    assert.throws(() => new Lines().push(tooLarge(0)), /too large/);
  }
  const state = (count) =>
    line({ type: "state", waiting: 0, working: 0, bottles: Array(count).fill({ urgent: false, at: 1, lines: [] }) });
  assert.equal(new Lines().push(state(shared.most_bottles)).length, 1);
  assert.throws(() => new Lines().push(state(shared.most_bottles + 1)), /wrong shape/);
});

test("a level counts only with XP between its bounds", () => {
  const level = (numbers) => new Lines().push(line({ type: "level", rose: false, ...numbers }));
  for (const numbers of shared.levels.taken) {
    assert.equal(level(numbers).length, 1);
  }
  for (const numbers of shared.levels.refused) {
    assert.throws(() => level(numbers), /wrong shape/);
  }
});
