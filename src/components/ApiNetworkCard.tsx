import { useSyncExternalStore } from "react";
import { IconAbout } from "../lib/actionIcons";
import { apiWritesSnapshot, saveApiWrites, subscribeApiWrites } from "../lib/apiTemplates";
import { networkToolsSnapshot, saveNetworkTools, subscribeNetworkTools } from "../lib/networkTools";
import { Switch } from "./ui/switch";

/** The AI Bridge tab's "API and network access" card: two independent
 *  switches, each the active environment's own. The API templates row is a
 *  decision separate from whether the template tools are reachable at all.
 *  Until Network tools is on, Rust neither lists those tools nor answers
 *  their routes. The tab decides which rows show; with neither, it renders
 *  no card. */
export default function ApiNetworkCard({
  envName,
  showTemplates,
  showNetwork,
}: {
  /** The active environment, whose switches these are; null with none. */
  envName: string | null;
  showTemplates: boolean;
  showNetwork: boolean;
}) {
  const apiWrites = useSyncExternalStore(subscribeApiWrites, apiWritesSnapshot);
  const networkTools = useSyncExternalStore(subscribeNetworkTools, networkToolsSnapshot);

  return (
    <section data-tour="ai-api-templates" className="space-y-3 rounded-md border border-border bg-surface p-4">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <h2 className="text-sm font-semibold text-text">API and network access</h2>
        {envName !== null && (
          <span className="text-xs text-muted">
            on <span className="font-medium text-text">{envName}</span>
          </span>
        )}
      </div>
      {showTemplates && (
        <Row
          id="ai-access-templates"
          label="Change data with API templates"
          hint="Creates, edits and deletes as your Auto Test accounts."
          about="Lets an assistant prove and run templates, which creates, edits and deletes test data. Templates run as your Auto Test accounts, against the environment's site address. Each environment keeps its own."
          checked={apiWrites}
          onChange={saveApiWrites}
        />
      )}
      {showTemplates && showNetwork && <hr className="border-border/60" />}
      {showNetwork && (
        <Row
          id="ai-access-network"
          label="Network tools"
          hint="Reads page requests with secrets hidden, uses HAR files, and sets test headers and cookies."
          about="Lets an assistant read the requests the Auto Test browser's page made, with secrets hidden, save and load them as HAR files, and set test headers and cookies in a browser it opened. Each environment keeps its own."
          checked={networkTools}
          onChange={saveNetworkTools}
        />
      )}
    </section>
  );
}

function Row({
  id,
  label,
  hint,
  about,
  checked,
  onChange,
}: {
  id: string;
  label: string;
  hint: string;
  about: string;
  checked: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <div className="space-y-1">
      <div className="flex items-center justify-between gap-2">
        <span className="min-w-0 text-xs font-medium text-muted">
          {label}
          {/* The explanation sits behind the info button's tooltip; this
              hidden copy is what the switch is described by. */}
          <span id={id} className="sr-only">
            {about}
          </span>
          <button
            type="button"
            aria-label={`About ${label}`}
            title={about}
            className="ml-1 inline-flex align-middle text-muted hover:text-accent focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
          >
            <IconAbout aria-hidden className="size-3.5" />
          </button>
        </span>
        <Switch ariaLabel={label} ariaDescribedBy={id} checked={checked} onCheckedChange={onChange} />
      </div>
      <p className="text-[11px] text-faint">{hint}</p>
    </div>
  );
}
