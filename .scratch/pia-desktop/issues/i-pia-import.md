# i-pia-import: Read Leistungen export workbooks (.xls/.xlsx/.ods)

**What to build:** Given an exported Leistungen workbook, the app gets the list of entries (date, employee, Leistung, Menge) with the same skip rules as the web app. It finds the header row anywhere, skips patient/sum/blank rows, accepts serial, datetime and `dd.mm.yy[yy]` dates, and defaults Menge to 1. Unreadable files, missing sheets, unknown layouts and empty results give the web app's German error messages. SpreadsheetML `.xml` is out of scope.

**Plan:** `.scratch/plans/PIA_DASHBOARD_DESKTOP_MIGRATION_PLAN.md` — Approach → Step 3

**Blocked by:** i-pia-skeleton

**Status:** done

**Breakdown:** approved by the user on 2026-10-04 (9-ticket PIA breakdown in the plan's Ticket breakdown section).

- [x] In-memory sheet tests: realistic layout yields exactly the 2 data entries with correct dates and Menge; missing header → unknown-format error; nonexistent path → open error
- [x] A throwaway dump against the real export reports > 1000 entries; the dump and its output are deleted and never committed (patient names)
