# Annotation inbox

A human pointed at something in the running app (annotation mode, ⌥⌘A), and
wrote what they want changed. Each `*.json` file in this folder is one such
note. You, the agent, implement it or refuse it — and **say so in the file**:
the app shows every note's status live, so a note left `open` is a human still
waiting.

## Statuses

| status        | set by | meaning                                              |
| ------------- | ------ | ---------------------------------------------------- |
| `open`        | human  | new, nobody has picked it up (or the human reopened it) |
| `working-on`  | agent  | you started on it                                    |
| `implemented` | agent  | done; the note says what changed (required)          |
| `rejected`    | agent  | not done; the note says why (required)               |

## Working a note

1. Read the open notes: `cargo run -q -p gpui-annotations -- list` (from the
   project root; `--json` for machine output, `--status all` for everything).
2. Claim one: `cargo run -q -p gpui-annotations -- set <id> working-on`.
3. Find the code. `target.ref` is the one `file:line:column` to open first.
   `target.scopes` is the chain of named app regions that contained the
   element, outermost first, each with the file and line declaring it.
   `target.source` is where the element itself was built; `in_project: false`
   means it came from a component library — edit the call site named by the
   innermost scope, not the library. `target.element_path` lists the
   element ids (`.id("…")`) from the window root down: grep for them.
   `context` holds what the app was showing (open record, date, …).
4. Do only what `comment` asks.
5. Close it, in the language of the comment:
   `cargo run -q -p gpui-annotations -- set <id> implemented --note "Header now uses 16px."`
   `cargo run -q -p gpui-annotations -- set <id> rejected --note "Conflicts with the dark theme tokens."`

Without the CLI, edit the JSON directly: set `status`, set `resolution` (for
`implemented`/`rejected`), bump `updated_at`, and append
`{"status", "at", "by", "note"}` to `history`. Keep the file valid JSON; the
app lists unparsable files as errors.

`GPUI_ANNOTATIONS_DIR` overrides this folder's location for app and CLI.
This folder ignores itself in git (`.gitignore`); delete that file to commit
notes.
