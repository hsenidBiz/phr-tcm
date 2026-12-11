import { Button } from "../../components/ui/button";
import { IconBack } from "../../lib/actionIcons";

/** At the top of Documents after a UAC jump: back to the place the link was pressed. */
export default function UacBackButton({ label, onBack }: { label: string; onBack: () => void }) {
  return (
    <Button size="sm" variant="outline" onClick={onBack}>
      <IconBack aria-hidden />
      {`Back to ${label}`}
    </Button>
  );
}
