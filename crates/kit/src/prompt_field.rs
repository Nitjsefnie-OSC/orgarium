use crate::field::apply_style;
use crate::{Icon, InputEvent, InputState, Palette, Probed};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Subscription,
    Window, deferred, div, prelude::FluentBuilder, px,
};
use gpui_base::input::{Escape, Input};
use std::rc::Rc;

pub type Check = Rc<dyn Fn(&str) -> Result<(), SharedString>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptEvent {
    Commit(String),
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    pub what: SharedString,
    pub commit: SharedString,
    pub cancel: SharedString,
    pub blur_cancels: bool,
    pub form: bool,
}

impl Hint {
    pub fn new(
        what: impl Into<SharedString>,
        commit: impl Into<SharedString>,
        cancel: impl Into<SharedString>,
    ) -> Self {
        Hint {
            what: what.into(),
            commit: commit.into(),
            cancel: cancel.into(),
            blur_cancels: false,
            form: false,
        }
    }

    pub fn cancel_on_blur(self) -> Self {
        Hint {
            blur_cancels: true,
            ..self
        }
    }

    /// One of a card's fields: a blur leaves it be, and Enter and Escape say so without ending it.
    pub fn in_form(self) -> Self {
        Hint { form: true, ..self }
    }

    pub fn keys(&self) -> SharedString {
        format!("Enter {}, Escape {}", self.commit, self.cancel).into()
    }
}

pub struct PromptField {
    input: Entity<InputState>,
    hint: Hint,
    error: Option<SharedString>,
    check: Check,
    done: bool,
    waiting: bool,
    _events: Subscription,
}

impl EventEmitter<PromptEvent> for PromptField {}

impl Focusable for PromptField {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

impl PromptField {
    pub fn new(
        text: &str,
        hint: Hint,
        check: Check,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let what = hint.what.clone();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(what));
        input.update(cx, |f, cx| {
            f.set_value(text.to_owned(), window, cx);
            f.focus(window, cx);
            f.select_all(window, cx);
        });
        let _events = cx.subscribe_in(
            &input,
            window,
            |f, input, e: &InputEvent, window, cx| match e {
                InputEvent::Blur if f.hint.form => {}
                InputEvent::PressEnter { .. } if f.hint.form => {
                    let value = input.read(cx).value().trim().to_owned();
                    match (f.check)(&value) {
                        Ok(()) => cx.emit(PromptEvent::Commit(value)),
                        Err(e) => f.show(Some(e), cx),
                    }
                }
                InputEvent::Blur if f.hint.blur_cancels => {
                    if window.is_window_active() {
                        f.cancel(cx);
                    }
                }
                InputEvent::PressEnter { .. } | InputEvent::Blur => {
                    let give_up = matches!(e, InputEvent::Blur) && window.is_window_active();
                    f.commit(input.read(cx).value().trim().to_owned(), give_up, cx);
                }
                InputEvent::Change => {
                    let error = (f.check)(input.read(cx).value().trim()).err();
                    f.show(error, cx);
                }
                _ => {}
            },
        );
        PromptField {
            input,
            hint,
            error: None,
            check,
            done: false,
            waiting: false,
            _events,
        }
    }

    pub fn input(&self) -> &Entity<InputState> {
        &self.input
    }

    pub fn value(&self, cx: &App) -> String {
        self.input.read(cx).value().trim().to_owned()
    }

    pub fn error(&self) -> Option<&SharedString> {
        self.error.as_ref()
    }

