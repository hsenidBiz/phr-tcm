import { Button } from "../../components/ui/button";
import { IconDownload } from "../../lib/actionIcons";

/** A row's or card's right end: Add, or where it already stands. */
export default function AddButton({
  name,
  installed,
  available,
  disabled,
  onAdd,
}: {
  name: string;
  installed: boolean;
  available: boolean;
  disabled: boolean;
  onAdd: () => void;
}) {
  if (installed) return <span className="shrink-0 text-xs font-medium text-success">Added</span>;
  if (!available) return <span className="shrink-0 text-xs text-muted">Not on phr-foundry yet</span>;
  return (
    <Button size="sm" variant="outline" className="shrink-0" aria-label={`Add ${name}`} disabled={disabled} onClick={onAdd}>
      <IconDownload aria-hidden />
      Add
    </Button>
  );
}
