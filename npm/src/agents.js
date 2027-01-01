// The agents that `buddy connect` knows. A test compares this list with `src/agent/` of the program.

import { existsSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'

const AGENTS = [
  { name: 'claude', title: 'Claude Code', variable: 'CLAUDE_CONFIG_DIR', folder: '.claude', knowsTilde: false, isOnWindows: true },
  { name: 'codex', title: 'Codex', variable: 'CODEX_HOME', folder: '.codex', knowsTilde: false, isOnWindows: false },
  { name: 'copilot', title: 'GitHub Copilot CLI', variable: 'COPILOT_HOME', folder: '.copilot', knowsTilde: false, isOnWindows: false },
  { name: 'qwen', title: 'Qwen Code', variable: 'QWEN_HOME', folder: '.qwen', knowsTilde: true, isOnWindows: false },
  { name: 'codebuddy', title: 'CodeBuddy Code', variable: 'CODEBUDDY_CONFIG_DIR', folder: '.codebuddy', knowsTilde: false, isOnWindows: false },
  { name: 'workbuddy', title: 'WorkBuddy', variable: 'WORKBUDDY_CONFIG_DIR', folder: '.workbuddy', knowsTilde: false, isOnWindows: false },
  { name: 'qwenwork', title: 'QwenWork', variable: undefined, folder: '.qwenwork', knowsTilde: false, isOnWindows: false },
  { name: 'hermes', title: 'Hermes Agent', variable: 'HERMES_HOME', folder: '.hermes', knowsTilde: false, isOnWindows: false },
]

export default AGENTS

/** Those that were used on this device, by the folder of their settings, and that Buddy can connect here. */
export function agentsHere() {
  return AGENTS.filter(
    agent => (agent.isOnWindows || process.platform !== 'win32') && existsSync(folderOf(agent)),
  )
}

/** The folder of its settings, as `buddy connect` finds it. */
function folderOf({ variable, folder, knowsTilde }) {
  const set = variable && process.env[variable]
  if (!set) return join(homedir(), folder)
  // The shell has not replaced it, as within quotes.
  return knowsTilde && /^~(\/|$)/.test(set) ? join(homedir(), set.slice(1)) : set
}
