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
  /** The milestone of this level and what it unlocked, if it rose to it. */
  news: string | null;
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

/** What the page knows and motions go by. A motion that needs to know more gets a field here. */
export interface Signals {
  dragging: boolean;
  /** A session waits for the user. */
  waiting: boolean;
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
  note: string | null;
  /** What the opening earned, or 0. */
  xp: number;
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
      core: { invoke(command: string, args?: Record<string, unknown>): Promise<unknown> };
      event: { listen<T>(event: string, handler: (event: { payload: T }) => void): Promise<() => void> };
    };
  }
}
