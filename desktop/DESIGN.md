# Dust Desktop: design direction 0.4

**Job:** identify which folder consumes storage, follow it, then decide whether to investigate a smaller path. The existing Dust engine remains authoritative. The screen is a file explorer, not a generic dashboard.

**Visual identity:** quiet desktop utility, inspired by the structure of a local file manager, not a SaaS dashboard. Matte warm-neutral/graphite surfaces, clear text, one warm ochre accent (primary action, active mode and actual selection), thin structural rules. System light/dark preference with explicit override. No gradients, glows, glass, decorative icons, badges, fabricated data, stat-card mosaic or perpetual animation. Typeface: native host Segoe UI on Windows (or OS equivalent), semibold headings, supplied egui fonts as fallback, monospace only for paths/byte counts. Host font files are read locally, never copied or distributed. 4/8/12/16/24 spacing; 4 to 6 px control corners; no floating cards. Sizes align on the right; names align on the left. Folder, file and navigation arrow icons are drawn in code; no icon font or font glyph dependencies.

Dial: ENERGY 1 / RHYTHM 2 / MOTION 1.

**Rhythm:** one compact navbar, one location bar, then the content. Large real data is the focal point: the folder list and storage map in Analyze storage, which start directly under the location bar, and the file list in File manager. The open folder's breadcrumb, size and share sit in one summary line below the list and map; scan warnings sit in the status line. Scan configuration is in a collapsible strip, not a persistent sidebar. A selected entry reveals its own details/actions; no decorative feed. On smaller windows the split view becomes a table with an explicit map toggle. Navigation shows the scan root and actual current path; Back/Forward restore cached views, and double-click/Enter opens displayed folders or scans their unexpanded detail on demand. Inside a scan the list starts with a ".." row that opens the parent folder. Files and reparse points are not automatically launched or followed. Sorting and searching affect the displayed tree only. Empty states explain the next action; scan state shows target and elapsed time (no invented determination %); errors retain the prior results and name the path that failed; warnings remain visible. Whole drive free-space metrics are intentionally omitted because Dust reports scoped usage, not capacity.

**Motion 1/3:** hover/focus feedback only; no animation loops or celebratory motion. Busy state displays elapsed time and an explicit cancel control. All controls use real state. Native path picker and clipboard actions only on user interaction. No automatic scan or file mutation.

## Shared frame (both modes)

Both modes use the same frame, so switching modes only changes the content.

| Part | Height | Contents |
| --- | --- | --- |
| Navbar | 44 px | Name, two mode tabs (accent underline on the active one), theme menu |
| Location bar | 44 px | Back, Forward, Up (and Refresh for live listings), address field, the mode's action |
| Command bar | 38 px | File manager only: grouped text commands, Analyze storage on the right |
| Summary bar | 42 px | Analyze storage only, below the list and map: breadcrumb and folder name, size and share, Open in File manager, map toggle, search (two rows below 1040 px) |
| Status bar | 26 px | Counts and scan facts on the left; scan warnings and the version on the right |

- Tables share one rhythm: 28 px header, 32 px rows, a code-drawn sort caret on the active column, sizes right-aligned in monospace.
- Selection is a fill plus a 3 px accent edge. Keyboard focus adds a 2 px accent outline. Neither relies on hue alone.
- A table is one focus stop. Arrow keys, Home/End and Page Up/Down move the selection; Shift extends it in File manager; Enter opens.
- The current folder is the last, larger breadcrumb segment. Parent segments are clickable and truncate first; long analyzer trails keep the scan root and the two nearest parents.
- Commands that do not fit move into a "More" menu from the right instead of wrapping to a second row.
- Every control has an accessible name and real state for UI Automation and screen readers; text fields accept a whole value set by assistive technology.
- Names in scripts Segoe UI lacks (CJK, Hangul, Indic, Thai, emoji, symbols) load a matching Windows font on first need instead of showing empty boxes.

## Decision reasons

- Color: the existing warm graphite or paper palette with one ochre accent; the accent marks the primary action, the active mode and the selection, nothing else.
- Control borders use a separate tone with at least 3:1 contrast against every surface; structural rules stay quieter because they carry no state.
- Layout: the same navbar and location bar in both modes, so Back/Forward/Up and the address never move when the mode changes.
- Analyze storage summary below the list: the owner asked for the list and map to start at the top; the folder name, size and share take one 42 px line instead of a 210 px header.
- Warnings in the status line: "Display limit reached" opens Scan options and "N Dust warnings" opens the details, so they stay visible without a stack of warning rows.
- ".." rows: the owner asked for the same way up in both lists. The analyzer shows none at the scan root, because the folder above was never scanned and a single click should not start a large scan (owner's choice).
- Command bar: frameless text commands in groups (create, clipboard, item, location) keep nine actions on one 38 px row without a wall of boxes.
- Typography: Segoe UI is the host face Windows users already read; 14 px body, 15 to 17 px section, breadcrumb and summary headings, 22 px for the selected entry's size.
- Spacing: 16 px panel margins and 6 px vertical item spacing; at 1600 x 900 the first list row is at y 148 (y 441 before the overhaul).
- Cards: none; the content is lists and one storage map.
- Icons: navigation arrows are drawn in code like the folder and file glyphs, so no icon font ships and every glyph follows the theme colors.

## Live file-manager mode

A clear two-mode switch separates a live folder listing from a cached storage
measurement. The left rail is a compact list of real places and drive letters;
no storage capacity is invented. The shared location bar and a grouped command
bar expose core file actions. A virtualized table has a restrained selection
marker and fixed type/size/modified columns; smaller windows hide optional
columns instead of overflowing. The list starts with the same ".." row as
Analyze storage, except at a drive root; it takes the cursor but never the
selection, so select-all, the clipboard and recycle cannot reach the parent
folder. The visible-row filter and sort are cached. The
file clipboard and selection count are stated in the bottom bar. Native
operations retain Windows progress/error dialogs; a named confirmation precedes
recycle and file opening. New folders, rename and properties use modal dialogs,
and commands behind an open dialog are disabled. Read-only analysis stays
isolated, with a stale-result warning after a manager mutation. Native Windows
shell APIs, no command interpreter, no silent overwrite, no permanent-delete
fallback.

**Delivery gate:** check empty, loaded, selected, filtered-empty, options, dark/light and narrow widths; verify actual Dust fixture accounting, keyboard interaction, no fake totals and no overlapping/out-of-bounds geometry. A headless egui preview is real draw data but not a physical Windows runtime test. The antislop core with its UI, human, layout and copywriting skills was applied during the 0.4 layout overhaul. Upstream license remains intact.
