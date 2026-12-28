# Christmas 2027 theme - design

Approved by the owner on 2026-12-23 from a working test page
(`v2/snow-2027/index.html`, git-ignored). No release yet: build only.

**Why:** next Christmas should look different: snow that behaves like snow, in a
calm night scene drawn entirely in dots.

## What it is
- A new dark theme, id `christmas-2027`, label "Christmas 2027": night blue with a
  warm gold accent. The 2026 theme (`christmas`) is untouched.
- **Snow:** small square dots snapped to an 8 px grid, three brightness levels. A gust
  every 20-60 s (first after 8-20 s). Flakes land and build uneven drifts along the
  bottom, at most 10 rows (80 px). The mouse scatters the drift it passes over; it refills.
- **Scene:** a tree with twinkling lights (bottom right), a cabin with flickering windows
  and smoke that leans with the wind (bottom left of the content column), a still, dim
  sleigh with one reindeer beside the cabin that stands on the drift under it, and lights along the top. Snow
  settles on the tree and the roof; the mouse shakes it off.
- **Extras, in dots:** days-to-Christmas words when the cabin is pressed, a burst after a
  fully successful upload, fireworks on 31 December.
- Decoration only: aria-hidden, takes no click, never in a docs capture.

## When it shows
- 2026: the public window (7-31 December) and the automatic switch use `christmas`.
- 2027 and later: they use `christmas-2027`.
- Otherwise both are held back like every gated theme, and both are offered when the gate is open.

## Snow switch and reduced motion
- Snow switch off: no flakes, drifts or settled snow; the scene stays.
- Reduced motion: no snow and nothing moves; one still picture, redrawn on resize.
  The countdown words still answer a press.
- The other themes' December snow is unchanged and never doubles up with this one.

## Approaches
- **One 2D canvas (picked):** hundreds of dots at about 0.4 ms a frame.
- One element per flake: too heavy at this count, and drifts need shared state.
- WebGL: runs in software on some machines.

## Not doing
Baubles, mistletoe, icicles, the robin, northern lights, the moving sleigh, snow on dialogs.
