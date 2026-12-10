import type { SkillLine } from "../../bindings";
import { Badge } from "../../components/ui/badge";
import { Button } from "../../components/ui/button";
import { IconCopy, IconDownload, IconRemove } from "../../lib/actionIcons";
import { copyText } from "../../lib/clipboard";
import { toast } from "../../lib/toast";

interface KitCardProps {
  title: string;
  source: string;
  description: string | null;
  skills?: SkillLine[];
  recommended: boolean;
  state: "add" | "added" | "absent";
  enabled: boolean;
  canChange: boolean;
  busy: boolean;
  terminal?: { message: string; command: string } | null;
  onAdd: () => void;
  onRemove: () => void;
}

export default function KitCard({ title, source, description, skills, recommended, state, enabled, canChange, busy, terminal, onAdd, onRemove }: KitCardProps) {
  const locked = !canChange || busy;
  const copy = async () => {
    if (!terminal) return;
    try {
      await copyText(terminal.command);
      toast.success("Copied. Paste it into a terminal.");
    } catch {
      toast.error("Could not copy to clipboard.");
    }
  };
  return (
    <div className="flex flex-col gap-2 rounded-md border border-border bg-surface p-4">
      <div className="flex flex-wrap items-center gap-2">
        <h3 className="text-sm font-semibold text-text">{title}</h3>
        <span className="text-xs text-muted">{source}</span>
        {recommended && <Badge>Recommended</Badge>}
        <div className="ml-auto flex items-center gap-2">
          {state === "add" && (
            <Button size="sm" aria-label={`Add ${title}`} disabled={locked} onClick={onAdd}>
              <IconDownload aria-hidden />
              Add
            </Button>
          )}
          {state === "added" && (
            <>
              <span className="text-xs text-success">Added</span>
              {!enabled && <span className="text-xs text-muted">Turned off in Claude Code</span>}
              <Button size="sm" variant="ghost" aria-label={`Remove ${title}`} disabled={locked} onClick={onRemove}>
                <IconRemove aria-hidden />
                Remove
              </Button>
            </>
          )}
          {state === "absent" && <span className="text-xs text-muted">Not on phr-foundry yet</span>}
        </div>
      </div>
      {description && <p className="text-xs text-muted">{description}</p>}
      {skills && skills.length > 0 && (
        <ul className="flex flex-col gap-1">
          {skills.map((s) => (
            <li key={s.name} className="text-xs">
              <span className="font-medium text-text">{s.name}</span>
              {s.summary && <span className="text-muted"> {s.summary}</span>}
              {s.description && s.description !== s.summary && (
                <details className="mt-0.5">
                  <summary className="cursor-pointer text-muted">More</summary>
                  <p className="mt-1 text-muted">{s.description}</p>
                </details>
              )}
            </li>
          ))}
        </ul>
      )}
      {terminal && (
        <div className="flex flex-col gap-1">
          <p className="text-xs text-muted">{terminal.message}</p>
          <div className="flex items-center gap-2">
            <code className="min-w-0 flex-1 overflow-x-auto rounded bg-surface-2 px-2 py-1 text-xs text-text">{terminal.command}</code>
            <Button size="sm" variant="outline" aria-label={`Copy the command for ${title}`} onClick={copy}>
              <IconCopy aria-hidden />
              Copy
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
