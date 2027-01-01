// Runs `buddy note` for this session and says what became of the text, or of the notes that it ended. docs/notes.md explains it.

import type { EngineInterface } from 'claude-code'

import type { Stage } from './follow'
import { LIMIT, tell } from './run'
import { sessionId } from './session'
import { summary } from './text'

const USAGE = 'Type your note behind it, as in /pet-note check the lock file.'

const DONE_USAGE = 'Type /pet-note-done alone. It ends all notes of this session.'

/** Comes before the text wherever it is given back. `buddy note` ends its reason with it too, if it knows the text. */
const GIVEN_BACK = 'The text was:\n'

/**
 * Takes a note and answers with what `buddy note` said. The answer holds the text only if it may not be in the file,
 * because the model reads an answer that was given during a turn.
 */
export async function takeNote($: EngineInterface, stage: Stage, text: string): Promise<string> {
  if (text.trim() === '') return USAGE
  const giveBack = (reason: string) => `${reason} ${GIVEN_BACK}${text}`
  // Only the program that sends the stream, as for `buddy open`.
  if (stage.program === null) return giveBack(`Nothing was noted: ${summary(stage.pet).text}.`)
  const argv = [stage.program, 'note']
  const session = await sessionId($)
  // Without it, the note is a plain one, which is better than none.
  if (session !== null) argv.push(`--session=${session}`)

  let result
  try {
    // On stdin, a `-` at its start is no option, and the list of processes does not show it.
    result = await $.process.run(argv, { stdin: text, timeoutMs: LIMIT })
  } catch {
    return giveBack('`buddy note` did not answer, so your note may be missing.')
  }
  const told = result.stderr.trim()
  // A note can be in the file although something else went wrong. The reason is on stderr then.
  if (result.exitCode === 0) return [result.stdout.trim(), told].filter(Boolean).join('\n')
  // An older program does not know the command.
  if (result.exitCode === 2) return giveBack('Nothing was noted: `buddy note` did not work (is buddy up to date?).')
  if (told.includes(GIVEN_BACK)) return told
  return giveBack(told === '' ? '`buddy note` failed, so your note may be missing.' : `${told}.`)
}

/** Ends all notes of this session and answers with what `buddy note` said. */
export async function endNotes($: EngineInterface, stage: Stage, args: string): Promise<string> {
  // Somebody who types a text may want to end one note, or to take one.
  if (args.trim() !== '') return DONE_USAGE
  const session = await sessionId($)
  if (stage.program !== null && session === null) {
    return 'No note was ended: Claude Code did not give the ID of this session.'
  }
  return tell($, stage, 'note --done', ['note', '--done', `--session=${session}`], {
    undone: 'No note was ended',
    unsure: 'your notes may still be there',
  })
}
