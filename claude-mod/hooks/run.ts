// Runs a `buddy` command that takes no text and answers with what it said.

import type { EngineInterface } from 'claude-code'

import type { Stage } from './follow'
import { summary } from './text'

/** These commands only add to a file. This is for a disk that hangs. */
export const LIMIT = 10_000

/** What to say if it did nothing, and what to add if nobody knows. */
type Words = { undone: string; unsure: string }

/** `command` is what to call it in the answer, and `args` are what the program gets. */
export async function tell(
  $: EngineInterface,
  { program, pet }: Stage,
  command: string,
  args: string[],
  { undone, unsure }: Words,
): Promise<string> {
  // Only the program that sends the stream, as for `buddy open`.
  if (program === null) return `${undone}: ${summary(pet).text}.`
  let result
  try {
    result = await $.process.run([program, ...args], { timeoutMs: LIMIT })
  } catch {
    return `\`buddy ${command}\` did not answer, so ${unsure}.`
  }
  const [said, told] = [result.stdout.trim(), result.stderr.trim()]
  // It can have worked although something else went wrong. The reason is on stderr then.
  if (result.exitCode === 0) return [said, told].filter(Boolean).join('\n')
  // An older program does not know the command or its option.
  if (result.exitCode === 2) return `${undone}: \`buddy ${command}\` did not work (is buddy up to date?).`
  return told || `\`buddy ${command}\` failed, so ${unsure}.`
}
