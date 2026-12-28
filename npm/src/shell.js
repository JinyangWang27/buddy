// Whether the user's shell finds `buddy`, and what to do if not.

import { delimiter, dirname, resolve } from 'node:path'

import { isSame } from './programs.js'

/** How to call `buddy` from a shell, and the step that makes the bare name work, if one is needed. */
export function inPath(system, buddy) {
  const folder = dirname(buddy)
  const folders = (process.env.PATH ?? '').split(delimiter).filter(Boolean)
  if (folders.some(entry => isSame(resolve(entry), folder))) return { command: 'buddy', hint: null }
  return { command: system.quoted(buddy), hint: `To type just buddy, add its folder to your PATH${system.shellName ? ` in ${system.shellName}` : ''}: ${system.addToPath(folder)}` }
}