    pub fn passes(&self, cx: &App) -> bool {
        (self.check)(&self.value(cx)).is_ok()
    }

    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |i, cx| i.set_value(text.to_owned(), window, cx));
        self.recheck(cx);
    }

    /// Checks again what is typed, as after what the check knows has changed.
    pub fn recheck(&mut self, cx: &mut Context<Self>) {
        let value = self.value(cx);
        let error = (!value.is_empty()).then(|| (self.check)(&value).err());
        self.show(error.flatten(), cx);
    }

    pub fn wait(&mut self, cx: &mut Context<Self>) {
        self.waiting = true;
        self.input.update(cx, |i, cx| i.set_readonly(true, cx));
        cx.notify();
    }

    pub fn resume(&mut self, cx: &mut Context<Self>) {
        self.waiting = false;
        self.input.update(cx, |i, cx| i.set_readonly(false, cx));
        cx.notify();
    }

    fn show(&mut self, error: Option<SharedString>, cx: &mut Context<Self>) {
        self.error = error;
        cx.notify();
    }

    fn commit(&mut self, value: String, give_up: bool, cx: &mut Context<Self>) {
        if self.done {
            return;
        }
        match (self.check)(&value) {
            Ok(()) => {
                self.waiting = true;
                self.input.update(cx, |i, cx| i.set_readonly(true, cx));
                self.end(PromptEvent::Commit(value), cx)
            }
            Err(_) if give_up => self.cancel(cx),
            Err(e) => self.show(Some(e), cx),
        }
    }

    pub fn waiting(&self) -> bool {
        self.waiting
    }

    pub fn refuse(&mut self, error: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        (self.done, self.waiting) = (false, false);
        self.input.update(cx, |i, cx| {
            i.set_readonly(false, cx);
            i.focus(window, cx);
        });
        self.show(Some(error), cx);
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        match self.hint.form {
            true => cx.emit(PromptEvent::Cancel),
            false => self.end(PromptEvent::Cancel, cx),
        }
    }

    fn end(&mut self, event: PromptEvent, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.done, true) {
            cx.emit(event);
        }
    }
}

const PAD: f32 = 3.;

pub fn prompt_field(state: &Entity<PromptField>, p: &Palette) -> PromptView {
    PromptView {
        state: state.clone(),
        p: *p,
    }
}

#[derive(IntoElement)]
pub struct PromptView {
    state: Entity<PromptField>,
    p: Palette,
}

impl RenderOnce for PromptView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (p, f) = (&self.p, self.state.read(cx));
        let (input, hint, error) = (f.input.clone(), f.hint.clone(), f.error.clone());
        let empty = input.read(cx).value().is_empty();
        let focused = input.read(cx).focus_handle(cx).is_focused(window);
        apply_style(&input, p, cx);
        let weak = self.state.downgrade();
        let form = hint.form;
        let field = div()
            .relative()
            .flex_1()
            .min_w(px(80.))
            .h(px(22.))
            .px(px(PAD))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(px(4.))
            .border_1()
            .border_color(if focused || !form { p.ring } else { p.edge })
            .bg(p.paper)
            .font_family(p.font)
            .text_size(px(13.))
            .text_color(p.ink)
            .on_action(move |_: &Escape, _, cx| _ = weak.update(cx, |f, cx| f.cancel(cx)))
            .child(div().flex_1().min_w_0().child(Input::new(&input)))
            .when(focused || !form, |d| d.child(keys(&hint, empty, p)));
        if form {
            return div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(field.probe("prompt-field"))
                .children(error.map(|e| error_line(e, p)))
                .into_any_element();
        }
        field
            .max_w(px(420.))
            .ml(px(-(PAD + 1.)))
            .children(error.map(|e| {
                let line = error_line(e, p)
                    .absolute()
                    .top_full()
                    .left(px(-1.))
                    .right(px(-1.));
                deferred(line.mt(px(2.))).with_priority(1)
            }))
            .probe("prompt-field")
            .into_any_element()
    }
}

fn keys(hint: &Hint, words: bool, p: &Palette) -> impl IntoElement {
    let key = |mark: AnyElement, what: &SharedString| {
        div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(mark)
            .when(words, |d| d.child(what.clone()))
    };
    let enter = Icon::CornerDownLeft.draw(11., p.muted).into_any_element();
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(10.))
        .text_color(p.muted)
        .whitespace_nowrap()
        .child(key(enter, &hint.commit))
        .child(key(keycap("Esc", p).into_any_element(), &hint.cancel))
        .texted("prompt-field-keys", hint.keys())
}

fn keycap(key: &'static str, p: &Palette) -> impl IntoElement {
    div()
        .flex_none()
        .px(px(2.))
        .rounded(px(3.))
        .border_1()
        .border_color(p.muted.opacity(0.6))
        .text_size(px(9.))
        .line_height(px(12.))
        .child(key)
}

fn error_line(error: SharedString, p: &Palette) -> gpui::Div {
    div()
        .px(px(PAD))
        .py(px(3.))
        .rounded(px(4.))
        .border_1()
        .border_color(p.ring)
        .bg(p.paper)
        .text_size(px(11.))
        .text_color(p.warn)
        .whitespace_normal()
        .child(error.clone())
        .texted("prompt-field-error", error)
}
