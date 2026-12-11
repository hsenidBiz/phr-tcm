import { useQueries } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import type { SkillInputView } from "../../bindings";
import MarkdownView from "../../components/MarkdownView";
import { cn } from "../../lib/cn";
import CommandLine from "./CommandLine";
import { commandLine, stripLocalImages, wikiMarkdown } from "./model";
import { useWorkspacePictures } from "./pictures";
import { uacPattern } from "./journeys/journeyModel";
import { useClearedStamp } from "./clearedCopy";
import { useWorkspaceFile, workspaceFileQuery } from "./queries";

const GROUPS: { kind: string; label: string }[] = [
  { kind: "requirement", label: "Requirement" },
  { kind: "solution", label: "Solution" },
];

/** "requirement/Doc A.md" -> "Doc A". */
function docName(file: string): string {
  return (file.split("/").pop() ?? file).replace(/\.md$/i, "");
}

/** What the assistant downloaded or wrote for this feature, read only. */
export default function DocumentsPanel({
  org,
  feature,
  inputs,
  seek = null,
}: {
  org: string;
  feature: string;
  inputs: SkillInputView[];
  /** A UAC badge pressed on the journeys: open the first document that names it. */
  seek?: { label: string; n: number } | null;
}) {
  const [pickedFile, setPickedFile] = useState<string | null>(null);
  const [doneN, setDoneN] = useState(0);
  const [mark, setMark] = useState<{ file: string; label: string; n: number } | null>(null);
  const markedN = useRef(0);
  const body = useRef<HTMLDivElement>(null);
  const picked = inputs.find((i) => i.file === pickedFile) ?? inputs[0] ?? null;
  const cleared = useClearedStamp();
  const read = useWorkspaceFile(org, feature, picked?.file ?? null);
  const pictures = useWorkspacePictures(org, feature, picked?.kind ?? "requirement");

  // Every input is read only while a seek is waiting, so a plain visit reads just the picked one.
  const pending = seek !== null && seek.n !== doneN ? seek : null;
  const ordered = [...inputs.filter((i) => i.kind === "requirement"), ...inputs.filter((i) => i.kind !== "requirement")];
  const all = useQueries({
    queries: ordered.map((i) => ({ ...workspaceFileQuery(org, feature, i.file, cleared), enabled: pending !== null })),
  });
  const settled = all.every((r) => !r.isPending);
  useEffect(() => {
    if (!pending || !settled) return;
    const pattern = uacPattern(pending.label);
    const at = all.findIndex((r) => r.data !== undefined && pattern.test(r.data));
    setDoneN(pending.n);
    if (at >= 0) {
      setPickedFile(ordered[at].file);
      setMark({ file: ordered[at].file, label: pending.label, n: pending.n });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pending, settled]);

  // Once the document is on screen, mark and scroll to the first line that names the label.
  useEffect(() => {
    if (!mark || mark.n === markedN.current || picked?.file !== mark.file || read.data === undefined) return;
    const root = body.current;
    if (!root) return;
    const pattern = uacPattern(mark.label);
    const hit = [...root.querySelectorAll("p, li, td, th, h1, h2, h3, h4, h5, h6")].find((el) => pattern.test(el.textContent ?? ""));
    if (!hit) return;
    markedN.current = mark.n;
    root.querySelectorAll("[data-seek]").forEach((el) => el.removeAttribute("data-seek"));
    hit.setAttribute("data-seek", "");
    hit.scrollIntoView({ block: "center" });
  }, [mark, picked?.file, read.data]);

  if (!picked) {
    return <p className="text-sm text-muted">No documents yet. Run setup to download the requirement and solution pages.</p>;
  }

  const refresh = cleared === null ? commandLine("setup", { feature }) : null;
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
                        "block w-full rounded px-2 py-1 text-left text-sm text-text hover:bg-surface-2",
                        d.file === picked.file && "bg-accent-soft",
                      )}
                    >
                      <span className="break-words">{docName(d.file)}</span>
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
          <p className="text-sm text-muted">{cleared === null ? "Read only. Downloaded from the wiki. Change it there, then run setup again." : "Read only. Downloaded from the wiki before this copy was cleared."}</p>
          {refresh && <CommandLine line={refresh} label="refresh" />}
        </div>
        {read.isError ? (
          <p className="text-sm text-danger">{read.error.message}</p>
        ) : read.data !== undefined ? (
          <div ref={body}>
            <MarkdownView text={wikiMarkdown(stripLocalImages(read.data, true))} pictures={pictures} />
          </div>
        ) : null}
      </div>
    </div>
  );
}
