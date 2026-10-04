//! Annotation mode for gpui-kit apps.
//!
//! ⌥⌘A (Ctrl+Alt+A elsewhere) opens a side panel and turns the pointer into a
//! picker: hovering highlights elements, clicking one selects it. The user
//! writes what should change; the note is saved as JSON in an inbox folder
//! together with the element's identity (named [`AnnotateExt::annotation_scope`]
//! regions around it, its source location, its element-id path) and whatever
//! the app reports about the screen ([`set_context_provider`]). A coding agent
//! works the inbox and moves each note through
//! [`Status`]: `open` → `working-on` → `implemented` | `rejected`; the panel
//! shows those changes live.
//!
//! Wiring, once per app:
//!
//! ```ignore
//! gpui_kit::init(cx);
//! gpui_annotations::init(AnnotationConfig::new("My App", env!("CARGO_MANIFEST_DIR")), cx);
//! ```
//!
//! Annotation mode needs GPUI's element inspector: present in debug builds,
//! and in release builds with this crate's `inspector` feature. Without it
//! [`is_available`] is `false` and [`toggle`] does nothing; scopes cost one
//! branch per frame.
//!
//! The panel replaces gpui-component's style inspector (⌥⌘I), which shares
//! GPUI's single inspector slot.

#[cfg(any(feature = "inspector", debug_assertions))]
mod panel;
mod scope;
pub mod store;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::{App, Global, KeyBinding, SharedString, Window, WindowId};

pub use scope::{AnnotateExt, AnnotationScope};
pub use store::{Annotation, Status, Store};

gpui_kit::actions!(annotations, [ToggleAnnotationMode]);

/// Facts about what a window shows right now, e.g. `selection` → `Department
/// "Sales" (dept-3)`. Called once when the user clicks an element.
pub type ContextProvider = Rc<dyn Fn(&mut Window, &mut App) -> BTreeMap<String, String>>;

pub struct AnnotationConfig {
    app_name: SharedString,
    project_root: PathBuf,
    store: Store,
}

impl AnnotationConfig {
    /// `project_root` is the directory source paths are relative to — pass
    /// `env!("CARGO_MANIFEST_DIR")` of the app (or its workspace root). The
    /// inbox defaults to `<project_root>/.annotations`, overridable with
    /// `$GPUI_ANNOTATIONS_DIR`.
    pub fn new(app_name: impl Into<SharedString>, project_root: impl Into<PathBuf>) -> Self {
        let project_root = project_root.into();
        Self {
            app_name: app_name.into(),
            store: Store::for_project(&project_root),
            project_root,
        }
    }

    /// Uses `store` instead of the default inbox folder.
    pub fn store(mut self, store: Store) -> Self {
        self.store = store;
        self
    }
}

struct Annotations {
    config: Rc<AnnotationConfig>,
    providers: HashMap<WindowId, ContextProvider>,
}

impl Global for Annotations {}

/// Registers the toggle action and its key binding and claims GPUI's
/// inspector panel. Call after `gpui_kit::init`, which installs the style
/// inspector this replaces.
pub fn init(config: AnnotationConfig, cx: &mut App) {
    cx.set_global(Annotations {
        config: Rc::new(config),
        providers: HashMap::new(),
    });
    cx.bind_keys([
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-alt-a", ToggleAnnotationMode, None),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-alt-a", ToggleAnnotationMode, None),
    ]);
    cx.on_action(|_: &ToggleAnnotationMode, cx: &mut App| {
        let Some(window) = cx.active_window() else {
            return;
        };
        // Toggling redraws the window; not from inside its dispatch.
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| toggle(window, cx));
        });
    });
    #[cfg(any(feature = "inspector", debug_assertions))]
    panel::install(cx);
}

/// Whether this build carries annotation mode (see the crate docs).
pub const fn is_available() -> bool {
    cfg!(any(feature = "inspector", debug_assertions))
}

/// Opens or closes annotation mode in `window`. Prefer dispatching
/// [`ToggleAnnotationMode`] from UI; call this from tests or custom wiring.
pub fn toggle(window: &mut Window, cx: &mut App) {
    #[cfg(any(feature = "inspector", debug_assertions))]
    window.toggle_inspector(cx);
    #[cfg(not(any(feature = "inspector", debug_assertions)))]
    let _ = (window, cx);
}

/// Sets what `window` reports about its screen with each new note.
pub fn set_context_provider(
    window: &Window,
    cx: &mut App,
    provider: impl Fn(&mut Window, &mut App) -> BTreeMap<String, String> + 'static,
) {
    let window_id = window.window_handle().window_id();
    if cx.has_global::<Annotations>() {
        cx.global_mut::<Annotations>()
            .providers
            .insert(window_id, Rc::new(provider));
    }
}

#[cfg(any(feature = "inspector", debug_assertions))]
fn config(cx: &App) -> Option<Rc<AnnotationConfig>> {
    cx.try_global::<Annotations>()
        .map(|annotations| annotations.config.clone())
}

#[cfg(any(feature = "inspector", debug_assertions))]
fn context_provider(window_id: WindowId, cx: &App) -> Option<ContextProvider> {
    cx.try_global::<Annotations>()
        .and_then(|annotations| annotations.providers.get(&window_id).cloned())
}
