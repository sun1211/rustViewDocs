// Embedded audio and video of a slide (architect §7.4, convention §11.4): the engine returns bytes and a rectangle,
// the UI plays them. Nothing autoplays; the user presses play. Bytes never leave the app (blob URLs, no network).
import { useEffect, useState, type ReactElement } from "react";
import type { MediaItem } from "@viewdocs/core/domain";
import { ignoreGone, useViewer } from "@viewdocs/react";

/** A media item with its blob URL. */
interface Playable {
  readonly item: MediaItem;
  readonly url: string;
}

/** Props of the media layer. */
export interface SlideMediaProps {
  readonly docId: string;
  readonly index: number;
  /** CSS pixels per point of the slide this layer sits on. */
  readonly cssPerPt: number;
}

/** Media players positioned over the slide they belong to. Must sit inside a `position: relative` slide box. */
export function SlideMedia({ docId, index, cssPerPt }: SlideMediaProps): ReactElement | undefined {
  // Media bytes become blob URLs that never leave the app
  // Nothing autoplays: the user presses play
  // URLs are revoked when the slide changes
  const viewer = useViewer();
  const [playables, setPlayables] = useState<readonly Playable[]>([]);
  // Fetch the slide's media and make blob URLs; revoke them when the slide changes or unmounts
  useEffect(() => {
    // The effect restarts when the slide changes
    // Results of an older request are dropped
    let cancelled = false;
    const urls: string[] = [];
    void viewer.media(docId, index).then((items) => {
      // Revoke before the next request so object URLs never accumulate
      // One URL per item, tracked for cleanup
      if (cancelled) return;
      const made = items.map((item) => {
        const url = URL.createObjectURL(new Blob([item.bytes as BlobPart], { type: item.mime }));
        urls.push(url);
        return { item, url };
      });
      setPlayables(made);
    }, ignoreGone);
    return () => { cancelled = true; for (const u of urls) URL.revokeObjectURL(u); setPlayables([]); };
  }, [viewer, docId, index]);
  if (playables.length === 0) return undefined;
  return <>{playables.map((p) => <MediaPlayer key={p.item.id} playable={p} cssPerPt={cssPerPt} />)}</>;
}

/** One player at the item's rectangle. */
function MediaPlayer({ playable, cssPerPt }: { readonly playable: Playable; readonly cssPerPt: number }): ReactElement {
  // Audio is a control bar; video keeps the item's rectangle
  const { item, url } = playable;
  const style = { position: "absolute" as const, left: item.rect.x * cssPerPt, top: item.rect.y * cssPerPt, width: item.rect.w * cssPerPt, height: Math.max(item.rect.h * cssPerPt, 32) };
  if (item.kind === "video") return <video src={url} controls preload="metadata" style={style} data-testid="slide-video" />;
  return <audio src={url} controls preload="metadata" style={style} data-testid="slide-audio" />;
}
