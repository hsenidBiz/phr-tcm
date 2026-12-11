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
});
