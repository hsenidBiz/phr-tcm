import { useState } from "react";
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
  const [confirming, setConfirming] = useState(false);
  const remove = useRemoveSkillPreview();

  const pages = list.data ?? [];
  // The pick holds while the list refreshes if the page is still there; otherwise the first page.
  const selected = pages.find((p) => p.id === picked)?.id ?? pages[0]?.id ?? null;
  const page = useSkillPreview(selected);
  const summary = pages.find((p) => p.id === selected);

  if (list.isError) {
    return <p className="p-4 text-sm text-danger">{list.error.message}</p>;
  }
  if (list.isSuccess && pages.length === 0) {
    return (
      <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-3 p-4 text-sm text-muted">
        <p>No preview pages yet. Ask an assistant: /tcm:convert-skill &lt;skill name&gt;</p>
        <div className="w-full max-w-md">
          <CommandLine line="/tcm:convert-skill " label="convert-skill" />
        </div>
      </div>
    );
  }

  const doRemove = () => {
    if (!selected) return;
    remove.mutate(selected, { onError: (e) => toast.error(e.message) });
    setConfirming(false);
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
            <Button size="sm" variant="ghost" onClick={() => setConfirming(true)}>
              <IconRemove aria-hidden />
              Remove preview
            </Button>
          </div>
        )}
        {page.isError && <p className="text-sm text-danger">{page.error.message}</p>}
        {page.data && <PageRenderer page={page.data} />}
      </section>
      {confirming && summary && <RemovePreviewConfirm title={summary.title} onConfirm={doRemove} onClose={() => setConfirming(false)} />}
    </div>
  );
}
