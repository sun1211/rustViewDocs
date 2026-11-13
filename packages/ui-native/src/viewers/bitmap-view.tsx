// Draws an engine bitmap with Skia (plan MOB-21): the RGBA pixels become an image without a PNG round trip. The sharpness invariant
// of the desktop viewer holds here: the bitmap is requested at the page's on-screen device pixels and drawn 1:1.
import { useEffect, useMemo, type ReactElement } from "react";
import { AlphaType, Canvas, ColorType, Image as SkiaImage, Skia, type SkImage } from "@shopify/react-native-skia";
import type { Bitmap } from "@viewdocs/core/domain";

/** Props of the bitmap view. */
export interface BitmapViewProps {
  readonly bitmap: Bitmap;
  /** Width and height on screen in density-independent pixels (the page box); the bitmap is stretched to it unless it matches. */
  readonly widthDp: number;
  readonly heightDp: number;
  readonly testID?: string;
}

/** Makes a Skia image from the pixels (straight alpha, as the engine produces); `undefined` when the pixels are not a valid image. */
export function makeSkiaImage(bitmap: Bitmap): SkImage | undefined {
  // 1. Skia copies the pixels into its own data object; the engine's array stays untouched and cacheable
  const data = Skia.Data.fromBytes(bitmap.rgba);
  const image = Skia.Image.MakeImage({ width: bitmap.width, height: bitmap.height, alphaType: AlphaType.Unpremul, colorType: ColorType.RGBA_8888 }, data, bitmap.width * 4);
  // 2. The data object is no longer needed once the image owns a copy (Skia keeps what it needs)
  data.dispose();
  // `MakeImage` answers a nullable value at this SDK boundary; core and the app only ever see `undefined`
  return image ?? undefined;
}

/** True when the bitmap has exactly the device pixels of the box, so it is drawn without resampling. */
export function isExactFit(bitmap: Bitmap, widthDp: number, heightDp: number, pixelRatio: number): boolean {
  return Math.abs(bitmap.width - widthDp * pixelRatio) < 0.51 && Math.abs(bitmap.height - heightDp * pixelRatio) < 0.51;
}

/** A canvas showing one bitmap. The image is released when the bitmap changes or the view goes away. */
export function BitmapView({ bitmap, widthDp, heightDp, testID }: BitmapViewProps): ReactElement {
  // One Skia image per bitmap; recreated only when the pixels change
  const image = useMemo(() => makeSkiaImage(bitmap), [bitmap]);
  // Free the native copy as soon as it is not shown any more instead of waiting for garbage collection
  useEffect(() => () => { image?.dispose(); }, [image]);
  return (
    <Canvas style={{ width: widthDp, height: heightDp }} testID={testID}>
      {renderImage(image, widthDp, heightDp)}
    </Canvas>
  );
}

/** The image, once it exists. */
function renderImage(image: SkImage | undefined, widthDp: number, heightDp: number): ReactElement | undefined {
  if (!image) return undefined;
  return <SkiaImage image={image} x={0} y={0} width={widthDp} height={heightDp} fit="fill" />;
}
