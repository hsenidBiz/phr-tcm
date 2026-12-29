# Five affectUI components in TCM

Approved by the owner 2026-12-29 ("Yes go ahead with all 3 parts").

**Why:** the owner picked four free affectUI components (Tool Call Card, Tree View, Resizable, Filter Menu) and added Code Block "for looking at the pipeline logs". They go where TCM has a real use for them, not in as a kit.

**Source:** affectUI, MIT, Copyright (c) 2026 Florian Höller (adfects), https://github.com/flohoeller/affectui. The notice goes in `public/THIRD-PARTY-NOTICES.txt`, and each adapted file names its source.

## Parts

1. **Pipeline window.** One window instead of a log window over a history window. Left: a tree of runs, stages, jobs and steps (Tree View). Right: the picked step's log (Code Block). A divider between them can be dragged and its position is remembered (Resizable). Search and Failures only stay. Timestamps, line numbers, line colours, Copy and live updates stay. New: error lines are highlighted, and long lines can wrap or scroll.
2. **Work items board.** One Filters button (Filter Menu) replaces the Assignee and Type lists, with a removable chip per choice. Board scope, This sprint and Swimlanes stay as they are.
3. **Assistants card.** Each assistant gets a short list of its recent tool calls (Tool Call Card): name, time taken, whether it worked. Never the arguments or the result (they can hold logins or case text), and no Retry (a repeated call could save twice). In memory only.

## Approaches

- **Adapt the code to TCM's tokens, icons and Tailwind (picked).** Keeps one look in every theme and passes the UI gate.
- Paste the components with their own CSS: fixed colours, breaks the themes and the gate.
- Rebuild from XiodUI or by hand: XiodUI has no tree or split panes in what TCM vets; more work for the same result.

## Not doing

The Playwright folder tree stays (it has rename and right-click menus). No npm dependency is added. The other affectUI items are not brought in.
