// The Coverage view's modules, under the search and the "no test" filter, and
// last the cases with a test that the record does not have. What is folded,
// and what a search opens, lives here.

import { memo, useCallback, useDeferredValue, useMemo, useState } from "react";
import type { Coverage } from "../../bindings";
import { Button } from "../../components/ui/button";
import { SearchInput } from "../../components/ui/search-input";
import { filterCases, groupByModule, isFiltering, openedBySearch, type Counts } from "../../lib/pwCoverage";
import CoverageModule from "./CoverageModule";
import type { Where } from "./CoverageCaseRow";
import { Hint } from "./parts";

/** The fold of the cases the record does not have; no module's key has a NUL. */
const UNRECORDED = "\0unrecorded";

const say = (n: number) => `${n} ${n === 1 ? "case" : "cases"}`;
const summaryOf = (c: Counts) => `${say(c.cases)} · ${c.automated} automated · ${c.notAutomated} not automated · ${c.changed} changed since`;

/** What the person opened and closed, for one search. */
type Folds = { of: string; open: Record<string, boolean>; all: Record<string, boolean> };
const none = (of: string): Folds => ({ of, open: {}, all: {} });

function CoverageList({ coverage, env, org, project }: { coverage: Coverage; env: string } & Where) {
  const [query, setQuery] = useState("");
  const [noTestOnly, setNoTestOnly] = useState(false);
  // Typing stays ahead of the list.
  const searched = useDeferredValue(query);
  const filter = useMemo(() => ({ query: searched, noTestOnly }), [searched, noTestOnly]);
  const filtering = isFiltering(filter);
  const of = JSON.stringify(filter);
  const [folds, setFolds] = useState<Folds>(() => none(of));
  const now = folds.of === of ? folds : none(of);

  const groups = useMemo(() => groupByModule(coverage.cases), [coverage.cases]);
  const modules = useMemo(
    () => groups.map((g) => ({ ...g, cases: filterCases(g.cases, filter) })).filter((g) => g.cases.length > 0),
    [groups, filter],
  );
  const unrecorded = useMemo(() => filterCases(coverage.unrecorded, filter), [coverage.unrecorded, filter]);
  const searchOpens = useMemo(
    () => (filtering ? openedBySearch([...modules, { key: UNRECORDED, cases: unrecorded }]) : new Set<string>()),
    [filtering, modules, unrecorded],
  );

  const toggle = useCallback(
    (id: string, open: boolean) => setFolds((f) => (f.of === of ? { ...f, open: { ...f.open, [id]: open } } : { ...none(of), open: { [id]: open } })),
    [of],
  );
  const showAll = useCallback(
    (id: string) => setFolds((f) => (f.of === of ? { ...f, all: { ...f.all, [id]: true } } : { ...none(of), all: { [id]: true } })),
    [of],
  );
  const matched = modules.reduce((n, m) => n + m.cases.length, 0);

  return (
    <div className="space-y-2">
      <div className="flex flex-wrap items-center gap-2">
        <SearchInput className="min-w-56 flex-1" aria-label="Search test cases" placeholder="Case number or title" value={query} onChange={setQuery} />
        <Button size="sm" variant={noTestOnly ? "pill" : "outline"} aria-pressed={noTestOnly} onClick={() => setNoTestOnly((on) => !on)}>
          No test
        </Button>
      </div>
      <p role="status" className={filtering ? "text-xs text-muted" : "sr-only"}>
        {!filtering
          ? ""
          : matched + (coverage.listed ? unrecorded.length : 0) === 0
            ? coverage.listed
              ? "No case matches."
              : "No case of the record matches. Cases outside the record were not searched."
            : `${say(matched)} of the record ${matched === 1 ? "matches" : "match"}${coverage.listed && unrecorded.length > 0 ? `, and ${unrecorded.length} not in the record` : ""}.`}
      </p>
      <ul className="space-y-1.5" aria-label="Modules">
        {modules.map((m) => (
          <CoverageModule
            key={m.key}
            id={m.key}
            name={m.name}
            summary={filtering ? `${m.cases.length} match · ${summaryOf(m.counts)}` : summaryOf(m.counts)}
            cases={m.cases}
            open={now.open[m.key] ?? searchOpens.has(m.key)}
            all={now.all[m.key] ?? false}
            onToggle={toggle}
            onShowAll={showAll}
            org={org}
            project={project}
          />
        ))}
      </ul>
      {!coverage.listed ? (
        <Hint>
          {env
            ? "Not in the coverage record: which cases have a test and are not in the record needs this environment's list."
            : "Not in the coverage record: choose an environment to see which cases have a test and are not in the record."}
        </Hint>
      ) : (
        <ul aria-label="Cases the record does not have">
          {unrecorded.length > 0 ? (
            <CoverageModule
              id={UNRECORDED}
              name="Not in the coverage record"
              summary={say(unrecorded.length)}
              cases={unrecorded}
              open={now.open[UNRECORDED] ?? searchOpens.has(UNRECORDED)}
              all={now.all[UNRECORDED] ?? false}
              onToggle={toggle}
              onShowAll={showAll}
              unrecorded
              org={org}
              project={project}
            />
          ) : (
            coverage.unrecorded.length === 0 && (
              <li>
                <Hint>Not in the coverage record: no case.</Hint>
              </li>
            )
          )}
        </ul>
      )}
    </div>
  );
}

export default memo(CoverageList);
