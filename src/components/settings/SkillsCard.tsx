import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { commands, type LocalAddAnswer, type SkillRow } from "../../bindings";
import { isCaptureMode } from "../../dev/capture";
import { IconBrowse, IconRefresh } from "../../lib/actionIcons";
import { useExperimental } from "../../lib/experimental";
import { toast } from "../../lib/toast";
import { Button } from "../ui/button";
import SkillFoldersSection from "./SkillFoldersSection";
import SkillItem from "./SkillItem";
import { SettingRow, SettingsCard } from "./SettingsCard";

const INSTALLED = ["skills", "installed"] as const;
const AVAILABLE = ["skills", "available"] as const;

async function unwrap<T>(r: { status: "ok"; data: T } | { status: "error"; error: string }): Promise<T> {
  if (r.status === "error") throw r.error;
  return r.data;
}

/** The Skills card: what is installed, what phr-foundry offers, and a folder
 *  on this computer. Experimental only, and never in documentation shots. */
export default function SkillsCard() {
  const on = useExperimental();
  const qc = useQueryClient();
  const hidden = !on || isCaptureMode();

  const installed = useQuery({
    queryKey: INSTALLED,
    queryFn: async () => unwrap(await commands.skillsListInstalled()),
    enabled: !hidden,
    retry: false,
  });
  const available = useQuery({
    queryKey: AVAILABLE,
    queryFn: async () => unwrap(await commands.skillsListAvailable(false)),
    enabled: !hidden,
    retry: false,
  });

  const replaceInstalled = (rows: SkillRow[]) => {
    qc.setQueryData(INSTALLED, rows);
    void qc.invalidateQueries({ queryKey: AVAILABLE });
  };
  const onError = (e: unknown) => toast.error(String(e));

  const install = useMutation({
    mutationFn: async (r: SkillRow) => unwrap(await commands.skillsInstall(r.kit, r.name)),
    onSuccess: replaceInstalled,
    onError,
  });
  const update = useMutation({
    mutationFn: async (r: SkillRow) => unwrap(await commands.skillsUpdate(r.kit, r.name)),
    onSuccess: replaceInstalled,
    onError,
  });
  const remove = useMutation({
    mutationFn: async (r: SkillRow) => unwrap(await commands.skillsRemove(r.name)),
    onSuccess: replaceInstalled,
    onError,
  });
  const refresh = useMutation({
    mutationFn: async () => unwrap(await commands.skillsListAvailable(true)),
    onSuccess: (rows) => qc.setQueryData(AVAILABLE, rows),
    onError,
  });
  const addLocal = useMutation({
    mutationFn: async (): Promise<LocalAddAnswer | null> => {
      const path = await open({ directory: true });
      if (typeof path !== "string") return null;
      return unwrap(await commands.skillsAddLocal(path));
    },
    onSuccess: (answer) => {
      if (!answer) return;
      if (answer.added.length > 0) toast.success(`Added ${answer.added.join(", ")}.`);
      for (const s of answer.skipped) toast.warning(s.reason);
    },
    onError,
    onSettled: () => {
      void qc.invalidateQueries({ queryKey: INSTALLED });
      void qc.invalidateQueries({ queryKey: AVAILABLE });
    },
  });

  if (hidden) return null;

  const busy = install.isPending || update.isPending || remove.isPending || refresh.isPending || addLocal.isPending;
  const updatable = new Set(
    (available.data ?? []).filter((r) => r.installed && r.update_available).map((r) => `${r.kit}/${r.name}`),
  );
  const installedRows = (installed.data ?? []).map((r) => ({ ...r, update_available: updatable.has(`${r.kit}/${r.name}`) }));
  const offered = (available.data ?? []).filter((r) => !r.installed);

  return (
    <SettingsCard title="Skills" data-settings-card="skills">
      <SettingRow
        description="Skills are instruction packs an assistant runs. They come from phr-foundry on GitHub or from a folder on this computer."
        control={
          <div className="flex gap-2">
            <Button size="sm" variant="outline" disabled={busy} aria-label="Refresh the skill list" onClick={() => refresh.mutate()}>
              <IconRefresh aria-hidden />
              Refresh
            </Button>
            <Button size="sm" variant="outline" disabled={busy} onClick={() => addLocal.mutate()}>
              <IconBrowse aria-hidden />
              Add a local folder
            </Button>
          </div>
        }
      />
      <SkillFoldersSection />
      <div className="py-3">
        <h3 className="text-xs font-semibold text-muted">Installed</h3>
        {installedRows.length === 0 ? (
          <p className="py-2 text-xs text-muted">No skills installed yet.</p>
        ) : (
          <ul className="divide-y divide-border">
            {installedRows.map((r) => (
              <SkillItem
                key={`${r.kit}/${r.name}`}
                row={r}
                busy={busy}
                onInstall={() => install.mutate(r)}
                onUpdate={() => update.mutate(r)}
                onRemove={() => remove.mutate(r)}
              />
            ))}
          </ul>
        )}
      </div>
      <div className="py-3">
        <h3 className="text-xs font-semibold text-muted">On phr-foundry</h3>
        {available.isError && (
          <p role="alert" className="py-2 text-xs text-danger">
            {String(available.error)}
          </p>
        )}
        {!available.isError && offered.length === 0 && !available.isPending && (
          <p className="py-2 text-xs text-muted">No other skills on phr-foundry.</p>
        )}
        <ul className="divide-y divide-border">
          {offered.map((r) => (
            <SkillItem
              key={`${r.kit}/${r.name}`}
              row={r}
              busy={busy}
              onInstall={() => install.mutate(r)}
              onUpdate={() => update.mutate(r)}
              onRemove={() => remove.mutate(r)}
            />
          ))}
        </ul>
      </div>
    </SettingsCard>
  );
}
