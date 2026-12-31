// Copy a case's prompt for Claude Code. It says Copied; when the clipboard
// refuses, it says so and shows the prompt to be selected by hand.

import { useEffect, useState } from "react";
import { Button } from "../../components/ui/button";
import { Textarea } from "../../components/ui/input";
import { IconConfirm, IconCopy } from "../../lib/actionIcons";
import { copyText } from "../../lib/clipboard";

export default function CopyPrompt({ caseId, prompt }: { caseId: number; prompt: string }) {
  const [state, setState] = useState<"idle" | "copied" | "failed">("idle");
  // Copied only for a moment: the clipboard may hold another case's by then.
  useEffect(() => {
    if (state !== "copied") return;
    const back = setTimeout(() => setState("idle"), 2000);
    return () => clearTimeout(back);
  }, [state]);

  const copy = async () => {
    try {
      await copyText(prompt);
      setState("copied");
    } catch {
      setState("failed");
    }
  };

  return (
    <div className="space-y-1">
      <Button
        size="sm"
        variant="outline"
        aria-label={state === "copied" ? `Copied the prompt for #${caseId}` : `Copy prompt for #${caseId}`}
        onClick={() => void copy()}
      >
        {state === "copied" ? <IconConfirm aria-hidden /> : <IconCopy aria-hidden />}
        {state === "copied" ? "Copied" : "Copy prompt"}
      </Button>
      <span role="status" className="sr-only">
        {state === "copied" ? `Copied the prompt for #${caseId}` : ""}
      </span>
      {state === "failed" && (
        <>
          <p role="alert" className="text-xs text-danger">
            Could not copy the prompt. Select it below and copy it.
          </p>
          <Textarea aria-label={`Prompt for #${caseId}`} readOnly value={prompt} rows={3} className="font-mono text-xs" />
        </>
      )}
    </div>
  );
}
