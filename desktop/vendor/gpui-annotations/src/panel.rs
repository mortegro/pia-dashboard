//! The side panel GPUI's inspector shows while annotation mode is on. GPUI
//! does the picking (hover highlight, click to select, scroll for parent
//! elements) and hands this renderer the picked element's id each frame; the
//! panel turns that into a [`Target`], takes the user's comment and lists the
//! inbox with each note's status.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme, Disableable as _, Selectable as _, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{InputEvent, Textarea, TextareaState},
    scroll::ScrollableElement as _,
    tag::Tag,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, ElementId, Entity, Global, Inspector,
    InspectorElementId, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point,
    Render, SharedString, Styled as _, Subscription, Task, WeakEntity, Window, WindowId, div,
    prelude::FluentBuilder as _,
};

use crate::store::{Annotation, NewAnnotation, ScopeFrame, SourceLocation, Status, Target};
use crate::{AnnotationConfig, ToggleAnnotationMode, scope};

const POLL_INTERVAL: Duration = Duration::from_secs(2);

pub(crate) fn install(cx: &mut App) {
    cx.set_inspector_renderer(Box::new(render_inspector));
}

#[derive(Default)]
struct Panels(HashMap<WindowId, Entity<AnnotationPanel>>);

impl Global for Panels {}

fn render_inspector(
    inspector: &mut Inspector,
    window: &mut Window,
    cx: &mut Context<Inspector>,
) -> AnyElement {
    let window_id = window.window_handle().window_id();
    let picking = inspector.is_picking();
    scope::finish_frame(window_id, picking, cx);

    let Some(config) = crate::config(cx) else {
        return div().into_any_element();
    };
    let existing = cx
        .try_global::<Panels>()
        .and_then(|panels| panels.0.get(&window_id).cloned());
    let panel = match existing {
        Some(panel) => panel,
        None => {
            let panel = cx.new(|cx| AnnotationPanel::new(config, window_id, window, cx));
            cx.default_global::<Panels>()
                .0
                .insert(window_id, panel.clone());
            panel
        }
    };

    let frame = PickFrame {
        picking,
        active: inspector.active_element_id().cloned(),
        inspector: cx.entity().downgrade(),
        pointer: window.mouse_position(),
    };
    panel.update(cx, |panel, cx| panel.sync(frame, window, cx));
    panel.into_any_element()
}

/// What the inspector reports for the frame being drawn.
struct PickFrame {
    picking: bool,
    /// Hovered element while picking, selected one after a click.
    active: Option<InspectorElementId>,
    inspector: WeakEntity<Inspector>,
    pointer: Point<Pixels>,
}

