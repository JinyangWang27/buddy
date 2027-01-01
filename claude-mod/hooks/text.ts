import type { Pet, Told } from './follow'
import type { Form, Level } from './stream'

export type Line = { text: string; isWaiting: boolean }

const WIDE = /[\u1100-\u115f\u2e80-\ua4cf\uac00-\ud7a3\uf900-\ufaff\ufe30-\ufe6f\uff00-\uff60]|\p{Emoji_Presentation}/u

/** Columns a text takes, close enough to choose between versions of a line. */
export const widthOf = (text: string) => [...text].reduce((sum, char) => sum + (WIDE.test(char) ? 2 : 1), 0)

/** What to call it. */
export const nameOf = (pet: Pet) => (pet.link === 'live' && pet.name) || 'Buddy'

/** The columns a name gets where space is short, even if the text beside it is cut for that: those of `Buddy`. */
const LEAST_NAME = 5
/** More than this it does not get in one line with other text. */
const MOST_NAME = 12

/** Starts a line about the pet. The name is cut to the columns that are left. */
export function prefix(pet: Pet, columns: number): string {
  const room = Math.min(MOST_NAME, Math.max(LEAST_NAME, columns - ': '.length))
  return `${cut(nameOf(pet), room)}: `
}

/** As much of a text as these columns hold, with a mark at the end if that is not all. */
function cut(text: string, columns: number): string {
  if (widthOf(text) <= columns) return text
  let short = ''
  for (const char of text) {
    if (widthOf(short + char) >= columns) break
    short += char
  }
  return `${short.trimEnd()}…`
}

/** The columns of the shortest one. */
export const LEAST_PREFIX = LEAST_NAME + ': '.length

const TROUBLE = {
  starting: 'waking up',
  missing: 'buddy not found, install it or set its path in /config',
  failing: '`buddy frames` stopped, trying again (is buddy up to date?)',
}

/** Everything in one line, for places without room for more. */
export function summary(pet: Pet): Line {
  if (pet.link !== 'live') return { text: TROUBLE[pet.link], isWaiting: false }
  const { waiting, working, bottles, isIncomplete } = pet.news
  const finished = bottles.filter(bottle => !bottle.urgent).length
  const parts = [
    waiting > 0 ? `${waiting} waiting for you` : finished === 0 && 'nothing waiting',
    finished > 0 && `${finished} finished`,
    working > 0 && `${working} working`,
    isIncomplete && 'some logs unread',
  ]
  return { text: parts.filter(Boolean).join(' · '), isWaiting: waiting > 0 }
}

/** The summary for a band of one line, which only counts the notes of its session. They are the first to be cut. */
export function shortSummary(pet: Pet): Line {
  const line = summary(pet)
  const count = pet.link === 'live' ? pet.news.notes.length : 0
  if (count === 0) return line
  return { ...line, text: `${line.text} · ${count} ${count === 1 ? 'note' : 'notes'}` }
}

/** Whether opening leads anywhere: to a bottle, or back to a session that still waits. */
export const canOpen = (pet: Pet) => pet.link === 'live' && (pet.news.bottles.length > 0 || pet.news.waiting > 0)

/** Its reason after the colon stands alone where space is short, see `noticeFor`. */
const UNREAD = '`buddy status` says more: some logs unread'

/** What to write beside the pet: its news with the notes that have room, then a notice if there is one. */
export function lines(pet: Pet & { link: 'live' }, columns: number, rows: number): Line[] {
  // Without bottles, the summary says it already.
  const isUnread = pet.news.isIncomplete && pet.news.bottles.length > 0
  const notice = isUnread ? UNREAD : pet.notice
  if (notice === null || rows < 2) return newsLines(pet, columns, rows)
  return [...newsLines(pet, columns, rows - 1), { text: noticeFor(notice, columns), isWaiting: false }]
}

/**
 * The bottles, and in the rows they leave, the notes: each below its bottle, and those of the session itself at the end.
 * These get their rows first, because no bottle here will bring them.
 */
