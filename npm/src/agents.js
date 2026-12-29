// The agents that `buddy connect` knows. A test compares this list with `src/agent/` of the program.

import { existsSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'

const AGENTS = [
  { name: 'claude', title: 'Claude Code', variable: 'CLAUDE_CONFIG_DIR', folder: '.claude', isOnWindows: true },
  { name: 'codex', title: 'Codex', variable: 'CODEX_HOME', folder: '.codex', isOnWindows: false },
  { name: 'copilot', title: 'GitHub Copilot CLI', variable: 'COPILOT_HOME', folder: '.copilot', isOnWindows: false },
  { name: 'qwen', title: 'Qwen Code', variable: 'QWEN_HOME', folder: '.qwen', isOnWindows: false },
]

export default AGENTS

/** Those that were used on this device, by the folder of their settings, and that Buddy can connect here. */
export function agentsHere() {
  return AGENTS.filter(
    agent =>
      (agent.isOnWindows || process.platform !== 'win32') &&
      existsSync(process.env[agent.variable] || join(homedir(), agent.folder)),
  )
}
