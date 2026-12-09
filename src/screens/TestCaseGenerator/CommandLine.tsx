import { IconCopy } from "../../lib/actionIcons";
import { copyText } from "../../lib/clipboard";
import { toast } from "../../lib/toast";
import { Button } from "../../components/ui/button";

/** A line the person pastes into the assistant, read-only, with a Copy button. */
export default function CommandLine({ line, label }: { line: string; label: string }) {
  const copy = () => {
    copyText(line).then(
      () => toast.success("Copied. Paste it into the assistant."),
      () => toast.error("Could not copy to clipboard."),
    );
  };
  return (
    <div className="flex items-center gap-2">
      <code className="min-w-0 flex-1 break-all rounded border border-border bg-surface-2 px-2 py-1 font-mono text-xs text-text">
        {line}
      </code>
      <Button size="sm" variant="outline" aria-label={`Copy the ${label} command`} onClick={copy}>
        <IconCopy aria-hidden />
        Copy
      </Button>
    </div>
  );
}
