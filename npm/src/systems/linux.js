import { spawn, spawnSync } from 'node:child_process'
import { mkdtempSync, openSync, readFileSync, readSync, readdirSync, readlinkSync, rmSync } from 'node:fs'
import { homedir, tmpdir } from 'node:os'
import { join } from 'node:path'

import { take } from '../files.js'
import { isNoPet, namesOf } from '../programs.js'
import { IDENTIFIER } from './identifier.js'
import { ARCHS, shell, stop } from './unix.js'

/** How to get the libraries, by the name in /etc/os-release. As in desktop/README.md, which a test compares. */
export const LIBRARIES = {
  arch: 'sudo pacman -S --needed webkit2gtk-4.1 gtk-layer-shell libayatana-appindicator xdg-utils',
  ubuntu: 'sudo apt install libwebkit2gtk-4.1-0 libgtk-layer-shell0 libayatana-appindicator3-1 xdg-utils',
}
LIBRARIES.debian = LIBRARIES.ubuntu
/** The pet looks for one of these itself, when it starts. */
const TRAY = /lib(ayatana-)?appindicator3\.so/

export function linux(arch) {
  if (!ARCHS[arch]) return null
  const home = homedir()
  const data = process.env.XDG_DATA_HOME || join(home, '.local/share')
  const config = process.env.XDG_CONFIG_HOME || join(home, '.config')
  const pet = join(home, '.local/bin/buddy-desktop')
  const icon = join(data, 'icons/hicolor/128x128/apps/buddy-desktop.png')
  const entry = join(data, 'applications/buddy-desktop.desktop')
  return {
    ...shell,
    program: 'buddy',
    programFolder: join(home, '.local/bin'),
    usualFolders: [
      join(home, '.cargo/bin'),
      join(home, '.local/bin'),
      '/usr/local/bin',
      '/home/linuxbrew/.linuxbrew/bin',
    ],
    programTarget: `${ARCHS[arch]}-unknown-linux-musl`,
    petTarget: `${ARCHS[arch]}-unknown-linux-gnu`,
    ending: '.tar.gz',
    tar: 'tar',
    pet,
    places: [pet, icon, entry],
    petFiles: folder => [
      { from: join(folder, 'buddy-desktop'), to: pet },
      { from: join(folder, 'buddy-desktop.png'), to: icon },
      {
        // A launcher does not have to know the folder, so the entry gets the whole path.
        content: readEntry(folder).replace(/^Exec=.*$/m, `Exec="${pet.replace(/["`$\\]/g, '\\$&')}"`),
        to: entry,
      },
    ],
    foreignPet: () => (isNoPet(pet) ? pet : null),
    problems: folder => missingLibraries(join(folder, 'buddy-desktop')),
    running: () =>
      readdirSync('/proc').flatMap(id => {
        if (!/^\d+$/.test(id)) return []
        try {
          // After an update, the link of one that runs on ends in this.
          const file = readlinkSync(`/proc/${id}/exe`).replace(/ \(deleted\)$/, '')
          return file.endsWith('/buddy-desktop') ? [{ id: Number(id), file }] : []
        } catch {
          // It has ended, or belongs to somebody else.
          return []
        }
      }),
    stop,
    start() {
      if (!process.env.WAYLAND_DISPLAY) return 'The pet shows in Hyprland and other Wayland compositors with wlr-layer-shell. Start it there: open Buddy from your launcher.'
      // Its name goes at once, so that nothing stays when the pet ends.
      const folder = mkdtempSync(join(tmpdir(), 'buddy-pet-'))
      const said = openSync(join(folder, 'said'), 'w+')
      rmSync(folder, { recursive: true })
      const child = spawn(pet, [], { detached: true, stdio: ['ignore', said, said], cwd: home })
      child.unref()
      let end = null
      child.on('error', error => (end = error.message))
      child.on('exit', () => (end = ''))
      // Where it cannot float, it says why in a window as well, and stays until that is closed.
      return () => /^buddy-desktop: (.*)$/m.exec(textOf(said))?.[1] ?? end
    },
    whyNoStart: 'If programs may not run in /tmp, set TMPDIR to another folder.',
    howToStart: 'open Buddy from your launcher',
    async loginEntry() {
      const file = join(config, 'autostart/Buddy.desktop')
      const entry = readOr(file, '')
      if (namesOf(pet).some(name => entry.includes(name))) await take(file)
    },
    webData: [join(data, IDENTIFIER), join(process.env.XDG_CACHE_HOME || join(home, '.cache'), IDENTIFIER)],
    settings: join(config, IDENTIFIER),
  }
}

const readEntry = folder => readFileSync(join(folder, 'buddy-desktop.desktop'), 'utf8')

function textOf(file) {
  const text = Buffer.alloc(64 * 1024)
  return text.toString('utf8', 0, readSync(file, text, 0, text.length, 0))
}

function readOr(file, other) {
  try {
    return readFileSync(file, 'utf8')
  } catch {
    return other
  }
}

function missingLibraries(pet) {
  const { stdout, stderr } = spawnSync('ldd', [pet], { encoding: 'utf8' })
  const missing = `${stdout ?? ''}\n${stderr ?? ''}`.split('\n').filter(line => line.includes('not found'))
  const known = spawnSync('ldconfig', ['-p'], { encoding: 'utf8', env: { ...process.env, PATH: `${process.env.PATH}:/sbin:/usr/sbin` } })
  if (known.status === 0 && !TRAY.test(known.stdout)) missing.push('libayatana-appindicator3.so.1 => not found')
  if (missing.length === 0) return []
  const release = readOr('/etc/os-release', '')
  const names = [...release.matchAll(/^ID(?:_LIKE)?=(.*)$/gm)].flatMap(([, names]) => names.replaceAll('"', '').split(' '))
  const command = names.map(name => LIBRARIES[name]).find(Boolean)
  return [
    'The pet cannot start yet, because this system lacks:',
    ...missing.map(line => `  ${line.trim()}`),
    command ? `This installs what it needs: ${command}` : 'Install them the way your distribution does.',
    'Then open Buddy from your launcher.',
  ]
}
