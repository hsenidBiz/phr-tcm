import type { TestCaseFull } from "../../bindings";

export const SKILL_NAME = "phx-test-case-generation";
export type Step = "setup" | "analysis" | "design" | "upload";
export type StageTone = "muted" | "accent" | "success" | "warning";

/** Wording and tone of a stage state (SkillStageView.state), for the table's pill. */
export function stageLabel(state: string, upload?: boolean): { text: string; tone: StageTone } {
  switch (state) {
    case "pending":
      return { text: "Not started", tone: "muted" };
    case "drafted":
      return { text: "Drafted", tone: "accent" };
    case "published":
      return { text: "Published", tone: "success" };
    case "stale":
      return upload ? { text: "Partly uploaded", tone: "warning" } : { text: "Out of date", tone: "warning" };
    case "done":
      return { text: "Done", tone: "success" };
    default:
      return { text: state, tone: "muted" };
  }
}

const COMMAND = "/tcm:generate-test-cases";

/** The line the person pastes into the assistant. Null when what the line needs is missing. */
export function commandLine(
  step: Step,
  ctx: { feature?: string; featurePath?: string; wiki?: string; pbiId?: number | null; localOnly?: boolean },
): string | null {
  const { feature, featurePath, wiki, pbiId } = ctx;
  const local = ctx.localOnly ? " --no-upload" : "";
  switch (step) {
    case "setup":
      if (featurePath && wiki) return `${COMMAND} setup "${featurePath}" --wiki "${wiki}"${local}`;
      if (feature) return `${COMMAND} setup --dir ${feature}${local}`;
      return null;
    case "analysis":
    case "design":
      return feature ? `${COMMAND} ${step} --dir ${feature}` : null;
    case "upload":
      return feature && typeof pbiId === "number" ? `${COMMAND} upload ${pbiId} --dir ${feature}` : null;
  }
}

/** Journey charts in drawing order: journeys.svg, or journeys-1.svg, journeys-2.svg ... */
export function journeyCharts(files: string[]): string[] {
  const rank = (f: string): number | null => {
    const m = /(?:^|\/)journeys(?:-(\d+))?\.svg$/.exec(f);
    if (!m) return null;
    return m[1] === undefined ? 0 : Number(m[1]);
  };
  return files
    .map((f) => ({ f, r: rank(f) }))
    .filter((x): x is { f: string; r: number } => x.r !== null)
    .sort((a, b) => a.r - b.r)
    .map((x) => x.f);
}

function cells(line: string): string[] | null {
  const t = line.trim();
  if (!t.startsWith("|")) return null;
  const parts = t.split("|").map((c) => c.trim());
  parts.shift();
  if (parts.length && parts[parts.length - 1] === "") parts.pop();
  return parts;
}

const isRule = (c: string[]) => c.length > 0 && c.every((x) => /^:?-+:?$/.test(x));

/** Data rows of the markdown tables under the headings `onHeading` switches on. */
function tableRows(md: string, onHeading: (line: string, state: { on: boolean }) => void): { cells: string[]; journey: string }[] {
  const out: { cells: string[]; journey: string }[] = [];
  const state = { on: false };
  let journey = "";
  let headerSeen = false;
  for (const line of md.split(/\r?\n/)) {
    if (/^#{1,6}\s/.test(line)) {
      const j = /^###\s+(.*)$/.exec(line);
      if (j) journey = j[1].trim();
      onHeading(line, state);
      headerSeen = false;
      continue;
    }
    const c = cells(line);
    if (!c) {
      headerSeen = false;
      continue;
    }
    if (!state.on) continue;
    if (!headerSeen) {
      headerSeen = true;
      continue;
    }
    if (isRule(c)) continue;
    out.push({ cells: c, journey });
  }
  return out;
}

export type EdgeCase = { no: string; journey: string; text: string; uacs: string; kind: string };

/** Rows of every "#### Edge cases" table in test-analysis.md, each tagged with the "### " journey heading above it. */
export function edgeCases(md: string): EdgeCase[] {
  return tableRows(md, (line, s) => {
    s.on = /^####\s+Edge cases\s*$/i.test(line);
  }).map(({ cells: c, journey }) => ({
    no: c[0] ?? "",
    journey,
    text: c[1] ?? "",
    uacs: c[2] ?? "",
    kind: c[3] ?? "",
  }));
}

export type QuestionRow = { no: string; question: string; owner: string; status: string };

