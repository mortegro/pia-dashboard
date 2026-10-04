//! The on-disk inbox: one pretty-printed JSON file per annotation in a plain
//! folder, so a human's app, an agent's CLI calls and an agent editing files
//! by hand all share one source of truth. Nothing here depends on GPUI.
//!
//! ```text
//! <dir>/README.md        protocol for agents (written on first use)
//! <dir>/.gitignore       `*` — notes are working state, not history
//! <dir>/<id>.json        one annotation
//! ```
//!
//! Every write goes through a temp file and a rename, so a reader polling the
//! folder never sees half a note.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::panic::Location;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use chrono::{DateTime, FixedOffset, Local};
use serde::{Deserialize, Serialize};

/// Overrides the inbox folder for the app and the CLI alike.
pub const DIR_ENV: &str = "GPUI_ANNOTATIONS_DIR";
/// Folder name used under the project root when [`DIR_ENV`] is unset.
pub const DEFAULT_DIR_NAME: &str = ".annotations";

const PROTOCOL: &str = include_str!("protocol.md");

/// Where an annotation stands. The human creates notes `open`; the agent moves
/// them to `working-on` when it starts and closes them `implemented` or
/// `rejected`, each with a note saying what changed or why not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Open,
    WorkingOn,
    Implemented,
    Rejected,
}

impl Status {
    pub const ALL: [Status; 4] = [
        Status::Open,
        Status::WorkingOn,
        Status::Implemented,
        Status::Rejected,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Status::Open => "open",
            Status::WorkingOn => "working-on",
            Status::Implemented => "implemented",
            Status::Rejected => "rejected",
        }
    }

    /// `implemented` and `rejected` end the conversation with the human, so
    /// they must say what was done or why not.
    pub fn requires_note(self) -> bool {
        matches!(self, Status::Implemented | Status::Rejected)
    }

    pub fn is_closed(self) -> bool {
        self.requires_note()
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Status {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Status::ALL
            .into_iter()
            .find(|status| status.as_str() == s || status.as_str().replace('-', "_") == s)
            .ok_or_else(|| {
                format!("unknown status `{s}` (expected open, working-on, implemented or rejected)")
            })
    }
}

/// A `file:line:column` in the app's source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceLocation {
    /// Relative to the project root when `in_project`, absolute otherwise.
    pub file: String,
    pub line: u32,
    pub column: u32,
    /// `false` for code in dependencies (e.g. a component library's own
    /// `div()`), which an agent should not edit: look at the scopes instead.
    pub in_project: bool,
}

impl SourceLocation {
    /// Classifies a `#[track_caller]` location. Cargo hands rustc paths
    /// relative to the workspace root for workspace members and absolute
    /// paths for registry/git dependencies, so a relative path is project
    /// code and an absolute one is project code only below `project_root`.
    pub fn from_location(location: &Location<'_>, project_root: &Path) -> Self {
        let path = Path::new(location.file());
        let (file, in_project) = if path.is_relative() {
            (location.file().to_string(), true)
        } else if let Ok(relative) = path.strip_prefix(project_root) {
            (relative.to_string_lossy().into_owned(), true)
        } else {
            (location.file().to_string(), false)
        };
        Self {
            file,
            line: location.line(),
            column: location.column(),
            in_project,
        }
    }
}

impl fmt::Display for SourceLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.file, self.line, self.column)
    }
}

/// A named region of the app (`.annotation_scope("DepartmentPanel")`) that
/// contained the picked element, with where that scope is declared.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeFrame {
    pub name: String,
    pub source: SourceLocation,
}

/// What on screen the note is about.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    /// The one `file:line:column` to open first: the element's own source when
    /// it is project code, else the innermost scope's. `None` only when the
    /// element came from a dependency and no scope enclosed it.
    #[serde(rename = "ref")]
    pub reference: Option<String>,
    /// Where the picked element was constructed (`div()` call site).
    pub source: Option<SourceLocation>,
    /// Enclosing annotation scopes, outermost first.
    #[serde(default)]
    pub scopes: Vec<ScopeFrame>,
    /// Element ids from the window root down to the picked element (e.g.
    /// `workspace`, `status-bar`) — greppable `.id("…")` strings.
    #[serde(default)]
    pub element_path: Vec<String>,
}

impl Target {
    pub fn new(
        source: Option<SourceLocation>,
        scopes: Vec<ScopeFrame>,
        element_path: Vec<String>,
    ) -> Self {
        let reference = source
            .as_ref()
            .filter(|source| source.in_project)
            .or_else(|| {
                scopes
                    .iter()
                    .rev()
                    .map(|scope| &scope.source)
                    .find(|source| source.in_project)
            })
            .map(ToString::to_string);
        Self {
            reference,
            source,
            scopes,
            element_path,
        }
    }

