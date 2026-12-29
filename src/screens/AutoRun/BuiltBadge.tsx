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

/** What is said of a build that may have left a record off the Clean up list,
 * as the report says it (`autorun::case_start::not_listed_line`). */
export const notListedLine = (names: string[]) =>
  `What ${names.join(", ")} made may still be there and is not on the Clean up list`;

/** Beside BuiltBadge. A warning, but not "Not checked": nothing was skipped. */
export function NotListedBadge({ names }: { names?: string[] | null }) {
  if (!names?.length) return null;
  return (
    <Badge className="shrink-0 bg-warning/15 text-warning" title={notListedLine(names)}>
      Not on Clean up list
    </Badge>
  );
}

/** Times the application's own error message was closed, by the recipe's
 * name for it (`CaseRecord.closed_errors`). */
export type ClosedErrors = { [name in string]?: number } | null | undefined;

/** As the report says it (`autorun::closed_errors::line`). */
export const closedErrorsLine = (closed: ClosedErrors) => {
  const each = Object.entries(closed ?? {}).map(([name, n]) => ((n ?? 0) > 1 ? `${name} (${n} times)` : name));
  return `The application's own error message was closed during the run: ${each.join(", ")}. The result was not changed`;
};

/** Beside BuiltBadge. A warning: the verdict is whatever the checks said. */
export function ClosedErrorsBadge({ closed }: { closed: ClosedErrors }) {
  if (!closed || !Object.keys(closed).length) return null;
  return (
    <Badge className="shrink-0 bg-warning/15 text-warning" title={closedErrorsLine(closed)}>
      Error pop-up closed
    </Badge>
  );
}
