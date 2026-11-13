// [F-UI-19] A sheet picture's blob URL is given back only after its load has finished (never while the browser may still be about to
// fetch it), whichever way the load ended; URLs the caller did not make (data URLs) are never revoked.
import { afterEach, describe, expect, it, vi } from "vitest";
import { loadObjectImage } from "../src/viewers/object-images.js";

/** An image element that does nothing until the test finishes its load by hand. */
function fakeImage(): HTMLImageElement & { finish(ok: boolean): void } {
  // Boundary cast: only `onload`, `onerror` and `src` are used by the loader
  const image = { onload: undefined as undefined | (() => void), onerror: undefined as undefined | (() => void), src: "" };
  const finish = (ok: boolean): void => { (ok ? image.onload : image.onerror)?.(); };
  return Object.assign(image, { finish }) as unknown as HTMLImageElement & { finish(ok: boolean): void };
}

describe("loading a sheet picture", () => {
  afterEach(() => { vi.restoreAllMocks(); });

  it("[F-UI-19] keeps the blob URL until the picture has loaded, then gives it back and hands the image over", () => {
    const revoke = vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);
    const image = fakeImage();
    const ready = vi.fn();
    // 1. Started: the source is set and nothing is revoked, however long the browser takes (a sheet switch meanwhile changes nothing)
    loadObjectImage("blob:one", true, ready, () => image);
    expect(image.src).toBe("blob:one");
    expect(revoke).not.toHaveBeenCalled();
    // 2. Loaded: the URL is given back once, and the image is handed over
    image.finish(true);
    expect(revoke).toHaveBeenCalledExactlyOnceWith("blob:one");
    expect(ready).toHaveBeenCalledExactlyOnceWith(image);
  });

  it("[F-UI-19] gives the URL back when the load fails, without handing anything over, and never revokes a URL it does not own", () => {
    const revoke = vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);
    // 1. A failed load releases the URL and reports nothing
    const failed = fakeImage();
    const ready = vi.fn();
    loadObjectImage("blob:two", true, ready, () => failed);
    failed.finish(false);
    expect(revoke).toHaveBeenCalledExactlyOnceWith("blob:two");
    expect(ready).not.toHaveBeenCalled();
    // 2. A data URL (a chart drawn as SVG) is not the loader's to revoke, loaded or not
    const chart = fakeImage();
    loadObjectImage("data:image/svg+xml;charset=utf-8,x", false, ready, () => chart);
    chart.finish(true);
    expect(revoke).toHaveBeenCalledTimes(1);
    expect(ready).toHaveBeenCalledExactlyOnceWith(chart);
  });
});
