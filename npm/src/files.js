// Puts files in their places so that what was there stays until the new one is.

import { chmod, copyFile, cp, mkdir, readdir, rename, rm, stat, writeFile } from 'node:fs/promises'
import { basename, dirname, join } from 'node:path'

/**
 * Puts one file or folder at its place. `content` can stand in for `from`. Windows lets nobody overwrite a program that
 * runs, but it can be renamed. So the old one steps aside first, on every system.
 */
export async function put({ from, content, to }) {
  const folder = dirname(to)
  const [fresh, old] = ['new', 'old'].map(what => join(folder, `.${basename(to)}.${what}-${process.pid}`))
  await mkdir(folder, { recursive: true })
  await clear(to)
  try {
    if (content !== undefined) await writeFile(fresh, content)
    else if ((await stat(from)).isDirectory()) await cp(from, fresh, { recursive: true, verbatimSymlinks: true })
    else {
      await copyFile(from, fresh)
      await chmod(fresh, (await stat(from)).mode & 0o777)
    }
    const hadOld = await rename(to, old).then(() => true, missing)
    try {
      await rename(fresh, to)
    } catch (error) {
      if (hadOld) await rename(old, to)
      throw error
    }
  } finally {
    await rm(fresh, { recursive: true, force: true })
  }
  await clear(to)
}

/** Takes away what stepped aside, now or in an earlier run. A program that still runs on Windows stays until the next. */
export async function clear(to) {
  const names = await readdir(dirname(to)).catch(() => [])
  for (const name of names) {
    if (name.startsWith(`.${basename(to)}.old-`)) {
      await rm(join(dirname(to), name), { recursive: true, force: true }).catch(() => {})
    }
  }
}

/** Takes one file or folder away. Whether it was there. */
export async function take(path) {
  const old = join(dirname(path), `.${basename(path)}.old-${process.pid}`)
  const wasThere = await rename(path, old).then(() => true, missing)
  await clear(path)
  return wasThere
}

function missing(error) {
  if (error.code === 'ENOENT') return false
  throw error
}
