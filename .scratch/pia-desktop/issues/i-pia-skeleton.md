# i-pia-skeleton: Desktop crate skeleton with empty window and UI test harness

**What to build:** A new native desktop app lives next to the untouched web app. Launching it opens a window titled "PIA Dashboard" that shows the app title and the empty-state hint. Settings load from the per-user config dir, overridable via `PIA_CONFIG_DIR`, and a missing file never fails. The keyboard shortcuts for open, filters, export, tab switching and period navigation are bound in the workspace context. The macOS appearance drives light/dark theme. A headless UI test harness opens the workspace with isolated config and tariff env vars.

**Plan:** `.scratch/plans/PIA_DASHBOARD_DESKTOP_MIGRATION_PLAN.md` — Approach → Step 1; Global decisions; Explicitly not adding

**Blocked by:** None (can start immediately)

**Status:** done

**Breakdown:** approved by the user on 2026-10-04 (9-ticket PIA breakdown in the plan's Ticket breakdown section).

- [x] `cargo check --all-targets` is clean in the desktop crate
- [x] `cargo run` opens "PIA Dashboard" showing "Lade eine konsolidierte Leistungen-Tabelle, um das Dashboard zu befüllen."
- [x] A settings round-trip unit test (tarif dir through a temp config dir) passes
- [x] UI test `window_opens_with_empty_state` passes; web app files unchanged
