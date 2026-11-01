// Toolkit-free drawing primitives (GridCraft `chart::Prim` equivalent). Charts arrive as these and every painter
// (canvas, Skia, SVG) draws them the same way. Units are those of the owning drawing (CSS px for sheet charts).

/** Font request for a text primitive. */
export interface DrawFont { readonly family: string; readonly size: number; readonly bold: boolean; readonly italic: boolean }

/** One drawing primitive; colours are "#rrggbb" or "#rrggbbaa". */
export type DrawItem =
  | { readonly type: "rect"; readonly x: number; readonly y: number; readonly w: number; readonly h: number; readonly fill?: string; readonly stroke?: string; readonly strokeWidth?: number; readonly radius?: number }
  | { readonly type: "line"; readonly x1: number; readonly y1: number; readonly x2: number; readonly y2: number; readonly color: string; readonly width: number; readonly dash?: boolean }
  | { readonly type: "path"; readonly d: string; readonly fill?: string; readonly stroke?: string; readonly strokeWidth?: number }
  | { readonly type: "text"; readonly x: number; readonly y: number; readonly text: string; readonly font: DrawFont; readonly color: string; readonly width: number; readonly anchor?: "start" | "middle" | "end" }
  | { readonly type: "image"; readonly x: number; readonly y: number; readonly w: number; readonly h: number; readonly mime: string; readonly bytes: Uint8Array };

/** A drawing with its own size (e.g. a chart rendered at its anchor size). */
export interface Drawing { readonly width: number; readonly height: number; readonly items: readonly DrawItem[] }
