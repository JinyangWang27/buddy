import { spawnSync } from 'node:child_process'
import { rm } from 'node:fs/promises'

import { agentsHere } from './agents.js'
import { clear, take } from './files.js'
import { findBuddies, isThere, ourBuddy, ourPets } from './programs.js'
import { Refusal, canAsk, confirm, short } from './say.js'

const RECOVERY = 'https://github.com/JinyangWang27/buddy/blob/main/docs/recovery.md#remove-everything'

export async function remove(system, { isYes }) {
  const buddy = ourBuddy(system)
  const found = findBuddies(system)
  const hasOurs = found.some(({ isOurs }) => isOurs)
  const others = found.filter(({ isOurs }) => !isOurs)
  const pet = system.foreignPet() ? [] : system.places.filter(isThere)
  // What Windows would not let go of the last time.
  await clear(buddy)
  if (!hasOurs && isThere(buddy)) console.log(`${short(buddy)} stays, because it does not say that it is Buddy, or is a link.`)
  if (!hasOurs && pet.length === 0) return console.log('There is nothing here that this package installed.')

  console.log('This takes away:')
  for (const place of [...pet, ...(hasOurs ? [buddy] : [])]) console.log(`  ${short(place)}`)
  if (!isYes) {
    if (!canAsk()) throw new Refusal('Nothing was changed. Nobody can answer here, so agree in advance with --yes.')
    if (!(await confirm('Go on?'))) return console.log('Nothing was changed.')
  }

  // Only `buddy` can take its hooks away, so that comes first.
  const connected = hasOurs && others.length === 0 ? disconnect(buddy, isYes) : []
  for (const running of pet.length > 0 ? ourPets(system) : []) system.stop(running)
  if (pet.length > 0) await system.loginEntry()
  for (const place of pet) await take(place)
  await system.tidy?.()
  if (hasOurs) await take(buddy)

  console.log('\nIt is gone.')
  if (pet.length > 0) await clean(system.webData)
  if (connected.length > 0) {
    console.log(`The hooks in ${connected.join(' and ')} stay. Without buddy they do nothing. This says how to delete them: ${RECOVERY}`)
  } else if (hasOurs && others.length > 0) {
    // They are those of any `buddy`, so they may well be its own.
    const other = system.quoted(others[0].file)
    console.log(`The hooks in your agents stay, because ${short(others[0].file)} does. If they still name the one that is gone, run ${other} connect again for each agent.`)
  }
  console.log('Your own stays too: the history, level and look of your Buddy in its data directory, and where the pet')
  console.log(`stood in ${short(system.settings)}. This says how to delete the first: ${RECOVERY}`)
}

/** Deletes what the web view kept. It may hold its files for a moment after the pet has ended. */
async function clean(folders) {
  for (const folder of folders) {
    try {
      await rm(folder, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 })
    } catch {
      console.log(`${short(folder)} is still in use. You can delete it later. It holds nothing of yours.`)
    }
  }
}

/** Lets Buddy take its hooks away, which shows them and asks. Gives the agents that keep them. */
function disconnect(buddy, isYes) {
  return agentsHere()
    .filter(({ name, title }) => {
      console.log(`\n${title}:`)
      spawnSync(buddy, ['disconnect', name, ...(isYes ? ['--yes'] : [])], { stdio: 'inherit' })
      // With nobody to ask, this fails unless there is nothing left to change.
      return spawnSync(buddy, ['disconnect', name], { stdio: 'ignore', windowsHide: true }).status !== 0
    })
    .map(({ title }) => title)
}
