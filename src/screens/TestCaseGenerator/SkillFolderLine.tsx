import { Button } from "../../components/ui/button";
import { IconSettings } from "../../lib/actionIcons";
import { requestSettingsFocus } from "../../lib/settingsFocus";
import { folderName, useSkillFolders } from "../../lib/skillFolders";

/** Says which skill folders the generator is set up for, or offers to add one. */
export default function SkillFolderLine({ onOpenSettings }: { onOpenSettings: () => void }) {
  const { folders, loaded } = useSkillFolders();
  if (!loaded) return null;
  const names = folders.filter((f) => f.enabled).map((f) => folderName(f.path));
  if (names.length > 0) return <p className="text-sm text-muted">Set up for: {names.join(", ")}</p>;
  const message = folders.length > 0 ? "Skill folders are switched off" : "No skill folder yet";
  return (
    <div className="flex flex-wrap items-center gap-2">
      <p className="text-sm text-muted">{message}</p>
      <Button
        variant="outline"
        size="sm"
        onClick={() => {
          requestSettingsFocus("skill-folders");
          onOpenSettings();
        }}
      >
        <IconSettings aria-hidden />
        Set up a skill folder
      </Button>
    </div>
  );
}
