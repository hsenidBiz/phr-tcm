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

export type JourneyKindStyle = {
  word: string;
  tone: string;
  Icon: ComponentType<SVGProps<SVGSVGElement>>;
};

export const JOURNEY_KINDS: Record<JourneyKind, JourneyKindStyle> = {
  human: { word: "User action", tone: "border-info bg-info/10", Icon: IconStepHuman },
  system: { word: "System response", tone: "border-border-strong bg-surface-2", Icon: IconStepSystem },
  decision: { word: "Decision", tone: "border-warning bg-warning/10", Icon: IconStepDecision },
  outcome: { word: "Outcome", tone: "border-success bg-success/10", Icon: IconStepOutcome },
  stop: { word: "Not accepted", tone: "border-danger bg-danger/10", Icon: IconStepStop },
  question: { word: "Open question", tone: "border-dashed border-warning bg-surface", Icon: IconStepQuestion },
};
