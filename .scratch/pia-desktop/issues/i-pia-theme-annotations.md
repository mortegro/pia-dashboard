# i-pia-theme-annotations: Dark-mode readability and annotation mode

**What to build:** The app is readable under macOS dark appearance, including row tints and chart colors. In debug builds the user can toggle annotation mode with ⌘⇧A, click any dashboard element and leave a note. The note is stored with the element id, its view scope, and context: view, period, selection count, file status.

**Plan:** `.scratch/plans/PIA_DASHBOARD_DESKTOP_MIGRATION_PLAN.md` — Approach → Steps 8–9

**Blocked by:** i-pia-workspace-overview, i-pia-detail-table, i-pia-chart

**Status:** done

**Breakdown:** approved by the user on 2026-10-04 (9-ticket PIA breakdown in the plan's Ticket breakdown section).

- [x] Manual: dark appearance shows readable tints and chart colors (opacities adjusted if not) — screenshots: red/yellow row tints and chart colors are readable in dark and light mode; opacities unchanged
- [x] Manual: ⌘⇧A, click the total stat card, add a note → stored with scope Workspace/Overview and the element id — UI test `cmd_shift_a_files_a_note_on_the_total_card` (binding mutation-checked)
