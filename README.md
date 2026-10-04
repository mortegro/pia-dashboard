# PIA Dashboard

Dashboard for reviewing PIA Leistungen (services) per Mitarbeiter, loaded from
an `.xls`/`.xlsx`/`.xml` export and matched against the Vergütungstabellen in
[`pia-verträge/`](pia-verträge).

## Structure

- `index.html`, `css/style.css`, `js/app.js` — the frontend.
- `main.ts` — Deno server: serves the static files and exposes
  `/api/tarif-periods`, which reads the dated
  `PIA-Leistungen-Preise-<start>-<end>.csv` files in `pia-verträge/`.
- `pia-verträge/` — source contract documents (PDF/docx) and the CSV price
  tables the app parses; a new rate period only needs a new CSV named
  `PIA-Leistungen-Preise-YYYYMMDD-YYYYMMDD.csv` dropped in this folder.
- `vendor/` — third-party libraries (Bootstrap, SheetJS), vendored as-is.
- `dist/` — build output for desktop packages (git-ignored).

## Development

```sh
deno task dev
```

Serves the app at the address printed by Deno; open it in a browser.

```sh
deno task fmt   # format main.ts and js/app.js
deno task lint  # lint main.ts and js/app.js
```

## Desktop packaging

```sh
deno task desktop:mac        # dist/macos/PIA-Dashboard.app
deno task desktop:mac:dmg    # dist/macos/PIA-Dashboard.dmg
deno task desktop:windows    # dist/windows/PIA-Dashboard.msi
deno task desktop:all        # all targets
```

## Desktop app (gpui)

`desktop/` holds a native gpui-kit port of the dashboard. The web app above is unchanged and keeps working.

```sh
cd desktop
cargo run                   # opens "PIA Dashboard"
cargo test                  # model unit tests + UI tests
scripts/bundle-macos.sh     # release build → target/bundle/PIA Dashboard.app
```

The app icon's source is `desktop/assets/app-icon.svg`. `scripts/make-icon.sh` (needs `rsvg-convert` from `librsvg`) renders it into the committed `AppIcon.icns`, which the `.app` bundle uses, and `app-icon.png`, which a bare `cargo run` sets as its Dock icon. Re-run the script after editing the SVG.

Windows builds come from GitHub Actions (`.github/workflows/windows.yml`, runs on pushes to `main` touching `desktop/`, on `v*` tags, or manually via "Run workflow"): download `pia-dashboard-windows-x64` from the run's artifacts. GPUI compiles its Windows shaders with `fxc.exe` from the Windows SDK, so the build needs a Windows host and cannot be cross-compiled from macOS.

`desktop/vendor/gpui-annotations` is a copy of `gpui-local/crates/gpui-annotations`, vendored so CI builds without that checkout. After changing the crate there, copy it over again.

Load an export with ⌘O or by dropping the file onto the window. `.xls`, `.xlsx`, `.xlsm`, `.xlsb` and `.ods` are read; the SpreadsheetML 2003 `.xml` format is not supported in the desktop app.

The header holds the Zeitraum switcher: W/M/Q/J (Woche, Monat, Quartal, Jahr; default Monat) and the arrows around the current period. The loaded file name shows in the tooltip of the ⓘ button next to the title.

The Übersicht shows the period's Vergütung as a headline sum, the Verlauf chart for the current period and one compact panel per Mitarbeiter (four per row) with Leistungen, Vergütung and a share bar.

Shortcuts: ⌘1/⌘2 switch between Übersicht and Detailtabelle; ⌘[ / ⌘] step to the previous/next period; ⌘⇧F shows or hides the Mitarbeiter panel; ⌘E exports the Detailtabelle as CSV; ⌘, opens the Einstellungen. Debug builds add annotation mode (⌘⇧A or ⌥⌘A): click an element and leave a note for the coding agent; notes land in `desktop/.annotations/`.

Vergütungstabellen: the Einstellungen dialog (⌘, or the gear button) lists every table version — the ones embedded from `pia-verträge/` at build time plus the ones in the tariff folder — with a switch to activate or deactivate each. „Tabelle importieren …“ (or dropping files onto the dialog) copies `PIA-Leistungen-Preise-YYYYMMDD-YYYYMMDD.csv` files into the tariff folder; a folder file with the same name as an embedded table replaces it. Each Leistung is priced with the active table covering its date (the latest-starting one if several overlap). If no active table covers the date, the active table with the latest start is used and the Übersicht shows a Fallback hint; with no active table at all the Vergütung is 0 €. Deactivated versions are stored as `disabled_tarife` in `settings.toml`.

Environment variables:

- `PIA_CONFIG_DIR` — folder holding `settings.toml`. Default: `<system config dir>/pia-dashboard`.
- `PIA_TARIF_DIR` — tariff folder that imports go to and that is read next to the embedded tables. Precedence: `PIA_TARIF_DIR`, then `tarif_dir` in `settings.toml`, then `<PIA_CONFIG_DIR>/tarife`. Resolved once at startup.
