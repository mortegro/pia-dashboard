# i-pia-skill-readme: Record chart-library survey in rust-gpui skill and document the desktop app

**What to build:** Future gpui work knows which chart route to take and why. The rust-gpui skill names gpui-component's chart module as the choice and lists the rejected crates (`gpui-charts`, `gpui-d3rs`, `gpui-px`, upstream `gpui`) with the type-incompatibility reason. The UI-library notes gain the BarChart/AreaChart builder shapes and the Excel-like DataTable recipe, citing this app as a second example. The repo README gets a "Desktop app (gpui)" section with run/test commands and the `PIA_CONFIG_DIR` / `PIA_TARIF_DIR` overrides.

**Plan:** `.scratch/plans/PIA_DASHBOARD_DESKTOP_MIGRATION_PLAN.md` — Approach → Step 10; Explicitly not adding

**Blocked by:** None (can start immediately)

**Status:** done

**Breakdown:** approved by the user on 2026-10-04 (9-ticket PIA breakdown in the plan's Ticket breakdown section).

- [x] The skill's setup notes contain a Charts subsection (≤ 8 lines) naming the rejected crates and the reason
- [x] The skill's UI-library notes contain the chart builder signatures and the DataTable cell-selection/CSV recipe
- [x] The README has a desktop section; existing web sections are unchanged
- [ ] writing-for-agents skill consulted before editing skill files — not evidenced; the skill edits were reviewed by the orchestrator
