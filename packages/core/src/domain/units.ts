// Coordinate spaces (convention §7): page/slide space in points (…Pt), device pixels (…Px), CSS pixels at 96 dpi for
// sheet geometry (…Css). The optional `__space` member is a phantom brand: values of different spaces cannot be mixed
// by accident, while plain literals still type-check where the space is obvious from the field name.

/** A point in page or slide space, in points (1/72 inch). */
export interface PointPt { readonly x: number; readonly y: number; readonly __space?: "pt" }
/** A size in points. */
export interface SizePt { readonly w: number; readonly h: number; readonly __space?: "pt" }
/** A rectangle in points (origin top-left). */
export interface RectPt { readonly x: number; readonly y: number; readonly w: number; readonly h: number; readonly __space?: "pt" }

/** A point in device pixels. */
export interface PointPx { readonly x: number; readonly y: number; readonly __space?: "px" }
/** A size in device pixels. */
export interface SizePx { readonly w: number; readonly h: number; readonly __space?: "px" }
/** A rectangle in device pixels. */
export interface RectPx { readonly x: number; readonly y: number; readonly w: number; readonly h: number; readonly __space?: "px" }

/** A point in CSS pixels at 96 dpi (sheet space). */
export interface PointCss { readonly x: number; readonly y: number; readonly __space?: "css" }
/** A rectangle in CSS pixels at 96 dpi (sheet space). */
export interface RectCss { readonly x: number; readonly y: number; readonly w: number; readonly h: number; readonly __space?: "css" }

/** Points per inch. */
export const PT_PER_INCH = 72;
/** CSS pixels per inch. */
export const CSS_PER_INCH = 96;
