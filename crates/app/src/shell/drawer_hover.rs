use super::drawer::Area;
use super::frame::Frame;
use gpui::{Context, Window, px};
use runtime::spine::Key;
use std::time::Duration;

/// The spine between tabs, or the sidebar button, opens the drawer only past a pointer going by.
const GUARD: Duration = Duration::from_millis(60);
/// Long enough to come back from overshooting the drawer, short enough not to be waited for.
const GRACE: Duration = Duration::from_millis(120);
const MARGIN: f32 = 8.;
/// As long as a closed folder takes to open under a drag.
const SPRING: Duration = Duration::from_millis(600);

impl Frame {
    pub(super) fn lock_drawer(&mut self) {
        self.drawer.hover = None;
    }

    pub(super) fn unlock_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drawer.hover = None;
        if self.drawer_busy(cx) || !self.drawer_shown(window) || self.docks(window) {
            return;
        }
        if self.pointer_on_drawer(window) {
            self.drawer.stay = false;
        } else if !self.drawer.stay {
            if self.drawer.peeking {
                (self.drawer.open, self.drawer.peeking) = (false, false);
                self.focus_page(window, cx);
            }
            self.back_to_lit(window, cx);
        }
        cx.notify();
    }

    /// Acts as the pointer comes onto the spine, the sidebar button, or the drawer, or leaves them.
    pub(super) fn pointer_moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let near = self.pointer_near(0., window);
        if near == std::mem::replace(&mut self.drawer.near, near) {
            return;
        }
        cx.notify();
        if self.drawer_busy(cx) {
            self.drawer.hover = None;
            return;
        }
        if self.hovered().is_some() {
            self.drawer.stay = false;
            return;
        }
        let (opener, over) = (near.0, near.0 || near.1);
        if over && (self.drawer_shown(window) || !opener) {
            (self.drawer.hover, self.drawer.stay) = (None, false);
            return;
        }
        if over && self.pinned_view(window) {
            return;
        }
        self.settle_after(if over { GUARD } else { GRACE }, window, cx);
    }

    /// The tab under the pointer. GPUI hovers one again on each frame once the pointer has left.
    pub(super) fn hovered(&self) -> Option<&Key> {
        let there = self.drawer.pointer.get().is_some();
        self.drawer.hovered.as_ref().filter(|_| there)
    }

    pub(super) fn hover_tab(
        &mut self,
        tab: Key,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match over {
            true => self.drawer.hovered = Some(tab),
            false if self.drawer.hovered.as_ref() == Some(&tab) => self.drawer.hovered = None,
            false => return,
        }
        if self.drawer_busy(cx) || self.docks(window) || self.on_page() {
            return cx.notify();
        }
        match over {
            true => {
                self.drawer.hover = None;
                self.hover_settled(window, cx);
            }
            false => self.settle_after(GRACE, window, cx),
        }
        cx.notify();
    }

    /// A row held over a tab opens it as a click would, unless it is lit or shown already.
    pub(super) fn drag_over_tab(
        &mut self,
        tab: Key,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let springing = self.drawer.spring.as_ref().is_some_and(|(k, _)| *k == tab);
        if over == springing {
            return;
        }
        self.drawer.spring = None;
        let shown = self.drawer_shown(window) && *self.drawer.shows() == tab;
        if !over || shown || self.lit(cx) == tab {
            return;
        }
        let key = tab.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SPRING).await;
            _ = this.update_in(cx, |f, window, cx| {
                f.drawer.spring = None;
                if cx.has_active_drag() {
                    f.toggle_tab(&key, window, cx);
                }
            });
        });
        self.drawer.spring = Some((tab, task));
    }

    fn settle_after(&mut self, wait: Duration, window: &mut Window, cx: &mut Context<Self>) {
        self.drawer.hover = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, |f, window, cx| f.hover_settled(window, cx));
        }));
    }

    /// A pointer gone from the window is on none of them.
    fn pointer_near(&self, margin: f32, window: &Window) -> (bool, bool) {
        let at = self.drawer.pointer.get();
        let on = |area: &Area| {
            let bounds = area.get().map(|b| b.dilate(px(margin)));
            at.zip(bounds).is_some_and(|(at, b)| b.contains(&at))
        };
        let on_opener = on(&self.drawer.spine) || on(&self.drawer.button);
        (
            on_opener,
            self.drawer_shown(window) && on(&self.drawer.area),
        )
    }

    fn pointer_on_drawer(&self, window: &Window) -> bool {
        let (on_opener, on_drawer) = self.pointer_near(MARGIN, window);
        on_opener || on_drawer
    }

    fn hover_settled(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawer_busy(cx) {
            return;
        }
        let (on_opener, on_drawer) = self.pointer_near(MARGIN, window);
        let shown = self.drawer_shown(window);
        let rested = self.hovered().cloned().filter(|_| on_opener);
        if on_opener && !shown && !self.pinned_view(window) {
            let tab = rested.unwrap_or_else(|| self.drawer.chosen.clone());
            self.preview(&tab, window, cx);
            (self.drawer.open, self.drawer.peeking) = (true, true);
        } else if on_opener || on_drawer {
            self.drawer.stay = false;
            if let Some(tab) = rested.filter(|_| shown && !self.docks(window)) {
                self.preview(&tab, window, cx);
            }
            let (opener, drawer) = self.pointer_near(0., window);
            if !opener && !drawer {
                self.settle_after(GRACE, window, cx);
            }
        } else if !self.drawer.stay {
            if self.drawer.peeking {
                (self.drawer.open, self.drawer.peeking) = (false, false);
            }
            self.back_to_lit(window, cx);
        }
        self.keys_back_if_hidden(window, cx);
        cx.notify();
    }

    /// A drawer that no longer shows gives the keys it had to the page.
    pub(super) fn keys_back_if_hidden(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.drawer_shown(window) && self.drawer.focus.contains_focused(window, cx) {
            self.focus_page(window, cx);
        }
    }
}
