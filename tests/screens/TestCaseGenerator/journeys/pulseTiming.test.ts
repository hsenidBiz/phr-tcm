import { describe, expect, test } from "vitest";
import { PULSE_PAUSE, PULSE_SPEED, pulseTiming, type PulseEdge } from "../../../../src/screens/TestCaseGenerator/journeys/pulseTiming";

const e = (index: number, from: string, to: string, length: number, depth: number): PulseEdge => ({ index, from, to, length, depth });

describe("pulseTiming", () => {
  test("the speed is 240 px per second with a 0.4 s pause", () => {
    expect(PULSE_SPEED).toBe(240);
    expect(PULSE_PAUSE).toBe(0.4);
  });

  test("a run lasts its length over the speed", () => {
    const { timing } = pulseTiming([e(0, "a", "b", 480, 0), e(1, "x", "y", 120, 0)]);
    expect(timing.get(0)).toEqual({ start: 0, duration: 2 });
    expect(timing.get(1)).toEqual({ start: 0, duration: 0.5 });
  });

  test("a pulse leaves a step when the one arriving there ends", () => {
    const { timing } = pulseTiming([e(0, "A", "B", 120, 0), e(1, "B", "C", 480, 1)]);
    expect(timing.get(1)).toEqual({ start: 0.5, duration: 2 });
  });

  test("two edges into one step: the next edge waits for the longer arrival", () => {
    const { timing } = pulseTiming([e(0, "A", "C", 480, 0), e(1, "B", "C", 120, 0), e(2, "C", "D", 240, 1)]);
    expect(timing.get(2)).toEqual({ start: 2, duration: 1 });
  });

  test("the period is the longest distance over the speed, plus the pause", () => {
    const { period } = pulseTiming([e(0, "A", "B", 120, 0), e(1, "B", "C", 480, 1)]);
    expect(period).toBeCloseTo(2.5 + 0.4, 10);
  });

  test("a self-link never delays the edges that leave its step", () => {
    const { timing } = pulseTiming([e(0, "A", "A", 240, 0), e(1, "A", "B", 240, 0)]);
    expect(timing.get(1)).toEqual({ start: 0, duration: 1 });
  });

  test("edges given deepest first still wait for the longer arrival", () => {
    const { timing } = pulseTiming([e(2, "C", "D", 240, 1), e(1, "B", "C", 120, 0), e(0, "A", "C", 480, 0)]);
    expect(timing.get(2)).toEqual({ start: 2, duration: 1 });
  });

  test("an edge closing a longer cycle (to an earlier step) is placed without error", () => {
    const { timing, period } = pulseTiming([e(1, "B", "A", 240, 1), e(0, "A", "B", 240, 0)]);
    expect(timing.get(0)).toEqual({ start: 0, duration: 1 });
    expect(timing.get(1)?.start).toBe(1);
    expect(period).toBeCloseTo(2.4, 10);
  });

  test("no edges is just the pause; a back edge with no arrival starts at zero", () => {
    expect(pulseTiming([]).period).toBeCloseTo(0.4, 10);
    const { timing } = pulseTiming([e(0, "A", "A", 240, 0)]);
    expect(timing.get(0)).toEqual({ start: 0, duration: 1 });
  });

  test("an outgoing run waits for the arrival to travel round the shape", () => {
    const { timing, legs, period } = pulseTiming([e(0, "A", "B", 240, 0), e(1, "B", "C", 240, 1)], () => 120);
    expect(legs).toEqual([{ into: 0, out: 1, start: 1, duration: 0.5 }]);
    expect(timing.get(1)).toEqual({ start: 1.5, duration: 1 });
    expect(period).toBeCloseTo(2.5 + 0.4, 10);
  });

  test("with no leg lengths a leg takes no time", () => {
    const { legs } = pulseTiming([e(0, "A", "B", 240, 0), e(1, "B", "C", 240, 1)]);
    expect(legs).toEqual([{ into: 0, out: 1, start: 1, duration: 0 }]);
  });

  test("merging arrivals each get a leg, and the latest to get round sets the start", () => {
    // 0 arrives later (2 s) on a short way round; 1 arrives sooner (0.5 s) on a long one.
    const round = (into: number) => (into === 0 ? 60 : 720);
    const { timing, legs } = pulseTiming([e(0, "A", "C", 480, 0), e(1, "B", "C", 120, 0), e(2, "C", "D", 240, 1)], round);
    expect(legs).toEqual([
      { into: 0, out: 2, start: 2, duration: 0.25 },
      { into: 1, out: 2, start: 0.5, duration: 3 },
    ]);
    expect(timing.get(2)).toEqual({ start: 3.5, duration: 1 });
  });

  test("a cycle and a self-link: a self-link is left round the shape but never arrives", () => {
    const { legs, timing, period } = pulseTiming(
      [e(0, "A", "B", 240, 0), e(1, "B", "B", 240, 1), e(2, "B", "A", 240, 1)],
      () => 240,
    );
    expect(legs).toEqual([
      { into: 0, out: 1, start: 1, duration: 1 },
      { into: 0, out: 2, start: 1, duration: 1 },
    ]);
    expect(timing.get(0)).toEqual({ start: 0, duration: 1 });
    expect(timing.get(2)).toEqual({ start: 2, duration: 1 });
    expect(period).toBeCloseTo(3.4, 10);
  });
});
