import { Button } from "../../components/ui/button";
import { IconRefresh } from "../../lib/actionIcons";

/** A failed read's sentence and a button to try it again. */
export default function RetryLine({ error, refetch }: { error: Error; refetch: () => unknown }) {
  return (
    <div className="flex flex-wrap items-center gap-2 text-sm text-danger">
      <span>{error.message}</span>
      <Button variant="outline" size="sm" onClick={() => void refetch()}>
        <IconRefresh aria-hidden />
        Try again
      </Button>
    </div>
  );
}
