use super::drawer::{DRAWER, INSET, Parting};
use super::drawer_drag::{MIN, PAGE_ROOM, Zone};
use super::frame::Frame;
use super::notebook_tree::NotebookTree;
use super::spine::{FONT, TOP, WIDTH};
use gpui::{
    AnyElement, Context, Entity, EntityInputHandler, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Styled, Window, canvas, div, prelude::FluentBuilder, px,
};
use note_page::style;
use runtime::spine::Key;
use ui_kit::{Button, Card, Icon};

impl Frame {
    /// Typing while a row keeps the keys turns to the note shown, and what is typed goes in.
    fn type_into_note(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = &e.keystroke.modifiers;
        let text = (e.keystroke.key_char.clone()).filter(|_| !(m.control || m.alt || m.platform));
        let (Some(text), Some(shell), Some(tree)) = (text, self.shell(), self.drawer.tree()) else {
            return;
        };
        let list = tree.read(cx).list.read(cx);
        if list.editing().is_some() || !list.focus_handle().contains_focused(window, cx) {
            return;
        }
        let page = shell.read(cx).page.clone();
        window.focus(&page.focus_handle(cx), cx);
        page.update(cx, |p, cx| p.replace_text_in_range(None, &text, window, cx));
        cx.stop_propagation();
    }

    fn fit_drawer(&self, width: f32, cx: &mut Context<Self>) {
        if let Some(tree) = self.drawer.tree() {
            tree.update(cx, |t, cx| t.fit(width, cx));
        }
        if let Some(home) = self.drawer.home() {
            home.update(cx, |h, cx| h.fit(width, cx));
        }
    }

    fn drawn_width(&self, window: &Window) -> f32 {
        let room = f32::from(window.viewport_size().width) - WIDTH - PAGE_ROOM;
        self.drawer_width(window).min(room).max(MIN)
    }

    fn edge(&self, left: f32, inset: f32, cx: &mut Context<Self>) -> AnyElement {
        let (moved, let_go) = (cx.weak_entity(), cx.weak_entity());
        ui_kit::grip(
            "drawer-grip",
            move |x, window, cx| _ = moved.update(cx, |f, cx| f.drag_edge(x, window, cx)),
            move |window, cx| _ = let_go.update(cx, |f, cx| f.let_edge(window, cx)),
        )
        .absolute()
        .top(px(inset))
        .bottom(px(inset))
        .w(px(8.))
        .left(px(left - 4.))
        .into_any_element()
    }

