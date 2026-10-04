# i-pia-workspace-overview: Load a file and see the Übersicht with filters

**What to build:** A user opens or drag-drops an export and sees the header status "<file> · N Leistungen", the three view tabs, and the Zeitraum & Mitarbeiter filter column. The column has Woche/Monat/Quartal/Jahr, prev/next period, and Alle/Keine plus a checkbox per employee. The Übersicht shows tariff error/warning banners, the four stat cards and the per-employee table with bars and a Gesamt row, matching the web app for the same file and period. Read errors show a German notification and keep previously loaded data.

**Plan:** `.scratch/plans/PIA_DASHBOARD_DESKTOP_MIGRATION_PLAN.md` — Approach → Step 5; Verification 3–5

**Blocked by:** i-pia-dashboard-model

**Status:** ready-for-human

**Breakdown:** approved by the user on 2026-10-04 (9-ticket PIA breakdown in the plan's Ticket breakdown section).

- [x] UI tests: loading shows overview + filters with correct status and counts; deselecting an employee updates count and active-employee stat; month switch and ⌘[ change the period label
- [ ] Manual: real export via ⌘O and via drag-drop; numbers equal the web app for the same period — the numbers match the web app on the real export (throwaway parity run: KW 40, September, August, 2026); not yet clicked through the ⌘O dialog or a real Finder drag
- [x] Non-Excel file → notification, status cleared, old data kept — UI test `dropping_a_non_excel_file_keeps_data_and_notifies`
- [x] Detail/Chart tabs left as isolated arms so the next two tickets don't collide
