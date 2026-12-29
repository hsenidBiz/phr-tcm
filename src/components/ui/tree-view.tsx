// Adapted from affectUI (https://github.com/flohoeller/affectui), MIT, Copyright (c) 2026 Florian Höller (adfects).
//
// A nested list following the WAI-ARIA tree pattern: one tab stop, up and
// down move, right opens or goes to the first child, left closes or goes to
// the parent, Home and End, `*` opens every sibling, and typing a name jumps
// to it. Which branches are open and which row is picked belong to the
// caller.

import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { cn } from "../../lib/cn";
import { IconHideDetails, IconShowDetails } from "../../lib/actionIcons";

export type TreeNode = {
  /** Unique in the whole tree. */
  id: string;
  /** The row's name; also what typing jumps to. */
  label: string;
  icon?: ReactNode;
  /** Quiet text at the end of the row; read out as the row's description. */
  meta?: ReactNode;
  tone?: "danger";
  /** A list, even an empty one, makes the node a branch. */
  children?: TreeNode[];
};

type Entry = {
  node: TreeNode;
  n: number;
  depth: number;
  parent: string | null;
  pos: number;
  size: number;
  kids: Entry[] | null;
};

function index(items: TreeNode[]) {
  const byId = new Map<string, Entry>();
  let n = 0;
  const walk = (list: TreeNode[], depth: number, parent: string | null): Entry[] =>
    list.map((node, i) => {
      const e: Entry = { node, n: n++, depth, parent, pos: i + 1, size: list.length, kids: null };
      byId.set(node.id, e);
      e.kids = node.children ? walk(node.children, depth + 1, node.id) : null;
      return e;
    });
  return { roots: walk(items, 0, null), byId };
}

