# More Christmas decorations Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add ten decorations to the Christmas theme (star and glints, icicles, robin, footprints, snow caps, stockings, countdown tag, northern lights, upload burst, New Year's Eve fireworks).

**Architecture:** Each piece is a small component under `src/components/christmas/`, placed by `ChristmasDecor` / `ChristmasCorner` in `src/components/ChristmasDecor.tsx`; styling lives in `.christmas-*` classes in `src/index.css`. Snow caps are CSS on a root class. The upload burst listens to a tiny signal in `src/lib/celebrate.ts`.

**Tech Stack:** React 19, TypeScript, Tailwind + CSS custom properties, vitest (jsdom).

**Spec:** docs/superpowers/specs/2026-12-02-christmas-decor-more-design.md

## Global Constraints

- Webview only: never touch `src-tauri/` or `src/bindings.ts`; never run cargo.
- Only while `useThemeIs("christmas")`, never in a docs capture (`isCaptureMode()`), `aria-hidden="true"`, `pointer-events: none`, no layout height.
- Colours only via theme tokens / `.christmas-*` classes; new tokens beside the existing `--christmas-*` ones for every theme block that defines them. Never weaken `tests/ui-consistency.test.ts`.
- `prefers-reduced-motion: reduce`: moving parts still or hidden as the spec lists (follow how `index.css` already does it for `.christmas-presents`).
- Exact text: "N days to go" (N >= 2), "1 day to go", "Merry Christmas", "Happy holidays".
- Content-column layers z-index 10 (like `.christmas-snowman`), northern lights z-index -1 (behind the page); all below modals (z-50).
- No button label ends in "…"; no user-facing text names the unlock.
- Tests go in `tests/`, mirroring `src/` (e.g. `tests/components/christmas/*.test.tsx`).
- Timers use injectable randomness/clock the way `ChristmasDecor` does (`Random`, `useBriefState`) so tests are deterministic; every interval/timeout cleared on unmount.

## Review Focus

- A piece that moves while reduced motion is on.
- A decoration covering or stealing clicks from a real control (rail buttons, modal headers, the floating Review button) - jsdom cannot see this, so assert `pointer-events: none` and no layout-affecting styles.
- Timers leaking after the theme is switched off (unmount clears every timer).
- Countdown wrong at boundaries: 23, 24, 25, 26 and 31 December and 1 January / November (not shown).
- Celebration on a partial or failed upload.

---

### Task 1: Corner pieces - star, glints, robin, footprints, countdown tag

**Files:**
- Create: `src/components/christmas/TreeStar.tsx` (star + glint picker), `Robin.tsx`, `Footprints.tsx`, `CountdownTag.tsx`
- Modify: `src/components/ChristmasDecor.tsx` (`ChristmasCorner` places them; star inside or over the tree SVG at its apex), `src/index.css`
- Test: `tests/components/christmas/corner.test.tsx`

**Interfaces:**
- Produces: `countdownText(date: Date): string | null` exported from `CountdownTag.tsx` (null outside December).

- [ ] Step 1: failing tests: `countdownText` for 1 Dec ("24 days to go"), 23 Dec ("2 days to go"), 24 Dec ("1 day to go"), 25 Dec ("Merry Christmas"), 26 and 31 Dec ("Happy holidays"), 30 Nov and 1 Jan (null); ChristmasCorner renders star, robin, footprints and the tag only with the theme on; reduced-motion CSS block stills `.christmas-star`, `.christmas-glint`, `.christmas-robin`; every new class has `pointer-events: none`; unmount clears timers (fake timers, no pending timers after unmount).
- [ ] Step 2: `npx vitest run tests/components/christmas` - expect fail.
- [ ] Step 3: implement per spec items 1, 3, 4, 7.
- [ ] Step 4: run the new tests, `tests/components/ChristmasDecor.test.tsx`, `tests/lib/snow.test.tsx`, `tests/ui-consistency.test.ts`, `npx tsc --noEmit` - pass.
- [ ] Step 5: commit `feat(v2): a star, a robin, footprints and a countdown in the Christmas corner`