    /// `Workspace › DepartmentPanel › DepartmentPanel/Members`.
    pub fn scope_chain(&self) -> String {
        self.scopes
            .iter()
            .map(|scope| scope.name.as_str())
            .collect::<Vec<_>>()
            .join(" › ")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub status: Status,
    pub at: DateTime<FixedOffset>,
    /// `human` for the app, the agent's name (default `agent`) for the CLI.
    pub by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Annotation {
    pub id: String,
    pub status: Status,
    /// The human's words: what should change.
    pub comment: String,
    /// Which app the note was made in (several apps may share one agent).
    pub app: String,
    pub created_at: DateTime<FixedOffset>,
    pub updated_at: DateTime<FixedOffset>,
    pub target: Target,
    /// App-supplied facts about the screen at the time, e.g. the open record.
    #[serde(default)]
    pub context: BTreeMap<String, String>,
    /// The agent's answer from the latest `implemented`/`rejected`.
    #[serde(default)]
    pub resolution: Option<String>,
    #[serde(default)]
    pub history: Vec<HistoryEntry>,
}

impl Annotation {
    /// The listing format the CLI prints, one section per note.
    pub fn to_markdown(&self) -> String {
        use fmt::Write as _;
        let mut out = String::new();
        let _ = writeln!(out, "## {} · {}", self.id, self.status);
        let _ = writeln!(out);
        let _ = writeln!(out, "- **Comment:** {}", self.comment.replace('\n', "\n  "));
        let target = self
            .target
            .reference
            .as_deref()
            .unwrap_or("(none, see scopes)");
        let _ = writeln!(out, "- **Target:** `{target}`");
        if !self.target.scopes.is_empty() {
            let chain = self
                .target
                .scopes
                .iter()
                .map(|scope| format!("{} (`{}`)", scope.name, scope.source))
                .collect::<Vec<_>>()
                .join(" › ");
            let _ = writeln!(out, "- **Scopes:** {chain}");
        }
        if let Some(source) = &self.target.source {
            let origin = if source.in_project {
                ""
            } else {
                " (dependency)"
            };
            let _ = writeln!(out, "- **Element:** `{source}`{origin}");
        }
        if !self.target.element_path.is_empty() {
            let _ = writeln!(
                out,
                "- **Element path:** {}",
                self.target
                    .element_path
                    .iter()
                    .map(|segment| format!("`{segment}`"))
                    .collect::<Vec<_>>()
                    .join(" › ")
            );
        }
        for (key, value) in &self.context {
            let _ = writeln!(out, "- **{key}:** {value}");
        }
        let _ = writeln!(
            out,
            "- **App:** {} · created {}",
            self.app,
            self.created_at.to_rfc3339()
        );
        if let Some(resolution) = &self.resolution {
            let _ = writeln!(out, "- **Resolution:** {resolution}");
        }
        out
    }
}

/// What the app hands the store to create a note.
#[derive(Clone, Debug)]
pub struct NewAnnotation {
    pub app: String,
    pub comment: String,
    pub target: Target,
    pub context: BTreeMap<String, String>,
}

#[derive(Debug)]
pub enum StoreError {
    Io(PathBuf, io::Error),
    Parse(PathBuf, serde_json::Error),
    NotFound(String),
    NoteRequired(Status),
    EmptyComment,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Io(path, err) => write!(f, "{}: {err}", path.display()),
            StoreError::Parse(path, err) => {
                write!(f, "{}: invalid annotation: {err}", path.display())
            }
            StoreError::NotFound(id) => write!(f, "no annotation `{id}`"),
            StoreError::NoteRequired(status) => {
                write!(
                    f,
                    "status `{status}` needs a note saying what was done or why not"
                )
            }
            StoreError::EmptyComment => write!(f, "an annotation needs a comment"),
        }
    }
}

impl std::error::Error for StoreError {}

