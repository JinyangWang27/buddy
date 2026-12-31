// Runs `buddy evolve` and says what it said. docs/evolution.md explains it.

import type { EngineInterface } from 'claude-code'

import type { Stage } from './follow'
import { tell } from './run'

const USAGE = 'Type /pet-evolve alone. It does the next evolution that is ready.'

/** Does one step, the next one that is ready. The stream then brings the new form and its name. */
export async function evolve($: EngineInterface, stage: Stage, args: string): Promise<string> {
  // Whoever names a form may want another one than the next, and a step cannot be taken back.
  if (args.trim() !== '') return USAGE
  return tell($, stage, 'evolve', ['evolve'], {
    undone: 'Nothing evolved',
    unsure: 'your Buddy may not have evolved',
  })
}