### Task 2: Top pieces - icicles, northern lights, New Year's Eve fireworks

**Files:**
- Create: `src/components/christmas/Icicles.tsx`, `NorthernLights.tsx`, `Fireworks.tsx`
- Modify: `src/components/ChristmasDecor.tsx` (icicles with the lights under the PBI bar; northern lights in the content column behind the page; fireworks across the top), `src/index.css`
- Test: `tests/components/christmas/top.test.tsx`

**Interfaces:**
- Produces: `isNewYearsEve(date: Date): boolean`.

- [ ] Step 1: failing tests: icicles render with the lights; drops only scheduled when motion allowed; northern lights rule has `z-index: -1` and uses `--christmas-aurora-1`/`-2`; fireworks render on 31 Dec and not on 30 Dec or 1 Jan; no fireworks and no drops under reduced motion; timers cleared on unmount.
- [ ] Step 2: run - fail.
- [ ] Step 3: implement per spec items 2, 8, 10.
- [ ] Step 4: as Task 1 Step 4 plus the new file - pass.
- [ ] Step 5: commit `feat(v2): icicles, northern lights and New Year's Eve fireworks`

### Task 3: Snow caps and rail stockings

**Files:**
- Create: `src/components/christmas/Stockings.tsx` (or a rail-level overlay - choose what keeps the rail's markup and width unchanged)
- Modify: `src/index.css` (`.christmas-snowcaps` root class + pseudo-elements on the shared modal header and the left rail), the component that toggles the root class (inside `ChristmasDecor`, honouring `useSnowOff()`), the rail placement point in `src/App.tsx` only if unavoidable
- Test: `tests/components/christmas/caps.test.tsx`

- [ ] Step 1: failing tests: root class present only with theme on AND snow on, removed on unmount/theme off; caps CSS uses pseudo-elements with `pointer-events: none`; one stocking per rail screen button, exactly one marked current (the active screen); stockings `aria-hidden` and `pointer-events: none`.
- [ ] Step 2: run - fail.
- [ ] Step 3: implement per spec items 5, 6. Find the shared modal header and rail by reading the code; do not change any screen's markup for the caps.
- [ ] Step 4: as Task 1 Step 4 plus `tests/App.test.tsx` if `App.tsx` changed - pass.
- [ ] Step 5: commit `feat(v2): snow settles on headers and stockings hang on the rail`

### Task 4: Upload celebration, changelog line, gates

**Files:**
- Create: `src/lib/celebrate.ts` (`celebrate(): void`, `onCelebrate(fn): () => void`), `src/components/christmas/Celebration.tsx`
- Modify: the upload success handler (find where a queue upload's result is turned into the success state; call `celebrate()` only when every case succeeded), `src/components/ChristmasDecor.tsx`, `src/index.css`, `docs/backlog.html` (one built entry with the hand checks), and add the spec's changelog line to the TOP entry of `src/lib/changelog.ts` only if that entry is an unreleased version; otherwise leave the changelog to the release and note it in the report
- Test: `tests/lib/celebrate.test.ts`, `tests/components/christmas/celebration.test.tsx`, plus a test at the upload handler

- [ ] Step 1: failing tests: `onCelebrate` listener called once per `celebrate()`, unsubscribe works; burst appears on celebrate with the theme on and not with it off or under reduced motion; the upload handler calls `celebrate` on all-succeeded and not on partial/failed.
- [ ] Step 2: run - fail.
- [ ] Step 3: implement per spec item 9.
- [ ] Step 4: full gates one at a time: `npx tsc --noEmit`, `npm test` (one known `tests/App.test.tsx` load flake may pass on re-run), `npm run build` - pass.
- [ ] Step 5: commit `feat(v2): a little celebration when test cases upload`
