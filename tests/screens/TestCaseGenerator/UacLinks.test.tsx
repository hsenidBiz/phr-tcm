import { fireEvent, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import UacLinks from "../../../src/screens/TestCaseGenerator/UacLinks";

test("with onUac each reference is a button and a click names its label", () => {
  const onUac = vi.fn();
  render(<p><UacLinks text="UAC 7.2, 7.3" onUac={onUac} /></p>);
  expect(screen.getByRole("button", { name: "Show UAC 7.2 in Documents" })).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Show UAC 7.3 in Documents" }));
  expect(onUac).toHaveBeenCalledWith("UAC 7.3");
});

test("without onUac there is no button and the text is unchanged", () => {
  render(<p data-testid="p"><UacLinks text="UAC 7.2, 7.3" /></p>);
  expect(screen.queryByRole("button")).toBeNull();
  expect(screen.getByTestId("p").textContent).toBe("UAC 7.2, 7.3");
});
