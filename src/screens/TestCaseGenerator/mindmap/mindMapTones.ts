// How each part of the native mind map looks, in theme tokens only: the box
// tone per depth, and the line, border and word colour per kind of case.
import type { MapLine } from "./mindMapModel";

export type CaseKind = "positive" | "negative" | "edge";

export type KindTone = {
  /** The word written on the case's branch line. */
  word: string;
  /** The line's colour (a stroke through currentColor). */
  line: string;
  /** The same colour as written text. */
  ink: string;
  /** The test case row's border and face. */
  face: string;
};

export const KIND_TONES: Record<CaseKind, KindTone> = {
  positive: { word: "Positive", line: "text-success", ink: "text-success", face: "border-success bg-success/10" },
  negative: { word: "Negative", line: "text-danger", ink: "text-danger", face: "border-danger bg-danger/10" },
  edge: { word: "Edge", line: "text-warning", ink: "text-warning", face: "border-warning bg-warning/10" },
};

/** A kind the file wrote that is none of the three: drawn plain, its own word. */
export const PLAIN_TONE: KindTone = { word: "", line: "text-border-strong", ink: "text-muted", face: "border-border-strong bg-surface-2" };

export function toneOfKind(kind: string): KindTone {
  const known = KIND_TONES[kind as CaseKind];
  if (known) return known;
  return { ...PLAIN_TONE, word: kind.length > 0 ? kind[0].toUpperCase() + kind.slice(1) : "" };
}

/** Box heights by depth: the drawer's ROOT_H, LAYER_H and SCEN_H (the slot in the layout is taller). */
export const BOX_H = { root: 56, layer: 44, scenario: 40 } as const;

export function boxHeight(depth: number): number {
  return depth === 0 ? BOX_H.root : depth === 1 ? BOX_H.layer : BOX_H.scenario;
}

export const NODE_TONES = {
  root: "bg-text text-surface",
  layer: "border border-info bg-info/10 text-text",
  scenario: "border border-border-strong bg-surface-2 text-text",
} as const;

export function nodeTone(depth: number): string {
  return depth === 0 ? NODE_TONES.root : depth === 1 ? NODE_TONES.layer : NODE_TONES.scenario;
}

/** A connector's colour; a lit neutral one turns to the text colour. */
export function lineTone(kind: MapLine["kind"], lit: boolean): string {
  if (kind === "branch") return lit ? "text-text" : "text-border-strong";
  return KIND_TONES[kind].line;
}
