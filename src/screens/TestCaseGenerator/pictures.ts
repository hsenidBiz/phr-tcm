import { useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { commands } from "../../bindings";
import { unwrapStr } from "../../lib/ipc";
import { attachmentName } from "./model";
import { useClearedStamp } from "./clearedCopy";
import { generatorKeys } from "./queries";

/**
 * Fetches the pictures a document of `kind` (requirement or solution) links from the `attachments/` folder beside it.
 * The result is for MarkdownView's `pictures` prop: a `data:` URL, or null when the picture cannot be read.
 */
export function useWorkspacePictures(org: string, feature: string, kind: string): (src: string) => Promise<string | null> {
  const qc = useQueryClient();
  const cleared = useClearedStamp();
  return useCallback(
    async (src: string) => {
      const name = attachmentName(src);
      if (name === null) return null;
      const path = `${kind}/attachments/${name}`;
      try {
        const pic = await qc.fetchQuery({
          queryKey: generatorKeys.picture(org, feature, path, cleared),
          queryFn: () => unwrapStr(commands.skillWorkspacePicture(org, feature, path, cleared)),
          staleTime: 60_000,
        });
        return `data:${pic.mime};base64,${pic.data}`;
      } catch {
        return null;
      }
    },
    [qc, org, feature, kind, cleared],
  );
}
