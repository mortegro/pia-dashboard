//! Named app regions. GPUI's inspector knows where an element was built, but
//! for anything drawn by a component library that is the library's file, not
//! the app's. A scope names the app component around it instead:
//!
//! ```ignore
//! v_flex().id("department-panel")/* … */.annotation_scope("DepartmentPanel")
//! ```
//!
//! While the window is picking, every scope records its bounds; the panel
//! intersects them with the pointer to get the chain of components under it.
//!
//! Picking also reorders the window. GPUI picks the topmost hitbox under the
//! pointer, and while picking every `div` gets one, including the
//! full-window layers a component library mounts above the app (gpui-kit's
//! root plugins: dialogs, sheets, toasts). Those would win every pick, so the
//! outermost scope lifts its subtree into a deferred draw, which GPUI
//! prepaints and paints after the whole root. Window layers sit below the
//! app until picking stops. Scoped content inside a layer (a dialog's body)
//! lifts as well, after the app, so it stays above it and remains pickable.

use std::collections::HashMap;
use std::panic::Location;

use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, Global, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, Pixels, Point, SharedString, Window, WindowId,
};

/// Priority of the lifted app subtree among deferred draws. The lowest, so
/// popups a window layer defers itself still open above the app.
const LIFT_PRIORITY: usize = 0;

/// Marks an element as a named app region for annotation mode.
pub trait AnnotateExt: IntoElement + Sized {
    /// Wraps `self` without changing its layout; must be the last call in a
    /// builder chain. Records the call site, so the agent learns which file
    /// declares the region.
    #[track_caller]
    fn annotation_scope(self, name: impl Into<SharedString>) -> AnnotationScope {
        AnnotationScope {
            name: name.into(),
            location: Location::caller(),
            body: Some(
                ScopeBody {
                    child: self.into_any_element(),
                }
                .into_any_element(),
            ),
        }
    }
}

impl<E: IntoElement> AnnotateExt for E {}

/// See [`AnnotateExt::annotation_scope`].
pub struct AnnotationScope {
    name: SharedString,
    location: &'static Location<'static>,
    /// A laid-out [`ScopeBody`]; taken when the scope lifts it.
    body: Option<AnyElement>,
}

impl IntoElement for AnnotationScope {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for AnnotationScope {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let body = self.body.as_mut().expect("scope body is laid out once");
        (body.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let outermost = cx
            .try_global::<ScopeFrames>()
            .is_none_or(|frames| frames.depth == 0);
        if outermost && window.is_inspector_picking(cx) {
            let body = self.body.take().expect("scope body is prepainted once");
            let content_mask = window.content_mask();
            window.defer_draw(
                body,
                window.element_offset(),
                LIFT_PRIORITY,
                Some(content_mask),
            );
        } else if let Some(body) = &mut self.body {
            body.prepaint(window, cx);
        }
    }

    /// Records at paint rather than prepaint: a lifted subtree prepaints
    /// after the panel has rendered, but every paint of a frame finishes
    /// before the next frame's panel render reads the recording.
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if window.is_inspector_picking(cx) {
            let window_id = window.window_handle().window_id();
            cx.default_global::<ScopeFrames>()
                .windows
                .entry(window_id)
                .or_default()
                .current
                .push(RecordedScope {
                    name: self.name.clone(),
                    location: self.location,
                    bounds,
                });
        }
        // A lifted body paints with the deferred draws instead.
        if let Some(body) = &mut self.body {
            body.paint(window, cx);
        }
    }
}

/// The scoped element, wrapped so scopes inside it know they are nested
/// even when its prepaint runs deferred, detached from the outer scope.
/// Only the outermost scope lifts; lifting nested ones too would add a
/// deferral round per nesting level, and GPUI allows ten.
struct ScopeBody {
    child: AnyElement,
}

impl IntoElement for ScopeBody {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for ScopeBody {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        cx.default_global::<ScopeFrames>().depth += 1;
        self.child.prepaint(window, cx);
        cx.global_mut::<ScopeFrames>().depth -= 1;
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

#[derive(Clone, Debug)]
pub(crate) struct RecordedScope {
    pub name: SharedString,
    pub location: &'static Location<'static>,
    pub bounds: Bounds<Pixels>,
}

#[derive(Default)]
struct WindowScopes {
    /// Filled by scopes during the frame being drawn.
    current: Vec<RecordedScope>,
    /// The last complete frame drawn while picking.
    last: Vec<RecordedScope>,
}

#[derive(Default)]
struct ScopeFrames {
    windows: HashMap<WindowId, WindowScopes>,
    /// Scope bodies currently prepainting, across the frame being drawn.
    depth: usize,
}

impl Global for ScopeFrames {}

/// Closes the previous frame's recording. Runs from the inspector panel's
/// render, which comes after every paint of the previous frame, so `current`
/// holds that frame's scopes. When the previous frame was not picking it
/// recorded nothing, and `last` keeps the final picking frame: the one the
/// user clicked in.
pub(crate) fn finish_frame(window_id: WindowId, picking: bool, cx: &mut App) {
    let scopes = cx
        .default_global::<ScopeFrames>()
        .windows
        .entry(window_id)
        .or_default();
    let current = std::mem::take(&mut scopes.current);
    if picking || !current.is_empty() {
        scopes.last = current;
    }
}

/// Scopes under `point` in the last picking frame, outermost first (parents
/// prepaint before their children).
pub(crate) fn chain_at(window_id: WindowId, point: Point<Pixels>, cx: &App) -> Vec<RecordedScope> {
    cx.try_global::<ScopeFrames>()
        .and_then(|frames| frames.windows.get(&window_id))
        .map(|scopes| {
            scopes
                .last
                .iter()
                .filter(|scope| scope.bounds.contains(&point))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}
