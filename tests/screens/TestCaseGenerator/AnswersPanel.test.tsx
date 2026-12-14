import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { AnswerTarget } from "../../../src/bindings";
import { setAnswerRole } from "../../../src/lib/answerRole";
import AnswersPanel from "../../../src/screens/TestCaseGenerator/AnswersPanel";
import { answerTargetKey } from "../../../src/screens/TestCaseGenerator/queries";

const toastSuccess = vi.hoisted(() => vi.fn());
vi.mock("../../../src/lib/toast", () => ({ toast: { success: toastSuccess, error: vi.fn(), info: vi.fn() } }));

const FIX = resolve(__dirname, "../../../src-tauri/tests/fixtures/answers");
const PAGE = readFileSync(resolve(FIX, "questions-page.md"), "utf8");
const FILLED = readFileSync(resolve(FIX, "questions-page.filled.md"), "utf8");
const PAGE_PATH = "/HR/Leave/Test Analysis/Questions and answers";
const PAGE_READ = {
  state: "page", title: "Leave", page_path: PAGE_PATH, text: PAGE, version: '"v1"',
  answering_as: "Avin Alwis", newer_on_wiki: false, store: "wiki",
};
const TARGET: AnswerTarget = { kind: "workspace", feature: "leave" };
const REQUEST = { version: '"v1"', answers: [{ q: 1, answer: "Yes", document_updated: null }], role: "ba" };
const READY = { state: "ready", page_path: PAGE_PATH, old_text: PAGE, new_text: FILLED, shown: "abc" };

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];

function setup(answers: Record<string, unknown>, target: AnswerTarget = TARGET, focus: { q: number; n: number } | null = null) {
  calls = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    const a = answers[cmd];
    if (typeof a === "function") return (a as (n: number) => unknown)(calls.filter((c) => c.cmd === cmd).length);
    if (a instanceof Error) throw a;
    return a ?? null;
  });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <AnswersPanel key={answerTargetKey(target)} org="acme" target={target} focus={focus} />
    </QueryClientProvider>,
  );
  return client;
}
const count = (cmd: string) => calls.filter((c) => c.cmd === cmd).length;

async function pick(label: string, option: string) {
  fireEvent.click(screen.getByRole("combobox", { name: label }));
  fireEvent.click(await screen.findByRole("option", { name: option }));
}
async function typeAnswer(q: number, text: string) {
  fireEvent.change(await screen.findByRole("textbox", { name: `Answer to Q${q}` }), { target: { value: text } });
}

beforeEach(() => { setAnswerRole("ba"); toastSuccess.mockClear(); });
afterEach(() => { clearMocks(); localStorage.clear(); });

test("open cards show by default, and the filters switch them", async () => {
  setup({ skill_questions_read: PAGE_READ });
  expect(await screen.findByRole("heading", { level: 3, name: "Waiting on an answer" })).toBeInTheDocument();
  expect(await screen.findByRole("article", { name: /^Q1\./ })).toBeInTheDocument();
  expect(screen.queryByRole("article", { name: /^Q4\./ })).toBeNull();
  expect(screen.queryByRole("article", { name: /^Q2\./ })).toBeNull();
  await pick("Show", "Answered");
  expect(screen.getByRole("article", { name: /^Q2\./ })).toBeInTheDocument();
  expect(screen.queryByRole("article", { name: /^Q1\./ })).toBeNull();
  await pick("Show", "Open");
  await pick("Role", "Solution Engineer");
  expect(screen.getByRole("article", { name: /^Q4\./ })).toBeInTheDocument();
  expect(screen.queryByRole("article", { name: /^Q1\./ })).toBeNull();
  await pick("Show", "Answered");
  expect(screen.getByText("No questions match these filters.")).toBeInTheDocument();
});

