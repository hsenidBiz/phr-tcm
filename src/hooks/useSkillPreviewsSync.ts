// Rust says `skill-page-changed` when a preview page is defined, replaced or
// removed. The list and that page are read again. Used by Skill previews
// while it is open: the list only matters there.

import { useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { events } from "../bindings";
import { skillPreviewKeys } from "../screens/SkillPreviews/queries";

export function useSkillPreviewsSync(): void {
  const qc = useQueryClient();
  useEffect(() => {
    const un = events.skillPageChanged.listen((e) => {
      void qc.invalidateQueries({ queryKey: skillPreviewKeys.list, exact: true });
      void qc.invalidateQueries({ queryKey: skillPreviewKeys.page(e.payload.id), exact: true });
    });
    return () => {
      un.then((f) => f()).catch(() => {});
    };
  }, [qc]);
}
