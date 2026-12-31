import type { ClaudeState } from "../../bindings";
import { SpinHolder } from "../../components/ui/spin-holder";
import { IconRefresh, IconSkillsReady } from "../../lib/actionIcons";

const MISSING = "Neither Claude Code nor Claude Desktop was found on this computer. Install either one, then choose Refresh.";
const UNREADABLE = "Claude Code didn't answer, so TCM can't tell which skills are added. Settings → Logs has the details.";
const tooOld = (desktop: boolean) =>
  desktop ? "Update Claude Desktop to add skills from here." : "Update Claude Code to add skills from here.";
// The webview owns this line; the Rust side only reports the version it found.
const tooOldDetail = (version: string) => `You have ${version}; 2.1.287 or later is needed.`;

/** The lines that say why adding is off, or none when it is on. */
export function whyLocked(claude: ClaudeState, writesRefused: string | null): string[] {
  switch (claude.kind) {
    case "Missing":
      return [MISSING];
    case "TooOld":
      return [tooOld(claude.desktop), tooOldDetail(claude.version)];
    case "Unreadable":
      return [UNREADABLE];
    case "Ready":
      return writesRefused ? [writesRefused] : [];
  }
}

/** Which Claude Code is in use, or why adding is off, with Refresh. */
export default function StatusLine({
  claude,
  writesRefused,
  refreshing,
  busy,
  onRefresh,
}: {
  claude: ClaudeState;
  writesRefused: string | null;
  refreshing: boolean;
  busy: boolean;
  onRefresh: () => void;
}) {
  const lines = whyLocked(claude, writesRefused);
  const using =
    lines.length === 0 && claude.kind === "Ready"
      ? `Using ${claude.desktop ? "Claude Desktop's Claude Code" : "Claude Code"} ${claude.version}`
      : null;
  return (
    <div className="flex items-start justify-end gap-2">
      {using ? (
        <p className="flex items-center gap-1.5 self-center text-xs text-muted">
          <IconSkillsReady aria-hidden className="size-3.5 shrink-0 text-success" />
          {using}
        </p>
      ) : (
        <div className="min-w-0 flex-1 rounded-md border border-border bg-surface-2 px-3 py-2">
          {lines.map((line) => (
            <p key={line} className="text-xs text-muted">
              {line}
            </p>
          ))}
        </div>
      )}
      <button
        type="button"
        aria-label="Refresh"
        title="Refresh"
        aria-busy={refreshing}
        disabled={busy}
        onClick={onRefresh}
        className="inline-flex size-8 shrink-0 items-center justify-center rounded-md text-muted transition-colors hover:bg-surface-2 hover:text-text focus-visible:outline-2 focus-visible:outline-accent disabled:opacity-50"
      >
        <SpinHolder spinning={refreshing} className="-m-px">
          <IconRefresh aria-hidden className="size-3.5" />
        </SpinHolder>
      </button>
    </div>
  );
}
