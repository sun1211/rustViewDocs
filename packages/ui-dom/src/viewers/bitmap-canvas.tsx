// Draws an engine bitmap (straight-alpha RGBA) on a canvas. The pixels are wrapped, not copied.
import { useLayoutEffect, type ReactElement } from "react";
import type { Bitmap } from "@viewdocs/core/domain";
import { useElement } from "../dom-hooks.js";

/** Paints `bitmap` onto `canvas`, resizing the canvas to the bitmap. */
export function drawBitmap(canvas: HTMLCanvasElement, bitmap: Bitmap): void {
  // 1. Resize only when needed: assigning width/height clears the canvas and costs a reallocation
  if (canvas.width !== bitmap.width) canvas.width = bitmap.width;
  if (canvas.height !== bitmap.height) canvas.height = bitmap.height;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  // 2. View the bitmap's bytes as ImageData without copying (the buffer is an ArrayBuffer, never shared memory)
  // Boundary cast: `Uint8Array.buffer` is typed ArrayBufferLike but bitmaps from the engine are plain ArrayBuffers
  const data = new Uint8ClampedArray(bitmap.rgba.buffer as ArrayBuffer, bitmap.rgba.byteOffset, bitmap.width * bitmap.height * 4);
  ctx.putImageData(new ImageData(data, bitmap.width, bitmap.height), 0, 0);
}

/** Props of the canvas. */
export interface BitmapCanvasProps {
  readonly bitmap: Bitmap;
  readonly className?: string | undefined;
  readonly testId?: string | undefined;
}

/** A canvas showing a bitmap, sized by CSS (the bitmap's pixels map to device pixels). */
export function BitmapCanvas({ bitmap, className, testId }: BitmapCanvasProps): ReactElement {
  const [canvas, ref] = useElement<HTMLCanvasElement>();
  // Draw after layout so the canvas never shows a stale frame between render and paint
  useLayoutEffect(() => { if (canvas) drawBitmap(canvas, bitmap); }, [canvas, bitmap]);
  return <canvas ref={ref} className={className} data-testid={testId} />;
}
