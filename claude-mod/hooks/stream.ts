// Reads the stream of `buddy frames`: one JSON object per line. docs/integration-reference.md has the format.

/** An unopened bottle, as `buddy frames` sends it. */
export type Bottle = {
  urgent: boolean
  /** Milliseconds since the Unix epoch. */
  at: number
  /** The text from complete to shortest. */
  lines: string[]
  /** The notes of its session, the oldest first. Left out if there is none, and by versions from before them. */
  notes?: string[]
}

/** What the sessions are doing, as `buddy frames` sends it. Bottles come most urgent first. */
export type News = {
  waiting: number
  working: number
  bottles: Bottle[]
  /** Part of the event logs cannot be read, so the rest may be too little. */
  isIncomplete: boolean
  /** The notes of the session itself, once its turn has ended and until it goes on. `bottles` leaves out its own. */
  notes: string[]
}

/** How far the Buddy has come, as `buddy frames` sends it. */
export type Level = {
  level: number
  xp: number
  /** The total at which this level started. */
  start: number
  /** The total at which the next one starts. */
  next: number
}

/**
 * The form that is drawn, as `buddy frames` sends it: the one that the Buddy has, or one that the user chose. Its
 * effects are for other views.
 */
export type Form = {
  /** Only to tell one form from another. */
  key: string
  title: string
  /** The names of the evolutions that are ready, the next one first. Empty also with versions from before it. */
  ready: string[]
}

export type Picture = {
  width: number
  height: number
  /** Red, green, blue and alpha of each pixel, row by row from the top. */
  pixels: Uint8Array
  /** The same in base64, as `Image` takes them. */
  rgba: string
  /** A detailed picture of the user's own pet. A species is made of a few large pixels instead. */
  isPainted: boolean
}

export type Message =
  | { type: 'frame'; picture: Picture }
  | { type: 'state'; news: News }
  /** `rose` says that this level was reached just now, and `milestone` names the one that this crossed. */
  | { type: 'level'; level: Level; rose: boolean; milestone: string | null }
  /**
   * `milestone` names the evolution that brought this form, if the user started it on this device just now. The form is
   * `null` if it cannot be read, and is then as with a version from before it.
   */
  | { type: 'form'; form: Form | null; milestone: string | null }
  /** What the Buddy is called, or `null` if there is none any more. */
  | { type: 'buddy'; name: string | null }
  /** Something the user should know. An empty text takes back the last one. */
  | { type: 'notice'; text: string }

const VERSION = 1
/**
 * In bytes, without the end of the line. A picture of a pet takes up to 213 thousand. Far beyond that, it is not Buddy
 * that writes. tests/contract/shared.json holds it for the desktop pet too.
 */
const LONGEST_LINE = 512 * 1024

/** The largest picture, the most bytes of pixels that are kept, and the most bottles. The same file holds these. */
const WIDEST = 192
const HIGHEST = 208
const MOST_PIXELS = 48 * 1024 * 1024
const MOST_BOTTLES = 200

/** Whether the line has more bytes than that in UTF-8. */
function isTooLong(line: string): boolean {
  // Each unit of a string is one to three bytes, so most lines need not be counted.
  if (line.length > LONGEST_LINE || 3 * line.length <= LONGEST_LINE) return line.length > LONGEST_LINE
  let bytes = 0
  for (let i = 0; i < line.length; i++) {
    const unit = line.charCodeAt(i)
    // A character of four bytes is two units.
    const isHalf = unit >= 0xd800 && unit <= 0xdfff
    bytes += unit < 0x80 ? 1 : unit < 0x800 || isHalf ? 2 : 3
  }
  return bytes > LONGEST_LINE
}

/** Turns pieces of output, cut anywhere, into messages. Throws on anything that is not Buddy's stream. */
export class Lines {
  private rest = ''
  /** Pictures are sent once and shown by their ID, always as the same object. Those of another pet replace them. */
  private pictures = new Map<number, Picture>()

  push(text: string): Message[] {
    const lines = (this.rest + text).split('\n')
    this.rest = lines.pop() ?? ''
    // Also one that came whole, so that it does not depend on how the output was cut.
    if (isTooLong(this.rest) || lines.some(isTooLong)) throw new Error('endless line')
    return lines.map(line => this.parse(line)).filter(message => message !== null)
  }

  private kept(): number {
    let bytes = 0
    for (const { pixels } of this.pictures.values()) bytes += pixels.length
    return bytes
  }

