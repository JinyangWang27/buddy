// What the backend sends, and the part of Tauri's global API that the page uses.

export interface Bottle {
  urgent: boolean;
  at: number;
  lines: string[];
}

export interface State {
  waiting: number;
  working: number;
  bottles: Bottle[];
  incomplete: boolean;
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

export interface View {
  generation: number;
  phase: "starting" | "live" | "stale";
  reason: string | null;
  image: Image | null;
  name: string | null;
  level: Level | null;
  state: State | null;
  line: string | null;
  sides: Sides;
  dragging: boolean;
  size: number;
}

export interface Picture {
  generation: number;
  id: number;
  width: number;
  height: number;
  pixels: string;
}

export interface Outcome {
  lines: string[];
  note: string | null;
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
      window: { getCurrentWindow(): { startDragging(): Promise<void> } };
    };
  }
}
