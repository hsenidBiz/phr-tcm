import { IconPlugin } from "../../lib/actionIcons";
import type { SkillRow } from "./browse";
import { pluginKind } from "./pluginKind";

/** A picture of what the plugin is for; pointing at it says so in words. */
export default function SkillIcon({ row }: { row?: SkillRow }) {
  const kind = row && pluginKind(row);
  const Icon = kind?.icon ?? IconPlugin;
  return (
    <span title={kind?.label} className="flex size-8 shrink-0 items-center justify-center rounded-md bg-accent-soft text-accent">
      <Icon aria-hidden className="size-4" />
    </span>
  );
}
