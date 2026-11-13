// Loads one picture of a sheet (a chart drawing or an embedded image) into an image element. The browser fetches a blob URL a moment
// after `src` is set, so revoking the URL straight away (when the sheet changes while the picture is still loading) made the fetch
// fail with "ERR_FILE_NOT_FOUND" in the console. The URL is revoked only once the load has finished, whichever way it ended.

/** Starts loading `url`; `onReady` gets the image when it has loaded. A URL the caller made (`owned`) is revoked when the load settles. */
export function loadObjectImage(url: string, owned: boolean, onReady: (image: HTMLImageElement) => void, make: () => HTMLImageElement = () => new Image()): void {
  // 1. A blob URL is given back after the load, not before: the browser may not have started fetching it yet
  const image = make();
  const release = (): void => { if (owned) URL.revokeObjectURL(url); };
  // 2. A loaded image keeps its own decoded pixels, so the URL is no longer needed; a failed one is released too
  image.onload = () => { release(); onReady(image); };
  image.onerror = release;
  image.src = url;
}
