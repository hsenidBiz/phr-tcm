import { expect, test } from "vitest";
import { readTerminalLine } from "../../../src/components/pipeline/terminalCodes";

const E = String.fromCharCode(27);

test.each([
  ["a whole line in one colour", `${E}[92mFile a.sql is present${E}[0m`, "File a.sql is present", "text-success"],
  ["bold and a colour together", `${E}[1;31mbroken${E}[m`, "broken", "text-danger"],
  ["spaces outside the colour do not count", `  ${E}[93mlook${E}[0m  `, "  look  ", "text-warning"],
  ["two colours leave the line its own", `${E}[32mok${E}[0m a test`, "ok a test", ""],
  ["a 256-palette colour is only removed", `${E}[38;5;31mtext${E}[0m`, "text", ""],
  ["a background keeps the text colour", `${E}[32;48;5;31mtext${E}[0m`, "text", "text-success"],
  ["other control sequences go too", `${E}[2K${E}[1Gdone`, "done", ""],
  ["a colour after a background", `${E}[48;5;0;31mtext${E}[0m`, "text", "text-danger"],
  ["character sets, titles and links", `${E}]0;a title${String.fromCharCode(7)}${E}(Bdone${E}]8;;${E}\\`, "done", ""],
  ["a cut-off sequence takes no text with it", `${E}[ Hello`, `${E}[ Hello`, ""],
  ["a bare code closed the short way", "[32mok[39m then", "ok then", ""],
  ["a bare colour followed by bold", "[31;1mfailed[0m", "failed", "text-danger"],
  ["codes whose escape was lost", "[96mChecking[0m", "Checking", "text-info"],
  ["an empty coloured line", `${E}[92m${E}[0m`, "", ""],
])("%s", (_name, line, text, tone) => {
  expect(readTerminalLine(line)).toEqual({ text, tone });
});

test("text that only looks like a code is left alone", () => {
  for (const line of ["waited [30m]", "took [5m of 10m]", "arr[0]", "##[section]Starting", "[main 54f2cc7] Fix log", "[mscorlib]System.Object", "a[m][n]", "took [0ms]", "[30ms] then [0ms]", "[30min] or [0m"]) {
    expect(readTerminalLine(line)).toEqual({ text: line, tone: "" });
  }
});
