import { useQuery } from "@tanstack/react-query";
import { commands, type SkillFolder } from "../bindings";

/** The skill folders kept in the app settings. */
export function useSkillFolders(): { folders: SkillFolder[]; loaded: boolean } {
  const settings = useQuery({ queryKey: ["app-settings"], queryFn: () => commands.getAppSettings() });
  return { folders: settings.data?.skill_folders ?? [], loaded: settings.isSuccess };
}

/** The last non-empty segment of a path, either slash style. */
export function folderName(path: string): string {
  const parts = path.split(/[\\/]/).filter((p) => p.trim() !== "");
  return parts.length > 0 ? parts[parts.length - 1] : path.trim();
}
