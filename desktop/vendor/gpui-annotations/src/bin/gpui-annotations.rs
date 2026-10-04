//! Agent-side CLI over the annotation inbox.
//!
//! ```text
//! gpui-annotations [--dir DIR] list [--status open|working-on|implemented|rejected|active|all] [--json]
//! gpui-annotations [--dir DIR] show <id> [--json]
//! gpui-annotations [--dir DIR] set <id> <status> [--note TEXT] [--by NAME]
//! ```
//!
//! The inbox is `--dir`, else `$GPUI_ANNOTATIONS_DIR`, else `./.annotations`.
//! `list` defaults to `active` (open + working-on). Exit code 1 on any error.

use std::path::PathBuf;
use std::process::ExitCode;

use gpui_annotations::store::{DEFAULT_DIR_NAME, DIR_ENV, Status, Store};

const USAGE: &str = "\
usage:
  gpui-annotations [--dir DIR] list [--status open|working-on|implemented|rejected|active|all] [--json]
  gpui-annotations [--dir DIR] show <id> [--json]
  gpui-annotations [--dir DIR] set <id> <open|working-on|implemented|rejected> [--note TEXT] [--by NAME]

implemented and rejected need --note: what changed, or why not.
The inbox is --dir, else $GPUI_ANNOTATIONS_DIR, else ./.annotations.";

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(output) => {
            print!("{output}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("gpui-annotations: {message}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Default)]
struct Args {
    positional: Vec<String>,
    dir: Option<PathBuf>,
    status: Option<String>,
    note: Option<String>,
    by: Option<String>,
    json: bool,
}

fn parse(raw: Vec<String>) -> Result<Args, String> {
    let mut args = Args::default();
    let mut raw = raw.into_iter();
    while let Some(arg) = raw.next() {
        let mut value = |flag: &str| raw.next().ok_or_else(|| format!("{flag} needs a value"));
        match arg.as_str() {
            "--dir" => args.dir = Some(value("--dir")?.into()),
            "--status" => args.status = Some(value("--status")?),
            "--note" => args.note = Some(value("--note")?),
            "--by" => args.by = Some(value("--by")?),
            "--json" => args.json = true,
            "-h" | "--help" => return Err(USAGE.into()),
            flag if flag.starts_with("--") => return Err(format!("unknown flag {flag}\n{USAGE}")),
            _ => args.positional.push(arg),
        }
    }
    Ok(args)
}

fn run(raw: Vec<String>) -> Result<String, String> {
    let args = parse(raw)?;
    let store = Store::new(args.dir.clone().unwrap_or_else(|| {
        std::env::var_os(DIR_ENV)
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_DIR_NAME))
    }));
    let positional = args
        .positional
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    match positional.as_slice() {
        ["list"] => list(&store, &args),
        ["show", id] => {
            let annotation = store.get(id).map_err(|err| err.to_string())?;
            Ok(if args.json {
                format!("{}\n", to_json(&annotation))
            } else {
                annotation.to_markdown()
            })
        }
        ["set", id, status] => {
            let status = status.parse::<Status>()?;
            let by = args.by.as_deref().unwrap_or("agent");
            let annotation = store
                .set_status(id, status, args.note.as_deref(), by)
                .map_err(|err| err.to_string())?;
            Ok(format!("{} → {}\n", annotation.id, annotation.status))
        }
        _ => Err(USAGE.into()),
    }
}

fn list(store: &Store, args: &Args) -> Result<String, String> {
    let filter = args.status.as_deref().unwrap_or("active");
    let keep: Box<dyn Fn(Status) -> bool> = match filter {
        "all" => Box::new(|_| true),
        "active" => Box::new(|status: Status| !status.is_closed()),
        status => {
            let wanted = status.parse::<Status>()?;
            Box::new(move |status| status == wanted)
        }
    };
    let listing = store.list().map_err(|err| err.to_string())?;
    for invalid in &listing.invalid {
        eprintln!("gpui-annotations: skipped {invalid}");
    }
    let annotations = listing
        .annotations
        .into_iter()
        .filter(|annotation| keep(annotation.status))
        .collect::<Vec<_>>();
    if args.json {
        return Ok(annotations
            .iter()
            .map(|annotation| format!("{}\n", to_json(annotation)))
            .collect());
    }
    if annotations.is_empty() {
        let which = if filter == "all" {
            String::new()
        } else {
            format!("{filter} ")
        };
        return Ok(format!(
            "No {which}annotations in {}.\n",
            store.dir().display()
        ));
    }
    Ok(annotations
        .iter()
        .map(|annotation| annotation.to_markdown())
        .collect::<Vec<_>>()
        .join("\n"))
}

/// One compact line per annotation, so `--json` output is JSON Lines.
fn to_json(annotation: &gpui_annotations::Annotation) -> String {
    serde_json::to_string(annotation).expect("annotations serialize to JSON")
}
