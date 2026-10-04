# i-pia-chart: Verlauf tab with totals bar chart and per-employee series

**What to build:** In the Verlauf tab the user sees, for Monat/Quartal/Jahr, a bar chart of total Vergütung per sub-period with € labels and hover tooltips. Below it is a multi-series area chart with one colored series per selected employee, plus a legend. Under Woche a German hint says the view is unavailable, and an all-zero period shows the no-data hint. Deselecting an employee removes their series.

**Plan:** `.scratch/plans/PIA_DASHBOARD_DESKTOP_MIGRATION_PLAN.md` — Approach → Step 7; Assumptions & contingencies (chart fallback)

**Blocked by:** i-pia-workspace-overview

**Status:** ready-for-human

**Breakdown:** approved by the user on 2026-10-04 (9-ticket PIA breakdown in the plan's Ticket breakdown section).

- [x] UI test: Woche shows the unavailable hint; after switching to Monat the totals chart and legend render and the hint is gone — superseded: Woche now shows daily bars like the web app (commit a410c18); `chart_tab_renders_for_week_and_month` covers Woche + Monat
- [ ] Manual: real export under Monat shows per-KW bars with tooltips and one series per selected employee — real-export screenshot under Monat shows per-KW bars and one series per employee; tooltips not hovered
