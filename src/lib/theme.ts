/** Full-UI theme system: each theme is a complete palette (background,
 * surfaces, borders, text, accent) applied via the `.dark` class plus a
 * `data-theme` attribute on <html> (see index.css). "light" and "slate"
 * are the base palettes; the rest override every token. The separate
 * accent presets still compose on top (data-accent wins over the theme's
 * default accent because its CSS comes later). */

import { isCaptureMode } from "../dev/capture";
import { extrasKnown, extrasUnlockedSnapshot, hydrateExtras, subscribeExtras } from "./extras";
import { christmasOffered, christmasTheme, runSeason, seasonAccentPicked, seasonThemePicked } from "./season";

export type ThemeId = "light" | "slate" | "midnight" | "graphite" | "ocean" | "oled" | "halloween" | "christmas" | "christmas-2027";
/** What the user picked - "system" follows the OS light/dark preference. */
export type ThemeChoice = ThemeId | "system";

/** Each Christmas theme is offered to everyone only in its own year's window. */
const christmasOpen = (id: ThemeId) => (now: number) =>
  christmasOffered(now) && christmasTheme(new Date(now).getFullYear()) === id;

export const THEMES: {
  id: ThemeId;
  label: string;
  dark: boolean;
  /** Held back: not offered, and not worn, until the gate is open - or
   * while `openWhile` says its window is open. */
  gated?: boolean;
  /** A limited-time window in which a gated theme is offered to everyone. */
  openWhile?: (now: number) => boolean;
  /** Swatch colors for the Settings preview cards. */
  preview: { bg: string; surface: string; accent: string };
}[] = [
  { id: "light", label: "Light", dark: false, preview: { bg: "#f8fafc", surface: "#ffffff", accent: "#15803d" } },
  { id: "slate", label: "Slate", dark: true, preview: { bg: "#0f172a", surface: "#1e293b", accent: "#22c55e" } },
  { id: "midnight", label: "Midnight", dark: true, preview: { bg: "#090e1a", surface: "#10172a", accent: "#818cf8" } },
  { id: "graphite", label: "Graphite", dark: true, preview: { bg: "#141416", surface: "#1d1d21", accent: "#f59e0b" } },
  { id: "ocean", label: "Ocean", dark: true, preview: { bg: "#071a1f", surface: "#0d262e", accent: "#22d3ee" } },
  { id: "oled", label: "Onyx", dark: true, preview: { bg: "#000000", surface: "#0b0b0d", accent: "#22c55e" } },
  { id: "halloween", label: "Halloween", dark: true, gated: true, preview: { bg: "#0b0709", surface: "#17100f", accent: "#f97316" } },
  { id: "christmas", label: "Christmas", dark: true, gated: true, openWhile: christmasOpen("christmas"), preview: { bg: "#08120d", surface: "#16261d", accent: "#e23d4b" } },
  { id: "christmas-2027", label: "Christmas 2027", dark: true, gated: true, openWhile: christmasOpen("christmas-2027"), preview: { bg: "#0c1019", surface: "#141a27", accent: "#f0b957" } },
];

type ThemeDef = (typeof THEMES)[number];

/** True while a theme's limited-time window is open. Never in a docs
 * screenshot run, so the shots stay the same all year. */
function windowOpen(t: ThemeDef, now: number): boolean {
  return !isCaptureMode() && (t.openWhile?.(now) ?? false);
}

/** True when `t` is offered only because its limited-time window is open
 * (what the Settings card labels "Limited time"). */
export function limitedNow(t: ThemeDef, now: number = Date.now()): boolean {
  return !!t.gated && windowOpen(t, now);
}

/** The themes the Settings picker offers. */
export function visibleThemes(gateOpen: boolean, now: number = Date.now()) {
  return THEMES.filter((t) => !t.gated || (gateOpen && !isCaptureMode()) || windowOpen(t, now));
}

const ID_KEY = "tcm-v2-theme-id";
const LEGACY_KEY = "tcm-v2-theme"; // pre-theme-system: "light" | "dark"
const DARK_PREF_KEY = "tcm-v2-theme-dark"; // last dark theme, for the sun/moon toggle

const gateClosed = () => extrasKnown() && !extrasUnlockedSnapshot();

/** A gated theme that is not worn: the gate is known closed and no window
 * is open for it. */
const heldBack = (t: ThemeDef, now: number) => !!t.gated && !windowOpen(t, now) && gateClosed();

