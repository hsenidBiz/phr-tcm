import { useMutation, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef } from "react";
import { commands, type AppSettings } from "../../bindings";
import { IconAdd, IconRemove } from "../../lib/actionIcons";
import { cn } from "../../lib/cn";
import { takeSettingsFocus } from "../../lib/settingsFocus";
import { folderName, useSkillFolders } from "../../lib/skillFolders";
import { toast } from "../../lib/toast";
import { Button } from "../ui/button";
import { Switch } from "../ui/switch";

type Reply = { status: "ok"; data: AppSettings } | { status: "error"; error: string };

async function unwrap(r: Reply): Promise<AppSettings> {
  if (r.status === "error") throw r.error;
  return r.data;
}

/** The folders the test case generation skill works in. Rust keeps the list
 *  and words every refusal; this shows the answer as it comes back. */
export default function SkillFoldersSection() {
  const qc = useQueryClient();
  const { folders } = useSkillFolders();
  const root = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (takeSettingsFocus("skill-folders")) root.current?.scrollIntoView?.({ block: "start" });
  }, []);

  const onSuccess = (answer: AppSettings) => qc.setQueryData(["app-settings"], answer);
  const onError = (e: unknown) => toast.error(String(e));
  const onSettled = () => void qc.invalidateQueries({ queryKey: ["app-settings"] });

  const add = useMutation({
    mutationFn: async (): Promise<{ path: string; answer: AppSettings } | null> => {
      const path = await open({ directory: true, multiple: false });
      if (typeof path !== "string") return null;
      return { path, answer: await unwrap(await commands.skillFoldersAdd(path)) };
    },
    onSuccess: (r) => {
      if (!r) return;
      onSuccess(r.answer);
      toast.success(`Added ${folderName(r.path)}.`);
    },
    onError,
    onSettled,
  });
  const remove = useMutation({
    mutationFn: async (path: string) => unwrap(await commands.skillFoldersRemove(path)),
    onSuccess,
    onError,
    onSettled,
  });
  const setEnabled = useMutation({
    mutationFn: async (v: { path: string; on: boolean }) => unwrap(await commands.skillFoldersSetEnabled(v.path, v.on)),
    onSuccess,
    onError,
    onSettled,
  });
  const busy = add.isPending || remove.isPending || setEnabled.isPending;

  return (
    <div ref={root} data-settings-section="skill-folders" className="py-3">
      <h3 className="text-xs font-semibold text-muted">Skill folders</h3>
      <p className="py-1 text-xs text-muted">
        The test case generation skill works only in these folders. TCM writes its commands into each folder that is
        switched on, and its tools answer only there.
      </p>
      {folders.length === 0 ? (
        <p className="py-2 text-xs text-muted">No skill folder yet. Add the folder you start your assistant in.</p>
      ) : (
        <ul className="divide-y divide-border">
          {folders.map((f) => (
            <li key={f.path} className="flex items-center gap-3 py-2">
              <span className={cn("id-mono min-w-0 flex-1 break-all text-xs", f.enabled ? "text-text" : "text-faint line-through")}>
                {f.path}
              </span>
              <Switch
                checked={f.enabled}
                disabled={busy}
                onCheckedChange={(on) => setEnabled.mutate({ path: f.path, on })}
                ariaLabel={`Skill in ${f.path}`}
              />
              <Button size="sm" variant="ghost" disabled={busy} aria-label={`Remove ${f.path}`} onClick={() => remove.mutate(f.path)}>
                <IconRemove aria-hidden />
                Remove
              </Button>
            </li>
          ))}
        </ul>
      )}
      <div className="pt-2">
        <Button size="sm" variant="outline" disabled={busy} onClick={() => add.mutate()}>
          <IconAdd aria-hidden />
          Add skill folder
        </Button>
      </div>
    </div>
  );
}