/// Every readable note plus every file that failed to parse, so one
/// hand-edited file cannot hide the rest of the inbox.
#[derive(Debug, Default)]
pub struct Listing {
    /// Oldest first (ids sort chronologically).
    pub annotations: Vec<Annotation>,
    pub invalid: Vec<StoreError>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// `$GPUI_ANNOTATIONS_DIR` if set, else `<project_root>/.annotations`.
    pub fn for_project(project_root: &Path) -> Self {
        match std::env::var_os(DIR_ENV) {
            Some(dir) if !dir.is_empty() => Self::new(dir),
            _ => Self::new(project_root.join(DEFAULT_DIR_NAME)),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path_of(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    pub fn create(&self, new: NewAnnotation) -> Result<Annotation, StoreError> {
        let comment = new.comment.trim().to_string();
        if comment.is_empty() {
            return Err(StoreError::EmptyComment);
        }
        self.ensure_dir()?;
        let now = now();
        let mut id = new_id(now);
        while self.path_of(&id).exists() {
            id = new_id(now);
        }
        let annotation = Annotation {
            id,
            status: Status::Open,
            comment,
            app: new.app,
            created_at: now,
            updated_at: now,
            target: new.target,
            context: new.context,
            resolution: None,
            history: vec![HistoryEntry {
                status: Status::Open,
                at: now,
                by: "human".into(),
                note: None,
            }],
        };
        self.write(&annotation)?;
        Ok(annotation)
    }

    pub fn list(&self) -> Result<Listing, StoreError> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Listing::default()),
            Err(err) => return Err(StoreError::Io(self.dir.clone(), err)),
        };
        let mut paths = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension().is_some_and(|ext| ext == "json")
                    && !path
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with('.'))
            })
            .collect::<Vec<_>>();
        paths.sort();
        let mut listing = Listing::default();
        for path in paths {
            match read_annotation(&path) {
                Ok(annotation) => listing.annotations.push(annotation),
                Err(err) => listing.invalid.push(err),
            }
        }
        Ok(listing)
    }

    pub fn get(&self, id: &str) -> Result<Annotation, StoreError> {
        let path = self.path_of(id);
        if !path.exists() {
            return Err(StoreError::NotFound(id.to_string()));
        }
        read_annotation(&path)
    }

    /// Moves a note to `status`, appending to its history. Closing statuses
    /// require `note`, which becomes the `resolution`; any other status
    /// clears the resolution (the note is live again).
    pub fn set_status(
        &self,
        id: &str,
        status: Status,
        note: Option<&str>,
        by: &str,
    ) -> Result<Annotation, StoreError> {
        let note = note.map(str::trim).filter(|note| !note.is_empty());
        if status.requires_note() && note.is_none() {
            return Err(StoreError::NoteRequired(status));
        }
        let mut annotation = self.get(id)?;
        let now = now();
        annotation.status = status;
        annotation.updated_at = now;
        annotation.resolution = if status.is_closed() {
            note.map(str::to_string)
        } else {
            None
        };
        annotation.history.push(HistoryEntry {
            status,
            at: now,
            by: by.to_string(),
            note: note.map(str::to_string),
        });
        self.write(&annotation)?;
        Ok(annotation)
    }

    pub fn delete(&self, id: &str) -> Result<(), StoreError> {
        let path = self.path_of(id);
        fs::remove_file(&path).map_err(|err| match err.kind() {
            io::ErrorKind::NotFound => StoreError::NotFound(id.to_string()),
            _ => StoreError::Io(path, err),
        })
    }

    fn ensure_dir(&self) -> Result<(), StoreError> {
        let io_err = |path: &Path| {
            let path = path.to_path_buf();
            move |err| StoreError::Io(path, err)
        };
        fs::create_dir_all(&self.dir).map_err(io_err(&self.dir))?;
        for (name, content) in [("README.md", PROTOCOL), (".gitignore", "*\n")] {
            let path = self.dir.join(name);
            if !path.exists() {
                fs::write(&path, content).map_err(io_err(&path))?;
            }
        }
        Ok(())
    }

    fn write(&self, annotation: &Annotation) -> Result<(), StoreError> {
        let path = self.path_of(&annotation.id);
        let tmp = self.dir.join(format!(".{}.json.tmp", annotation.id));
        let mut json =
            serde_json::to_string_pretty(annotation).expect("annotations serialize to JSON");
        json.push('\n');
        fs::write(&tmp, json).map_err(|err| StoreError::Io(tmp.clone(), err))?;
        fs::rename(&tmp, &path).map_err(|err| StoreError::Io(path, err))
    }
}

fn read_annotation(path: &Path) -> Result<Annotation, StoreError> {
    let text = fs::read_to_string(path).map_err(|err| StoreError::Io(path.to_path_buf(), err))?;
    serde_json::from_str(&text).map_err(|err| StoreError::Parse(path.to_path_buf(), err))
}

fn now() -> DateTime<FixedOffset> {
    Local::now().fixed_offset()
}

