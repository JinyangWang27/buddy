// Looks for a `buddy` that is there already.

import { spawnSync } from 'node:child_process'
import { lstatSync, readFileSync, realpathSync, statSync } from 'node:fs'
import { basename, delimiter, dirname, isAbsolute, join, resolve, sep } from 'node:path'

import { IDENTIFIER } from './systems/identifier.js'

/** Every `buddy` on this device with its version, the one a shell would start first. */
export function findBuddies(system) {
  const folders = (process.env.PATH ?? '').split(delimiter).filter(isAbsolute)
  const files = [...folders, ...system.usualFolders].map(folder => resolve(folder, system.program))
  return files.flatMap((file, i) => {
    const version = files.findIndex(other => isSame(other, file)) === i ? versionOf(file) : null
    return version ? [{ file, version, isOurs: isOurBuddy(system, file) }] : []
  })
}

/** Whether it is the one from here, also under the name of a link to it. */
const isOurBuddy = (system, file) => isSameFile(file, ourBuddy(system)) && !isLink(ourBuddy(system))

/** Where this puts `buddy`. A file there is this package's to replace, unless it is a link to somewhere else. */
export const ourBuddy = system => join(system.programFolder, system.program)

/** Whether two paths are the same. Windows does not tell `A` from `a`. */
export const isSame = (a, b) =>
  process.platform === 'win32' ? a.toLowerCase() === b.toLowerCase() : a === b

/** A place as the user writes it, and as the system names it if a folder on the way is a link. */
export function namesOf(place) {
  try {
    return [...new Set([place, join(realpathSync(dirname(place)), basename(place))])]
  } catch {
    return [place]
  }
}

/** Whether a program that runs is the pet from here. On macOS, the pet is a folder with the program in it. */
export const isOurPet = (system, { file }) =>
  namesOf(system.pet).some(pet => isSame(file, pet) || isSame(file.slice(0, pet.length + 1), pet + sep))

export const ourPets = system => system.running().filter(pet => isOurPet(system, pet))

/** Whether anything is at this place, a link that leads nowhere included. */
export function isThere(place) {
  try {
    return Boolean(lstatSync(place))
  } catch {
    return false
  }
}

const isLink = file => lstatSync(file).isSymbolicLink()

/** Whether two names lead to one file. */
export function isSameFile(a, b) {
  try {
    return isSame(realpathSync(a), realpathSync(b))
  } catch {
    return false
  }
}

/** Whether something other than the pet is there. The pet has its own name in it. */
export const isNoPet = file => isThere(file) && (isLink(file) || !readFileSync(file).includes(IDENTIFIER))

/** The version, or `null` if there is none or it is another program of that name. */
export function versionOf(file) {
  try {
    if (!statSync(file).isFile()) return null
  } catch {
    // Not there, or in a folder that nobody may look into.
    return null
  }
  const { stdout } = spawnSync(file, ['--version'], { encoding: 'utf8', timeout: 30_000, windowsHide: true })
  return /^buddy (\d+\.\d+\.\d+)\s*$/.exec(stdout ?? '')?.[1] ?? null
}

/** Below zero if the first is older, above zero if it is newer. */
export function compare(a, b) {
  const [left, right] = [a, b].map(version => version.split('.').map(Number))
  return left[0] - right[0] || left[1] - right[1] || left[2] - right[2]
}

/** How to update a `buddy` that this package did not install. */
export function updateOf(file) {
  if (/[\\/]\.cargo[\\/]/.test(file)) return 'cargo install buddy-cli'
  if (/homebrew|linuxbrew|Cellar/.test(file)) return 'brew upgrade buddy'
  return null
}
