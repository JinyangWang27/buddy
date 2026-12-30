// The parts that need no download. `whole.js` tries the rest with real files.

import assert from 'node:assert/strict'
import { spawn, spawnSync } from 'node:child_process'
import { chmodSync, copyFileSync, cpSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { after, test } from 'node:test'
import { setTimeout as sleep } from 'node:timers/promises'

import AGENTS, { agentsHere } from '../src/agents.js'
import { put, take } from '../src/files.js'
import { aboutSync } from '../src/install.js'
import { compare, isOurPet, updateOf } from '../src/programs.js'
import { thisSystem } from '../src/systems/index.js'
import { IDENTIFIER } from '../src/systems/identifier.js'
import { LIBRARIES } from '../src/systems/linux.js'

const root = new URL('../../', import.meta.url)
// Git gives files the line ends of Windows there.
const read = path => readFileSync(new URL(path, root), 'utf8').replaceAll('\r\n', '\n')
const work = mkdtempSync(join(tmpdir(), 'buddy-parts-'))
after(() => rmSync(work, { recursive: true, force: true }))
const onUnix = { skip: process.platform === 'win32' && 'its stand-ins are shell scripts' }

test('the agents are those of the program', () => {
  const known = readdirSync(new URL('src/agent/', root))
    .filter(name => name.endsWith('.rs'))
    .map(name => read(`src/agent/${name}`))
    // The others are what several agents share.
    .filter(text => text.includes('ADAPTER: Adapter'))
    .map(text => {
      const field = name => new RegExp(`^ +${name}: (?:Some\\()?"(.*?)"`, 'm').exec(text)?.[1]
      return {
        name: field('name'),
        title: field('title'),
        variable: field('variable'),
        folder: field('folder'),
        knowsTilde: text.includes('knows_tilde: true'),
        isOnWindows: text.includes('not_on_windows: None'),
      }
    })
  const byName = (a, b) => a.name.localeCompare(b.name)
  assert.deepEqual([...AGENTS].sort(byName), known.sort(byName))
})

test('an agent is found by the folder in its variable, also with a tilde that the agent itself replaces', onUnix, t => {
  const home = join(work, 'agents')
  mkdirSync(join(home, 'mine'), { recursive: true })
  const names = ['HOME', 'undefined', ...AGENTS.map(agent => agent.variable).filter(Boolean)]
  const before = names.map(name => [name, process.env[name]])
  const set = (name, value) => (value === undefined ? delete process.env[name] : (process.env[name] = value))
  t.after(() => before.forEach(([name, value]) => set(name, value)))
  const found = (variable, folder) => {
    names.forEach(name => set(name, undefined))
    set('HOME', home)
    set(variable, folder)
    return agentsHere().map(agent => agent.name)
  }
  assert.deepEqual(found('QWEN_HOME', join(home, 'mine')), ['qwen'])
  assert.deepEqual(found('QWEN_HOME', '~/mine'), ['qwen'])
  assert.deepEqual(found('QWEN_HOME', '~/other'), [])
  // Claude Code takes it for a folder of that name.
  assert.deepEqual(found('CLAUDE_CONFIG_DIR', '~/mine'), [])
  // QwenWork has no variable, and one of that name is not its own.
  assert.deepEqual(found('undefined', join(home, 'mine')), [])
  mkdirSync(join(home, '.qwenwork'))
  assert.deepEqual(found('undefined', '/nowhere'), ['qwenwork'])
})

test('the libraries and the identifier are those of the pet', () => {
  for (const command of Object.values(LIBRARIES)) assert.ok(read('desktop/README.md').includes(`\n${command}\n`), command)
  assert.equal(JSON.parse(read('desktop/src-tauri/tauri.conf.json')).identifier, IDENTIFIER)
})

test('each system names archives that a release has', () => {
  const list = read('packaging/release-files.txt').split('\n')
  for (const platform of ['darwin', 'linux', 'win32']) {
    for (const arch of ['x64', 'arm64']) {
      const { programTarget, petTarget, ending } = thisSystem(platform, arch)
      for (const name of [`buddy-@VERSION@-${programTarget}`, `buddy-desktop-@VERSION@-${petTarget}`]) {
        assert.ok(list.includes(name + ending), name)
      }
    }
  }
  assert.throws(() => thisSystem('linux', 'riscv64'), /no Buddy to download for linux on riscv64/)
  assert.throws(() => thisSystem('freebsd', 'x64'), /no Buddy to download/)
})

test('versions are compared by their numbers', () => {
  assert.ok(compare('0.3.0', '0.10.0') < 0)
  assert.ok(compare('1.0.0', '0.10.0') > 0)
  assert.equal(compare('0.3.0', '0.3.0'), 0)
})

test('an update is named by the place of the program', () => {
  assert.equal(updateOf('/Users/pat/.cargo/bin/buddy'), 'cargo install buddy-cli')
  assert.equal(updateOf('/opt/homebrew/bin/buddy'), 'brew upgrade buddy')
  assert.equal(updateOf('/home/linuxbrew/.linuxbrew/bin/buddy'), 'brew upgrade buddy')
  assert.equal(updateOf('/usr/local/bin/buddy'), null)
})

test('whoever has not hatched is told to sync first, since the Buddy may be on another device', () => {
  assert.match(aboutSync('buddy', false), /: buddy sync setup\n.*before you hatch/)
  assert.match(aboutSync('~/.local/bin/buddy', true), /: ~\/\.local\/bin\/buddy sync setup$/)
})

test('a file or folder takes the place of the one before, and leaves nothing else', async () => {
  const folder = join(work, 'put')
  const [app, to] = [join(work, 'from/Buddy.app'), join(folder, 'Buddy.app')]
  mkdirSync(join(app, 'Contents'), { recursive: true })
  writeFileSync(join(app, 'Contents/new'), '')
  mkdirSync(join(to, 'Contents'), { recursive: true })
  writeFileSync(join(to, 'Contents/old'), '')
  // As an earlier run on Windows leaves it.
  writeFileSync(join(folder, '.Buddy.app.old-1'), '')
  await put({ from: app, to })
  assert.deepEqual(readdirSync(join(to, 'Contents')), ['new'])
  await put({ content: 'text', to: join(folder, 'entry') })
  assert.deepEqual(readdirSync(folder).sort(), ['Buddy.app', 'entry'])

  await assert.rejects(put({ from: join(work, 'gone'), to }))
  assert.deepEqual(readdirSync(join(to, 'Contents')), ['new'])

  assert.equal(await take(to), true)
  assert.equal(await take(to), false)
  assert.deepEqual(readdirSync(folder), ['entry'])
})

/** What `findBuddies` finds with these stand-ins, given as files in a home and what each answers to `--version`. */
function find(answers, { links = {}, path = [] } = {}) {
  const home = mkdtempSync(join(work, 'home-'))
  for (const [file, answer] of Object.entries(answers)) {
    mkdirSync(dirname(join(home, file)), { recursive: true })
    writeFileSync(join(home, file), `#!/bin/sh\necho '${answer}'\n`)
    chmodSync(join(home, file), 0o755)
  }
  for (const [file, target] of Object.entries(links)) {
    mkdirSync(dirname(join(home, file)), { recursive: true })
    symlinkSync(join(home, target), join(home, file))
  }
  const script = `
    import { findBuddies } from ${JSON.stringify(new URL('npm/src/programs.js', root).href)}
    import { thisSystem } from ${JSON.stringify(new URL('npm/src/systems/index.js', root).href)}
    const system = { ...thisSystem('linux', 'x64') }
    system.usualFolders = system.usualFolders.filter(folder => folder.startsWith(process.env.HOME))
    console.log(JSON.stringify(findBuddies(system)))`
  const env = { HOME: home, PATH: [...path.map(folder => join(home, folder)), '/usr/bin', '/bin'].join(':') }
  const { stdout, stderr } = spawnSync(process.execPath, ['--input-type=module', '--eval', script], { env, encoding: 'utf8' })
  assert.equal(stderr, '')
  return JSON.parse(stdout).map(({ file, ...rest }) => ({ ...rest, file: file.slice(home.length + 1) }))
}

test('a buddy that is there is found, first on the PATH, and others of that name are not', onUnix, () => {
  assert.deepEqual(find({}), [])
  assert.deepEqual(find({ '.cargo/bin/buddy': 'Buddy CLI 3.1' }), [])
  assert.deepEqual(
    find({ '.local/bin/buddy': 'buddy 0.3.0', 'bin/buddy': 'buddy 0.2.0' }, { path: ['bin', '.local/bin'] }),
    [
      { file: 'bin/buddy', version: '0.2.0', isOurs: false },
      { file: '.local/bin/buddy', version: '0.3.0', isOurs: true },
    ],
  )
})

test('a link to ours is ours', onUnix, () => {
  const links = { 'bin/buddy': '.local/bin/buddy' }
  assert.deepEqual(find({ '.local/bin/buddy': 'buddy 0.3.0' }, { links, path: ['bin'] }), [
    { file: 'bin/buddy', version: '0.3.0', isOurs: true },
    { file: '.local/bin/buddy', version: '0.3.0', isOurs: true },
  ])
})

test('a link in our place is not ours to replace', onUnix, () => {
  assert.deepEqual(find({ 'build/buddy': 'buddy 0.3.0' }, { links: { '.local/bin/buddy': 'build/buddy' } }), [
    { file: '.local/bin/buddy', version: '0.3.0', isOurs: false },
  ])
})

test('a pet that runs is found by its path, whatever letters are in that, and ended', async () => {
  const system = thisSystem()
  const folder = join(work, 'Bär 宠物')
  mkdirSync(folder)
  const file = join(folder, process.platform === 'win32' ? 'buddy-desktop.exe' : 'buddy-desktop')
  copyFileSync(process.execPath, file)
  // The Node.js of Homebrew has a library beside its folder.
  const env = { ...process.env, DYLD_LIBRARY_PATH: join(dirname(process.execPath), '../lib') }
  const child = spawn(file, ['-e', 'setTimeout(() => {}, 60_000)'], { stdio: 'ignore', env })
  const ended = new Promise(resolve => child.on('exit', resolve))
  const pets = () => system.running().filter(pet => isOurPet({ pet: file }, pet))
  for (let i = 0; i < 20 && pets().length === 0; i++) await sleep(200)
  assert.deepEqual(pets().map(({ id }) => id), [child.pid])
  // One beside it, whose name only begins the same, is another.
  assert.equal(isOurPet({ pet: folder.slice(0, -1) }, pets()[0]), false)
  system.stop(pets()[0])
  await ended
  assert.deepEqual(pets(), [])
})

test('what is in the place of buddy and is not buddy stays', onUnix, () => {
  const [home, from] = ['home-', 'from-'].map(name => mkdtempSync(join(work, name)))
  const theirs = join(home, '.local/bin/buddy')
  mkdirSync(dirname(theirs), { recursive: true })
  mkdirSync(join(from, 'src'))
  cpSync(new URL('npm/src', root), join(from, 'src'), { recursive: true })
  writeFileSync(join(from, 'package.json'), '{ "type": "module" }')
  writeFileSync(join(from, 'release.json'), '{ "version": "0.3.0", "files": {} }')
  const run = (...args) =>
    spawnSync(process.execPath, [join(from, 'src/main.js'), ...args], { encoding: 'utf8', env: { HOME: home, PATH: '/usr/bin:/bin' } })
  const put = [() => writeFileSync(theirs, '#!/bin/sh\necho mine\n', { mode: 0o755 }), () => symlinkSync('/nowhere', theirs)]
  for (const theirOwn of put) {
    theirOwn()
    const { status, stderr } = run()
    assert.equal(status, 1)
    assert.match(stderr, /~\/\.local\/bin\/buddy is there already and is not from Buddy/)
    assert.match(run('remove', '--yes').stdout, /buddy stays, because[^]*nothing here/)
    assert.deepEqual(readdirSync(dirname(theirs)), ['buddy'])
    rmSync(theirs)
  }
})

test('what is not known is refused, and nothing is installed without a release', () => {
  const run = (...args) => spawnSync(process.execPath, [new URL('npm/src/main.js', root).pathname.replace(/^\/(\w:)/, '$1'), ...args], { encoding: 'utf8' })
  assert.match(run('--help').stdout, /npx buddy-pet@latest remove/)
  assert.match(run('instal').stderr, /^I don't know "instal"/)
  assert.equal(run('instal').status, 1)
  assert.match(run().stderr, /holds no release of Buddy/)
})
