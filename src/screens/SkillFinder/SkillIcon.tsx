import {
  IconKitBa,
  IconKitDba,
  IconKitDev,
  IconKitOrgStandards,
  IconPickSuperpowers,
  IconPickUiUx,
  IconPickUnslop,
  IconPlugin,
} from "../../lib/actionIcons";

/** Kits and picks by key; every other plugin shares one picture. */
const ICONS: Record<string, typeof IconPlugin> = {
  "org-standards@phr-foundry": IconKitOrgStandards,
  "dev-kit@phr-foundry": IconKitDev,
  "ba-kit@phr-foundry": IconKitBa,
  "dba-kit@phr-foundry": IconKitDba,
  "superpowers@claude-plugins-official": IconPickSuperpowers,
  "ui-ux-pro-max@ui-ux-pro-max-skill": IconPickUiUx,
  "unslop@heydamir": IconPickUnslop,
};

export default function SkillIcon({ row }: { row?: string }) {
  const Icon = (row && ICONS[row]) || IconPlugin;
  return (
    <span className="flex size-8 shrink-0 items-center justify-center rounded-md bg-accent-soft text-accent">
      <Icon aria-hidden className="size-4" />
    </span>
  );
}
