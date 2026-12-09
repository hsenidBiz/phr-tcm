import { useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type AppSettings } from "../../bindings";
import { isCaptureMode } from "../../dev/capture";
import { toast } from "../../lib/toast";
import { Switch } from "../ui/switch";
import { SettingRow } from "./SettingsCard";

/** The Experimental features row of Settings' General card. Rust keeps the
 *  setting; this follows the same optimistic pattern as the background rows:
 *  show the change at once, put it back with the reason if the save fails.
 *  Hidden in documentation captures, so a shot never shows it. */
export default function ExperimentalSetting() {
  const qc = useQueryClient();
  const settings = useQuery({ queryKey: ["app-settings"], queryFn: () => commands.getAppSettings() });
  if (isCaptureMode()) return null;

  const setExperimental = async (on: boolean) => {
    const before = settings.data;
    if (before) qc.setQueryData<AppSettings>(["app-settings"], { ...before, experimental: on });
    try {
      const r = await commands.setExperimental(on);
      if (r.status === "error") throw r.error;
    } catch (e) {
      if (before) qc.setQueryData(["app-settings"], before);
      toast.error(String(e));
    }
  };

  return (
    <SettingRow
      asLabel
      name="Experimental features"
      description="Shows features that are still being tried out, starting with skills. They may change or go away. Turning this off hides them and removes nothing."
      control={
        <Switch
          checked={settings.data?.experimental ?? false}
          disabled={!settings.data}
          onCheckedChange={(on) => void setExperimental(on)}
          ariaLabel="Experimental features"
        />
      }
    />
  );
}