/// `20261003-142512-7f3a`: sorts chronologically, unique enough for one
/// human clicking (collisions are retried by the caller).
fn new_id(at: DateTime<FixedOffset>) -> String {
    let random = std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish();
    format!("{}-{:04x}", at.format("%Y%m%d-%H%M%S"), random & 0xffff)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("inbox"));
        (dir, store)
    }

    fn note(comment: &str) -> NewAnnotation {
        NewAnnotation {
            app: "Test".into(),
            comment: comment.into(),
            target: Target::default(),
            context: BTreeMap::new(),
        }
    }

    #[test]
    fn create_writes_an_open_note_and_the_agent_protocol() {
        let (_tmp, store) = store();
        let created = store.create(note("  Make it blue  ")).unwrap();

        assert_eq!(created.status, Status::Open);
        assert_eq!(created.comment, "Make it blue");
        assert_eq!(store.get(&created.id).unwrap(), created);
        assert!(store.dir().join("README.md").exists());
        assert_eq!(
            fs::read_to_string(store.dir().join(".gitignore")).unwrap(),
            "*\n"
        );
        let listing = store.list().unwrap();
        assert_eq!(listing.annotations, vec![created]);
    }

    #[test]
    fn blank_comment_is_refused() {
        let (_tmp, store) = store();
        assert!(matches!(
            store.create(note(" \n")),
            Err(StoreError::EmptyComment)
        ));
        assert!(!store.dir().exists());
    }

    #[test]
    fn closing_needs_a_note_and_reopening_clears_the_resolution() {
        let (_tmp, store) = store();
        let id = store.create(note("Bigger font")).unwrap().id;

        let working = store
            .set_status(&id, Status::WorkingOn, None, "agent")
            .unwrap();
        assert_eq!(working.status, Status::WorkingOn);
        assert!(matches!(
            store.set_status(&id, Status::Implemented, Some("  "), "agent"),
            Err(StoreError::NoteRequired(Status::Implemented))
        ));
        assert!(matches!(
            store.set_status(&id, Status::Rejected, None, "agent"),
            Err(StoreError::NoteRequired(Status::Rejected))
        ));
        // A refused transition leaves the file as it was.
        assert_eq!(store.get(&id).unwrap().status, Status::WorkingOn);

        let done = store
            .set_status(&id, Status::Implemented, Some("Font is 16px now"), "agent")
            .unwrap();
        assert_eq!(done.resolution.as_deref(), Some("Font is 16px now"));

        let reopened = store.set_status(&id, Status::Open, None, "human").unwrap();
        assert_eq!(reopened.resolution, None);
        let trail = reopened
            .history
            .iter()
            .map(|entry| (entry.status, entry.by.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(
            trail,
            [
                (Status::Open, "human"),
                (Status::WorkingOn, "agent"),
                (Status::Implemented, "agent"),
                (Status::Open, "human"),
            ]
        );
    }

    #[test]
    fn unknown_ids_are_not_found() {
        let (_tmp, store) = store();
        assert!(matches!(
            store.set_status("nope", Status::WorkingOn, None, "agent"),
            Err(StoreError::NotFound(_))
        ));
        assert!(matches!(store.delete("nope"), Err(StoreError::NotFound(_))));
    }

    #[test]
    fn a_broken_file_is_reported_without_hiding_the_others() {
        let (_tmp, store) = store();
        let good = store.create(note("Keep me")).unwrap();
        fs::write(store.dir().join("broken.json"), "{ not json").unwrap();

        let listing = store.list().unwrap();
        assert_eq!(listing.annotations, vec![good]);
        assert!(matches!(
            listing.invalid.as_slice(),
            [StoreError::Parse(..)]
        ));
    }

    #[test]
    fn missing_folder_lists_empty() {
        let (_tmp, store) = store();
        let listing = store.list().unwrap();
        assert!(listing.annotations.is_empty() && listing.invalid.is_empty());
    }

    #[test]
    fn status_parses_kebab_and_snake_case() {
        assert_eq!("working-on".parse::<Status>(), Ok(Status::WorkingOn));
        assert_eq!("working_on".parse::<Status>(), Ok(Status::WorkingOn));
        assert!("done".parse::<Status>().is_err());
    }

    #[test]
    fn target_points_at_project_code_before_dependency_code() {
        let dependency = SourceLocation {
            file: "/registry/gpui-base/src/styled.rs".into(),
            line: 39,
            column: 5,
            in_project: false,
        };
        let scope = |name: &str, file: &str| ScopeFrame {
            name: name.into(),
            source: SourceLocation {
                file: file.into(),
                line: 1,
                column: 1,
                in_project: true,
            },
        };
        let target = Target::new(
            Some(dependency.clone()),
            vec![
                scope("Outer", "src/outer.rs"),
                scope("Inner", "src/inner.rs"),
            ],
            vec![],
        );
        assert_eq!(target.reference.as_deref(), Some("src/inner.rs:1:1"));

        let own = SourceLocation {
            in_project: true,
            file: "src/own.rs".into(),
            ..dependency
        };
        let target = Target::new(Some(own), vec![scope("Outer", "src/outer.rs")], vec![]);
        assert_eq!(target.reference.as_deref(), Some("src/own.rs:39:5"));
    }

    #[test]
    fn source_locations_are_classified_by_path() {
        let root = Path::new("/work/app");
        let relative = Location::caller();
        let classified = SourceLocation::from_location(relative, root);
        assert!(classified.in_project, "{classified}");
    }
}
