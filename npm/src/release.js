// The files of the release that this package belongs to: which there are, and how to get one.

import { createHash } from 'node:crypto'
import { readFile, writeFile } from 'node:fs/promises'
import http from 'node:http'
import { join } from 'node:path'

import { Refusal } from './say.js'

const LIST = new URL('../release.json', import.meta.url)
const REPOSITORY = 'https://github.com/JinyangWang27/buddy'

/**
 * The version, and the SHA-256 sum of each file. `pack.js` wrote them into this package, so a file that was changed on
 * GitHub later is refused.
 */
export async function release() {
  let text
  try {
    text = await readFile(LIST, 'utf8')
  } catch {
    throw new Refusal('This version of buddy-pet holds no release of Buddy. Take the newest one: npx buddy-pet@latest')
  }
  return JSON.parse(text)
}

/**
 * Fetches a file of the release into a folder, and gives its path. `BUDDY_PET_FROM` names another place for the files,
 * an address or a folder. The sums stay the same.
 */
export async function fetchFile({ version, files }, name, folder) {
  const sum = files[name]
  if (!sum) throw new Refusal(`Buddy ${version} has no ${name}.`)
  const from = process.env.BUDDY_PET_FROM || `${REPOSITORY}/releases/download/v${version}`
  console.log(`Fetching ${name}`)
  const content = /^https?:/.test(from) ? await download(`${from}/${name}`) : await copy(join(from, name))
  if (createHash('sha256').update(content).digest('hex') !== sum) {
    throw new Refusal(`${name} is not the file that was released: its sum differs. Nothing was installed. Try again.`)
  }
  const file = join(folder, name)
  await writeFile(file, content)
  return file
}

async function copy(file) {
  try {
    return await readFile(file)
  } catch (error) {
    throw new Refusal(`${file} could not be read: ${error.code}. Nothing was installed.`)
  }
}

async function download(address) {
  // Node goes past a proxy unless it is told, and only newer ones can be told from here.
  http.setGlobalProxyFromEnv?.()
  let answer
  try {
    answer = await fetch(address)
    if (answer.ok) return Buffer.from(await answer.arrayBuffer())
  } catch (error) {
    throw new Refusal(`${address} could not be fetched: ${error.cause?.message ?? error.message}. Nothing was installed.`)
  }
  throw new Refusal(`${address} could not be fetched: ${answer.status} ${answer.statusText}. Nothing was installed.`)
}
