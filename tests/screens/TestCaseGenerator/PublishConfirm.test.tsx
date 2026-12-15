import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import PublishConfirm from "../../../src/screens/TestCaseGenerator/PublishConfirm";
import type { PublishView } from "../../../src/screens/TestCaseGenerator/model";

const plan = (p: Partial<PublishView>): PublishView => ({
  stage: "analysis",
  parent: { path: "/Feature/Test Analysis", action: "exists" },
  pages: [],
  attachments: [],
  loose: [],
  notes: [],
  comment: null,
  ...p,
});

describe("PublishConfirm", () => {
  it("shows the notes in a list", () => {
    const note = "The key in the attachment names changed from 135592 to 1234. No attachment had the old one";
    render(<PublishConfirm plan={plan({ notes: [note] })} />);
    expect(screen.getByRole("list", { name: "Notes" }).textContent).toContain(note);
  });

  it("shows no list when there are no notes", () => {
    render(<PublishConfirm plan={plan({})} />);
    expect(screen.queryByRole("list", { name: "Notes" })).toBeNull();
  });
});
