// How each kind of journey step looks: its word (read aloud and shown in the
// legend), its tone (theme tokens only) and its icon. The cards and the
// legend both read this one table.
import type { ComponentType, SVGProps } from "react";
import type { JourneyKind } from "../../../bindings";
import {
  IconStepDecision,
  IconStepHuman,
  IconStepOutcome,
  IconStepQuestion,
  IconStepStop,
  IconStepSystem,
} from "../../../lib/actionIcons";

/** The standard flowchart shape a kind is drawn as. */
export type JourneyShape = "process" | "manual-input" | "diamond" | "terminator";

export type JourneyKindStyle = {
  word: string;
  shape: JourneyShape;
  /** The outline colour where the face is cut to a slanted shape (the CSS border cannot follow it). */
  edge: string;
  tone: string;
  Icon: ComponentType<SVGProps<SVGSVGElement>>;
};

export const JOURNEY_KINDS: Record<JourneyKind, JourneyKindStyle> = {
  human: { word: "User input", shape: "manual-input", edge: "text-info", tone: "border-info bg-info/10", Icon: IconStepHuman },
  system: { word: "Process", shape: "process", edge: "text-border-strong", tone: "border-border-strong bg-surface-2", Icon: IconStepSystem },
  decision: { word: "Decision", shape: "diamond", edge: "text-warning", tone: "border-warning bg-warning/10", Icon: IconStepDecision },
  outcome: { word: "Outcome", shape: "terminator", edge: "text-success", tone: "border-success bg-success/10", Icon: IconStepOutcome },
  stop: { word: "Not accepted", shape: "terminator", edge: "text-danger", tone: "border-danger bg-danger/10", Icon: IconStepStop },
  question: { word: "Open question", shape: "terminator", edge: "text-warning", tone: "border-dashed border-warning bg-surface", Icon: IconStepQuestion },
};
