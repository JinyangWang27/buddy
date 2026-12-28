// Installs the packed package with the real files of a release, updates it while the pet runs, and takes it away.
//
//   node npm/tests/whole.js DIR
//
// DIR holds the archives and `buddy-pet-VERSION.tgz`. It replaces the pet and the `buddy` of whoever runs it, so it runs
// only where `CI` is set. On Linux, it needs Sway and a bus: `dbus-run-session -- node npm/tests/whole.js DIR`.

import assert from 'node:assert/strict'
import { spawn, spawnSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, symlinkSync, writeFileSync } from 'node:fs'
import { homedir, tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

import { ourBuddy, ourPets, versionOf } from '../src/programs.js'
import { thisSystem } from '../src/systems/index.js'

assert.ok(process.env.CI, 'this replaces your own pet. On a machine where that does no harm, set CI=1')
const dist = resolve(process.argv[2])
const archive = readdirSync(dist).find(name => /^buddy-pet-.*\.tgz$/.test(name))
const version = /(\d+\.\d+\.\d+)\.tgz$/.exec(archive)[1]
const system = thisSystem()
const settings = join(homedir(), '.claude/settings.json')
if (process.platform === 'linux') {
  // As those who keep their programs in a repository have it.
  mkdirSync(join(homedir(), 'dotfiles'), { recursive: true })
  mkdirSync(join(homedir(), '.local'), { recursive: true })
  if (!existsSync(system.programFolder)) symlinkSync(join(homedir(), 'dotfiles'), system.programFolder)
}

function npx(args, from = dist) {
  console.log(`\n$ npx buddy-pet ${args.join(' ')}`)
  const options = { encoding: 'utf8', env: { ...process.env, BUDDY_PET_FROM: from }, shell: process.platform === 'win32' }
  // Not in the folder of the package, where npx would take the one that lies there.
  const { status, stdout, stderr } = spawnSync('npx', ['--yes', `--package=${join(dist, archive)}`, 'buddy-pet', ...args], { ...options, cwd: tmpdir() })
  console.log(`${stdout}${stderr}`)
  return { status, said: stdout + stderr }
}

/** Whether the pet reads what `buddy` tells. Then it has found it. */
async function isAlive() {
  const all = () =>
    process.platform === 'win32'
      ? spawnSync('powershell.exe', ['-NoProfile', '-Command', 'Get-CimInstance Win32_Process | ForEach-Object CommandLine'], { encoding: 'utf8' }).stdout
      : spawnSync('ps', ['-axo', 'args='], { encoding: 'utf8' }).stdout
  for (let i = 0; i < 40; i++) {
    if (ourPets(system).length === 1 && /buddy(\.exe)?"? frames/.test(all())) return true
    await sleep(500)
  }
  return false
}

if (process.platform === 'linux') {
  const folder = mkdtempSync(join(tmpdir(), 'sway-'))
  Object.assign(process.env, { XDG_RUNTIME_DIR: folder, WLR_BACKENDS: 'headless', WLR_LIBINPUT_NO_DEVICES: '1', WLR_RENDERER: 'pixman' })
  const sway = spawn('sway', ['--config', '/dev/null'], { stdio: 'ignore' })
  sway.unref()
  process.on('exit', () => sway.kill())
  for (let i = 0; i < 50 && !existsSync(join(folder, 'wayland-1')); i++) await sleep(200)
  assert.ok(existsSync(join(folder, 'wayland-1')), 'Sway did not start')
  process.env.WAYLAND_DISPLAY = 'wayland-1'
}

// A file that is not the one of the release.
const broken = mkdtempSync(join(tmpdir(), 'broken-'))
for (const name of readdirSync(dist)) copyFileSync(join(dist, name), join(broken, name))
writeFileSync(join(broken, `buddy-desktop-${version}-${system.petTarget}${system.ending}`), 'something else')
const refused = npx(['--yes'], broken)
assert.equal(refused.status, 1)
assert.match(refused.said, /its sum differs\. Nothing was installed/)
assert.ok(!existsSync(system.pet) && !existsSync(ourBuddy(system)))

// The first install, for somebody who runs Claude Code.
mkdirSync(dirname(settings), { recursive: true })
writeFileSync(settings, '{}\n')
const first = npx(['--yes'])
assert.equal(first.status, 0)
assert.match(first.said, /The pet is on your desktop/)
assert.match(first.said, /hatch Long/)
assert.match(first.said, /sync setup\n.*before you hatch/)
assert.equal(versionOf(ourBuddy(system)), version)
assert.ok(readFileSync(settings, 'utf8').includes('hook claude'))
assert.ok(await isAlive(), 'the pet has no buddy')

// Again, while it runs.
const [before] = ourPets(system)
const second = npx(['--yes'])
assert.equal(second.status, 0)
assert.match(second.said, /already connected/)
assert.ok(await isAlive(), 'the pet has no buddy after the update')
assert.notEqual(ourPets(system)[0].id, before.id)

const gone = npx(['remove', '--yes'])
assert.equal(gone.status, 0)
assert.deepEqual(ourPets(system), [])
for (const place of [...system.places, ...system.webData, ourBuddy(system)]) assert.ok(!existsSync(place), place)
assert.ok(!readFileSync(settings, 'utf8').includes('hook claude'))
assert.match(npx(['remove', '--yes']).said, /nothing here/)

console.log('\nInstalled, updated and taken away')
