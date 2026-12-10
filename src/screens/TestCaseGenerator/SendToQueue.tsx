import { useRef, useState } from "react";
import { commands, type PbiHit, type SkillWorkspaceView } from "../../bindings";
import ModuleField from "../../components/ModuleField";
import { Button } from "../../components/ui/button";
import { IconSendToQueue } from "../../lib/actionIcons";
import { unwrapStr } from "../../lib/ipc";
import { toast } from "../../lib/toast";
import CommandLine from "./CommandLine";
import { commandLine, LOCAL_ONLY_SENTENCE } from "./model";

/** Puts the test design's cases on the chosen PBI's upload queue. Pressing the button is the person's yes (R12). */
export default function SendToQueue({
  org,
  project,
  status,
  pbi,
  onOpenImport,
}: {
  org: string;
  project: string;
  status: SkillWorkspaceView;
  pbi: PbiHit | null;
  onOpenImport: () => void;
}) {
  const [module, setModule] = useState(status.module ?? "");
  // Follow the workspace's own Module when it changes (another feature, or a re-read).
  const [seen, setSeen] = useState(`${status.feature}|${status.module ?? ""}`);
  const key = `${status.feature}|${status.module ?? ""}`;
  const [busy, setBusy] = useState(false);
  const [notes, setNotes] = useState<string[]>([]);
  const inFlight = useRef(false);
  const featureNow = useRef(status.feature);
  featureNow.current = status.feature;
  const [seenFeature, setSeenFeature] = useState(status.feature);
  if (status.feature !== seenFeature) {
    setSeenFeature(status.feature);
    setNotes([]);
  }
  if (key !== seen) {
    setSeen(key);
    setModule(status.module ?? "");
  }

  const blockedUpload = status.blocked.find((b) => b.step === "upload");
  const disabledReason = blockedUpload
    ? blockedUpload.reason
    : !pbi
      ? "Pick a PBI in the bar above first"
      : module.trim() === ""
        ? "Pick the Module first"
        : null;

  const send = async () => {
    if (!pbi || inFlight.current) return;
    inFlight.current = true;
    const feature = status.feature;
    setBusy(true);
    setNotes([]);
    try {
      const r = await unwrapStr(
        commands.skillUpload(org, project, status.feature, { id: pbi.id, title: pbi.title, project: pbi.project }, module),
      );
      if (featureNow.current !== feature) return;
      setNotes(r.notes);
      if (r.done) toast.success("Every test case has its Azure DevOps ID.");
      else if (r.queued > 0) {
        toast.success(`${r.queued === 1 ? "1 test case" : `${r.queued} test cases`} added to the queue of PBI #${pbi.id}.`);
        onOpenImport();
      } else if (r.waiting > 0) {
        toast.info(`These test cases are already in the queue of PBI #${pbi.id}.`);
        onOpenImport();
      } else toast.info("Nothing new to add to the queue.");
    } catch (e) {
      if (featureNow.current === feature) toast.error(e instanceof Error ? e.message : String(e));
    } finally {
      inFlight.current = false;
      setBusy(false);
    }
  };

  const line = commandLine("upload", { feature: status.feature, pbiId: pbi?.id });

  if (status.local_only) {
    return (
      <section aria-label="Send to queue" className="space-y-3">
        <p className="text-sm text-muted">{LOCAL_ONLY_SENTENCE}</p>
      </section>
    );
  }

  return (
    <section aria-label="Send to queue" className="space-y-3">
      <p className="text-sm text-muted">
        Adds the test design's cases to the upload queue of the current PBI. You review and upload them in Import Test
        Cases, as with any import.
      </p>
      <div className="flex flex-wrap items-center gap-2">
        <ModuleField org={org} project={project} value={module} onChange={setModule} className="w-64" />
        <Button onClick={send} disabled={disabledReason !== null || busy} title={disabledReason ?? undefined}>
          <IconSendToQueue aria-hidden />
          Send to queue
        </Button>
      </div>
      {notes.length > 0 && (
        <ul role="status" className="space-y-1 text-sm text-warning">
          {notes.map((n, i) => (
            <li key={i}>{n}</li>
          ))}
        </ul>
      )}
      {line && (
        <div className="space-y-1">
          <p className="text-sm text-muted">
            After you upload them, paste this so the assistant writes the new IDs back into the test design:
          </p>
          <CommandLine line={line} label="upload" />
        </div>
      )}
    </section>
  );
}
