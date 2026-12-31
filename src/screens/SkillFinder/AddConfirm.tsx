import { useId } from "react";
import { Button } from "../../components/ui/button";
import { Modal } from "../../components/ui/modal";
import { IconCancel, IconDownload } from "../../lib/actionIcons";

export interface AddItem {
  plugin: string;
  marketplace: string;
  repo: string;
  marketplaceKnown: boolean;
  /** Set for a plugin of Anthropic's list: who publishes it, if it says. */
  listed?: { author: string | null };
}

export default function AddConfirm({ items, busy, onConfirm, onClose }: { items: AddItem[]; busy: boolean; onConfirm: () => void; onClose: () => void }) {
  const titleId = useId();
  const others = items.filter((i) => i.listed && i.listed.author?.toLowerCase() !== "anthropic");
  const newMarketplaces = [...new Set(items.filter((i) => !i.marketplaceKnown).map((i) => i.marketplace))];
  return (
    <Modal onClose={onClose} labelledBy={titleId} className="flex w-full max-w-md flex-col gap-4 p-5">
      <div className="flex flex-col gap-2">
        <h2 id={titleId} className="text-sm font-semibold text-text">
          Add to Claude?
        </h2>
        <p className="text-xs text-muted">Each plugin can run code in Claude for your user.</p>
        <ul className="flex flex-col gap-1 break-words text-xs text-text">
          {items.map((i) => (
            <li key={i.plugin}>{`${i.plugin} from the ${i.marketplace} marketplace (${i.repo})`}</li>
          ))}
        </ul>
        {others.map((i) => (
          <p key={i.plugin} className="break-words text-xs text-muted">{`Anthropic lists this plugin; ${i.listed?.author ?? "someone else"} publishes it.`}</p>
        ))}
        {newMarketplaces.map((m) => (
          <p key={m} className="text-xs text-muted">{`TCM adds the ${m} marketplace first.`}</p>
        ))}
      </div>
      <div className="flex justify-end gap-2">
        <Button variant="ghost" size="sm" disabled={busy} onClick={onClose}>
          <IconCancel aria-hidden />
          Cancel
        </Button>
        <Button size="sm" disabled={busy} onClick={onConfirm}>
          <IconDownload aria-hidden />
          {busy ? "Adding" : "Add"}
        </Button>
      </div>
    </Modal>
  );
}
