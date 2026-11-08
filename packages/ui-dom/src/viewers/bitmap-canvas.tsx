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
  /**
   * Device pixels per CSS pixel. When given, the canvas takes exactly the bitmap's size in device pixels (bitmap size / ratio), so every bitmap pixel is
   * one device pixel; without it CSS decides the size and the browser resamples whenever that is not the bitmap's size.
   */
  readonly pixelRatio?: number | undefined;
}

/** A canvas showing a bitmap: 1:1 on the device pixels when the pixel ratio is known, otherwise stretched to the size CSS gives it. */
export function BitmapCanvas({ bitmap, className, testId, pixelRatio }: BitmapCanvasProps): ReactElement {
  const [canvas, ref] = useElement<HTMLCanvasElement>();
  // Draw after layout so the canvas never shows a stale frame between render and paint
  useLayoutEffect(() => { if (canvas) drawBitmap(canvas, bitmap); }, [canvas, bitmap]);
  return <canvas ref={ref} className={className} style={getExactStyle(bitmap, pixelRatio)} data-testid={testId} />;
}

/** The CSS size that maps the bitmap onto whole device pixels; nothing when the ratio is unknown. */
function getExactStyle(bitmap: Bitmap, pixelRatio: number | undefined): { width: number; height: number } | undefined {
  if (pixelRatio === undefined) return undefined;
  return { width: bitmap.width / pixelRatio, height: bitmap.height / pixelRatio };
}
