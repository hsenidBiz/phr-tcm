import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { HoverCard } from "../../../src/components/ui/hovercard";
import { TooltipLayer } from "../../../src/components/ui/tooltip";

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

const wait = (ms: number) =>
  act(() => {
    vi.advanceTimersByTime(ms);
  });
const card = () => document.querySelector("[data-hover-card]");

function setup() {
  const hits = { row: 0, chip: 0, escaped: 0, mounted: 0 };
  function Body() {
    hits.mounted++;
    return <p>The full title</p>;
  }
  render(
    // A clickable, keyboard-listening row behind, as a board card or a pull
    // request row is.
    <div
      role="group"
      aria-label="row"
      onClick={() => hits.row++}
      onMouseDown={() => hits.row++}
      onKeyDown={(e) => {
        if (e.key === "Escape") hits.escaped++;
      }}
    >
      <HoverCard content={<Body />}>
        <button type="button" onClick={(e) => (e.stopPropagation(), hits.chip++)}>
          chip
        </button>
      </HoverCard>
    </div>,
  );
  return { hits, chip: screen.getByRole("button", { name: "chip" }) };
}

const hover = (el: Element) => fireEvent.pointerEnter(el, { pointerType: "mouse" });

test("opens after a 600 ms rest, and reads nothing before", () => {
  const { chip, hits } = setup();
  hover(chip);
  wait(599);
  expect(card()).toBeNull();
  expect(hits.mounted).toBe(0);
  wait(1);
  expect(card()).toHaveTextContent("The full title");
  expect(card()!.parentElement).toBe(document.body);
  expect(chip).toHaveAccessibleDescription("The full title");
});

test("leaving before it opens opens nothing", () => {
  const { chip } = setup();
  hover(chip);
  wait(300);
  fireEvent.pointerLeave(chip);
  wait(1000);
  expect(card()).toBeNull();
});

test("the pointer can move into the card; leaving both closes it", () => {
  const { chip } = setup();
  hover(chip);
  wait(600);
  fireEvent.pointerLeave(chip);
  wait(50);
  hover(card()!);
  wait(1000);
  expect(card()).not.toBeNull();
  fireEvent.pointerLeave(card()!);
  wait(500);
  expect(card()).toBeNull();
});

test("touch never opens it", () => {
  const { chip } = setup();
  fireEvent.pointerEnter(chip, { pointerType: "touch" });
  wait(1000);
  expect(card()).toBeNull();
});

test("keyboard focus opens it at once and leaving focus closes it", () => {
  const { chip } = setup();
  act(() => chip.focus());
  expect(card()).not.toBeNull();
  act(() => chip.blur());
  expect(card()).toBeNull();
});

test("Escape closes the card only: nothing behind it hears the key", () => {
  const { chip, hits } = setup();
  let behind = 0;
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") behind++;
  };
  window.addEventListener("keydown", onKey);
  act(() => chip.focus());
  fireEvent.keyDown(chip, { key: "Escape" });
  expect(card()).toBeNull();
  expect(behind).toBe(0);
  expect(hits.escaped).toBe(0);
  // With no card open the key is everyone's again.
  fireEvent.keyDown(chip, { key: "Escape" });
  expect(behind).toBe(1);
  window.removeEventListener("keydown", onKey);
});

test("a click in the card does not reach the row behind it", () => {
  const { chip, hits } = setup();
  hover(chip);
  wait(600);
  fireEvent.mouseDown(card()!);
  fireEvent.click(card()!);
  expect(hits.row).toBe(0);
});

test("one click on the trigger still does its job, and closes the card", () => {
  const { chip, hits } = setup();
  hover(chip);
  wait(600);
  fireEvent.click(chip);
  expect(hits.chip).toBe(1);
  expect(card()).toBeNull();
});

test.each([
  ["a scroll", () => fireEvent.scroll(window)],
  ["a drag starting", () => fireEvent.dragStart(document.body)],
  ["the window losing focus", () => fireEvent.blur(window)],
])("%s closes it, and stops one about to open", (_name, happen) => {
  const { chip } = setup();
  hover(chip);
  wait(600);
  act(() => {
    happen();
  });
  expect(card()).toBeNull();

  fireEvent.pointerLeave(chip);
  wait(500);
  hover(chip);
  wait(300);
  act(() => {
    happen();
  });
  wait(1000);
  expect(card()).toBeNull();
});

test("the trigger's ancestors' tooltip does not show over the card", () => {
  render(
    <>
      <div title="No changes in 9 days">
        <span>card</span>
        <HoverCard content="preview">
          <button type="button">chip</button>
        </HoverCard>
      </div>
      <TooltipLayer />
    </>,
  );
  const chip = screen.getByRole("button", { name: "chip" });
  fireEvent.pointerOver(screen.getByText("card"));
  wait(400);
  expect(screen.getByRole("tooltip")).toHaveTextContent("No changes in 9 days");
  fireEvent.pointerOver(chip);
  wait(400);
  expect(screen.queryByText("No changes in 9 days")).not.toBeInTheDocument();
});