function newsLines(pet: Pet & { link: 'live' }, columns: number, rows: number): Line[] {
  const { bottles, notes } = pet.news
  const shown = bottleLines(pet, columns, rows)
  const own = noteLines(notes, '', columns, rows - shown.length)
  let rest = rows - shown.length - own.length
  const news = shown.flatMap((line, i) => {
    const below = noteLines(bottles[i]?.notes ?? [], '  ', columns, rest)
    rest -= below.length
    return [line, ...below]
  })
  return [...news, ...own]
}

/** One line per note, as far as the rows go. The last says how many more there are. */
function noteLines(notes: string[], indent: string, columns: number, rows: number): Line[] {
  const shown = notes.slice(0, Math.max(0, rows))
  const rest = notes.length - shown.length
  return shown.map((note, i) => {
    const more = rest > 0 && i === shown.length - 1 ? ` · +${rest} more` : ''
    return { text: cut(`${indent}note: ${note}`, columns - widthOf(more)) + more, isWaiting: false }
  })
}

/** The whole notice where it fits, else only the reason, which follows its first colon. */
function noticeFor(notice: string, columns: number): string {
  const reason = notice.indexOf(': ')
  return widthOf(notice) <= columns || reason < 0 ? notice : notice.slice(reason + 2)
}

/** One line per bottle, or the summary without any. What does not fit in `rows` is counted in the last. */
function bottleLines(pet: Pet & { link: 'live' }, columns: number, rows: number): Line[] {
  const { bottles } = pet.news
  if (bottles.length === 0) return [summary(pet)]
  const isTooMany = bottles.length > rows
  const shown = isTooMany ? bottles.slice(0, Math.max(0, rows - 1)) : bottles
  const texts = shown.map(({ urgent, lines }) => ({
    text: lines.find(line => widthOf(line) <= columns) ?? lines.at(-1) ?? '',
    isWaiting: urgent,
  }))
  if (!isTooMany) return texts
  const rest = bottles.slice(shown.length)
  return [...texts, { text: `+${rest.length} more`, isWaiting: rest.some(bottle => bottle.urgent) }]
}

/** Steps of the bar beside the level, as in `buddy watch`. */
const STEPS = 8

/** Stands behind the level while an evolution is ready. */
export const markOf = (form: Form | null) => (form && form.ready.length > 0 ? ' ✦' : '')

/** One way to write the level, or the news in its place. */
export type LevelText = { text: string; isNews: boolean }

/**
 * The level with the mark and a bar of the way to the next one, from complete to shortest. Before these comes what was
 * told a moment ago, for as long as it is still so. Without room for the name of an evolution, the level stays.
 */
export function levelTexts({ level, xp, start, next }: Level, form: Form | null, told: Told | null): LevelText[] {
  const mark = markOf(form)
  const steps = Math.floor(((xp - start) * STEPS) / (next - start))
  const short = [`Lv ${level}${mark}`, `Lv ${level}`]
  const calm = [`${short[0]} ${'▰'.repeat(steps)}${'▱'.repeat(STEPS - steps)}`, ...short]
  const news: string[] = []
  if (told && 'form' in told) {
    if (told.form === form?.key) news.push(told.milestone + mark, told.milestone)
  } else if (told?.level === level) {
    const { milestone } = told
    if (milestone) news.push(`Level ${level} · ${milestone}${form?.ready.includes(milestone) ? ' ready' : mark}`)
    news.push(`Level ${level}!${mark}`, `Level ${level}!`, ...short)
  }
  return [...news.map(text => ({ text, isNews: true })), ...calm.map(text => ({ text, isNews: false }))]
}

/** The first of them that fits. */
export const fitting = (texts: LevelText[], columns: number) => texts.find(({ text }) => widthOf(text) <= columns)

export const xpText = ({ level, xp, next }: Level) => `${xp} XP, ${next - xp} more for level ${level + 1}`