export function TreeView({
  items,
  expanded,
  onExpandedChange,
  selected,
  onSelect,
  "aria-label": ariaLabel,
}: {
  items: TreeNode[];
  expanded: string[];
  onExpandedChange: (expanded: string[]) => void;
  selected: string | null;
  onSelect: (id: string) => void;
  "aria-label": string;
}) {
  const uid = useId();
  const root = useRef<HTMLUListElement>(null);
  const els = useRef(new Map<string, HTMLLIElement>());
  const { roots, byId } = useMemo(() => index(items), [items]);
  const open = useMemo(() => new Set(expanded), [expanded]);
  const [focused, setFocused] = useState<string | null>(null);

  // The rows on screen, top to bottom.
  const visible: Entry[] = [];
  const collect = (list: Entry[]) => {
    for (const e of list) {
      visible.push(e);
      if (e.kids && open.has(e.node.id)) collect(e.kids);
    }
  };
  collect(roots);

  // One tab stop: the row last focused, else the picked one, else the first.
  const stop = (
    visible.find((e) => e.node.id === focused) ??
    visible.find((e) => e.node.id === selected) ??
    visible[0]
  )?.node.id;

  // The picked row is in view when the tree first appears.
  useEffect(() => {
    if (selected) els.current.get(selected)?.scrollIntoView?.({ block: "nearest" });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const setOpen = (id: string, to: boolean) => {
    if (open.has(id) === to) return;
    onExpandedChange(to ? [...expanded, id] : expanded.filter((x) => x !== id));
  };
  const focusRow = (id: string | null | undefined) => {
    if (id) els.current.get(id)?.focus();
  };

  // Typing a name jumps to the next row that starts with it.
  const typed = useRef({ text: "", at: 0 });
  const typeAhead = (key: string, from: number) => {
    const now = Date.now();
    const t = typed.current;
    t.text = now - t.at > 700 ? key : t.text + key;
    t.at = now;
    const q = t.text.toLocaleLowerCase();
    // The same letter again and again steps through the rows with that letter.
    const same = [...q].every((c) => c === q[0]);
    const needle = same ? q[0] : q;
    const start = same ? from + 1 : from;
    for (let k = 0; k < visible.length; k++) {
      const e = visible[(start + k + visible.length) % visible.length];
      if (e.node.label.trimStart().toLocaleLowerCase().startsWith(needle)) return focusRow(e.node.id);
    }
  };

  const onKeyDown = (ev: KeyboardEvent<HTMLUListElement>) => {
    const el = ev.target as HTMLElement;
    if (el.getAttribute("role") !== "treeitem" || ev.ctrlKey || ev.metaKey || ev.altKey) return;
    const e = byId.get(el.dataset.id ?? "");
    if (!e) return;
    const id = e.node.id;
    const at = visible.indexOf(e);
    const isOpen = e.kids !== null && open.has(id);
    switch (ev.key) {
      case "ArrowDown":
        focusRow(visible[at + 1]?.node.id);
        break;
      case "ArrowUp":
        focusRow(visible[at - 1]?.node.id);
        break;
      case "Home":
        focusRow(visible[0]?.node.id);
        break;
      case "End":
        focusRow(visible[visible.length - 1]?.node.id);
        break;
      case "ArrowRight":
        if (e.kids) {
          if (!isOpen) setOpen(id, true);
          else focusRow(e.kids[0]?.node.id);
        }
        break;
      case "ArrowLeft":
        if (isOpen) setOpen(id, false);
        else focusRow(e.parent);
        break;
      case "Enter":
        onSelect(id);
        if (e.kids) setOpen(id, !isOpen);
        break;
      case " ":
        onSelect(id);
        break;
      case "*": {
        const siblings = e.parent ? (byId.get(e.parent)?.kids ?? []) : roots;
        const add = siblings.filter((s) => s.kids && !open.has(s.node.id)).map((s) => s.node.id);
        if (add.length > 0) onExpandedChange([...expanded, ...add]);
        break;
      }
      default:
        if (ev.key.length !== 1 || !/\S/.test(ev.key)) return;
        typeAhead(ev.key, at);
    }
    ev.preventDefault();
  };

  const level = (list: Entry[]): ReactNode =>
    list.map((e) => {
      const { id } = e.node;
      const branch = e.kids !== null;
      const isOpen = branch && open.has(id);
      const labelId = `${uid}-l${e.n}`;
      const metaId = `${uid}-m${e.n}`;
      const Chevron = isOpen ? IconHideDetails : IconShowDetails;
      return (
        <li
          key={id}
          ref={(el) => {
            if (el) els.current.set(id, el);
            else els.current.delete(id);
          }}
          role="treeitem"
          data-id={id}
          aria-level={e.depth + 1}
          aria-posinset={e.pos}
          aria-setsize={e.size}
          aria-expanded={branch ? isOpen : undefined}
          aria-selected={id === selected}
          aria-labelledby={labelId}
          aria-describedby={e.node.meta != null ? metaId : undefined}
          tabIndex={id === stop ? 0 : -1}
          className="focus:outline-none"
          onFocus={(ev) => {
            if (ev.target === ev.currentTarget) setFocused(id);
          }}
        >
          <div
            className={cn(
              "flex min-h-7 cursor-pointer select-none items-center gap-1.5 rounded-md py-0.5 pr-2 text-xs",
              "[li:focus-visible>&]:outline-2 [li:focus-visible>&]:-outline-offset-2 [li:focus-visible>&]:outline-accent",
              id === selected ? "bg-surface-2 font-medium" : "hover:bg-surface-2/60",
            )}
            style={{ paddingLeft: 4 + e.depth * 14 }}
            onClick={() => {
              onSelect(id);
              if (branch) setOpen(id, !isOpen);
            }}
          >
            <span
              aria-hidden="true"
              data-chevron={branch ? "" : undefined}
              className="flex h-4 w-4 shrink-0 items-center justify-center text-faint"
              onClick={
                branch
                  ? (ev) => {
                      // The chevron only opens and closes; it picks nothing.
                      ev.stopPropagation();
                      setOpen(id, !isOpen);
                    }
                  : undefined
              }
            >
              {branch && <Chevron aria-hidden="true" className="h-3.5 w-3.5" />}
            </span>
            {e.node.icon != null && (
              <span aria-hidden="true" className="flex shrink-0 items-center">
                {e.node.icon}
              </span>
            )}
            <span
              id={labelId}
              title={e.node.label}
              className={cn("min-w-0 flex-1 truncate", e.node.tone === "danger" ? "text-danger" : "text-text")}
            >
              {e.node.label}
            </span>
            {e.node.meta != null && (
              <span id={metaId} className="shrink-0 tabular-nums text-faint">
                {e.node.meta}
              </span>
            )}
          </div>
          {isOpen && <ul role="group">{level(e.kids!)}</ul>}
        </li>
      );
    });

  return (
    <ul ref={root} role="tree" aria-label={ariaLabel} onKeyDown={onKeyDown}>
      {level(roots)}
    </ul>
  );
}
