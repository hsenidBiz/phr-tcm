import { useEffect, useState } from "react";
import { Button } from "../../components/ui/button";
import { useSkillPreviewsSync } from "../../hooks/useSkillPreviewsSync";
import { IconRemove } from "../../lib/actionIcons";
import { toast } from "../../lib/toast";
import CommandLine from "../TestCaseGenerator/CommandLine";
import PageList from "./PageList";
import PageRenderer from "./PageRenderer";
import { useRemoveSkillPreview, useSkillPreview, useSkillPreviewList } from "./queries";
import RemovePreviewConfirm from "./RemovePreviewConfirm";

/** Skill previews: the preview pages a skill has produced, with their origins labelled. */
export default function SkillPreviews() {
  useSkillPreviewsSync();
  const list = useSkillPreviewList();
  const [picked, setPicked] = useState<string | null>(null);
  // The page the Remove dialog was opened for: what Remove removes, whatever the list does meanwhile.
  const [confirming, setConfirming] = useState<{ id: string; title: string } | null>(null);
  const remove = useRemoveSkillPreview();

  const pages = list.data ?? [];
  // The pick is pinned to a page that is in the list (the first one until the person chooses),
  // so a page defined meanwhile that sorts first does not take the view.
  const selected = pages.find((p) => p.id === picked)?.id ?? pages[0]?.id ?? null;
  const page = useSkillPreview(selected);
  const summary = pages.find((p) => p.id === selected);
  const firstId = pages[0]?.id ?? null;
  const pickedGone = picked !== null && !pages.some((p) => p.id === picked);
  useEffect(() => {
    if (list.isSuccess && (picked === null || pickedGone)) setPicked(firstId);
  }, [list.isSuccess, picked, pickedGone, firstId]);
  // The dialog goes with its page: gone from the list, it must not come back for another one.
  const confirmGone = confirming !== null && list.isSuccess && !pages.some((p) => p.id === confirming.id);
  useEffect(() => {
    if (confirmGone) setConfirming(null);
  }, [confirmGone]);

  if (list.isError) {
    return <p className="p-4 text-sm text-danger">{list.error.message}</p>;
  }
  if (list.isSuccess && pages.length === 0) {
    return (
      <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-3 p-4 text-sm text-muted">
        <p>No preview pages yet. In a skill folder, ask an assistant: /tcm:convert-skill &lt;skill name&gt;</p>
        <div className="w-full max-w-md">
          <CommandLine line="/tcm:convert-skill " label="convert-skill" />
        </div>
      </div>
    );
  }

  const doRemove = () => {
    if (!confirming) return;
    remove.mutate(confirming.id, {
      onError: (e) => toast.error(e.message),
      onSettled: () => setConfirming(null),
    });
  };

  return (
    <div className="flex min-h-0 flex-1 gap-4 p-4">
      <aside className="w-64 shrink-0 overflow-auto">
        <PageList pages={pages} selected={selected} onSelect={setPicked} />
      </aside>
      <section className="flex min-h-0 min-w-0 flex-1 flex-col gap-3 overflow-auto">
        {summary && (
          <div className="flex items-center gap-2">
            <div className="min-w-0 flex-1">
              <CommandLine line={`/tcm:convert-skill ${summary.skill}`} label="convert-skill" />
            </div>
            <Button size="sm" variant="ghost" onClick={() => setConfirming({ id: summary.id, title: summary.title || summary.id })}>
              <IconRemove aria-hidden />
              Remove preview
            </Button>
          </div>
        )}
        {page.isError && <p className="text-sm text-danger">{page.error.message}</p>}
        {page.data && <PageRenderer key={page.data.id} page={page.data} />}
      </section>
      {confirming && !confirmGone && (
        <RemovePreviewConfirm title={confirming.title} busy={remove.isPending} onConfirm={doRemove} onClose={() => setConfirming(null)} />
      )}
    </div>
  );
}
