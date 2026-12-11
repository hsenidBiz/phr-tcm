import { useRef, useState } from "react";
import { commands, type PbiHit, type SkillWorkspaceView } from "../../bindings";
import ModuleField from "../../components/ModuleField";
import { Button } from "../../components/ui/button";
import { Select } from "../../components/ui/select";
import { IconRefresh, IconSendToQueue } from "../../lib/actionIcons";
import { unwrapStr } from "../../lib/ipc";
import { toast } from "../../lib/toast";
import CommandLine from "./CommandLine";
import { commandLine, LOCAL_ONLY_SENTENCE } from "./model";
import { useDesignCases } from "./queries";
import { useUploadTarget } from "./useUploadTarget";

/** Puts the test design's cases on the chosen PBI's upload queue. Pressing the button is the person's yes (R12). */
export default function SendToQueue({
  org,
  project,
  status,
  pbi,
  onOpenImport,
  onPickPbi,
}: {
  org: string;
  project: string;
  status: SkillWorkspaceView;
  pbi: PbiHit | null;
  onOpenImport: () => void;
  /** Makes a PBI the app's current one (the bar's), so Import Test Cases shows its queue. */
  onPickPbi?: (p: PbiHit) => void;
}) {
  const [module, setModule] = useState(status.module ?? "");
  // Follow the workspace's own Module when it changes (another feature, or a re-read).
  const [seen, setSeen] = useState(`${status.feature}|${status.module ?? ""}`);
  const key = `${status.feature}|${status.module ?? ""}`;
  const [busy, setBusy] = useState(false);
  const [notes, setNotes] = useState<string[]>([]);
  const inFlight = useRef(false);
  // The bar's PBI when the send finishes, not when it started.
  const bar = useRef(pbi);
  bar.current = pbi;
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

  // Where the cases go: the feature's own PBI, else (none found) the PBI in the bar.
  const found = useUploadTarget(org, status.feature, !status.local_only);
  const target = found.data;
  // Only "no PBI under the feature" falls back to the bar's PBI; a failed look-up sends nothing anywhere.
  const lookup: { reason: string } | null = target?.state === "not_found" ? { reason: target.reason } : null;
  const [picked, setPicked] = useState<{ feature: string; id: number | null }>({ feature: status.feature, id: null });
  const candidates = target?.state === "choose" ? target.candidates : [];
  // An earlier pick shows as the queue file it left: that candidate is preselected.
  const queuedId = target?.state === "choose" ? (target.queued ?? null) : null;
  const pickedId = picked.feature === status.feature && picked.id !== null ? picked.id : queuedId;
  const chosen: PbiHit | null =
    target?.state === "recorded" || target?.state === "from_feature"
      ? target.pbi
      : target?.state === "choose"
        ? (candidates.find((c) => c.id === pickedId) ?? null)
        : lookup
          ? pbi
          : null;
  const cases = useDesignCases(org, status.feature, chosen?.id ?? null, chosen !== null);
  // Cases that already have an Azure DevOps id are not queued again.
  const count = cases.data?.filter((c) => !c.uploaded).length ?? 0;
  const failed = found.isError;
  const deciding = target === undefined && !failed;

  const blockedUpload = status.blocked.find((b) => b.step === "upload");
  const disabledReason = blockedUpload
    ? blockedUpload.reason
    : failed
      ? "The feature's PBI could not be looked up"
      : deciding
      ? "Looking for the feature's PBI"
      : target?.state === "choose" && !chosen
        ? "Pick the PBI first"
        : !chosen
          ? "Pick a PBI in the bar above first"
          : module.trim() === ""
            ? "Pick the Module first"
            : null;
  const label =
    chosen && target && target.state !== "not_found"
      ? count > 0
        ? `Send ${count === 1 ? "1 test case" : `${count} test cases`} to PBI #${chosen.id}`
        : `Send to PBI #${chosen.id}`
      : "Send to queue";

  const send = async () => {
    if (!chosen || inFlight.current) return;
    const pbi = chosen;
    inFlight.current = true;
    const feature = status.feature;
    setBusy(true);
    setNotes([]);
    try {
      // The queue file is announced under this PBI: the bar is already on it when the announcement lands.
      if (pbi.id !== bar.current?.id) onPickPbi?.({ id: pbi.id, title: pbi.title, work_item_type: pbi.work_item_type, project: pbi.project });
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

  const line = commandLine("upload", { feature: status.feature, pbiId: chosen?.id });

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
        Adds the test design's cases to the upload queue of the feature's PBI. You review and upload them in Import Test
        Cases, as with any import.
      </p>
      {failed && (
        <div role="alert" className="flex flex-wrap items-center gap-2 text-sm text-danger">
          <span>{found.error.message}</span>
          <Button variant="outline" size="sm" onClick={() => void found.refetch()}>
            <IconRefresh aria-hidden />
            Retry
          </Button>
        </div>
      )}
      {lookup && (
        <p className="text-sm text-muted">
          {lookup.reason} The PBI in the bar is used.
        </p>
      )}
      <div className="flex flex-wrap items-center gap-2">
        <ModuleField org={org} project={project} value={module} onChange={setModule} className="w-64" />
        {target?.state === "choose" && (
          <Select
            aria-label="PBI"
            className="w-72"
            value={pickedId === null ? "" : String(pickedId)}
            onChange={(e) => setPicked({ feature: status.feature, id: e.target.value === "" ? null : Number(e.target.value) })}
          >
            {candidates.map((c) => (
              <option key={c.id} value={c.id}>
                {`#${c.id} ${c.title}`.trim()}
              </option>
            ))}
          </Select>
        )}
        <Button onClick={send} disabled={disabledReason !== null || busy} title={disabledReason ?? undefined}>
          <IconSendToQueue aria-hidden />
          {label}
        </Button>
        {chosen && target && target.state !== "not_found" && target.state !== "choose" && (
          <span className="text-sm text-muted">{chosen.title.trim() || `#${chosen.id}`}</span>
        )}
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
