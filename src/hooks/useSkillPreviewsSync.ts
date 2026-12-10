// Rust says `skill-page-changed` when a preview page is defined, replaced or
// removed. The list and that page are read again. Used by Skill previews
// while it is open: the list only matters there.

import { useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { events, type SkillPageSummary } from "../bindings";
import { skillPreviewKeys } from "../screens/SkillPreviews/queries";

export function useSkillPreviewsSync(): void {
  const qc = useQueryClient();
  useEffect(() => {
    const un = events.skillPageChanged.listen((e) => {
      const id = e.payload.id;
      // The list first: a page that is gone from it was removed, so its read query is dropped rather than refetched.
      void qc.invalidateQueries({ queryKey: skillPreviewKeys.list, exact: true }).then(() => {
        const list = qc.getQueryData<SkillPageSummary[]>(skillPreviewKeys.list);
        if (list && !list.some((p) => p.id === id)) {
          qc.removeQueries({ queryKey: skillPreviewKeys.page(id), exact: true });
        } else {
          void qc.invalidateQueries({ queryKey: skillPreviewKeys.page(id), exact: true });
        }
      });
    });
    return () => {
      un.then((f) => f()).catch(() => {});
    };
  }, [qc]);
}
