import { useState } from "react";
import type { SkillInputView } from "../../bindings";
import MarkdownView from "../../components/MarkdownView";
import { cn } from "../../lib/cn";
import CommandLine from "./CommandLine";
import { commandLine, stripLocalImages } from "./model";
import { useWorkspacePictures } from "./pictures";
import { useWorkspaceFile } from "./queries";

const GROUPS: { kind: string; label: string }[] = [
  { kind: "requirement", label: "Requirement" },
  { kind: "solution", label: "Solution" },
];

/** "requirement/Doc A.md" -> "Doc A". */
function docName(file: string): string {
  return (file.split("/").pop() ?? file).replace(/\.md$/i, "");
}

/** What the assistant downloaded or wrote for this feature, read only. */
export default function DocumentsPanel({ org, feature, inputs }: { org: string; feature: string; inputs: SkillInputView[] }) {
  const [pickedFile, setPickedFile] = useState<string | null>(null);
  const picked = inputs.find((i) => i.file === pickedFile) ?? inputs[0] ?? null;
  const read = useWorkspaceFile(org, feature, picked?.file ?? null);
  const pictures = useWorkspacePictures(org, feature, picked?.kind ?? "requirement");

  if (!picked) {
    return <p className="text-sm text-muted">No documents yet. Run setup to download the requirement and solution pages.</p>;
  }

  const refresh = commandLine("setup", { feature });
  return (
    <div className="flex gap-4">
      <nav aria-label="Documents" className="w-56 shrink-0 space-y-3">
        {GROUPS.map(({ kind, label }) => {
          const docs = inputs.filter((i) => i.kind === kind);
          if (docs.length === 0) return null;
          return (
            <div key={kind}>
              <h3 className="mb-1 text-xs font-medium text-muted">{label}</h3>
              <ul className="space-y-0.5">
                {docs.map((d) => (
                  <li key={d.file}>
                    <button
                      type="button"
                      aria-pressed={d.file === picked.file}
                      onClick={() => setPickedFile(d.file)}
                      className={cn(
                        "flex w-full items-baseline justify-between gap-2 rounded px-2 py-1 text-left text-sm text-text hover:bg-surface-2",
                        d.file === picked.file && "bg-accent-soft",
                      )}
                    >
                      <span className="min-w-0 break-words">{docName(d.file)}</span>
                      {d.version !== null && <span className="shrink-0 text-xs text-faint">{d.version}</span>}
                    </button>
                  </li>
                ))}
              </ul>
            </div>
          );
        })}
      </nav>
      <div className="min-w-0 flex-1 space-y-3">
        <div className="space-y-1.5">
          <p className="text-sm text-muted">Read only. Downloaded from the wiki. Change it there, then run setup again.</p>
          {refresh && <CommandLine line={refresh} label="refresh" />}
        </div>
        {read.isError ? (
          <p className="text-sm text-danger">{read.error.message}</p>
        ) : read.data !== undefined ? (
          <MarkdownView text={stripLocalImages(read.data, true)} pictures={pictures} />
        ) : null}
      </div>
    </div>
  );
}
