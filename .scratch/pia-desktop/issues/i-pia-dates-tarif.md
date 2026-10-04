# i-pia-dates-tarif: Period/date helpers and tariff tables with folder override

**What to build:** The app can turn a date range into Woche/Monat/Quartal/Jahr periods with the web app's German labels, format amounts as `1.234,56 €`, convert Excel serial dates, and price a Leistungscode on a given date. Tariff tables load from `PIA_TARIF_DIR`, else the settings' tariff folder, else the two tables shipped inside the binary. Lookups distinguish "no tariff period for this date" from "code not in table", and leading zeros in Geb.Nr. are significant.

**Plan:** `.scratch/plans/PIA_DASHBOARD_DESKTOP_MIGRATION_PLAN.md` — Approach → Step 2; Global decisions (Dates, Money, Env/path precedence)

**Blocked by:** i-pia-skeleton

**Status:** done

**Breakdown:** approved by the user on 2026-10-04 (9-ticket PIA breakdown in the plan's Ticket breakdown section).

- [x] Unit tests cover euro formatting, KW label, month period building, Excel serial conversion
- [x] Unit tests cover CSV parsing (leading-zero keys, German decimals, joined description), filename → period, embedded fallback, folder override, empty-folder fallback
- [x] Looking up P0114 on 2026-02-19 against the embedded tables finds a tariff
- [x] German error texts match the web app
