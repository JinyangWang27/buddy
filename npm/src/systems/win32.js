import { spawn, spawnSync } from 'node:child_process'
import { rmdir } from 'node:fs/promises'
import { homedir } from 'node:os'
import { join } from 'node:path'

import { isNoPet } from '../programs.js'
import { IDENTIFIER } from './identifier.js'

/** Windows on ARM runs programs for x64 too. */
const ARCHS = ['x64', 'arm64']

const WHY_NO_START =
  'If Smart App Control is on, Windows refuses programs that are not signed, and has no exception for one.'

export function win32(arch) {
  if (!ARCHS.includes(arch)) return null
  const home = homedir()
  const local = process.env.LOCALAPPDATA || join(home, 'AppData/Local')
  const roaming = process.env.APPDATA || join(home, 'AppData/Roaming')
  // Both names are such that no other app would have them. Installers of others put an app called Buddy in Programs/Buddy.
  const folder = join(local, 'Programs/buddy-desktop')
  const pet = join(folder, 'buddy-desktop.exe')
  const link = join(roaming, 'Microsoft/Windows/Start Menu/Programs/Buddy desktop pet.lnk')
  return {
    program: 'buddy.exe',
    programFolder: join(home, '.local/bin'),
    usualFolders: [join(home, '.cargo/bin'), join(home, '.local/bin')],
    programTarget: 'x86_64-pc-windows-msvc',
    petTarget: 'x86_64-pc-windows-msvc',
    ending: '.zip',
    // The one of Windows, which reads zip files. Git brings another tar, which does not.
    tar: join(process.env.SystemRoot || 'C:/Windows', 'System32/tar.exe'),
    pet,
    places: [link, pet],
    // Nothing but the pet belongs there, but if something does, it stays.
    tidy: () => rmdir(folder).catch(() => {}),
    petFiles: unpacked => [{ from: join(unpacked, 'buddy-desktop.exe'), to: pet }],
    addToMenu() {
      try {
        powershell(
          `$link = (New-Object -ComObject WScript.Shell).CreateShortcut($env:BUDDY_LINK)
           $link.TargetPath = $env:BUDDY_PET
           $link.WorkingDirectory = $env:USERPROFILE
           $link.Save()`,
          { BUDDY_LINK: link, BUDDY_PET: pet },
        )
      } catch (error) {
        return `The pet has no entry in the Start menu: ${error.message}`
      }
    },
    foreignPet: () => (isNoPet(pet) ? pet : null),
    problems: () => [],
    // PowerShell writes in the code page of the system, which may lack letters of the user's name.
    running: () =>
      powershell(`Get-Process buddy-desktop -ErrorAction Ignore | ForEach-Object {
          "$($_.Id) $([Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes([string]$_.Path)))"
        }`)
        .split(/\r?\n/)
        .flatMap(line => {
          const [, id, file] = /^(\d+) (.+)$/.exec(line) ?? []
          return id ? [{ id: Number(id), file: Buffer.from(file, 'base64').toString() }] : []
        }),
    stop: ({ id }) => void powershell(`Stop-Process -Id ${id} -Force -ErrorAction Ignore; Wait-Process -Id ${id} -Timeout 5 -ErrorAction Ignore`),
    start() {
      let end = null
      const child = spawn(pet, [], { detached: true, stdio: 'ignore', cwd: home })
      child.unref()
      child.on('error', error => (end = `${error.message}. ${WHY_NO_START}`))
      child.on('exit', () => (end = ''))
      return () => end
    },
    whyNoStart: WHY_NO_START,
    howToStart: 'open Buddy desktop pet from the Start menu',
    shellName: 'PowerShell',
    async loginEntry() {
      powershell(
        `$run = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run'
         $entry = (Get-ItemProperty $run -Name Buddy -ErrorAction Ignore).Buddy
         if ($entry -and $entry.Contains($env:BUDDY_PET)) { Remove-ItemProperty $run -Name Buddy }`,
        { BUDDY_PET: pet },
      )
    },
    webData: [join(local, IDENTIFIER)],
    settings: join(roaming, IDENTIFIER),
    quoted: file => `& '${file.replaceAll("'", "''")}'`,
    addToPath: path =>
      `[Environment]::SetEnvironmentVariable('Path', [Environment]::GetEnvironmentVariable('Path', 'User') + ';${path.replaceAll("'", "''")}', 'User')`,
  }
}

/** Runs a few lines in the PowerShell that each Windows has. Paths go by variables, so that nothing has to be quoted. */
function powershell(script, variables = {}) {
  const args = ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-Command', `$ErrorActionPreference = 'Stop'\n${script}\nexit 0`]
  // PowerShell 7 names the folders of its own modules there, which this older one cannot load.
  const env = { ...process.env, ...variables, PSModulePath: undefined }
  const { status, stdout, stderr, error } = spawnSync('powershell.exe', args, { encoding: 'utf8', windowsHide: true, env })
  if (status !== 0) throw error ?? new Error(`PowerShell failed: ${stderr}`)
  return stdout
}
