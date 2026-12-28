// Whether the user's shell finds `buddy`, and what to do if not.

import { delimiter, dirname, resolve } from 'node:path'

import { isSame, isSameFile, isThere } from './programs.js'
import { short } from './say.js'

/** How to call `buddy` from a shell, and the step that makes the bare name work, if one is needed. */
export function inPath(system, buddy) {
  const folder = dirname(buddy)
  const folders = (process.env.PATH ?? '').split(delimiter).filter(Boolean).map(entry => resolve(entry))
  const first = folders.map(entry => resolve(entry, system.program)).find(isThere)
  if (first && isSameFile(first, buddy)) return { command: 'buddy', hint: null }
  const command = system.quoted(buddy)
  if (folders.some(entry => isSame(entry, folder))) {
    return { command, hint: `Another program called buddy comes first on your PATH: ${short(first)}. Put ${short(folder)} before it.` }
  }
  const where = system.shellName ? ` in ${system.shellName}` : ''
  return { command, hint: `To type just buddy, add its folder to your PATH${where}: ${system.addToPath(folder)}` }
}
