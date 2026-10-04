# i-pia-detail-table: Detailtabelle with Excel-like table, filters, P* summary and CSV export

**What to build:** In the Detailtabelle tab the user scrolls all rows of the current period in a virtualized table. They can select individual cells, resize columns and sort by header click. Rows without a tariff period are tinted red, rows with an unknown code yellow, and the Leistung cell tooltip explains which. Amount-from/to and search inputs filter rows. A summary line shows count and total, and a P* Leistungen summary table has a Gesamt row. ⌘E or the export button writes an Excel-friendly `;`-CSV with BOM.

**Plan:** `.scratch/plans/PIA_DASHBOARD_DESKTOP_MIGRATION_PLAN.md` — Approach → Step 6; Verification 6

**Blocked by:** i-pia-workspace-overview

**Status:** ready-for-human

**Breakdown:** approved by the user on 2026-10-04 (9-ticket PIA breakdown in the plan's Ticket breakdown section).

- [x] Unit test for CSV text (BOM, CRLF, quoting of `;`)
- [x] UI test: searching an unmatched code narrows the summary to its rows and shows the empty P* summary
- [ ] Manual: 1000+ rows scroll smoothly, second click on Vergütung sorts descending, exported CSV opens in Excel with the expected header and row count — screenshots with the real export show the layout and tints; scrolling, sorting and opening the CSV in Excel not yet tried by hand
