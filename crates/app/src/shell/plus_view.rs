use super::plus::{Plus, Step};
use super::plus_flow::{file_name, turned};
use super::registry::names;
use gpui::{
    AnyElement, Context, Entity, FocusHandle, Focusable, FontWeight, IntoElement, ParentElement,
    SharedString, Styled, div, px,
};
use note_page::{style, theme};
use runtime::Nesting;
use ui_kit::{Button, Dropdown, Item, Probed, PromptField, prompt_field};

pub(super) const CREATE: &str = "plus-create";
pub(super) const EXISTING: &str = "plus-existing";
pub(super) const CANCEL: &str = "plus-cancel";
pub(super) const THEME: &str = "plus-theme";
pub(super) const OFFER: &str = "plus-offer";

pub(super) fn body(
    plus: &Plus,
    stops: &mut Vec<FocusHandle>,
    cx: &mut Context<Plus>,
) -> AnyElement {
    let p = style::palette();
    let inside = plus.offers_view();
    let mut field = |label: &'static str, f: &Entity<PromptField>, cx: &Context<Plus>| {
        stops.push(f.focus_handle(cx));
        row(label, prompt_field(f, &p))
    };
    let mut out = div().flex().flex_col().gap(px(10.));
    out = out.child(title(plus));
    if plus.step == Step::New {
        out = out
            .child(field("Name", &plus.name, cx))
            .child(field("Folder", &plus.path, cx));
        if !inside {
            out = out.child(row("Theme", themes(plus, cx)));
        }
    }
    if let Some(offer) = offer(plus, cx) {
        let said = div()
            .text_size(px(12.))
            .text_color(style::ink())
            .child(offer.clone());
        out = out.child(said.texted(OFFER, offer));
    }
    if inside {
        out = out.child(field("Id", &plus.id, cx));
    }
    let failed = plus.failed.clone().map(|why| {
        let line = div()
            .text_size(px(12.))
            .text_color(p.warn)
            .child(why.clone());
        line.texted("plus-failed", why)
    });
    out.children(failed)
        .child(buttons(plus, cx))
        .into_any_element()
}

fn title(plus: &Plus) -> impl IntoElement {
    let text = match (&plus.step, plus.answer.as_ref().map(|(_, a)| a)) {
        (Step::New, _) => "New notebook",
        (Step::Existing(_), Some(Nesting::Holds(_))) => "Track a folder",
        (Step::Existing(_), Some(Nesting::Inside(_))) => "Add a view",
        (Step::Existing(_), _) => "Open a folder",
    };
    div()
        .text_size(px(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(style::ink())
        .child(text)
}

fn row(label: &'static str, control: impl IntoElement) -> impl IntoElement {
    let label = div()
        .w(px(52.))
        .flex_none()
        .pt(px(3.))
        .text_size(px(12.))
        .text_color(style::muted())
        .child(label);
    div()
        .flex()
        .items_start()
        .gap(px(8.))
        .child(label)
        .child(div().flex_1().child(control))
}

fn themes(plus: &Plus, cx: &mut Context<Plus>) -> impl IntoElement {
    let names = theme::names();
    let folder = plus.folders.folder(&plus.path.read(cx).value(cx)).ok();
    let hashed = theme::hue_for(&folder.as_deref().map(file_name).unwrap_or_default());
    let current = plus
        .theme
        .or_else(|| names.iter().position(|n| *n == hashed));
    let mut pick = Dropdown::new(THEME, "Theme", style::palette()).current(current.unwrap_or(0));
    for (n, name) in names.iter().enumerate() {
        pick = pick.item(Item {
            id: format!("{THEME}-{n}").into(),
            label: (*name).into(),
            about: None,
            tint: theme::named(name).map(|t| t.tab()),
        });
    }
    let pick = pick.on_pick(cx.listener(|plus, n: &usize, _, cx| {
        plus.theme = Some(*n);
        cx.notify();
    }));
    div().flex().child(pick)
}

fn offer(plus: &Plus, cx: &Context<Plus>) -> Option<SharedString> {
    let (folder, answer) = plus.answer.as_ref()?;
    let home = plus.folders.home.as_deref();
    let shown = plus.folders.shown(folder);
    let notebook = |root| super::shown::notebook(root, &names(cx), home);
    let said = match (&plus.step, answer) {
        (Step::New, _) if plus.there => {
            format!("{shown} is there already. Open existing folder… adds it.")
        }
        (_, Nesting::Free) => return None,
        (Step::New, Nesting::Inside(root)) => format!(
            "{shown} is inside the notebook {}, and notebooks do not nest. It becomes a view of that notebook, listing the notes in it, by the id below.",
            notebook(root)
        ),
        (Step::New, _) => return None,
        (Step::Existing(_), Nesting::Inside(root)) => format!(
            "{shown} is inside the notebook {}, and notebooks do not nest. It can be added as a view of that notebook, listing the notes in it, by the id below.",
            notebook(root)
        ),
        (Step::Existing(_), Nesting::Holds(roots)) => {
            let views = turned(roots, cx);
            let each: Vec<_> = (roots.iter().zip(&views))
                .map(|(root, v)| format!("{} as {}", notebook(root), v.id().unwrap_or_default()))
                .collect();
            format!(
                "{shown} holds {}. Tracking it turns them into views of it: {}, each tab staying where it is with its name and theme. Their links, tags, and backlinks then span {}.",
                match roots.len() {
                    1 => "a notebook".to_owned(),
                    n => format!("{n} notebooks"),
                },
                each.join(", "),
                file_name(folder),
            )
        }
        (Step::Existing(_), Nesting::Tracked) => return None,
    };
    Some(said.into())
}

fn buttons(plus: &Plus, cx: &mut Context<Plus>) -> impl IntoElement {
    let p = style::palette();
    let label = match (&plus.step, plus.answer.as_ref().map(|(_, a)| a)) {
        (Step::New, _) if plus.offers_view() => "Create view",
        (Step::New, _) => "Create",
        (Step::Existing(_), Some(Nesting::Inside(_))) => "Add view",
        (Step::Existing(_), _) => "Track",
    };
    let ready = !plus.busy && plus.plan(cx).is_some();
    let [existing, cancel, create] = plus.buttons.clone();
    let existing = Button::new(EXISTING, "Open existing folder…", p)
        .secondary()
        .disabled(plus.busy)
        .track_focus(&existing)
        .on_click(cx.listener(|plus, _, window, cx| plus.pick_folder(window, cx)));
    let cancel = Button::new(CANCEL, "Cancel", p)
        .secondary()
        .disabled(plus.busy)
        .track_focus(&cancel)
        .on_click(cx.listener(|plus, _, _, cx| plus.close(cx)));
    let create = Button::new(CREATE, label, p)
        .primary()
        .disabled(!ready)
        .track_focus(&create)
        .on_click(cx.listener(|plus, _, window, cx| plus.create(window, cx)));
    div()
        .pt(px(6.))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(existing)
        .child(div().flex_1())
        .child(cancel)
        .child(create)
}