test("save previews, asks with the page named, then writes with what was shown", async () => {
  setup({ skill_questions_read: PAGE_READ, skill_answers_preview: READY, skill_answers_save: { state: "saved" } });
  await typeAnswer(1, "Yes");
  expect(screen.getByText("Answering as Avin Alwis")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Save answers" }));
  const dialog = await screen.findByRole("dialog", { name: "Save these answers to the wiki?" });
  expect(within(dialog).getByText(PAGE_PATH)).toBeInTheDocument();
  expect(within(dialog).getByText(/lines? (added|changed)/)).toBeInTheDocument();
  expect(calls.find((c) => c.cmd === "skill_answers_preview")!.args).toEqual({
    organization: "acme", target: TARGET, request: REQUEST,
  });
  fireEvent.click(within(dialog).getByRole("button", { name: "Yes, save to the wiki" }));
  await waitFor(() => expect(toastSuccess).toHaveBeenCalledWith("Answers saved to the wiki."));
  expect(calls.find((c) => c.cmd === "skill_answers_save")!.args).toEqual({
    organization: "acme", target: TARGET, request: REQUEST, shown: "abc",
  });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await waitFor(() => expect(count("skill_questions_read")).toBe(2));
  expect(screen.getByRole("textbox", { name: "Answer to Q1" })).toHaveValue("");
});

test("a page that changed keeps the typed answers and reads again", async () => {
  setup({ skill_questions_read: PAGE_READ, skill_answers_preview: { state: "changed" } });
  await typeAnswer(1, "Yes");
  fireEvent.click(screen.getByRole("button", { name: "Save answers" }));
  const notice = "The page changed on the wiki since it was opened. It has been read again, and your answers are kept.";
  expect(await screen.findByText(notice)).toBeInTheDocument();
  await waitFor(() => expect(count("skill_questions_read")).toBe(2));
  expect(screen.getByRole("textbox", { name: "Answer to Q1" })).toHaveValue("Yes");
});

test("a save that finds the page changed closes the dialog and keeps the answer", async () => {
  setup({ skill_questions_read: PAGE_READ, skill_answers_preview: READY, skill_answers_save: { state: "changed" } });
  await typeAnswer(1, "Yes");
  fireEvent.click(screen.getByRole("button", { name: "Save answers" }));
  fireEvent.click(await screen.findByRole("button", { name: "Yes, save to the wiki" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(screen.getByText(/The page changed on the wiki since it was opened/)).toBeInTheDocument();
  await waitFor(() => expect(count("skill_questions_read")).toBe(2));
  expect(screen.getByRole("textbox", { name: "Answer to Q1" })).toHaveValue("Yes");
});

test("a failed save keeps the typed answers and says why", async () => {
  const sentence = "The answers could not be saved. Settings → Logs has the details.";
  setup({ skill_questions_read: PAGE_READ, skill_answers_preview: READY, skill_answers_save: new Error(sentence) });
  await typeAnswer(1, "Yes");
  fireEvent.click(screen.getByRole("button", { name: "Save answers" }));
  fireEvent.click(await screen.findByRole("button", { name: "Yes, save to the wiki" }));
  const dialog = screen.getByRole("dialog");
  expect(await within(dialog).findByText(sentence)).toBeInTheDocument();
  expect(within(dialog).getByRole("button", { name: "Yes, save to the wiki" })).toBeEnabled();
  expect(within(dialog).getByRole("button", { name: "No" })).toBeEnabled();
  fireEvent.click(within(dialog).getByRole("button", { name: "No" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(screen.getByRole("textbox", { name: "Answer to Q1" })).toHaveValue("Yes");
});

test("save waits for an answer and a role", async () => {
  setAnswerRole(null);
  setup({ skill_questions_read: PAGE_READ });
  const save = await screen.findByRole("button", { name: "Save answers" });
  expect(save).toBeDisabled();
  await pick("Role", "BA");
  expect(localStorage.getItem("tcm-v2-answer-role")).toBe("ba");
  expect(save).toBeDisabled();
  await typeAnswer(1, "Yes");
  expect(save).toBeEnabled();
});

test("there is no For filter and no Document updated box", async () => {
  setup({ skill_questions_read: PAGE_READ });
  await screen.findByRole("article", { name: /^Q1\./ });
  expect(screen.queryByRole("combobox", { name: "For" })).toBeNull();
  expect(screen.queryByRole("textbox", { name: /Document updated/ })).toBeNull();
});

test("the role picker sits above the cards", async () => {
  setup({ skill_questions_read: PAGE_READ });
  const card = await screen.findByRole("article", { name: /^Q1\./ });
  const role = screen.getByRole("combobox", { name: "Role" });
  expect(role.compareDocumentPosition(card) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});

test("with a role only that role's questions show", async () => {
  setup({ skill_questions_read: PAGE_READ });
  await screen.findByRole("article", { name: /^Q1\./ });
  expect(screen.queryByRole("article", { name: /^Q4\./ })).toBeNull();
  expect(screen.getByRole("textbox", { name: "Answer to Q1" })).not.toHaveAttribute("readonly");
});

test("with no role every question shows, read-only, and Save is off", async () => {
  setAnswerRole(null);
  setup({ skill_questions_read: PAGE_READ });
  await screen.findByRole("article", { name: /^Q1\./ });
  expect(screen.getByRole("article", { name: /^Q4\./ })).toBeInTheDocument();
  expect(screen.getByText("Choose your role to answer.")).toBeInTheDocument();
  for (const q of [1, 4]) expect(screen.getByRole("textbox", { name: `Answer to Q${q}` })).toHaveAttribute("readonly");
  expect(screen.getByRole("button", { name: "Save answers" })).toBeDisabled();
});

test("a draft typed under the other role is not sent, and comes back when the role does", async () => {
  setup({ skill_questions_read: PAGE_READ, skill_answers_preview: READY });
  await screen.findByRole("article", { name: /^Q1\./ });
  await pick("Role", "Solution Engineer");
  await typeAnswer(4, "Svc");
  await pick("Role", "BA");
  await typeAnswer(1, "Yes");
  fireEvent.click(screen.getByRole("button", { name: "Save answers" }));
  await screen.findByRole("dialog");
  const request = calls.find((c) => c.cmd === "skill_answers_preview")!.args.request as {
    answers: { q: number; document_updated: string | null }[];
    role: string;
  };
  expect(request.role).toBe("ba");
  expect(request.answers.map((a) => a.q)).toEqual([1]);
  expect(request.answers.every((a) => a.document_updated === null)).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "No" }));
  await pick("Role", "Solution Engineer");
  expect(screen.getByRole("textbox", { name: "Answer to Q4" })).toHaveValue("Svc");
});

test("a focus on the other role's question says whose it is and keeps the role", async () => {
  Element.prototype.scrollIntoView = vi.fn();
  setup({ skill_questions_read: PAGE_READ }, TARGET, { q: 4, n: 1 });
  expect(
    await screen.findByText("Q4 is for the Solution Engineer. Choose that role to answer it."),
  ).toBeInTheDocument();
  expect(screen.getByRole("combobox", { name: "Role" })).toHaveTextContent("BA");
  expect(localStorage.getItem("tcm-v2-answer-role")).toBe("ba");
});

test("a focus with no role shows the card and focuses the card, not a read-only box", async () => {
  setAnswerRole(null);
  Element.prototype.scrollIntoView = vi.fn();
  setup({ skill_questions_read: PAGE_READ }, TARGET, { q: 4, n: 1 });
  const card = await screen.findByRole("article", { name: /^Q4\./ });
  await waitFor(() => expect(document.activeElement).toBe(card));
  expect(Element.prototype.scrollIntoView).toHaveBeenCalled();
});

test("a save that finds the shown changes moved closes the dialog and says so under Save", async () => {
  const moved = "The answers changed since they were shown. Look at the changes again, then save.";
  setup({ skill_questions_read: PAGE_READ, skill_answers_preview: READY, skill_answers_save: new Error(moved) });
  await typeAnswer(1, "Yes");
  fireEvent.click(screen.getByRole("button", { name: "Save answers" }));
  fireEvent.click(await screen.findByRole("button", { name: "Yes, save to the wiki" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(screen.getByText(moved)).toBeInTheDocument();
  expect(screen.getByRole("textbox", { name: "Answer to Q1" })).toHaveValue("Yes");
});

test("with_no_name_save_is_unavailable", async () => {
  setup({ skill_questions_read: { ...PAGE_READ, answering_as: null } });
  expect(await screen.findByText(
    "Your Azure DevOps account has no display name to sign the answers with, so answers cannot be saved.",
  )).toBeInTheDocument();
  await typeAnswer(1, "Yes");
  expect(screen.getByRole("button", { name: "Save answers" })).toBeDisabled();
});

test("no questions yet says so", async () => {
  setup({ skill_questions_read: { state: "no_questions_yet" } });
  expect(await screen.findByText("The analysis has not written its questions yet.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Save answers" })).toBeNull();
});

test("newer on the wiki points at setup", async () => {
  setup({ skill_questions_read: { ...PAGE_READ, newer_on_wiki: true } });
  expect(await screen.findByText("Answers were added on the wiki. Run setup to bring them down.")).toBeInTheDocument();
  expect(screen.getByText("/tcm:generate-test-cases setup --dir leave")).toBeInTheDocument();
});

test("no open questions says so", async () => {
  setup({ skill_questions_read: { ...PAGE_READ, text: FILLED } });
  expect(await screen.findByText("No questions are waiting on an answer.")).toBeInTheDocument();
});

test("a read error shows its sentence and Try again", async () => {
  const sentence = "The questions could not be read. Settings → Logs has the details.";
  setup({ skill_questions_read: (n: number) => { if (n === 1) throw new Error(sentence); return PAGE_READ; } });
  expect(await screen.findByText(sentence)).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(await screen.findByRole("article", { name: /^Q1\./ })).toBeInTheDocument();
});

test("with every question answered the Answered view still lists them and an answer can be replaced", async () => {
  setup({
    skill_questions_read: { ...PAGE_READ, text: FILLED },
    skill_answers_preview: { ...READY, old_text: FILLED },
    skill_answers_save: { state: "saved" },
  });
  expect(await screen.findByText("No questions are waiting on an answer.")).toBeInTheDocument();
  await pick("Show", "Answered");
  const card = await screen.findByRole("article", { name: /^Q1\./ });
  expect(within(card).getByText("Current answer")).toBeInTheDocument();
  fireEvent.change(within(card).getByRole("textbox", { name: "Answer to Q1" }), { target: { value: "No" } });
  expect(screen.getByText("Answering as Avin Alwis")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Save answers" }));
  expect(await screen.findByRole("dialog", { name: "Save these answers to the wiki?" })).toBeInTheDocument();
  expect(calls.find((c) => c.cmd === "skill_answers_preview")!.args.request).toEqual({
    version: '"v1"', answers: [{ q: 1, answer: "No", document_updated: null }], role: "ba",
  });
  fireEvent.click(screen.getByRole("button", { name: "Yes, save to the wiki" }));
  await waitFor(() => expect(toastSuccess).toHaveBeenCalled());
});

test("the confirm dialog names the questions being answered", async () => {
  setup({ skill_questions_read: PAGE_READ, skill_answers_preview: READY });
  await typeAnswer(1, "Yes");
  fireEvent.click(screen.getByRole("button", { name: "Save answers" }));
  const dialog = await screen.findByRole("dialog", { name: "Save these answers to the wiki?" });
  expect(within(dialog).getByText("Answering Q1")).toBeInTheDocument();
});

test("a question focus shows its card and puts the cursor in its answer", async () => {
  Element.prototype.scrollIntoView = vi.fn();
  setAnswerRole("solution_engineer");
  setup({ skill_questions_read: PAGE_READ }, TARGET, { q: 4, n: 1 });
  const box = await screen.findByRole("textbox", { name: "Answer to Q4" });
  await waitFor(() => expect(document.activeElement).toBe(box));
  expect(Element.prototype.scrollIntoView).toHaveBeenCalled();
});

test("a focus on an answered question switches the filter to Answered", async () => {
  Element.prototype.scrollIntoView = vi.fn();
  setup({ skill_questions_read: PAGE_READ }, TARGET, { q: 2, n: 1 });
  expect(await screen.findByRole("article", { name: /^Q2\./ })).toBeInTheDocument();
  expect(screen.getByRole("combobox", { name: "Show" })).toHaveTextContent("Answered");
});

test("a focus on a closed question says so", async () => {
  Element.prototype.scrollIntoView = vi.fn();
  setup({ skill_questions_read: PAGE_READ }, TARGET, { q: 3, n: 1 });
  expect(await screen.findByText("Q3 is not on the questions page, or it is closed.")).toBeInTheDocument();
});

const LOCAL_ONLY = "Answers are saved in this feature's workspace on this computer.";
const NOT_PUBLISHED =
  "Answers are saved in this feature's workspace on this computer. They go to the wiki when the analysis is published.";
const ON_THE_WIKI = "Answers were added on the wiki. Run setup to bring them down.";

test("a local-only workspace says answers stay on this computer", async () => {
  setup({ skill_questions_read: { ...PAGE_READ, store: "workspace_local_only" } });
  expect(await screen.findByText(LOCAL_ONLY)).toBeInTheDocument();
  expect(screen.queryByText(NOT_PUBLISHED)).toBeNull();
  expect(screen.queryByText(ON_THE_WIKI)).toBeNull();
  expect(screen.queryByText("setup")).toBeNull();
});

test("an unpublished workspace says answers go to the wiki on publish", async () => {
  setup({ skill_questions_read: { ...PAGE_READ, store: "workspace" } });
  expect(await screen.findByText(NOT_PUBLISHED)).toBeInTheDocument();
});

test("a published workspace shows no store line", async () => {
  setup({ skill_questions_read: PAGE_READ });
  await screen.findByRole("article", { name: /^Q1\./ });
  expect(screen.queryByText(LOCAL_ONLY)).toBeNull();
  expect(screen.queryByText(NOT_PUBLISHED)).toBeNull();
});

test("answering a local workspace saves through the same preview and save", async () => {
  setup({
    skill_questions_read: { ...PAGE_READ, store: "workspace" },
    skill_answers_preview: READY,
    skill_answers_save: { state: "saved" },
  });
  await typeAnswer(1, "Yes");
  fireEvent.click(screen.getByRole("button", { name: "Save answers" }));
  const dialog = await screen.findByRole("dialog", { name: "Save these answers in the workspace?" });
  fireEvent.click(within(dialog).getByRole("button", { name: "Yes, save in the workspace" }));
  await waitFor(() => expect(toastSuccess).toHaveBeenCalledWith("Answers saved in the workspace."));
  expect(toastSuccess).not.toHaveBeenCalledWith("Answers saved to the wiki.");
  expect(calls.find((c) => c.cmd === "skill_answers_save")!.args).toEqual({
    organization: "acme", target: TARGET, request: REQUEST, shown: "abc",
  });
});

test("a local save that finds the file changed does not mention the wiki", async () => {
  setup({
    skill_questions_read: { ...PAGE_READ, store: "workspace_local_only" },
    skill_answers_preview: { state: "changed" },
  });
  await typeAnswer(1, "Yes");
  fireEvent.click(screen.getByRole("button", { name: "Save answers" }));
  expect(
    await screen.findByText("The answers file changed since it was opened. It has been read again, and your answers are kept."),
  ).toBeInTheDocument();
});

test("a role with no open questions says whose, while other questions are still open", async () => {
  const onlySe = PAGE.replace(/### Q1\.[\s\S]*?(?=## For the Solution Engineer)/, "");
  expect(onlySe).not.toContain("### Q1.");
  setup({ skill_questions_read: { ...PAGE_READ, text: onlySe } });
  expect(await screen.findByText("No questions for the BA are waiting on an answer.")).toBeInTheDocument();
  await pick("Role", "Solution Engineer");
  expect(screen.getByRole("article", { name: /^Q4\./ })).toBeInTheDocument();
});
