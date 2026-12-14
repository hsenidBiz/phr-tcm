// Reads a wiki "Questions and answers" page into cards. The rules mirror the
// Rust reader (skills/answers/blocks.rs) so the two cannot disagree; both read
// the fixtures under src-tauri/tests/fixtures/answers/. Never throws.

import type { AnswerTarget } from "../../bindings";
import type { AnswerRoleChoice } from "../../lib/answerRole";

export type QuestionTable = { header: string[]; rows: string[][] };

export type QuestionItem = {
  q: number;
  question: string;
  section: "ba" | "se";
  forWhom: string;
  status: string;
  raised: string;
  onDiagram: string;
  sources: { source: string; says: string }[];
  tables: QuestionTable[];
  answer: string;
  answeredBy: string;
  answeredOn: string;
  documentUpdated: string;
  answered: boolean;
};

export type StateFilter = "open" | "answered";

const LABELS = ["Answer:", "Answered by:", "Answered on:", "Document updated:"] as const;
const META_HEADER = ["For", "Status", "Raised", "On the diagram"];

type Section = "ba" | "se" | "closed" | "other";

function sectionOf(heading: string): Section {
  const h = heading.trim().toLowerCase();
  if (h === "for the ba") return "ba";
  if (h === "for the solution engineer") return "se";
  if (h === "closed") return "closed";
  return "other";
}

function labelAt(line: string): number {
  const t = line.trimStart();
  return LABELS.findIndex((l) => t.startsWith(l));
}

// Undo the writer's escape: one leading `\` before `#`, `|`, `>`, a label or
// another `\` (P7). Applies to continuation lines only, never the first line.
// Same test as the Rust writer's starts_with_label: case-insensitive, and no
// leading whitespace is skipped.
function startsWithLabel(line: string): boolean {
  const low = line.toLowerCase();
  return LABELS.some((l) => low.startsWith(l.toLowerCase()));
}

function unescapeLine(line: string): string {
  if (!line.startsWith("\\")) return line;
  const rest = line.slice(1);
  if (/^[#|>\\]/.test(rest) || startsWithLabel(rest)) return rest;
  return line;
}

function cells(line: string): string[] {
  let t = line.trim();
  if (t.startsWith("|")) t = t.slice(1);
  if (t.endsWith("|") && !t.endsWith("\\|")) t = t.slice(0, -1);
  return t.split(/(?<!\\)\|/).map((c) => c.trim().replace(/\\\|/g, "|"));
}

function tablesIn(lines: string[]): QuestionTable[] {
  const out: QuestionTable[] = [];
  let i = 0;
  while (i < lines.length) {
    if (!lines[i].trimStart().startsWith("|")) {
      i++;
      continue;
    }
    const start = i;
    while (i < lines.length && lines[i].trimStart().startsWith("|")) i++;
    const block = lines.slice(start, i);
    if (block.length >= 2) {
      out.push({ header: cells(block[0]), rows: block.slice(2).map(cells) });
    }
  }
  return out;
}

function afterLabel(line: string | undefined, label: string): string {
  if (line === undefined) return "";
  return line.trimStart().slice(label.length).trim();
}

function readBlock(q: number, question: string, section: "ba" | "se", body: string[]): QuestionItem {
  const at = LABELS.map((_, k) => body.findIndex((l) => labelAt(l) === k));
  const answerAt = at[0];
  const head = answerAt >= 0 ? body.slice(0, answerAt) : body;

  let forWhom = "";
  let status = "";
  let raised = "";
  let onDiagram = "";
  let metaTaken = false;
  const sources: { source: string; says: string }[] = [];
  const tables: QuestionTable[] = [];
  for (const t of tablesIn(head)) {
    const isMeta = t.header.length >= 4 && META_HEADER.every((h, k) => t.header[k] === h);
    if (isMeta && !metaTaken) {
      metaTaken = true;
      const r = t.rows[0] ?? [];
      [forWhom, status, raised, onDiagram] = [r[0] ?? "", r[1] ?? "", r[2] ?? "", r[3] ?? ""];
    } else if (t.header[0] === "Source") {
      for (const r of t.rows) sources.push({ source: r[0] ?? "", says: r[1] ?? "" });
    } else {
      tables.push(t);
    }
  }

  let answer = "";
  if (answerAt >= 0) {
    const next = at.slice(1).filter((n) => n > answerAt);
    const end = next.length > 0 ? Math.min(...next) : body.length;
    const parts = [afterLabel(body[answerAt], LABELS[0])];
    for (const l of body.slice(answerAt + 1, end)) parts.push(unescapeLine(l.trim()));
    answer = parts.filter((p) => p !== "").join("\n");
  }
  const one = (k: number) => (at[k] >= 0 ? afterLabel(body[at[k]], LABELS[k]) : "");
  return {
    q,
    question,
    section,
    forWhom,
    status,
    raised,
    onDiagram,
    sources,
    tables,
    answer,
    answeredBy: one(1),
    answeredOn: one(2),
    documentUpdated: one(3),
    answered: answer !== "",
  };
}

export function readQuestions(md: string): QuestionItem[] {
  try {
    const lines = md.split(/\r?\n/);
    const ba: QuestionItem[] = [];
    const se: QuestionItem[] = [];
    let section: Section = "other";
    let i = 0;
    while (i < lines.length) {
      const line = lines[i];
      const h2 = /^##\s+(?!#)(.*)$/.exec(line);
      if (h2) {
        section = sectionOf(h2[1]);
        i++;
        continue;
      }
      const h3 = /^### Q(\d+)\. (.*)$/.exec(line);
      if (!h3) {
        i++;
        continue;
      }
      let end = i + 1;
      while (end < lines.length && !lines[end].startsWith("##")) end++;
      if (section === "ba" || section === "se") {
        const item = readBlock(Number(h3[1]), h3[2].trim(), section, lines.slice(i + 1, end));
        (section === "ba" ? ba : se).push(item);
      }
      i = end;
    }
    return [...ba, ...se];
  } catch {
    return [];
  }
}

/** The questions section a role answers; null (no role chosen) is every section. */
export function sectionOfRole(role: AnswerRoleChoice | null): "ba" | "se" | null {
  if (role === "ba") return "ba";
  if (role === "solution_engineer") return "se";
  return null;
}

export function visibleCards(items: QuestionItem[], role: AnswerRoleChoice | null, state: StateFilter): QuestionItem[] {
  const section = sectionOfRole(role);
  return items.filter(
    (x) => (section === null || x.section === section) && (state === "answered" ? x.answered : !x.answered),
  );
}

/** Open (unanswered) questions in the role's section, or all of them with no role. */
export function openCount(items: QuestionItem[], role: AnswerRoleChoice | null): number {
  return visibleCards(items, role, "open").length;
}

/** A wiki page picked to answer, with no workspace behind it. */
export type AnswerPage = { project: string; wiki: string; path: string; title: string };

export function wikiTarget(p: AnswerPage): AnswerTarget {
  return { kind: "wiki", project: p.project, wiki: p.wiki, path: p.path };
}
