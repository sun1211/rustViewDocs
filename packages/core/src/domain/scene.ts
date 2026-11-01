// Scene = vector display list produced by an engine for one page or slide.
// Units are points for Word/Slides. Colours are "#rrggbb" or "#rrggbbaa".

export interface FontSpec { family: string; size: number; bold: boolean; italic: boolean }

export type SceneItem =
  | { type: "rect"; x: number; y: number; w: number; h: number; fill?: string; stroke?: string; strokeWidth?: number; radius?: number }
  | { type: "line"; x1: number; y1: number; x2: number; y2: number; color: string; width: number; dash?: boolean }
  | { type: "path"; d: string; fill?: string; stroke?: string; strokeWidth?: number }
  | {
      type: "text"; x: number; y: number; text: string; font: FontSpec; color: string;
      /** Measured advance width, used by painters that need to underline or hit-test. */
      width: number; underline?: boolean; strike?: boolean; anchor?: "start" | "middle" | "end";
    }
  | { type: "image"; x: number; y: number; w: number; h: number; mime: string; bytes: Uint8Array };

export interface Scene { width: number; height: number; background?: string; items: SceneItem[] }

/** Measures text advance in points. Hosts inject a canvas-backed implementation. */
export interface TextMeasurer { measure(text: string, font: FontSpec): number }
