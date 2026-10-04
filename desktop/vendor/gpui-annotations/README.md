# gpui-annotations

Annotation mode for gpui-kit apps. A human points at the running UI and writes
what should change; a coding agent picks the note up from a folder, works on
it, and answers with a status the app shows live.

```text
⌥⌘A ─▶ hover highlights, click picks ─▶ type wish, Enter ─▶ .annotations/<id>.json  (open)
                                                                   │
              panel shows status live ◀── agent: working-on ─▶ implemented | rejected (+ note)
```

## What a note records

Each note is one pretty-printed JSON file in the inbox:

| field                  | content                                                                 |
| ---------------------- | ----------------------------------------------------------------------- |
| `comment`              | the human's wish, verbatim                                              |
| `status`               | `open`, `working-on`, `implemented`, `rejected`                         |
| `target.ref`           | the one `file:line:column` to open first (in-project element, else innermost scope) |
| `target.scopes`        | named app regions around the element, outermost first, each with its declaring call site |
| `target.source`        | where the picked element was built; `in_project: false` = component library |
| `target.element_path`  | element ids (`.id("…")`) from window root to the element                |
| `context`              | what the app reported about the screen (selection, date, …)             |
| `resolution`, `history`| the agent's closing note and every status change with who and when     |

The inbox also gets a `README.md` (the agent protocol, from
[`src/protocol.md`](src/protocol.md)) and a `.gitignore` that ignores the folder.

## Adding it to an app

1. Depend on it:

   ```toml
   gpui-annotations = { path = "crates/gpui-annotations" }
   ```

2. Initialize after `gpui_kit::init` (it takes over GPUI's inspector slot,
   replacing gpui-component's style inspector):

   ```rust
   gpui_kit::init(cx);
   gpui_annotations::init(
       gpui_annotations::AnnotationConfig::new("My App", env!("CARGO_MANIFEST_DIR")),
       cx,
   );
   ```

   Notes go to `<project_root>/.annotations/`, or `$GPUI_ANNOTATIONS_DIR`, or a
   `Store` passed with `AnnotationConfig::store`.

3. Name the regions an agent should edit. Library elements (buttons, lists,
   inputs) report the library's file; a scope names the app component around
   them:

   ```rust
   use gpui_annotations::AnnotateExt as _;

   v_flex()
       .id("department-panel")
       .child(header)
       .child(members.annotation_scope("DepartmentPanel/Members"))
       .annotation_scope("DepartmentPanel") // last call in the chain
   ```

   One scope per view root plus a few big, visually distinct sections is
   enough. Avoid scopes in per-row closures.

4. Optionally tell notes what the window shows:

   ```rust
   gpui_annotations::set_context_provider(window, cx, |_, cx| {
       BTreeMap::from([("selection".into(), "Department \"Sales\"".into())])
   });
   ```

5. Optionally offer the toggle in UI, guarded by availability:

   ```rust
   .when(gpui_annotations::is_available(), |this| {
       this.child(Button::new("annotate").on_click(|_, window, cx| {
           window.dispatch_action(Box::new(gpui_annotations::ToggleAnnotationMode), cx)
       }))
   })
   ```

## Availability

Annotation mode rides on GPUI's element inspector, compiled into debug builds
and into release builds with this crate's `inspector` feature. Without it
`is_available()` is `false`, the toggle does nothing, and scopes cost one
branch per frame.

## While picking

GPUI picks the topmost element under the pointer, and gpui-kit mounts
full-window layers (dialogs, sheets, toasts) above the app. The outermost
scope therefore lifts the app above those layers until picking stops; scoped
content inside a layer, such as a dialog body, lifts too and stays on top.
Scroll while hovering to pick a parent element.

## Agent side

```text
gpui-annotations [--dir DIR] list [--status open|working-on|implemented|rejected|active|all] [--json]
gpui-annotations [--dir DIR] show <id> [--json]
gpui-annotations [--dir DIR] set <id> <status> [--note TEXT] [--by NAME]
```

From the app's project root: `cargo run -q -p gpui-annotations -- list`.
`implemented` and `rejected` require `--note`. Agents without the CLI can edit
the JSON directly; the inbox `README.md` says how.
