# i-pia-dashboard-model: Dashboard state and queries (overview, detail, P* summary, chart bars, tariff status)

**What to build:** With entries loaded, the app can answer every question the web dashboard renders as plain data. That covers employee selection, granularity switching that keeps the current date anchored, and clamped prev/next period navigation. It also covers the per-employee overview for the current period, filtered/searched/sorted detail rows with tariff-miss flags, the P* Leistungen summary, sub-period chart bars (none for Woche), and the all-entries tariff status lists.

**Plan:** `.scratch/plans/PIA_DASHBOARD_DESKTOP_MIGRATION_PLAN.md` — Approach → Step 4

**Blocked by:** i-pia-dates-tarif, i-pia-import

**Status:** done

**Breakdown:** approved by the user on 2026-10-04 (9-ticket PIA breakdown in the plan's Ticket breakdown section).

- [x] Unit tests with a small two-employee fixture cover overview counts/amounts, granularity anchor, search for an unmatched code (amount 0, code-missing flag), sort toggle, P* grouping, chart bars None for Woche / one per week for Monat, unmatched code list
- [x] Amount = price × Menge with price 0 on either kind of tariff miss
