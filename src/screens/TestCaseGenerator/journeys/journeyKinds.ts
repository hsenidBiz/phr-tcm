// How each kind of journey step looks: its word (read aloud and shown in the
// key), its shape, its tone (theme tokens only) and its icon. Only a user
// action has an icon. The cards and the key both read this one table.
import type { ComponentType, SVGProps } from "react";
import type { JourneyKind } from "../../../bindings";
import { IconStepHuman } from "../../../lib/actionIcons";

/** How a kind is drawn: a rounded box, a diamond, or a pill. */
export type JourneyShape = "box" | "diamond" | "pill";

export type JourneyKindStyle = {
  word: string;
  shape: JourneyShape;
  /** The outline colour where the face is clipped to a diamond (the CSS border cannot follow it). */
  edge: string;
  tone: string;
  /** Only a user action carries a glyph (the person); every other kind is told apart by its shape and colour. */
  /** The swatch fill in the key where the shape is drawn as an outline (the diamond). */
  fill: string;
  /** The glyph colour. */
  ink: string;
  Icon: ComponentType<SVGProps<SVGSVGElement>> | null;
};

export const JOURNEY_KINDS: Record<JourneyKind, JourneyKindStyle> = {
  human: { word: "User action", shape: "box", edge: "text-info", tone: "border-info bg-info/10", fill: "fill-info/10", ink: "text-info", Icon: IconStepHuman },
  system: { word: "System response", shape: "box", edge: "text-border-strong", tone: "border-border-strong bg-surface-2", fill: "fill-surface", ink: "text-muted", Icon: null },
  decision: { word: "Decision", shape: "diamond", edge: "text-warning", tone: "border-warning bg-warning/10", fill: "fill-warning/10", ink: "text-warning", Icon: null },
  outcome: { word: "Outcome", shape: "pill", edge: "text-success", tone: "border-success bg-success/10", fill: "fill-surface", ink: "text-muted", Icon: null },
  stop: { word: "Not accepted", shape: "pill", edge: "text-danger", tone: "border-danger bg-danger/10", fill: "fill-surface", ink: "text-muted", Icon: null },
  question: { word: "Open question", shape: "pill", edge: "text-warning", tone: "border-dashed border-warning bg-warning/5", fill: "fill-surface", ink: "text-muted", Icon: null },
};
