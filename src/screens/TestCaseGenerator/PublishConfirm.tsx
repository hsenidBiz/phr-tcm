// The publish question's body: every wiki page's changes, the files that go
// with them, and the task comment, so the person sees it all before the yes.
// All of it is assistant-written: the diff rows are drawn as text, never as
// markup, and a new page's content is rendered through MarkdownView, which
// sanitizes it (marked + DOMPurify).

import { Badge } from "../../components/ui/badge";
import { isSavedAgain, type PublishView } from "./model";
import WikiPageDiff from "./WikiPageDiff";

const PILL = { create: "New page", update: "Changes", unchanged: "No change" } as const;

export default function PublishConfirm({ plan }: { plan: PublishView }) {
  return (
    <div className="space-y-3">
      {plan.parent.action === "create" && (
        <p className="text-sm text-muted">
          Creates the page <span className="font-mono">{plan.parent.path}</span> to hold them.
        </p>
      )}
      {plan.pages.map((page, i) => (
        <section key={`${page.path}|${i}`} aria-label={`Changes to ${page.path}`} className="space-y-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="break-all font-mono text-xs text-text">{page.path}</span>
            <Badge>{isSavedAgain(page) ? "Saved again" : PILL[page.action]}</Badge>
          </div>
          {page.answersRemoved.length > 0 && (
            <p className="text-sm text-warning">
              This removes or changes answers given on the wiki: {page.answersRemoved.join(", ")}.
            </p>
          )}
          <WikiPageDiff page={page} />
        </section>
      ))}
      {plan.notes.length > 0 && (
        <ul aria-label="Notes" className="text-sm text-muted">
          {plan.notes.map((n, i) => (
            <li key={i}>{n}</li>
          ))}
        </ul>
      )}
      {plan.attachments.length > 0 && (
        <table aria-label="Files attached" className="w-full text-left text-xs">
          <thead className="text-muted">
            <tr>
              <th className="py-1 pr-3 font-medium">File</th>
              <th className="py-1 pr-3 font-medium">Name on the wiki</th>
              <th className="py-1 font-medium">Upload or Keep</th>
            </tr>
          </thead>
          <tbody>
            {plan.attachments.map((a, i) => (
              <tr key={`${a.file}|${i}`} className="border-t border-border">
                <td className="py-1 pr-3 font-mono">{a.file}</td>
                <td className="py-1 pr-3 font-mono">{a.name}</td>
                <td className="py-1">{a.action === "upload" ? "Upload" : "Keep"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {plan.loose.length > 0 && (
        <div className="text-sm text-muted">
          <p>These links are left as they are: </p>
          <ul className="list-disc pl-5 font-mono text-xs">
            {plan.loose.map((l, i) => (
              <li key={i} className="break-all">
                {l}
              </li>
            ))}
          </ul>
        </div>
      )}
      {plan.comment && (
        <div className="space-y-1 text-sm">
          <p className="text-muted">
            Comment on task #{plan.comment.task}
            {plan.comment.title ? ` ${plan.comment.title}` : ""}
          </p>
          <p className="whitespace-pre-wrap rounded border border-border bg-surface px-2 py-1 text-text">
            {plan.comment.text}
          </p>
        </div>
      )}
    </div>
  );
}
