import { useMemo } from "react";
import type { ViewerDocument } from "@viewdocs/core/services";
import { useSnapshot } from "@viewdocs/react";

/** The open documents other than `activeId`, in open order (to switch between them from the More sheet). */
export function useOtherDocuments(activeId: string): readonly ViewerDocument[] {
  const snapshot = useSnapshot();
  return useMemo(() => (snapshot?.documents ?? []).filter((d) => d.id !== activeId), [snapshot?.documents, activeId]);
}