export function getThemeChoice(now: number = Date.now()): ThemeChoice {
  const t = localStorage.getItem(ID_KEY);
  const known = THEMES.find((x) => x.id === t);
  // A held-back theme that is stored reads as Light once the gate is known
  // to be closed; the stored value stays. Until Rust has answered it is
  // shown as stored, so a start does not flash Light first.
  if (known) return heldBack(known, now) ? "light" : known.id;
  // "system" is stored explicitly (see setThemeChoice) so it stays distinct
  // from nobody having chosen anything yet.
  if (t === "system") return "system";
  const legacy = localStorage.getItem(LEGACY_KEY);
  if (legacy === "light") return "light";
  if (legacy === "dark") return "slate";
  // Nothing stored, nothing legacy: the app's own default look - Light,
  // regardless of the OS light/dark setting - not "system".
  return "light";
}

/** The dark theme the light/dark toggle goes back to - the last dark one
 * the user picked, or Graphite (the app's default dark look). Exported
 * because the browser pages carry a dark scheme too, and it should be the
 * same dark the app would give. */
export function darkPref(now: number = Date.now()): ThemeId {
  const t = localStorage.getItem(DARK_PREF_KEY);
  const theme = THEMES.find((x) => x.id === t);
  return theme?.dark && !heldBack(theme, now) ? theme.id : "graphite";
}

export function resolveThemeId(choice: ThemeChoice = getThemeChoice()): ThemeId {
  if (choice !== "system") return choice;
  const light = window.matchMedia?.("(prefers-color-scheme: light)").matches;
  return light ? "light" : darkPref();
}

export function applyThemeChoice(choice: ThemeChoice) {
  const id = resolveThemeId(choice);
  const theme = THEMES.find((x) => x.id === id) ?? THEMES[0];
  const root = document.documentElement;
  root.classList.toggle("dark", theme.dark);
  // light/slate are the base palettes defined by :root / .dark directly.
  if (id === "light" || id === "slate") root.removeAttribute("data-theme");
  else root.setAttribute("data-theme", id);
}

export function setThemeChoice(choice: ThemeChoice) {
  // Stored explicitly - including "system" - so a deliberate pick is never
  // indistinguishable from nobody having chosen anything (getThemeChoice's
  // unset default is "light", not "system").
  seasonThemePicked(choice); // a pick during a season is never undone
  localStorage.setItem(ID_KEY, choice);
  if (choice !== "system" && THEMES.find((x) => x.id === choice)?.dark) {
    localStorage.setItem(DARK_PREF_KEY, choice);
  }
  localStorage.removeItem(LEGACY_KEY);
  applyThemeChoice(choice);
  applyAccent(getAccent()); // leaving a season early puts the accent back
}

/* Legacy light/dark helpers - the sun/moon toggle and the Toaster only
 * care about the resolved mode. "dark" restores the last dark theme. */
export type Theme = "light" | "dark" | "system";

export function getTheme(): "light" | "dark" {
  const theme = THEMES.find((x) => x.id === resolveThemeId());
  return theme?.dark ? "dark" : "light";
}

export function setTheme(mode: Theme) {
  if (mode === "system") setThemeChoice("system");
  else setThemeChoice(mode === "light" ? "light" : darkPref());
}

/** "default" = no override: the theme's own accent shows (green for
 * Light/Slate/OLED, indigo for Midnight, amber for Graphite, cyan for
 * Ocean). Every other value forces that accent family on any theme.
 * Violet is the app's own default (it matches the icon) - "default" here
 * only ever means "the theme's own colour", picked explicitly. */
export type Accent = "default" | "green" | "blue" | "violet" | "amber" | "rose";
export const ACCENTS: Accent[] = ["default", "green", "blue", "violet", "amber", "rose"];

const ACCENT_KEY = "tcm-v2-accent";

export function getAccent(): Accent {
  const a = localStorage.getItem(ACCENT_KEY);
  if (a && ACCENTS.includes(a as Accent)) return a as Accent;
  // Nobody has chosen an accent yet: violet, matching the app icon.
  return "violet";
}

export function setAccent(accent: Accent) {
  // Stored explicitly, including "default" - so picking "the theme's own
  // colour" is remembered as a real choice rather than read back later as
  // "nothing chosen" (which now means violet, not "default").
  seasonAccentPicked();
  localStorage.setItem(ACCENT_KEY, accent);
  applyAccent(accent);
}

function applyAccent(accent: Accent) {
  if (accent === "default") document.documentElement.removeAttribute("data-accent");
  else document.documentElement.setAttribute("data-accent", accent);
}

/** Call on startup, and hourly (a window left open past a season's end
 * still gets its restore). `now` is a seam for tests. */
export function initTheme(now: number = Date.now()) {
  runSeason(now, { gateOpen: extrasUnlockedSnapshot(), gateKnown: extrasKnown() });
  applyThemeChoice(getThemeChoice(now));
  applyAccent(getAccent());
}

/** The runner window's start: App is not there to ask Rust for the extras
 * flag, so this does. If Rust cannot be reached the flag stays "not known",
 * and a held-back season is never restored from here. */
export function initRunnerTheme() {
  initTheme();
  subscribeExtras(() => initTheme());
  void hydrateExtras();
}
