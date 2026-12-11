import { memo, useState, type ReactNode } from "react";
import MarkdownView from "../../components/MarkdownView";
import { IconHideDetails, IconShowDetails } from "../../lib/actionIcons";
import Chart from "./Chart";
import JourneysView from "./journeys/JourneysView";
import type { Badge } from "./journeys/journeyModel";
import { edgeCases, journeyCharts, questionRows, stripLocalImages } from "./model";
import { useWorkspaceFile } from "./queries";
import UacLinks from "./UacLinks";

const ANALYSIS = "test-analysis/test-analysis.md";
const QUESTIONS = "test-analysis/questions-and-answers.md";
const JOURNEYS_JSON = "test-analysis/journeys.json";
const JOURNEYS_SVG = "test-analysis/journeys.svg";
const NO_BADGE = () => {};

function Disclosure({ label, children }: { label: string; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="space-y-2">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        className="flex items-center gap-1.5 text-sm text-accent hover:underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
      >
        {open ? <IconHideDetails aria-hidden /> : <IconShowDetails aria-hidden />}
        {label}
      </button>
      {open && children}
    </div>
  );
}

const isBa = (owner: string) => owner.trim().toLowerCase() === "ba";
const isSe = (owner: string) => owner.trim().toLowerCase() === "solution engineer";

/** "3 open questions: 2 for the BA, 1 for the Solution Engineer." */
function openLine(rows: { owner: string; status: string }[]): string {
  const open = rows.filter((r) => r.status.trim().toLowerCase() === "open");
  if (open.length === 0) return "No open questions.";
  const ba = open.filter((r) => isBa(r.owner)).length;
  const se = open.filter((r) => isSe(r.owner)).length;
  const parts = [ba > 0 && `${ba} for the BA`, se > 0 && `${se} for the Solution Engineer`].filter(Boolean);
  return `${open.length} open question${open.length === 1 ? "" : "s"}${parts.length ? `: ${parts.join(", ")}` : ""}.`;
}

const TH = "px-2 py-1 text-left text-xs font-medium text-muted";
const TD = "px-2 py-1 align-top text-sm text-text";

/** The analysis stage: journey diagrams, edge cases, questions, read only. */
function AnalysisPanelView({ org, feature, files, onBadge = NO_BADGE }: { org: string; feature: string; files: string[]; onBadge?: (b: Badge) => void }) {
  const native = files.includes(JOURNEYS_JSON);
  const charts = journeyCharts(files);
  // The layout is drawn natively; its svg is only the fallback picture.
  const parts = native ? charts.filter((p) => p !== JOURNEYS_SVG) : charts;
  const hasAnalysis = files.includes(ANALYSIS);
  const hasQuestions = files.includes(QUESTIONS);
  const analysis = useWorkspaceFile(org, feature, hasAnalysis ? ANALYSIS : null);
  const questions = useWorkspaceFile(org, feature, hasQuestions ? QUESTIONS : null);

  if (!hasAnalysis && charts.length === 0 && !native && !hasQuestions) {
    return <p className="text-sm text-muted">No test analysis yet. Copy the analysis command from the table above and paste it into the assistant.</p>;
  }

  const edges = analysis.data !== undefined ? edgeCases(analysis.data) : null;
  const rows = questions.data !== undefined ? questionRows(questions.data) : null;

  return (
    <div className="space-y-5">
      {(charts.length > 0 || native) && (
        <section aria-label="User journeys" className="space-y-2">
          <h3 className="text-sm font-medium text-text">User journeys</h3>
          {native && (
            <JourneysView
              org={org}
              feature={feature}
              svgPath={charts.includes(JOURNEYS_SVG) ? JOURNEYS_SVG : null}
              label="User journeys"
              onBadge={onBadge}
            />
          )}
          {parts.map((path, i) => {
            const n = native ? i + 2 : i + 1;
            return <Chart key={path} org={org} feature={feature} path={path} label={n === 1 ? "User journeys" : `User journeys, part ${n}`} />;
          })}
        </section>
      )}

      {hasAnalysis && (
        <section data-uac-origin="Edge cases" className="space-y-2">
          <h3 className="text-sm font-medium text-text">Edge cases</h3>
          {analysis.isError ? (
            <p className="text-sm text-danger">{analysis.error.message}</p>
          ) : edges === null ? null : edges.length === 0 ? (
            <p className="text-sm text-muted">No edge cases listed.</p>
          ) : (
            <table aria-label="Edge cases" className="w-full border-collapse">
              <thead>
                <tr className="border-b border-border">
                  {["No.", "Journey", "Edge case", "UACs", "Stated or derived"].map((h) => (
                    <th key={h} scope="col" className={TH}>{h}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {edges.map((e, i) => (
                  <tr key={`${e.no}-${i}`} className="border-b border-border/60">
                    <td className={TD}>{e.no}</td>
                    <td className={TD}>{e.journey}</td>
                    <td className={TD}>{e.text}</td>
                    <td className={TD}><UacLinks text={e.uacs} onUac={(label) => onBadge({ kind: "uac", label, text: label })} /></td>
                    <td className={TD}>{e.kind}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>
      )}

      {hasQuestions && (
        <section className="space-y-2">
          <h3 className="text-sm font-medium text-text">Questions</h3>
          {questions.isError ? (
            <p className="text-sm text-danger">{questions.error.message}</p>
          ) : rows === null ? null : (
            <>
              <p className="text-sm text-muted">
                {rows.length === 0 && (questions.data ?? "").trim() !== ""
                  ? "No question table found in the questions file. Open it in full below."
                  : openLine(rows)}
              </p>
              {rows.length > 0 && (
                <table aria-label="Questions" className="w-full border-collapse">
                  <thead>
                    <tr className="border-b border-border">
                      {["No.", "Question", "For", "Status"].map((h) => (
                        <th key={h} scope="col" className={TH}>{h}</th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {rows.map((r, i) => (
                      <tr key={`${r.no}-${i}`} className="border-b border-border/60">
                        <td className={TD}>{r.no}</td>
                        <td className={TD}>{r.question}</td>
                        <td className={TD}>{r.owner}</td>
                        <td className={TD}>{r.status}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
              <Disclosure label="Show the questions and answers in full">
                <MarkdownView text={stripLocalImages(questions.data ?? "")} />
              </Disclosure>
            </>
          )}
        </section>
      )}

      {hasAnalysis && analysis.data !== undefined && (
        <Disclosure label="Show the full test analysis">
          <MarkdownView text={stripLocalImages(analysis.data)} />
        </Disclosure>
      )}
    </div>
  );
}

// Typing an answer re-renders the workspace; this panel (and the journeys under it) does not need to re-parse for that.
const AnalysisPanel = memo(AnalysisPanelView);
export default AnalysisPanel;
