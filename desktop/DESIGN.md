# Dust Desktop — design direction 0.4

**Job:** identify which folder consumes storage, follow it, then decide whether to investigate a smaller path. The existing Dust engine remains authoritative. The screen is a file explorer, not a generic dashboard.

**Visual identity:** quiet desktop utility, inspired by the structure of a local file manager, not a SaaS dashboard. Matte warm-neutral/graphite surfaces, clear text, one warm ochre accent (scan action and actual selection), thin structural rules. System light/dark preference with explicit override. No gradients, glows, glass, decorative icons, badges, fabricated data, stat-card mosaic or perpetual animation. Typeface: native host Segoe UI on Windows (or OS equivalent), semibold headings, supplied egui fonts as fallback, monospace only for paths/byte counts. Host font files are read locally, never copied or distributed. 4/8/12/16/24 spacing; 4–6 px control corners; no floating cards. Sizes align on the right; names align on the left. Only folder and leaf icons drawn in code; no font glyph dependencies.

**Rhythm 3/5:** compact location toolbar, generous contextual size heading, compact striped-on-hover explorer rows, contrasting spatial storage map. Large real data is the focal point. Scan configuration is in a collapsible strip, not a persistent sidebar. A selected entry reveals its own details/actions; no decorative feed. On smaller windows the split view becomes a table with an explicit map toggle. Navigation shows the scan root and actual current path; Back/Forward restore cached views, and double-click/Enter opens displayed folders or scans their unexpanded detail on demand. Files and reparse points are not automatically launched or followed. Sorting and searching affect the displayed tree only. Empty states explain the next action; scan state shows target and elapsed time (no invented determination %); errors retain the prior results; warnings remain visible. Whole drive free-space metrics are intentionally omitted because Dust reports scoped usage, not capacity.

**Motion 1/5:** hover/focus feedback only; no animation loops or celebratory motion. Busy state displays elapsed time and an explicit cancel control. All controls use real state. Native path picker and clipboard actions only on user interaction. No automatic scan or file mutation.

**Delivery gate:** check empty, loaded, selected, filtered-empty, options, dark/light and narrow widths; verify actual Dust fixture accounting, keyboard interaction, no fake totals and no overlapping/out-of-bounds geometry. A headless egui preview is real draw data but not a physical Windows runtime test. Supplied antislop-ui SKILL.md was applied; its referenced separate antislop core was not provided. Upstream license remains intact.


## Live file-manager mode

A clear two-mode switch separates a live folder listing from a cached storage
measurement. The left rail is a compact list of real places and drive letters;
no storage capacity is invented. A single address toolbar and a grouped
command bar expose core file actions. A virtualized table has a restrained
selection marker and fixed type/size/modified columns; smaller windows hide
optional columns instead of overflowing. The visible-row filter and sort are
cached. The file clipboard and selection count are stated in the bottom bar.
Native operations retain Windows progress/error dialogs; a named confirmation
precedes recycle and file opening. New folders, rename and properties use
modal dialogs. Read-only analysis stays isolated, with a stale-result warning
after a manager mutation. Native Windows shell APIs, no command interpreter,
no silent overwrite, no permanent-delete fallback. Headless screenshots are
synthetic QA fixtures, not a Windows runtime certification.
