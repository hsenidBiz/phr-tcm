import { fireEvent, render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import ContextMenu from "../../src/components/ContextMenu";

test("type a letter to jump, Home and End", () => {
  render(
    <ContextMenu
      x={0}
      y={0}
      label="Actions"
      onClose={() => {}}
      actions={["New folder", "Rename", "Refresh"].map((label) => ({ label, onSelect: () => {} }))}
    />,
  );
  const item = (name: string) => screen.getByRole("menuitem", { name });
  const press = (key: string) => fireEvent.keyDown(document.activeElement!, { key });

  press("r");
  expect(item("Rename")).toHaveFocus();
  press("R");
  expect(item("Refresh")).toHaveFocus();
  press("r");
  expect(item("Rename")).toHaveFocus();
  press("End");
  expect(item("Refresh")).toHaveFocus();
  press("Home");
  expect(item("New folder")).toHaveFocus();
});
