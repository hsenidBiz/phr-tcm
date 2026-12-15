import { useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { commands, type SkillWorkspaceSummary, type WikiHit } from "../../bindings";
import { Button } from "../../components/ui/button";
import { Checkbox } from "../../components/ui/checkbox";
import Combobox from "../../components/ui/combobox";
import { SearchInput } from "../../components/ui/search-input";
import { IconAdd, IconGoTo, IconHideDetails } from "../../lib/actionIcons";
import { unwrap } from "../../lib/ipc";
import CommandLine from "./CommandLine";
import { commandLine } from "./model";
import type { AnswerPage } from "./questions";
import { isTemplatePage, wikiCrumb, wikiName } from "./wikiCrumb";

/** Pick a feature that already has a workspace, or find its wiki page to set a new one up. */
export default function FeaturePicker({
  org,
  project,
  workspaces,
  feature,
  onFeature,
  canSetUp = true,
  onAnswer,
}: {
  org: string;
  /** The bridge's project (R14), as the screen receives it. */
  project: string;
  workspaces: SkillWorkspaceSummary[];
  feature: string | null;
  onFeature: (feature: string) => void;
  /** False for a person without the skill: a pick goes straight to answering. */
  canSetUp?: boolean;
  onAnswer?: (page: AnswerPage) => void;
}) {
  const [text, setText] = useState("");
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [localOnly, setLocalOnly] = useState(false);
  const [picked, setPicked] = useState<WikiHit | null>(null);

  useEffect(() => {
    const t = text.trim();
    if (!t) {
      setQuery("");
      return;
    }
    const h = setTimeout(() => setQuery(t), 250);
    return () => clearTimeout(h);
  }, [text]);

  const hits = useQuery({
    queryKey: ["wiki-pages", org, project, query],
    queryFn: () => unwrap(commands.searchWikiPages(org, project, query)),
    enabled: !!query && !!org && !!project,
  });

  const shown = hits.data?.filter((h) => !isTemplatePage(h.path));
  const hasWorkspaces = workspaces.length > 0;
  const showSearch = !hasWorkspaces || open;
  const toggle = () => {
    if (open) {
      setText("");
      setPicked(null);
      setLocalOnly(false);
    }
    setOpen(!open);
  };

  const line = picked && canSetUp ? commandLine("setup", { featurePath: picked.path, wiki: picked.wiki_name, localOnly }) : null;
  const answer = (hit: WikiHit) =>
    onAnswer?.({ project: hit.project, wiki: hit.wiki_name, path: hit.path, title: wikiName(hit.file_name) });
  const pick = (hit: WikiHit) => {
    if (canSetUp) setPicked(hit);
    else answer(hit);
  };

  return (
    // Grows into the row's spare width, so a deep wiki location shows more of its path.
    <div className="flex w-full min-w-0 max-w-4xl flex-1 basis-[28rem] flex-col gap-3">
      {hasWorkspaces && (
        <Combobox
          ariaLabel="Feature"
          value={feature ?? ""}
          items={workspaces.map((w) => ({ value: w.feature, label: w.title }))}
          onChange={(v) => v && onFeature(v)}
          clearable={false}
        />
      )}
      {hasWorkspaces && (
        <div>
          <Button size="sm" variant="outline" aria-expanded={open} onClick={toggle}>
            {open ? <IconHideDetails aria-hidden /> : <IconAdd aria-hidden />}
            {open ? "Hide" : "Set up another feature"}
          </Button>
        </div>
      )}
      {showSearch && (
        <div className="flex flex-col gap-2">
          <SearchInput
            aria-label="Find the feature's wiki page"
            placeholder="Find the feature's wiki page"
            value={text}
            onChange={(v) => {
              setText(v);
              setPicked(null);
            }}
          />
          {query && hits.isError && <p className="text-sm text-danger">{hits.error?.message}</p>}
          {query && shown && shown.length === 0 && (
            <p className="text-sm text-muted">No wiki pages match "{query}".</p>
          )}
          {query && shown && shown.length > 0 && (
            <ul className="max-h-80 divide-y divide-border overflow-y-auto rounded border border-border">
              {shown.map((hit) => (
                <li key={`${hit.wiki_name}${hit.path}`}>
                  <button
                    className="flex w-full min-w-0 flex-col gap-0.5 px-2 py-1.5 text-left hover:bg-accent-soft"
                    aria-label={wikiName(hit.file_name)}
                    title={hit.path}
                    onClick={() => pick(hit)}
                  >
                    <span className="text-sm text-text">{wikiName(hit.file_name)}</span>
                    <span className="w-full truncate text-xs text-faint">{wikiCrumb(hit.path, hit.wiki_name)}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
          {picked && canSetUp && (
            <label className="flex items-center gap-2 text-sm text-text">
              <Checkbox ariaLabel="Local only (no publish or upload)" checked={localOnly} onCheckedChange={setLocalOnly} />
              <span className="label-trim">Local only (no publish or upload)</span>
            </label>
          )}
          {line && (
            <div className="flex flex-col gap-1">
              <p className="text-sm text-muted">
                Paste this into the assistant. It downloads the feature's requirement and solution pages into a new workspace.
              </p>
              <CommandLine line={line} label="setup" />
            </div>
          )}
          {picked && canSetUp && onAnswer && (
            <div>
              <Button size="sm" variant="outline" onClick={() => answer(picked)}>
                <IconGoTo aria-hidden />
                Answer its questions
              </Button>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
