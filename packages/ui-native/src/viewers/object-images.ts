// Pictures and charts of a sheet as Skia images, keyed like the painter looks them up (`image:<i>`, `chart:<i>`). Pictures are decoded
// from the file's own bytes; charts are drawn by core's `drawingToSvg` and rasterised once at the screen's pixel density.
import { PixelRatio } from "react-native";
import { Skia, type SkImage } from "@shopify/react-native-skia";
import type { SheetObjects } from "@viewdocs/core/domain";
import { drawingToSvg } from "@viewdocs/core/features";

/** Decodes a picture's bytes; `undefined` when they are not an image Skia can read. */
function decodePicture(bytes: Uint8Array): SkImage | undefined {
  // The data object is only needed while decoding: the image keeps what it needs
  const data = Skia.Data.fromBytes(bytes);
  const image = Skia.Image.MakeImageFromEncoded(data);
  data.dispose();
  // The SDK answers a nullable value; the app only ever sees `undefined`
  return image ?? undefined;
}

/** Rasterises a chart's SVG at the screen's density; `undefined` when the drawing cannot be turned into an image. */
function rasteriseChart(svgText: string, widthDp: number, heightDp: number): SkImage | undefined {
  // A chart that fails to rasterise is left out: the sheet still shows its cells
  const svg = Skia.SVG.MakeFromString(svgText);
  if (!svg) return undefined;
  // A surface of the chart's size in device pixels, so the chart is sharp when drawn 1:1
  const scale = PixelRatio.get();
  const surface = Skia.Surface.MakeOffscreen(Math.max(1, Math.ceil(widthDp * scale)), Math.max(1, Math.ceil(heightDp * scale)));
  if (!surface) return undefined;
  const canvas = surface.getCanvas();
  canvas.scale(scale, scale);
  canvas.drawSvg(svg, widthDp, heightDp);
  surface.flush();
  return surface.makeImageSnapshot();
}

/** Builds the image map for a sheet's objects; objects that cannot be drawn are left out (the sheet still shows). */
export function loadObjectImages(objects: SheetObjects): ReadonlyMap<string, SkImage> {
  const out = new Map<string, SkImage>();
  // 1. Pictures
  objects.images.forEach((image, i) => {
    const decoded = decodePicture(image.bytes);
    if (decoded) out.set(`image:${i}`, decoded);
  });
  // 2. Charts
  objects.charts.forEach((chart, i) => {
    const img = rasteriseChart(drawingToSvg(chart.drawing), chart.rect.w, chart.rect.h);
    if (img) out.set(`chart:${i}`, img);
  });
  return out;
}