  /** `null` is a message without news, or of a type this version of the mod does not know. */
  private parse(line: string): Message | null {
    const message = JSON.parse(line)
    if (message.v !== VERSION) throw new Error(`unknown version ${message.v}`)
    switch (message.type) {
      case 'frame':
        return { type: 'frame', picture: picture(message, false) }
      case 'picture':
        if (!isCount(message.id)) throw new Error('picture without an ID')
        this.pictures.set(message.id, picture(message, true))
        if (this.kept() > MOST_PIXELS) throw new Error('too many pictures')
        return null
      case 'show': {
        const shown = this.pictures.get(message.picture)
        if (shown === undefined) throw new Error('unknown picture')
        return { type: 'frame', picture: shown }
      }
      case 'notice':
        if (typeof message.text !== 'string') throw new Error('notice without text')
        return { type: 'notice', text: message.text }
      case 'buddy':
        if (message.name !== null && typeof message.name !== 'string') throw new Error('Buddy without a name')
        return { type: 'buddy', name: message.name === null ? null : plainName(message.name) }
      case 'state': {
        const { waiting, working, bottles, notes = [] } = message
        // Only sent if it is so, and not by versions from before it.
        const isIncomplete = message.incomplete === true
        const areBottles = Array.isArray(bottles) && bottles.length <= MOST_BOTTLES && bottles.every(isBottle)
        if (!isCount(waiting) || !isCount(working) || !areBottles || !isText(notes)) {
          throw new Error('state of the wrong shape')
        }
        return { type: 'state', news: { waiting, working, bottles, isIncomplete, notes } }
      }
      case 'level': {
        const { level, xp, level_xp: start, next_level_xp: next, rose, milestone = null } = message
        const areCounts = [level, xp, start, next].every(isCount)
        if (!areCounts || !(start <= xp && xp < next) || typeof rose !== 'boolean') {
          throw new Error('level of the wrong shape')
        }
        // Left out if none was crossed, and by versions from before it. `null` is the same.
        if (milestone !== null && typeof milestone !== 'string') throw new Error('milestone without a name')
        return { type: 'level', level: { level, xp, start, next }, rose, milestone: milestone && plainName(milestone) }
      }
      case 'form': {
        // Never thrown for: the pet does without a title and a mark, as it did before there were forms.
        const [key, title] = [message.key, nameIn(message.title)]
        const form = typeof key === 'string' && title !== null ? { key, title, ready: readyIn(message.ready) } : null
        return { type: 'form', form, milestone: nameIn(message.milestone) }
      }
      default:
        return null
    }
  }
}

/** Characters in the key of a form, by the event `evolved`. */
const LONGEST_KEY = 32

/**
 * The names of the evolutions that are ready. The list ends before the first entry that cannot be read, as in the
 * desktop pet, because what follows is not the next one.
 */
function readyIn(value: unknown): string[] {
  const names: string[] = []
  for (const entry of Array.isArray(value) ? value : []) {
    const { key, milestone } = (entry ?? {}) as Record<string, unknown>
    const name = nameIn(milestone)
    if (typeof key !== 'string' || key === '' || [...key].length > LONGEST_KEY || name === null) break
    names.push(name)
  }
  return names
}

const nameIn = (value: unknown) => (typeof value === 'string' ? plainName(value) : null)

/** Characters in a name, as in the program. */
const LONGEST_NAME = 32
/** Control characters, halves of characters, line breaks, and what turns the direction of the text around it. */
const UNSAFE = /[\p{Cc}\p{Cs}\u061c\u200e\u200f\u2028-\u202e\u2066-\u2069]/gu

/** A name that is safe to show, or `null` if nothing is left of it. The program checks it too. */
function plainName(name: string): string | null {
  return [...name.replace(UNSAFE, '')].slice(0, LONGEST_NAME).join('').trim() || null
}

function picture(message: Record<string, unknown>, isPainted: boolean): Picture {
  const { width, height, pixels: rgba } = message
  if (!isCount(width) || !isCount(height) || width * height === 0) throw new Error('picture without a size')
  if (width > WIDEST || height > HIGHEST) throw new Error('picture that is too large')
  const pixels = Uint8Array.from(atob(String(rgba)), byte => byte.charCodeAt(0))
  if (pixels.length !== width * height * 4) throw new Error('picture of the wrong size')
  return { width, height, pixels, rgba: String(rgba), isPainted }
}

const isCount = (value: unknown): value is number => Number.isSafeInteger(value) && (value as number) >= 0

const isText = (value: unknown): value is string[] =>
  Array.isArray(value) && value.every(line => typeof line === 'string')

function isBottle(value: unknown): value is Bottle {
  if (typeof value !== 'object' || value === null) return false
  const { urgent, at, lines, notes = [] } = value as Record<string, unknown>
  return typeof urgent === 'boolean' && typeof at === 'number' && isText(lines) && isText(notes)
}