/** Rows of the "## Summary" table in questions-and-answers.md. */
export function questionRows(md: string): QuestionRow[] {
  return tableRows(md, (line, s) => {
    s.on = /^##\s+Summary\s*$/i.test(line);
  }).map(({ cells: c }) => ({
    no: c[0] ?? "",
    question: c[1] ?? "",
    owner: c[2] ?? "",
    status: c[3] ?? "",
  }));
}

/** The sentence the workspace gives for "no upload" (`LOCAL_ONLY` in the Rust registry), copied word for word. */
export const LOCAL_ONLY = "the workspace is local only. Run setup --upload to turn uploads on";

/** A reason from the workspace shown as a sentence: the first character in capitals, nothing else touched. */
export function sentence(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}
export const LOCAL_ONLY_SENTENCE = sentence(LOCAL_ONLY);

/**
 * Azure DevOps shows `###Description` (no space) as a heading; CommonMark needs the space. Insert one after 1-6
 * hashes that run straight into a letter, or into bold or italic markers before a letter or digit (`###**1.1 Description**`). Bare digits stay (`#138110` is a work item), fenced code is left alone,
 * and every line ending is kept.
 */
export function wikiMarkdown(md: string): string {
  let fence: string | null = null;
  return md
    .split(/(\r\n|\n|\r)/)
    .map((part, i) => {
      if (i % 2 === 1) return part;
      const f = /^ {0,3}(`{3,}|~{3,})/.exec(part);
      if (fence === null) {
        // A backtick fence's info string may not hold a backtick: "```x```" is a paragraph.
        if (f && !(f[1][0] === "`" && part.slice(f[0].length).includes("`"))) {
          fence = f[1];
          return part;
        }
      } else {
        if (f && f[1][0] === fence[0] && f[1].length >= fence.length && part.trim() === f[1]) fence = null;
        return part;
      }
      // "###**Description**": the wiki also reads hashes before bold or italic text as a heading, when the
      // emphasis closes on the line ("#_x" stays text). A work item is never written in bold, so a number after the markers is fine.
      return part.replace(/^( {0,3}#{1,6})(?=\p{L}|(\*{1,3}|_{1,3})[\p{L}\p{N}].*\2)/u, "$1 ");
    })
    .join("");
}

/** `Module: m · Feature: f`, an unset name shown as "not set". */
export function namesLine(names: { module: string | null; feature: string | null }): string {
  const v = (x: string | null) => (x && x.trim() !== "" ? x : "not set");
  return `Module: ${v(names.module)} · Feature: ${v(names.feature)}`;
}

/** Azure DevOps writes a picture's size inside the link: `![a](x.png =400x)`. Marked would read it all as the address. */
const SIZE_SUFFIX = /(!\[[^[\]\n]*\]\(\s*[^()\s]+)\s+=\d*x\d*(\s*\))/g;

/** The picture file a link under `attachments/` names, decoded; null for any other target. */
export function attachmentName(target: string): string | null {
  const t = target.trim();
  if (!/^attachments\//i.test(t)) return null;
  try {
    const name = decodeURIComponent(t.slice("attachments/".length));
    return name !== "" && !/[\\/]/.test(name) ? name : null;
  } catch {
    return null;
  }
}

/**
 * Removes markdown images whose target is a local file other than one in `attachments/` (no scheme, no leading "/"),
 * and the ` =400x` size suffix from the ones that stay. With `keepAttachments`, an `attachments/` picture stays for MarkdownView's `pictures` to show.
 */
export function stripLocalImages(md: string, keepAttachments = false): string {
  return md
    .replace(SIZE_SUFFIX, "$1$2")
    .replace(/!\[[^[\]\n]*\]\(\s*([^()\s]+)(?:\s+"[^"\n]*")?\s*\)/g, (whole, target: string) =>
      /^[a-z][a-z0-9+.-]*:/i.test(target) || target.startsWith("/") || (keepAttachments && attachmentName(target) !== null) ? whole : "",
    );
}

export type DesignCase = {
  id: string;
  title: string;
  type: string;
  priority: number | null;
  technique: string;
  topic: string;
  preconditions: string[];
  steps: { do: string; expect: string }[];
  ado: number | null;
};
export type DesignRead =
  | { ok: true; title: string; module: string; commonPreconditions: string[]; cases: DesignCase[] }
  | { ok: false; error: string };

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const str = (v: unknown): string => (typeof v === "string" ? v : "");
const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);
const strings = (v: unknown): string[] => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);

function readCase(v: unknown, topic: string): DesignCase | null {
  if (!isObj(v)) return null;
  const steps = (Array.isArray(v.steps) ? v.steps : []).filter(isObj).map((s) => ({ do: str(s.do), expect: str(s.expect) }));
  return {
    id: typeof v.id === "number" ? String(v.id) : str(v.id),
    title: str(v.title),
    type: str(v.type),
    priority: num(v.priority),
    technique: str(v.technique),
    topic,
    preconditions: strings(v.preconditions),
    steps,
    ado: num(v.ado),
  };
}

const MAX_DEPTH = 32;
const MAX_CASES = 20000;

/** Walks the topic tree with an explicit stack (no recursion), ignoring levels past MAX_DEPTH. */
function walkTopics(topics: unknown, out: DesignCase[]): void {
  type Node = { t: unknown; prefix: string; depth: number };
  const stack: Node[] = [];
  const push = (list: unknown, prefix: string, depth: number) => {
    if (!Array.isArray(list) || depth >= MAX_DEPTH) return;
    for (let i = list.length - 1; i >= 0; i--) stack.push({ t: list[i], prefix, depth });
  };
  push(topics, "", 0);
  while (stack.length > 0 && out.length < MAX_CASES) {
    const { t, prefix, depth } = stack.pop() as Node;
    if (!isObj(t)) continue;
    const label = str(t.label);
    const topic = label === "" ? prefix : prefix === "" ? label : `${prefix} / ${label}`;
    if (Array.isArray(t.cases)) {
      for (const c of t.cases) {
        if (out.length >= MAX_CASES) break;
        const r = readCase(c, topic);
        if (r) out.push(r);
      }
    }
    push(t.children, topic, depth + 1);
  }
}

/** Reads test-design/test-cases.json, walking topics -> children -> ... -> cases at any depth. Never throws. */
export function readDesign(json: string): DesignRead {
  let data: unknown;
  try {
    data = JSON.parse(json);
  } catch (e) {
    const msg = e instanceof Error ? e.message : String(e);
    return { ok: false, error: `test-cases.json could not be read: ${msg}` };
  }
  if (!isObj(data)) return { ok: false, error: "test-cases.json could not be read: it is not a design file" };
  try {
    const cases: DesignCase[] = [];
    walkTopics(data.topics, cases);
    return { ok: true, title: str(data.title), module: str(data.module).trim(), commonPreconditions: strings(data.common_preconditions), cases };
  } catch (e) {
    const msg = e instanceof Error ? e.message : String(e);
    return { ok: false, error: `test-cases.json could not be read: ${msg}` };
  }
}

/** A design case in the shape View Test Cases' row draws, plus what the row shows in place of "#id". */
export function toCaseRow(
  c: DesignCase,
  common: string[],
  upload?: { title: string; tags: string[] },
): { full: TestCaseFull; idLabel: string; meta: string } {
  const full: TestCaseFull = {
    id: c.ado ?? 0,
    // The full title and the tags are what the upload sends: Rust computes them (`skill_design_cases`), never this file.
    title: upload?.title ?? c.title,
    tags: upload ? upload.tags.join("; ") : "",
    automation_status: "",
    steps: c.steps.map((s) => ({ action: s.do, expected: s.expect })),
    steps_legacy: null,
    step_ids: [],
    steps_xml: "",
    module_value: "",
    preconditions: [...common, ...c.preconditions].map((p) => `- ${p}`).join("\n"),
    preconditions_legacy: null,
    preconditions_stored: null,
    priority: c.priority,
  };
  const idLabel = c.ado !== null ? `${c.id} · #${c.ado}` : c.id;
  const meta = [c.priority !== null ? `P${c.priority}` : null, c.type, c.steps.length === 1 ? "1 step" : `${c.steps.length} steps`]
    .filter((p): p is string => !!p)
    .join(" · ");
  return { full, idLabel, meta };
}

export type PublishPage = {
  file: string;
  path: string;
  action: "create" | "update" | "unchanged";
  newText: string | null;
  oldText: string | null;
  omitted: string | null;
  /** Questions whose answer on the wiki this publish would remove or change. */
  answersRemoved: string[];
};
const trimEnd1 = (t: string) => t.replace(/\r\n/g, "\n").replace(/\n$/, "");
/** An update whose old and new text match (same normalisation as lineDiff): the page is saved again as it was. */
export function isSavedAgain(page: PublishPage): boolean {
  return page.action === "update" && page.oldText !== null && page.newText !== null && trimEnd1(page.oldText) === trimEnd1(page.newText);
}
export type PublishView = {
  stage: string;
  parent: { path: string; action: "exists" | "create" };
  pages: PublishPage[];
  attachments: { file: string; name: string; action: "upload" | "keep" }[];
  loose: string[];
  notes: string[];
  comment: { task: number; title: string | null; type: string | null; text: string } | null;
};

const strOrNull = (v: unknown): string | null => (typeof v === "string" ? v : null);

/** The publish question's payload (the dry run). Null when it is not that shape. Never throws. */
export function readPublishPlan(payload: unknown): PublishView | null {
  if (!isObj(payload) || !Array.isArray(payload.pages)) return null;
  const pages: PublishPage[] = [];
  for (const p of payload.pages) {
    if (!isObj(p) || typeof p.path !== "string") return null;
    if (p.action !== "create" && p.action !== "update" && p.action !== "unchanged") return null;
    const newText = strOrNull(p.new_text);
    const omitted = strOrNull(p.diff_omitted);
    if (p.action !== "unchanged" && newText === null && omitted === null) return null;
    let answersRemoved: string[] = [];
    if (p.answers_removed !== undefined && p.answers_removed !== null) {
      // Fail closed: a warning the panel cannot read must not pass as no warning.
      if (!Array.isArray(p.answers_removed) || !p.answers_removed.every((q) => typeof q === "string")) return null;
      answersRemoved = p.answers_removed as string[];
    }
    pages.push({
      file: str(p.file),
      path: p.path,
      action: p.action,
      newText,
      oldText: strOrNull(p.old_text),
      omitted,
      answersRemoved,
    });
  }
  const parentRaw = isObj(payload.parent_page) ? payload.parent_page : null;
  const parent = {
    path: parentRaw ? str(parentRaw.path) : "",
    action: parentRaw?.action === "create" ? ("create" as const) : ("exists" as const),
  };
  const attachments: PublishView["attachments"] = [];
  if (payload.attachments !== undefined && payload.attachments !== null) {
    // Fail closed: the yes must never cover a file or comment the panel could not show.
    if (!Array.isArray(payload.attachments)) return null;
    for (const a of payload.attachments) {
      if (!isObj(a) || typeof a.file !== "string" || typeof a.name !== "string") return null;
      if (a.action !== "upload" && a.action !== "keep") return null;
      attachments.push({ file: a.file, name: a.name, action: a.action });
    }
  }
  let notes: string[] = [];
  if (payload.notes !== undefined && payload.notes !== null) {
    // Fail closed: a note the panel cannot read must not pass as no note.
    if (!Array.isArray(payload.notes) || !payload.notes.every((n) => typeof n === "string")) return null;
    notes = payload.notes as string[];
  }
  let comment: PublishView["comment"] = null;
  if (payload.comment !== undefined && payload.comment !== null) {
    if (!isObj(payload.comment) || typeof payload.comment.task !== "number" || typeof payload.comment.text !== "string") {
      return null;
    }
    comment = {
      task: payload.comment.task,
      title: strOrNull(payload.comment.title),
      type: strOrNull(payload.comment.type),
      text: payload.comment.text,
    };
  }
  return {
    stage: str(payload.stage),
    parent,
    pages,
    attachments,
    loose: strings(payload.links_left_as_they_are),
    notes,
    comment,
  };
}

/** The largest side a diagram may ask for; browsers stop laying out near here, and an attribute past 1e21 is misread. */
const MAX_SVG_SIDE = 32767;

/**
 * The size a drawn diagram asks for: the width and height on its root `<svg` tag (after any comments, prolog and
 * doctype), else the last two numbers of its viewBox. Finite positive numbers up to 32767 only; null otherwise.
 */
export function svgSize(svg: string): { w: number; h: number } | null {
  const body = svg
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/<\?[\s\S]*?\?>/g, "")
    .replace(/<!DOCTYPE[^[>]*(?:\[[\s\S]*?\])?\s*>/gi, "");
  const tag = /<svg\b[^>]*>/i.exec(body)?.[0];
  if (!tag) return null;
  const attr = (name: string) => new RegExp(String.raw`\s${name}\s*=\s*["']([^"']*)["']`, "i").exec(tag)?.[1];
  const num = (v: string | undefined) => {
    const m = v === undefined ? null : /^\s*([0-9]*\.?[0-9]+(?:e[+-]?[0-9]+)?)\s*(?:px)?\s*$/i.exec(v);
    return m ? Number(m[1]) : NaN;
  };
  const ok = (w: number, h: number) => w > 0 && h > 0 && w <= MAX_SVG_SIDE && h <= MAX_SVG_SIDE;
  const w = num(attr("width"));
  const h = num(attr("height"));
  if (ok(w, h)) return { w, h };
  const vb = attr("viewBox")?.trim().split(/[\s,]+/).map(num);
  if (vb && vb.length === 4 && ok(vb[2], vb[3])) return { w: vb[2], h: vb[3] };
  return null;
}