    fn drawer_header(&self, floating: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let quiet = ui_kit::Palette {
            ink: style::muted(),
            ..style::palette()
        };
        let page = Button::new("drawer-notebook", "", quiet)
            .icon(Icon::Maximize)
            .label("Open as a page")
            .on_click(cx.listener(|f, _, w, cx| {
                let book = f.drawer.shows().clone();
                f.show_page(book, w, cx)
            }));
        let (pad, height) = match floating {
            true => (8., f32::from(super::chrome::HEADER_HEIGHT) - 2. * INSET),
            false => (8., f32::from(super::chrome::HEADER_HEIGHT)),
        };
        self.header_keys(div(), cx)
            .flex_none()
            .overflow_hidden()
            .pl(px(pad))
            .h(px(height))
            .flex()
            .items_center()
            .gap(px(2.))
            .child(self.steps(cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .ml(px(6.))
                    .overflow_hidden()
                    .flex()
                    .child(self.title(true, false, cx)),
            )
            .child(page)
    }

    fn drawer_tools(
        &self,
        tree: &Entity<NotebookTree>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = style::palette();
        let (filter, is_tree, trees) = {
            let t = tree.read(cx);
            (t.filter.clone(), t.tree(), t.trees())
        };
        let view = |id: &'static str, icon, name: &'static str, to: bool| {
            let tree = tree.clone();
            Button::new(id, "", p)
                .icon(icon)
                .label(name)
                .on(is_tree == to)
                .on_click(move |_, _, cx| tree.update(cx, |t, cx| t.set_tree(to, cx)))
        };
        let new = |id: &'static str, icon, label: &'static str, folder: bool| {
            let tree = tree.clone();
            Button::new(id, "", p)
                .icon(icon)
                .label(label)
                .on_click(move |_, window, cx| {
                    tree.update(cx, |t, cx| {
                        let dir = t.target_dir(cx);
                        match folder {
                            true => t.new_folder(dir, cx),
                            false => t.new_note(dir, window, cx),
                        }
                    })
                })
        };
        let views = ui_kit::Segmented::new("drawer-view", "View", p)
            .tabs()
            .item(view("drawer-view-list", Icon::List, "List", false))
            .item(view(
                "drawer-view-tree",
                Icon::ListTree,
                "Tree, by folder",
                true,
            ));
        div()
            .flex_none()
            .h(px(32.))
            .px(px(4.))
            .pb(px(4.))
            .flex()
            .items_center()
            .gap(px(4.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(ui_kit::field(&filter, &p, window, cx)),
            )
            .when(trees, |d| {
                d.child(div().flex_none().w(px(64.)).child(views))
            })
            .child(new("drawer-new-note", Icon::Plus, "New note", false))
            .when(trees, |d| {
                d.child(new(
                    "drawer-new-folder",
                    Icon::FolderPlus,
                    "New folder",
                    true,
                ))
            })
    }

    fn home_tools(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let new = Button::new("drawer-new-note", "", style::palette())
            .icon(Icon::Plus)
            .label("New note")
            .on_click(cx.listener(|f, _, window, cx| f.new_note(Key::Home, window, cx)));
        div()
            .flex_none()
            .h(px(32.))
            .px(px(4.))
            .pb(px(4.))
            .flex()
            .justify_end()
            .child(new)
    }

    pub(super) fn drawer_panel(
        &self,
        tab: &Key,
        floating: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (id, tools, view) = match self.drawer.view_of(tab) {
            (Some(tree), _) => {
                let id = view_id(tab);
                let tools = self.drawer_tools(&tree, window, cx).into_any_element();
                (id, Some(tools), tree.into_any_element())
            }
            (None, Some(home)) => (
                view_id(tab),
                Some(self.home_tools(cx).into_any_element()),
                home.into_any_element(),
            ),
            (None, None) => return None,
        };
        let body = ui_kit::motion::enter(id, self.drawer.rise.get(), view, cx);
        let panel = div()
            .key_context(DRAWER)
            .track_focus(&self.drawer.focus)
            .on_action(cx.listener(|f, _: &super::CloseDrawer, w, cx| f.close_drawer(w, cx)))
            .on_key_down(cx.listener(|f, e: &KeyDownEvent, w, cx| f.type_into_note(e, w, cx)))
            .size_full()
            .flex()
            .flex_col()
            .px(px(4.))
            .pb(px(8.))
            .font_family(style::SANS)
            .text_size(px(13.))
            .child(self.drawer_header(floating, cx))
            .children(tools)
            .child(div().flex_1().min_h_0().overflow_hidden().child(body));
        let area = self.drawer.area.clone();
        let mark = canvas(move |b, _, _| area.set(Some(b)), |_, _, _, _| {});
        let zone = self.drawer.drag.and_then(|d| d.zone);
        let hint = zone.map(|zone| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(style::paper().opacity(0.85))
                .text_color(style::muted())
                .child(match zone {
                    Zone::Page => "Let go to open the notebook's page",
                    Zone::Unpin => "Let go to unpin the sidebar",
                })
        });
        Some(
            div()
                .size_full()
                .relative()
                .child(mark.absolute().size_full())
                .child(panel)
                .children(hint)
                .into_any_element(),
        )
    }

    /// The floating card, put away or drawn out as far as `out` says, on the tab it shows.
    fn floating_card(
        &self,
        (tab, joined): Parting,
        out: f32,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let panel = self.drawer_panel(&tab, true, window, cx)?;
        let card = Card {
            left: WIDTH,
            top: INSET,
            width,
            bottom: INSET,
        };
        let colors = (style::paper(), style::edge(), style::ink());
        let sheet = ui_kit::sheet(joined, card, true, colors, FONT).reveal(out);
        let edge = (out >= 1.).then(|| self.edge(WIDTH + width, INSET, cx));
        let card = div().absolute().size_full().child(sheet.content(panel));
        Some(card.children(edge).into_any_element())
    }

    /// The docked drawer and the page beside it, with the sheet under them and the edge to drag.
    fn docked(
        &self,
        content: AnyElement,
        joined: Option<(ui_kit::Tab, ui_kit::Place)>,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<[AnyElement; 3], AnyElement> {
        let tab = self.drawer.shows().clone();
        let Some(panel) = self.drawer_panel(&tab, false, window, cx) else {
            return Err(content);
        };
        let card = Card {
            left: WIDTH,
            top: 0.,
            width,
            bottom: 0.,
        };
        let colors = (style::paper(), style::edge(), style::ink());
        let under = ui_kit::sheet(joined, card, false, colors, FONT).into_any_element();
        let main = div()
            .size_full()
            .flex()
            .child(div().flex_none().w(px(width)).h_full().child(panel))
            .child(content)
            .into_any_element();
        Ok([under, main, self.edge(WIDTH + width, 0., cx)])
    }

    pub(super) fn columns(
        &self,
        body: AnyElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let docks = self.docks(window);
        let floats = self.drawer_shown(window) && !docks;
        if floats && !self.drawer.drawn.replace(true) {
            self.drawer.rise.set(0.);
        }
        self.drawer.drawn.set(self.drawer_shown(window));
        let out = ui_kit::motion::presence("drawer", floats, window, cx);
        let parts = !floats && !docks && !self.on_page() && out > 0.;
        let covered = floats && out >= 1.;
        let tabs = self.tabs(window, cx);
        let places = ui_kit::binder::layout(&tabs, FONT, TOP);
        let joined = tabs.iter().zip(&places).find(|(t, _)| t.joined);
        let joined = joined.map(|(t, p)| (t.clone(), *p));
        let content = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(self.header(!docks && !covered, covered, cx))
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element();
        let width = self.drawn_width(window);
        if self.drawer_shown(window) {
            self.fit_drawer(width, cx);
        }
        let (under, main, grip) = match docks {
            true => match self.docked(content, joined.clone(), width, window, cx) {
                Ok([under, main, grip]) => (Some(under), main, Some(grip)),
                Err(content) => (None, content, None),
            },
            false => (None, content, None),
        };
        if floats {
            let showing = (self.drawer.shows().clone(), joined);
            *self.drawer.parting.borrow_mut() = Some(showing);
        }
        let card = (floats || parts).then(|| self.drawer.parting.borrow().clone());
        let over = card
            .flatten()
            .and_then(|c| self.floating_card(c, out, width, window, cx));
        div()
            .size_full()
            .relative()
            .flex()
            .child(ui_kit::track_pointer(self.drawer.pointer.clone(), {
                let weak = cx.weak_entity();
                move |window, cx| _ = weak.update(cx, |f, cx| f.pointer_moved(window, cx))
            }))
            .child(Self::spine_ground(window))
            .children(under)
            .child(self.spine(tabs, cx))
            .child(div().flex_1().min_w_0().h_full().flex().child(main))
            .children(grip)
            .children(over)
            .child(self.sidebar_button(cx))
            .children(self.tab_menu.as_ref().map(|m| m.menu.clone()))
            .into_any_element()
    }
}

/// Each tab's view comes in as its own, though the Inbox's tree may share its notebook's root.
pub(super) fn view_id(tab: &Key) -> String {
    format!("drawer-view-{tab:?}")
}
