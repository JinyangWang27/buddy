// What this says to the user, and asks.

import { homedir } from 'node:os'
import { sep } from 'node:path'
import { createInterface } from 'node:readline/promises'

/** A reason to stop that the user can do something about. */
export class Refusal extends Error {}

/** A path as people write it. */
export function short(path) {
  const home = homedir()
  return path.startsWith(home + sep) ? `~${path.slice(home.length)}` : path
}

export const canAsk = () => Boolean(process.stdin.isTTY && process.stdout.isTTY)

/** Asks for a yes. Enter alone is a no, as with `buddy connect`. */
export async function confirm(question) {
  const lines = createInterface({ input: process.stdin, output: process.stdout })
  try {
    return /^y(es)?$/i.test((await lines.question(`${question} [y/N] `)).trim())
  } finally {
    lines.close()
  }
}
