import { useState } from "react";
import type { BlockData } from "../../../bindings";
import { Button } from "../../../components/ui/button";
import { IconFileArchive, IconFileData, IconFileDocument, IconFileImage, IconFileOther, IconFileSpreadsheet } from "../../../lib/actionIcons";

function iconFor(name: string) {
  const ext = name.slice(name.lastIndexOf(".") + 1).toLowerCase();
  if (["md", "txt", "doc", "docx", "pdf"].includes(ext)) return IconFileDocument;
  if (["json", "xml", "yaml", "yml"].includes(ext)) return IconFileData;
  if (["png", "jpg", "jpeg", "gif", "svg", "webp"].includes(ext)) return IconFileImage;
  if (["csv", "xls", "xlsx"].includes(ext)) return IconFileSpreadsheet;
  if (["zip", "gz", "tar"].includes(ext)) return IconFileArchive;
  return IconFileOther;
}

export default function FilePicker({ data, label }: { data: Extract<BlockData, { block: "file_picker" }>; label: string }) {
  const [picked, setPicked] = useState<number | null>(null);
  return (
    <div role="group" aria-label={label} className="space-y-2">
      <ul className="space-y-1">
        {data.files.map((f, i) => {
          const Icon = iconFor(f);
          return (
            <li key={i}>
              <Button size="sm" variant={picked === i ? "outline" : "ghost"} aria-pressed={picked === i} onClick={() => setPicked(i)}>
                <Icon aria-hidden />
                {f}
              </Button>
            </li>
          );
        })}
      </ul>
      <p className="text-sm text-muted">In a preview, picking a file opens nothing.</p>
    </div>
  );
}