pub(crate) struct AnnotationPanel {
    config: Rc<AnnotationConfig>,
    window_id: WindowId,
    inspector: WeakEntity<Inspector>,
    picking: bool,
    /// The hovered element while picking; the selected one otherwise.
    target: Option<Target>,
    /// Set when the user clicked an element and may now describe it.
    selected: bool,
    context: BTreeMap<String, String>,
    composer: Entity<TextareaState>,
    annotations: Vec<Annotation>,
    invalid: Vec<String>,
    /// Outcome of the last save/status change, shown under the composer.
    flash: Option<(SharedString, bool)>,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl AnnotationPanel {
    fn new(
        config: Rc<AnnotationConfig>,
        window_id: WindowId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let composer = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 10)
                .submit_on_enter(true)
                .placeholder("What should change here?")
        });
        let subscriptions = vec![cx.subscribe_in(
            &composer,
            window,
            |this, _, event: &InputEvent, window, cx| {
                // `submit_on_enter`: plain Enter saves, Shift+Enter is a newline.
                if let InputEvent::PressEnter { shift: false, .. } = event {
                    this.save(window, cx);
                }
            },
        )];
        // Agents change statuses behind the app's back; the files are the
        // only channel, so look at them on a timer.
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_INTERVAL).await;
                if this.update(cx, |this, cx| this.reload(cx)).is_err() {
                    break;
                }
            }
        });
        let mut panel = Self {
            config,
            window_id,
            inspector: WeakEntity::new_invalid(),
            picking: false,
            target: None,
            selected: false,
            context: BTreeMap::new(),
            composer,
            annotations: Vec::new(),
            invalid: Vec::new(),
            flash: None,
            _poll: poll,
            _subscriptions: subscriptions,
        };
        panel.reload(cx);
        panel
    }

    fn sync(&mut self, frame: PickFrame, window: &mut Window, cx: &mut Context<Self>) {
        let was_picking = self.picking;
        self.picking = frame.picking;
        self.inspector = frame.inspector;
        if frame.picking {
            self.selected = false;
            self.target = frame
                .active
                .as_ref()
                .map(|id| self.target_for(id, frame.pointer, cx));
        } else if was_picking && let Some(id) = &frame.active {
            // The click that ended picking: the pointer is still on it.
            self.target = Some(self.target_for(id, frame.pointer, cx));
            self.selected = true;
            self.flash = None;
            self.context = crate::context_provider(self.window_id, cx)
                .map(|provider| provider(window, cx))
                .unwrap_or_default();
            let composer = self.composer.clone();
            window.defer(cx, move |window, cx| {
                composer.update(cx, |composer, cx| composer.focus(window, cx));
            });
        }
    }

    fn target_for(&self, id: &InspectorElementId, pointer: Point<Pixels>, cx: &App) -> Target {
        let root = &self.config.project_root;
        let scopes = scope::chain_at(self.window_id, pointer, cx)
            .into_iter()
            .map(|scope| ScopeFrame {
                name: scope.name.to_string(),
                source: SourceLocation::from_location(scope.location, root),
            })
            .collect();
        let element_path = id
            .path
            .global_id
            .iter()
            .filter_map(element_id_label)
            .collect();
        Target::new(
            Some(SourceLocation::from_location(id.path.source_location, root)),
            scopes,
            element_path,
        )
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        match self.config.store.list() {
            Ok(listing) => {
                let invalid = listing
                    .invalid
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>();
                if listing.annotations != self.annotations || invalid != self.invalid {
                    self.annotations = listing.annotations;
                    self.invalid = invalid;
                    cx.notify();
                }
            }
            Err(err) => {
                let message = SharedString::from(err.to_string());
                if self.flash.as_ref().map(|(text, _)| text) != Some(&message) {
                    self.flash = Some((message, true));
                    cx.notify();
                }
            }
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone().filter(|_| self.selected) else {
            return;
        };
        let comment = self.composer.read(cx).value().trim().to_string();
        if comment.is_empty() {
            return;
        }
        let created = self.config.store.create(NewAnnotation {
            app: self.config.app_name.to_string(),
            comment,
            target,
            context: std::mem::take(&mut self.context),
        });
        match created {
            Ok(annotation) => {
                self.flash = Some((format!("Saved {}", annotation.id).into(), false));
                self.composer
                    .update(cx, |composer, cx| composer.clean(window, cx));
                self.reload(cx);
                self.pick_again(window, cx);
            }
            Err(err) => self.flash = Some((err.to_string().into(), true)),
        }
        cx.notify();
    }

    fn pick_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(inspector) = self.inspector.upgrade() {
            inspector.update(cx, |inspector, _| inspector.start_picking());
        }
        self.selected = false;
        self.target = None;
        window.refresh();
        cx.notify();
    }

    fn set_status(&mut self, id: &str, status: Status, cx: &mut Context<Self>) {
        if let Err(err) = self.config.store.set_status(id, status, None, "human") {
            self.flash = Some((err.to_string().into(), true));
        }
        self.reload(cx);
        cx.notify();
    }

    fn delete(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Err(err) = self.config.store.delete(id) {
            self.flash = Some((err.to_string().into(), true));
        }
        self.reload(cx);
        cx.notify();
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .justify_between()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("annotation-pick")
                            .icon(IconName::Inspector)
                            .small()
                            .ghost()
                            .selected(self.picking)
                            .tooltip("Pick an element")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.pick_again(window, cx)),
                            ),
                    )
                    .child(div().font_semibold().child("Annotate"))
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(self.config.app_name.clone()),
                    ),
            )
            .child(
                Button::new("annotation-close")
                    .icon(IconName::Close)
                    .small()
                    .ghost()
                    .tooltip("Close annotation mode (⌥⌘A)")
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(ToggleAnnotationMode), cx)
                    }),
            )
    }

    fn render_target(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let mono = cx.theme().mono_font_family.clone();
        let Some(target) = &self.target else {
            return v_flex()
                .gap_1()
                .text_color(muted)
                .child("Hover the app and click the element you mean.")
                .child("Scroll to pick its parent. ⌥⌘A closes.");
        };
        let heading = if self.selected {
            "Selected"
        } else {
            "Hovering"
        };
        let chain = target.scope_chain();
        v_flex()
            .gap_1()
            .child(div().text_xs().text_color(muted).child(heading))
            .when(!chain.is_empty(), |this| {
                this.child(div().font_semibold().child(chain))
            })
            .when_some(target.reference.clone(), |this, reference| {
                this.child(div().font_family(mono.clone()).text_xs().child(reference))
            })
            .when(!target.element_path.is_empty(), |this| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(target.element_path.join(" › ")),
                )
            })
            .when_some(
                target.source.as_ref().filter(|source| !source.in_project),
                |this, source| {
                    this.child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(format!("built in a dependency: {source}")),
                    )
                },
            )
    }

    fn render_composer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap_2()
            .when(self.selected, |this| {
                this.child(Textarea::new(&self.composer))
                    .when(!self.context.is_empty(), |this| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(
                                    self.context
                                        .iter()
                                        .map(|(key, value)| format!("{key}: {value}"))
                                        .collect::<Vec<_>>()
                                        .join(" · "),
                                ),
                        )
                    })
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("annotation-save")
                                    .primary()
                                    .small()
                                    .label("Save note")
                                    .tooltip("Enter · Shift+Enter for a new line")
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.save(window, cx)),
                                    ),
                            )
                            .child(
                                Button::new("annotation-repick")
                                    .ghost()
                                    .small()
                                    .label("Pick another")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.pick_again(window, cx)
                                    })),
                            ),
                    )
            })
            .when_some(self.flash.clone(), |this, (message, is_error)| {
                this.child(
                    div()
                        .id("annotation-flash")
                        .text_xs()
                        .text_color(if is_error {
                            cx.theme().danger
                        } else {
                            cx.theme().muted_foreground
                        })
                        .child(message),
                )
            })
    }

    fn render_note(&self, note: &Annotation, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let id = note.id.clone();
        let action_id = |action: &str| ElementId::Name(format!("annotation-{action}-{id}").into());
        let tag = match note.status {
            Status::Open => Tag::info(),
            Status::WorkingOn => Tag::warning(),
            Status::Implemented => Tag::success(),
            Status::Rejected => Tag::danger(),
        };
        v_flex()
            .id(ElementId::Name(format!("annotation-{}", note.id).into()))
            .gap_1()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_2()
                    .child(tag.small().child(note.status.as_str()))
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .text_color(muted)
                            .child(note.id.clone()),
                    )
                    .when(note.status.is_closed(), |this| {
                        let id = id.clone();
                        this.child(
                            Button::new(action_id("reopen"))
                                .icon(IconName::Undo2)
                                .xsmall()
                                .ghost()
                                .tooltip("Reopen")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_status(&id, Status::Open, cx)
                                })),
                        )
                    })
                    .child({
                        let id = id.clone();
                        Button::new(action_id("delete"))
                            .icon(IconName::Delete)
                            .xsmall()
                            .ghost()
                            .disabled(note.status == Status::WorkingOn)
                            .tooltip("Delete")
                            .on_click(cx.listener(move |this, _, _, cx| this.delete(&id, cx)))
                    }),
            )
            .child(div().child(note.comment.clone()))
            .when_some(note.target.reference.clone(), |this, reference| {
                let chain = note.target.scope_chain();
                let location = if chain.is_empty() {
                    reference
                } else {
                    format!("{chain} · {reference}")
                };
                this.child(div().text_xs().text_color(muted).child(location))
            })
            .when_some(note.resolution.clone(), |this, resolution| {
                this.child(div().text_xs().italic().child(resolution))
            })
    }

    fn render_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self
            .annotations
            .iter()
            .filter(|note| !note.status.is_closed())
            .count();
        let notes = self
            .annotations
            .iter()
            .rev()
            .map(|note| self.render_note(note, cx).into_any_element())
            .collect::<Vec<_>>();
        v_flex()
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .child(div().font_semibold().child("Notes"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!(
                                "{active} active · {} total · {}",
                                self.annotations.len(),
                                self.config.store.dir().display()
                            )),
                    ),
            )
            .child(
                div().flex_1().min_h_0().child(
                    v_flex()
                        .id("annotation-notes")
                        .size_full()
                        .px_3()
                        .pb_3()
                        .gap_2()
                        .overflow_y_scrollbar()
                        .children(self.invalid.iter().map(|error| {
                            div()
                                .text_xs()
                                .text_color(cx.theme().danger)
                                .child(error.clone())
                        }))
                        .children(notes),
                ),
            )
    }
}

impl Render for AnnotationPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("annotation-panel")
            .size_full()
            .font_family(cx.theme().font_family.clone())
            .text_sm()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .border_l_1()
            .border_color(cx.theme().border)
            .child(self.render_header(cx))
            .child(
                v_flex()
                    .gap_3()
                    .p_3()
                    .child(self.render_target(cx))
                    .child(self.render_composer(cx)),
            )
            .child(self.render_list(cx))
    }
}

/// Element-id segments a developer could grep for; entity ids and focus
/// handles change every run and say nothing.
fn element_id_label(id: &ElementId) -> Option<String> {
    match id {
        ElementId::View(_) | ElementId::FocusHandle(_) | ElementId::OpaqueId(_) => None,
        ElementId::Uuid(_) => None,
        other => Some(other.to_string()),
    }
}
