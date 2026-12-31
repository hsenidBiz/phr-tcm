import { useState } from "react";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import JourneyCanvas from "../../../../src/screens/TestCaseGenerator/journeys/JourneyCanvas";
import { badgesOf, type Badge } from "../../../../src/screens/TestCaseGenerator/journeys/journeyModel";
import type { JourneyGeometry, JourneyNode } from "../../../../src/bindings";
import { GEOMETRY, grid } from "./geometry.fixture";

function draw(over: Partial<React.ComponentProps<typeof JourneyCanvas>> = {}) {
  const onBadge = vi.fn<(b: Badge) => void>();
  const props = {
    geometry: GEOMETRY as JourneyGeometry,
    label: "Upload map",
    folded: new Set<number>(),
    onToggleLane: vi.fn(),
    uac: null as string | null,
    openQuestions: new Set<number>(),
    onBadge,
    selected: null as string | null,
    onSelect: vi.fn(),
    ...over,
  };
  return { ...render(<JourneyCanvas {...props} />), props: { ...props, onBadge } };
}

/** Holds the selection the way JourneysView does, and reports each change. */
function Held(props: React.ComponentProps<typeof JourneyCanvas> & { seen: (id: string | null) => void }) {
  const { seen, ...rest } = props;
  const [selected, setSelected] = useState<string | null>(null);
  return (
    <JourneyCanvas
      {...rest}
      selected={selected}
      onSelect={(id) => {
        seen(id);
        setSelected(id);
      }}
    />
  );
}
function drawHeld(over: Partial<React.ComponentProps<typeof JourneyCanvas>> = {}) {
  const seen = vi.fn<(id: string | null) => void>();
  const props = {
    geometry: GEOMETRY as JourneyGeometry,
    label: "Upload map",
    folded: new Set<number>(),
    onToggleLane: vi.fn(),
    uac: null as string | null,
    openQuestions: new Set<number>(),
    onBadge: vi.fn(),
    selected: null,
    onSelect: vi.fn(),
    ...over,
  };
  const view = render(<Held {...props} seen={seen} />);
  return { ...view, seen, rerenderHeld: (o: Partial<React.ComponentProps<typeof JourneyCanvas>>) => view.rerender(<Held {...props} {...o} seen={seen} />) };
}
const pulses = (c: HTMLElement) => [...c.querySelectorAll<SVGPolylineElement>("polyline.journey-pulse")];
const litEdges = (c: HTMLElement) => polys(c).filter((p) => p.hasAttribute("data-lit"));

const cards = (c: HTMLElement) => [...c.querySelectorAll<HTMLElement>("[data-step]")];
const card = (c: HTMLElement, id: string) => c.querySelector<HTMLElement>(`[data-step="${id}"]`)!;
const polys = (c: HTMLElement) => [...c.querySelectorAll<SVGPolylineElement>("polyline[data-edge]")];
const tx = (c: HTMLElement) => card(c, "start").parentElement!.style.transform;

beforeEach(() => {
  // jsdom does no layout: a measured viewport, so reveal has something to work with.
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(400);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(300);
});
afterEach(() => vi.restoreAllMocks());

