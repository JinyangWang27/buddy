// What the backend sends, and the part of Tauri's global API that the page uses.

export interface Bottle {
  urgent: boolean;
  id: string | null;
  here: boolean;
  at: number;
  lines: string[];
}

export interface State {
  waiting: number;
  /** Also those that `bottles` has no room for. */
  finished: number;
  working: number;
  bottles: Bottle[];
  incomplete: boolean;
  napping: boolean;
}

export interface Level {
  level: number;
  xp: number;
  level_xp: number;
  next_level_xp: number;
  rose: boolean;
}

/** Red, green and blue, from 0 to 255. */
export type Color = [number, number, number];

/** What there is around the pet: how strong each effect is, from 0 to 3, and in which colors. */
export interface Form {
  glow: number;
  aura: number;
  particles: number;
  /** The color of the glow right beside the pet, and that beyond. */
  rim: Color;
  halo: Color;
  /** Those of the aura and the particles. */
  colors: [Color, Color];
}

export type Image =
  | { kind: "frame"; width: number; height: number; pixels: string; sharp: boolean }
  | { kind: "picture"; id: number };

export interface Sides {
  across: "left" | "middle" | "right";
  bubble: "above" | "below";
  line: "above" | "below";
}

/** A window with a size of its own, where the pet stands in it, and how large the pet is. */
export interface Canvas {
  width: number;
  height: number;
  foot: [number, number];
  pet: [number, number];
}

export interface View {
  generation: number;
  phase: "starting" | "live" | "stale";
  reason: string | null;
  image: Image | null;
  name: string | null;
  level: Level | null;
  /** The milestone of this level, whether its evolution is ready, and what it unlocked, if it rose to it. */
  news: string | null;
  /** What to draw around the pet. Null with a `buddy` from before the effects. */
  form: Form | null;
  /** An evolution is ready. */
  ready: boolean;
  /** How far the star and the number of sessions move in from their usual places, in pixels of a species. All are 0 for
   * another pet, and with a `buddy` that does not say how the pet looks at rest. */
  inset: { left: number; top: number; right: number };
  /** The last evolution that the user did on this device, while its form shows. Each has a higher number than the one
   * before. */
  evolved: { number: number; milestone: string; burst: boolean } | null;
  /** Another number once the pet looks different, whatever it does. */
  look: number;
  /** The pet does not show, by the menu or by `buddy desktop off`. */
  hidden: boolean;
  state: State | null;
  line: string | null;
  sides: Sides;
  canvas: Canvas | null;
  dragging: boolean;
  size: number;
  /** While the user gives the pet another size, the height to keep room for. */
  room: number | null;
}

export interface Picture {
  generation: number;
  id: number;
  width: number;
  height: number;
  pixels: string;
}

/** The pet at rest in one form, and what `View` says of it. */
export interface Look {
  image: Image & { kind: "frame" };
  form: Form;
  inset: View["inset"];
}

/** An evolution to play once more. */
export interface Again {
  milestone: string;
  burst: boolean;
  before: Look;
  after: Look;
}

/** What the page knows and motions go by. A motion that needs to know more gets a field here. */
export interface Signals {
  dragging: boolean;
  /** A session waits for the user. */
  waiting: boolean;
  /** The stream is live. */
  live: boolean;
  /** The stream is live and the Buddy does not nap. */
  awake: boolean;
  /** The cursor is on the pet, or holds it. */
  touched: boolean;
  /** When the last session finished, by its own clock and as far as a bottle told it. Null before the first state. An
   * older one that turns up later, as by a sync, does not count. */
  finished: number | null;
  /** How often the level rose. */
  rises: number;
  /** Grows by one now and then, for motions without another reason. */
  beats: number;
  /** The user has set the system to reduce motion. */
  reduced: boolean;
}

/** The effects of one moment. */
export interface Scene {
  form: Form;
  /** For what moves, in seconds from any start. */
  time: number;
  /** How much of a burst is over, from 0 to 1, or null without one. */
  burst: number | null;
}

/** The cells that a pet fills. */
export interface Silhouette {
  width: number;
  /** Cells to a unit of `motion.js`. */
  scale: number;
  /** Row by row from the top, 1 or 0. */
  filled: Uint8Array;
}

export interface Motion {
  name: string;
  /** A motion that is called ends one that runs with a lower priority. */
  priority: number;
  /** It answers the user's own hand, so it also moves a pet while a session waits. */
  isByHand: boolean;
  /** Whether the change from one look at the signals to the next calls for it. */
  starts(before: Signals, now: Signals): boolean;
  /** The pose after it has run for some milliseconds, or null once it is over. */
  pose(elapsed: number, now: Signals): Pose | null;
}

/** How the picture is bent, in units of `UNITS` in `motion.js`. */
export interface Pose {
  /** How far the feet are over the ground. */
  lift: number;
  /** The height, as a part of that at rest. */
  height: number;
  /** How far the head is moved to the right. */
  lean: number;
  /** How far the feet are moved to the right. */
  swing: number;
}

export interface Outcome {
  lines: string[];
  /** What the user noted for this session, the oldest first. */
  notes: string[];
  /** About the jump, or what to do. */
  note: string | null;
  /** What the opening earned, or 0. */
  xp: number;
}

/** A session that a note can be taken for. */
export interface NoteSession {
  id: string;
  /** Its folder and its name. */
  text: string;
  /** What it does and since when. */
  state: string;
  /** The path of the folder in the list that it belongs to, if any. */
  folder?: string;
}

/** A folder that the user added to the list. */
export interface NoteFolder {
  path: string;
  /** The last part of the path, or more if two read alike. */
  text: string;
  /** Only the page says it, of one that was chosen and is gone from the list. */
  isGone?: boolean;
}

/** What a note can be taken for. */
export interface NoteList {
  sessions: NoteSession[];
  /** Missing if nobody knows them, as with an older `buddy`. */
  folders?: NoteFolder[];
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

declare global {
  interface Window {
    __TAURI__: {
      core: {
        invoke(command: string, args?: Record<string, unknown>): Promise<unknown>;
        /** What the app sends to the page that gave it this with a command. */
        Channel: new <T>(onmessage: (message: T) => void) => object;
      };
      event: { listen<T>(event: string, handler: (event: { payload: T }) => void): Promise<() => void> };
    };
  }
}
