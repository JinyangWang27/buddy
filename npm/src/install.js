import { spawnSync } from 'node:child_process'
import { mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

import { agentsHere } from './agents.js'
import { put } from './files.js'
import { compare, findBuddies, isOurPet, isThere, ourBuddy, ourPets, updateOf, versionOf } from './programs.js'
import { fetchFile } from './release.js'
import { Refusal, canAsk, short } from './say.js'
import { inPath } from './shell.js'

/** How long the pet may take to start. */
const PATIENCE = 10_000

export async function install(system, release, { isYes }) {
  const { version } = release
  const found = findBuddies(system)
  const ours = found.find(buddy => buddy.isOurs)
  // Two versions that write to one data directory would be a risk. So another `buddy` stays the only one.
  const needsBuddy = ours ? compare(ours.version, version) <= 0 : found.length === 0
  const foreign = needsBuddy && !ours && isThere(ourBuddy(system)) ? ourBuddy(system) : system.foreignPet()
  if (foreign) throw new Refusal(`${short(foreign)} is there already and is not from Buddy. Nothing was changed. Move it away first.`)

  const work = await mkdtemp(join(tmpdir(), 'buddy-pet-'))
  const running = ourPets(system)
  let warnings
  try {
    // Everything is there and checked before anything on the device changes.
    const [pet, program] = [
      await unpacked(system, release, `buddy-desktop-${version}-${system.petTarget}`, work),
      needsBuddy ? await unpacked(system, release, `buddy-${version}-${system.programTarget}`, work) : null,
    ]
    if (program && !versionOf(join(program, system.program))) {
      throw new Refusal(`The buddy of the release does not start here. Nothing was changed. ${system.whyNoStart}`)
    }
    warnings = system.problems(pet)
    for (const pet of running) system.stop(pet)
    if (program) await put({ from: join(program, system.program), to: ourBuddy(system) })
    for (const file of system.petFiles(pet)) await put(file)
  } catch (error) {
    // The one from before is still there, so it goes on.
    try {
      if (running.length > 0 && ourPets(system).length === 0) system.start()
    } catch {
      // What went wrong first is what the user has to know.
    }
    throw error
  } finally {
    await rm(work, { recursive: true, force: true })
  }

  // The one that a shell and the pet find first, which need not be the one from here.
  const buddy = findBuddies(system)[0]
  if (!buddy) throw new Refusal(`${short(ourBuddy(system))} is installed, but does not start. ${system.whyNoStart}`)
  console.log(`\nBuddy ${version} is installed.\n`)
  console.log(`  The pet   ${short(system.pet)}`)
  console.log(`  buddy     ${short(buddy.file)}${needsBuddy && buddy.isOurs ? '' : `, version ${buddy.version}, which was there already`}`)

  if (compare(buddy.version, version) < 0) {
    const update = updateOf(buddy.file)
    console.log(`\nThat buddy is older than the pet, which then lacks some things. Update it${update ? `: ${update}` : '.'}`)
  }
  const note = system.addToMenu?.()
  if (note) console.log(`\n${note}`)
  if (warnings.length > 0) console.log(`\n${warnings.join('\n')}`)
  else console.log(`\n${await start(system)}`)

  const left = connect(buddy.file, agentsHere(), isYes)
  tellNextSteps(system, buddy.file, left)
}

async function unpacked(system, release, name, work) {
  await fetchFile(release, name + system.ending, work)
  // In the folder and with bare names, because the tar of Windows may not take each letter of a user's name.
  const args = ['-xf', name + system.ending]
  const { status, stderr, error } = spawnSync(system.tar, args, { cwd: work, encoding: 'utf8', windowsHide: true })
  if (status !== 0) throw new Error(`${name} could not be unpacked: ${error?.message ?? stderr}`)
  return join(work, name)
}

/** Starts the pet, and says how that went. */
async function start(system) {
  // Only one pet runs at a time, so a second start would wake the other one and end.
  const other = system.running().find(pet => !isOurPet(system, pet))
  if (other) return `Another copy of the pet runs, ${short(other.file)}. Quit it from its menu, then ${system.howToStart}.`
  const refused = system.start()
  if (typeof refused === 'string') return refused
  for (const until = Date.now() + PATIENCE; Date.now() < until; ) {
    await sleep(500)
    const why = refused()
    if (why !== null) return `The pet did not start. ${why || `To try again, ${system.howToStart}.`}`
    if (ourPets(system).length > 0) {
      // Long enough for one that finds that it cannot float here.
      await sleep(1500)
      if (ourPets(system).length > 0) return 'The pet is on your desktop. A right click opens its menu.'
    }
  }
  return `The pet did not start. To try again, ${system.howToStart}.`
}

/**
 * Lets Buddy add its hooks to each agent, which shows them and asks. Gives the agents that are left to the user, also
 * those for which the answer was no.
 */
function connect(buddy, agents, isYes) {
  if (!isYes && !canAsk()) return agents
  return agents.filter(({ name, title }) => {
    console.log(`\n${title}:`)
    spawnSync(buddy, ['connect', name, ...(isYes ? ['--yes'] : [])], { stdio: 'inherit' })
    // With nobody to ask, this fails unless there is nothing left to change.
    return spawnSync(buddy, ['connect', name], { stdio: 'ignore', windowsHide: true }).status !== 0
  })
}

function isHatched(buddy) {
  const { stdout } = spawnSync(buddy, ['status', '--json'], { encoding: 'utf8', timeout: 10_000, windowsHide: true })
  try {
    return JSON.parse(stdout).buddy !== null
  } catch {
    return false
  }
}

/** Whether `buddy sync setup` is there and has something to do. A `buddy` from before it stays where it is. */
function canSetUpSync(buddy) {
  const run = args => spawnSync(buddy, ['sync', ...args], { encoding: 'utf8', timeout: 10_000, windowsHide: true })
  return run(['setup', '--help']).status === 0 && /^Sync is not set up/.test(run(['status']).stdout)
}

/** How several devices share one Buddy. The second one gets it by the sync, so it should not hatch another. */
export function aboutSync(command, hasHatched) {
  const first = hasHatched ? '' : '\nIf your Buddy lives on another device already, run it before you hatch, and that one comes here.'
  return `More than one device? They can share one Buddy through a private repository on GitHub: ${command} sync setup${first}`
}

function tellNextSteps(system, buddy, agents) {
  const { command, hint } = inPath(system, buddy)
  const hasHatched = isHatched(buddy)
  const steps = [
    ...(hint ? [hint] : []),
    ...agents.map(({ name, title }) => `Connect ${title}, so that Buddy sees its sessions: ${command} connect ${name}`),
    ...(hasHatched
      ? []
      : [`Hatch your Buddy, with a name and a species of your choice. This works only once: ${command} hatch Long --species dragon`]),
    'Restart the agent sessions that are open.',
  ]
  console.log(`\nWhat is left:\n${steps.map((step, i) => `  ${i + 1}. ${step}`).join('\n')}`)
  if (canSetUpSync(buddy)) console.log(`\n${aboutSync(command, hasHatched)}`)
  console.log('\nTo update later: npx buddy-pet@latest. To take it away: npx buddy-pet@latest remove')
}
