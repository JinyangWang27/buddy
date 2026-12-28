// Makes the package of a release, with the sums of its files in it.
//
//   node npm/pack.js VERSION DIR OUT
//
// DIR holds the archives of that version, each with its `.sha256`. OUT gets `buddy-pet-VERSION.tgz` and its own sum.
// It runs in archives.yml, and nothing here publishes. README.md says how that goes.

import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { cpSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const [version, dir, out] = process.argv.slice(2)
if (!/^\d+\.\d+\.\d+$/.test(version ?? '') || !out) throw new Error('usage: node npm/pack.js VERSION DIR OUT')
const here = fileURLToPath(new URL('.', import.meta.url))

const sum = file => createHash('sha256').update(readFileSync(file)).digest('hex')
const list = readFileSync(join(here, '../packaging/release-files.txt'), 'utf8').replaceAll('@VERSION@', version)
const files = {}
for (const name of list.trim().split('\n').filter(name => !name.endsWith('.tgz'))) {
  files[name] = sum(join(dir, name))
  const [told, about] = readFileSync(join(dir, `${name}.sha256`), 'utf8').trim().split('  ')
  if (told !== files[name] || about !== name) throw new Error(`${name}.sha256 is not its sum`)
}

const work = mkdtempSync(join(tmpdir(), 'buddy-pack-'))
try {
  for (const part of ['src', 'README.md', 'package.json']) cpSync(join(here, part), join(work, part), { recursive: true })
  cpSync(join(here, '../LICENSE'), join(work, 'LICENSE'))
  const manifest = { ...JSON.parse(readFileSync(join(here, 'package.json'), 'utf8')), version }
  writeFileSync(join(work, 'package.json'), `${JSON.stringify(manifest, null, 2)}\n`)
  writeFileSync(join(work, 'release.json'), `${JSON.stringify({ version, files }, null, 2)}\n`)
  execFileSync('npm', ['pack', '--pack-destination', resolve(out)], { cwd: work, stdio: ['ignore', 'ignore', 'inherit'] })
} finally {
  rmSync(work, { recursive: true })
}
const name = readdirSync(out).find(name => name.endsWith(`-${version}.tgz`))
writeFileSync(join(out, `${name}.sha256`), `${sum(join(out, name))}  ${name}\n`)
console.log(name)