describe("JourneyCanvas", () => {
  test("one svg layer holds every connector, and each step is a positioned card", () => {
    const { container } = draw();
    expect(container.querySelectorAll("svg[data-journey-edges]")).toHaveLength(1);
    expect(polys(container)).toHaveLength(GEOMETRY.edges.length);
    for (const n of GEOMETRY.nodes) {
      const el = card(container, n.id);
      expect(el.style.left).toBe(`${n.x}px`);
      expect(el.style.top).toBe(`${n.y}px`);
      expect(el.style.width).toBe(`${n.w}px`);
      expect(el.style.height).toBe(`${n.h}px`);
    }
  });

  test("steps come in reading order", () => {
    const { container } = draw();
    expect(cards(container).map((c) => c.dataset.step)).toEqual(GEOMETRY.nodes.map((n) => n.id));
  });

  test("labels are text, never markup", () => {
    const geometry: JourneyGeometry = {
      ...GEOMETRY,
      nodes: GEOMETRY.nodes.map((n) => (n.id === "start" ? { ...n, label: "<b>x</b><img src=x>" } : n)),
      edges: GEOMETRY.edges.map((e, i) => (i === 0 && e.label ? { ...e, label: { ...e.label, text: "<i>edge</i>" } } : e)),
    };
    const { container } = draw({ geometry });
    expect(screen.getByText("<b>x</b><img src=x>")).toBeInTheDocument();
    expect(screen.getByText("<i>edge</i>")).toBeInTheDocument();
    const viewport = screen.getByRole("group", { name: "Upload map" });
    expect(viewport.querySelector("img, b, i")).toBeNull();
    expect(container.querySelector("img")).toBeNull();
  });

  test("hover or focus lights the step's connectors and its end steps", () => {
    const { container } = draw();
    const lit = () => polys(container).filter((p) => p.hasAttribute("data-lit")).length;
    expect(lit()).toBe(0);
    fireEvent.mouseEnter(card(container, "pick"));
    expect(lit()).toBe(3); // start->pick and the two pick->check
    expect(card(container, "start")).toHaveAttribute("data-lit");
    expect(card(container, "check")).toHaveAttribute("data-lit");
    expect(card(container, "done")).not.toHaveAttribute("data-lit");
    expect(polys(container)[0].getAttribute("class")).toContain("text-accent");
    fireEvent.mouseLeave(card(container, "pick"));
    expect(lit()).toBe(0);
    expect(card(container, "start")).not.toHaveAttribute("data-lit");
    fireEvent.focus(card(container, "check"));
    expect(card(container, "pick")).toHaveAttribute("data-lit");
    fireEvent.blur(card(container, "check"));
    expect(lit()).toBe(0);
  });

  test("focus reveals the card", () => {
    vi.spyOn(Element.prototype, "matches").mockImplementation((sel: string) => sel === ":focus-visible");
    const geometry: JourneyGeometry = {
      ...GEOMETRY,
      width: 20000,
      nodes: GEOMETRY.nodes.map((n) => (n.id === "drop" ? { ...n, x: 19000 } : n)),
    };
    const { container } = draw({ geometry });
    const before = tx(container);
    fireEvent.focus(card(container, "drop"));
    expect(tx(container)).not.toBe(before);
  });

  test("keyboard focus on a lane's fold button reveals it", () => {
    vi.spyOn(Element.prototype, "matches").mockImplementation((sel: string) => sel === ":focus-visible");
    const geometry: JourneyGeometry = {
      ...GEOMETRY,
      height: 20000,
      lanes: GEOMETRY.lanes.map((l, i) => (i === 1 ? { ...l, y: 19000 } : l)),
      nodes: GEOMETRY.nodes.filter((n) => n.lane !== 1),
    };
    const { container } = draw({ geometry });
    const before = tx(container);
    fireEvent.focus(container.querySelector("[data-lane=\"1\"] button")!);
    expect(tx(container)).not.toBe(before);
  });

  test("a mouse focus on a fold button does not move the map", () => {
    vi.spyOn(Element.prototype, "matches").mockImplementation(() => false);
    const geometry: JourneyGeometry = {
      ...GEOMETRY,
      height: 20000,
      lanes: GEOMETRY.lanes.map((l, i) => (i === 1 ? { ...l, y: 19000 } : l)),
      nodes: GEOMETRY.nodes.filter((n) => n.lane !== 1),
    };
    const { container } = draw({ geometry });
    const before = tx(container);
    fireEvent.focus(container.querySelector("[data-lane=\"1\"] button")!);
    expect(tx(container)).toBe(before);
  });

  test("a folded lane hides its steps, keeps its title row and pulls the lanes below up", () => {
    const { container, rerender, props } = draw();
    const before = Number.parseFloat(card(container, "done").style.top);
    const fold = screen.getByRole("button", { name: "Fold lane 1: Choose" });
    expect(fold).toHaveAttribute("aria-expanded", "true");
    expect(fold).toHaveAttribute("title", "Fold lane 1: Choose");
    rerender(<JourneyCanvas {...props} folded={new Set([0])} />);
    for (const id of ["pick", "check", "type"]) expect(card(container, id)).toBeNull();
    expect(card(container, "start")).not.toBeNull();
    expect(Number.parseFloat(card(container, "done").style.top)).toBe(before - 160);
    const open = screen.getByRole("button", { name: "Unfold lane 1: Choose" });
    expect(open).toHaveAttribute("aria-expanded", "false");
    fireEvent.click(open);
    expect(props.onToggleLane).toHaveBeenCalledWith(0);
    rerender(<JourneyCanvas {...props} folded={new Set()} />);
    expect(Number.parseFloat(card(container, "done").style.top)).toBe(before);
    expect(card(container, "pick")).not.toBeNull();
  });

  test("an edge to a folded step is not drawn", () => {
    const { container } = draw({ folded: new Set([0]) });
    // Only done->ask survives: every other edge touches a folded step or has a folded end.
    expect(polys(container)).toHaveLength(1);
    expect(polys(container)[0].getAttribute("points")).toBe("120,306 120,350");
    expect(screen.queryByText("opens")).toBeNull();
    expect(screen.queryByText("no")).toBeNull();
  });

  test("the UAC filter dims the steps without it", () => {
    const { container } = draw({ uac: "UAC 1.2" });
    expect(card(container, "pick")).not.toHaveAttribute("data-dim");
    for (const n of GEOMETRY.nodes.filter((x) => x.id !== "pick")) expect(card(container, n.id)).toHaveAttribute("data-dim");
    const dimmed = polys(container).filter((p) => p.hasAttribute("data-dim")).length;
    expect(dimmed).toBe(GEOMETRY.edges.length - 3); // the three that touch "pick" stay
  });

  test("Enter opens the step's first badge, and a badge click opens that badge", () => {
    const { container, props } = draw();
    const pick = GEOMETRY.nodes.find((n) => n.id === "pick")!;
    fireEvent.keyDown(card(container, "pick"), { key: "Enter" });
    expect(props.onBadge).toHaveBeenCalledWith(badgesOf(pick)[0]);
    props.onBadge.mockClear();
    fireEvent.keyDown(card(container, "check"), { key: "Enter" });
    expect(props.onBadge).not.toHaveBeenCalled();
    // Enter on a badge inside the card is the button's own, not the card's.
    fireEvent.keyDown(screen.getByRole("button", { name: "Open UAC 1.2 in the documents" }), { key: "Enter" });
    expect(props.onBadge).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Open UAC 1.2 in the documents" }));
    expect(props.onBadge).toHaveBeenCalledWith(badgesOf(pick)[0]);
    props.onBadge.mockClear();
    fireEvent.click(screen.getByRole("button", { name: "Show Q1 in the answers" }));
    expect(props.onBadge).toHaveBeenCalledWith({ kind: "question", q: "1", num: 1 });
  });

  describe("keyboard focus", () => {
    const keyboard = (on: boolean) =>
      vi.spyOn(Element.prototype, "matches").mockImplementation(function (this: Element, sel: string) {
        return sel === ":focus-visible" ? on : false;
      });

    test("focus and lit are different treatments, and the ring is on the unclipped box", () => {
      keyboard(true);
      const { container } = draw();
      const focused = card(container, "check");
      expect(focused.className).toContain("focus-visible:ring-2");
      expect(focused.className).toContain("focus-visible:ring-offset-2");
      fireEvent.focus(focused);
      const neighbour = card(container, "pick");
      expect(neighbour).toHaveAttribute("data-lit");
      const face = neighbour.firstElementChild as HTMLElement;
      expect(face.className).toContain("border-accent");
      expect(face.className).not.toContain("ring-2");
      expect(face.className).not.toBe((focused.firstElementChild as HTMLElement).className);
      expect((focused.firstElementChild as HTMLElement).className).not.toContain("border-accent");
      // The diamond clip is on the face, never on the focusable box.
      const decision = card(container, "type");
      expect(decision.className).not.toContain("clip-path");
      expect((decision.firstElementChild as HTMLElement).className).toContain("clip-path");
    });

    test("keyboard focus shows the notes beside the card, linked by aria-describedby", () => {
      keyboard(true);
      const { container } = draw();
      const drop = card(container, "drop");
      expect(screen.queryByRole("tooltip")).toBeNull();
      fireEvent.focus(drop);
      const tip = screen.getByRole("tooltip");
      expect(tip).toHaveTextContent("drop or browse · In the product today: Upload box");
      expect(drop).toHaveAttribute("aria-describedby", tip.id);
      fireEvent.blur(drop);
      expect(screen.queryByRole("tooltip")).toBeNull();
    });

    test("a mouse focus neither reveals nor shows notes", () => {
      keyboard(false);
      const geometry: JourneyGeometry = {
        ...GEOMETRY,
        width: 20000,
        nodes: GEOMETRY.nodes.map((n) => (n.id === "drop" ? { ...n, x: 19000 } : n)),
      };
      const { container } = draw({ geometry });
      const before = tx(container);
      fireEvent.focus(card(container, "drop"));
      expect(tx(container)).toBe(before);
      expect(screen.queryByRole("tooltip")).toBeNull();
    });
  });

  test("an open question shows a dot until it is answered", () => {
    const { container } = draw({ openQuestions: new Set([1]) });
    const open = screen.getByRole("button", { name: "Show Q1 in the answers (open)" });
    expect(open.querySelector("[data-open-dot]")).not.toBeNull();
    expect(within(card(container, "ask")).getByRole("button", { name: /Q1/ })).toBe(open);
  });

  test("an answered question has no dot", () => {
    draw({ openQuestions: new Set() });
    const b = screen.getByRole("button", { name: "Show Q1 in the answers" });
    expect(b.querySelector("[data-open-dot]")).toBeNull();
  });

  test("notes and the existing reference are the card's title, not drawn", () => {
    const { container } = draw();
    expect(card(container, "drop")).toHaveAttribute("title", "drop or browse · In the product today: Upload box");
    expect(screen.queryByText("drop or browse")).toBeNull();
    expect(within(card(container, "drop")).getByText("Existing")).toBeInTheDocument();
  });

  test("each kind has its own tone and icon", () => {
    const { container } = draw();
    const kinds: Record<string, string> = {
      start: "system",
      pick: "human",
      type: "decision",
      done: "outcome",
      refuse: "stop",
      ask: "question",
    };
    for (const [id, kind] of Object.entries(kinds)) {
      expect(card(container, id)).toHaveAttribute("data-kind", kind);
    }
    // Only a user action carries a glyph (the person); a system response draws none in its face.
    expect(card(container, "pick").querySelector("[data-face] svg[aria-hidden]")!.getAttribute("class")).toContain("lucide-user");
    expect(card(container, "start").querySelector("[data-face] svg[aria-hidden]")).toBeNull();
    expect(card(container, "refuse").firstElementChild!.className).toContain("danger");
    const shapes: Record<string, string> = { start: "box", pick: "box", type: "diamond", done: "pill", refuse: "pill", ask: "pill" };
    for (const [id, shape] of Object.entries(shapes)) expect(card(container, id)).toHaveAttribute("data-shape", shape);
    expect(card(container, "pick")).toHaveAttribute("aria-label", "User action: Pick a file");
    expect(card(container, "start")).toHaveAttribute("aria-label", "System response: Page opens");
    expect(card(container, "refuse")).toHaveAttribute("aria-label", "Not accepted: Not accepted");
  });

  test("a decision's content is centred and inset to the diamond's inscribed rectangle", () => {
    const { container } = draw();
    const box = card(container, "type").querySelector<HTMLElement>("[data-content]")!;
    for (const cls of ["left-1/4", "top-1/4", "w-1/2", "h-1/2", "items-center", "justify-center", "text-center", "overflow-hidden"]) expect(box.className).toContain(cls);
    expect(card(container, "type")).toHaveAttribute("title", "Allowed type?");
    // Other shapes keep their content in the face.
    expect(card(container, "start").querySelector("[data-content]")!.className).toBe("contents");
  });

  test("duplicate edges and a self-link render without a crash", () => {
    const { container } = draw();
    expect(polys(container)).toHaveLength(7);
    const pairs = polys(container).filter((p) => p.getAttribute("points") === "200,178 260,178" || p.getAttribute("points") === "200,190 260,190");
    expect(pairs).toHaveLength(2);
    for (const p of polys(container)) expect(p.getAttribute("points")).not.toContain("NaN");
    expect(container.querySelector("svg")!.innerHTML).not.toContain("NaN");
  });

  test("a lane with no size is skipped", () => {
    const geometry: JourneyGeometry = {
      ...GEOMETRY,
      lanes: [{ ...GEOMETRY.lanes[0], h: -5 }, { ...GEOMETRY.lanes[1], w: null }],
    };
    draw({ geometry });
    expect(screen.queryByRole("button", { name: /Fold lane/ })).toBeNull();
  });

  test("300 steps render one card each in one connectors layer", () => {
    const { container } = draw({ geometry: grid(15, 20) });
    expect(screen.getAllByRole("group").filter((g) => g.hasAttribute("data-step"))).toHaveLength(300);
    expect(container.querySelectorAll("svg[data-journey-edges]")).toHaveLength(1);
  });

  test("two canvases use different arrowhead ids", () => {
    const { container } = draw();
    const second = render(<JourneyCanvas {...({ geometry: GEOMETRY, label: "Other", folded: new Set(), onToggleLane: vi.fn(), uac: null, openQuestions: new Set(), onBadge: vi.fn(), selected: null, onSelect: vi.fn() } as const)} />);
    const ids = [...container.querySelectorAll("marker"), ...second.container.querySelectorAll("marker")].map((m) => m.id);
    expect(new Set(ids).size).toBe(4);
    for (const id of ids) expect(id).toMatch(/^[a-zA-Z0-9-]+$/);
  });

  test("clicking a step lights the path that leads to it, lights its cards, fades the rest and pulses each route edge once", () => {
    const { container, seen } = drawHeld();
    fireEvent.click(card(container, "done"));
    expect(seen).toHaveBeenLastCalledWith("done");
    expect(litEdges(container)).toHaveLength(2);
    expect(pulses(container)).toHaveLength(2);
    for (const p of pulses(container)) {
      expect(p).toHaveAttribute("data-pulse");
      expect(p).not.toHaveAttribute("pathLength");
    }
    expect(polys(container)).toHaveLength(GEOMETRY.edges.length);
    for (const id of ["type", "done"]) {
      expect(card(container, id)).toHaveAttribute("data-lit");
      expect(card(container, id)).not.toHaveAttribute("data-faded");
    }
    for (const id of ["start", "pick", "check", "refuse", "drop", "ask"]) {
      expect(card(container, id)).toHaveAttribute("data-faded");
      expect(card(container, id).style.opacity).toBe("0.25");
    }
    const fadedEdge = polys(container).find((p) => !p.hasAttribute("data-lit"))!;
    expect(fadedEdge.closest("g")).toHaveAttribute("data-faded");
  });

  test("after clicking a middle step, a step after it is dimmed like any off-route step", () => {
    const { container } = drawHeld();
    fireEvent.click(card(container, "pick"));
    for (const id of ["start", "pick"]) expect(card(container, id)).toHaveAttribute("data-lit");
    for (const id of ["check", "type", "done", "ask"]) {
      expect(card(container, id)).toHaveAttribute("data-faded");
      expect(card(container, id)).not.toHaveAttribute("data-lit");
    }
    expect(litEdges(container)).toHaveLength(1);
  });

  test("clicking the selected step again, empty canvas, or Escape clears the route", () => {
    const { container, seen } = drawHeld();
    fireEvent.click(card(container, "done"));
    fireEvent.click(card(container, "done"));
    expect(seen).toHaveBeenLastCalledWith(null);
    expect(pulses(container)).toHaveLength(0);
    fireEvent.click(card(container, "done"));
    expect(pulses(container)).toHaveLength(2);
    fireEvent.click(screen.getByRole("group", { name: "Upload map" }));
    expect(pulses(container)).toHaveLength(0);
    expect(card(container, "start")).not.toHaveAttribute("data-faded");
    fireEvent.click(card(container, "done"));
    fireEvent.keyDown(screen.getByRole("group", { name: "Upload map" }), { key: "Escape" });
    expect(pulses(container)).toHaveLength(0);
  });

  test("a badge press opens the badge and does not select", () => {
    const onBadge = vi.fn();
    const { container, seen } = drawHeld({ onBadge });
    fireEvent.click(within(card(container, "pick")).getByRole("button"));
    expect(seen).not.toHaveBeenCalled();
    expect(onBadge).toHaveBeenCalledTimes(1);
  });

  test("a dimmed step does not select", () => {
    const { container, seen } = drawHeld({ uac: "UAC 1.2" });
    fireEvent.click(card(container, "check"));
    expect(seen).not.toHaveBeenCalled();
    fireEvent.click(card(container, "pick"));
    expect(seen).toHaveBeenLastCalledWith("pick");
  });

  test("Enter on a card still opens its first badge and selects nothing", () => {
    const { container, seen } = drawHeld();
    card(container, "pick").focus();
    fireEvent.keyDown(card(container, "pick"), { key: "Enter" });
    expect(seen).not.toHaveBeenCalled();
  });

  test("folding the selected step's lane clears the selection", () => {
    const { container, seen, rerenderHeld } = drawHeld();
    fireEvent.click(card(container, "done"));
    seen.mockClear();
    rerenderHeld({ folded: new Set([1]) });
    expect(seen).toHaveBeenCalledWith(null);
    expect(pulses(container)).toHaveLength(0);
  });

  test("choosing a UAC the selected step does not carry clears the selection", () => {
    const { container, seen, rerenderHeld } = drawHeld();
    fireEvent.click(card(container, "done"));
    seen.mockClear();
    rerenderHeld({ uac: "UAC 1.2" });
    expect(seen).toHaveBeenCalledWith(null);
    expect(pulses(container)).toHaveLength(0);
  });

  test("the pulses carry timing from the real line lengths: one speed, one shared period", () => {
    const { container } = drawHeld();
    fireEvent.click(card(container, "done"));
    // type -> done is 140 + 132 px long; the self-link is 62 px.
    const byLen = pulses(container).map((p) => ({ dur: Number(p.style.getPropertyValue("--dur")), start: Number(p.style.getPropertyValue("--start")), anim: p.style.animationDuration }));
    const long = byLen.find((x) => Math.abs(x.dur - 272 / 240) < 1e-6);
    const short = byLen.find((x) => Math.abs(x.dur - 62 / 240) < 1e-6);
    expect(long).toBeDefined();
    expect(short).toBeDefined();
    expect(long!.start).toBe(0);
    for (const x of byLen) expect(Number.parseFloat(x.anim)).toBeCloseTo(272 / 240 + 0.4, 6);
  });

  test("moving the selection from one step to another redraws the pulses as one new layer", () => {
    const { container } = drawHeld();
    fireEvent.click(card(container, "done"));
    const before = pulses(container);
    expect(before.length).toBeGreaterThan(0);
    fireEvent.click(card(container, "type"));
    const after = pulses(container);
    expect(after.length).toBeGreaterThan(0);
    for (const p of after) expect(before).not.toContain(p);
  });

  test("a selection whose step leaves the layout is cleared", () => {
    const { container, seen, rerenderHeld } = drawHeld();
    fireEvent.click(card(container, "done"));
    seen.mockClear();
    rerenderHeld({ geometry: { ...GEOMETRY, nodes: GEOMETRY.nodes.filter((n) => n.id !== "done") } });
    expect(seen).toHaveBeenCalledWith(null);
  });

  test("chips sit outside the clipped face and still open their target", () => {
    const { container, props } = draw();
    const chip = within(card(container, "pick")).getByRole("button", { name: /UAC 1\.2/ });
    expect(card(container, "pick").querySelector("[data-face]")!.contains(chip)).toBe(false);
    fireEvent.click(chip);
    expect(props.onBadge).toHaveBeenCalledTimes(1);
    const q = within(card(container, "ask")).getByRole("button", { name: /Q1/ });
    expect(card(container, "ask").querySelector("[data-face]")!.contains(q)).toBe(false);
    fireEvent.click(q);
    expect(props.onBadge).toHaveBeenCalledTimes(2);
  });

  test("each lane panel has a numbered circle and keeps its fold button", () => {
    const { container } = draw();
    const lane = container.querySelector<HTMLElement>("[data-lane='0']")!;
    expect(lane.querySelector("[data-lane-number]")!.textContent).toBe("1");
    expect(within(lane).getByRole("button", { name: "Fold lane 1: Choose" })).toBeInTheDocument();
  });
});

