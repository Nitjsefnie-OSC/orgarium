use super::drawer::INSET;
use super::frame::Frame;
use super::spine::{FONT, TOP, WIDTH};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};
use note_page::{style, theme};
use runtime::spine::Key;
use ui_kit::motion::presence;
use ui_kit::{Card, Eased, Opening, Tab};

impl Frame {
    pub(super) fn columns(
        &self,
        body: AnyElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let docks = self.docks(window);
        let shown = self.drawer_shown(window);
        let floats = shown && !docks;
        if floats && !self.drawer.drawn.replace(true) {
            self.drawer.rise.set(0.);
        }
        self.drawer.drawn.set(shown);
        let out = presence("drawer", shown, window, cx);
        let flat = docks || (self.on_page() && self.drawer.pinned);
        let lift = presence("drawer-lift", !flat, window, cx);
        if shown {
            *self.drawer.parting.borrow_mut() = Some(self.drawer.shows().clone());
        }
        let parts = !shown && !self.on_page() && out > 0.;
        let drawer_tab = (shown || parts)
            .then(|| self.drawer.parting.borrow().clone())
            .flatten();
        let sweeping = self.sweeping(window, cx);
        let settles = shown && !self.on_page() && lift != if flat { 0. } else { 1. };
        let laid = docks && !settles && !sweeping;
        let card = drawer_tab.clone().filter(|_| !laid && !sweeping);
        let (tabs, eased, openings) = self.spine_tabs(drawer_tab, window, cx);
        let covered = floats && out >= 1. && lift >= 1.;
        let header = match sweeping && docks {
            true => self.docked_header(window, cx),
            false => {
                let header = self.header(!docks && !covered && !settles, covered, cx);
                header.into_any_element()
            }
        };
        let content = self.content(header, body, window, cx);
        let width = self.fitted(self.drawer_width(window), window);
        let docked = self.fitted(self.drawer.width, window);
        let floating = self.fitted(self.drawer.float_width, window);
        let card_width = docked + (floating - docked) * lift;
        if shown {
            self.fit_drawer(if laid { width } else { card_width }, cx);
        }
        let drawn = match (laid, card.is_some()) {
            (true, _) => (width, true),
            (false, true) => (card_width * out, false),
            (false, false) => (0., false),
        };
        self.drawer.drawn_at.set(drawn);
        let (under, main, grip) = match laid {
            true => self.docked(content, width, window, cx),
            false => (None, content, None),
        };
        let room = docked * (1. - lift);
        let main = match settles {
            true => div()
                .size_full()
                .flex()
                .child(div().flex_none().w(px(room)))
                .child(main)
                .into_any_element(),
            false => main,
        };
        let over =
            card.and_then(|tab| self.floating_card(tab, (out, lift), card_width, window, cx));
        let edge = ui_kit::edge(WIDTH, openings, (style::edge(), style::ink()), FONT);
        div()
            .size_full()
            .relative()
            .flex()
            .child(ui_kit::track_pointer(self.drawer.pointer.clone(), {
                let weak = cx.weak_entity();
                move |window, cx| _ = weak.update(cx, |f, cx| f.pointer_moved(window, cx))
            }))
            .child(Self::spine_ground(window))
            .child(self.spine(tabs, eased, cx))
            .children(under)
            .child(div().flex_1().min_w_0().h_full().flex().child(main))
            .children(grip)
            .children(over)
            .child(edge)
            .child(self.sidebar_button(cx))
            .children(self.tab_menu.as_ref().map(|m| m.menu.clone()))
            .into_any_element()
    }

    fn spine_tabs(
        &self,
        drawer: Option<Key>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Vec<Tab>, Vec<Eased>, Vec<Opening>) {
        let card = drawer.clone().filter(|_| !self.docks(window));
        let open = drawer.unwrap_or_else(|| self.lit(cx));
        let (keys, tabs): (Vec<_>, Vec<_>) = self.tabs(&open, cx).into_iter().unzip();
        let places = ui_kit::binder::layout(&tabs, FONT, TOP);
        let eased = ui_kit::binder::ease(&tabs, &places, window, cx);
        let mut opening: Vec<usize> = (0..tabs.len()).filter(|&i| eased[i].open > 0.).collect();
        opening.sort_by_key(|&i| tabs[i].open);
        let openings = opening
            .into_iter()
            .map(|i| {
                let carded = card.is_some() && keys[i] == card;
                let theme = if carded {
                    theme_of(&open, cx)
                } else {
                    theme::current()
                };
                Opening {
                    tab: tabs[i].clone(),
                    place: places[i],
                    width: eased[i].width,
                    open: eased[i].open,
                    paper: theme.paper,
                    line: theme.edge,
                }
            })
            .collect();
        (tabs, eased, openings)
    }

    fn floating_card(
        &self,
        tab: Key,
        (out, lift): (f32, f32),
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let shows = theme_of(&tab, cx);
        let panel = theme::with(shows, || self.drawer_panel(&tab, lift, window, cx))?;
        let panel = theme::within(shows, panel);
        let card = Card {
            left: WIDTH,
            top: (INSET * lift).round(),
            width,
            bottom: (INSET * lift).round(),
        };
        let colors = (shows.paper, shows.edge, shows.ink);
        let sheet = ui_kit::sheet(card, true, colors).reveal(out).lift(lift);
        let grip = (out >= 1. && lift >= 1.).then(|| self.grip(WIDTH + width, INSET, cx));
        let card = div().absolute().size_full().child(sheet.content(panel));
        Some(card.children(grip).into_any_element())
    }

    /// The header row as it lies once a drawer has docked beside the note.
    fn docked_header(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let width = self.fitted(self.drawer.width, window);
        let drawer = div()
            .flex_none()
            .w(px(width))
            .px(px(4.))
            .child(self.drawer_header(0., cx));
        let note = div()
            .flex_1()
            .min_w_0()
            .child(self.header(false, false, cx));
        div().flex().child(drawer).child(note).into_any_element()
    }

    fn docked(
        &self,
        content: AnyElement,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<AnyElement>, AnyElement, Option<AnyElement>) {
        let tab = self.drawer.shows().clone();
        let Some(panel) = self.drawer_panel(&tab, 0., window, cx) else {
            return (None, content, None);
        };
        let card = Card {
            left: WIDTH,
            top: 0.,
            width,
            bottom: 0.,
        };
        let colors = (style::paper(), style::edge(), style::ink());
        let under = ui_kit::sheet(card, false, colors).into_any_element();
        let main = div()
            .size_full()
            .flex()
            .child(div().flex_none().w(px(width)).h_full().child(panel))
            .child(content)
            .into_any_element();
        (Some(under), main, Some(self.grip(WIDTH + width, 0., cx)))
    }
}

pub(super) fn theme_of(tab: &Key, cx: &gpui::App) -> theme::Theme {
    let spine = super::spine_tabs::spine(cx);
    super::spine_tabs::theme(&runtime::spine::find(tab, &spine), &spine)
}
