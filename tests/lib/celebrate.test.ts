import { expect, test, vi } from "vitest";
import { celebrate, onCelebrate } from "../../src/lib/celebrate";

test("a listener is called once per celebrate()", () => {
  const fn = vi.fn();
  const off = onCelebrate(fn);
  celebrate();
  expect(fn).toHaveBeenCalledTimes(1);
  celebrate();
  expect(fn).toHaveBeenCalledTimes(2);
  off();
});

test("unsubscribing stops the calls, and celebrate() with no listener is harmless", () => {
  const fn = vi.fn();
  const off = onCelebrate(fn);
  off();
  expect(() => celebrate()).not.toThrow();
  expect(fn).not.toHaveBeenCalled();
});
