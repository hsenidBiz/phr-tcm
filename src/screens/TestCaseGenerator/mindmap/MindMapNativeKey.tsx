// The native mind map's key, for the view's top bar: small theme-token
// swatches that match what the map draws, so it reads on a dark bar too.
import type { ReactNode } from "react";
import { cn } from "../../../lib/cn";
import { KIND_TONES, NODE_TONES } from "./mindMapTones";

const box = "inline-flex h-3.5 shrink-0 items-center justify-center rounded-sm";
const pill = "rounded px-1 font-mono text-[10px] font-bold leading-4";

function Item({ swatch, label }: { swatch: ReactNode; label: string }) {
  return (
    <li className="flex items-center gap-1.5">
      {swatch}
      <span>{label}</span>
    </li>
  );
}

export default function MindMapNativeKey() {
  return (
    <ul aria-label="Key" className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted">
      <Item swatch={<span aria-hidden className={cn(box, "w-6 border", NODE_TONES.layer)} />} label="Functional layer" />
      <Item swatch={<span aria-hidden className={cn(box, "w-6 border", NODE_TONES.scenario)} />} label="Test scenario" />
      <Item
        swatch={
          <span aria-hidden className="rounded-full bg-accent px-1.5 text-[10px] font-bold leading-4 text-on-accent">
            <span className="label-trim">UAC 1.2</span>
          </span>
        }
        label="UAC for every test case after that branch"
      />
      <Item
        swatch={
          <span aria-hidden className="flex gap-0.5">
            <span className={cn(pill, "border border-text bg-text text-surface")}><span className="label-trim">P1</span></span>
            <span className={cn(pill, "border border-text bg-surface text-text")}><span className="label-trim">P2</span></span>
            <span className={cn(pill, "border border-text bg-surface text-text")}><span className="label-trim">P3</span></span>
          </span>
        }
        label="Priority of the test case"
      />
      {(Object.keys(KIND_TONES) as (keyof typeof KIND_TONES)[]).map((k) => (
        <Item
          key={k}
          swatch={<span aria-hidden className={cn(box, "w-6 border", KIND_TONES[k].face)} />}
          label={KIND_TONES[k].word}
        />
      ))}
      <Item
        swatch={
          <span aria-hidden className={cn(pill, "border border-dashed border-border-strong bg-surface font-normal text-muted")}>
            <span className="label-trim">ADO ID</span>
          </span>
        }
        label="Not in ADO yet"
      />
      <Item
        swatch={
          <span aria-hidden className={cn(pill, "bg-text text-surface")}>
            <span className="label-trim">ADO 1234</span>
          </span>
        }
        label="Test case ID in ADO"
      />
      <Item
        swatch={
          <span aria-hidden className="rounded-full border border-border-strong bg-surface px-1.5 text-[10px] font-semibold leading-4 text-muted">
            <span className="label-trim">Tag</span>
          </span>
        }
        label="Tag of the test case"
      />
    </ul>
  );
}
