import { useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type AppSettings } from "../bindings";
import { cn } from "../lib/cn";
import { toast } from "../lib/toast";
import { Switch } from "./ui/switch";

/** The Environment card's switch for whether an assistant may change the
 *  active environment. Rust keeps it and reads it at the moment of each
 *  switch; no tool can change it. On unless the person turned it off, so it
 *  shows no position until the settings have said which. */
export default function AssistantEnvSwitch() {
  const qc = useQueryClient();
  const settings = useQuery({ queryKey: ["app-settings"], queryFn: () => commands.getAppSettings() });

  const set = async (on: boolean) => {
    const before = settings.data;
    if (before) qc.setQueryData<AppSettings>(["app-settings"], { ...before, assistant_env_switch: on });
    try {
      const r = await commands.setAssistantEnvSwitch(on);
      if (r.status === "error") throw r.error;
      qc.setQueryData(["app-settings"], r.data);
    } catch (e) {
      if (before) qc.setQueryData(["app-settings"], before);
      toast.error(String(e));
    }
  };

  return (
    <div className="space-y-1">
      <label className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-muted">Let the assistant switch environments</span>
        {settings.isError && !settings.data ? (
          <span className="text-xs text-warning">Could not read this setting.</span>
        ) : (
          <Switch
            ariaLabel="Let the assistant switch environments"
            className={cn(!settings.data && "invisible")}
            checked={settings.data?.assistant_env_switch ?? true}
            disabled={!settings.data}
            onCheckedChange={(on) => void set(on)}
          />
        )}
      </label>
      <p className="text-[11px] text-faint">
        Only to environments marked Test environment. The assistant can&apos;t create, edit or delete them.
      </p>
    </div>
  );
}
