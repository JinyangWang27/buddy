import { spawnSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { readFile } from 'node:fs/promises'
import { homedir } from 'node:os'
import { join } from 'node:path'

import { take } from '../files.js'
import { namesOf } from '../programs.js'
import { IDENTIFIER } from './identifier.js'
import { ARCHS, shell, stop } from './unix.js'

export function darwin(arch) {
  if (!ARCHS[arch]) return null
  const home = homedir()
  const pet = join(home, 'Applications/Buddy.app')
  return {
    ...shell,
    program: 'buddy',
    programFolder: join(home, '.local/bin'),
    usualFolders: [join(home, '.cargo/bin'), join(home, '.local/bin'), '/opt/homebrew/bin', '/usr/local/bin'],
    programTarget: `${ARCHS[arch]}-apple-darwin`,
    petTarget: 'universal-apple-darwin',
    ending: '.tar.gz',
    tar: '/usr/bin/tar',
    pet,
    places: [pet],
    petFiles: folder => [{ from: join(folder, 'Buddy.app'), to: pet }],
    foreignPet() {
      const info = join(pet, 'Contents/Info.plist')
      const isOurs = !existsSync(pet) || (existsSync(info) && readFileSync(info, 'latin1').includes(IDENTIFIER))
      return isOurs ? null : pet
    },
    problems: () => [],
    running() {
      // Without a locale, it writes letters beyond ASCII in a way of its own.
      const env = { ...process.env, LC_ALL: 'en_US.UTF-8' }
      const { stdout } = spawnSync('/bin/ps', ['-axo', 'pid=,comm='], { encoding: 'utf8', env })
      return stdout.split('\n').flatMap(line => {
        const [, id, file] = /^\s*(\d+)\s+(.*\/buddy-desktop)$/.exec(line) ?? []
        return id ? [{ id: Number(id), file }] : []
      })
    },
    stop,
    start() {
      const { status, stderr } = spawnSync('/usr/bin/open', [pet], { encoding: 'utf8' })
      return () => (status === 0 ? null : stderr.trim())
    },
    whyNoStart: 'It needs macOS 11 or later.',
    howToStart: 'open Buddy from ~/Applications',
    async loginEntry() {
      const file = join(home, 'Library/LaunchAgents/Buddy.plist')
      // Another copy of the pet may have made it.
      const entry = await readFile(file, 'utf8').catch(() => '')
      if (namesOf(pet).some(name => entry.includes(name))) await take(file)
    },
    webData: ['Caches', 'WebKit'].map(folder => join(home, 'Library', folder, IDENTIFIER)),
    settings: join(home, 'Library/Application Support', IDENTIFIER),
  }
}
