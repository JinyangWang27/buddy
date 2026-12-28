#!/usr/bin/env node
// `npx buddy-pet`: installs Buddy and its pet on the desktop, or takes them away again.

import { install } from './install.js'
import { release } from './release.js'
import { remove } from './remove.js'
import { Refusal } from './say.js'
import { thisSystem } from './systems/index.js'

const HELP = `Installs Buddy and its pet on the desktop into your home, without an administrator.

  npx buddy-pet@latest          Install, or update to the newest version
  npx buddy-pet@latest remove   Take away what this installed

  --yes       Agree to every question in advance, also to the hooks that Buddy adds to your agents
  --version   The version of Buddy that this installs
  --help      This text

It fetches the files of the release from GitHub, checks each against the sum that came with this package, and asks
before the settings of an agent change.
`

async function main(args) {
  const isYes = args.includes('--yes') || args.includes('-y')
  const rest = args.filter(arg => arg !== '--yes' && arg !== '-y')
  const [command = 'install', ...more] = rest
  if (['--help', '-h', 'help'].includes(command)) return process.stdout.write(HELP)
  if (['--version', '-V'].includes(command)) return console.log((await release()).version)
  if (more.length > 0 || !['install', 'remove'].includes(command)) {
    throw new Refusal(`I don't know "${rest.join(' ')}". This shows what there is: npx buddy-pet --help`)
  }
  if (process.env.SUDO_USER) {
    throw new Refusal('Run this without sudo. It installs into your home, and would use that of root.')
  }
  const system = thisSystem()
  if (command === 'remove') return remove(system, { isYes })
  return install(system, await release(), { isYes })
}

main(process.argv.slice(2)).catch(error => {
  // A stack helps only with a fault of this program.
  const isExpected = error instanceof Refusal || ['EACCES', 'EPERM', 'EBUSY', 'EROFS', 'ENOSPC', 'ENOTDIR', 'EEXIST'].includes(error.code)
  console.error(isExpected ? error.message : error)
  process.exitCode = 1
})
