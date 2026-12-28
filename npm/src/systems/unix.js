// What macOS and Linux share.

import { homedir } from 'node:os'

import { short } from '../say.js'

export const ARCHS = { arm64: 'aarch64', x64: 'x86_64' }

/** For the shells there. */
export const shell = {
  quoted: file => (/^~[\w./-]+$/.test(short(file)) ? short(file) : `'${file.replaceAll("'", `'\\''`)}'`),
  addToPath(folder) {
    const written = folder.startsWith(homedir()) ? `$HOME${folder.slice(homedir().length)}` : folder
    const line = `export PATH="${written}:$PATH"`
    const file = {
      zsh: '~/.zshrc',
      bash: process.platform === 'darwin' ? '~/.bash_profile' : '~/.bashrc',
    }[(process.env.SHELL ?? '').split('/').pop()]
    if (file) return `echo '${line}' >> ${file}`
    return (process.env.SHELL ?? '').endsWith('/fish') ? `fish_add_path "${written}"` : line
  },
}

/** Ends a process and waits for that, five seconds at most. */
export function stop({ id }) {
  try {
    process.kill(id)
    for (const until = Date.now() + 5000; Date.now() < until; ) {
      process.kill(id, 0)
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 100)
    }
    process.kill(id, 'SIGKILL')
  } catch (error) {
    // It has ended.
    if (error.code !== 'ESRCH') throw error
  }
}