describe("JourneyCanvas pulse round the shapes", () => {
  const step = (id: string, kind: JourneyNode["kind"], x: number, y: number, row: number, lane: number | null = null): JourneyNode => ({
    id,
    kind,
    label: id,
    x,
    y,
    w: 160,
    h: 56,
    row,
    col: 0,
    lane,
    uac: [],
    q: [],
    existing: null,
    note: [],
  });
  // A step in a lane above, then A -> decision -> C: in from the decision's top, out from its right.
  const ROUTE: JourneyGeometry = {
    title: "Route",
    subtitle: null,
    width: 800,
    height: 500,
    rows: [{ y: 0, h: 80 }, { y: 100, h: 56 }, { y: 220, h: 56 }, { y: 340, h: 56 }],
    lanes: [{ number: 1, title: "Above", x: 0, y: 0, w: 800, h: 80, head: 20, first_row: 0, last_row: 0 }],
    nodes: [step("x", "system", 0, 10, 0, 0), step("a", "human", 40, 100, 1), step("d", "decision", 40, 220, 2), step("c", "outcome", 300, 340, 3)],
    edges: [
      { from: "a", to: "d", points: [{ x: 120, y: 156 }, { x: 120, y: 220 }], label: null },
      { from: "d", to: "c", points: [{ x: 200, y: 248 }, { x: 380, y: 248 }, { x: 380, y: 340 }], label: null },
    ],
  };
  const legs = (c: HTMLElement) => [...c.querySelectorAll<SVGPolylineElement>("polyline.journey-pulse[data-pulse-leg]")];
  const lines = (c: HTMLElement) => [...c.querySelectorAll<SVGPolylineElement>("polyline.journey-pulse:not([data-pulse-leg])")];
  const ends = (p: SVGPolylineElement) => {
    const all = p.getAttribute("points")!.split(" ");
    return [all[0], all[all.length - 1]];
  };
  const seconds = (p: SVGPolylineElement, name: string) => Number(p.style.getPropertyValue(name));

  test("the pulse runs round the decision from the line that arrives to the line that leaves", () => {
    const { container } = drawHeld({ geometry: ROUTE });
    fireEvent.click(card(container, "c"));
    const [into, out] = lines(container);
    expect(legs(container)).toHaveLength(1);
    const leg = legs(container)[0];
    expect(leg).toHaveAttribute("data-pulse");
    expect(container.querySelectorAll("polyline.journey-pulse-head[data-pulse-leg]")).toHaveLength(1);
    expect(ends(leg)).toEqual([ends(into)[1], ends(out)[0]]);
    // Top vertex to right vertex: one side of the diamond.
    const round = Math.hypot(80, 28) / 240;
    expect(seconds(leg, "--start")).toBeCloseTo(seconds(into, "--start") + seconds(into, "--dur"), 9);
    expect(seconds(leg, "--dur")).toBeCloseTo(round, 9);
    expect(seconds(out, "--start")).toBeCloseTo(seconds(into, "--dur") + round, 9);
    for (const p of [leg, into, out]) expect(Number.parseFloat(p.style.animationDuration)).toBeCloseTo(seconds(out, "--start") + seconds(out, "--dur") + 0.4, 9);
  });

  test("the pulses are drawn over the cards, hidden from readers and the pointer", () => {
    const { container } = drawHeld({ geometry: ROUTE });
    fireEvent.click(card(container, "c"));
    const layer = legs(container)[0].closest("svg")!;
    expect(layer).toHaveAttribute("aria-hidden");
    expect(layer.getAttribute("class")).toContain("pointer-events-none");
    for (const el of cards(container)) expect(el.compareDocumentPosition(layer) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  test("the selected step at the end of the route has no run round it, and clearing removes them all", () => {
    const { container } = drawHeld({ geometry: ROUTE });
    fireEvent.click(card(container, "d"));
    expect(lines(container)).toHaveLength(1);
    expect(legs(container)).toHaveLength(0);
    fireEvent.click(card(container, "c"));
    expect(legs(container)).toHaveLength(1);
    fireEvent.click(card(container, "c"));
    expect(legs(container)).toHaveLength(0);
    expect(lines(container)).toHaveLength(0);
  });

  test("a folded lane moves the run round the shape with its card, as a new layer", () => {
    const { container, rerenderHeld } = drawHeld({ geometry: ROUTE });
    fireEvent.click(card(container, "c"));
    const before = legs(container)[0];
    const top = Number.parseFloat(card(container, "d").style.top);
    expect(ends(before)[0]).toBe(`120,${top}`);
    rerenderHeld({ folded: new Set([0]) });
    const after = legs(container)[0];
    const shifted = Number.parseFloat(card(container, "d").style.top);
    expect(shifted).toBe(top - 80);
    expect(ends(after)).toEqual([`120,${shifted}`, `200,${shifted + 28}`]);
    expect(after).not.toBe(before);
  });

  test("a step with no size gets no run round it", () => {
    const geometry = { ...ROUTE, nodes: ROUTE.nodes.map((n) => (n.id === "d" ? { ...n, w: null } : n)) };
    const { container } = drawHeld({ geometry });
    fireEvent.click(card(container, "c"));
    expect(legs(container)).toHaveLength(0);
    const [into, out] = lines(container);
    expect(seconds(out, "--start")).toBeCloseTo(seconds(into, "--dur"), 9);
  });
});
