# More Christmas decorations - design

Owner, 2026-12-02: "lets do all of those" - the ten ideas offered after the
tree was brought in front of the page. This is the short design; the calls
marked *(my call)* are the controller's and the owner can redirect them.

## Intent

The Christmas theme (public 7-31 December, otherwise only behind the
unlock) already has fairy lights, baubles, mistletoe, the sleigh and
reindeer with falling presents, snow, a snowman and a tree. These additions
make it feel lived-in, and one of them answers the person's own work.

## Rules every piece follows (from the existing scenery)

- Rendered only while the Christmas theme is on (`useThemeIs("christmas")`),
  never in a docs capture (`isCaptureMode()`), only when signed in (as today).
- Decoration only: `aria-hidden`, `pointer-events: none`, takes no layout
  height, never shifts or covers a control's hit area.
- Colours only from theme tokens through `.christmas-*` classes in
  `src/index.css` (the ui-consistency gate checks for hardcoded colours).
  New tokens go beside the existing `--christmas-*` ones.
- `prefers-reduced-motion: reduce`: everything that moves is still or hidden
  (listed per item).
- Below modals (z-50) and the command palette; the content-column layers use
  z-index 10 like the snowman and tree, unless an item says otherwise.
- New pieces live in their own files under `src/components/christmas/`;
  `ChristmasDecor.tsx` only places them. *(my call: it is 343 lines already)*
- Dates are the person's local date.

## The pieces

1. **Star on the tree.** A five-point star on the tree's apex, gold
   (`christmas-gold`), twinkling slowly (opacity and scale, about 4 s).
   **Baubles glint:** every 5-8 s one random tree ornament brightens for
   about 0.6 s. Reduced motion: star static, no glints.
2. **Icicles.** A row of small tapered icicles hanging from the PBI bar's
   bottom edge, between the fairy-light bulbs, uneven lengths 4-12 px. Now
   and then (every 15-30 s) one sheds a drop that falls ~20 px and fades.
   Reduced motion: icicles, no drops.
3. **A robin.** A small robin perched on the snowman's right arm. Every
   20-40 s it hops once and turns to face the other way. Reduced motion:
   it sits still.
4. **Footprints.** A trail of small paired prints in the snow along the
   bottom of the content column, from the snowman toward the tree, fading as
   they go. Static. Hidden when the column is narrower than 520 px
   *(my call: the prints must not crowd the two corners)*.
5. **Snow settling.** A thin, slightly uneven white cap along the top edge of
   modal/dialog headers and the left rail. Done with a root class (for
   example `christmas-snowcaps` on `<html>`) and CSS pseudo-elements on the
   shared modal header and the rail, so no screen's markup changes. Follows
   the Snow switch: off means no caps *(my call: it is snow)*. Static.
6. **Stockings on the left rail.** A tiny stocking hangs at the edge of each
   screen button on the rail; the current screen's stocking is fuller (a
   small present peeking out of the top). Static. It must not overlap the
   button's label or icon, or change the rail's width.
7. **Days-to-Christmas tag.** A small hanging tag near the snowman:
   1-23 December "N days to go", 24 December "1 day to go", 25 December
   "Merry Christmas", 26-31 December "Happy holidays". Outside December
   (theme worn through the unlock) the tag is not shown. It rolls over at
   local midnight (check once a minute, or on focus). Plain text, sentence
   case, no exclamation mark.
8. **Northern lights.** A soft band of slowly drifting green-to-teal light
   across the top of the content column, low opacity, BEHIND the page
   (it must never sit over text). New tokens `--christmas-aurora-1/-2`.
   The Christmas theme is always dark, so it always shows. Reduced motion:
   a still, fainter band.
9. **A burst after a good upload.** When an upload of test cases finishes
   and every case went up, a short burst (about 1.5 s) of snowflakes and
   small stars rises from the bottom-centre of the content column and fades.
   A tiny module-scope signal in `src/lib/` (for example
   `celebrate()` / `onCelebrate()`) is called where the upload success is
   already handled; the Christmas scenery listens. A partial or failed
   upload does not celebrate. Reduced motion: no burst.
10. **Fireworks on New Year's Eve.** On 31 December only, a firework bursts
    in the top area of the window every 40-60 s, the first about 10 s after
    the app opens: a rising trail, then a ring of sparks in the theme's
    bauble tones that falls and fades. Reduced motion: none.

## Non-goals

- No sound, no clicks on any of it, no new settings switch (the Snow switch
  is the only control, as today).
- Nothing in the How To Use guide (the theme is seasonal); no docs shots.
- No other theme changes.

## Changelog

One end-user line for the release, e.g. "The Christmas theme has more to
look at: a star on the tree, icicles, a robin, stockings, a countdown to
Christmas, northern lights, and a little celebration when your test cases
upload." The 31 December fireworks are left as a surprise *(my call)*.

## Hand checks owed

Look at it in the running app with the Christmas theme on: every piece in
place, nothing covering a control, reduced motion respected, Snow switch off
removes the caps.
