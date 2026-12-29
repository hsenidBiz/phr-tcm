// The label of a case whose missing data was built before it ran. Neutral:
// nothing was skipped and nothing went wrong. Shared by the review dialog and
// Past runs, like NoticeBadge.

import { Badge } from "../../components/ui/badge";

/** The one sentence, for the badge's title and the watched pane's line. */
export const builtLine = (built: string[]) => `Built before the run: ${built.join(", ")}`;

/** Nothing for a case with nothing built. */
export default function BuiltBadge({ built }: { built?: string[] | null }) {
  if (!built?.length) return null;
  return (
    <Badge className="shrink-0" title={builtLine(built)}>
      Built data
    </Badge>
  );
}
